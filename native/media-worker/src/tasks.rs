use crate::frames::Services;
use miaobb_media_platform::decoder::{CancelToken,Decoder};
use miaobb_plugin_contracts::*;
use miaobb_plugin_host::task::TaskPlugin;
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::{collections::{BTreeMap,VecDeque},ffi::{CStr,CString,c_char,c_void},path::Path,sync::{Arc,Condvar,Mutex,atomic::{AtomicBool,AtomicUsize,Ordering}},thread};

#[derive(Clone,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Start {pub plugin_id:String,pub job_id:String,pub kind:String,pub path:String,#[serde(default)]pub dependencies:Vec<String>,pub config:Value,#[serde(default)]pub request:Value}
#[derive(Clone,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Status {pub plugin_id:String,pub job_id:String,pub kind:String,pub state:String,pub progress:Value,pub result:Value,pub error:Option<String>}
struct Job {status:Mutex<Status>,cancelled:AtomicBool,counted:AtomicBool,controls:Mutex<BTreeMap<usize,CancelToken>>,next_source:AtomicUsize}
struct Work {notifications:crate::engine::Notifications,queue:Mutex<VecDeque<(Arc<Job>,Start)>>,available:Condvar,stopped:AtomicBool,active:AtomicUsize,running:AtomicUsize}
pub struct Tasks {jobs:Mutex<BTreeMap<(String,String),Arc<Job>>>,work:Arc<Work>}
impl Tasks {
    pub fn new(notifications:crate::engine::Notifications)->Self {
        let cpus=thread::available_parallelism().map_or(2,usize::from);let work=Arc::new(Work {notifications,queue:Mutex::new(VecDeque::new()),available:Condvar::new(),stopped:AtomicBool::new(false),active:AtomicUsize::new(0),running:AtomicUsize::new(0)});
        for _ in 0..(cpus/2).clamp(1,4) {let work=work.clone();thread::spawn(move || {
            #[cfg(unix)]unsafe {libc::setpriority(libc::PRIO_PROCESS,0,10);}
            loop {
                let mut queue=work.queue.lock().unwrap();while queue.is_empty() && !work.stopped.load(Ordering::Acquire) {queue=work.available.wait(queue).unwrap();}
                if work.stopped.load(Ordering::Acquire) {return;}let (job,request)=queue.pop_front().unwrap();drop(queue);
                {let mut status=job.status.lock().unwrap();if job.cancelled.load(Ordering::Acquire) {drop(status);finish_count(&job,&work);continue;}status.state="running".into();}
                work.running.fetch_add(1,Ordering::Relaxed);
                let completion_config=request.config.clone();let completion_kind=request.kind.clone();
                let result=execute(&job,request);let mut status=job.status.lock().unwrap();
                if job.cancelled.load(Ordering::Acquire) {status.state="cancelled".into();}
                else if let Err(error)=result {status.state="failed".into();status.error=Some(error);}else{status.state="completed".into();}
                drop(status);work.running.fetch_sub(1,Ordering::Relaxed);finish_count(&job,&work);publish_completion(&completion_config,&completion_kind);
            }
        });}
        Self {jobs:Mutex::new(BTreeMap::new()),work}
    }
    pub fn dispatch(&self,method:&str,payload:Value)->Result<Value,String> {
        let id=||payload["pluginId"].as_str().ok_or("MISSING_PLUGIN_ID");
        match method {
            "nativeTasks.listAll"=>Ok(json!({"items":self.jobs.lock().unwrap().values().map(|job|job.status.lock().unwrap().clone()).collect::<Vec<_>>()})),
            "nativeTasks.summary"=>Ok(json!({"active":self.work.active.load(Ordering::Relaxed),"running":self.work.running.load(Ordering::Relaxed)})),
            "nativeTasks.start"=>self.start(serde_json::from_value(payload).map_err(|e|e.to_string())?).map(|status|json!(status)),
            "nativeTasks.list"=>{let id=id()?;Ok(json!({"items":self.jobs.lock().unwrap().values().filter_map(|job|{let status=job.status.lock().unwrap();(status.plugin_id==id).then(||status.clone())}).collect::<Vec<_>>()}))},
            "nativeTasks.quiesce"=>{
                self.work.stopped.store(true,Ordering::Release);let jobs=self.jobs.lock().unwrap();let pending=jobs.values().filter_map(|job|{let status=job.status.lock().unwrap();active(&status.state).then(||status.clone())}).collect::<Vec<_>>();
                for job in jobs.values() {cancel(job,&self.work);}drop(jobs);self.work.available.notify_all();Ok(json!({"items":pending}))
            },
            "nativeTasks.cancelAll"=>{for job in self.jobs.lock().unwrap().values() {cancel(job,&self.work);}Ok(json!({"cancelled":true}))},
            "nativeTasks.cancel"|"nativeTasks.cancelPlugin"=>{
                let id=id()?;let job_id=payload["jobId"].as_str();
                for ((plugin,key),job) in self.jobs.lock().unwrap().iter() {if plugin==id && (method=="nativeTasks.cancelPlugin" || Some(key.as_str())==job_id) {cancel(job,&self.work);}}
                Ok(json!({"cancelled":true}))
            },
            "nativeTasks.forget"=>{let key=(id()?.to_owned(),payload["jobId"].as_str().ok_or("MISSING_JOB_ID")?.to_owned());let mut jobs=self.jobs.lock().unwrap();if jobs.get(&key).is_some_and(|job|active(&job.status.lock().unwrap().state)) {return Err("TASK_STILL_RUNNING".into());}jobs.remove(&key);Ok(json!({"removed":true}))},
            _=>Err("METHOD_NOT_FOUND".into()),
        }
    }
    fn start(&self,request:Start)->Result<Status,String> {
        if self.work.stopped.load(Ordering::Acquire) {return Err("TASK_RUNTIME_SUSPENDING".into());}
        if request.job_id.is_empty() || request.job_id.len()>128 {return Err("INVALID_JOB_ID".into());}
        let key=(request.plugin_id.clone(),request.job_id.clone());let status=Status {plugin_id:request.plugin_id.clone(),job_id:request.job_id.clone(),kind:request.kind.clone(),state:"queued".into(),progress:Value::Null,result:Value::Null,error:None};
        let job=Arc::new(Job {status:Mutex::new(status.clone()),cancelled:AtomicBool::new(false),counted:AtomicBool::new(true),controls:Mutex::new(BTreeMap::new()),next_source:AtomicUsize::new(1)});
        {let mut jobs=self.jobs.lock().unwrap();if self.work.stopped.load(Ordering::Acquire) {return Err("TASK_RUNTIME_SUSPENDING".into());}if jobs.get(&key).is_some_and(|old|active(&old.status.lock().unwrap().state)) {return Err("TASK_ALREADY_RUNNING".into());}self.work.active.fetch_add(1,Ordering::Relaxed);jobs.insert(key,job.clone());self.work.queue.lock().unwrap().push_back((job,request));}
        self.work.available.notify_one();crate::engine::notify(&self.work.notifications);Ok(status)
    }
}
fn publish_completion(config:&Value,kind:&str) {
    let Some(base)=config["hostBridge"]["url"].as_str() else {return;};let Some(id)=config["pluginId"].as_str() else {return;};let Some(token)=config["hostBridge"]["token"].as_str() else {return;};
    static CLIENT:std::sync::OnceLock<reqwest::blocking::Client>=std::sync::OnceLock::new();
    let client=CLIENT.get_or_init(||reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(5)).build().expect("task completion client"));
    let _=client.post(format!("{base}/{id}")).bearer_auth(token).header("x-miaobb-execution",config["hostBridge"]["executionGeneration"].as_u64().unwrap_or(0)).json(&json!({"method":"plugin.events.publish","payload":{"topic":format!("tasks.{kind}")}})).send();
}
fn active(state:&str)->bool {matches!(state,"queued"|"running"|"cancelling")}
fn finish_count(job:&Job,work:&Work) {if job.counted.swap(false,Ordering::AcqRel) {work.active.fetch_sub(1,Ordering::Relaxed);crate::engine::notify(&work.notifications);}}
fn cancel(job:&Job,work:&Work) {
    let mut status=job.status.lock().unwrap();if !active(&status.state) {return;}let queued=status.state=="queued";status.state=if queued {"cancelled"}else{"cancelling"}.into();job.cancelled.store(true,Ordering::Release);drop(status);
    for token in job.controls.lock().unwrap().values() {token.stop();}if queued {finish_count(job,work);}
}
impl Drop for Tasks {fn drop(&mut self) {self.work.stopped.store(true,Ordering::Release);for job in self.jobs.get_mut().unwrap().values() {cancel(job,&self.work);}self.work.available.notify_all();}}
struct TaskMedia {job:Arc<Job>,frames:Arc<Services>,cursors:Mutex<BTreeMap<usize,Box<Cursor>>>}
struct Cursor {decoder:Decoder,audio:bool,source:usize}
// Cursors are exclusively accessed by one plugin task at a time; the registry
// only transfers ownership. Cancellation touches their separate atomic tokens.
unsafe impl Send for Cursor {}
impl Drop for TaskMedia {fn drop(&mut self) {for cursor in self.cursors.get_mut().unwrap().values() {if let Some(token)=self.job.controls.lock().unwrap().remove(&cursor.source) {token.stop();}}}}
fn execute(job:&Arc<Job>,request:Start)->Result<(),String> {
    if job.cancelled.load(Ordering::Acquire) {return Ok(());}
    let mut plugin=TaskPlugin::load(Path::new(&request.path),&request.dependencies).map_err(|e|format!("TASK_LOAD:{e:?}"))?;
    let media=Box::new(TaskMedia {job:job.clone(),frames:Services::new(),cursors:Mutex::new(BTreeMap::new())});let media_context=(&*media as *const TaskMedia).cast_mut().cast();
    let sources=MediaSourceApi {abi_version:ABI_VERSION,struct_size:std::mem::size_of::<MediaSourceApi>() as u32,context:media_context,open:source_open,read:source_read,seek:source_seek,close:source_close};
    let id=CString::new(request.job_id).map_err(|e|e.to_string())?;let kind=CString::new(request.kind).map_err(|e|e.to_string())?;let config=CString::new(request.config.to_string()).unwrap();let payload=CString::new(request.request.to_string()).unwrap();
    let context=TaskContext {struct_size:std::mem::size_of::<TaskContext>() as u32,job_id:id.as_ptr(),kind:kind.as_ptr(),config_json:config.as_ptr(),request_json:payload.as_ptr(),media:media.frames.api(),sources:&sources,context:Arc::as_ptr(job).cast_mut().cast(),cancelled,progress,result};
    unsafe {plugin.execute(&context)}.map_err(|e|format!("TASK_EXECUTION:{e:?}"))
}
unsafe extern "C" fn cancelled(context:*mut c_void)->u32 {unsafe {&*context.cast::<Job>()}.cancelled.load(Ordering::Acquire) as u32}
unsafe fn update(context:*mut c_void,text:*const c_char,is_result:bool)->i32 {
    if text.is_null() {return INVALID_ARGUMENT;}let parsed=unsafe {CStr::from_ptr(text)}.to_bytes();let Ok(value)=serde_json::from_slice::<Value>(parsed) else {return INVALID_ARGUMENT;};
    let mut status=unsafe {&*context.cast::<Job>()}.status.lock().unwrap();if is_result {status.result=value;}else{status.progress=value;}OK
}
unsafe extern "C" fn progress(context:*mut c_void,text:*const c_char)->i32 {unsafe {update(context,text,false)}}
unsafe extern "C" fn result(context:*mut c_void,text:*const c_char)->i32 {unsafe {update(context,text,true)}}
unsafe extern "C" fn source_open(context:*mut c_void,url:*const c_char,kind:u32,rate:u32,channels:u32,out:*mut *mut c_void)->i32 {
    if url.is_null() || out.is_null() || ![MEDIA_AUDIO,MEDIA_VIDEO].contains(&kind) {return INVALID_ARGUMENT;}
    let owner=unsafe {&*context.cast::<TaskMedia>()};let source=owner.job.next_source.fetch_add(1,Ordering::Relaxed);let token=CancelToken::new(1);
    {let mut controls=owner.job.controls.lock().unwrap();if owner.job.cancelled.load(Ordering::Acquire) {return END;}controls.insert(source,token.clone());}
    let Ok(url)=unsafe {CStr::from_ptr(url)}.to_str() else {owner.job.controls.lock().unwrap().remove(&source);return INVALID_ARGUMENT;};
    match Decoder::controlled(url,kind==MEDIA_AUDIO,rate,channels,token,1) {
        Ok(decoder)=>{let mut cursor=Box::new(Cursor {decoder,audio:kind==MEDIA_AUDIO,source});let handle=(&mut *cursor as *mut Cursor) as usize;owner.cursors.lock().unwrap().insert(handle,cursor);unsafe {*out=handle as *mut c_void;}OK},
        Err(error)=>{owner.job.controls.lock().unwrap().remove(&source);error.0},
    }
}
unsafe extern "C" fn source_read(context:*mut c_void,cursor:*mut c_void,out:*mut MediaHandle)->i32 {
    if cursor.is_null() || out.is_null() {return INVALID_ARGUMENT;}let owner=unsafe {&*context.cast::<TaskMedia>()};
    // Take the cursor out before blocking I/O; cancellation never waits for a
    // registry mutex held by a source read.
    let Some(mut entry)=owner.cursors.lock().unwrap().remove(&(cursor as usize)) else {return INVALID_ARGUMENT;};
    let decoded=(|| {
        if entry.audio {let mut values=Vec::with_capacity(8192);let info=entry.decoder.read_audio_into(&mut values).map_err(|e|e.0)?;let Some(info)=info else {return Ok(None);};let pts=((info.pts_us as i128*info.sample_rate as i128+500_000)/1_000_000) as i64;owner.frames.audio(values,pts,1,info.sample_rate,info.channels).map(Some).map_err(|_|INTERNAL_ERROR)}
        else {entry.decoder.read_video().map_err(|e|e.0)?.map(|frame|owner.frames.video(frame,1).map_err(|_|INTERNAL_ERROR)).transpose()}
    })();owner.cursors.lock().unwrap().insert(cursor as usize,entry);
    match decoded {Ok(Some(frame))=>{unsafe {*out=frame.into_raw();}OK},Ok(None)=>END,Err(code)=>code}
}
unsafe extern "C" fn source_seek(context:*mut c_void,cursor:*mut c_void,position:i64)->i32 {
    if cursor.is_null() || position<0 {return INVALID_ARGUMENT;}let owner=unsafe {&*context.cast::<TaskMedia>()};let Some(mut entry)=owner.cursors.lock().unwrap().remove(&(cursor as usize)) else {return INVALID_ARGUMENT;};
    let result=entry.decoder.seek(position);owner.cursors.lock().unwrap().insert(cursor as usize,entry);result.map_or_else(|e|e.0,|_|OK)
}
unsafe extern "C" fn source_close(context:*mut c_void,cursor:*mut c_void) {if !cursor.is_null() {let owner=unsafe {&*context.cast::<TaskMedia>()};let entry=owner.cursors.lock().unwrap().remove(&(cursor as usize));if let Some(entry)=entry {if let Some(token)=owner.job.controls.lock().unwrap().remove(&entry.source) {token.stop();}drop(entry);}}}
