use super::*;
use std::collections::HashMap;

pub(super) fn header(params: &Value) -> Page {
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
    p
}

pub(super) fn present(vm: &Program, params: &Value, plan: &Value, data: Value) -> Result<Page> {
    let mut p = header(params);
    match s(&plan["kind"]) {
        "local" => local(vm, data, params, &mut p)?,
        "timeline" => timeline(vm, params, &mut p, data, number(&plan["timelineType"]))?,
        "followed" => followed(
            vm,
            params,
            &mut p,
            data,
            number(&plan["followType"]),
            number(&plan["followStatus"]),
        )?,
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
                p.blocks.push(row(
                    "收藏夹内容加载失败",
                    "请检查网络后重试",
                    "",
                    Action::Refresh,
                    vec![Button::new("重试", Action::Refresh)],
                ));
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

fn local_pick(folder: &Value, video: &str) -> Button {
    let exists = list(&folder["videoIds"]).iter().any(|id| id == video);
    let payload = json!({"folderId":folder["id"],"videoId":video});
    if exists {
        Button::new("取消收藏", Action::Run("favorite.removeVideo", payload)).active(true)
    } else {
        Button::new("收藏", Action::Run("favorite.addVideo", payload))
    }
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
        let id = json!(id);
        core["folderId"] = id;
        p.extra = core;
        return Ok(());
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
    let id = json!(id);
    core["folderId"] = id;
    p.extra = core;
    Ok(())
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

// The default folder permits changes to its description and privacy only.
// Preserve the other fields when submitting an individual native input.
pub(crate) fn cloud_edit_buttons(folder: &Value) -> Vec<Button> {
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
    if folder["_library"]["rename"] == true {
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
    if folder["_library"]["rename"] == true {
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

fn cloud_folders(vm: &Program, params: &Value, p: &mut Page, mut data: Value) -> Result<()> {
    let pick = s(&params["pick"]);
    let source = number(&params["srcFolderId"]);
    if let Some(items) = data["folders"].as_array_mut() {
        for chunk in items.chunks_mut(BATCH) {
            let input: Vec<_> = chunk
                .iter()
                .map(|f| project(f, &["id", "ownership", "isDefault", "favState"]))
                .collect();
            let rules: Vec<Value> = decide(
                vm,
                json!({"op":"folders","p":project(params,&["pick","srcFolderId"]),"items":input}),
            )?;
            if rules.len() != chunk.len() {
                return Err("收藏夹数量不一致".into());
            }
            for (folder, rule) in chunk.iter_mut().zip(rules) {
                folder["_library"] = rule;
            }
        }
    }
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
        let mode = s(&folder["_library"]["mode"]);
        let collected = folder["_library"]["subscribed"] == true;
        if mode == "skip" {
            continue;
        }
        let mut buttons = vec![];
        let mut open = go(
            "favorites",
            json!({"tab":"cloud","folderId":id,"readOnly":folder["_library"]["readOnly"],"subscribed":collected}),
        );
        if mode == "transfer" {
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
        } else if mode == "pick" {
            let toggle = cloud_pick(id, pick, folder["_library"]["checked"] == true);
            open = toggle.action.clone();
            buttons.push(toggle);
        } else if mode == "unsubscribe" {
            buttons.push(Button::new(
                "取消订阅",
                confirm(
                    format!("取消订阅“{title}”？"),
                    "cloudFavorites.unsubscribe",
                    json!({"folderId":id}),
                ),
            ));
        } else if mode == "edit" {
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

fn resources(
    vm: &Program,
    params: &Value,
    p: &mut Page,
    signed_in: bool,
    local_root: &Value,
    data: Value,
) -> Result<()> {
    let folder_id = number(&params["folderId"]);
    let keyword = s(&params["keyword"]);
    let order = params["order"].as_str().unwrap_or("mtime");
    let policy: Value = decide(
        vm,
        json!({"op":"resources","p":controller::params(params),"signed":signed_in,"subscribed":data["isSubscribed"]==true,"count":list(&data["items"]).len()}),
    )?;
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
    if policy["importable"] == true {
        filters.push(Button::new(
            "导入本地",
            import_menu(local_root, folder_id, s(&data["title"])),
        ));
    }
    if policy["writable"] == true {
        filters.push(Button::new(
            "清理失效视频",
            confirm(
                "清理此收藏夹里的所有失效视频？",
                "cloudFavorites.cleanInvalid",
                json!({"folderId":folder_id}),
            ),
        ));
    } else if policy["subscription"] != "none" {
        let subscribed = policy["subscription"] == "unsubscribe";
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
    for chunk in list(&data["items"]).chunks(BATCH) {
        let input: Vec<_> = chunk
            .iter()
            .map(|i| json!({"aid":number(&i["aid"])>0,"invalid":i["invalid"]==true}))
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
    }
    if list(&data["items"]).is_empty() {
        p.blocks.push(Block::Empty(s(&policy["empty"]).into()));
    }
    next_page(vm, p, "favorites", params, &data, "folders")?;
    p.extra = data;
    Ok(())
}

fn followed(
    vm: &Program,
    params: &Value,
    p: &mut Page,
    data: Value,
    kind: u64,
    status: u64,
) -> Result<()> {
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
    next_page(vm, p, "favorites", params, &data, "followed")?;
    p.extra = data;
    Ok(())
}

fn timeline(vm: &Program, params: &Value, p: &mut Page, mut data: Value, kind: u64) -> Result<()> {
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
    let days: Vec<_> = days
        .iter()
        .map(|d| project(d, &["date", "isToday"]))
        .collect();
    let window: Value = decide(
        vm,
        json!({"op":"days","days":days,"date":s(&params["date"])}),
    )?;
    let idx = number(&window["index"]) as usize;
    data["_library"] = window;
    let days = list(&data["days"]);
    let selected = days.get(idx).ok_or("日历日期无效")?;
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
    let mut ordered = Vec::new();
    for chunk in list(&selected["episodes"]).chunks(BATCH) {
        let input: Vec<_> = chunk
            .iter()
            .map(|i| project(i, &["published", "delayed", "epId", "seasonId", "pubTs"]))
            .collect();
        let rules: Vec<Value> = decide(vm, json!({"op":"episodes","items":input}))?;
        if rules.len() != chunk.len() {
            return Err("剧集数量不一致".into());
        }
        let start = ordered.len();
        ordered.extend(
            chunk
                .iter()
                .zip(rules)
                .enumerate()
                .map(|(i, (item, rule))| (item, rule, start + i)),
        );
    }
    ordered.sort_by_key(|(_, rule, _)| number(&rule["order"]));
    for (item, rule, _) in &ordered {
        let meta = strings(&[
            s(&item["pubTime"]),
            s(&item["pubIndex"]),
            s(&item["delayIndex"]),
            s(&item["delayReason"]),
        ]);
        let id = s(&rule["id"]);
        p.blocks.push(row(
            s(&item["title"]),
            meta,
            cover(item),
            detail(id),
            vec![],
        ));
    }
    if ordered.is_empty() {
        p.blocks.push(Block::Empty("这天暂无更新".into()));
    }
    let indices: Vec<_> = ordered.iter().map(|(_, _, i)| *i).collect();
    data["_library"]["episodes"] = json!(indices);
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
