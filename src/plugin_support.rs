//! MBX scenes store the package's parameter names. Numeric slots and preset
//! names from earlier saved scenes are interpreted using the installed manifest.
use crate::model::{Host, call};
use miaobb_native_core::infrastructure::storage::sqlite::{
    MAX_AUDIO_SCENE_NAME_CHARS, MAX_AUDIO_SCENE_NODES,
};
use serde_json::{Value, json};
const MISSING_SCENE: &str = "找不到此音效场景，请刷新列表";

fn number(field: &Value, key: &str, default: f64) -> f64 {
    field[key].as_f64().unwrap_or(default)
}
pub fn physical(field: &Value, value: f64) -> f64 {
    let lo = number(field, "min", 0.);
    let hi = number(field, "max", 1.);
    let step = number(field, "step", 0.);
    let v = value.clamp(0., 1.) * (hi - lo);
    if step > 0. && hi > lo {
        (lo + (v / step).round() * step).clamp(lo, hi)
    } else {
        lo + v
    }
}
pub fn normalized(field: &Value, value: f64) -> f64 {
    let lo = number(field, "min", 0.);
    let hi = number(field, "max", 1.);
    if hi > lo {
        ((value - lo) / (hi - lo)).clamp(0., 1.)
    } else {
        0.
    }
}
pub fn values(item: &Value, config: &Value, slots: &Value) -> Value {
    let presets = item["presets"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let preset = item["effect"]["presetSlot"]
        .as_u64()
        .and_then(|n| slots.get(n as usize).or_else(|| slots.get(n.to_string())))
        .and_then(Value::as_u64)
        .and_then(|n| presets.get(n as usize))
        .or_else(|| presets.iter().find(|p| p["id"] == config["preset"]));
    let mut out = json!({});
    for f in item["parameters"].as_array().into_iter().flatten() {
        let Some(id) = f["id"].as_str() else { continue };
        let slot = f["slot"].as_u64().map(|n| n as usize);
        let raw = slot
            .and_then(|n| slots.get(n).or_else(|| slots.get(n.to_string())))
            .or_else(|| config.get(id))
            .or_else(|| f["source"].as_str().and_then(|path| config.pointer(path)));
        let value = config["mbx"][id]
            .as_f64()
            .or_else(|| {
                raw.and_then(|v| {
                    v.as_f64()
                        .or_else(|| v.as_bool().map(|b| if b { 1. } else { 0. }))
                })
                .map(|v| normalized(f, v))
            })
            .or_else(|| preset.and_then(|p| p["values"][id].as_f64()))
            .or_else(|| f["default"].as_f64())
            .unwrap_or_default();
        out[id] = value.clamp(0., 1.).into();
    }
    out
}

/// A pre-0.2 editor saved physical values under the package ID. Import only a
/// matching settings object on first use. The user's original file stays intact.
pub fn previous_settings(path: &std::path::Path, item: &Value) -> Option<Value> {
    item["effect"].as_object()?;
    let bytes = std::fs::read(path.join("lim-audio.json")).ok()?;
    let configs: Value = serde_json::from_slice(&bytes).ok()?;
    let config = configs.get(item["id"].as_str()?)?;
    config.as_object()?;
    Some(values(item, config, &Value::Null))
}

pub fn active(items: &[Value]) -> Vec<Value> {
    let mut active: Vec<_> = items
        .iter()
        .filter(|i| i["effect"].is_object() && i["enabled"] == true)
        .collect();
    active.sort_by_key(|i| i["order"].as_i64().unwrap_or_default());
    active.into_iter().map(|i|{
        let mut map=json!({});
        for (idx,f) in i["parameters"].as_array().into_iter().flatten().enumerate(){
            if let Some(key)=f["id"].as_str(){map[key]=i["values"][idx].clone();}
        }
        json!({"pluginId":i["id"],"nodeId":i["effect"]["node"],"parameters":{},"configuration":{"mbx":map}})
    }).collect()
}
pub fn select(nodes: &[Value], installed: &[Value]) -> Result<Vec<Value>, String> {
    let mut requested = Vec::new();
    for n in nodes {
        let item = installed
            .iter()
            .find(|item| {
                item["id"] == n["pluginId"]
                    && item["effect"].is_object()
                    && item["effect"]["node"] == n["nodeId"]
            })
            .ok_or_else(|| format!("音效 {} 未安装或版本不匹配", n["pluginId"]))?;
        if requested.iter().any(|v: &Value| v["id"] == item["id"]) {
            return Err("主链中每个音效包只可启用一次".into());
        }
        requested.push(json!({"id":item["id"],"revision":item["revision"],"values":values(item,&n["configuration"],&n["parameters"])}));
    }
    Ok(requested)
}
fn restore(item: &Value, installed: &[Value]) -> Result<Value, String> {
    let stored = item["nodes"].as_array().ok_or("无法读取场景节点")?;
    let mut selected = Vec::new();
    for n in stored {
        if select(std::slice::from_ref(n), installed).is_ok()
            && !selected
                .iter()
                .any(|v: &Value| v["pluginId"] == n["pluginId"])
        {
            selected.push(n.clone())
        }
    }
    Ok(json!({"item":item,"nodes":selected,"skippedCount":stored.len()-selected.len()}))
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
pub async fn scene_action(
    host: &Host,
    installed: &[Value],
    method: &str,
    payload: Value,
) -> Result<Value, String> {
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
            restore(item, installed)
        }
        _ => Err("未知的音效场景操作".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arbitrary_effect_metadata_drives_scene_restore() {
        let effect = json!({"id":"studio.test.echo","revision":"a","effect":{"node":"echo","presetSlot":5},
            "parameters":[{"id":"delay","min":-5,"max":5,"step":0.5,"default":0.5,"slot":3},
                {"id":"amount","min":0,"max":100,"source":"/bands/1","default":0}],
            "presets":[{"id":"bright","values":{"amount":0.75}}]});
        assert_eq!(
            values(&effect, &json!({"bands":[0,40]}), &json!({"3":-2})),
            json!({"delay":0.3,"amount":0.4})
        );
        assert_eq!(
            values(&effect, &json!({"preset":"bright"}), &Value::Null)["amount"],
            0.75
        );
        assert_eq!(
            values(
                &effect,
                &json!({"mbx":{"delay":0.6}}),
                &json!({"3":-3,"5":0})
            ),
            json!({"delay":0.6,"amount":0.75})
        );
        let valid = json!({"pluginId":effect["id"],"nodeId":"echo"});
        let selected = restore(
            &json!({"nodes":[valid,valid,{"pluginId":"uninstalled"}]}),
            &[effect],
        )
        .unwrap();
        assert_eq!(selected["nodes"], json!([valid]));
        assert_eq!(selected["skippedCount"], 2);
    }
}
