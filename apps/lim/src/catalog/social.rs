use super::*;

pub(super) async fn following(host: &Host, route: &Route) -> Result<Page> {
    let mut out = page("关注动态");
    let p = &route.params;
    let kind = s(&p["feedType"]).if_empty("all");
    let payload = json!({"feedType":kind,"offset":p["offset"],"hostMid":p["hostMid"]});
    let (portal, feed, blocked) = tokio::join!(
        call(host, "following.portal", json!({})),
        call(host, "following.feed", payload),
        Blocklist::read(host)
    );
    let blocked = blocked?;
    out.blocks.push(tabs(
        route,
        "feedType",
        &[("all", "全部动态"), ("video", "视频"), ("draw", "图文")],
    ));
    if let Ok(mut portal) = portal {
        for key in ["items", "liveUsers"] {
            if let Some(users) = portal[key].as_array_mut() {
                users.retain(|user| !blocked.creators.contains(&num(&user["mid"])));
            }
        }
        out.extra["portal"] = portal.clone();
        let selected = num(&p["hostMid"]);
        let users = items(&portal["items"]);
        let mut authors = vec![
            Button::new("全部 UP 主", filter(route, json!({"hostMid":null}))).active(selected == 0),
        ];
        for user in users {
            let label = s(&user["name"]);
            let label = if yes(&user["hasUpdate"]) {
                format!("• {label}")
            } else {
                label.to_owned()
            };
            authors.push(
                Button::new(label, filter(route, json!({"hostMid":user["mid"]})))
                    .active(selected == num(&user["mid"])),
            );
        }
        if authors.len() > 1 {
            out.blocks.push(Block::Buttons(authors));
        }
        let live: Vec<_> = items(&portal["liveUsers"])
            .iter()
            .filter(|user| num(&user["roomId"]) > 0)
            .map(|user| {
                Button::new(
                    format!("{} 在直播", s(&user["name"])),
                    go("live", json!({"roomId":user["roomId"]})),
                )
            })
            .collect();
        if !live.is_empty() {
            out.blocks.push(Block::Buttons(live));
        }
    } else if let Err(error) = portal
        && feed.is_ok()
    {
        unavailable(&mut out, "关注列表", error);
    }
    match feed {
        Ok(data) => {
            out.extra["dynamics"] = data["dynamics"].clone();
            if data["dynamics"].is_array() {
                dynamics(&mut out, route, &data, "dynamics", &blocked);
            } else {
                blocked.clips(&mut out, &data);
                next_offset(&mut out, route, &data);
            }
        }
        Err(error) => {
            unavailable(&mut out, "关注动态", error);
            out.blocks.push(Block::Buttons(vec![Button::new(
                "登录 B 站",
                Action::Go(Route::root("login")),
            )]));
        }
    }
    Ok(out)
}

fn next_offset(out: &mut Page, route: &Route, data: &Value) {
    let offset = s(&data["offset"]);
    if yes(&data["hasMore"]) && !offset.is_empty() && offset != s(&route.params["offset"]) {
        // There is no reversible numeric page for dynamic feeds. Keep the
        // old cursor on the navigation stack for the Back action.
        let target = Route::new(route.name, merge(&route.params, json!({"offset":offset})));
        out.next = Some(target.clone());
        out.blocks.push(Block::Buttons(vec![Button::new(
            "更早的动态",
            Action::Go(target),
        )]));
    }
}

