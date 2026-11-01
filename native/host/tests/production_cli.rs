use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

#[test]
fn production_cli_reports_bootstrap_and_the_registry_sdk() {
    let data_directory = tempfile::tempdir().expect("temporary data directory");
    let mut child = Command::new(env!("CARGO_BIN_EXE_miaobb-native-host"))
        .env("MIAOBB_PLATFORM", "desktop")
        .env("MIAOBB_DATA_DIR", data_directory.path())
        .env("MIAOBB_SOURCE_MODE", "bilibili")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start production sidecar");
    child.stdin.take().expect("sidecar stdin").write_all(
        br#"{"requestId":"bootstrap","method":"app.getBootstrapSnapshot","payloadJson":"{}","protocolVersion":1}
{"requestId":"environment","method":"system.getEnvironment","payloadJson":"{}","protocolVersion":1}
"#,
    ).expect("send requests");
    let output = child.wait_with_output().expect("read sidecar responses");
    assert!(output.status.success());
    let responses: Vec<Value> = String::from_utf8(output.stdout).unwrap().lines()
        .map(|line| serde_json::from_str(line).expect("response envelope")).collect();
    assert_eq!(responses.len(), 2);
    let snapshot: Value = serde_json::from_str(responses.iter().find(|r|r["requestId"]=="bootstrap").unwrap()["resultJson"].as_str().unwrap()).unwrap();
    assert_eq!(snapshot["platform"], "desktop");
    assert_eq!(snapshot["storage"]["totalBytes"], snapshot["storage"]["mediaCacheBytes"]);
    let environment: Value = serde_json::from_str(responses.iter().find(|r|r["requestId"]=="environment").unwrap()["resultJson"].as_str().unwrap()).unwrap();
    assert_eq!(environment["pluginSdk"], miaobb_plugin_packages::registry::SDK_VERSION);
}
