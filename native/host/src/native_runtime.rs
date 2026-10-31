//! Shared native-session facade for UI and plugin SDK callers on every platform.
use crate::{NativeHost,host::HostError};
use serde_json::{Value,json};
use std::sync::{Mutex,atomic::{AtomicBool,AtomicU64,Ordering}};
#[derive(Default)]struct View {nodes:Vec<Value>,edges:Value,active:bool,last:Value,revision:u64,restarting:bool,intent_counter:u64,seek_counter:u64,requested_seek:f64,control_counter:u64,requested_volume:Option<f64>,requested_rate:Option<f64>,requested_visible:Option<bool>}
#[derive(Default)]struct Playback {nodes:Vec<Value>,edges:Value,source:Option<String>,open:Option<Value>,last:Value}
pub(crate) struct NativeRuntime {bridge:Mutex<Option<Value>>,client:reqwest::Client,playback:tokio::sync::Mutex<Playback>,view:Mutex<View>,generation:AtomicU64,open_intent:AtomicU64,desired:AtomicBool,task_requests:Mutex<std::collections::BTreeMap<(String,String),Value>>,restart_tasks:Mutex<Vec<(String,Value)>>,restart_done:tokio::sync::Notify}
impl NativeRuntime {
    pub fn new()->Result<Self,HostError> {Ok(Self {bridge:Mutex::new(None),client:reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).build().map_err(error)?,playback:tokio::sync::Mutex::new(Playback::default()),view:Mutex::new(View::default()),generation:AtomicU64::new(1),open_intent:AtomicU64::new(0),desired:AtomicBool::new(false),task_requests:Mutex::new(Default::default()),restart_tasks:Mutex::new(Vec::new()),restart_done:tokio::sync::Notify::new()})}
    pub fn execution_generation(&self)->u64 {self.generation.load(Ordering::Acquire)}
    fn check_execution(&self,payload:&Value)->Result<(),HostError> {if payload["_executionGeneration"].as_u64().is_some_and(|generation|generation!=self.execution_generation()) {Err(HostError::Media("EXECUTION_REPLACED".into()))}else{Ok(())}}
    pub fn set_bridge(&self,bridge:Value)->Result<(),HostError> {
        let url=bridge["url"].as_str().ok_or(HostError::InvalidPayload)?;let parsed=reqwest::Url::parse(url).map_err(error)?;
        if parsed.scheme()!="http" || parsed.host_str()!=Some("127.0.0.1") || bridge["token"].as_str().is_none() {return Err(HostError::InvalidPayload);}
        *self.bridge.lock().unwrap()=Some(bridge);Ok(())
    }
    async fn call(&self,method:&str,mut payload:Value)->Result<Value,HostError> {
        if method.starts_with("nativePlayer.") && payload.is_object() {payload["coordinated"]=json!(true);}
        let bridge=self.bridge.lock().unwrap().clone().ok_or_else(||HostError::Media("MEDIA_RUNTIME_UNAVAILABLE".into()))?;
        let response=self.client.post(bridge["url"].as_str().unwrap()).bearer_auth(bridge["token"].as_str().unwrap()).json(&json!({"method":method,"payload":payload})).send().await.map_err(error)?.error_for_status().map_err(error)?;
        let response:Value=response.json().await.map_err(error)?;
        if !response["error"].is_null() {return Err(HostError::Media(response["error"].as_str().unwrap_or("MEDIA_RUNTIME_FAILED").into()));}Ok(response["result"].clone())
    }
    pub async fn connect_control(&self,host:Value)->Result<Value,HostError> {self.call("nativePlayer.configureControlProxy",json!({"url":host["controlUrl"],"token":host["token"],"executionGeneration":self.execution_generation()})).await}
    pub async fn active(&self)->bool {
        let snapshot=self.call("nativePlayer.snapshot",json!({})).await;
        if snapshot.as_ref().is_ok_and(|snapshot|!matches!(snapshot["state"].as_str(),Some("idle"|"ended"))) {return true;}
        self.call("nativeTasks.summary",json!({})).await.is_ok_and(|summary|summary["active"].as_u64().unwrap_or(0)>0)
    }
    pub async fn dispatch(&self,host:&NativeHost,method:&str,payload:Value)->Result<Value,HostError> {
        self.check_execution(&payload)?;
        if !["nativePlayer.open","nativePlayer.snapshot","nativePlayer.getGraph","nativePlayer.play","nativePlayer.pause","nativePlayer.stop","nativePlayer.seek","nativePlayer.volume","nativePlayer.rate","nativePlayer.setNodes","nativePlayer.setGraph","nativePlayer.visibility","nativePlayer.diagnostics","nativePlayer.metrics","nativePlayer.reportOutputFailure"].contains(&method) {return Err(HostError::MethodNotFound);}
        if method=="nativePlayer.metrics" {return self.call(method,payload).await;}
        if method=="nativePlayer.reportOutputFailure" {let error=payload["error"].as_str().ok_or(HostError::InvalidPayload)?;return self.call("nativePlayer.outputFailed",json!({"error":error})).await;}
        {
            let mut view=self.view.lock().unwrap();
            if matches!(method,"nativePlayer.play"|"nativePlayer.pause"|"nativePlayer.open"|"nativePlayer.stop") {view.intent_counter+=1;self.desired.store(match method {"nativePlayer.play"=>true,"nativePlayer.open"=>payload["autoplay"].as_bool().unwrap_or(true),_=>false},Ordering::Release);}
            if method=="nativePlayer.seek" {let position=payload["positionMs"].as_f64().filter(|position|position.is_finite() && *position>=0.0).ok_or(HostError::InvalidPayload)?;view.seek_counter+=1;view.requested_seek=position;}
            if matches!(method,"nativePlayer.volume"|"nativePlayer.rate"|"nativePlayer.visibility") {
                match method {
                    "nativePlayer.volume"=>view.requested_volume=Some(payload["volume"].as_f64().filter(|v|v.is_finite() && (0.0..=1.0).contains(v)).ok_or(HostError::InvalidPayload)?),
                    "nativePlayer.rate"=>view.requested_rate=Some(payload["rate"].as_f64().filter(|v|v.is_finite() && (0.5..=2.0).contains(v)).ok_or(HostError::InvalidPayload)?),
                    _=>view.requested_visible=Some(payload["visible"].as_bool().ok_or(HostError::InvalidPayload)?),
                }view.control_counter+=1;
            }
            if view.restarting {
                if matches!(method,"nativePlayer.volume"|"nativePlayer.rate"|"nativePlayer.visibility") {if method=="nativePlayer.volume" {view.last["volume"]=payload["volume"].clone();}if method=="nativePlayer.rate" {view.last["rate"]=payload["rate"].clone();}return Ok(view.last.clone());}
                if method=="nativePlayer.snapshot" {return Ok(view.last.clone());}
                if method=="nativePlayer.stop" {self.open_intent.fetch_add(1,Ordering::AcqRel);view.active=false;view.last["desired"]=json!("paused");view.last["state"]=json!("idle");return Ok(view.last.clone());}
                if matches!(method,"nativePlayer.play"|"nativePlayer.pause") {view.last["desired"]=json!(if self.desired.load(Ordering::Acquire) {"playing"}else{"paused"});view.last["state"]=json!(if self.desired.load(Ordering::Acquire) {"buffering"}else{"paused"});return Ok(view.last.clone());}
                if method=="nativePlayer.seek" {view.last["positionMs"]=payload["positionMs"].clone();return Ok(view.last.clone());}
            }
        }
        if matches!(method,"nativePlayer.open"|"nativePlayer.setGraph"|"nativePlayer.setNodes") {self.wait_restart().await;self.check_execution(&payload)?;}
        if method=="nativePlayer.getGraph" {let state=self.view.lock().unwrap();return Ok(json!({"nodes":state.nodes,"edges":state.edges,"graphRevision":state.revision,"source":self.source_request(&state)}));}
        if method=="nativePlayer.snapshot" {
            let mut result=self.call(method,payload).await?;let mut state=self.view.lock().unwrap();
            if result["epoch"]==0 && state.active {let mut failed=state.last.clone();failed["state"]=json!("error");failed["error"]=json!("MEDIA_WORKER_RESTARTED");return Ok(failed);}
            result["nodes"]=json!(state.nodes);result["edges"]=state.edges.clone();result["graphRevision"]=json!(state.revision);result["contentIdentity"]=state.last["contentIdentity"].clone();state.last=result.clone();return Ok(result);
        }
        if matches!(method,"nativePlayer.play"|"nativePlayer.pause") {
            self.desired.store(method=="nativePlayer.play",Ordering::Release);return self.call(method,payload).await;
        }
        if method=="nativePlayer.open" {
            let intent=self.open_intent.fetch_add(1,Ordering::AcqRel)+1;self.desired.store(payload["autoplay"].as_bool().unwrap_or(true),Ordering::Release);
            let initial=self.call("nativePlayer.snapshot",json!({})).await?;
            if initial["error"].as_str().is_some_and(|error|error.starts_with("NATIVE_CALL_TIMEOUT:") || error.contains("WorkTimeout(")) {return Err(HostError::Media("MEDIA_RUNTIME_RESTART_REQUIRED".into()));}
            let intent_revision=initial["intentRevision"].clone();let seek_revision=initial["seekRevision"].clone();
            let source=host.prepare_native_source(&payload).await?;
            let operation=async {
                self.check_execution(&payload)?;
                let (mut chosen,edges)={let state=self.playback.lock().await;(payload["nodes"].as_array().cloned().unwrap_or_else(||state.nodes.clone()),payload.get("edges").cloned().unwrap_or(Value::Null))};
                normalize(&mut chosen);
                let resolved=host.plugins.dispatch("plugins.resolveNodes",json!({"nodes":chosen,"edges":edges})).await?;
                let mut state=self.lock_playback().await;self.check_execution(&payload)?;if self.open_intent.load(Ordering::Acquire)!=intent {return Err(HostError::Media("PLAYBACK_OPEN_SUPERSEDED".into()));}
                let mut request=source.clone();request["positionMs"]=payload.get("positionMs").cloned().unwrap_or(json!(0));request["autoplay"]=json!(self.desired.load(Ordering::Acquire));request["intentRevision"]=intent_revision;request["seekRevision"]=seek_revision;request["nodes"]=resolved["nodes"].clone();request["edges"]=edges.clone();request["graphRevision"]=json!(self.view.lock().unwrap().revision+1);
                let mut result=self.call(method,request.clone()).await?;let previous=state.source.replace(source["sourceId"].as_str().ok_or(HostError::InvalidPayload)?.into());state.open=Some(request);state.nodes=chosen;state.edges=edges;
                result["nodes"]=json!(state.nodes);result["edges"]=state.edges.clone();result["selection"]=source["selection"].clone();state.last=result.clone();self.publish(&state,&result,true);drop(state);
                if let Some(source)=previous {host.release_native_source(&source);}Ok(result)
            }.await;
            if operation.is_err() {if let Some(source)=source["sourceId"].as_str() {host.release_native_source(source);}}return operation;
        }
        if method=="nativePlayer.stop" {self.open_intent.fetch_add(1,Ordering::AcqRel);self.desired.store(false,Ordering::Release);}
        if matches!(method,"nativePlayer.volume"|"nativePlayer.rate"|"nativePlayer.seek"|"nativePlayer.visibility") {return self.call(method,payload).await;}
        let mut state=self.lock_playback().await;self.check_execution(&payload)?;
        if matches!(method,"nativePlayer.setNodes"|"nativePlayer.setGraph") {
            let mut chosen=payload["nodes"].as_array().ok_or(HostError::InvalidPayload)?.clone();normalize(&mut chosen);let edges=payload.get("edges").cloned().unwrap_or(Value::Null);
            let previous=self.view.lock().unwrap().revision;
            if payload["expectedRevision"].as_u64().is_some_and(|expected|expected!=previous) {return Err(HostError::Media("GRAPH_REVISION_CONFLICT".into()));}
            let resolved=host.plugins.dispatch("plugins.resolveNodes",json!({"nodes":chosen,"edges":edges})).await?;
            let mut result=if state.open.is_some() {self.call(method,json!({"nodes":resolved["nodes"],"edges":edges,"expectedRevision":previous,"graphRevision":previous+1})).await?}else{self.call("nativePlayer.snapshot",json!({})).await?};
            result["graphRevision"]=json!(previous+1);
            state.nodes=chosen;state.edges=edges;let edges=state.edges.clone();if let Some(open)=state.open.as_mut() {open["nodes"]=resolved["nodes"].clone();open["edges"]=edges;open["graphRevision"]=result["graphRevision"].clone();}
            result["nodes"]=json!(state.nodes);result["edges"]=state.edges.clone();state.last=result.clone();self.publish(&state,&result,true);return Ok(result);
        }
        let result=self.call(method,payload).await?;
        if !result["state"].is_string() {return Ok(result);}
        if method=="nativePlayer.stop" {if let Some(source)=state.source.take() {host.release_native_source(&source);}state.open=None;}
        state.last=result.clone();self.publish(&state,&result,false);Ok(result)
    }
    async fn lock_playback(&self)->tokio::sync::MutexGuard<'_,Playback> {
        loop {self.wait_restart().await;let guard=self.playback.lock().await;if !self.view.lock().unwrap().restarting {return guard;}drop(guard);}
    }
    async fn wait_restart(&self) {
        loop {let waiting=self.restart_done.notified();tokio::pin!(waiting);waiting.as_mut().enable();if !self.view.lock().unwrap().restarting {return;}waiting.await;}
    }
    pub async fn prepare_restart(&self,host:&NativeHost,exclude:Option<&str>,mutation:&Value)->Result<Value,HostError> {
        let state=self.playback.lock().await;
        if mutation["method"]=="plugins.uninstall" && state.edges.is_array() && state.nodes.iter().any(|node|node["pluginId"]==mutation["payload"]["id"]) {return Err(HostError::Media("GRAPH_EDIT_REQUIRED: disconnect the plugin explicitly before uninstalling it".into()));}
        let (intent,seek)={let view=self.view.lock().unwrap();if view.restarting {return Err(HostError::Media("MEDIA_RESTART_IN_PROGRESS".into()));}(view.intent_counter,view.seek_counter)};
        let before=self.call("nativePlayer.snapshot",json!({})).await?;
        let snapshot=if before["error"].as_str().is_some_and(|error|error.starts_with("NATIVE_CALL_TIMEOUT:") || error.contains("WorkTimeout(")) {before}else{self.call("nativePlayer.suspendForRestart",json!({})).await?};
        {
            let mut view=self.view.lock().unwrap();let identity=view.last["contentIdentity"].clone();view.last=snapshot;
            if view.seek_counter>seek {view.last["positionMs"]=json!(view.requested_seek);}
            if view.intent_counter==intent {self.desired.store(view.last["userDesired"]=="playing",Ordering::Release);}
            view.last["desired"]=json!(if self.desired.load(Ordering::Acquire) {"playing"}else{"paused"});view.last["state"]=json!(if self.desired.load(Ordering::Acquire) {"buffering"}else{"paused"});view.last["contentIdentity"]=identity;view.last["graphState"]=json!("restarting");view.last["waitingReasons"]=json!(["runtimeRestart"]);view.last["waitReason"]=json!("正在重新加载插件");view.restarting=true;
        }
        let generation=self.generation.fetch_add(1,Ordering::AcqRel)+1;host.plugins.set_execution_generation(generation);
        let jobs=self.call("nativeTasks.quiesce",json!({})).await?;
        let restore={let saved=self.task_requests.lock().unwrap();let mut restore=Vec::new();
            for job in jobs["items"].as_array().into_iter().flatten() {if let (Some(plugin),Some(id))=(job["pluginId"].as_str(),job["jobId"].as_str()) {if Some(plugin)!=exclude {if let Some(request)=saved.get(&(plugin.into(),id.into())) {restore.push((plugin.into(),request.clone()));}}}}restore};
        let deadline=tokio::time::Instant::now()+std::time::Duration::from_secs(30);
        loop {let summary=self.call("nativeTasks.summary",json!({})).await?;if summary["active"].as_u64().unwrap_or(0)==0 || tokio::time::Instant::now()>=deadline {break;}tokio::time::sleep(std::time::Duration::from_millis(100)).await;}
        *self.restart_tasks.lock().unwrap()=restore;Ok(json!({"prepared":true,"snapshot":self.view.lock().unwrap().last}))
    }
    pub async fn restore_restart(&self,host:&NativeHost)->Result<Value,HostError> {
        host.release_plugin_sources();
        // Rebuild the whole compatible group after a process restart, even when
        // the changed plugin was not present in the current graph.
        let mut state=self.playback.lock().await;
        let active=self.view.lock().unwrap().active;
        if active {
            if let Some(open)=state.open.as_mut() {
                let raw=self.call("nativePlayer.snapshot",json!({})).await?;
                open["autoplay"]=json!(false);open["positionMs"]=self.view.lock().unwrap().last["positionMs"].clone();
                open["intentRevision"]=raw["intentRevision"].clone();open["seekRevision"]=raw["seekRevision"].clone();
                self.call("nativePlayer.open",open.clone()).await?;
            }
        }else {state.open=None;if let Some(source)=state.source.take() {host.release_native_source(&source);}}
        // Gated commands update the view. Commit the gate only while its input
        // counters still match the state just restored to the new process.
        loop {
            let (intent,seek,controls,playing,position,active,volume,rate,visible)={let view=self.view.lock().unwrap();(view.intent_counter,view.seek_counter,view.control_counter,self.desired.load(Ordering::Acquire),view.last["positionMs"].as_f64().unwrap_or(0.0),view.active,view.requested_volume.or_else(||view.last["volume"].as_f64()),view.requested_rate.or_else(||view.last["rate"].as_f64()),view.requested_visible)};
            if let Some(volume)=volume {self.call("nativePlayer.volume",json!({"volume":volume})).await?;}
            if let Some(rate)=rate {self.call("nativePlayer.rate",json!({"rate":rate})).await?;}
            if let Some(visible)=visible {self.call("nativePlayer.visibility",json!({"visible":visible})).await?;}
            let raw=self.call("nativePlayer.snapshot",json!({})).await?;
            let restored=if active {
                if (raw["positionMs"].as_f64().unwrap_or(0.0)-position).abs()>0.5 {self.call("nativePlayer.restorePosition",json!({"positionMs":position,"expectedRevision":raw["seekRevision"]})).await?;}
                self.call("nativePlayer.restoreIntent",json!({"playing":playing,"expectedRevision":raw["intentRevision"]})).await?
            }else {self.call("nativePlayer.stop",json!({})).await?};
            let mut view=self.view.lock().unwrap();
            if view.intent_counter!=intent || view.seek_counter!=seek || view.control_counter!=controls {continue;}
            if !active {state.open=None;if let Some(source)=state.source.take() {host.release_native_source(&source);}}
            let identity=view.last["contentIdentity"].clone();view.last=restored;view.last["nodes"]=json!(state.nodes);view.last["edges"]=state.edges.clone();view.last["graphRevision"]=json!(view.revision);view.last["contentIdentity"]=identity;view.restarting=false;break;
        }
        drop(state);self.restart_done.notify_waiters();
        let requests=std::mem::take(&mut *self.restart_tasks.lock().unwrap());let mut errors=Vec::new();
        for (plugin,request) in requests {if host.plugins.require_enabled(&plugin).is_ok() {if let Err(error)=self.task(host,&plugin,"plugin.tasks.start",request).await {errors.push(json!({"pluginId":plugin,"error":error.to_string()}));}}}
        Ok(json!({"restored":true,"taskErrors":errors}))
    }
    pub async fn abandon_playback(&self,host:&NativeHost) {let mut state=self.playback.lock().await;state.open=None;if let Some(source)=state.source.take() {host.release_native_source(&source);}self.view.lock().unwrap().active=false;}
    pub fn abort_restart(&self,error:&str) {let mut view=self.view.lock().unwrap();view.restarting=false;view.last["state"]=json!("error");view.last["error"]=json!(error);drop(view);self.restart_done.notify_waiters();}
    fn source_request(&self,view:&View)->Value {
        if !view.active {return Value::Null;}
        let identity=&view.last["contentIdentity"];if identity.is_null() {return Value::Null;}
        json!({"videoId":identity["videoId"],"partId":identity["partId"],"quality":identity["selection"]["videoQuality"],"audioQuality":identity["selection"]["audioQuality"]})
    }
    fn publish(&self,state:&Playback,result:&Value,changed:bool) {
        let mut view=self.view.lock().unwrap();view.nodes=state.nodes.clone();view.edges=state.edges.clone();view.active=state.open.is_some();view.last=result.clone();if let Some(open)=&state.open {view.last["contentIdentity"]=open["contentIdentity"].clone();}
        if changed {view.revision=result["graphRevision"].as_u64().unwrap_or(view.revision+1);}
    }
    pub async fn task(&self,host:&NativeHost,id:&str,method:&str,request:Value)->Result<Value,HostError> {
        self.check_execution(&request)?;
        let action=method.strip_prefix("plugin.tasks.").ok_or(HostError::MethodNotFound)?;
        if action=="start" {self.wait_restart().await;self.check_execution(&request)?;}
        let _admission=if action=="start" {Some(self.lock_playback().await)}else{None};
        self.check_execution(&request)?;
        let mut payload=request.clone();payload["pluginId"]=json!(id);
        if action=="start" {
            let resolved=host.plugins.dispatch("plugins.resolveTask",json!({"id":id,"kind":request["kind"]})).await?;
            payload=json!({"pluginId":id,"jobId":request["jobId"].as_str().map(str::to_owned).unwrap_or_else(||uuid::Uuid::new_v4().to_string()),"kind":request["kind"],"path":resolved["path"],"dependencies":resolved["dependencies"],"config":resolved["config"],"request":request.get("parameters").cloned().unwrap_or(json!({}))});
        }
        self.check_execution(&request)?;
        if action=="start" {let mut saved=request.clone();if let Some(object)=saved.as_object_mut() {object.remove("_executionGeneration");}saved["jobId"]=payload["jobId"].clone();self.task_requests.lock().unwrap().entry((id.into(),payload["jobId"].as_str().unwrap().into())).or_insert(saved);}
        let result=self.call(&format!("nativeTasks.{action}"),payload).await?;
        if action=="forget" {if let Some(job)=request["jobId"].as_str() {self.task_requests.lock().unwrap().remove(&(id.into(),job.into()));}}
        Ok(result)
    }
    pub async fn mutate_plugin(&self,host:&NativeHost,method:&str,payload:Value)->Result<Value,HostError> {
        let id=payload["id"].as_str().ok_or(HostError::InvalidPayload)?.to_owned();let mut state=self.playback.lock().await;
        let operation=self.open_intent.load(Ordering::Acquire);
        let affected=state.open.is_some() && state.nodes.iter().any(|node|node["pluginId"]==id);
        let removing=method=="plugins.uninstall" || method=="plugins.setEnabled" && payload["enabled"]==false;
        if affected && removing && state.edges.is_array() {return Err(HostError::Media("GRAPH_EDIT_REQUIRED: disconnect the plugin explicitly before disabling it".into()));}
        if (removing || method=="plugins.activatePending") && self.bridge.lock().unwrap().is_some() {
            self.call("nativeTasks.cancelPlugin",json!({"pluginId":id})).await?;
            loop {let jobs=self.call("nativeTasks.list",json!({"pluginId":id})).await?;if !jobs["items"].as_array().is_some_and(|items|items.iter().any(|job|matches!(job["state"].as_str(),Some("queued"|"running"|"cancelling")))) {break;}tokio::time::sleep(std::time::Duration::from_millis(100)).await;}
        }
        if self.view.lock().unwrap().restarting {
            let result=host.plugins.dispatch(method,payload).await?;
            if removing {state.nodes.retain(|node|node["pluginId"]!=id);}
            let resolved=host.plugins.dispatch("plugins.resolveNodes",json!({"nodes":state.nodes,"edges":state.edges})).await?;
            let edges=state.edges.clone();if let Some(open)=state.open.as_mut() {open["nodes"]=resolved["nodes"].clone();open["edges"]=edges;}
            let mut view=self.view.lock().unwrap();view.nodes=state.nodes.clone();view.edges=state.edges.clone();
            return Ok(result);
        }
        if !affected {return host.plugins.dispatch(method,payload).await;}
        let mut snapshot=self.call("nativePlayer.snapshot",json!({})).await?;
        if snapshot["epoch"]==0 {let view=self.view.lock().unwrap();let revision=snapshot["intentRevision"].clone();let seek=snapshot["seekRevision"].clone();snapshot=view.last.clone();snapshot["intentRevision"]=revision;snapshot["seekRevision"]=seek;}
        self.call("nativePlayer.suspend",json!({})).await?;
        let result:Result<Value,HostError>=async {
            let result=host.plugins.dispatch(method,payload).await?;if removing {state.nodes.retain(|node|node["pluginId"]!=id);}
            let resolved=host.plugins.dispatch("plugins.resolveNodes",json!({"nodes":state.nodes,"edges":state.edges})).await?;
            let edges=state.edges.clone();let restart_position={let view=self.view.lock().unwrap();view.restarting.then(||view.last["positionMs"].clone())};let open=state.open.as_mut().unwrap();open["nodes"]=resolved["nodes"].clone();open["edges"]=edges;open["positionMs"]=restart_position.unwrap_or_else(||snapshot["positionMs"].clone());open["autoplay"]=if self.view.lock().unwrap().restarting {json!(false)}else{snapshot["desired"].clone().as_str().map(|desired|json!(desired=="playing")).unwrap_or(json!(false))};open["intentRevision"]=snapshot["intentRevision"].clone();open["seekRevision"]=snapshot["seekRevision"].clone();
            if self.open_intent.load(Ordering::Acquire)!=operation {state.open=None;if let Some(source)=state.source.take() {host.release_native_source(&source);}return Ok(result);}
            let snapshot=self.call("nativePlayer.open",open.clone()).await?;self.publish(&state,&snapshot,false);Ok(result)
        }.await;
        if let Err(error)=&result {let _=self.call("nativePlayer.outputFailed",json!({"error":error.to_string()})).await;}result
    }
}
fn error(error:impl std::fmt::Display)->HostError {HostError::Media(format!("MEDIA_RUNTIME:{error}"))}

fn normalize(nodes:&mut [Value]) {for node in nodes {if node.is_object() && node["instanceId"].as_str().is_none() {node["instanceId"]=json!(uuid::Uuid::new_v4().to_string());}}}
