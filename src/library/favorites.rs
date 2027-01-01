use super::*;
use std::collections::HashMap;

pub(super) fn header(params: &Value) -> Page {
    let pick = s(&params["pick"]);
    page(if pick.is_empty() {
        "我的收藏"
    } else {
        "收藏到"
    })
}

pub(super) fn present(vm: &Program, params: &Value, plan: &Value, data: Value) -> Result<Page> {
    let mut p = header(params);
    match s(&plan["kind"]) {
        "local" => local(vm, data, params, &mut p)?,
        "timeline" => timeline(vm, params, &mut p, data)?,
        "followed" => {
            next_page(vm, &mut p, "favorites", params, &data, "followed")?;
            p.extra = data;
        }
        _ => return Err("未知收藏类型".into()),
    }
    Ok(p)
}

pub(super) async fn load(
    host: &Host,
    params: &Value,
    ctl: &Controller,
    plan: Value,
    mut core: Value,
) -> Result<Page> {
    let data=match s(&plan["kind"]) {
        "timeline"=>call(host,"pgc.timeline",json!({"timelineType":number(&plan["timelineType"])})).await?,
        "followed"=>call(host,"pgc.followList",json!({"followType":number(&plan["followType"]),"followStatus":number(&plan["followStatus"]),"page":number(&plan["page"])})).await?,
        "folders"=>return cloud(host,params,ctl,plan,core["favorites"].take()).await,
        "local"=>json!({"favorites":core["favorites"].take(),"favoriteVideos":core["favoriteVideos"].take()}),
        _=>return Err("未知收藏类型".into())
    };
    let params = params.clone();
    ctl.owner(move |vm| present(vm, &params, &plan, data)).await
}

async fn cloud(
    host: &Host,
    params: &Value,
    ctl: &Controller,
    plan: Value,
    root: Value,
) -> Result<Page> {
    let mut p = header(params);
    let mut selection = params.clone();
    let mut folders = Value::Null;
    if plan["list"] == true {
        let data = match call(
            host,
            "cloudFavorites.folders",
            json!({"videoId":s(&params["pick"])}),
        )
        .await
        {
            Ok(data) => data,
            Err(_) if plan["picker"] == true => {
                p.extra = json!({"pickerError":true});
                return Ok(p);
            }
            Err(e) => return Err(e),
        };
        let params = params.clone();
        p = ctl
            .owner(move |vm| {
                cloud_folders(vm, &params, &mut p, data)?;
                Ok(p)
            })
            .await?;
        if plan["show"] == true {
            folders = p.extra["folders"].take();
            let all = list(&folders);
            let requested = all
                .iter()
                .position(|f| number(&f["id"]) == number(&selection["folderId"]));
            let selected:Option<usize>=ctl.decide(json!({"op":"folder","requested":requested,"first":all.first().map(|_|0),"root":null})).await?;
            let Some(f) = selected.and_then(|i| all.get(i)) else {
                p.extra["folders"] = folders;
                return Ok(p);
            };
            selection["folderId"] = f["id"].clone();
            selection["readOnly"] = f["_library"]["readOnly"].clone();
            selection["subscribed"] = f["_library"]["subscribed"].clone();
        }
    }
    if plan["show"] == true {
        let body = json!({"folderId":number(&selection["folderId"]),"keyword":s(&selection["keyword"]),
            "order":plan["order"],"page":number(&plan["page"])});
        match call(host, "cloudFavorites.resources", body).await {
            Ok(data) => {
                let signed = plan["signed"] == true;
                p = ctl
                    .owner(move |vm| {
                        resources(vm, &selection, &mut p, signed, &root, data)?;
                        Ok(p)
                    })
                    .await?;
            }
            Err(_) if folders.is_array() => {
                p.extra =
                    json!({"folderId":selection["folderId"],"items":[],"resourcesError":true});
            }
            Err(e) => return Err(e),
        }
    }
    if !folders.is_null() {
        p.extra["folders"] = folders;
    }
    Ok(p)
}

