//! Common capabilities for the native effects and manual audio scenes.
//!
//! Android exposes these four effects directly, independent of external APKs.
//! The legacy package registry still controls availability on other platforms.
//! The scene store persists ordered selections, including each effect's preset,
//! parameters and configuration. It has no field for arbitrary graph edges.

use crate::model::{Host, call};
use miaobb_native_core::infrastructure::storage::sqlite::{
    MAX_AUDIO_SCENE_NAME_CHARS, MAX_AUDIO_SCENE_NODES,
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(any(target_os = "android", test))]
pub(crate) const BUILTINS: [(&str, &str, &str); 4] = [
    ("org.miaobb.pitch", "移调", "改变音高，保持播放速度"),
    ("org.miaobb.equalizer", "均衡器", "调节十个频段和整体增益"),
    ("org.miaobb.dynamics", "动态处理", "控制响度与动态范围"),
    ("org.miaobb.reverb", "混响", "调整空间感和余响"),
];
#[cfg(any(target_os = "android", test))]
pub(crate) fn builtins() -> Vec<Value> {
    BUILTINS.into_iter().map(|(id,name,description)|
        json!({"builtin":true,"enabled":true,"manifest":{"id":id,"name":name,"description":description}})
    ).collect()
}

const NOT_INSTALLED: &str = "尚未安装此插件";
const UNSUPPORTED_NODE: &str = "此插件的节点与当前播放器不兼容";
const MISSING_SCENE: &str = "找不到此音效场景，请刷新列表";

fn native_node(plugin_id: &str) -> Result<&'static str, &'static str> {
    match plugin_id {
        "org.miaobb.pitch" => Ok("pitch"),
        "org.miaobb.equalizer" => Ok("eq"),
        "org.miaobb.dynamics" => Ok("dynamics"),
        "org.miaobb.reverb" => Ok("reverb"),
        #[cfg(target_os = "android")]
        "org.miaobb.separation" => Err("旧版场景节点不可用，请在音效与插件中启用独立人声分离插件"),
        #[cfg(not(target_os = "android"))]
        "org.miaobb.separation" => Err("当前播放器暂不支持人声分离所需的 WebGPU 和 WASM 处理"),
        "$host" => Err("当前播放器暂不支持自定义处理图节点"),
        "" => Err("缺少插件 ID"),
        _ => Err("当前版本暂不支持此插件的设置面板和播放处理"),
    }
}

/// Static adapter support only. Installation, updates and removal remain
/// available independently of the result.
pub fn unavailable(plugin_id: &str) -> Option<&'static str> {
    native_node(plugin_id).err()
}

fn check_contract(node: &Value) -> Result<(), &'static str> {
    // ProcessingNodeSelection normally contains just the IDs and parameters.
    // If a descriptor accompanies a selection, it must agree with the adapter.
    if node["internal"] == true
        || node.get("interface").is_some_and(|v| v != "web-audio")
        || node.get("abi").is_some_and(|v| v != 1)
    {
        return Err(UNSUPPORTED_NODE);
    }
    if !node["ports"].is_null() {
        for direction in ["inputs", "outputs"] {
            let Some([port]) = node["ports"][direction].as_array().map(Vec::as_slice) else {
                return Err(UNSUPPORTED_NODE);
            };
            if port["kind"] != "audio" {
                return Err(UNSUPPORTED_NODE);
            }
        }
    }
    Ok(())
}

fn check_selection(node: &Value) -> Result<(), &'static str> {
    let expected = native_node(node["pluginId"].as_str().unwrap_or_default())?;
    if node["nodeId"] != expected {
        return Err(UNSUPPORTED_NODE);
    }
    check_contract(node)
}

