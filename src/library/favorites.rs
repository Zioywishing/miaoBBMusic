use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) async fn load(host: &Host, params: &Value) -> Result<Page> {
    let pick = s(&params["pick"]);
    let current = s(&params["tab"]);
    let mut p = page(if pick.is_empty() {
        "我的收藏"
    } else {
        "收藏到"
    });
    let mut tabs = vec![
        tab(
            "本地收藏",
            "favorites",
            json!({"pick":pick}),
            matches!(current, "" | "local"),
        ),
        tab(
            "B 站收藏",
            "favorites",
            json!({"tab":"cloud","pick":pick}),
            current == "cloud",
        ),
    ];
    if pick.is_empty() {
        tabs.extend([
            Button::new("稍后再看", go("later", Value::Null)),
            tab(
                "追番追剧",
                "favorites",
                json!({"tab":"pgc"}),
                current == "pgc",
            ),
            tab(
                "追番日历",
                "favorites",
                json!({"tab":"timeline"}),
                current == "timeline",
            ),
        ]);
    }
    p.blocks.push(Block::Buttons(tabs));
    if current == "timeline" {
        timeline(host, params, &mut p).await?;
        return Ok(p);
    }
    let core = snapshot(host).await?;
    let signed_in = core["auth"]["status"] == "authenticated";
    match current {
        "cloud"
            if params["readOnly"] == true
                && params["subscribed"] != true
                && number(&params["folderId"]) > 0 =>
        {
            // Public folders opened from another user's space do not need the viewer's list.
            resources(host, params, &mut p, signed_in, &core["favorites"]).await?;
        }
        "cloud" | "pgc" if login_required(&mut p, &core["auth"]) => {}
        "pgc" => followed(host, params, &mut p).await?,
        "cloud" => {
            let mut selection = params.clone();
            let mut folders = Value::Null;
            let mut show_resources = pick.is_empty() && number(&params["srcFolderId"]) == 0;
            let keep_folders =
                params["_keepFolders"] == true && number(&params["folderId"]) > 0 && show_resources;
            if number(&params["page"]) <= 1 && !keep_folders {
                if let Err(error) = cloud_folders(host, params, &mut p).await {
                    if pick.is_empty() {
                        return Err(error);
                    }
                    // Leave the tabs, local draft and cancel button accessible
                    // while the cloud section is unavailable.
                    p.extra = json!({"pickerError":true});
                    return Ok(p);
                }
                if show_resources {
                    folders = p.extra["folders"].take();
                    let all = list(&folders);
                    let selected = all
                        .iter()
                        .find(|folder| folder["id"] == params["folderId"])
                        .or_else(|| all.first());
                    if let Some(folder) = selected {
                        selection["folderId"] = folder["id"].clone();
                        let subscribed = folder["ownership"] == "collected";
                        selection["readOnly"] = json!(subscribed);
                        selection["subscribed"] = json!(subscribed);
                    } else {
                        show_resources = false;
                    }
                }
            }
            if show_resources {
                let result = resources(host, &selection, &mut p, true, &core["favorites"]).await;
                if let Err(error) = result {
                    if folders.is_null() {
                        return Err(error);
                    }
                    p.extra["folderId"] = selection["folderId"].clone();
                    p.extra["items"] = json!([]);
                    p.extra["resourcesError"] = json!(true);
                    p.blocks.push(row(
                        "收藏夹内容加载失败",
                        "请检查网络后重试",
                        "",
                        Action::Refresh,
                        vec![Button::new("重试", Action::Refresh)],
                    ));
                }
            }
            if !folders.is_null() {
                p.extra["folders"] = folders;
            }
        }
        _ => local(&core, params, &mut p),
    }
    Ok(p)
}

fn find_folder<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node["id"] == id {
        return Some(node);
    }
    list(&node["children"])
        .iter()
        .find_map(|child| find_folder(child, id))
}

fn flatten<'a>(node: &'a Value, folders: &mut Vec<&'a Value>) {
    folders.push(node);
    for child in list(&node["children"]) {
        flatten(child, folders);
    }
}

