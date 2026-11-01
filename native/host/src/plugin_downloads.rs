//! Generic transfer jobs in the requesting plugin's private storage.
use crate::host::HostError;
use miaobb_plugin_packages::registry::Registry;
use serde::Serialize;
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use std::{collections::HashMap,path::PathBuf,sync::{Arc,Mutex}};
use tokio::{io::AsyncWriteExt,sync::Notify};

#[derive(Clone,Serialize)]
#[serde(rename_all="camelCase")]
struct Progress {task_id:String,status:String,downloaded:u64,total:Option<u64>,error:Option<String>}
struct Job {owner:String,cancel:Arc<Notify>,progress:Arc<Mutex<Progress>>,done:Option<tokio::task::JoinHandle<()>>}
pub(crate) struct Downloads {registry:Arc<Mutex<Registry>>,client:reqwest::Client,jobs:Mutex<HashMap<String,Job>>}
fn failure(error:impl std::fmt::Display)->HostError {HostError::Storage(error.to_string())}
impl Downloads {
    pub fn new(registry:Arc<Mutex<Registry>>,client:reqwest::Client)->Self {Self {registry,client,jobs:Mutex::new(HashMap::new())}}
    pub async fn dispatch(&self,method:&str,payload:Value)->Result<Value,HostError> {
        let owner=payload["id"].as_str().ok_or(HostError::InvalidPayload)?.to_owned();let request=&payload["request"];
        if method=="plugin.download.start" {
            let target=self.registry.lock().map_err(failure)?.private_path(&owner,request["area"].as_str().unwrap_or("data"),request["path"].as_str().ok_or(HostError::InvalidPayload)?).map_err(|e|failure(format!("{e:?}")))?;
            let url=reqwest::Url::parse(request["url"].as_str().ok_or(HostError::InvalidPayload)?).map_err(failure)?;
            if !["https","http"].contains(&url.scheme()) {return Err(HostError::InvalidPayload);}
            let expected=request["sha256"].as_str().map(str::to_owned);let size=request["size"].as_u64();
            let id=uuid::Uuid::new_v4().to_string();let temp=self.registry.lock().map_err(failure)?.private_path(&owner,"temp",&format!("download-{id}.partial")).map_err(|e|failure(format!("{e:?}")))?;
            let progress=Arc::new(Mutex::new(Progress {task_id:id.clone(),status:"running".into(),downloaded:0,total:size,error:None}));
            let cancel=Arc::new(Notify::new());let state=progress.clone();let signal=cancel.clone();let client=self.client.clone();
            let done=tokio::spawn(async move {
                let result=tokio::select! {biased;
                    _=signal.notified()=>Err("CANCELLED".to_owned()),
                    value=transfer(client,url,&target,&temp,expected,size,state.clone())=>value,
                };
                let mut state=state.lock().unwrap();match result {Ok(())=>state.status="completed".into(),Err(error)=>{state.status=if error=="CANCELLED" {"cancelled"}else{"failed"}.into();state.error=Some(error);}}
                let _=std::fs::remove_file(temp);
            });
            self.jobs.lock().map_err(failure)?.insert(id.clone(),Job {owner,cancel,progress,done:Some(done)});
            return Ok(json!({"taskId":id}));
        }
        let id=request["taskId"].as_str().ok_or(HostError::InvalidPayload)?;
        let mut jobs=self.jobs.lock().map_err(failure)?;let job=jobs.get_mut(id).filter(|j|j.owner==owner).ok_or(HostError::InvalidPayload)?;
        match method {
            "plugin.download.get"=>Ok(json!(*job.progress.lock().map_err(failure)?)),
            "plugin.download.cancel"=>{job.cancel.notify_one();Ok(json!({"requested":true}))},
            "plugin.download.forget"=>{if job.progress.lock().map_err(failure)?.status=="running" {return Err(HostError::TaskRunning);}jobs.remove(id);Ok(json!({"removed":true}))},
            _=>Err(HostError::MethodNotFound),
        }
    }
    pub async fn stop_for(&self,owner:&str)->Result<(),HostError> {
        let handles={let mut jobs=self.jobs.lock().map_err(failure)?;jobs.values_mut().filter(|j|j.owner==owner).filter_map(|job|{job.cancel.notify_one();job.done.take()}).collect::<Vec<_>>()};
        for handle in handles {let _=handle.await;}Ok(())
    }
}
async fn transfer(client:reqwest::Client,url:reqwest::Url,target:&PathBuf,temp:&PathBuf,expected:Option<String>,size:Option<u64>,progress:Arc<Mutex<Progress>>)->Result<(),String> {
    let mut response=client.get(url).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    if let Some(parent)=temp.parent() {tokio::fs::create_dir_all(parent).await.map_err(|e|e.to_string())?;}
    let mut file=tokio::fs::File::create(temp).await.map_err(|e|e.to_string())?;let mut hash=Sha256::new();let mut downloaded=0;
    progress.lock().unwrap().total=size.or(response.content_length());
    while let Some(chunk)=response.chunk().await.map_err(|e|e.to_string())? {
        downloaded+=chunk.len() as u64;if size.is_some_and(|size|downloaded>size) {return Err("DOWNLOAD_SIZE_MISMATCH".into());}
        file.write_all(&chunk).await.map_err(|e|e.to_string())?;if expected.is_some() {hash.update(&chunk);}progress.lock().unwrap().downloaded=downloaded;
    }
    if size.is_some_and(|size|size!=downloaded) || expected.is_some_and(|expected|expected!=format!("{:x}",hash.finalize())) {return Err("DOWNLOAD_INTEGRITY_MISMATCH".into());}
    file.flush().await.map_err(|e|e.to_string())?;drop(file);
    if let Some(parent)=target.parent() {tokio::fs::create_dir_all(parent).await.map_err(|e|e.to_string())?;}
    tokio::fs::rename(temp,target).await.map_err(|e|e.to_string())?;Ok(())
}
