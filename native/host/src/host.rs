use std::collections::{HashMap,HashSet};
use std::path::PathBuf;
use std::sync::{Arc,Mutex};
use miaobb_contracts::generated::{HybridErrorDto,HybridRequestEnvelope,HybridResponseEnvelope};
use miaobb_native_core::domain::catalog::{VideoDetail,VideoSummary};
use miaobb_native_core::infrastructure::{cache::NativeFileCache,media_gateway::NativeMediaGateway,storage::sqlite::{AppSettings,SqliteUserDataStore,StoredFavoriteVideo}};
use qrcode::{QrCode,render::svg};
use serde::Deserialize;
use serde_json::{Value,json};
use thiserror::Error;
use uuid::Uuid;
use crate::source::{BilibiliSource,LoginState,SourceAdapter,SourceError,SourceUser};
fn lock_runtime_directory(file: &std::fs::File) -> Result<(), HostError> {
    // Rust 1.91's std file locks explicitly exclude Android. Bionic supports
    // flock, with the same open-file lifetime semantics used on Linux.
    #[cfg(target_os = "android")]
    let result = {
        use std::os::fd::AsRawFd;
        // SAFETY: the live File owns this descriptor for the entire call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    };
    #[cfg(not(target_os = "android"))]
    let result = file.try_lock().map_err(std::io::Error::from);
    result.map_err(|error| {
        HostError::Storage(if error.kind() == std::io::ErrorKind::WouldBlock {
            "DATA_DIRECTORY_IN_USE".into()
        } else {
            format!("DATA_DIRECTORY_LOCK_FAILED: {error}")
        })
    })
}

#[derive(Clone,Debug,Deserialize,PartialEq,Eq)]
#[serde(rename_all="camelCase")]
pub struct HostConfig {pub platform:String,pub data_dir:PathBuf,#[serde(default)]pub source_mode:Option<String>}
#[derive(Debug,Error)]
pub enum HostError {
    #[error("invalid hybrid request: {0}")]InvalidRequest(#[from]serde_json::Error),
    #[error(transparent)]Source(#[from]SourceError),
    #[error("native storage failed: {0}")]Storage(String),
    #[error("native media failed: {0}")]Media(String),
    #[error("favorite operation failed: {0}")]Favorite(String),
    #[error("a QR login has not been started")]LoginNotStarted,
    #[error("video not loaded")]VideoNotLoaded,
    #[error("method not found")]MethodNotFound,
    #[error("task still running")]TaskRunning,
    #[error("invalid payload")]InvalidPayload,
}
struct NativeSource {urls:Vec<String>,owner:Option<String>}
struct HostState {auth:Option<SourceUser>,qr_key:Option<String>,revision:u64,videos:HashMap<String,VideoDetail>,conditions:Value}
pub struct NativeHost {
    events:Arc<crate::events::Events>,
    runtime:crate::native_runtime::NativeRuntime,native_sources:Mutex<HashMap<String,NativeSource>>,pub(crate) plugins:crate::plugin_service::PluginService,
    config:HostConfig,source:Arc<dyn SourceAdapter>,store:Mutex<SqliteUserDataStore>,cache:Arc<NativeFileCache>,gateway:Arc<NativeMediaGateway>,state:Arc<Mutex<HostState>>,_directory_lock:std::fs::File,
}
impl NativeHost {
    pub async fn new(config:HostConfig)->Result<Arc<Self>,HostError> {
        std::fs::create_dir_all(&config.data_dir).map_err(|e|HostError::Storage(e.to_string()))?;
        let store=SqliteUserDataStore::open(&config.data_dir.join("user-data.sqlite3")).map_err(|e|HostError::Storage(e.to_string()))?;
        let session=store.load_session().map_err(|e|HostError::Storage(e.to_string()))?;
        let source:Arc<dyn SourceAdapter>=match config.source_mode.as_deref() {
            #[cfg(feature="test-fixtures")]Some("fixture")=>crate::fixture::source_at(&config.data_dir),
            None|Some("bilibili")=>Arc::new(BilibiliSource::new(session.as_deref())?),_=>return Err(HostError::InvalidPayload),
        };
        Self::with_parts(config,store,source).await
    }
    pub async fn with_parts(config:HostConfig,store:SqliteUserDataStore,source:Arc<dyn SourceAdapter>)->Result<Arc<Self>,HostError> {
        std::fs::create_dir_all(&config.data_dir).map_err(|e|HostError::Storage(e.to_string()))?;
        let directory_lock=std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(config.data_dir.join(".runtime.lock")).map_err(|e|HostError::Storage(e.to_string()))?;
        lock_runtime_directory(&directory_lock)?;
        let cache=Arc::new(NativeFileCache::new(&config.data_dir.join("cache")).map_err(|e|HostError::Storage(e.to_string()))?);
        let gateway=Arc::new(NativeMediaGateway::bind_local().await.map_err(|e|HostError::Media(e.to_string()))?);
        let server=gateway.clone();tokio::spawn(async move {let _=server.serve().await;});
        let auth=source.current_user().await.unwrap_or(None).map(|mut user| {user.avatar_url=gateway.register_remote(&user.avatar_url,"image/jpeg",source.session().as_deref()).unwrap_or_default();user});
        let host=Arc::new(Self {events:Arc::new(crate::events::Events::default()),runtime:crate::native_runtime::NativeRuntime::new()?,native_sources:Mutex::new(HashMap::new()),plugins:crate::plugin_service::PluginService::new(&config.data_dir)?,config,source,store:Mutex::new(store),cache,gateway,
            state:Arc::new(Mutex::new(HostState {auth,qr_key:None,revision:1,videos:HashMap::new(),conditions:json!({"charging":false,"unmetered":false,"idle":false})})),_directory_lock:directory_lock});
        host.plugins.set_bridge(crate::plugin_bridge::start(&host).await?);host.plugins.set_execution_generation(host.runtime.execution_generation());
        let events=host.events.clone();let owner=Arc::downgrade(&host);
        tokio::spawn(async move {let mut cursor=0;let mut dirty=std::collections::BTreeSet::new();loop {
            let update=events.wait(&json!({"after":cursor,"waitMs":25000})).await;cursor=update["cursor"].as_u64().unwrap_or(cursor);
            let Some(host)=owner.upgrade() else {break;};
            let topics=update["items"].as_array().unwrap().iter().filter_map(|item|item["topic"].as_str()).collect::<Vec<_>>();
            if topics.is_empty() {continue;}
            if let Ok(tasks)=host.plugins.dispatch("plugins.backgroundTasks",json!({})).await {for task in tasks["items"].as_array().into_iter().flatten() {
                let (Some(id),Some(kind))=(task["pluginId"].as_str(),task["kind"].as_str()) else {continue;};
                let key=(id.to_owned(),kind.to_owned());let triggers=task["triggers"].as_array();let own_terminal=format!("plugin.{id}.tasks.{kind}");
                let external=topics.iter().any(|topic|*topic=="runtime" || *topic=="plugins" || topic.starts_with(&format!("plugin.{id}.tasks.")) && *topic!=own_terminal.as_str() || triggers.is_some_and(|triggers|triggers.iter().any(|trigger|trigger.as_str()==Some(*topic))));
                if external {dirty.insert(key.clone());}
                if dirty.contains(&key) && (external || topics.iter().any(|topic|*topic==own_terminal)) {
                    if host.runtime.task(&host,id,"plugin.tasks.start",json!({"kind":kind,"jobId":format!("activation-{kind}"),"parameters":{}})).await.is_ok() {dirty.remove(&key);}
                }
            }}
        }});
        Ok(host)
    }
    pub(crate) fn execution_generation(&self)->u64 {self.runtime.execution_generation()}
    pub(crate) async fn runtime_active(&self)->bool {self.runtime.active().await}
    pub fn update_platform_state(&self,value:Value) {if value.is_object() {let mut state=self.state.lock().unwrap();if state.conditions==value {return;}state.conditions=value;drop(state);self.events.publish("system.conditions");}}
    pub fn set_platform_conditions(&self,charging:bool,unmetered:bool,idle:bool) {self.update_platform_state(json!({"charging":charging,"unmetered":unmetered,"idle":idle}));}
    pub async fn handle_envelope_json(&self, request_json: &str) -> String {
        let parsed = serde_json::from_str::<HybridRequestEnvelope>(request_json);
        let request = match parsed {
            Ok(request) => request,
            Err(error) => {
                return serde_json::to_string(&HybridResponseEnvelope {
                    request_id: String::new(),
                    result_json: None,
                    error: Some(error_dto(&HostError::InvalidRequest(error))),
                    protocol_version: 1,
                })
                .expect("response envelope serialization");
            }
        };
        let payload = serde_json::from_str::<Value>(&request.payload_json)
            .map_err(HostError::InvalidRequest)
            .and_then(|payload| {
                if matches!(request.protocol_version, 1 | 2) {
                    Ok(payload)
                } else {
                    Err(HostError::InvalidPayload)
                }
            });
        let result = match payload {
            Ok(payload) => self.dispatch(&request.method, payload).await,
            Err(error) => Err(error),
        };
        let response = match result {
            Ok(result) => HybridResponseEnvelope {
                request_id: request.request_id,
                result_json: Some(result.to_string()),
                error: None,
                protocol_version: if request.protocol_version == 2 { 2 } else { 1 },
            },
            Err(error) => HybridResponseEnvelope {
                request_id: request.request_id,
                result_json: None,
                error: Some(error_dto(&error)),
                protocol_version: if request.protocol_version == 2 { 2 } else { 1 },
            },
        };
        serde_json::to_string(&response).expect("response envelope serialization")
    }

    pub(crate) async fn prepare_native_source(&self,payload:&Value)->Result<Value,HostError> {
        let video_id=payload["videoId"].as_str().ok_or(HostError::InvalidPayload)?;
        let part_id=payload["partId"].as_str().ok_or(HostError::InvalidPayload)?;
        let quality=payload["quality"].as_u64().unwrap_or(80) as u32;
        let audio_quality=payload["audioQuality"].as_u64().map(|v|v as u32);
        let streams=self.source.playback_sources(video_id,part_id,quality,audio_quality).await?;
        let cached=self.state.lock().expect("state lock poisoned").videos.get(video_id).cloned();
        let detail=match cached {Some(detail)=>detail,None=>self.source.detail(video_id).await?};
        let duration=detail.parts.iter().find(|p|p.cid.to_string()==part_id).map(|p|p.duration_ms).unwrap_or(detail.summary.duration_ms);
        let register=|stream:crate::source::PlayableStream| {
            match stream.bytes {Some(bytes)=>self.gateway.register_bytes(bytes,&stream.content_type),None=>self.gateway.register_remote(&stream.url,&stream.content_type,stream.cookie_header.as_deref())}
                .map_err(|e|HostError::Media(e.to_string()))
        };
        let descriptor=|stream:&crate::source::PlayableStream|json!({"path":reqwest::Url::parse(&stream.url).ok().map(|url|url.path().to_owned()),"codecIdentity":"source-path","verification":"unverified"});
        let upstream=json!({"video":descriptor(&streams.video),"audio":streams.audio.as_ref().map(&descriptor)});
        if payload["_executionGeneration"].as_u64().is_some_and(|generation|generation!=self.execution_generation()) {return Err(HostError::Media("EXECUTION_REPLACED".into()));}
        let video=register(streams.video)?;
        let audio=match streams.audio {Some(stream)=>match register(stream) {Ok(url)=>url,Err(error)=>{self.gateway.unregister(&video);return Err(error);}},None=>video.clone()};
        let id=uuid::Uuid::new_v4().to_string();
        self.native_sources.lock().expect("sources lock poisoned").insert(id.clone(),NativeSource {urls:if audio==video {vec![video.clone()]} else {vec![video.clone(),audio.clone()]},owner:payload["_pluginOwner"].as_str().map(str::to_owned)});
        Ok(json!({"sourceId":id,"videoUrl":video,"audioUrl":audio,"durationMs":duration,"contentIdentity":{"upstream":upstream,"provider":self.config.source_mode.as_deref().unwrap_or("bilibili"),"videoId":video_id,"partId":part_id,"selection":streams.selection},"selection":streams.selection}))
    }

    fn register_plugin_source(&self,id:&str,method:&str,request:&Value)->Result<Value,HostError> {
        let content_type=request["contentType"].as_str().unwrap_or("application/octet-stream");
        let url=if method=="media.registerFile" {self.gateway.register(std::path::Path::new(request["path"].as_str().ok_or(HostError::InvalidPayload)?),content_type)}else {
            let mut headers=reqwest::header::HeaderMap::new();if let Some(values)=request["headers"].as_object() {for (name,value) in values {headers.insert(reqwest::header::HeaderName::from_bytes(name.as_bytes()).map_err(|_|HostError::InvalidPayload)?,reqwest::header::HeaderValue::from_str(value.as_str().ok_or(HostError::InvalidPayload)?).map_err(|_|HostError::InvalidPayload)?);}}
            self.gateway.register_remote_headers(request["url"].as_str().ok_or(HostError::InvalidPayload)?,content_type,headers)
        }.map_err(|error|HostError::Media(error.to_string()))?;
        let source_id=Uuid::new_v4().to_string();self.native_sources.lock().unwrap().insert(source_id.clone(),NativeSource {urls:vec![url.clone()],owner:Some(id.into())});Ok(json!({"sourceId":source_id,"url":url}))
    }
    pub(crate) fn release_native_source(&self,id:&str) {if let Some(source)=self.native_sources.lock().unwrap().remove(id) {for url in source.urls {self.gateway.unregister(&url);}}}
    pub(crate) fn release_plugin_sources(&self) {let mut sources=self.native_sources.lock().unwrap();let ids=sources.iter().filter(|(_,source)|source.owner.is_some()).map(|(id,_)|id.clone()).collect::<Vec<_>>();for id in ids {if let Some(source)=sources.remove(&id) {for url in source.urls {self.gateway.unregister(&url);}}}}
    pub async fn dispatch(&self,method:&str,payload:Value)->Result<Value,HostError> {
        let result=self.dispatch_inner(method,payload).await;
        if result.is_ok() {let topic=match method {"auth.pollQrLogin"|"auth.logout"=>Some("accounts"),"settings.update"=>Some("settings"),method if method.starts_with("favorite.")=>Some("favorites"),method if method.starts_with("plugins.") && !matches!(method,"plugins.call"|"plugins.list"|"plugins.panel"|"plugins.requireEnabled"|"plugins.checkUpdate"|"plugins.resolveNodes"|"plugins.resolveTask")=>Some("plugins"),method if method.starts_with("nativePlayer.") && !matches!(method,"nativePlayer.snapshot"|"nativePlayer.getGraph")=>Some("player"),_=>None};if let Some(topic)=topic {self.events.publish(topic);}}
        result
    }
    async fn dispatch_inner(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        if method=="system.prepareMediaRestart" {return self.runtime.prepare_restart(self,payload["excludePlugin"].as_str(),&payload).await;}
        if method=="system.abandonPlayback" {self.runtime.abandon_playback(self).await;return Ok(json!({"abandoned":true}));}
        if method=="system.restoreMediaRuntime" {return self.runtime.restore_restart(self).await;}
        if method=="system.abortMediaRestart" {self.runtime.abort_restart(payload["error"].as_str().unwrap_or("MEDIA_RESTART_FAILED"));return Ok(json!({"aborted":true}));}
        if method=="system.setMediaRuntimeBridge" {self.runtime.set_bridge(payload)?;let result=self.runtime.connect_control(self.plugins.bridge()).await?;self.events.publish("runtime");return Ok(result);}
        if method.starts_with("nativePlayer.") {return Box::pin(self.runtime.dispatch(self,method,payload)).await;}
        if matches!(method,"plugins.setEnabled"|"plugins.activatePending"|"plugins.uninstall") {return Box::pin(self.runtime.mutate_plugin(self,method,payload)).await;}
        if method=="plugins.call" {
            let id=payload["id"].as_str().ok_or(HostError::InvalidPayload)?;
            self.plugins.require_enabled(id)?;
            let execution=payload["executionGeneration"].as_u64();if execution.is_some_and(|generation|generation!=self.runtime.execution_generation()) {return Err(HostError::Media("EXECUTION_REPLACED".into()));}
            let method=payload["method"].as_str().ok_or(HostError::InvalidPayload)?;
            if matches!(method,"media.registerFile"|"media.registerRemote") {return self.register_plugin_source(id,method,&payload["payload"]);}
            if method=="media.prepareNative" {let mut request=payload["payload"].clone();request["_pluginOwner"]=json!(id);if let Some(generation)=execution {request["_executionGeneration"]=json!(generation);}return self.prepare_native_source(&request).await;}
            if method=="plugin.events.publish" {let topic=payload["payload"]["topic"].as_str().ok_or(HostError::InvalidPayload)?;if topic.len()>64 || !topic.bytes().all(|byte|byte.is_ascii_alphanumeric() || b"._-".contains(&byte)) {return Err(HostError::InvalidPayload);}self.events.publish(&format!("plugin.{id}.{topic}"));return Ok(json!({"published":true}));}
            if method=="plugin.events.wait" {return Ok(self.events.wait(&payload["payload"]).await);}
            if method.starts_with("plugin.tasks.") {let mut request=payload["payload"].clone();if let Some(generation)=execution {request["_executionGeneration"]=json!(generation);}return Box::pin(self.runtime.task(self,id,method,request)).await;}
            if method.starts_with("plugin.") {return self.plugins.dispatch(method,json!({"id":id,"executionGeneration":execution,"request":payload.get("payload").cloned().unwrap_or_else(||json!({}))})).await;}
            if method.starts_with("plugins.") && !["plugins.list","plugins.panel","plugins.checkUpdate"].contains(&method) {return Err(HostError::InvalidPayload);}
            let mut request=payload["payload"].clone();if let Some(generation)=execution {request["_executionGeneration"]=json!(generation);}return Box::pin(self.dispatch(method,request)).await;
        }
        if method.starts_with("plugins.") {
            return self.plugins.dispatch(method,payload).await;
        }
        match method {
            "app.getRawSnapshot"=>self.raw_snapshot(),
            "app.getStoredState"=>{let key=payload["key"].as_str().ok_or(HostError::InvalidPayload)?;Ok(json!({"key":key,"value":self.store.lock().unwrap().read_state(key).map_err(|e|HostError::Storage(e.to_string()))?}))},
            "system.getEnvironment"=>Ok(json!({"platform":self.config.platform,"dataDirectory":self.config.data_dir,"pluginSdk":"1.0.0","conditions":self.state.lock().unwrap().conditions})),
            "media.prepareNative" => self.prepare_native_source(&payload).await,
            "media.getSourceIdentity"=>{let id=payload["sourceId"].as_str().ok_or(HostError::InvalidPayload)?;let sources=self.native_sources.lock().unwrap();let source=sources.get(id).ok_or(HostError::InvalidPayload)?;Ok(json!({"resources":source.urls.iter().map(|url|json!({"url":url,"identity":self.gateway.resource_identity(url)})).collect::<Vec<_>>()}))},
            "media.releaseNative" => {
                let id=payload["sourceId"].as_str().ok_or(HostError::InvalidPayload)?;
                self.release_native_source(id);
                Ok(json!({"released":true}))
            },
            "accounts.getCredentials" => Ok(json!({
                "provider": "bilibili",
                "session": self.store.lock().expect("store lock poisoned").load_session().map_err(|e|HostError::Storage(e.to_string()))?,
            })),
            "system.handshake" => Ok(json!({
                "selectedProtocolVersion": 1,
                "platform": self.config.platform,
                "capabilities": ["auth", "search", "favorites", "settings", "plugins", "native-media-pipeline"],
            })),
            "app.getBootstrapSnapshot" => self.bootstrap(),
            "app.getCoreSnapshot" => self.core_snapshot(),
            "storage.getUsage" => self.storage_usage(),
            "auth.startQrLogin" => self.start_login().await,
            "auth.pollQrLogin" => self.poll_login().await,
            "auth.logout" => self.logout(),
            "search.videos" => self.search(&payload).await,
            "video.getDetail" => self.detail(&payload).await,
            "favorite.createFolder" => self.create_folder(&payload),
            "favorite.addVideo" => self.favorite_video(&payload, true).await,
            "favorite.removeVideo" => self.favorite_video(&payload, false).await,
            "favorite.renameNode" => self.rename_folder(&payload),
            "favorite.deleteNode" => self.delete_folder(&payload),
            "settings.update" => self.update_settings(&payload),
            "cache.clear" => self.clear_cache(),
            _ => Err(HostError::MethodNotFound),
        }
    }

    fn raw_snapshot(&self)->Result<Value,HostError> {
        let stored=self.store.lock().unwrap().read_all_state().map_err(|error|HostError::Storage(error.to_string()))?;
        let state=self.state.lock().unwrap();let cached=state.videos.iter().map(|(id,detail)|json!({"id":id,"summary":{"videoId":detail.summary.bvid,"title":detail.summary.title,"creator":detail.summary.creator,"durationMs":detail.summary.duration_ms,"playCount":detail.summary.play_count,"coverUrl":detail.summary.cover_url},"description":detail.description,"parts":detail.parts.iter().map(|part|json!({"id":part.cid,"page":part.page,"title":part.title,"durationMs":part.duration_ms})).collect::<Vec<_>>()})).collect::<Vec<_>>();
        Ok(json!({"stored":stored,"environment":{"platform":self.config.platform,"dataDirectory":self.config.data_dir},"volatile":{"conditions":state.conditions,"qrLoginKey":state.qr_key,"cachedVideos":cached}}))
    }
    fn bootstrap(&self)->Result<Value,HostError> {let mut snapshot=self.core_snapshot()?;snapshot["storage"]=self.storage_usage()?;Ok(snapshot)}
    fn core_snapshot(&self) -> Result<Value, HostError> {
        let store = self.store.lock().expect("storage lock poisoned");
        let favorites = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let settings = store
            .load_settings()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let favorite_videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?
            .iter()
            .map(|video| self.favorite_video_dto(video))
            .collect::<Result<Vec<_>, _>>()?;
        let state = self.state.lock().expect("state lock poisoned");
        Ok(json!({
            "platform": self.config.platform,
            "auth": auth_dto(state.auth.as_ref(), state.qr_key.is_some()),
            "favorites": favorite_dto(favorites.root()),
            "favoriteVideos": favorite_videos,
            "settings": settings_dto(&settings),
            "player": Value::Null,
            "revision": state.revision.to_string(),
        }))
    }

    fn storage_usage(&self)->Result<Value,HostError> {
        let bytes=self.cache.size_bytes().map_err(|e|HostError::Storage(e.to_string()))?;
        Ok(json!({"mediaCacheBytes":bytes,"totalBytes":bytes}))
    }
    async fn start_login(&self) -> Result<Value, HostError> {
        let login = self.source.start_login().await?;
        let code = QrCode::new(login.url.as_bytes())
            .map_err(|error| HostError::Media(error.to_string()))?;
        let svg = code.render::<svg::Color>().min_dimensions(320, 320).build();
        let url = self
            .gateway
            .register_bytes(svg.into_bytes(), "image/svg+xml")
            .map_err(|error| HostError::Media(error.to_string()))?;
        let mut state = self.state.lock().expect("state lock poisoned");
        state.qr_key = Some(login.key);
        bump(&mut state);
        Ok(json!({ "qrResourceId": url, "expiresAtMs": now_ms() + 180_000 }))
    }

    async fn poll_login(&self) -> Result<Value, HostError> {
        let key = self
            .state
            .lock()
            .expect("state lock poisoned")
            .qr_key
            .clone()
            .ok_or(HostError::LoginNotStarted)?;
        let login = self.source.poll_login(&key).await?;
        match login {
            LoginState::Waiting|LoginState::Scanned=>Ok(auth_dto(None,true)),
            LoginState::Expired=>{let mut state=self.state.lock().unwrap();state.qr_key=None;bump(&mut state);Ok(json!({"status":"expired","user":null}))},
            LoginState::Authenticated(mut user)=>{
                user.avatar_url=self.gateway.register_remote(&user.avatar_url,"image/jpeg",self.source.session().as_deref()).map_err(|error|HostError::Media(error.to_string()))?;
                if let Some(session)=self.source.session() {self.store.lock().unwrap().save_session(&session).map_err(|error|HostError::Storage(error.to_string()))?;}
                let mut state=self.state.lock().unwrap();state.auth=Some(user);state.qr_key=None;bump(&mut state);Ok(auth_dto(state.auth.as_ref(),false))
            },
        }
    }

    fn logout(&self) -> Result<Value, HostError> {
        self.source.logout();
        self.store
            .lock()
            .expect("storage lock poisoned")
            .clear_session()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut state = self.state.lock().expect("state lock poisoned");
        state.auth = None;
        state.qr_key = None;
        bump(&mut state);
        Ok(auth_dto(None, false))
    }

    async fn search(&self, payload: &Value) -> Result<Value, HostError> {
        let query = string_field(payload, "query")?;
        if query.trim().is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let page = cursor_page(payload.get("cursor").and_then(Value::as_str).unwrap_or(""));
        let result = self.source.search(query, page).await?;
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        let next = if result.has_more {
            format!("page-{}", page + 1)
        } else {
            String::new()
        };
        Ok(json!({ "items": items, "nextCursor": next, "total": result.total }))
    }

    async fn detail(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?;
        let detail = self.source.detail(video_id).await?;
        let dto = self.video_detail_dto(&detail)?;
        self.state
            .lock()
            .expect("state lock poisoned")
            .videos
            .insert(video_id.to_owned(), detail);
        Ok(dto)
    }

    fn video_summary_dto(&self, video: &VideoSummary) -> Result<Value, HostError> {
        let cover = self
            .gateway
            .register_remote(
                &video.cover_url,
                "image/jpeg",
                self.source.session().as_deref(),
            )
            .map_err(|error| HostError::Media(error.to_string()))?;
        Ok(json!({
            "id": video.bvid,
            "bvid": video.bvid,
            "title": video.title,
            "creator": video.creator,
            "durationMs": video.duration_ms,
            "playCount": video.play_count,
            "coverResourceId": cover,
            "tone": "blue",
        }))
    }

    fn video_detail_dto(&self, detail: &VideoDetail) -> Result<Value, HostError> {
        let mut summary = self.video_summary_dto(&detail.summary)?;
        let object = summary.as_object_mut().expect("summary is an object");
        object.insert("description".into(), json!(detail.description));
        object.insert(
            "parts".into(),
            json!(
                detail
                    .parts
                    .iter()
                    .map(|part| json!({
                        "id": part.cid.to_string(),
                        "title": part.title,
                        "durationMs": part.duration_ms,
                    }))
                    .collect::<Vec<_>>()
            ),
        );
        Ok(summary)
    }

    fn favorite_video_dto(&self, video: &StoredFavoriteVideo) -> Result<Value, HostError> {
        let cover = self
            .gateway
            .register_remote(
                &video.cover_url,
                "image/jpeg",
                self.source.session().as_deref(),
            )
            .map_err(|error| HostError::Media(error.to_string()))?;
        Ok(json!({
            "id": video.id,
            "bvid": video.bvid,
            "title": video.title,
            "creator": video.creator,
            "durationMs": video.duration_ms,
            "coverResourceId": cover,
        }))
    }

    fn create_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let parent = string_field(payload, "parentId")?;
        let name = string_field(payload, "name")?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let node_id = tree
            .create_folder(parent, name)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        store
            .save_favorites(&tree)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "nodeId": node_id, "revision": self.next_revision() }))
    }

    async fn favorite_video(&self, payload: &Value, add: bool) -> Result<Value, HostError> {
        let folder = string_field(payload, "folderId")?;
        let video = string_field(payload, "videoId")?;
        let detail = if add {
            let cached = self
                .state
                .lock()
                .expect("state lock poisoned")
                .videos
                .get(video)
                .cloned();
            Some(match cached {
                Some(detail) => detail,
                None => self.source.detail(video).await?,
            })
        } else {
            None
        };
        if let Some(detail) = detail.as_ref() {
            self.state
                .lock()
                .expect("state lock poisoned")
                .videos
                .insert(video.into(), detail.clone());
        }
        let mut store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let result = if add {
            tree.add_video(folder, video)
        } else {
            tree.remove_video(folder, video)
        };
        result.map_err(|error| HostError::Favorite(error.to_string()))?;
        if let Some(detail) = detail {
            videos.retain(|item| item.id != video);
            videos.push(StoredFavoriteVideo {
                id: video.into(),
                bvid: detail.summary.bvid.clone(),
                title: detail.summary.title.clone(),
                creator: detail.summary.creator.clone(),
                duration_ms: detail.summary.duration_ms,
                cover_url: detail.summary.cover_url.clone(),
            });
        } else {
            retain_referenced_videos(&tree, &mut videos);
        }
        store
            .save_favorite_state(&tree, &videos)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn rename_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let node = string_field(payload, "nodeId")?;
        let name = string_field(payload, "name")?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        tree.rename_folder(node, name)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        store
            .save_favorites(&tree)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn delete_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let node = string_field(payload, "nodeId")?;
        let mut store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        tree.delete_folder(node)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        retain_referenced_videos(&tree, &mut videos);
        store
            .save_favorite_state(&tree, &videos)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn update_settings(&self, payload: &Value) -> Result<Value, HostError> {
        let store = self.store.lock().expect("storage lock poisoned");
        let mut settings = store
            .load_settings()
            .map_err(|error| HostError::Storage(error.to_string()))?;

        if let Some(value) = payload.get("resumePlayback").and_then(Value::as_bool) {
            settings.resume_playback = value;
        }

        if let Some(value) = payload.get("followSystem").and_then(Value::as_bool) {
            settings.follow_system = value;
        }
        store
            .save_settings(&settings)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        self.next_revision();
        Ok(settings_dto(&settings))
    }

    fn clear_cache(&self)->Result<Value,HostError> {
        let bytes=self.cache.clear().map_err(|e|HostError::Storage(e.to_string()))?;self.next_revision();Ok(json!({"clearedBytes":bytes}))
    }
    fn next_revision(&self) -> String {
        let mut state = self.state.lock().expect("state lock poisoned");
        bump(&mut state);
        state.revision.to_string()
    }
}