fn local_pick(folder: &Value, video: &str) -> Button {
    let exists = list(&folder["videoIds"]).iter().any(|id| id == video);
    let payload = json!({"folderId":folder["id"],"videoId":video});
    if exists {
        Button::new("取消收藏", Action::Run("favorite.removeVideo", payload)).active(true)
    } else {
        Button::new("收藏", Action::Run("favorite.addVideo", payload))
    }
}

fn local(core: &Value, params: &Value, p: &mut Page) {
    let root = &core["favorites"];
    let folder = find_folder(root, s(&params["folderId"]))
        .or_else(|| list(&root["children"]).first())
        .unwrap_or(root);
    let id = s(&folder["id"]);
    p.extra = json!({"favorites":root,"favoriteVideos":core["favoriteVideos"],"folderId":id});
    let pick = s(&params["pick"]);
    let mut children = Vec::new();
    flatten(root, &mut children);
    let ids = list(&folder["videoIds"]);
    let videos: HashMap<_, _> = list(&core["favoriteVideos"])
        .iter()
        .map(|v| (video_id(v), v))
        .collect();
    let mut actions = vec![Button::new(
        "新建收藏夹",
        prompt(
            "收藏夹名称",
            "",
            Action::Run(
                "favorite.createFolder",
                json!({"parentId":id,"name":"$input"}),
            ),
        ),
    )];
    if pick.is_empty() && !ids.is_empty() {
        actions.push(Button::new(
            "导出播放列表",
            prompt(
                "保存到新的 .m3u8 文件，输入完整路径",
                "",
                Action::Run("library.exportM3u8", json!({"nodeId":id,"path":"$input"})),
            ),
        ));
    }
    p.blocks.push(Block::Buttons(actions));
    if !pick.is_empty() {
        p.blocks.push(row(
            s(&folder["name"]),
            "当前收藏夹",
            "",
            Action::None,
            vec![local_pick(folder, pick)],
        ));
    } else if id != s(&root["id"]) {
        p.blocks.push(Block::Section(s(&folder["name"]).into()));
    }
    for &child in &children {
        if child["id"] == folder["id"] && !pick.is_empty() {
            continue;
        }
        let child_id = s(&child["id"]);
        let title = s(&child["name"]);
        let child_ids = list(&child["videoIds"]);
        let image = child_ids
            .iter()
            .find_map(|item| videos.get(s(item)).map(|v| cover(v)))
            .unwrap_or("");
        let buttons = if child["id"] == root["id"] && pick.is_empty() {
            vec![]
        } else if pick.is_empty() {
            vec![
                Button::new(
                    "重命名",
                    prompt(
                        "收藏夹新名称",
                        title,
                        Action::Run(
                            "favorite.renameNode",
                            json!({"nodeId":child_id,"name":"$input"}),
                        ),
                    ),
                ),
                Button::new(
                    "删除",
                    confirm(
                        format!("删除“{title}”和其中的所有收藏及子收藏夹？"),
                        "favorite.deleteNode",
                        json!({"nodeId":child_id}),
                    ),
                ),
            ]
        } else {
            vec![local_pick(child, pick)]
        };
        p.blocks.push(row(
            title,
            format!(
                "{} 个视频 · {} 个子收藏夹",
                child_ids.len(),
                list(&child["children"]).len()
            ),
            image,
            go("favorites", json!({"folderId":child_id,"pick":pick})),
            buttons,
        ));
    }
    if !pick.is_empty() {
        return;
    }
    if ids.is_empty() {
        p.blocks.push(Block::Empty(
            "还没有本地收藏。可在视频详情页选择收藏夹。".into(),
        ));
    }
    if !ids.is_empty() {
        p.blocks
            .push(Block::Section(format!("视频 · {}", ids.len())));
    }
    for video in ids.iter().map(s) {
        let item = videos.get(video).copied().unwrap_or(&Value::Null);
        let title = s(&item["title"]);
        let duration = number(&item["durationMs"]);
        let time = if duration > 0 {
            clock(duration)
        } else {
            String::new()
        };
        p.blocks.push(row(
            if title.is_empty() { video } else { title },
            strings(&[s(&item["creator"]), &time]),
            cover(item),
            detail(video),
            vec![Button::new(
                "移除",
                confirm(
                    "从当前收藏夹移除这个视频？",
                    "favorite.removeVideo",
                    json!({"folderId":id,"videoId":video}),
                ),
            )],
        ));
    }
}

