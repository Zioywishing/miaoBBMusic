use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::{HostConfig, NativeHost};

struct RuntimeHost {
    runtime: tokio::runtime::Runtime,
    host: Arc<NativeHost>,
    config: HostConfig,
}

#[derive(Default)]
struct HostRegistry {
    handles: HashMap<u64, Arc<RuntimeHost>>,
    pools: HashMap<std::path::PathBuf, Weak<RuntimeHost>>,
}
static HOSTS: OnceLock<Mutex<HostRegistry>> = OnceLock::new();
// Serialize construction, never request dispatch. A second Flutter/service
// owner must acquire the same runtime instead of creating another producer.
static CREATE_LOCK: Mutex<()> = Mutex::new(());
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

struct AsyncRequest {
    owner: u64,
    response: Arc<Mutex<Option<String>>>,
    abort: tokio::task::AbortHandle,
}
static REQUESTS: OnceLock<Mutex<HashMap<u64, AsyncRequest>>> = OnceLock::new();
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
fn requests() -> &'static Mutex<HashMap<u64, AsyncRequest>> {
    REQUESTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn hosts() -> &'static Mutex<HostRegistry> {
    HOSTS.get_or_init(|| Mutex::new(HostRegistry::default()))
}
fn register(host: Arc<RuntimeHost>) -> u64 {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    hosts()
        .lock()
        .expect("FFI host registry poisoned")
        .handles
        .insert(handle, host);
    handle
}

#[unsafe(no_mangle)]
/// Creates a Native Host and returns its opaque handle.
///
/// # Safety
///
/// `config_json` must point to a valid, NUL-terminated UTF-8 string for the
/// duration of this call.
pub unsafe extern "C" fn miaobb_host_create(config_json: *const c_char) -> u64 {
    if config_json.is_null() {
        return 0;
    }
    let config_text = match unsafe { CStr::from_ptr(config_json) }.to_str() {
        Ok(value) => value,
        Err(_) => return 0,
    };
    let mut config: HostConfig = match serde_json::from_str(config_text) {
        Ok(value) => value,
        Err(_) => return 0,
    };
    if std::fs::create_dir_all(&config.data_dir).is_err() {
        return 0;
    }
    config.data_dir = match config.data_dir.canonicalize() {
        Ok(path) => path,
        Err(_) => return 0,
    };
    let _creation = CREATE_LOCK.lock().expect("FFI construction lock poisoned");
    let existing = hosts()
        .lock()
        .expect("FFI host registry poisoned")
        .pools
        .get(&config.data_dir)
        .and_then(Weak::upgrade);
    if let Some(existing) = existing {
        if existing.config != config {
            return 0;
        }
        return register(existing);
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(value) => value,
        Err(_) => return 0,
    };
    let host = match runtime.block_on(NativeHost::new(config.clone())) {
        Ok(value) => value,
        Err(_) => return 0,
    };
    let host = Arc::new(RuntimeHost {
        runtime,
        host,
        config,
    });
    hosts()
        .lock()
        .expect("FFI host registry poisoned")
        .pools
        .insert(host.config.data_dir.clone(), Arc::downgrade(&host));
    register(host)
}

