use crate::host::HostError;
use miaobb_plugin_packages::registry::{Registry, Subscription};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub(crate) struct PluginService {
    registry: Arc<Mutex<Registry>>,
    client: reqwest::Client,
    downloads: PathBuf,
    transfers:crate::plugin_downloads::Downloads,
    releases:tokio::sync::Mutex<std::collections::BTreeMap<String,(std::time::Instant,Option<crate::plugin_releases::Candidate>)>>,
}
fn failure(error: impl std::fmt::Debug) -> HostError {
    HostError::Storage(format!("PLUGIN: {error:?}"))
}
fn id(payload: &Value) -> Result<&str, HostError> {
    payload["id"].as_str().ok_or(HostError::InvalidPayload)
}

impl PluginService {
    pub fn new(data: &Path) -> Result<Self, HostError> {
        let platform = "web";
        let downloads = data.join("plugin-downloads");
        std::fs::create_dir_all(&downloads).map_err(failure)?;
        let client = reqwest::Client::builder()
            .user_agent("miaoBBMusic-plugin-host/1")
            .build()
            .map_err(failure)?;
        let registry=Arc::new(Mutex::new(
                Registry::new(data.join("plugins-web"), platform).map_err(failure)?,
            ));
        Ok(Self {
            transfers:crate::plugin_downloads::Downloads::new(registry.clone(),client.clone()),
            releases:tokio::sync::Mutex::new(Default::default()),
            registry,
            client,
            downloads,
        })
    }
    pub async fn dispatch(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        if method=="plugin.network.request" {
            let request=&payload["request"];let url=reqwest::Url::parse(request["url"].as_str().ok_or(HostError::InvalidPayload)?).map_err(failure)?;if !["http","https"].contains(&url.scheme()) {return Err(HostError::InvalidPayload);}
            let method=reqwest::Method::from_bytes(request["method"].as_str().unwrap_or("GET").as_bytes()).map_err(failure)?;let mut builder=self.client.request(method,url);
            if let Some(headers)=request["headers"].as_object() {for (name,value) in headers {builder=builder.header(name,value.as_str().ok_or(HostError::InvalidPayload)?);}}
            if let Some(body)=request["body"].as_str() {builder=builder.body(body.to_owned());}
            let mut response=builder.send().await.map_err(failure)?;let status=response.status().as_u16();let headers=response.headers().iter().map(|(name,value)|json!([name.as_str(),value.to_str().unwrap_or("")])).collect::<Vec<_>>();
            let limit=request["maxBytes"].as_u64().unwrap_or(8*1024*1024).min(64*1024*1024) as usize;let mut body=Vec::new();while let Some(chunk)=response.chunk().await.map_err(failure)? {if body.len().saturating_add(chunk.len())>limit {return Err(HostError::Media("CONTROL_RESPONSE_TOO_LARGE: use plugin.download for files".into()));}body.extend_from_slice(&chunk);}
            return Ok(json!({"status":status,"headers":headers,"body":String::from_utf8(body).map_err(failure)?}));
        }
        if method.starts_with("plugin.download.") {return self.transfers.dispatch(method,payload).await;}
        if method=="plugins.uninstall" || method=="plugins.activatePending" || method=="plugins.setEnabled" && payload["enabled"]==false {self.transfers.stop_for(id(&payload)?).await?;}
        if matches!(
            method,
            "plugins.checkUpdate" | "plugins.downloadUpdate" | "plugins.addRepository"
        ) {
            return self.repository(method, payload).await;
        }
        let registry = self.registry.clone();
        let method = method.to_owned();
        // File extraction and cold metadata operations never occupy the media worker.
        tokio::task::spawn_blocking(move || {
            let registry = registry.lock().map_err(failure)?;
            match method.as_str() {
                "plugins.requireEnabled"=>{
                    if !registry.get(id(&payload)?).map_err(failure)?.enabled {return Err(HostError::InvalidPayload);}
                    Ok(json!({"enabled":true}))
                },
                "plugins.list" => Ok(json!({"items":registry.list().map_err(failure)?})),
                "plugins.import" => {
                    let path =
                        PathBuf::from(payload["path"].as_str().ok_or(HostError::InvalidPayload)?);
                    Ok(json!(registry.import(&path).map_err(failure)?))
                }
                "plugins.setEnabled" => Ok(json!(
                    registry
                        .set_enabled(
                            id(&payload)?,
                            payload["enabled"]
                                .as_bool()
                                .ok_or(HostError::InvalidPayload)?
                        )
                        .map_err(failure)?
                )),
                "plugins.activatePending" => Ok(json!(
                    registry.activate_pending(id(&payload)?).map_err(failure)?
                )),
                "plugins.subscribe" => {
                    let source: Subscription = serde_json::from_value(payload["source"].clone())?;
                    Ok(json!(
                        registry
                            .set_subscription(id(&payload)?, source)
                            .map_err(failure)?
                    ))
                }
                "plugins.panel" => {
                    Ok(json!({"html":registry.panel(id(&payload)?).map_err(failure)?}))
                }
                "plugins.uninstall" => {
                    registry
                        .uninstall(
                            id(&payload)?,
                            payload["deleteData"].as_bool().unwrap_or(false),
                        )
                        .map_err(failure)?;
                    Ok(json!({"removed":true}))
                }
                method if method.starts_with("plugin.storage.")=>{
                    let request=&payload["request"];
                    let path=registry.private_path(id(&payload)?,request["area"].as_str().unwrap_or("data"),request["path"].as_str().unwrap_or("")).map_err(failure)?;
                    match method {
                        "plugin.storage.writeBinary"=>{
                            use base64::Engine;
                            if let Some(parent)=path.parent(){std::fs::create_dir_all(parent).map_err(failure)?;}
                            let bytes=base64::engine::general_purpose::STANDARD.decode(request["base64"].as_str().ok_or(HostError::InvalidPayload)?).map_err(failure)?;
                            use std::io::Write;
                            let append=request["append"].as_bool().unwrap_or(false);
                            let mut file=std::fs::OpenOptions::new().create(true).write(true).truncate(!append).append(append).open(path).map_err(failure)?;
                            file.write_all(&bytes).map_err(failure)?;Ok(json!({"written":bytes.len()}))
                        },
                        "plugin.storage.resolve"=>{let metadata=std::fs::metadata(&path).map_err(failure)?;if !metadata.is_file() {return Err(HostError::InvalidPayload);}Ok(json!({"path":path,"size":metadata.len()}))},
                        "plugin.storage.paths"=>Ok(registry.runtime_config(id(&payload)?).map_err(failure)?),
                        "plugin.storage.read"=>Ok(json!({"text":std::fs::read_to_string(path).map_err(failure)?})),
                        "plugin.storage.write"=>{
                            if let Some(parent)=path.parent() {std::fs::create_dir_all(parent).map_err(failure)?;}
                            let text=request["text"].as_str().ok_or(HostError::InvalidPayload)?;
                            let temp=path.with_extension(format!("pending-{}",uuid::Uuid::new_v4()));
                            std::fs::write(&temp,text).map_err(failure)?;std::fs::rename(&temp,path).map_err(failure)?;Ok(json!({"written":true}))
                        },
                        "plugin.storage.import"=>{
                            let source=PathBuf::from(request["source"].as_str().ok_or(HostError::InvalidPayload)?);
                            if !source.is_absolute() || !source.is_file() || path.exists() {return Err(HostError::InvalidPayload);}
                            if let Some(parent)=path.parent() {std::fs::create_dir_all(parent).map_err(failure)?;}
                            if request["copy"]==true {std::fs::copy(source,path).map_err(failure)?;}else{std::fs::rename(source,path).map_err(failure)?;}
                            Ok(json!({"imported":true}))
                        },
                        "plugin.storage.list"=>{
                            let mut items=Vec::new();for entry in std::fs::read_dir(path).map_err(failure)? {let entry=entry.map_err(failure)?;let metadata=entry.metadata().map_err(failure)?;items.push(json!({"name":entry.file_name().to_string_lossy(),"directory":metadata.is_dir(),"size":metadata.len()}));}Ok(json!({"items":items}))
                        },
                        "plugin.storage.remove"=>{if path.is_dir() {std::fs::remove_dir_all(path).map_err(failure)?;}else if path.exists() {std::fs::remove_file(path).map_err(failure)?;}Ok(json!({"removed":true}))},
                        _=>Err(HostError::MethodNotFound),
                    }
                }
                _ => Err(HostError::MethodNotFound),
            }
        })
        .await
        .map_err(failure)?
    }
    async fn repository(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        let (platform, source, existing) = {
            let registry = self.registry.lock().map_err(failure)?;
            if method == "plugins.addRepository" {
                let source: Subscription = serde_json::from_value(payload["source"].clone())?;
                (registry.platform().to_owned(), source, None)
            } else {
                let state = registry.get(id(&payload)?).map_err(failure)?;
                let source = state.source.clone().ok_or(HostError::InvalidPayload)?;
                (registry.platform().to_owned(), source, Some(state))
            }
        };
        let key=serde_json::to_string(&json!([source,platform]))?;
        let cached=self.releases.lock().await.get(&key).filter(|(at,_)|at.elapsed()<std::time::Duration::from_secs(6*3600)).map(|(_,candidate)|candidate.clone());
        let mut candidate=if payload["force"]!=true {cached}else{None};
        if candidate.is_none() {let found=crate::plugin_releases::find(&self.client,&source,&platform).await?;self.releases.lock().await.insert(key,(std::time::Instant::now(),found.clone()));candidate=Some(found);}
        let mut candidate=candidate.unwrap();
        if let Some(state) = existing.as_ref() {
            if candidate.as_ref().is_some_and(|c| {
                state.installed_versions.contains(&c.version)
                    || semver::Version::parse(&c.version).ok()
                        <= semver::Version::parse(&state.manifest.version).ok()
            }) {
                candidate = None;
            }
        }
        if method == "plugins.checkUpdate" {
            return Ok(json!({"update":candidate}));
        }
        let candidate = candidate.ok_or(HostError::InvalidPayload)?;
        let path = self
            .downloads
            .join(format!("{}.mbplugin", uuid::Uuid::new_v4()));
        let result = async {
            crate::plugin_releases::download(&self.client, &candidate, &path).await?;
            let registry = self.registry.clone();
            let path = path.clone();
            tokio::task::spawn_blocking(move || {
                let registry = registry.lock().map_err(failure)?;
                let manifest = Registry::inspect_manifest(&path).map_err(failure)?;
                if let Ok(old) = registry.get(&manifest.id) {
                    if old.source.as_ref().is_some_and(|s| {
                        s.owner != source.owner || s.repository != source.repository
                    }) {
                        return Err(HostError::InvalidPayload);
                    }
                }
                let state = registry
                    .import_expected(&path, existing.as_ref().map(|s| s.manifest.id.as_str()))
                    .map_err(failure)?;
                Ok(json!(
                    registry
                        .set_subscription(&state.manifest.id, source)
                        .map_err(failure)?
                ))
            })
            .await
            .map_err(failure)?
        }
        .await;
        let _ = tokio::fs::remove_file(path).await;
        result
    }
    pub fn web_assets(&self,id:&str)->Result<(Value,Vec<(String,PathBuf)>),HostError> {let registry=self.registry.lock().map_err(failure)?;let state=registry.get(id).map_err(failure)?;if !state.enabled {return Err(HostError::InvalidPayload);}Ok((json!(state.manifest),registry.assets(id).map_err(failure)?))}
    pub fn require_enabled(&self, id: &str) -> Result<(), HostError> {
        let state = self
            .registry
            .lock()
            .map_err(failure)?
            .get(id)
            .map_err(failure)?;
        if state.enabled {
            Ok(())
        } else {
            Err(HostError::InvalidPayload)
        }
    }
}