fn dynamics(out: &mut Page, route: &Route, data: &Value, key: &str, blocked: &Blocklist) {
    let mut shown = 0;
    for item in items(&data[key]) {
        if blocked.hides(&item["authorMid"], s(&item["text"]))
            || blocked.hides(&item["video"]["authorId"], s(&item["video"]["title"]))
        {
            continue;
        }
        shown += 1;
        out.blocks.push(author(item));
        dynamic_body(out, item);
        let origin = &item["orig"];
        if yes(&origin["deleted"]) {
            out.blocks.push(Block::Text(
                s(&origin["deletedReason"]).if_empty("原动态已删除").into(),
            ));
        } else if origin.is_object() && !blocked.hides(&origin["authorMid"], s(&origin["text"])) {
            out.blocks.push(Block::Row {
                title: format!("转发自 {}", s(&origin["authorName"])),
                meta: String::new(),
                image: String::new(),
                action: space_action(&origin["authorMid"]),
                buttons: vec![],
            });
            dynamic_body(out, origin);
        }
        let liked = yes(&item["liked"]);
        let mut buttons = vec![
            Button::new(
                format!(
                    "{} {}",
                    if liked { "已赞" } else { "点赞" },
                    count(&item["likeCount"])
                ),
                Action::Run(
                    "dynamic.like",
                    json!({"dynamicId":item["id"],"like":!liked}),
                ),
            )
            .active(liked),
        ];
        if let Some(button) = comments_button(item) {
            buttons.push(button);
        }
        out.blocks.push(Block::Buttons(buttons));
    }
    if shown == 0 {
        out.blocks.push(Block::Empty("暂无可显示的动态".into()));
    }
    next_offset(out, route, data);
}

fn author(item: &Value) -> Block {
    Block::Row {
        title: s(&item["authorName"]).if_empty("动态").to_owned(),
        meta: s(&item["pubTimeLabel"]).to_owned(),
        image: s(&item["authorAvatarUrl"]).to_owned(),
        action: space_action(&item["authorMid"]),
        buttons: vec![],
    }
}

fn comments_button(item: &Value) -> Option<Button> {
    let oid = s(&item["commentIdStr"]);
    let reply_type = num(&item["commentType"]);
    let params = if !oid.is_empty() && reply_type != 0 {
        json!({"oidStr":oid,"replyType":reply_type})
    } else if num(&item["video"]["aid"]) > 0 {
        json!({"aid":item["video"]["aid"]})
    } else {
        return None;
    };
    Some(Button::new(
        format!("评论 {}", count(&item["commentCount"])),
        go("comments", params),
    ))
}

fn dynamic_body(out: &mut Page, item: &Value) {
    if !s(&item["title"]).is_empty() {
        out.blocks.push(Block::Section(s(&item["title"]).into()));
    }
    if !s(&item["text"]).is_empty() {
        out.blocks.push(Block::Text(s(&item["text"]).into()));
    }
    let mut media = Vec::new();
    if item["video"].is_object() {
        media.push(clip_card(&item["video"]));
    }
    if item["live"].is_object() {
        media.push(browse::room_card(&item["live"]));
    }
    let pgc = &item["pgc"];
    if pgc.is_object() {
        let id = if num(&pgc["epId"]) > 0 {
            format!("ep{}", num(&pgc["epId"]))
        } else {
            format!("ss{}", num(&pgc["seasonId"]))
        };
        media.push(Card {
            title: s(&pgc["title"]).to_owned(),
            meta: join(&[s(&pgc["badge"]), s(&pgc["playText"])]),
            cover: s(&pgc["coverUrl"]).into(),
            badge: s(&pgc["durationText"]).into(),
            action: go("detail", json!({"videoId":id})),
        });
    }
    for image in items(&item["images"]) {
        media.push(picture(s(&image["url"]), s(&image["caption"])));
    }
    if !media.is_empty() {
        out.blocks.push(Block::Grid(media));
    }
    if yes(&item["hasFullArticle"]) {
        out.blocks.push(Block::Buttons(vec![Button::new(
            "阅读全文",
            go("dynamic", json!({"dynamicId":item["id"]})),
        )]));
    }
}

pub(super) fn picture(url: &str, caption: &str) -> Card {
    Card {
        title: caption.to_owned(),
        meta: String::new(),
        cover: url.to_owned(),
        badge: String::new(),
        action: go("image", json!({"url":url,"caption":caption})),
    }
}

