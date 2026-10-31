//! Coalesced control-plane invalidations. No media blocks, credentials or logs.
use serde_json::{Value,json};
use std::{collections::BTreeMap,sync::Mutex};
#[derive(Default)]
pub(crate) struct Events {state:Mutex<(u64,BTreeMap<String,u64>,u64)>,changed:tokio::sync::Notify}
impl Events {
    pub fn publish(&self,topic:&str) {let mut state=self.state.lock().unwrap();state.0+=1;let revision=state.0;state.1.insert(topic.into(),revision);if state.1.len()>256 {if let Some(oldest)=state.1.iter().min_by_key(|(_,revision)|**revision).map(|(topic,_)|topic.clone()) {if let Some(revision)=state.1.remove(&oldest) {state.2=state.2.max(revision);}}}drop(state);self.changed.notify_waiters();}
    fn read(&self,after:u64,topics:&[String])->Value {let state=self.state.lock().unwrap();json!({"cursor":state.0,"items":state.1.iter().filter(|(topic,revision)|**revision>after && (topics.is_empty() || topics.contains(topic))).map(|(topic,revision)|json!({"topic":topic,"revision":revision})).collect::<Vec<_>>(),"resnapshot":after>state.0 || after<state.2})}
    pub async fn wait(&self,request:&Value)->Value {
        let after=request["after"].as_u64().unwrap_or(0);let topics=request["topics"].as_array().map(|values|values.iter().filter_map(|value|value.as_str().map(str::to_owned)).collect::<Vec<_>>()).unwrap_or_default();
        let wait=self.changed.notified();tokio::pin!(wait);wait.as_mut().enable();let result=self.read(after,&topics);
        if result["resnapshot"]==true || !result["items"].as_array().unwrap().is_empty() || request["waitMs"]==0 {return result;}
        let _=tokio::time::timeout(std::time::Duration::from_millis(request["waitMs"].as_u64().unwrap_or(25000).min(25000)),wait).await;self.read(after,&topics)
    }
}