fn auth_dto(user: Option<&SourceUser>, waiting: bool) -> Value {
    match user {
        Some(user) => json!({
            "status": "authenticated",
            "user": { "id": user.id, "name": user.name, "avatarResourceId": user.avatar_url },
        }),
        None if waiting => json!({ "status": "waiting", "user": null }),
        None => json!({ "status": "anonymous", "user": null }),
    }
}

fn favorite_dto(node: &miaobb_native_core::domain::favorites::FavoriteNode) -> Value {
    json!({
        "id": node.id,
        "name": node.name,
        "children": node.children.iter().map(favorite_dto).collect::<Vec<_>>(),
        "videoIds": node.video_ids,
    })
}

fn settings_dto(settings: &AppSettings) -> Value {
    json!({
        "resumePlayback": settings.resume_playback,
        "followSystem": settings.follow_system,
    })
}

fn retain_referenced_videos(
    tree: &miaobb_native_core::domain::favorites::FavoriteTree,
    videos: &mut Vec<StoredFavoriteVideo>,
) {
    fn collect(
        node: &miaobb_native_core::domain::favorites::FavoriteNode,
        ids: &mut HashSet<String>,
    ) {
        ids.extend(node.video_ids.iter().cloned());
        for child in &node.children {
            collect(child, ids);
        }
    }

    let mut referenced = HashSet::new();
    collect(tree.root(), &mut referenced);
    videos.retain(|video| referenced.contains(&video.id));
}