pub(super) async fn article(host: &Host, route: &Route) -> Result<Page> {
    let data = call(host, "dynamic.detail", route.params.clone()).await?;
    let mut out = page(s(&data["title"]).if_empty("动态详情"));
    out.extra["article"] = data.clone();
    out.blocks.push(author(&data));
    for block in items(&data["blocks"]) {
        let text = s(&block["text"]);
        match s(&block["kind"]) {
            "heading" => out.blocks.push(Block::Section(text.into())),
            "quote" => out.blocks.push(Block::Text(format!("「{text}」"))),
            "code" => out.blocks.push(Block::Text(s(&block["content"]).into())),
            "list" => {
                let ordered = yes(&block["ordered"]);
                for (i, entry) in items(&block["items"]).iter().enumerate() {
                    let marker = if ordered {
                        format!("{}.", i + 1)
                    } else {
                        "•".into()
                    };
                    out.blocks
                        .push(Block::Text(format!("{marker}  {}", s(entry))));
                }
            }
            "image" => out
                .blocks
                .push(Block::Hero(picture(s(&block["url"]), s(&block["caption"])))),
            "divider" => {}
            _ if !text.is_empty() => out.blocks.push(Block::Text(text.into())),
            _ => {}
        }
    }
    if let Some(comments) = comments_button(&data) {
        out.blocks.push(Block::Buttons(vec![comments]));
    }
    Ok(out)
}

const SPACE_TABS: &[(&str, &str)] = &[
    ("videos", "投稿"),
    ("dynamics", "动态"),
    ("collections", "合集"),
    ("favorites", "收藏"),
    ("coins", "投币"),
    ("likes", "点赞"),
    ("followings", "关注"),
    ("followers", "粉丝"),
];

