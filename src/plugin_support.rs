//! Scenes bind normalized parameters by ID and immutable package revision.
//! Unknown persisted data stays opaque until the user rebinds the effect.
use crate::model::{Host, call};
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
fn named_values<'a>(item: &Value, node: &'a Value) -> Option<&'a Value> {
    if node
        .get("parameters")
        .is_some_and(|v| !v.is_null() && !v.as_object().is_some_and(|p| p.is_empty()))
    {
        return None;
    }
    let parameters = item["parameters"].as_array()?;
    let values = &node["configuration"]["mbx"];
    let map = values.as_object()?;
    if map.len() != parameters.len()
        || !parameters.iter().all(|field| {
            field["id"]
                .as_str()
                .and_then(|id| map.get(id))
                .and_then(Value::as_f64)
                .is_some_and(|v| (0.0..=1.0).contains(&v))
        })
    {
        return None;
    }
    Some(values)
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
        json!({"pluginId":i["id"],"nodeId":i["effect"]["node"],"parameters":{},"configuration":{"mbx":map,"mbxRevision":i["revision"]}})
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
        if n["configuration"]["mbxRevision"] != item["revision"] || !item["revision"].is_string() {
            return Err("音效版本已变化，请重新选择场景".into());
        }
        if requested.iter().any(|v: &Value| v["id"] == item["id"]) {
            return Err("主链中每个音效包只可启用一次".into());
        }
        requested.push(json!({"id":item["id"],"revision":item["revision"],"values":named_values(item,n).ok_or("音效参数不匹配，请重新绑定")?}));
    }
    Ok(requested)
}

/// Only identifiers and compatibility facts leave the host. Preserve the raw
/// configuration for backups and rename, even if the plugin cannot be used.
pub fn resolve(
    program: &crate::bindings::Program,
    method: &str,
    data: &Value,
    installed: &[Value],
    playing: bool,
) -> Result<(Value, Vec<Value>), String> {
    let stored = data["nodes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let matched: Vec<_> = stored
        .iter()
        .map(|n| {
            installed.iter().find(|i| {
                i["id"] == n["pluginId"]
                    && i["effect"].is_object()
                    && i["effect"]["node"] == n["nodeId"]
                    && i["revision"].is_string()
            })
        })
        .collect();
    let nodes: Vec<_> = stored
        .iter()
        .zip(&matched)
        .map(|(n, item)| {
            let Some(item) = item else {
                return json!({"available":false});
            };
            let config = &n["configuration"];
            let compatible = named_values(item, n).is_some();
            json!({"id":item["id"],"available":true,"bound":config["mbxRevision"]==item["revision"],
               "enabled":item["enabled"]==true,"compatible":compatible})
        })
        .collect();
    let plan: Value = program
        .plugins(&json!({"type":"sceneResult","method":method,"playing":playing,"nodes":nodes}))
        .map_err(|_| "无法处理音效场景")?;
    let mut selected = Vec::new();
    for index in plan["order"].as_array().into_iter().flatten() {
        let i = index
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or("无效的场景节点")?;
        let item = matched.get(i).copied().flatten().ok_or("音效已变化")?;
        let mut node = stored[i].clone();
        node["configuration"]["mbxRevision"] = item["revision"].clone();
        selected.push(node);
    }
    Ok((plan, selected))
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

// The lock covers the read-modify-write for rename as well as concurrent
// save and remove. Never round-trip unknown configuration through JS.
async fn save(host: &Host, mut payload: Value, rename: bool) -> Result<Value, String> {
    let name = payload["name"].as_str().ok_or("请输入音效场景名称")?;
    let mut request = json!({"name":name});
    if rename || !payload["id"].is_null() {
        let id = payload["id"].as_str().ok_or("缺少音效场景 ID")?;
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
    let nodes = payload["nodes"].as_array_mut().ok_or("缺少音效节点")?;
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StoreOp {
    List,
    Read,
    Save,
    Rename,
    Remove,
}

pub async fn store(host: &Host, op: StoreOp, payload: Value) -> Result<Value, String> {
    static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = WRITES.lock().await;
    match op {
        StoreOp::List => call(host, "audioScenes.list", json!({})).await,
        StoreOp::Read => {
            let list = call(host, "audioScenes.list", json!({})).await?;
            let current = find_scene(
                items(&list)?,
                payload["id"].as_str().ok_or("缺少音效场景 ID")?,
            )?;
            Ok(json!({"nodes":current["nodes"].as_array().ok_or("无法读取场景节点")?}))
        }
        StoreOp::Save => save(host, payload, false).await,
        StoreOp::Rename => save(host, payload, true).await,
        StoreOp::Remove => call(host, "audioScenes.remove", json!({"id":payload["id"]})).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arbitrary_effect_metadata_drives_scene_restore() {
        let effect = json!({"id":"studio.test.echo","revision":"a","effect":{"node":"echo"},
            "parameters":[{"id":"delay","min":-5,"max":5,"step":0.5,"default":0.5},
                {"id":"amount","min":0,"max":100,"default":0}]});
        let values = json!({"delay":0.3,"amount":0.4});
        let valid = json!({"pluginId":effect["id"],"nodeId":"echo","configuration":{"mbx":values}});
        assert_eq!(named_values(&effect, &valid), Some(&values));
        for configuration in [
            json!({"bands":[0,40]}),
            json!({"preset":"bright"}),
            json!({"mbx":{"delay":0.6}}),
            json!({"mbx":{"amount":1.3,"delay":0.6}}),
        ] {
            assert_eq!(
                named_values(
                    &effect,
                    &json!({"configuration":configuration,"parameters":{"3":-3,"5":0}})
                ),
                None
            );
            assert_eq!(
                named_values(&effect, &json!({"configuration":configuration})),
                None
            );
        }
        let script = crate::script::Script::new().unwrap();
        let (plan, selected) = resolve(
            &script.program(),
            "audioScenes.restore",
            &json!({"nodes":[valid,valid,{"pluginId":"uninstalled"}]}),
            std::slice::from_ref(&effect),
            true,
        )
        .unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0]["pluginId"], valid["pluginId"]);
        assert_eq!(selected[0]["nodeId"], valid["nodeId"]);
        assert_eq!(plan["skippedCount"], 2);
        assert_eq!(plan["op"], "confirm");
        assert!(select(&selected, std::slice::from_ref(&effect)).is_ok());
        let mut changed = effect;
        changed["revision"] = json!("b");
        assert!(select(&selected, &[changed]).is_err());
    }
}
