use crate::host::HostError;
use miaobb_plugin_host::registry::{Registry, Subscription};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub(crate) struct PluginService {
    generation:Arc<std::sync::atomic::AtomicU64>,registry: Arc<Mutex<Registry>>,
    client: reqwest::Client,
    downloads: PathBuf,
    transfers:crate::plugin_downloads::Downloads,
    host_bridge:Mutex<Option<Value>>,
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
        let platform = if cfg!(all(target_os = "android", target_arch = "aarch64")) {
            "android-arm64"
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            "linux-x64"
        } else if cfg!(target_os = "windows") {
            "windows-x64"
        } else {
            "unsupported"
        };
        let downloads = data.join("plugin-downloads");
        std::fs::create_dir_all(&downloads).map_err(failure)?;
        let client = reqwest::Client::builder()
            .user_agent("miaoBBMusic-plugin-host/1")
            .build()
            .map_err(failure)?;
        let registry=Arc::new(Mutex::new(
                Registry::new(data.join("plugins"), platform).map_err(failure)?,
            ));
        Ok(Self {
            generation:Arc::new(std::sync::atomic::AtomicU64::new(1)),transfers:crate::plugin_downloads::Downloads::new(registry.clone(),client.clone()),
            host_bridge:Mutex::new(None),
            releases:tokio::sync::Mutex::new(Default::default()),
            registry,
            client,
            downloads,
        })
    }
    pub fn set_execution_generation(&self,generation:u64) {self.generation.store(generation,std::sync::atomic::Ordering::Release);if let Some(bridge)=self.host_bridge.lock().unwrap().as_mut() {bridge["executionGeneration"]=json!(generation);}}
    pub fn bridge(&self)->Value {self.host_bridge.lock().unwrap().clone().unwrap_or(Value::Null)}
    pub fn set_bridge(&self,bridge:Value) {*self.host_bridge.lock().unwrap()=Some(bridge);}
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
        let registry = self.registry.clone();let execution=self.generation.clone();
        let bridge=self.host_bridge.lock().map_err(failure)?.clone();
        let method = method.to_owned();
        // File extraction and cold metadata operations never occupy the media worker.
        tokio::task::spawn_blocking(move || {
            let registry = registry.lock().map_err(failure)?;
            if payload["executionGeneration"].as_u64().is_some_and(|generation|generation!=execution.load(std::sync::atomic::Ordering::Acquire)) {return Err(HostError::Media("EXECUTION_REPLACED".into()));}
            match method.as_str() {
                "plugins.requireEnabled"=>{
                    if !registry.get(id(&payload)?).map_err(failure)?.enabled {return Err(HostError::InvalidPayload);}
                    Ok(json!({"enabled":true}))
                },
                "plugins.resolveNodes"=>{
                    let mut nodes=Vec::new();
                    for selection in payload["nodes"].as_array().ok_or(HostError::InvalidPayload)? {
                        let id=selection["pluginId"].as_str().ok_or(HostError::InvalidPayload)?;
                        if id=="$host" {
                            let interface=selection["nodeId"].as_str().ok_or(HostError::InvalidPayload)?;if !["mix","compose"].contains(&interface) {return Err(HostError::InvalidPayload);}
                            let parameters=selection.get("parameters").cloned().unwrap_or_else(||json!({}));let count=parameters.as_object().ok_or(HostError::InvalidPayload)?.keys().filter_map(|key|key.parse::<usize>().ok()).max().map_or(2,|key|(key+1).max(2));if count>32 {return Err(HostError::InvalidPayload);}
                            let kind=if interface=="mix" {"audio"}else{"video"};let ports=json!({"inputs":(0..count).map(|index|json!({"id":format!("input{index}"),"kind":kind})).collect::<Vec<_>>(),"outputs":[{"id":"output","kind":kind}]});
                            nodes.push(json!({"id":id,"path":"","instanceId":selection["instanceId"],"interface":interface,"parameters":parameters,"config":{"nodePorts":ports}}));continue;
                        }
                        let state=registry.get(id).map_err(failure)?;
                        let node=selection["nodeId"].as_str().ok_or(HostError::InvalidPayload)?;
                        let descriptor=state.manifest.nodes.iter().find(|n|n.id==node && ["streaming-audio","audio-node","media-node"].contains(&n.interface.as_str())).ok_or(HostError::InvalidPayload)?;
                        if !state.enabled {return Err(HostError::InvalidPayload);}
                        let mut config=registry.runtime_config(id).map_err(failure)?;
                        config["pluginId"]=json!(id);config["hostBridge"]=json!(bridge);if let Some(ports)=&descriptor.ports {config["nodePorts"]=json!(ports);}config["instance"]=selection.get("configuration").cloned().unwrap_or(json!({}));
                        nodes.push(json!({"id":id,"nodeId":node,"interface":descriptor.interface,"latencyUs":descriptor.latency_us,"historyUs":descriptor.history_us,"config":config,"dependencies":registry.libraries(id).map_err(failure)?,"instanceId":selection.get("instanceId").cloned().unwrap_or_else(||json!(format!("{}:{}:{}",id,node,nodes.len()))),"path":registry.native_entry(id).map_err(failure)?,"parameters":selection.get("parameters").cloned().unwrap_or_else(||json!({}))}));
                    }
                    let mut conflicts=std::collections::BTreeMap::new();
                    for node in &nodes {let Some(plugin)=node["id"].as_str().filter(|id|*id!="$host") else {continue;};let state=registry.get(plugin).map_err(failure)?;if let Some(target)=state.manifest.targets.iter().find(|target|target.platform==registry.platform()) {for conflict in &target.runtime_conflicts {if let Some(previous)=conflicts.insert(conflict.clone(),plugin.to_owned()) {if previous!=plugin {return Err(HostError::Media(format!("EXECUTION_GROUP_CONFLICT:{conflict}:{previous}:{plugin}")));}}}}}
                    let configs:Vec<miaobb_plugin_host::audio_graph::NodeConfig>=serde_json::from_value(json!(nodes))?;
                    let edges:Option<Vec<miaobb_plugin_host::audio_graph::Edge>>=serde_json::from_value(payload.get("edges").cloned().unwrap_or(Value::Null))?;
                    miaobb_plugin_host::declared_graph::validate(&configs,edges.as_deref()).map_err(failure)?;
                    Ok(json!({"nodes":configs}))
                },
                "plugins.resolveTask"=>{
                    let id=id(&payload)?;let state=registry.get(id).map_err(failure)?;let kind=payload["kind"].as_str().ok_or(HostError::InvalidPayload)?;
                    if !state.enabled || !state.manifest.tasks.iter().any(|task|task.id==kind && task.abi==1) {return Err(HostError::InvalidPayload);}
                    let mut config=registry.runtime_config(id).map_err(failure)?;config["pluginId"]=json!(id);config["hostBridge"]=json!(bridge);
                    Ok(json!({"config":config,"path":registry.native_entry(id).map_err(failure)?,"dependencies":registry.libraries(id).map_err(failure)?}))
                },
                "plugins.backgroundTasks"=>Ok(json!({"items":registry.list().map_err(failure)?.into_iter().filter(|plugin|plugin.enabled).flat_map(|plugin|plugin.manifest.background_tasks.into_iter().map(move |task|json!({"pluginId":plugin.manifest.id,"kind":task.kind,"triggers":task.triggers}))).collect::<Vec<_>>()})),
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