/// Check the common contract before either player replaces its active chain.
/// Empty bypass and repeated instances are valid. Each backend still performs
/// its own parameter validation, stage ordering and DSP preparation.
pub fn validate(nodes: &[Value]) -> Result<(), String> {
    if nodes.len() > MAX_AUDIO_SCENE_NODES {
        return Err(format!("音频场景最多可包含 {MAX_AUDIO_SCENE_NODES} 个节点"));
    }
    for (i, node) in nodes.iter().enumerate() {
        check_selection(node).map_err(|reason| format!("第 {} 个音效节点，{reason}", i + 1))?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub installed: bool,
    pub enabled: bool,
    pub configurable: bool,
    pub executable: bool,
    pub reason: Option<&'static str>,
}

/// Accept one active 'plugins.list' item, or null if absent. An enabled
/// package can still lack both a LIM settings panel and an executable node.
pub fn capabilities(entry: &Value) -> Capabilities {
    let manifest = &entry["manifest"];
    let id = manifest["id"].as_str().unwrap_or_default();
    let installed = !id.is_empty();
    let enabled = installed && entry["enabled"] == true;
    let reason = if cfg!(any(target_os = "android", test)) && entry["builtin"] == true && enabled {
        unavailable(id)
    } else if !installed {
        Some(NOT_INSTALLED)
    } else if !enabled {
        Some("此插件已停用")
    } else {
        check_manifest(manifest, id).err()
    };
    Capabilities {
        installed,
        enabled,
        configurable: reason.is_none(),
        executable: reason.is_none(),
        reason,
    }
}

fn check_manifest(manifest: &Value, id: &str) -> Result<(), &'static str> {
    let expected = native_node(id)?;
    if manifest["manifestVersion"] != 2 {
        return Err("插件包版本不兼容");
    }
    let node = manifest["nodes"]
        .as_array()
        .and_then(|nodes| nodes.iter().find(|node| node["id"] == expected))
        .ok_or("当前插件包未声明对应的音效节点")?;
    if node.get("interface").is_none() || node.get("abi").is_none() {
        return Err(UNSUPPORTED_NODE);
    }
    check_contract(node)
}

fn scene_id(payload: &Value) -> Result<&str, String> {
    payload["id"]
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "缺少音效场景 ID".into())
}

fn items(data: &Value) -> Result<&[Value], String> {
    data["items"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "无法读取列表".into())
}

fn find_scene<'a>(scenes: &'a [Value], id: &str) -> Result<&'a Value, String> {
    scenes
        .iter()
        .find(|scene| scene["id"] == id)
        .ok_or_else(|| MISSING_SCENE.into())
}

// Like the Web scene store, use fresh instance IDs for every manual restore.
// The host strips transient fields on save. No player state is changed here.
fn restore(item: &Value, installed: &[Value]) -> Result<Value, String> {
    static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(1);
    let stored = item["nodes"].as_array().ok_or("无法读取场景节点")?;
    let mut nodes = Vec::new();
    let mut skipped = Vec::new();
    for (index, node) in stored.iter().enumerate() {
        let id = &node["pluginId"];
        let entry = installed.iter().find(|item| item["manifest"]["id"] == *id);
        let status = capabilities(entry.unwrap_or(&Value::Null));
        let reason = status.reason.or_else(|| check_selection(node).err());
        if let Some(reason) = reason {
            skipped
                .push(json!({"index":index,"pluginId":id,"nodeId":node["nodeId"],"reason":reason}));
            continue;
        }
        let mut selection = node.clone();
        let serial = NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed);
        selection["instanceId"] = json!(format!("lim-scene-{serial}"));
        nodes.push(selection);
    }
    validate(&nodes)?;
    Ok(json!({"item":item,"nodes":nodes,"skipped":skipped,"skippedCount":skipped.len()}))
}