fn error_dto(error:&HostError)->HybridErrorDto {
    let (code,category,retryable,action)=match error {
        HostError::InvalidRequest(_)|HostError::InvalidPayload=>("INVALID_REQUEST","validation",false,None),
        HostError::Source(SourceError::NotAuthenticated)=>("AUTH_REQUIRED","auth",false,Some("login")),
        HostError::Source(_)=>("SOURCE_ERROR","source",true,Some("retry")),
        HostError::Storage(_)|HostError::Favorite(_)=>("STORAGE_ERROR","storage",false,None),
        HostError::Media(_)=>("MEDIA_ERROR","media",true,Some("retry")),
        HostError::LoginNotStarted=>("LOGIN_NOT_STARTED","auth",false,Some("login")),
        HostError::VideoNotLoaded=>("VIDEO_NOT_FOUND","source",false,None),
        HostError::MethodNotFound=>("METHOD_NOT_FOUND","validation",false,None),
        HostError::TaskRunning=>("TASK_RUNNING","resource",true,Some("retry")),
    };
    HybridErrorDto {message:Some(error.to_string()),code:code.into(),category:category.into(),retryable,user_action:action.map(str::to_owned),trace_id:format!("native-{}",Uuid::new_v4())}
}
fn string_field<'a>(payload: &'a Value, name: &str) -> Result<&'a str, HostError> {
    payload
        .get(name)
        .and_then(Value::as_str)
        .ok_or(HostError::InvalidPayload)
}

fn cursor_page(cursor: &str) -> u32 {
    cursor
        .strip_prefix("page-")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

fn bump(state: &mut HostState) {
    state.revision += 1;
}


fn now_ms()->u64 {std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64}