pub(super) fn find_folder<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node["id"] == id {
        return Some(node);
    }
    list(&node["children"])
        .iter()
        .find_map(|child| find_folder(child, id))
}

pub(super) fn flatten<'a>(node: &'a Value, folders: &mut Vec<&'a Value>) {
    folders.push(node);
    for child in list(&node["children"]) {
        flatten(child, folders);
    }
}

/// Native bindings are built once when a folder snapshot is accepted. Each
/// resource stays aligned with the raw item, even if playback is unavailable.
#[derive(Clone, Debug, Default)]
pub(crate) struct Folders {
    pub nodes: Vec<FolderHit>,
    pub videos: Vec<FolderHit>,
    pub create: Vec<Button>,
    pub menu: Vec<MenuSlot>,
}

#[derive(Clone, Debug)]
pub(crate) struct FolderHit {
    pub title: String,
    pub meta: String,
    pub image: String,
    pub open: Action,
    pub buttons: Vec<Button>,
    pub source: usize,
    pub private: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum MenuSlot {
    Bound(Button),
    #[allow(dead_code)]
    Edits(String),
    #[allow(dead_code)]
    Delete(String),
    Detach,
}
#[derive(serde::Deserialize)]
struct Spec {
    id: String,
    label: String,
    #[serde(default)]
    prompt: String,
}
impl Spec {
    fn name(&self, name: &str) -> String {
        self.prompt.replace("{name}", name)
    }
    fn file(&self, id: &str) -> Result<Button> {
        let action = match self.id.as_str() {
            "backup" => Action::Run("library.exportJson", json!({"path":"$input"})),
            "restore" => Action::Run("library.importJson", json!({"path":"$input"})),
            "playlist" => Action::Run("library.exportM3u8", json!({"nodeId":id,"path":"$input"})),
            _ => return Err("无效收藏夹文件操作".into()),
        };
        Ok(Button::new(&self.label, prompt(&self.prompt, "", action)))
    }
}
#[derive(serde::Deserialize)]
struct LocalControls {
    create: Spec,
    menu: Vec<Spec>,
    item: Spec,
}

fn local(vm: &Program, mut core: Value, params: &Value, p: &mut Page) -> Result<()> {
    let root = &core["favorites"];
    let mut children = Vec::new();
    flatten(root, &mut children);
    let requested = children
        .iter()
        .position(|f| f["id"] == s(&params["folderId"]));
    let idx: usize = decide(
        vm,
        json!({"op":"folder","requested":requested,"first":children.get(1).map(|_|1),"root":0}),
    )?;
    let folder = *children.get(idx).ok_or("收藏夹已不存在")?;
    let id = s(&folder["id"]);
    let pick = s(&params["pick"]);
    let picker = !pick.is_empty();
    let ids = list(&folder["videoIds"]);
    let videos: HashMap<_, _> = list(&core["favoriteVideos"])
        .iter()
        .map(|v| (video_id(v), v))
        .collect();
    let controls: LocalControls = decide(
        vm,
        json!({"op":"folderControls","scope":"local","picker":picker,"hasVideos":!ids.is_empty()}),
    )?;
    if controls.create.id != "new" || controls.item.id != "removeLocal" {
        return Err("无效本地收藏动作".into());
    }
    let create = |parent: &str| {
        Button::new(
            &controls.create.label,
            prompt(
                &controls.create.prompt,
                "",
                Action::Run(
                    "favorite.createFolder",
                    json!({"parentId":parent,"name":"$input"}),
                ),
            ),
        )
    };
    p.folders.create = vec![create(s(&root["id"])), create(id)];
    for op in &controls.menu {
        p.folders.menu.push(MenuSlot::Bound(op.file(id)?));
    }
    // The picker shows the current folder first, retaining the order of every sibling.
    if picker {
        children[..=idx].rotate_right(1);
    }
    for chunk in children.chunks(BATCH) {
        let flags:Vec<_>=chunk.iter().map(|f|json!({"root":f["id"]==root["id"],"checked":picker&&list(&f["videoIds"]).iter().any(|v|v==pick)})).collect();
        let commands: Vec<Vec<Spec>> = decide(
            vm,
            json!({"op":"localFolders","picker":picker,"items":flags}),
        )?;
        if commands.len() != chunk.len() {
            return Err("本地收藏夹数量不一致".into());
        }
        for (&child, ops) in chunk.iter().zip(commands) {
            let cid = s(&child["id"]);
            let title = s(&child["name"]);
            let vids = list(&child["videoIds"]);
            let mut buttons = vec![];
            for op in ops {
                let target = match op.id.as_str() {
                    "rename" if cid != s(&root["id"]) => prompt(
                        &op.prompt,
                        title,
                        Action::Run("favorite.renameNode", json!({"nodeId":cid,"name":"$input"})),
                    ),
                    "delete" if cid != s(&root["id"]) => {
                        confirm(op.name(title), "favorite.deleteNode", json!({"nodeId":cid}))
                    }
                    "attach" if picker => {
                        Action::Run("favorite.addVideo", json!({"folderId":cid,"videoId":pick}))
                    }
                    "detach" if picker => Action::Run(
                        "favorite.removeVideo",
                        json!({"folderId":cid,"videoId":pick}),
                    ),
                    _ => return Err("本地收藏操作与目标不匹配".into()),
                };
                buttons.push(Button::new(op.label, target).active(op.id == "detach"));
            }
            let image = vids
                .iter()
                .find_map(|item| videos.get(s(item)).map(|v| cover(v)))
                .unwrap_or("");
            p.folders.nodes.push(FolderHit {
                source: p.folders.nodes.len(),
                title: title.into(),
                image: image.into(),
                meta: format!(
                    "{} 个视频 · {} 个子收藏夹",
                    vids.len(),
                    list(&child["children"]).len()
                ),
                open: go("favorites", json!({"folderId":cid,"pick":pick})),
                buttons,
                private: false,
            });
        }
    }
    if !picker {
        for (source, video) in ids.iter().map(s).enumerate() {
            let item = videos.get(video).copied().unwrap_or(&Value::Null);
            let title = s(&item["title"]);
            p.folders.videos.push(FolderHit {
                source,
                title: if title.is_empty() { video } else { title }.into(),
                meta: String::new(),
                image: cover(item).into(),
                open: detail(video),
                private: false,
                buttons: vec![Button::new(
                    &controls.item.label,
                    confirm(
                        &controls.item.prompt,
                        "favorite.removeVideo",
                        json!({"folderId":id,"videoId":video}),
                    ),
                )],
            });
        }
    }
    core["folderId"] = json!(id);
    p.extra = core;
    Ok(())
}

pub(super) fn cloud_folders(
    vm: &Program,
    params: &Value,
    p: &mut Page,
    mut data: Value,
) -> Result<()> {
    let pick = s(&params["pick"]);
    let source = number(&params["srcFolderId"]);
    let create: Vec<Spec> = decide(vm, json!({"op":"folderControls","scope":"cloud"}))?;
    for spec in create {
        let private = match spec.id.as_str() {
            "private" => true,
            "public" => false,
            _ => return Err("无效收藏夹隐私选项".into()),
        };
        p.folders.create.push(Button::new(
            spec.label,
            prompt(
                &spec.prompt,
                "",
                Action::Run(
                    "cloudFavorites.create",
                    json!({"title":"$input","isPrivate":private}),
                ),
            ),
        ));
    }
    if source != 0 {
        p.title = "选择目标收藏夹".into();
    }
    if let Some(items) = data["folders"].as_array_mut() {
        for (batch, chunk) in items.chunks_mut(BATCH).enumerate() {
            let input: Vec<_> = chunk
                .iter()
                .map(|f| {
                    project(
                        f,
                        &["id", "ownership", "isDefault", "favState", "isPrivate"],
                    )
                })
                .collect();
            let rules: Vec<Value> = decide(
                vm,
                json!({"op":"folders","p":project(params,&["pick","srcFolderId"]),"items":input}),
            )?;
            if rules.len() != chunk.len() {
                return Err("收藏夹数量不一致".into());
            }
            for (offset, (folder, mut rule)) in chunk.iter_mut().zip(rules).enumerate() {
                if rule["mode"] == "skip" {
                    continue;
                }
                let ops: Vec<Spec> =
                    serde_json::from_value(rule["actions"].take()).map_err(|e| e.to_string())?;
                let id = number(&folder["id"]);
                let title = s(&folder["title"]);
                let private = folder["isPrivate"] == true;
                let default = folder["isDefault"] == true;
                let owned = folder["ownership"] == "created";
                let collected = folder["ownership"] == "collected";
                let edit = |field: &str, value: Value| {
                    let mut payload = json!({"folderId":id,"title":title,"intro":s(&folder["intro"]),"isPrivate":private,"isDefault":default,"ownership":"created"});
                    payload[field] = value;
                    payload
                };
                let transfer =
                    || json!({"srcFolderId":source,"targetFolderId":id,"aids":[params["aid"]]});
                let mut buttons = Vec::new();
                for op in ops {
                    let action = match op.id.as_str() {
                        "copy" if owned && source != 0 && source != id => {
                            Action::Run("cloudFavorites.copyResources", transfer())
                        }
                        "move" if owned && source != 0 && source != id => {
                            confirm(op.name(title), "cloudFavorites.moveResources", transfer())
                        }
                        "attach" | "detach" if owned && !pick.is_empty() => {
                            let mut payload = json!({"videoId":pick});
                            payload[if op.id == "detach" {
                                "delFolderIds"
                            } else {
                                "addFolderIds"
                            }] = json!([id]);
                            Action::Run("cloudFavorites.deal", payload)
                        }
                        "unsubscribe" if collected => confirm(
                            op.name(title),
                            "cloudFavorites.unsubscribe",
                            json!({"folderId":id}),
                        ),
                        "rename" if owned && !default => prompt(
                            &op.prompt,
                            title,
                            Action::Run("cloudFavorites.edit", edit("title", json!("$input"))),
                        ),
                        "intro" if owned => prompt(
                            &op.prompt,
                            s(&folder["intro"]),
                            Action::Run("cloudFavorites.edit", edit("intro", json!("$input"))),
                        ),
                        "visibility" if owned => confirm(
                            op.name(title),
                            "cloudFavorites.edit",
                            edit("isPrivate", json!(!private)),
                        ),
                        "delete" if owned && !default => confirm(
                            op.name(title),
                            "cloudFavorites.delete",
                            json!({"folderId":id,"isDefault":false,"ownership":"created"}),
                        ),
                        _ => return Err("云端收藏动作与目标不匹配".into()),
                    };
                    buttons.push(Button::new(op.label, action).active(op.id == "detach"));
                }
                let open = match s(&rule["mode"]) {
                    "transfer" => Action::None,
                    "pick" => buttons.first().ok_or("缺少收藏选项")?.action.clone(),
                    _ => go(
                        "favorites",
                        json!({"tab":"cloud","folderId":id,"readOnly":rule["readOnly"],"subscribed":rule["subscribed"]}),
                    ),
                };
                let count = number(&folder["mediaCount"]);
                p.folders.nodes.push(FolderHit {
                    source: batch * BATCH + offset,
                    title: title.into(),
                    image: cover(folder).into(),
                    private,
                    meta: strings(&[
                        s(&rule["scope"]),
                        s(&folder["ownerName"]),
                        &format!("{count} 个视频"),
                    ]),
                    open,
                    buttons,
                });
                folder["_library"] =
                    json!({"readOnly":rule["readOnly"],"subscribed":rule["subscribed"]});
            }
        }
    }
    p.extra = data;
    Ok(())
}

fn resources(
    vm: &Program,
    params: &Value,
    p: &mut Page,
    signed_in: bool,
    local_root: &Value,
    mut data: Value,
) -> Result<()> {
    let folder_id = number(&params["folderId"]);
    if folder_id == 0 || (!data["folderId"].is_null() && folder_id != number(&data["folderId"])) {
        return Err("收藏夹返回目标不一致".into());
    }
    data["folderId"] = json!(folder_id);
    let mut policy: Value = decide(
        vm,
        json!({"op":"resources","p":controller::params(params),"signed":signed_in,"subscribed":data["isSubscribed"]==true,"count":list(&data["items"]).len()}),
    )?;
    data["_folderAccess"] = project(params, &["readOnly", "subscribed"]);
    let menu: Vec<Spec> =
        serde_json::from_value(policy["menu"].take()).map_err(|e| e.to_string())?;
    for spec in menu {
        let action = match spec.id.as_str() {
            "import" => import_menu(local_root, folder_id, s(&data["title"])),
            "clean" if policy["writable"] == true => confirm(
                spec.prompt,
                "cloudFavorites.cleanInvalid",
                json!({"folderId":folder_id}),
            ),
            "subscribe" if signed_in => {
                Action::Run("cloudFavorites.subscribe", json!({"folderId":folder_id}))
            }
            "unsubscribe" if signed_in => confirm(
                spec.prompt,
                "cloudFavorites.unsubscribe",
                json!({"folderId":folder_id}),
            ),
            "refresh" => Action::Refresh,
            "edits" => {
                p.folders.menu.push(MenuSlot::Edits(spec.label));
                continue;
            }
            "delete" => {
                p.folders.menu.push(MenuSlot::Delete(spec.label));
                continue;
            }
            "detach" => {
                p.folders.menu.push(MenuSlot::Detach);
                continue;
            }
            _ => return Err("未知收藏夹菜单控件".into()),
        };
        p.folders
            .menu
            .push(MenuSlot::Bound(Button::new(spec.label, action)));
    }
    for chunk in list(&data["items"]).chunks(BATCH) {
        let input: Vec<_> = chunk
            .iter()
            .map(|i| {
                let mut facts = resource_facts(i);
                facts["aid"] = json!(number(&i["aid"]) > 0);
                facts
            })
            .collect();
        let rules: Vec<Value> = decide(
            vm,
            json!({"op":"resourceItems","writable":policy["writable"],"items":input}),
        )?;
        if rules.len() != chunk.len() {
            return Err("收藏条目数量不一致".into());
        }
        for (item, rule) in chunk.iter().zip(rules) {
            let invalid = rule["open"] != true;
            let mut buttons = vec![];
            if rule["remove"] == true {
                if rule["organize"] == true {
                    buttons.push(Button::new(
                        "整理",
                        go(
                            "favorites",
                            json!({"tab":"cloud","srcFolderId":folder_id,"aid":item["aid"]}),
                        ),
                    ));
                }
                buttons.push(Button::new(
                    "移除",
                    confirm(
                        "将视频从这个 B 站收藏夹中移除？",
                        "cloudFavorites.deal",
                        json!({"aid":item["aid"],"delFolderIds":[folder_id]}),
                    ),
                ));
            }
            p.folders.videos.push(FolderHit {
                source: p.folders.videos.len(),
                private: false,
                title: s(&item["title"]).into(),
                image: cover(item).into(),
                meta: String::new(),
                open: if invalid {
                    Action::None
                } else {
                    detail(video_id(item))
                },
                buttons,
            });
        }
    }
    next_page(vm, p, "favorites", params, &data, "folders")?;
    p.extra = data;
    Ok(())
}

#[derive(Clone, Debug)]
pub(crate) struct ScheduleSlot {
    pub index: usize,
    pub action: Action,
    pub published: bool,
    pub state: String,
}

fn timeline(vm: &Program, params: &Value, p: &mut Page, mut data: Value) -> Result<()> {
    let days = list(&data["days"]);
    if days.is_empty() {
        p.extra = data;
        return Ok(());
    }
    let dates: Vec<_> = days
        .iter()
        .map(|d| project(d, &["date", "isToday"]))
        .collect();
    let window: Value = decide(
        vm,
        json!({"op":"days","days":dates,"date":s(&params["date"])}),
    )?;
    let idx = number(&window["index"]) as usize;
    let selected = days.get(idx).ok_or("日历日期无效")?;
    let mut ordered = Vec::new();
    for chunk in list(&selected["episodes"]).chunks(BATCH) {
        let input: Vec<_> = chunk
            .iter()
            .map(|i| {
                project(
                    i,
                    &[
                        "published",
                        "delayed",
                        "epId",
                        "seasonId",
                        "pubTs",
                        "pubIndex",
                        "delayReason",
                    ],
                )
            })
            .collect();
        let rules: Vec<Value> = decide(vm, json!({"op":"episodes","items":input}))?;
        if rules.len() != chunk.len() {
            return Err("剧集数量不一致".into());
        }
        let start = ordered.len();
        ordered.extend(rules.into_iter().enumerate().map(|(i, rule)| {
            (
                number(&rule["order"]),
                ScheduleSlot {
                    index: start + i,
                    action: detail(s(&rule["id"])),
                    published: rule["published"] == true,
                    state: s(&rule["state"]).into(),
                },
            )
        }));
    }
    ordered.sort_by_key(|(order, _)| *order);
    p.calendar = ordered.into_iter().map(|(_, slot)| slot).collect();
    data["_library"] = window;
    p.extra = data;
    Ok(())
}

fn import_menu(root: &Value, folder_id: u64, title: &str) -> Action {
    let mut folders = Vec::new();
    flatten(root, &mut folders);
    let mut new = Vec::new();
    let mut existing = Vec::new();
    for folder in folders {
        let id = s(&folder["id"]);
        let name = s(&folder["name"]);
        new.push(Button::new(
            name,
            prompt(
                "新建本地收藏夹",
                title,
                Action::Run(
                    "cloudFavorites.importLocal",
                    json!({"folderId":folder_id,"parentId":id,"name":"$input"}),
                ),
            ),
        ));
        existing.push(Button::new(
            name,
            confirm(
                format!("将完整收藏夹导入本地“{name}”？"),
                "cloudFavorites.importLocal",
                json!({"folderId":folder_id,"targetId":id}),
            ),
        ));
    }
    Action::Menu(vec![
        Button::new("新建收藏夹", Action::Menu(new)),
        Button::new("导入已有收藏夹", Action::Menu(existing)),
    ])
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use miaobb_native_host::{HostConfig, NativeHost};

    #[test]
    fn availability_is_bound_once_for_display_and_bulk_play_across_batches() {
        let vm = crate::script::Script::new().unwrap().program();
        let mut items = vec![json!({"title":"演出","bvid":"BV123","aid":4}); BATCH + 1];
        items[0] = json!({"title":"已失效视频","bvid":"BV1","aid":1});
        items[1] = json!({"title":"独立 ID","videoId":"av2","aid":2});
        items[2] = json!({"title":"失效","invalid":true,"bvid":"BV3","aid":3});
        items[BATCH] = json!({"title":"已失效视频","videoId":"av5","aid":5});
        let data = json!({"items":items});
        let mut cloud = Page::default();
        resources(
            &vm,
            &json!({"folderId":5,"tab":"cloud"}),
            &mut cloud,
            true,
            &Value::Null,
            data.clone(),
        )
        .unwrap();
        let later = activity::present(&vm, &json!({}), &json!({"kind":"later"}), data).unwrap();
        assert_eq!(cloud.folders.videos.len(), BATCH + 1);
        assert_eq!(later.activity.len(), BATCH + 1);
        for i in 0..=BATCH {
            let available = (3..BATCH).contains(&i);
            assert_eq!(
                cloud.folders.videos[i].open != Action::None,
                available,
                "cloud {i}"
            );
            assert_eq!(
                later.extra["items"][i]["_library"]["unavailable"],
                !(available || i < 2),
                "later {i}"
            );
        }
        let fields =
            resource_facts(&json!({"title":"a".repeat(256),"coverUrl":"secret","bvid":"secret"}));
        assert!(fields["shortTitle"].is_null());
        assert!(!fields.to_string().contains("secret"));
    }

    async fn fixture() -> (tempfile::TempDir, Host) {
        let dir = tempfile::tempdir().unwrap();
        let host = NativeHost::new(HostConfig {
            data_dir: dir.path().into(),
            platform: "desktop".into(),
            source_mode: Some("fixture".into()),
        })
        .await
        .unwrap();
        (dir, host)
    }

    async fn run(host: &Host, method: &str, data: Value) -> Result<String> {
        crate::library::run(host, method, data, &controller::fixture_controller()).await
    }

    const APPLY: &str = "favorite.applySelection";
    const VIDEO: &str = "BV1FIXTURE001";

    #[tokio::test]
    async fn selection_batches_cloud_and_saves_each_local_change_once() {
        let (_dir, host) = fixture().await;
        let folder = call(
            &host,
            "favorite.createFolder",
            json!({"parentId":"root","name":"现场"}),
        )
        .await
        .unwrap();
        let id = &folder["nodeId"];
        call(
            &host,
            "favorite.addVideo",
            json!({"folderId":"root","videoId":VIDEO}),
        )
        .await
        .unwrap();
        let before = snapshot(&host).await.unwrap();
        let msg = run(
            &host,
            APPLY,
            json!({
                "videoId": VIDEO, "addNodeIds":[id,id], "removeNodeIds":["root","root"],
                "addFolderIds":[3709891228_u64,3709891228_u64], "delFolderIds":[3709891227_u64]
            }),
        )
        .await
        .unwrap();
        assert_eq!(msg, "本地收藏已保存 2 项 · B 站收藏已保存 2 项");
        let after = snapshot(&host).await.unwrap();
        assert_eq!(number(&after["revision"]), number(&before["revision"]) + 2);
        let root = &after["favorites"];
        assert_eq!(root["videoIds"], json!([]));
        assert_eq!(
            find_folder(root, s(id)).unwrap()["videoIds"],
            json!([VIDEO])
        );
        assert_eq!(list(&after["favoriteVideos"]).len(), 1);
    }

    #[tokio::test]
    async fn selection_retry_skips_saved_changes_and_reports_each_failed_scope() {
        let (_dir, host) = fixture().await;
        let data = json!({
            "videoId":VIDEO, "addNodeIds":["root","gone"],
            // A subscribed folder cannot be written. The default already contains the video.
            "addFolderIds":[3900000001_u64,3709891227_u64]
        });
        let error = run(&host, APPLY, data.clone()).await.unwrap_err();
        assert!(error.contains("本地收藏已保存 1 项，保存失败 1 项"));
        assert!(error.contains("B 站收藏已有 1 项符合选择，保存失败 1 项"));
        let saved = snapshot(&host).await.unwrap();
        assert_eq!(saved["favorites"]["videoIds"], json!([VIDEO]));
        let retry = run(&host, APPLY, data).await.unwrap_err();
        assert!(retry.contains("本地收藏已有 1 项符合选择，保存失败 1 项"));
        assert_eq!(
            snapshot(&host).await.unwrap()["revision"],
            saved["revision"]
        );
    }

    #[tokio::test]
    async fn selection_validates_both_sides_before_mutating_and_accepts_no_changes() {
        let (_dir, host) = fixture().await;
        let before = snapshot(&host).await.unwrap();
        let invalid = json!({
            "videoId": VIDEO, "addNodeIds":["root"],
            "addFolderIds":[3709891227_u64], "delFolderIds":["3709891227"]
        });
        assert!(run(&host, APPLY, invalid).await.is_err());
        assert_eq!(
            run(&host, APPLY, json!({"videoId":VIDEO})).await.unwrap(),
            "收藏未更改"
        );
        assert_eq!(
            snapshot(&host).await.unwrap()["revision"],
            before["revision"]
        );
    }
}
