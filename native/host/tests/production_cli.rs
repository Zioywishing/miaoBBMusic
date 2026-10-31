use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

#[test]
fn production_cli_ignores_custom_uvr_environment_overrides() {
    let data_directory = tempfile::tempdir().expect("temporary data directory");
    let corrupt_model = data_directory.path().join("one-byte.onnx");
    std::fs::write(&corrupt_model, [0_u8]).expect("corrupt model fixture");

    let mut child = Command::new(env!("CARGO_BIN_EXE_miaobb-native-host"))
        .env("MIAOBB_PLATFORM", "desktop")
        .env("MIAOBB_DATA_DIR", data_directory.path())
        .env("MIAOBB_SOURCE_MODE", "bilibili")
        .env("MIAOBB_UVR_MODEL", &corrupt_model)
        .env("MIAOBB_UVR_EXECUTABLE", "/bin/false")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start production sidecar");
    child
        .stdin
        .take()
        .expect("sidecar stdin")
        .write_all(
            br#"{"requestId":"cli-security","method":"app.getBootstrapSnapshot","payloadJson":"{}","protocolVersion":1}
"#,
        )
        .expect("send bootstrap request");
    let output = child.wait_with_output().expect("read sidecar response");
    assert!(output.status.success());

    let envelope: Value = serde_json::from_slice(&output.stdout).expect("response envelope");
    let snapshot: Value = serde_json::from_str(
        envelope["resultJson"]
            .as_str()
            .expect("bootstrap result JSON"),
    )
    .expect("bootstrap snapshot");
    assert!(snapshot.get("models").is_none());
    assert!(snapshot.get("tasks").is_none());
    assert_eq!(snapshot["storage"]["totalBytes"],snapshot["storage"]["mediaCacheBytes"]);
}
