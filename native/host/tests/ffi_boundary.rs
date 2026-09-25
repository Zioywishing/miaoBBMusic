use std::ffi::{CStr, CString};

use miaobb_native_host::ffi::{
    miaobb_host_create, miaobb_host_destroy, miaobb_host_free_string, miaobb_host_request,
};
use serde_json::{Value, json};

#[test]
fn ffi_uses_the_same_generated_hybrid_envelope_as_the_sidecar() {
    let temp = tempfile::tempdir().unwrap();
    let config = CString::new(
        json!({
            "platform": "mobile",
            "dataDir": temp.path(),
            "sourceMode": "bilibili",
        })
        .to_string(),
    )
    .unwrap();
    let handle = unsafe { miaobb_host_create(config.as_ptr()) };
    assert_ne!(handle, 0);
    let request = CString::new(
        json!({
            "requestId": "ffi-1",
            "method": "app.getBootstrapSnapshot",
            "payloadJson": "{}",
            "protocolVersion": 1,
        })
        .to_string(),
    )
    .unwrap();
    let response_pointer = unsafe { miaobb_host_request(handle, request.as_ptr()) };
    assert!(!response_pointer.is_null());
    let response_text = unsafe { CStr::from_ptr(response_pointer) }
        .to_str()
        .unwrap()
        .to_owned();
    unsafe { miaobb_host_free_string(response_pointer) };
    miaobb_host_destroy(handle);

    let envelope: Value = serde_json::from_str(&response_text).unwrap();
    assert_eq!(envelope["requestId"], "ffi-1");
    let result: Value = serde_json::from_str(envelope["resultJson"].as_str().unwrap()).unwrap();
    assert_eq!(result["platform"], "mobile");
    assert_eq!(result["auth"]["status"], "anonymous");
}

fn request(handle: u64, method: &str, payload: Value) -> Value {
    let envelope=CString::new(json!({"requestId":"lifecycle","method":method,"payloadJson":payload.to_string(),"protocolVersion":1}).to_string()).unwrap();
    let pointer = unsafe { miaobb_host_request(handle, envelope.as_ptr()) };
    assert!(!pointer.is_null());
    let result: Value =
        serde_json::from_str(unsafe { CStr::from_ptr(pointer) }.to_str().unwrap()).unwrap();
    unsafe { miaobb_host_free_string(pointer) };
    assert!(result["error"].is_null(), "{result}");
    serde_json::from_str(result["resultJson"].as_str().unwrap()).unwrap()
}

