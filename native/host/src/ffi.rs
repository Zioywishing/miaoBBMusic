use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString, c_char};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::{HostConfig, NativeHost};

struct RuntimeHost {
    runtime: tokio::runtime::Runtime,
    host: Arc<NativeHost>,
    config: HostConfig,
}

impl Drop for RuntimeHost {
    fn drop(&mut self) {
        self.host.stop_separation_runner();
    }
}

#[derive(Default)]
struct HostRegistry {
    handles: HashMap<u64, Arc<RuntimeHost>>,
    pools: HashMap<std::path::PathBuf, Weak<RuntimeHost>>,
    scheduler_handles: HashSet<u64>,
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
        if registry.scheduler_handles.remove(&handle)
            && let Some(runtime) = &removed
            && !registry.scheduler_handles.iter().any(|id| {
                registry
                    .handles
                    .get(id)
                    .is_some_and(|other| Arc::ptr_eq(other, runtime))
            })
        {
            runtime.host.stop_separation_runner();
        }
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
pub unsafe extern "C" fn miaobb_host_request_start(
    handle: u64,
    request_json: *const c_char,
) -> u64 {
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
                serde_json::json!({"requestId":input["requestId"],"protocolVersion":input["protocolVersion"],"error":{"code":"NATIVE_REQUEST_TIMEOUT","message":"Native request timed out","retryable":false},"resultJson":null}).to_string()
            }
        };
        *completed.lock().expect("FFI response poisoned") = Some(envelope);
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

#[unsafe(no_mangle)]
/// Native platform lifetime permit, deliberately absent from the Web RPC dispatcher.
pub extern "C" fn miaobb_host_scheduler_set(handle: u64, enabled: u8) -> u8 {
    let mut registry = hosts().lock().expect("FFI host registry poisoned");
    let Some(runtime) = registry.handles.get(&handle).cloned() else {
        return 0;
    };
    if runtime.config.platform != "mobile" || enabled > 1 {
        return 0;
    }
    if enabled == 1 {
        let _entered = runtime.runtime.enter();
        if !runtime.host.start_separation_runner() {
            return 0;
        }
        registry.scheduler_handles.insert(handle);
    } else {
        registry.scheduler_handles.remove(&handle);
        if !registry.scheduler_handles.iter().any(|id| {
            registry
                .handles
                .get(id)
                .is_some_and(|other| Arc::ptr_eq(other, &runtime))
        }) {
            runtime.host.stop_separation_runner();
        }
    }
    1
}

#[unsafe(no_mangle)]
/// Returns 0 idle, 1 pending/running, or 2 invalid owner.
pub extern "C" fn miaobb_host_scheduler_busy(handle: u64) -> u8 {
    let registry = hosts().lock().expect("FFI host registry poisoned");
    registry
        .handles
        .get(&handle)
        .map_or(2, |runtime| u8::from(runtime.host.separation_runner_busy()))
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_NativeSeparationSession_nativeStart(
    _env: *mut std::ffi::c_void,
    _service: *mut std::ffi::c_void,
    handle: i64,
) -> u8 {
    miaobb_host_scheduler_set(handle as u64, 1)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_NativeSeparationSession_nativeRelease(
    _env: *mut std::ffi::c_void,
    _service: *mut std::ffi::c_void,
    handle: i64,
) {
    miaobb_host_destroy(handle as u64);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobb_music_miaobbmusic_1mobile_NativeSeparationSession_nativeConditions(
    _env: *mut std::ffi::c_void,
    _service: *mut std::ffi::c_void,
    handle: i64,
    flags: i32,
) {
    let registry = hosts().lock().expect("FFI host registry poisoned");
    if let Some(runtime) = registry.handles.get(&(handle as u64)) {
        runtime
            .host
            .set_separation_conditions(flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
    }
}
