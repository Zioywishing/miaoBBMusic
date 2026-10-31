mod engine;
pub mod protocol;
mod readers;
mod frames;
mod frame_factory;
mod group;
mod tasks;
mod control_bridge;
mod metrics;
#[cfg(target_os="android")]
mod android;
#[cfg(target_os="android")]
mod android_output;
pub use engine::{Command,Controller,VideoTarget};
use serde_json::{Value,json};

impl Controller {
    pub fn dispatch(&self,method:&str,payload:Value)->Result<Value,String> {
        if method=="nativePlayer.configureControlProxy" {
            let url=reqwest::Url::parse(payload["url"].as_str().ok_or("MISSING_CONTROL_URL")?).map_err(|e|e.to_string())?;
            if url.scheme()!="http" || url.host_str()!=Some("127.0.0.1") || payload["token"].as_str().is_none() {return Err("INVALID_CONTROL_PROXY".into());}
            *self.control_proxy.lock().unwrap()=Some(payload);return Ok(json!({"connected":true}));
        }
        if matches!(method,"nativePlayer.play"|"nativePlayer.pause"|"nativePlayer.seek"|"nativePlayer.stop") && payload["coordinated"]!=true {
            let proxy=self.control_proxy.lock().unwrap().clone();if let Some(proxy)=proxy {
                static CLIENT:std::sync::OnceLock<reqwest::blocking::Client>=std::sync::OnceLock::new();
                let client=CLIENT.get_or_init(||reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(60)).build().expect("native control client"));
                let response:Value=client.post(proxy["url"].as_str().unwrap()).bearer_auth(proxy["token"].as_str().unwrap()).header("x-miaobb-execution",proxy["executionGeneration"].as_u64().unwrap_or(0)).json(&json!({"method":method,"payload":payload})).send().and_then(|response|response.error_for_status()).map_err(|e|e.to_string())?.json().map_err(|e|e.to_string())?;
                if !response["error"].is_null() {return Err(response["error"].as_str().unwrap_or("NATIVE_CONTROL_FAILED").into());}return Ok(response["result"].clone());
            }
        }
        if method=="nativePlayer.metrics" {return Ok(json!({"snapshot":self.snapshot(),"process":metrics::process(),"decoder":{"hardwareReadbackFrames":miaobb_media_platform::decoder::hardware_readback_frames()},"tasks":self.tasks.dispatch("nativeTasks.summary",json!({}))?}));}
        if method=="nativePlayer.runtimeBridge" {return self.runtime_bridge.get().cloned().ok_or_else(||"MEDIA_BRIDGE_NOT_READY".into());}
        if method.starts_with("nativeTasks.") {return self.tasks.dispatch(method,payload);}
        if method=="nativePlayer.restoreIntent" {let command=if payload["playing"].as_bool().ok_or("MISSING_INTENT")? {Command::Play}else{Command::Pause};return self.request_checked(command,Some(payload["expectedRevision"].as_u64().ok_or("MISSING_INTENT_REVISION")?),None).map(|(snapshot,applied)|{let mut result=json!(snapshot);result["applied"]=json!(applied.is_some());result["appliedRevision"]=json!(applied);result});}
        if method=="nativePlayer.restorePosition" {let position=payload["positionMs"].as_f64().filter(|value|value.is_finite() && *value>=0.0).ok_or("INVALID_POSITION")?;return self.request_checked(Command::Seek((position*1000.0) as i64),None,Some(payload["expectedRevision"].as_u64().ok_or("MISSING_SEEK_REVISION")?)).map(|(snapshot,applied)|{let mut result=json!(snapshot);result["applied"]=json!(applied.is_some());result["appliedRevision"]=json!(applied);result});}
        let number=|key:&str|payload[key].as_f64().filter(|x|x.is_finite()).ok_or_else(||format!("INVALID_{key}"));
        let command=match method {
            "nativePlayer.snapshot"=>return serde_json::to_value(self.snapshot()).map_err(|e|e.to_string()),
            "nativePlayer.open"=>Command::Open(serde_json::from_value(payload).map_err(|e|e.to_string())?),
            "nativePlayer.play"=>Command::Play,
            "nativePlayer.pause"=>Command::Pause,
            "nativePlayer.diagnostics"=>Command::Diagnostics(payload["enabled"].as_bool().ok_or("MISSING_DIAGNOSTICS_MODE")?),
            "nativePlayer.audioFocus"=>Command::AudioFocus(payload["allowed"].as_bool().ok_or("MISSING_AUDIO_FOCUS")?),
            "nativePlayer.visibility"=>Command::Visible(payload["visible"].as_bool().ok_or("MISSING_VISIBILITY")?),
            "nativePlayer.stop"=>Command::Stop,
            "nativePlayer.suspendForRestart"=>Command::SuspendForRestart,
            "nativePlayer.suspend"=>Command::Suspend,
            "nativePlayer.outputFailed"=>Command::OutputFailed(payload["error"].as_str().unwrap_or("VIDEO_OUTPUT_FAILED").to_owned()),
            "nativePlayer.surfaceDetached"=>Command::DetachVideo,
            "nativePlayer.seek"=>Command::Seek((number("positionMs")?*1000.0) as i64),
            "nativePlayer.volume"=>Command::Volume(number("volume")?),
            "nativePlayer.rate"=>Command::Rate(number("rate")?),
            "nativePlayer.setNodes" | "nativePlayer.setGraph"=>Command::Nodes(serde_json::from_value(payload["nodes"].clone()).map_err(|e|e.to_string())?,serde_json::from_value(payload["edges"].clone()).map_err(|e|e.to_string())?,payload["expectedRevision"].as_u64(),payload["graphRevision"].as_u64().unwrap_or_else(||self.snapshot().graph_revision+1)),
            #[cfg(target_os="linux")]
            "nativePlayer.configureVideo"=>Command::Video(VideoTarget::Desktop {
                receiver:payload["receiverPath"].as_str().ok_or("MISSING_VIDEO_SOCKET")?.into(),
                local:payload["localPath"].as_str().ok_or("MISSING_VIDEO_SOCKET")?.into(),
            }),
            _=>return Err("METHOD_NOT_FOUND".into()),
        };
        self.request(command).map(|snapshot|json!(snapshot))
    }
}