fn cloud_pick(folder_id: u64, video: &str, exists: bool) -> Button {
    let mut payload = json!({"videoId":video});
    payload[if exists {
        "delFolderIds"
    } else {
        "addFolderIds"
    }] = json!([folder_id]);
    Button::new(
        if exists { "取消收藏" } else { "收藏" },
        Action::Run("cloudFavorites.deal", payload),
    )
    .active(exists)
}

// Validate both parts of the draft before the first write. Identical requests
// for a folder collapse to one target. Conflicting targets are not actionable.
fn targets<T: Ord>(
    data: &Value,
    add: &str,
    remove: &str,
    parse: impl Fn(&Value) -> Option<T>,
) -> Result<BTreeMap<T, bool>> {
    let mut wanted = BTreeMap::new();
    for (key, checked) in [(add, true), (remove, false)] {
        let Some(ids) = data.get(key) else { continue };
        for id in ids.as_array().ok_or("收藏夹列表无效")? {
            let id = parse(id).ok_or("收藏夹编号无效")?;
            if wanted.insert(id, checked).is_some_and(|old| old != checked) {
                return Err("同一收藏夹不能同时添加和移除".into());
            }
        }
    }
    Ok(wanted)
}

#[derive(Default)]
struct SaveResult {
    saved: usize,
    unchanged: usize,
    failed: usize,
    error: Option<String>,
}

impl SaveResult {
    fn fail(&mut self, count: usize, error: String) {
        self.failed += count;
        self.error.get_or_insert(error);
    }

    fn summary(&self, name: &str) -> String {
        let mut parts = Vec::new();
        if self.saved > 0 {
            parts.push(format!("已保存 {} 项", self.saved));
        }
        if self.unchanged > 0 {
            parts.push(format!("已有 {} 项符合选择", self.unchanged));
        }
        if let Some(error) = &self.error {
            parts.push(format!("保存失败 {} 项（{error}）", self.failed));
        }
        format!("{name}{}", parts.join("，"))
    }
}

// The App retries the original payload on error. Compare with fresh state,
// including successes from a previous attempt, before calling either writer.
pub(super) async fn apply_selection(host: &Host, data: Value) -> Result<String> {
    let video = s(&data["videoId"]);
    if video.is_empty() {
        return Err("缺少视频编号".into());
    }
    let local = targets(&data, "addNodeIds", "removeNodeIds", |id| {
        let id = s(id);
        (!id.is_empty()).then(|| id.to_owned())
    })?;
    let cloud = targets(&data, "addFolderIds", "delFolderIds", |id| {
        let id = number(id);
        (id > 0).then_some(id)
    })?;
    let mut messages = Vec::new();
    let mut failed = false;
    if !local.is_empty() {
        let result = apply_local_selection(host, video, local).await;
        failed |= result.failed > 0;
        messages.push(result.summary("本地收藏"));
    }
    if !cloud.is_empty() {
        let result = apply_cloud_selection(host, video, cloud).await;
        failed |= result.failed > 0;
        messages.push(result.summary("B 站收藏"));
    }
    if messages.is_empty() {
        return Ok("收藏未更改".into());
    }
    let message = messages.join(" · ");
    if failed { Err(message) } else { Ok(message) }
}

async fn apply_local_selection(
    host: &Host,
    video: &str,
    targets: BTreeMap<String, bool>,
) -> SaveResult {
    let mut result = SaveResult::default();
    let core = match snapshot(host).await {
        Ok(core) => core,
        Err(e) => {
            result.fail(targets.len(), e);
            return result;
        }
    };
    let mut folders = Vec::new();
    flatten(&core["favorites"], &mut folders);
    let by_id: HashMap<_, _> = folders.into_iter().map(|f| (s(&f["id"]), f)).collect();
    // Add first so that moving between folders keeps the video metadata.
    for (checked, method) in [(true, "favorite.addVideo"), (false, "favorite.removeVideo")] {
        for (id, &target) in &targets {
            if target != checked {
                continue;
            }
            let Some(folder) = by_id.get(id.as_str()) else {
                result.fail(1, "收藏夹已不存在".into());
                continue;
            };
            if list(&folder["videoIds"]).iter().any(|v| v == video) == checked {
                result.unchanged += 1;
                continue;
            }
            let body = json!({"videoId":video,"folderId":id});
            match call(host, method, body).await {
                Ok(_) => result.saved += 1,
                Err(e) => result.fail(1, format!("{}，{e}", s(&folder["name"]))),
            }
        }
    }
    result
}

