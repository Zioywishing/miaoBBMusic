use crate::{Command,Controller,VideoTarget};
use jni::{JNIEnv,objects::{JClass,JObject,JString},sys::{jlong,jstring}};
use std::{collections::HashMap,ffi::c_void,sync::{Arc,Mutex,OnceLock,atomic::{AtomicI64,Ordering}}};
static CONTROLLERS:OnceLock<Mutex<HashMap<i64,Arc<Controller>>>>=OnceLock::new();
static NEXT:AtomicI64=AtomicI64::new(1);
fn registry()->&'static Mutex<HashMap<i64,Arc<Controller>>> {CONTROLLERS.get_or_init(||Mutex::new(HashMap::new()))}
#[link(name="android")]
unsafe extern "C" {fn ANativeWindow_fromSurface(env:*mut c_void,surface:*mut c_void)->*mut c_void;}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_MediaWorkerService_nativeCreate(env:JNIEnv,service:JObject)->jlong {
    let controller=Controller::new();
    if let (Ok(vm),Ok(service))=(env.get_java_vm(),env.new_global_ref(service)) {let vm=Arc::new(vm);controller.set_notifier(Arc::new(move ||{if let Ok(mut env)=vm.attach_current_thread() {let _=env.call_method(service.as_obj(),"onRuntimeChanged","()V",&[]);}}));}
    let id=NEXT.fetch_add(1,Ordering::Relaxed);registry().lock().unwrap().insert(id,controller);id
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_MediaWorkerService_nativeRequest(mut env:JNIEnv,_class:JClass,id:jlong,request:JString)->jstring {
    let result=(||->Result<serde_json::Value,String> {
        let request:String=env.get_string(&request).map_err(|e|e.to_string())?.into();
        let request:serde_json::Value=serde_json::from_str(&request).map_err(|e|e.to_string())?;
        let controller=registry().lock().unwrap().get(&id).cloned().ok_or("MEDIA_WORKER_CLOSED")?;
        controller.dispatch(request["method"].as_str().unwrap_or(""),request["payload"].clone())
    })();
    let result=match result {Ok(value)=>serde_json::json!({"result":value}),Err(error)=>serde_json::json!({"error":error})};
    env.new_string(result.to_string()).map(|s|s.into_raw()).unwrap_or(std::ptr::null_mut())
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_MediaWorkerService_nativeAttachSurface(mut env:JNIEnv,_class:JClass,id:jlong,surface:JObject) {
    let result=(||->Result<(),String> {
        let controller=registry().lock().unwrap().get(&id).cloned().ok_or("MEDIA_WORKER_CLOSED")?;
        let raw=unsafe {ANativeWindow_fromSurface(env.get_raw().cast(),surface.as_raw().cast())};
        let window=unsafe {miaobb_media_platform::android_video::Window::adopt(raw)}.ok_or("NATIVE_SURFACE_UNAVAILABLE")?;
        controller.request(Command::Video(VideoTarget::Android(window))).map(|_|())
    })();
    if let Err(error)=result {let _=env.throw_new("java/lang/IllegalStateException",error);}
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_MediaWorkerService_nativeClose(_env:JNIEnv,_class:JClass,id:jlong) {registry().lock().unwrap().remove(&id);}