pub(super) async fn space(host: &Host, route: &Route) -> Result<Page> {
    let p = &route.params;
    let mid = num(&p["mid"]);
    if mid == 0 {
        return Err("无效的 UP 主 ID".into());
    }
    if route.name == "collection" {
        let (data, blocked) = tokio::join!(
            call(host, "space.collectionArchives", p.clone()),
            Blocklist::read(host)
        );
        let data = data?;
        let mut out = page(s(&data["title"]).if_empty("合集"));
        out.extra = json!({"total":data["total"],"profile":p["_profile"],"folder":p["_folder"]});
        blocked?.clips(&mut out, &data);
        pager(&mut out, route, &data);
        return Ok(out);
    }
    let tab = s(&p["tab"]).if_empty("videos");
    let method = match tab {
        "dynamics" => "space.dynamics",
        "collections" => "space.collections",
        "favorites" => "space.favorites",
        "coins" => "space.coinedVideos",
        "likes" => "space.likedVideos",
        "followings" => "space.followings",
        "followers" => "space.followers",
        _ => "space.videos",
    };
    let (profile, data, blocked, core) = tokio::join!(
        call(host, "space.profile", json!({"mid":mid})),
        call(host, method, p.clone()),
        Blocklist::read(host),
        call(host, "app.getCoreSnapshot", json!({})),
    );
    let blocked = blocked?;
    let mut out = page("个人空间");
    match profile {
        Ok(user) => {
            out.extra["profile"] = user.clone();
            let mut actions = Vec::new();
            if core
                .as_ref()
                .is_ok_and(|snapshot| num(&snapshot["auth"]["user"]["id"]) != mid)
            {
                actions.push(follow_button(&user["mid"], yes(&user["following"])));
                if yes(&user["following"]) {
                    actions.push(groups::assign_button(&user));
                }
                if blocked.creators.contains(&mid) {
                    actions.push(Button::new(
                        "取消屏蔽",
                        Action::Run("blocklist.removeUp", json!({"mid":mid})),
                    ));
                } else {
                    actions.push(Button::new(
                        "屏蔽",
                        confirm(
                            "屏蔽此 UP 主的视频、动态与评论？",
                            Action::Run("blocklist.addUp", json!({"mid":mid,"name":user["name"]})),
                        ),
                    ));
                }
            }
            out.blocks.push(Block::Row {
                title: s(&user["name"]).to_owned(),
                meta: format!(
                    "{} 粉丝  ·  {} 关注  ·  {} 获赞  ·  {} 投稿",
                    count(&user["fans"]),
                    count(&user["followingCount"]),
                    count(&user["likeNum"]),
                    count(&user["archiveCount"])
                ),
                image: s(&user["avatarResourceId"]).into(),
                action: Action::None,
                buttons: actions,
            });
            if !s(&user["sign"]).is_empty() {
                out.blocks.push(Block::Text(s(&user["sign"]).into()));
            }
        }
        Err(error) => unavailable(&mut out, "个人资料", error),
    }
    out.blocks.push(Block::Buttons(
        SPACE_TABS
            .iter()
            .map(|&(kind, label)| {
                Button::new(
                    label,
                    Action::Replace(Route::new("space", json!({"mid":mid,"tab":kind}))),
                )
                .active(kind == tab)
            })
            .collect(),
    ));
    if tab == "videos" {
        out.blocks.push(tabs(
            route,
            "order",
            &[
                ("pubdate", "最新发布"),
                ("click", "最多播放"),
                ("stow", "最多收藏"),
            ],
        ));
    }
    if matches!(tab, "videos" | "followings") {
        let keyword = s(&p["keyword"]);
        let label = if tab == "videos" {
            "搜索投稿"
        } else {
            "搜索关注"
        };
        let mut search = vec![Button::new(
            label,
            input(label, keyword, filter(route, json!({"keyword":"$input"}))),
        )];
        if tab == "followings"
            && core
                .as_ref()
                .is_ok_and(|snapshot| num(&snapshot["auth"]["user"]["id"]) == mid)
        {
            search.push(Button::new("管理分组", Action::Go(Route::root("groups"))));
        }
        if !keyword.is_empty() {
            search.push(Button::new(
                format!("清除「{keyword}」"),
                filter(route, json!({"keyword":null})),
            ));
        }
        out.blocks.push(Block::Buttons(search));
    }
    let data = match data {
        Err(error) => {
            unavailable(&mut out, "空间内容", error);
            return Ok(out);
        }
        Ok(data) => data,
    };
    for key in ["privacyHidden", "limitedByPrivacy", "total"] {
        out.extra[key] = data[key].clone();
    }
    if yes(&data["privacyHidden"]) {
        out.blocks
            .push(Block::Empty("这位用户没有公开此列表".into()));
        return Ok(out);
    }
    out.extra["items"] = data["items"].clone();
    let list = items(&data["items"]);
    if list.is_empty() {
        out.blocks.push(Block::Empty("此列表暂无内容".into()));
        if tab == "dynamics" {
            next_offset(&mut out, route, &data);
        }
    } else {
        match tab {
            "dynamics" => dynamics(&mut out, route, &data, "items", &blocked),
            "followings" | "followers" => {
                for user in list {
                    out.blocks.push(browse::user_row(user));
                }
            }
            "collections" | "favorites" => {
                for folder in list {
                    let (count_key, target) = if tab == "collections" {
                        (
                            "total",
                            go(
                                "collection",
                                json!({"id":folder["id"],"kind":folder["kind"],"mid":mid}),
                            ),
                        )
                    } else {
                        (
                            "mediaCount",
                            go(
                                "favorites",
                                json!({"tab":"cloud","folderId":folder["id"],"readOnly":true}),
                            ),
                        )
                    };
                    out.blocks.push(Block::Row {
                        title: s(&folder["title"]).into(),
                        meta: join(&[
                            &format!("{} 个视频", count(&folder[count_key])),
                            s(&folder["description"]).if_empty(s(&folder["intro"])),
                        ]),
                        image: s(&folder["coverResourceId"]).into(),
                        action: target,
                        buttons: vec![],
                    });
                }
            }
            _ => blocked.clips(&mut out, &data),
        }
    }
    if yes(&data["limitedByPrivacy"]) {
        out.blocks
            .push(Block::Text("受隐私设置限制，只能查看部分内容。".into()));
    }
    if tab != "dynamics" {
        pager(&mut out, route, &data);
    }
    Ok(out)
}