async fn apply_cloud_selection(
    host: &Host,
    video: &str,
    targets: BTreeMap<u64, bool>,
) -> SaveResult {
    let mut result = SaveResult::default();
    let folders = match call(host, "cloudFavorites.folders", json!({"videoId":video})).await {
        Ok(data) => data,
        Err(e) => {
            result.fail(targets.len(), e);
            return result;
        }
    };
    let writable: HashMap<_, _> = list(&folders["folders"])
        .iter()
        .filter(|f| f["ownership"] == "created")
        .filter_map(|f| Some((number(&f["id"]), f["favState"].as_bool()?)))
        .collect();
    let (mut add, mut del) = (Vec::new(), Vec::new());
    for (id, target) in targets {
        match writable.get(&id) {
            None => result.fail(1, "收藏夹已不存在或不可编辑".into()),
            Some(&current) if current == target => result.unchanged += 1,
            Some(_) if target => add.push(id),
            Some(_) => del.push(id),
        }
    }
    let requested = add.len() + del.len();
    if requested == 0 {
        return result;
    }
    let body = json!({"videoId":video,"addFolderIds":add,"delFolderIds":del});
    match call(host, "cloudFavorites.deal", body).await {
        Ok(reply) => {
            for (ids, field) in [(&add, "addedFolderIds"), (&del, "removedFolderIds")] {
                let done: HashSet<_> = list(&reply[field]).iter().map(number).collect();
                result.saved += ids.iter().filter(|&id| done.contains(id)).count();
            }
            if result.saved < requested {
                result.fail(requested - result.saved, "B 站未确认全部更改".into());
            }
        }
        Err(e) => result.fail(requested, e),
    }
    result
}

// The default folder permits changes to its description and privacy only.
// Preserve the other fields when submitting an individual native input.
fn cloud_edit_buttons(folder: &Value) -> Vec<Button> {
    let title = s(&folder["title"]);
    let default = folder["isDefault"] == true;
    let private = folder["isPrivate"] == true;
    let edit = |field: &str, value: Value| {
        let mut payload = json!({
            "folderId": folder["id"], "title":title, "intro":s(&folder["intro"]),
            "isPrivate":private, "isDefault":default, "ownership":"created"
        });
        payload[field] = value;
        payload
    };
    let mut buttons = Vec::new();
    if !default {
        buttons.push(Button::new(
            "重命名",
            prompt(
                "收藏夹新名称",
                title,
                Action::Run("cloudFavorites.edit", edit("title", json!("$input"))),
            ),
        ));
    }
    buttons.push(Button::new(
        "编辑简介",
        prompt(
            "收藏夹简介",
            s(&folder["intro"]),
            Action::Run("cloudFavorites.edit", edit("intro", json!("$input"))),
        ),
    ));
    let visibility = if private { "公开" } else { "私密" };
    buttons.push(Button::new(
        format!("设为{visibility}"),
        confirm(
            format!("将“{title}”设为{visibility}收藏夹？"),
            "cloudFavorites.edit",
            edit("isPrivate", json!(!private)),
        ),
    ));
    if !default {
        buttons.push(Button::new(
            "删除",
            confirm(
                format!("删除 B 站收藏夹“{title}”和其中的所有收藏？"),
                "cloudFavorites.delete",
                json!({"folderId":folder["id"],"isDefault":false,"ownership":"created"}),
            ),
        ));
    }
    buttons
}