async fn save(host: &Host, mut payload: Value, rename: bool) -> Result<Value, String> {
    let raw = payload["name"].as_str().ok_or("请输入音效场景名称")?;
    let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
    let name = clean.trim();
    if !(1..=MAX_AUDIO_SCENE_NAME_CHARS).contains(&name.chars().count()) {
        return Err(format!(
            "场景名称应为 1 至 {MAX_AUDIO_SCENE_NAME_CHARS} 个字符"
        ));
    }
    let mut request = json!({"name":name});
    if rename || !payload["id"].is_null() {
        let id = scene_id(&payload)?;
        let list = call(host, "audioScenes.list", json!({})).await?;
        let scenes = items(&list)?;
        let current = find_scene(scenes, id)?;
        let lower = name.to_lowercase();
        if scenes.iter().any(|s| {
            s["id"] != id
                && s["name"]
                    .as_str()
                    .is_some_and(|n| n.trim().to_lowercase() == lower)
        }) {
            return Err("已有同名音效场景，请更换名称".into());
        }
        request["id"] = json!(id);
        if rename {
            // Preserve even unsupported or uninstalled nodes from backups.
            request["nodes"] = current["nodes"].clone();
            return call(host, "audioScenes.save", request).await;
        }
    }
    if !payload["edges"].is_null() && !payload["edges"].as_array().is_some_and(Vec::is_empty) {
        return Err("音效场景只能保存按顺序排列的节点，无法保存自定义连线".into());
    }
    let nodes = payload["nodes"].as_array_mut().ok_or("缺少音效节点")?;
    if nodes.is_empty() || nodes.len() > MAX_AUDIO_SCENE_NODES {
        return Err(format!(
            "场景应包含 1 至 {MAX_AUDIO_SCENE_NODES} 个音效节点"
        ));
    }
    for node in nodes {
        // The desktop player also accepts positional slots. NativeHost stores
        // the equivalent sparse object understood by both players.
        if let Some(slots) = node["parameters"].as_array() {
            let map = slots
                .iter()
                .enumerate()
                .filter(|(_, v)| !v.is_null())
                .map(|(i, v)| (i.to_string(), v.clone()))
                .collect();
            node["parameters"] = Value::Object(map);
        }
    }
    request["nodes"] = payload["nodes"].take();
    // NativeHost validates fields, omits instanceId, and upserts by name when
    // no explicit id was supplied. Its SQLite store is shared with backups.
    call(host, "audioScenes.save", request).await
}

