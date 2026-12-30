//! Native effects for the ordered operations returned by the picker.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Deserialize)]
struct Target {
    id: String,
    checked: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Draft {
    video: String,
    error: Option<String>,
    local: Vec<Target>,
    cloud: Vec<Target>,
}

#[derive(Deserialize)]
struct Change {
    writes: Vec<Target>,
    unchanged: usize,
    failed: usize,
    error: String,
}

#[derive(Serialize, Default)]
struct Receipt {
    saved: usize,
    unchanged: usize,
    failed: usize,
    error: Option<String>,
}
impl Receipt {
    fn fail(&mut self, n: usize, error: String) {
        self.failed += n;
        self.error.get_or_insert(error);
    }
}

fn draft_projection(data: &Value) -> Value {
    let mut out = json!({"videoId":s(&data["videoId"])});
    for field in [
        "addNodeIds",
        "removeNodeIds",
        "addFolderIds",
        "delFolderIds",
    ] {
        let Some(value) = data.get(field) else {
            continue;
        };
        out[field] = match value.as_array() {
            None => Value::Null,
            Some(ids) => Value::Array(
                ids.iter()
                    .map(|id| match id {
                        Value::String(_) => id.clone(),
                        Value::Number(_) if field.ends_with("FolderIds") => json!(id.to_string()),
                        _ => Value::Null,
                    })
                    .collect(),
            ),
        };
    }
    out
}

pub(super) async fn apply_selection(host: &Host, data: Value, ctl: &Controller) -> Result<String> {
    let draft: Draft = ctl
        .decide(json!({"op":"validate","data":draft_projection(&data)}))
        .await?;
    if let Some(error) = draft.error {
        return Err(error);
    }
    let mut receipts = Vec::new();
    for (scope, targets) in [("local", draft.local), ("cloud", draft.cloud)] {
        if targets.is_empty() {
            continue;
        }
        let receipt = save(host, ctl, scope, &draft.video, &targets).await?;
        receipts.push(json!({"scope":scope,"receipt":receipt}));
    }
    let summary: Value = ctl
        .decide(json!({"op":"receipt","receipts":receipts}))
        .await?;
    let message = s(&summary["message"]).to_owned();
    if summary["failed"] == true {
        Err(message)
    } else {
        Ok(message)
    }
}

async fn save(
    host: &Host,
    ctl: &Controller,
    scope: &str,
    video: &str,
    targets: &[Target],
) -> Result<Receipt> {
    let mut receipt = Receipt::default();
    let local = scope == "local";
    let read = if local {
        snapshot(host).await
    } else {
        call(host, "cloudFavorites.folders", json!({"videoId":video})).await
    };
    let data = match read {
        Ok(value) => value,
        Err(_) => {
            receipt.fail(targets.len(), "无法读取收藏夹，请重试".into());
            return Ok(receipt);
        }
    };
    let mut folders = Vec::new();
    if local {
        favorites::flatten(&data["favorites"], &mut folders);
    } else {
        folders.extend(list(&data["folders"]));
    }
    let by_id: HashMap<_, _> = folders
        .into_iter()
        .map(|f| {
            let key = if local {
                s(&f["id"]).to_string()
            } else {
                number(&f["id"]).to_string()
            };
            (key, f)
        })
        .collect();
    let mut writes = Vec::new();
    for chunk in targets.chunks(BATCH) {
        let actual: Vec<_> = chunk
            .iter()
            .map(|t| {
                let Some(f) = by_id.get(&t.id) else {
                    return Value::Null;
                };
                if local {
                    json!({"current":list(&f["videoIds"]).iter().any(|v|v==video)})
                } else {
                    json!({"ownership":s(&f["ownership"]),"current":f["favState"].as_bool()})
                }
            })
            .collect();
        let plan: Change = ctl
            .decide(json!({"op":"selection","scope":scope,"targets":chunk,"actual":actual}))
            .await?;
        receipt.unchanged += plan.unchanged;
        if plan.failed > 0 {
            receipt.fail(plan.failed, plan.error);
        }
        writes.extend(plan.writes);
    }
    if local {
        for write in writes {
            let method = if write.checked {
                "favorite.addVideo"
            } else {
                "favorite.removeVideo"
            };
            match call(host, method, json!({"videoId":video,"folderId":write.id})).await {
                Ok(_) => receipt.saved += 1,
                Err(_) => {
                    receipt.fail(1, "本地收藏写入失败，请重试".into());
                }
            }
        }
    } else if !writes.is_empty() {
        let ids = |checked| {
            writes
                .iter()
                .filter(|t| t.checked == checked)
                .map(|t| t.id.parse::<u64>().map_err(|_| "收藏夹编号无效".to_owned()))
                .collect::<Result<Vec<_>>>()
        };
        let body = json!({"videoId":video,"addFolderIds":ids(true)?,"delFolderIds":ids(false)?});
        match call(host, "cloudFavorites.deal", body).await {
            Err(_) => receipt.fail(writes.len(), "云端收藏写入失败，请重试".into()),
            Ok(reply) => {
                let confirmed = |key: &str| {
                    list(&reply[key])
                        .iter()
                        .map(|v| number(v).to_string())
                        .collect::<Vec<_>>()
                };
                receipt.saved=ctl.decide(json!({"op":"confirmed","writes":writes,"added":confirmed("addedFolderIds"),"removed":confirmed("removedFolderIds")})).await?;
                if receipt.saved < writes.len() {
                    receipt.fail(writes.len() - receipt.saved, "B 站未确认全部更改".into());
                }
            }
        }
    }
    Ok(receipt)
}

pub(super) async fn import_local(host: &Host, data: Value, ctl: &Controller) -> Result<String> {
    let folder = number(&data["folderId"]);
    let target = s(&data["targetId"]);
    let name = s(&data["name"]);
    let batch = |page: u64, more: bool, items: Vec<Value>| {
        json!({"op":"import","page":page,"more":more,
        "items":items,"target":target,"name":name})
    };
    let mut plan: Value = ctl.decide(batch(0, true, vec![])).await?;
    if let Some(error) = plan["error"].as_str() {
        return Err(error.into());
    }
    let mut seen = HashSet::new();
    let mut videos = Vec::new();
    let mut skipped = 0;
    while plan["next"].is_object() {
        let mut request = plan["next"].take();
        request["folderId"] = json!(folder);
        let page = number(&request["page"]);
        let resources = call(host, "cloudFavorites.resources", request).await?;
        let items = list(&resources["items"]);
        let keys = items
            .iter()
            .map(|i| {
                let id = video_id(i);
                json!({"id":id,"invalid":i["invalid"]==true,"duplicate":seen.contains(id)})
            })
            .collect();
        plan = ctl
            .decide(batch(page, resources["hasMore"] == true, keys))
            .await?;
        let keep = list(&plan["keep"]);
        skipped += items.len().saturating_sub(keep.len());
        for index in keep {
            let mut item = items
                .get(number(index) as usize)
                .ok_or("导入条目无效")?
                .clone();
            let id = video_id(&item).to_owned();
            seen.insert(id.clone());
            item["videoId"] = json!(id);
            videos.push(item);
        }
    }
    if videos.is_empty() {
        return Err("这个收藏夹中没有可导入的有效视频".into());
    }
    let id = if plan["create"] == true {
        let created = call(
            host,
            "favorite.createFolder",
            json!({"parentId":data["parentId"],"name":name}),
        )
        .await?;
        created["nodeId"].clone()
    } else {
        let core = snapshot(host).await?;
        let folder =
            favorites::find_folder(&core["favorites"], target).ok_or("目标收藏夹已不存在")?;
        let existing: HashSet<_> = list(&folder["videoIds"]).iter().map(s).collect();
        let count = videos.len();
        videos.retain(|item| !existing.contains(video_id(item)));
        skipped += count - videos.len();
        json!(target)
    };
    let mut imported = 0;
    for mut video in videos {
        video["folderId"] = id.clone();
        if call(host, "favorite.addVideo", video).await.is_err() {
            return Err(format!(
                "已导入 {imported} 个视频，其余视频导入失败。请重试。"
            ));
        }
        imported += 1;
    }
    let suffix = if plan["truncated"] == true {
        "，仅处理前 50 页"
    } else {
        ""
    };
    Ok(format!(
        "已导入 {imported} 个视频，跳过 {skipped} 个失效或重复项{suffix}"
    ))
}