async fn cloud_folders(host: &Host, params: &Value, p: &mut Page) -> Result<()> {
    let pick = s(&params["pick"]);
    let source = number(&params["srcFolderId"]);
    let data = call(host, "cloudFavorites.folders", json!({"videoId":pick})).await?;
    if source != 0 {
        p.title = "选择目标收藏夹".into();
    }
    p.blocks.push(Block::Buttons(vec![
        Button::new(
            "新建私密收藏夹",
            prompt(
                "私密收藏夹名称",
                "",
                Action::Run(
                    "cloudFavorites.create",
                    json!({"title":"$input","isPrivate":true}),
                ),
            ),
        ),
        Button::new(
            "新建公开收藏夹",
            prompt(
                "公开收藏夹名称",
                "",
                Action::Run(
                    "cloudFavorites.create",
                    json!({"title":"$input","isPrivate":false}),
                ),
            ),
        ),
    ]));
    let mut shown = 0;
    for folder in list(&data["folders"]) {
        let id = number(&folder["id"]);
        let title = s(&folder["title"]);
        let collected = folder["ownership"] == "collected";
        if id == source || (collected && (!pick.is_empty() || source != 0)) {
            continue;
        }
        let mut buttons = vec![];
        let mut open = go(
            "favorites",
            json!({"tab":"cloud","folderId":id,"readOnly":collected,"subscribed":collected}),
        );
        if source != 0 {
            open = Action::None;
            let data = json!({"srcFolderId":source,"targetFolderId":id,"aids":[params["aid"]]});
            buttons.push(Button::new(
                "复制到此",
                Action::Run("cloudFavorites.copyResources", data.clone()),
            ));
            buttons.push(Button::new(
                "移到此处",
                confirm(
                    format!("将视频移动到“{title}”？"),
                    "cloudFavorites.moveResources",
                    data,
                ),
            ));
        } else if !pick.is_empty() {
            let toggle = cloud_pick(id, pick, folder["favState"] == true);
            open = toggle.action.clone();
            buttons.push(toggle);
        } else if collected {
            buttons.push(Button::new(
                "取消订阅",
                confirm(
                    format!("取消订阅“{title}”？"),
                    "cloudFavorites.unsubscribe",
                    json!({"folderId":id}),
                ),
            ));
        } else {
            buttons = cloud_edit_buttons(folder);
        }
        let scope = if collected {
            "已订阅"
        } else if folder["isPrivate"] == true {
            "私密"
        } else {
            "公开"
        };
        p.blocks.push(row(
            title,
            strings(&[
                scope,
                s(&folder["ownerName"]),
                &format!("{} 个视频", number(&folder["mediaCount"])),
            ]),
            cover(folder),
            open,
            buttons,
        ));
        shown += 1;
    }
    if shown == 0 {
        p.blocks.push(Block::Empty("暂无可用的收藏夹".into()));
    }
    p.extra = data;
    Ok(())
}

