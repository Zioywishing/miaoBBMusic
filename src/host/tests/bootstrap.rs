use miaobb_native_host::{HostConfig, NativeHost};
use serde_json::json;

#[tokio::test]
async fn production_host_boots_without_a_web_plugin_registry() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_owned(),
        source_mode: Some("bilibili".into()),
    }).await.unwrap();
    let snapshot = host.dispatch("app.getBootstrapSnapshot", json!({})).await.unwrap();
    assert_eq!(snapshot["platform"], "desktop");
    assert_eq!(snapshot["storage"]["totalBytes"], snapshot["storage"]["mediaCacheBytes"]);
    let env = host.dispatch("system.getEnvironment", json!({})).await.unwrap();
    assert_eq!(env["platform"], "desktop");
    assert!(host.dispatch("plugins.list", json!({})).await.is_err());
    assert!(!dir.path().join("plugins-web").exists());
}