#[unsafe(no_mangle)]
/// Dispatches one Hybrid envelope through an existing Native Host.
///
/// # Safety
///
/// `request_json` must point to a valid, NUL-terminated UTF-8 string for the
/// duration of this call. The returned pointer must be released exactly once
/// with [`miaobb_host_free_string`].
pub unsafe extern "C" fn miaobb_host_request(
    handle: u64,
    request_json: *const c_char,
) -> *mut c_char {
    if request_json.is_null() {
        return std::ptr::null_mut();
    }
    let request = match unsafe { CStr::from_ptr(request_json) }.to_str() {
        Ok(value) => value,
        Err(_) => return std::ptr::null_mut(),
    };
    let runtime_host = hosts()
        .lock()
        .expect("FFI host registry poisoned")
        .handles
        .get(&handle)
        .cloned();
    let Some(runtime_host) = runtime_host else {
        return std::ptr::null_mut();
    };
    let response = runtime_host
        .runtime
        .block_on(runtime_host.host.handle_envelope_json(request));
    CString::new(response).map_or(std::ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
/// Releases a response allocated by [`miaobb_host_request`].
///
/// # Safety
///
/// `value` must either be null or a pointer returned by
/// [`miaobb_host_request`] that has not already been released.
pub unsafe extern "C" fn miaobb_host_free_string(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn miaobb_host_destroy(handle: u64) {
    let removed = {
        let mut registry = hosts().lock().expect("FFI host registry poisoned");
        let removed = registry.handles.remove(&handle);
        requests()
            .lock()
            .expect("FFI request registry poisoned")
            .retain(|_, request| {
                if request.owner == handle {
                    request.abort.abort();
                    false
                } else {
                    true
                }
            });
        removed
    };
    // Runtime shutdown must not hold the registry lock used by another owner.
    drop(removed);
    hosts()
        .lock()
        .expect("FFI host registry poisoned")
        .pools
        .retain(|_, host| host.strong_count() > 0);
}

#[unsafe(no_mangle)]
/// A platform execution host can retain a runtime independently of its UI owner.
/// Invalid or already-released handles return zero. Each retain needs a destroy.
pub extern "C" fn miaobb_host_retain(handle: u64) -> u64 {
    let host = hosts()
        .lock()
        .expect("FFI host registry poisoned")
        .handles
        .get(&handle)
        .cloned();
    host.map_or(0, register)
}

#[unsafe(no_mangle)]
/// Starts a bounded asynchronous envelope request. Zero means rejected admission.
/// It does not block the Dart isolate while media resolution runs.
///
/// # Safety
/// `request_json` must be a valid NUL-terminated UTF-8 string during the call.
pub unsafe extern "C" fn miaobb_host_request_start(handle:u64,request_json:*const c_char)->u64 {unsafe {start_request(handle,request_json,None)}}

/// Event-driven Dart API. The VM function pointer remains valid until all
/// requests for this handle have been cancelled/destroyed. PostCObject copies
/// the primitive object graph; no response allocation crosses its return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn miaobb_host_request_start_port(handle:u64,request_json:*const c_char,port:i64,post:*const std::ffi::c_void)->u64 {
    if port==0 || post.is_null() {return 0;}unsafe {start_request(handle,request_json,Some((port,post as usize)))}
}
unsafe fn start_request(handle:u64,request_json:*const c_char,notification:Option<(i64,usize)>)->u64 {
    if request_json.is_null() {
        return 0;
    }
    let request = match unsafe { CStr::from_ptr(request_json) }.to_str() {
        Ok(value) if value.len() <= 1024 * 1024 => value.to_owned(),
        _ => return 0,
    };
    // Hold the handle registry until admission is registered, so destroy cannot
    // miss a newly admitted request. No request awaits while holding this lock.
    let registry = hosts().lock().expect("FFI host registry poisoned");
    let Some(runtime_host) = registry.handles.get(&handle) else {
        return 0;
    };
    let mut pending = requests().lock().expect("FFI request registry poisoned");
    if pending
        .values()
        .filter(|request| request.owner == handle)
        .count()
        >= 32
    {
        return 0;
    }
    let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
    let response = Arc::new(Mutex::new(None));
    let completed = response.clone();
    // Capture only NativeHost, never its Runtime owner: Runtime destruction must
    // not happen from inside one of its own asynchronous tasks.
    let host = runtime_host.host.clone();
    let task = runtime_host.runtime.spawn(async move {
        let envelope = match tokio::time::timeout(std::time::Duration::from_secs(60), host.handle_envelope_json(&request)).await {
            Ok(value) => value,
            Err(_) => {
                let input: serde_json::Value = serde_json::from_str(&request).unwrap_or_default();
                serde_json::json!({"requestId":input["requestId"],"protocolVersion":input["protocolVersion"],"error":{"code":"NATIVE_REQUEST_TIMEOUT","category":"internal","traceId":format!("native-timeout-{id}"),"message":"Native request timed out","retryable":false},"resultJson":null}).to_string()
            }
        };
        if let Some((port,post))=notification {
            // Serialize final notification with cancellation/handle teardown.
            let mut pending=requests().lock().expect("FFI request registry poisoned");
            if pending.get(&id).is_some_and(|request|request.owner==handle) {post_to_dart(port,post,id,&envelope);pending.remove(&id);}
        }else{*completed.lock().expect("FFI response poisoned") = Some(envelope);}
    });
    pending.insert(
        id,
        AsyncRequest {
            owner: handle,
            response,
            abort: task.abort_handle(),
        },
    );
    id
}

#[unsafe(no_mangle)]
/// Takes a completed response once; null means pending, missing, or wrong owner.
/// The returned string uses the same free function as the synchronous API.
pub extern "C" fn miaobb_host_request_poll(handle: u64, id: u64) -> *mut c_char {
    let mut pending = requests().lock().expect("FFI request registry poisoned");
    let Some(request) = pending.get(&id).filter(|request| request.owner == handle) else {
        return std::ptr::null_mut();
    };
    let result = request
        .response
        .lock()
        .expect("FFI response poisoned")
        .take();
    let Some(response) = result else {
        return std::ptr::null_mut();
    };
    pending.remove(&id);
    CString::new(response).map_or(std::ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
pub extern "C" fn miaobb_host_request_cancel(handle: u64, id: u64) {
    let mut pending = requests().lock().expect("FFI request registry poisoned");
    if pending
        .get(&id)
        .is_some_and(|request| request.owner == handle)
        && let Some(request) = pending.remove(&id)
    {
        request.abort.abort();
    }
}


#[cfg(target_os="android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_AppHostService_nativeAcquire(mut env:jni::JNIEnv,_class:jni::objects::JClass,config:jni::objects::JString)->jni::sys::jlong {
    let Ok(config)=env.get_string(&config) else {return 0;};let Ok(config)=CString::new(config.to_bytes()) else {return 0;};unsafe {miaobb_host_create(config.as_ptr()) as i64}
}
#[cfg(target_os="android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_AppHostService_nativeRelease(_env:jni::JNIEnv,_class:jni::objects::JClass,handle:jni::sys::jlong) {miaobb_host_destroy(handle as u64);}
#[cfg(target_os="android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_AppHostService_nativeConditions(mut env:jni::JNIEnv,_class:jni::objects::JClass,handle:jni::sys::jlong,state:jni::objects::JString) {
    let Ok(text)=env.get_string(&state) else {return;};let Ok(value)=serde_json::from_slice::<serde_json::Value>(text.to_bytes()) else {return;};
    if let Some(host)=hosts().lock().unwrap().handles.get(&(handle as u64)).cloned() {host.host.update_platform_state(value);}
}
#[cfg(target_os="android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_AppHostService_nativeActive(_env:jni::JNIEnv,_class:jni::objects::JClass,handle:jni::sys::jlong)->jni::sys::jboolean {
    let owner=hosts().lock().unwrap().handles.get(&(handle as u64)).cloned();
    owner.is_some_and(|owner|owner.runtime.block_on(owner.host.runtime_active())) as u8
}

// Dart SDK dart_native_api.h: versioned Dart_CObject union, 64-bit supported
// platforms. We use only Int64, String and Array. VM copies strings on posting.
#[repr(C)]#[derive(Clone,Copy)]struct DartArray {length:isize,values:*mut *mut DartObject}
#[repr(C)]union DartValue {integer:i64,text:*const c_char,array:DartArray,_alignment:[u64;5]}
#[repr(C)]struct DartObject {kind:i32,value:DartValue}
fn post_to_dart(port:i64,address:usize,id:u64,response:&str) {
    let Ok(text)=CString::new(response) else {return;};
    let mut request=DartObject {kind:3,value:DartValue {integer:id as i64}};let mut response=DartObject {kind:5,value:DartValue {text:text.as_ptr()}};
    let mut values=[&mut request as *mut DartObject,&mut response as *mut DartObject];let mut message=DartObject {kind:6,value:DartValue {array:DartArray {length:2,values:values.as_mut_ptr()}}};
    let post:unsafe extern "C" fn(i64,*mut DartObject)->bool=unsafe {std::mem::transmute(address)};let _=unsafe {post(port,&mut message)};
}