async fn resources(
    host: &Host,
    params: &Value,
    p: &mut Page,
    signed_in: bool,
    local_root: &Value,
) -> Result<()> {
    let folder_id = number(&params["folderId"]);
    let read_only = params["readOnly"] == true;
    let keyword = s(&params["keyword"]);
    let order = params["order"].as_str().unwrap_or("mtime");
    let body = json!({"folderId":folder_id,"keyword":keyword,"order":order,"page":number(&params["page"]).max(1)});
    let data = call(host, "cloudFavorites.resources", body).await?;
    p.blocks.push(Block::Section(format!(
        "{} · {}",
        s(&data["title"]),
        number(&data["mediaCount"])
    )));
    if !s(&data["intro"]).is_empty() {
        p.blocks.push(Block::Text(s(&data["intro"]).into()));
    }
    let mut filters = vec![];
    for (value, label) in [
        ("mtime", "最近收藏"),
        ("view", "最多播放"),
        ("pubtime", "最新发布"),
    ] {
        let mut next = params.clone();
        next["page"] = json!(1);
        next["order"] = json!(value);
        filters.push(tab(label, "favorites", next, order == value));
    }
    let mut search = params.clone();
    search["page"] = json!(1);
    search["keyword"] = json!("$input");
    filters.push(Button::new(
        "搜索",
        prompt("搜索收藏夹", keyword, replace("favorites", search.clone())),
    ));
    if !keyword.is_empty() {
        search["keyword"] = Value::Null;
        filters.push(Button::new(
            format!("清除“{keyword}”"),
            replace("favorites", search),
        ));
    }
    if !list(&data["items"]).is_empty() {
        filters.push(Button::new(
            "导入本地",
            import_menu(local_root, folder_id, s(&data["title"])),
        ));
    }
    if !read_only {
        filters.push(Button::new(
            "清理失效视频",
            confirm(
                "清理此收藏夹里的所有失效视频？",
                "cloudFavorites.cleanInvalid",
                json!({"folderId":folder_id}),
            ),
        ));
    } else if signed_in && params["subscribed"] != true {
        let subscribed = data["isSubscribed"] == true;
        filters.push(if subscribed {
            Button::new(
                "取消订阅",
                confirm(
                    "取消订阅此收藏夹？",
                    "cloudFavorites.unsubscribe",
                    json!({"folderId":folder_id}),
                ),
            )
        } else {
            Button::new(
                "订阅",
                Action::Run("cloudFavorites.subscribe", json!({"folderId":folder_id})),
            )
        });
    }
    p.blocks.push(Block::Buttons(filters));
    for item in list(&data["items"]) {
        let invalid = item["invalid"] == true;
        let mut buttons = vec![];
        if !read_only && number(&item["aid"]) > 0 {
            if !invalid {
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
        let time = clock(number(&item["durationMs"]));
        let meta = if invalid {
            "视频已失效".into()
        } else {
            strings(&[s(&item["creator"]), &time])
        };
        p.blocks.push(row(
            s(&item["title"]),
            meta,
            cover(item),
            if invalid {
                Action::None
            } else {
                detail(video_id(item))
            },
            buttons,
        ));
    }
    if list(&data["items"]).is_empty() {
        p.blocks.push(Block::Empty(
            if keyword.is_empty() {
                "此收藏夹暂无视频"
            } else {
                "没有匹配的视频"
            }
            .into(),
        ));
    }
    next_page(p, "favorites", params, data["hasMore"] == true);
    p.extra = data;
    Ok(())
}

async fn followed(host: &Host, params: &Value, p: &mut Page) -> Result<()> {
    let kind = number(&params["followType"]).max(1);
    let status = number(&params["followStatus"]);
    let data = call(
        host,
        "pgc.followList",
        json!({
            "followType":kind,"followStatus":status,"page":number(&params["page"]).max(1)
        }),
    )
    .await?;
    let mut filters = vec![];
    for (value, label) in [(1, "追番"), (2, "追剧")] {
        filters.push(tab(
            label,
            "favorites",
            json!({"tab":"pgc","followType":value,"followStatus":status}),
            kind == value,
        ));
    }
    p.blocks.push(Block::Buttons(filters));
    let labels = ["全部", "想看", "在看", "看过"];
    p.blocks.push(Block::Buttons(
        labels
            .iter()
            .enumerate()
            .map(|(i, label)| {
                tab(
                    label,
                    "favorites",
                    json!({"tab":"pgc","followType":kind,"followStatus":i}),
                    status == i as u64,
                )
            })
            .collect(),
    ));
    for item in list(&data["items"]) {
        let season = number(&item["seasonId"]);
        let current = number(&item["followStatus"]);
        let mut buttons: Vec<_> = labels
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, label)| {
                Button::new(
                    *label,
                    Action::Run(
                        "pgc.followStatusUpdate",
                        json!({"seasonId":season,"status":i}),
                    ),
                )
                .active(current == i as u64)
            })
            .collect();
        buttons.push(Button::new(
            "取消追看",
            confirm(
                format!("不再追看“{}”？", s(&item["title"])),
                "pgc.follow",
                json!({"seasonId":season,"follow":false}),
            ),
        ));
        p.blocks.push(row(
            s(&item["title"]),
            strings(&[
                s(&item["seasonTypeName"]),
                s(&item["indexShow"]),
                s(&item["progress"]),
            ]),
            cover(item),
            detail(&format!("ss{season}")),
            buttons,
        ));
    }
    if list(&data["items"]).is_empty() {
        p.blocks
            .push(Block::Empty("当前分类还没有追看的内容".into()));
    }
    next_page(p, "favorites", params, data["hasMore"] == true);
    p.extra = data;
    Ok(())
}