#[test]
fn platform_owner_keeps_runtime_after_ui_handle_is_released() {
    use miaobb_native_host::ffi::miaobb_host_retain;
    let temp = tempfile::tempdir().unwrap();
    let config = CString::new(
        json!({"platform":"mobile","dataDir":temp.path(),"sourceMode":"bilibili"}).to_string(),
    )
    .unwrap();
    let ui = unsafe { miaobb_host_create(config.as_ptr()) };
    assert_ne!(ui, 0);
    request(
        ui,
        "favorite.createFolder",
        json!({"parentId":"root","name":"Shared runtime"}),
    );
    let revision = request(ui, "app.getBootstrapSnapshot", json!({}))["revision"].clone();
    let service = miaobb_host_retain(ui);
    assert_ne!(service, 0);
    assert_ne!(service, ui);
    miaobb_host_destroy(ui);
    assert_eq!(miaobb_host_retain(ui), 0);
    assert_eq!(
        request(service, "app.getBootstrapSnapshot", json!({}))["revision"],
        revision
    );
    let reopened = unsafe { miaobb_host_create(config.as_ptr()) };
    assert_ne!(reopened, 0);
    assert_eq!(
        request(reopened, "app.getBootstrapSnapshot", json!({}))["revision"],
        revision
    );
    let conflict = CString::new(
        json!({"platform":"desktop","dataDir":temp.path(),"sourceMode":"bilibili"}).to_string(),
    )
    .unwrap();
    assert_eq!(unsafe { miaobb_host_create(conflict.as_ptr()) }, 0);
    miaobb_host_destroy(service);
    assert_eq!(
        request(reopened, "app.getBootstrapSnapshot", json!({}))["favorites"]["children"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    miaobb_host_destroy(reopened);
    assert_eq!(miaobb_host_retain(reopened), 0);
}

#[test]
fn asynchronous_requests_are_bounded_owned_and_delivered_once() {
    use miaobb_native_host::ffi::{
        miaobb_host_request_cancel, miaobb_host_request_poll, miaobb_host_request_start,
        miaobb_host_retain,
    };
    let temp = tempfile::tempdir().unwrap();
    let config = CString::new(
        json!({"platform":"mobile","dataDir":temp.path(),"sourceMode":"bilibili"}).to_string(),
    )
    .unwrap();
    let ui = unsafe { miaobb_host_create(config.as_ptr()) };
    assert_ne!(ui, 0);
    let platform = miaobb_host_retain(ui);
    let input=CString::new(json!({"requestId":"async","method":"system.handshake","protocolVersion":2,"payloadJson":"{}"}).to_string()).unwrap();
    let requests: Vec<_> = (0..32)
        .map(|_| unsafe { miaobb_host_request_start(ui, input.as_ptr()) })
        .collect();
    assert!(requests.iter().all(|id| *id != 0));
    assert_eq!(unsafe { miaobb_host_request_start(ui, input.as_ptr()) }, 0);
    assert!(miaobb_host_request_poll(platform, requests[0]).is_null());
    miaobb_host_request_cancel(platform, requests[0]); // Other owner cannot cancel it.
    for id in requests {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let pointer = loop {
            let pointer = miaobb_host_request_poll(ui, id);
            if !pointer.is_null() {
                break pointer;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "async response did not arrive"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let value: Value =
            serde_json::from_str(unsafe { CStr::from_ptr(pointer) }.to_str().unwrap()).unwrap();
        unsafe { miaobb_host_free_string(pointer) };
        assert_eq!(value["protocolVersion"], 2);
        assert_eq!(value["requestId"], "async");
        assert!(miaobb_host_request_poll(ui, id).is_null());
    }
    let dropped = unsafe { miaobb_host_request_start(ui, input.as_ptr()) };
    assert_ne!(dropped, 0);
    miaobb_host_destroy(ui);
    assert!(miaobb_host_request_poll(ui, dropped).is_null());
    assert_eq!(unsafe { miaobb_host_request_start(ui, input.as_ptr()) }, 0);
    assert_ne!(
        unsafe { miaobb_host_request_start(platform, input.as_ptr()) },
        0
    );
    miaobb_host_destroy(platform);
}

#[test]
fn native_scheduler_permission_is_owned_by_retained_service_handle() {
    use miaobb_native_host::ffi::{
        miaobb_host_retain, miaobb_host_scheduler_busy, miaobb_host_scheduler_set,
    };
    let temp = tempfile::tempdir().unwrap();
    let config = CString::new(json!({"platform":"mobile","dataDir":temp.path(),"sourceMode":"bilibili",
        "mediaExecutable":std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/media-toolchain/linux/bin/ffmpeg")}).to_string()).unwrap();
    let ui = unsafe { miaobb_host_create(config.as_ptr()) };
    assert_ne!(ui, 0);
    let service = miaobb_host_retain(ui);
    assert_eq!(miaobb_host_scheduler_set(service, 1), 1);
    assert_eq!(miaobb_host_scheduler_set(service, 1), 1);
    miaobb_host_destroy(ui);
    assert!(miaobb_host_scheduler_busy(service) <= 1);
    let next_ui = unsafe { miaobb_host_create(config.as_ptr()) };
    assert_ne!(next_ui, 0);
    miaobb_host_destroy(service);
    assert_eq!(miaobb_host_scheduler_set(service, 1), 0);
    assert_eq!(miaobb_host_scheduler_busy(service), 2);
    assert_eq!(
        request(next_ui, "system.handshake", json!({}))["platform"],
        "mobile"
    );
    miaobb_host_destroy(next_ui);
}
