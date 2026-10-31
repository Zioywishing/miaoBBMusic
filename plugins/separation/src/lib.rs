//! Independent native plugin. Uses only the public C ABI and its own resources.
mod inference;
mod processor;
mod tasks;
mod migration;
mod scheduler;
use miaobb_plugin_contracts::*;
use processor::{Input,Output,Worker};
use std::{ffi::{c_void,CStr,CString},path::PathBuf,sync::{atomic::Ordering,mpsc::{self,TryRecvError,TrySendError}}};

thread_local! {static LAST_ERROR:std::cell::RefCell<CString>=std::cell::RefCell::new(CString::default());}
pub(crate) fn set_error(error:&str) {LAST_ERROR.with(|last|*last.borrow_mut()=CString::new(error.replace('\0',"")).unwrap());}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn miaobb_last_error_v1(pointer:*mut c_void)->*const std::ffi::c_char {if pointer.is_null() {LAST_ERROR.with(|last|last.borrow().as_ptr())}else{unsafe {instance(pointer)}.error.as_ptr()}}

struct Instance {worker:Worker,mixed:bool,epoch:u64,error:CString,gains:[f32;2],applied:[f32;2],primary:Option<(Vec<f32>,i64,u64)>,events:Vec<ParameterEvent>}
unsafe fn instance<'a>(pointer:*mut c_void)->&'a mut Instance {unsafe {&mut *pointer.cast::<Instance>()}}
unsafe extern "C" fn create(config:*const AudioNodeConfig,out:*mut *mut c_void)->i32 {
    if config.is_null() || out.is_null() {return INVALID_ARGUMENT;}
    let config=unsafe {&*config};
    if config.format.sample_rate!=48000 || config.format.channels!=2 {return UNSUPPORTED;}
    let run=||->Result<Instance,String> {
        let settings:serde_json::Value=serde_json::from_str(unsafe {CStr::from_ptr(config.config_json)}.to_str().map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        let assets=PathBuf::from(settings["assetsDirectory"].as_str().ok_or("MISSING_ASSETS_DIRECTORY")?);
        let models=PathBuf::from(settings["modelsDirectory"].as_str().ok_or("MISSING_MODELS_DIRECTORY")?);
        let cache=PathBuf::from(settings["cacheDirectory"].as_str().ok_or("MISSING_CACHE_DIRECTORY")?);
        let name=settings["instance"]["model"].as_str().or_else(||settings["settings"]["model"].as_str()).unwrap_or("UVR_MDXNET_KARA_2.onnx");
        if name.contains('/') || name.contains('\\') {return Err("INVALID_MODEL_NAME".into());}
        let mixed=unsafe {CStr::from_ptr(config.node_id)}.to_bytes()==b"mix";
        let callback=config.wake;let context=config.wake_context as usize;
        let model=if models.join(name).is_file() {models.join(name)}else{assets.join("models").join(name)};
        let worker=Worker::start(model,assets,cache,false,move ||unsafe {callback(context as *mut c_void)})?;
        Ok(Instance {worker,mixed,epoch:0,error:CString::default(),gains:[1.0,0.0],applied:[1.0,0.0],primary:None,events:Vec::new()})
    };
    match run() {Ok(value)=>{unsafe {*out=Box::into_raw(Box::new(value)).cast();}OK},Err(error)=>{set_error(&error);INTERNAL_ERROR}}
}
unsafe extern "C" fn ports(pointer:*mut c_void,out:*mut AudioPorts)->i32 {if pointer.is_null() || out.is_null() {return INVALID_ARGUMENT;}unsafe {*out=AudioPorts {inputs:1,outputs:if instance(pointer).mixed {1}else{2}};}OK}
unsafe extern "C" fn parameter(pointer:*mut c_void,key:u32,value:f64)->i32 {
    if pointer.is_null() || !value.is_finite() || value<0.0 || value>4.0 || key>2 {return INVALID_ARGUMENT;}
    let state=unsafe {instance(pointer)};
    if key<2 {state.gains[key as usize]=value as f32;}else{state.worker.cache_enabled.store(value!=0.0,Ordering::Release);}OK
}
unsafe extern "C" fn submit(pointer:*mut c_void,input:*const AudioInput)->i32 {
    if pointer.is_null() || input.is_null() {return INVALID_ARGUMENT;}
    let state=unsafe {instance(pointer)};let input=unsafe {&*input};
    if input.epoch!=state.epoch || input.port!=0 || input.channels!=2 || input.sample_rate!=48000 {return INVALID_ARGUMENT;}
    if input.flags&AUDIO_EOS==0 && (input.data.is_null() || input.frames>262144) {return INVALID_ARGUMENT;}
    let frame=input.flags&AUDIO_EOS==0;
    if frame && state.worker.queued.load(Ordering::Acquire)>=4 {return AGAIN;}
    if frame {state.worker.queued.fetch_add(1,Ordering::Release);}
    let packet=if input.flags&AUDIO_EOS!=0 {Input::End(input.epoch)}else {Input::Frame {samples:unsafe {std::slice::from_raw_parts(input.data,input.frames as usize*2)}.to_vec(),pts:input.pts_frames,epoch:input.epoch}};
    match state.worker.input.try_send(packet) {Ok(())=>OK,Err(TrySendError::Full(_))=>{if frame {state.worker.queued.fetch_sub(1,Ordering::Release);}AGAIN},Err(_)=>{if frame {state.worker.queued.fetch_sub(1,Ordering::Release);}INTERNAL_ERROR}}
}
struct Held {samples:Vec<f32>}
unsafe extern "C" fn receive(pointer:*mut c_void,out:*mut AudioOutput)->i32 {
    if pointer.is_null() || out.is_null() {return INVALID_ARGUMENT;}let state=unsafe {instance(pointer)};
    loop {match state.worker.output.try_recv() {
        Ok(Output::Frame {mut samples,pts,epoch,port})=>{
            if state.mixed {
                if port==0 {if state.primary.is_some() {return INTERNAL_ERROR;}state.primary=Some((samples,pts,epoch));continue;}
                let Some((mut primary,start,generation))=state.primary.take() else {return INTERNAL_ERROR;};
                if port!=1 || pts!=start || epoch!=generation || samples.len()!=primary.len() {return INTERNAL_ERROR;}
                let count=primary.len()/2;
                for frame in 0..count {
                    let time=(pts+frame as i64)*1_000_000/48000;
                    while state.events.first().is_some_and(|event|event.effective_us<=time) {let event=state.events.remove(0);if event.epoch==epoch {state.gains[event.key as usize]=event.value as f32;}}
                    for i in 0..2 {let delta=state.gains[i]-state.applied[i];state.applied[i]+=delta.clamp(-1.0/240.0,1.0/240.0);}
                    let gains=state.applied;
                    for channel in 0..2 {let index=frame*2+channel;primary[index]=primary[index]*gains[0]+samples[index]*gains[1];}
                }
                samples=primary;
            }
            let held=Box::new(Held {samples});let data=held.samples.as_ptr();let frames=(held.samples.len()/2) as u32;
            unsafe {*out=AudioOutput {data,frames,channels:2,sample_rate:48000,port:if state.mixed {0}else{port},epoch,pts_frames:pts,token:Box::into_raw(held).cast()};}return OK;
        },Ok(Output::End)=>return if state.primary.is_none() {END}else{INTERNAL_ERROR},Ok(Output::Failed(error))=>{state.error=CString::new(error.replace('\0',"")).unwrap();return INTERNAL_ERROR;},
        Err(TryRecvError::Empty)=>return AGAIN,Err(_)=>return INTERNAL_ERROR,
    }}
}
unsafe extern "C" fn release(_pointer:*mut c_void,token:*mut c_void) {if !token.is_null() {drop(unsafe {Box::from_raw(token.cast::<Held>())});}}
unsafe extern "C" fn reset(pointer:*mut c_void,epoch:u64)->i32 {
    let state=unsafe {instance(pointer)};state.worker.epoch.store(epoch,Ordering::Release);
    let (ack,done)=mpsc::sync_channel(1);
    if state.worker.input.send(Input::Reset(epoch,ack)).is_err() || done.recv().is_err() {return INTERNAL_ERROR;}
    while state.worker.output.try_recv().is_ok() {}state.primary=None;state.events.clear();state.applied=state.gains;state.epoch=epoch;OK
}
unsafe extern "C" fn destroy(pointer:*mut c_void) {if !pointer.is_null() {drop(unsafe {Box::from_raw(pointer.cast::<Instance>())});}}
// The ABI descriptor is immutable; its function pointers have process lifetime.
struct Descriptor(AudioNodeApi);unsafe impl Sync for Descriptor {}
static API:Descriptor=Descriptor(AudioNodeApi {abi_version:ABI_VERSION,struct_size:std::mem::size_of::<AudioNodeApi>() as u32,create,ports,set_parameter:parameter,submit,receive,release_output:release,reset,destroy});
#[unsafe(no_mangle)]
pub extern "C" fn miaobb_audio_node_v1()->*const AudioNodeApi {&API.0}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn miaobb_parameter_event_v1(pointer:*mut c_void,event:*const ParameterEvent)->i32 {
    if pointer.is_null() || event.is_null() {return INVALID_ARGUMENT;}
    let event=unsafe {*event};if event.struct_size<std::mem::size_of::<ParameterEvent>() as u32 || !event.value.is_finite() || event.value<0.0 || event.value>4.0 || event.key>2 {return INVALID_ARGUMENT;}
    let state=unsafe {instance(pointer)};if event.epoch!=state.epoch {return INVALID_ARGUMENT;}
    if event.key==2 {state.worker.cache_enabled.store(event.value!=0.0,Ordering::Release);return OK;}
    // Coalesce future slider values for the same key; already audible output is
    // immutable. Gains are applied when stems leave this plugin, after inference.
    state.events.retain(|old|old.key!=event.key || old.effective_us<event.effective_us);
    state.events.push(event);state.events.sort_by_key(|event|event.effective_us);OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn miaobb_work_status_v1(pointer:*mut c_void,out:*mut WorkStatus)->i32 {
    if pointer.is_null() || out.is_null() {return INVALID_ARGUMENT;}let state=unsafe {instance(pointer)};let activity=&state.worker.activity;let kind=activity.state.load(Ordering::Acquire);let started=activity.started.load(Ordering::Relaxed);
    unsafe {*out=WorkStatus {struct_size:std::mem::size_of::<WorkStatus>() as u32,state:kind,progress:activity.progress.load(Ordering::Relaxed),elapsed_us:processor::monotonic_us().saturating_sub(started),budget_us:120_000_000};}OK
}