async fn timeline(host: &Host, params: &Value, p: &mut Page) -> Result<()> {
    let kind = number(&params["timelineType"]).max(1);
    let data = call(host, "pgc.timeline", json!({"timelineType":kind})).await?;
    p.blocks.push(Block::Buttons(vec![
        tab(
            "番剧",
            "favorites",
            json!({"tab":"timeline","timelineType":1}),
            kind == 1,
        ),
        tab(
            "国创",
            "favorites",
            json!({"tab":"timeline","timelineType":4}),
            kind == 4,
        ),
    ]));
    let days = list(&data["days"]);
    if days.is_empty() {
        p.extra = data;
        p.blocks.push(Block::Empty("近期暂无更新计划".into()));
        return Ok(());
    }
    let selected = days
        .iter()
        .find(|d| !params["date"].is_null() && d["date"] == params["date"])
        .or_else(|| days.iter().find(|d| d["isToday"] == true))
        .unwrap_or(&days[0]);
    p.blocks.push(Block::Buttons(
        days.iter()
            .map(|d| {
                let label = if d["isToday"] == true {
                    "今天"
                } else {
                    s(&d["date"])
                };
                tab(
                    label,
                    "favorites",
                    json!({"tab":"timeline","timelineType":kind,"date":d["date"]}),
                    d["date"] == selected["date"],
                )
            })
            .collect(),
    ));
    for item in list(&selected["episodes"]) {
        let published = item["published"] == true;
        let meta = strings(&[
            s(&item["pubTime"]),
            s(&item["pubIndex"]),
            s(&item["delayIndex"]),
            s(&item["delayReason"]),
        ]);
        let id = if published && item["delayed"] != true && number(&item["epId"]) > 0 {
            format!("ep{}", number(&item["epId"]))
        } else {
            format!("ss{}", number(&item["seasonId"]))
        };
        p.blocks.push(row(
            s(&item["title"]),
            meta,
            cover(item),
            detail(&id),
            vec![],
        ));
    }
    if list(&selected["episodes"]).is_empty() {
        p.blocks.push(Block::Empty("这天暂无更新".into()));
    }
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

// Fetch the complete unfiltered folder before writing any records. The page
// guard mirrors the original client and also bounds a broken repeating cursor.
pub(super) async fn import_local(host: &Host, data: Value) -> Result<String> {
    let folder_id = number(&data["folderId"]);
    let target = s(&data["targetId"]);
    let name = s(&data["name"]);
    if target.is_empty() && name.is_empty() {
        return Err("请输入本地收藏夹名称".into());
    }
    let mut seen = HashSet::new();
    let mut videos = Vec::new();
    let mut skipped = 0;
    let mut has_more = true;
    for page in 1..=50 {
        let resources = call(
            host,
            "cloudFavorites.resources",
            json!({"folderId":folder_id,"page":page,"pageSize":20,"order":"mtime"}),
        )
        .await?;
        let items = list(&resources["items"]);
        for item in items {
            let id = video_id(item);
            if id.is_empty() || item["invalid"] == true || !seen.insert(id.to_owned()) {
                skipped += 1;
                continue;
            }
            let mut video = item.clone();
            video["videoId"] = json!(id);
            videos.push(video);
        }
        has_more = resources["hasMore"] == true && !items.is_empty();
        if !has_more {
            break;
        }
    }
    if videos.is_empty() {
        return Err("这个收藏夹中没有可导入的有效视频".into());
    }
    let id = if target.is_empty() {
        let created = call(
            host,
            "favorite.createFolder",
            json!({"parentId":data["parentId"],"name":name}),
        )
        .await?;
        created["nodeId"].clone()
    } else {
        let core = snapshot(host).await?;
        let folder = find_folder(&core["favorites"], target).ok_or("目标收藏夹已不存在")?;
        let existing: HashSet<_> = list(&folder["videoIds"]).iter().map(s).collect();
        let original = videos.len();
        videos.retain(|video| !existing.contains(video_id(video)));
        skipped += original - videos.len();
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
    let suffix = if has_more {
        "，仅处理前 50 页"
    } else {
        ""
    };
    Ok(format!(
        "已导入 {imported} 个视频，跳过 {skipped} 个失效或重复项{suffix}"
    ))
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use miaobb_native_host::{HostConfig, NativeHost};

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