/// Manual actions use NativeHost's list/save/remove DTOs. Saving without
/// an ID updates a matching name (case insensitive). Rename accepts
/// `{id,name}`. Restore takes `{id}` and returns `{item,nodes,skipped,skippedCount}`.
/// Show skipped reasons before applying a partial result. Never pass an empty
/// restoration to set_nodes, where an empty list means deliberate bypass.
pub async fn scene_action(host: &Host, method: &str, payload: Value) -> Result<Value, String> {
    match method {
        "audioScenes.list" => call(host, method, json!({})).await,
        "audioScenes.save" | "audioScenes.rename" | "audioScenes.remove" => {
            // NativeHost implements rename via list + save. Keep a concurrent
            // removal or overwrite from racing that read-modify-write pair.
            static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
            let _guard = WRITES.lock().await;
            if method == "audioScenes.remove" {
                call(host, method, json!({"id":scene_id(&payload)?})).await
            } else {
                save(host, payload, method == "audioScenes.rename").await
            }
        }
        "audioScenes.restore" => {
            let id = scene_id(&payload)?;
            let list = call(host, "audioScenes.list", json!({})).await?;
            let item = find_scene(items(&list)?, id)?;
            #[cfg(target_os = "android")]
            {
                restore(item, &builtins())
            }
            #[cfg(not(target_os = "android"))]
            {
                let plugins = call(host, "plugins.list", json!({})).await?;
                restore(item, items(&plugins)?)
            }
        }
        _ => Err("未知的音效场景操作".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miaobb_native_host::{HostConfig, NativeHost};

    const EQ: &str = include_str!("../../../plugins/equalizer/plugin.json");
    const PITCH: &str = include_str!("../../../plugins/pitch/plugin.json");
    const REVERB: &str = include_str!("../../../plugins/reverb/plugin.json");
    const DYNAMICS: &str = include_str!("../../../plugins/dynamics/plugin.json");
    const SEPARATION: &str = include_str!("../../../plugins/separation/plugin.json");

    fn entry(source: &str, enabled: bool) -> Value {
        let manifest: Value = serde_json::from_str(source).unwrap();
        json!({"enabled":enabled,"manifest":manifest})
    }

    fn eq() -> Value {
        json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","configuration":{"preset":"rock"}})
    }

    #[test]
    fn android_effects_restore_without_an_installed_package() {
        let builtin = builtins();
        assert_eq!(builtin.len(), 4);
        for item in &builtin {
            let status = capabilities(item);
            assert!(status.configurable && status.executable);
        }
        let result = restore(&json!({"nodes":[eq()]}), &builtin).unwrap();
        assert_eq!(result["nodes"][0]["pluginId"], "org.miaobb.equalizer");
        assert_eq!(result["skippedCount"], 0);
    }

    #[test]
    fn native_effects_match_packaged_contracts_and_keep_existing_selections() {
        validate(&[]).unwrap();
        let mut nodes = Vec::new();
        for source in [EQ, PITCH, REVERB, DYNAMICS] {
            let plugin = entry(source, true);
            let manifest = &plugin["manifest"];
            let caps = capabilities(&plugin);
            assert!(caps.installed && caps.enabled && caps.configurable && caps.executable);
            assert_eq!(unavailable(manifest["id"].as_str().unwrap()), None);
            nodes.push(json!({"pluginId":manifest["id"],"nodeId":manifest["nodes"][0]["id"]}));
        }
        nodes.push(json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq",
            "parameters":[0,-1],"instanceId":"again"}));
        let before = nodes.clone();
        validate(&nodes).unwrap();
        assert_eq!(nodes, before);
        assert!(validate(&vec![eq(); MAX_AUDIO_SCENE_NODES + 1]).is_err());
        for bad in [
            Value::Null,
            json!({"pluginId":"org.miaobb.pitch","nodeId":"eq"}),
            json!({"pluginId":"org.miaobb.equalizer","nodeId":"equalizer"}),
            json!({"pluginId":"org.miaobb.reverb","nodeId":"reverb","interface":"web-video"}),
            json!({"pluginId":"org.miaobb.dynamics","nodeId":"dynamics","abi":2}),
            json!({"pluginId":"org.miaobb.separation","nodeId":"mix"}),
            json!({"pluginId":"third.party","nodeId":"eq"}),
            json!({"pluginId":"$host","nodeId":"mix"}),
        ] {
            assert!(validate(&[eq(), bad]).is_err());
        }
    }

    #[test]
    fn installation_does_not_grant_panel_or_execution_support() {
        let missing = capabilities(&Value::Null);
        assert!(!missing.installed && !missing.executable);
        let off = capabilities(&entry(EQ, false));
        assert!(off.installed && !off.enabled && !off.configurable && !off.executable);
        let mut third_party = entry(EQ, true);
        third_party["manifest"]["id"] = json!("third.party");
        let mut incompatible = entry(EQ, true);
        incompatible["manifest"]["nodes"][0]["internal"] = json!(true);
        let mut video = entry(PITCH, true);
        video["manifest"]["nodes"][0]["ports"]["inputs"][0]["kind"] = json!("video");
        for plugin in [third_party, entry(SEPARATION, true), incompatible, video] {
            let caps = capabilities(&plugin);
            assert!(caps.installed && caps.enabled);
            assert!(!caps.executable && !caps.configurable && caps.reason.is_some());
        }
    }

    #[test]
    fn partial_restore_keeps_order_presets_and_independent_instances() {
        let mut second = eq();
        second["parameters"] = json!({"3":-1.5});
        let item = json!({"nodes":[
            eq(),
            {"pluginId":"org.miaobb.separation","nodeId":"mix"},
            {"pluginId":"org.miaobb.pitch","nodeId":"pitch"},
            {"pluginId":"org.miaobb.dynamics","nodeId":"dynamics"},
            {"pluginId":"org.miaobb.equalizer","nodeId":"other"},
            second
        ]});
        let installed = [
            entry(EQ, true),
            entry(SEPARATION, true),
            entry(PITCH, false),
        ];
        let first = restore(&item, &installed).unwrap();
        assert_eq!(first["item"], item);
        assert_eq!(first["skippedCount"], 4);
        assert_eq!(first["skipped"][1]["reason"], "此插件已停用");
        assert_eq!(first["skipped"][2]["reason"], NOT_INSTALLED);
        let nodes = first["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0]["configuration"]["preset"], "rock");
        assert_eq!(nodes[1]["parameters"]["3"], -1.5);
        assert_ne!(nodes[0]["instanceId"], nodes[1]["instanceId"]);
        let next = restore(&item, &installed).unwrap();
        assert_ne!(nodes[0]["instanceId"], next["nodes"][0]["instanceId"]);
    }

    #[tokio::test]
    async fn manual_scene_actions_use_host_storage_without_applying_or_losing_nodes() {
        let dir = tempfile::tempdir().unwrap();
        let host = NativeHost::new(HostConfig {
            platform: "desktop".into(),
            data_dir: dir.path().to_owned(),
            source_mode: Some("fixture".into()),
        })
        .await
        .unwrap();
        let run = |method: &'static str, payload: Value| scene_action(&host, method, payload);
        let mut effect = eq();
        effect["instanceId"] = json!("temporary");
        effect["parameters"] = json!([1.5, null, -2.]);
        let save = run(
            "audioScenes.save",
            json!({"name":"  Studio  ","nodes":[effect]}),
        )
        .await
        .unwrap();
        let id = &save["item"]["id"];
        assert_eq!(save["item"]["name"], "Studio");
        let stored = &save["item"]["nodes"][0];
        assert!(stored.get("instanceId").is_none());
        assert_eq!(stored["parameters"], json!({"0":1.5,"2":-2.}));
        let upsert = run("audioScenes.save", json!({"name":"studio","nodes":[eq()]}))
            .await
            .unwrap();
        assert_eq!(upsert["item"]["id"], *id);
        let imported = call(
            &host,
            "audioScenes.save",
            json!({"name":"other","nodes":[
                {"pluginId":"third.party","nodeId":"processor","configuration":{"mode":"soft"}}
            ]}),
        )
        .await
        .unwrap();
        let other = &imported["item"]["id"];
        assert!(
            run("audioScenes.rename", json!({"id":other,"name":"STUDIO"}))
                .await
                .is_err()
        );
        let renamed = run(
            "audioScenes.rename",
            json!({"id":other,"name":"备用","nodes":[eq()]}),
        )
        .await
        .unwrap();
        assert_eq!(renamed["item"]["name"], "备用");
        assert_eq!(renamed["item"]["nodes"], imported["item"]["nodes"]);
        assert_eq!(renamed["item"]["createdAt"], imported["item"]["createdAt"]);
        let preview = run("audioScenes.restore", json!({"id":id})).await.unwrap();
        assert_eq!(preview["nodes"], json!([]));
        assert_eq!(preview["skipped"][0]["reason"], NOT_INSTALLED);
        assert_eq!(
            run("audioScenes.list", json!({})).await.unwrap()["items"],
            renamed["items"]
        );
        assert!(
            run("audioScenes.save", json!({"name":"x","nodes":[]}))
                .await
                .is_err()
        );
        assert!(
            run(
                "audioScenes.save",
                json!({"name":"x","nodes":[eq()],"edges":[{}]})
            )
            .await
            .is_err()
        );
        let removed = run("audioScenes.remove", json!({"id":id})).await.unwrap();
        assert_eq!(removed["removed"], true);
        assert_eq!(removed["items"].as_array().unwrap().len(), 1);
        assert!(
            run("audioScenes.rename", json!({"id":id,"name":"无效"}))
                .await
                .is_err()
        );
        assert!(run("audioScenes.restore", json!({"id":id})).await.is_err());
        assert!(run("plugins.uninstall", json!({"id":other})).await.is_err());
    }
}
