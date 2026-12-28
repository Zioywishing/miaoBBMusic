use super::*;
use miaobb_native_core::infrastructure::bilibili::{
    classify_bilibili_url, validate_short_link_entry,
};
use reqwest::Url;

const CATEGORIES: &[(&str, &str)] = &[
    ("rcmd", "推荐"),
    ("popular", "热门"),
    ("rank_anime", "动画"),
    ("rank_game", "游戏"),
    ("rank_knowledge", "知识"),
    ("rank_tech", "科技"),
    ("music", "音乐"),
    ("rank_life", "生活"),
];
const BOARDS: &[(&str, &str)] = &[
    ("popular", "全站热门"),
    ("weekly", "每周必看"),
    ("precious", "入站必刷"),
    ("rank_all", "全站榜"),
    ("rank_anime", "动画"),
    ("rank_music", "音乐"),
    ("rank_game", "游戏"),
    ("rank_knowledge", "知识"),
    ("rank_tech", "科技"),
    ("rank_life", "生活"),
    ("rank_food", "美食"),
    ("rank_kichiku", "鬼畜"),
    ("rank_cinephile", "影视"),
    ("rank_doc", "纪录片"),
];

pub(super) async fn feed(host: &Host, route: &Route) -> Result<Page> {
    let ranking = route.name == "ranking";
    let mut out = page(if ranking { "排行榜" } else { "发现" });
    let mut resolved = route.clone();
    let method = if ranking {
        out.blocks.push(tabs(route, "board", BOARDS));
        "feed.ranking"
    } else {
        let stored = call(host, "app.getStoredState", json!({"key":"settings"})).await?;
        let settings = &stored["value"];
        let categories = yes(&settings["showHomeCategories"]);
        let saved = if categories {
            s(&settings["lastFeedCategory"])
        } else {
            "rcmd"
        };
        let requested = s(&route.params["category"]).if_empty(saved);
        let category = CATEGORIES
            .iter()
            .find(|(id, _)| *id == requested)
            .map_or("rcmd", |(id, _)| *id);
        resolved.params = merge(
            &route.params,
            json!({
                "category":category, "page":num(&route.params["page"]).max(1),
                "freshIdx":num(&route.params["freshIdx"]).max(1)
            }),
        );
        out.blocks.push(tabs(&resolved, "category", CATEGORIES));
        out.extra = json!({"showHomeCategories":categories,"category":category});
        if categories && !s(&route.params["category"]).is_empty() && saved != category {
            call(
                host,
                "settings.update",
                json!({"lastFeedCategory":category}),
            )
            .await?;
        }
        "feed.recommended"
    };
    let params = &resolved.params;
    let weekly = ranking && params["board"] == "weekly";
    let skip_issues = yes(&params["_skipWeeklyIssues"]);
    let issues = async {
        if !weekly {
            Ok(Value::Null)
        } else if params["_weeklyIssues"].is_array() {
            Ok(json!({"items": params["_weeklyIssues"]}))
        } else if skip_issues {
            Ok(Value::Null)
        } else {
            call(host, "feed.weeklyIssues", json!({})).await
        }
    };
    let (data, blocked, issues) = tokio::join!(
        call(host, method, params.clone()),
        Blocklist::read(host),
        issues
    );
    let data = data?;
    if weekly {
        match issues {
            Ok(list) if !items(&list["items"]).is_empty() => {
                let all = items(&list["items"]);
                let selected = num(&params["weeklyNumber"]);
                out.extra["weeklyIssues"] = list["items"].clone();
                let mut choices = Vec::with_capacity(all.len());
                for (i, item) in all.iter().enumerate() {
                    let n = num(&item["number"]);
                    let active = if selected == 0 { i == 0 } else { selected == n };
                    let subject = s(&item["subject"]).if_empty(s(&item["name"]));
                    let label = if subject.is_empty() {
                        format!("第 {n} 期")
                    } else {
                        format!("第 {n} 期 · {subject}")
                    };
                    if active {
                        out.extra["weeklyName"] = item["name"].clone();
                    }
                    choices.push(
                        Button::new(
                            label,
                            filter(route, json!({"weeklyNumber":n,"weeklyName":item["name"]})),
                        )
                        .active(active),
                    );
                }
                out.blocks.push(Block::Buttons(choices));
            }
            Err(error) => unavailable(&mut out, "往期列表", error),
            _ => {}
        }
    }
    out.extra["chartLabel"] = data["chartLabel"].clone();
    out.extra["freshIdx"] = data["freshIdx"].clone();
    if !s(&data["chartLabel"]).is_empty() {
        out.blocks
            .push(Block::Section(s(&data["chartLabel"]).into()));
    }
    blocked?.clips(&mut out, &data);
    pager(&mut out, &resolved, &data);
    Ok(out)
}

const SEARCH_TABS: &[(&str, &str)] = &[
    ("video", "视频"),
    ("bangumi", "番剧"),
    ("ft", "影视"),
    ("live", "直播"),
    ("user", "UP 主"),
];

pub(super) async fn search(host: &Host, route: &Route) -> Result<Page> {
    let p = &route.params;
    let q = s(&p["query"]);
    let mut out = page(if q.is_empty() {
        "搜索".to_owned()
    } else {
        format!("搜索 · {q}")
    });
    let stored = call(host, "app.getStoredState", json!({"key":"settings"})).await?;
    out.extra = json!({"query":q,"showSearchDiscovery":yes(&stored["value"]["showSearchDiscovery"]), "history":[],"hot":[],"items":[]});
    let search_button = Button::new(
        if q.is_empty() {
            "搜索视频、番剧、影视或粘贴链接"
        } else {
            "修改关键词"
        },
        input(
            "搜索视频、番剧、影视或粘贴链接",
            q,
            go("search", json!({"query":"$input"})),
        ),
    );
    if q.is_empty() {
        out.blocks.push(Block::Buttons(vec![search_button]));
        let history = stored["value"]["showSearchHistory"] != false;
        if yes(&stored["value"]["showSearchDiscovery"]) || !s(&p["suggest"]).is_empty() {
            discovery(host, route, &mut out, history).await;
        } else if history && let Ok(data) = call(host, "search.history.list", json!({})).await {
            out.extra["history"] = data["items"].clone();
        }
        return Ok(out);
    }

    if !yes(&p["literal"])
        && let Some(target) = search_jump(host, q).await
    {
        out.blocks.push(Block::Buttons(vec![
            search_button,
            Button::new("按关键词搜索", replace(route, json!({"literal":true}))),
        ]));
        match target {
            Ok((title, action)) => out.blocks.push(Block::Row {
                title,
                meta: q.to_owned(),
                image: String::new(),
                action,
                buttons: vec![],
            }),
            Err(error) => unavailable(&mut out, "链接", error),
        }
        return Ok(out);
    }

    let tab = if p["tab"] == "users" {
        "user"
    } else {
        s(&p["tab"]).if_empty("video")
    };
    out.extra["tab"] = json!(tab);
    let buttons = SEARCH_TABS
        .iter()
        .map(|&(id, label)| {
            let params = json!({"query":q,"tab":id,"literal":p["literal"],"_skipHistory":true});
            Button::new(label, Action::Replace(Route::new("search", params))).active(id == tab)
        })
        .collect::<Vec<_>>();
    out.blocks.push(Block::Buttons(buttons));
    search_filters(&mut out, route, tab);
    let filtered = if tab == "user" {
        num(&p["userType"]) > 0 || matches!(s(&p["order"]), "fans" | "level")
    } else {
        num(&p["duration"]) > 0
            || num(&p["tid"]) > 0
            || matches!(s(&p["order"]), "click" | "pubdate" | "dm" | "stow")
            || matches!(s(&p["pubtimeRange"]), "1d" | "7d" | "180d")
    };
    if filtered {
        out.blocks.push(Block::Buttons(vec![Button::new(
            "重置筛选",
            Action::Replace(Route::new(
                "search",
                json!({"query":q,"tab":tab,"_skipHistory":true}),
            )),
        )]));
    }
    let method = match tab {
        "user" => "search.users",
        "bangumi" | "ft" => "search.pgc",
        "live" => "search.live",
        _ => "search.videos",
    };
    let mut payload = p.clone();
    if method == "search.pgc" {
        payload["searchType"] = json!(tab);
    }
    let record_history = num(&p["page"]) <= 1
        && match p["_skipHistory"].as_bool() {
            Some(skip) => !skip,
            None => tab == "video" && !filtered,
        };
    let add_history = async {
        if record_history {
            call(host, "search.history.add", json!({"keyword":q})).await?;
        }
        Ok::<_, String>(())
    };
    let (data, blocked, history) = tokio::join!(
        call(host, method, payload),
        Blocklist::read(host),
        add_history
    );
    let mut data = data?;
    let blocked = blocked?;
    // Filter the DTO and the rendered rows together. Keep the server cursor
    // and total, even when this page contains only hidden items.
    if let Some(results) = data["items"].as_array_mut() {
        results.retain(|item| match tab {
            "user" => !blocked.creators.contains(&num(&item["mid"])),
            "live" => !blocked.hides(&item["uid"], s(&item["title"])),
            "bangumi" | "ft" => true,
            _ => !blocked.hides(&item["authorId"], s(&item["title"])),
        });
    }
    if let Err(error) = history {
        unavailable(&mut out, "搜索历史", error);
    }
    out.extra["items"] = data["items"].clone();
    out.extra["total"] = data["total"].clone();
    let list = items(&data["items"]);
    if let Some(total) = data["total"].as_u64().filter(|v| *v > 0) {
        out.blocks.push(Block::Section(format!("{total} 条结果")));
    }
    if list.is_empty() {
        out.blocks.push(Block::Empty(
            "没有匹配的内容，试试其他关键词或筛选条件".into(),
        ));
    } else {
        match tab {
            "user" => {
                for item in list {
                    out.blocks.push(user_row(item));
                }
            }
            "live" => rooms(&mut out, &data),
            "bangumi" | "ft" => {
                for item in list {
                    let score = s(&item["score"]);
                    let score = if score.is_empty() {
                        String::new()
                    } else {
                        format!("{score} 分")
                    };
                    out.blocks.push(Block::Row {
                        title: s(&item["title"]).into(),
                        meta: join(&[
                            s(&item["seasonTypeName"]),
                            s(&item["areas"]),
                            s(&item["indexShow"]),
                            &score,
                            s(&item["badge"]),
                        ]),
                        image: s(&item["coverResourceId"]).into(),
                        action: go(
                            "detail",
                            json!({"videoId":format!("ss{}",num(&item["seasonId"])),"_search":item}),
                        ),
                        buttons: vec![],
                    });
                }
            }
            _ => grid(
                &mut out,
                list.iter().map(clip_card).collect(),
                "暂无可显示的视频",
            ),
        }
    }
    pager(&mut out, route, &data);
    Ok(out)
}

async fn discovery(host: &Host, route: &Route, out: &mut Page, history_enabled: bool) {
    let term = s(&route.params["suggest"]);
    if !term.is_empty() {
        match call(host, "search.suggest", json!({"term":term})).await {
            Ok(data) => {
                out.blocks.push(Block::Section(format!("与「{term}」相关")));
                let buttons = items(&data["items"])
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(search_chip)
                    .collect::<Vec<_>>();
                if !buttons.is_empty() {
                    out.blocks.push(Block::Buttons(buttons));
                } else {
                    out.blocks.push(Block::Empty("没有更多相关搜索".into()));
                }
            }
            Err(error) => unavailable(out, "搜索建议", error),
        }
        return;
    }
    let (history, hot) = tokio::join!(
        async {
            if history_enabled {
                call(host, "search.history.list", json!({})).await
            } else {
                Ok(Value::Null)
            }
        },
        call(host, "search.hot", json!({}))
    );
    match history {
        Ok(data) if !items(&data["items"]).is_empty() => {
            out.extra["history"] = data["items"].clone();
            let edit = yes(&route.params["edit"]);
            out.blocks.push(Block::Section("搜索历史".into()));
            let mut controls = items(&data["items"])
                .iter()
                .filter_map(|v| v.as_str())
                .map(|keyword| {
                    if edit {
                        Button::new(
                            format!("移除 {keyword}"),
                            Action::Run("search.history.remove", json!({"keyword":keyword})),
                        )
                    } else {
                        search_chip(keyword)
                    }
                })
                .collect::<Vec<_>>();
            controls.push(Button::new(
                if edit { "完成" } else { "管理" },
                replace(route, json!({"edit":!edit})),
            ));
            if edit {
                controls.push(Button::new(
                    "全部清空",
                    confirm(
                        "清空本机的搜索历史？",
                        Action::Run("search.history.clear", json!({})),
                    ),
                ));
            }
            out.blocks.push(Block::Buttons(controls));
        }
        Err(error) => unavailable(out, "搜索历史", error),
        _ => {}
    }
    match hot {
        Ok(data) => {
            out.extra["hot"] = data["items"].clone();
            out.extra["items"] = data["items"].clone();
            out.blocks.push(Block::Section("热门搜索".into()));
            for (i, item) in items(&data["items"]).iter().enumerate() {
                let term = s(&item["keyword"]);
                out.blocks.push(Block::Row {
                    title: format!("{:02}   {}", i + 1, s(&item["showName"]).if_empty(term)),
                    meta: String::new(),
                    image: s(&item["iconResourceId"]).into(),
                    action: go("search", json!({"query":term,"_search":item})),
                    buttons: vec![],
                });
            }
        }
        Err(error) => unavailable(out, "热门搜索", error),
    }
}

fn search_chip(query: &str) -> Button {
    Button::new(query, go("search", json!({"query":query})))
}

fn search_filters(out: &mut Page, route: &Route, tab: &str) {
    if tab == "user" {
        out.blocks.push(tabs(
            route,
            "order",
            &[
                ("default", "默认排序"),
                ("fans", "粉丝数最多"),
                ("level", "等级最高"),
            ],
        ));
        out.blocks.push(tabs(
            route,
            "userType",
            &[
                ("0", "全部"),
                ("1", "UP 主"),
                ("2", "普通用户"),
                ("3", "认证用户"),
            ],
        ));
    } else if tab == "video" {
        out.blocks.push(tabs(
            route,
            "order",
            &[
                ("totalrank", "综合"),
                ("click", "最多播放"),
                ("pubdate", "最新发布"),
                ("dm", "最多弹幕"),
                ("stow", "最多收藏"),
            ],
        ));
        out.blocks.push(tabs(
            route,
            "duration",
            &[
                ("0", "全部"),
                ("1", "10分钟内"),
                ("2", "10-30分钟"),
                ("3", "30-60分钟"),
                ("4", "60分钟以上"),
            ],
        ));
        out.blocks.push(tabs(
            route,
            "pubtimeRange",
            &[
                ("all", "全部时间"),
                ("1d", "一天内"),
                ("7d", "一周内"),
                ("180d", "半年内"),
            ],
        ));
        out.blocks.push(tabs(
            route,
            "tid",
            &[
                ("0", "全部"),
                ("1", "动画"),
                ("4", "游戏"),
                ("36", "知识"),
                ("188", "科技"),
                ("3", "音乐"),
                ("160", "生活"),
                ("211", "美食"),
                ("181", "影视"),
                ("177", "纪录片"),
                ("119", "鬼畜"),
                ("129", "舞蹈"),
                ("234", "运动"),
                ("223", "汽车"),
            ],
        ));
    }
}

pub(super) fn user_row(item: &Value) -> Block {
    let mut meta = Vec::new();
    if yes(&item["isLive"]) {
        meta.push("直播中".to_owned());
    }
    if yes(&item["mutual"]) {
        meta.push("互相关注".to_owned());
    }
    if item["fans"].is_number() {
        meta.push(format!("{} 粉丝", count(&item["fans"])));
    }
    if item["videos"].is_number() {
        meta.push(format!("{} 投稿", count(&item["videos"])));
    }
    let sign = s(&item["officialDesc"]).if_empty(s(&item["sign"]));
    if !sign.is_empty() {
        meta.push(sign.into());
    }
    Block::Row {
        title: s(&item["name"]).into(),
        meta: meta.join("  ·  "),
        image: s(&item["avatarResourceId"]).into(),
        action: go("space", json!({"mid":num(&item["mid"]),"_search":item})),
        buttons: vec![follow_button(
            &item["mid"],
            yes(&item["isFollowing"]) || yes(&item["following"]),
        )],
    }
}

// Reuse the host's exact allowlist for short links. Ordinary pasted links
// never make a request to the pasted URL, only the classified ID is used.
pub async fn search_jump(host: &Host, query: &str) -> Option<Result<(String, Action)>> {
    let identifier = query.get(..2).unwrap_or_default().to_ascii_lowercase();
    let bare = match identifier.as_str() {
        "ep" | "ss" => Some(format!("https://www.bilibili.com/bangumi/play/{query}")),
        "av" | "bv" => Some(format!("https://www.bilibili.com/video/{query}")),
        _ => None,
    };
    let candidate = if let Some(url) = bare {
        url
    } else {
        let start = query
            .find("https://")
            .or_else(|| query.find("http://"))
            .unwrap_or(0);
        let raw = query[start..]
            .split_whitespace()
            .next()?
            .trim_end_matches(['。', '，', '！', '）', '】', '》', '.', ')', ',', '!']);
        if raw.starts_with("http://") || raw.starts_with("https://") {
            raw.to_owned()
        } else if raw.contains('/') {
            format!("https://{raw}")
        } else {
            return None;
        }
    };
    let url = Url::parse(&candidate).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let target = match url.host_str()?.trim_end_matches('.') {
        "bilibili.com" | "www.bilibili.com" | "m.bilibili.com" | "space.bilibili.com"
        | "live.bilibili.com" => serde_json::to_value(classify_bilibili_url(&url)).ok()?,
        _ if validate_short_link_entry(&url).is_ok() => {
            match call(host, "link.resolveShort", json!({"url":url.as_str()})).await {
                Ok(data) => data,
                Err(error) => return Some(Err(error)),
            }
        }
        _ => return None,
    };
    let start_ms = num(&target["startSeconds"]).saturating_mul(1000);
    let (label, action) = match s(&target["targetKind"]) {
        "video" | "pgc" => {
            let id = if num(&target["epId"]) > 0 {
                format!("ep{}", num(&target["epId"]))
            } else if num(&target["seasonId"]) > 0 {
                format!("ss{}", num(&target["seasonId"]))
            } else {
                s(&target["videoId"]).to_owned()
            };
            let part = num(&target["page"]);
            let mut label = format!("打开 {id}");
            if part > 1 {
                label.push_str(&format!("  ·  P{part}"));
            }
            if start_ms > 0 {
                label.push_str(&format!("  ·  {}", clock(start_ms)));
            }
            let mut params = json!({"videoId":id});
            if part > 0 {
                params["partNumber"] = json!(part);
            }
            if target["startSeconds"].as_u64().is_some() {
                params["startMs"] = json!(start_ms);
            }
            (label, go("detail", params))
        }
        "space" => ("进入个人空间".to_owned(), space_action(&target["mid"])),
        "live" => (
            format!("进入直播间 {}", num(&target["roomId"])),
            go("live", json!({"roomId":target["roomId"]})),
        ),
        _ if bare_id(query) => return None,
        _ => return Some(Err("暂不支持这个链接，可按关键词搜索".into())),
    };
    Some(Ok((label, action)))
}

fn bare_id(query: &str) -> bool {
    !query.contains('/') && !query.contains(':')
}

pub(super) async fn live(host: &Host, route: &Route) -> Result<Page> {
    let p = &route.params;
    let room_id = num(&p["roomId"]);
    if room_id > 0 {
        let mut out = page("直播间");
        let data = call(host, "live.roomDetail", json!({"roomId":room_id})).await?;
        out.extra["room"] = data.clone();
        let mut card = room_card(&data);
        if num(&data["liveStatus"]) == 1 {
            card.action = Action::Live {
                room_id: num(&data["roomId"]),
                title: card.title.clone(),
                cover: card.cover.clone(),
            };
        } else {
            card.action = Action::None;
        }
        out.blocks.push(Block::Hero(card));
        let mut buttons = Vec::new();
        if data["following"].is_boolean() {
            buttons.push(follow_button(&data["uid"], yes(&data["following"])));
        }
        out.blocks.push(Block::Row {
            title: s(&data["uname"]).to_owned(),
            meta: format!("直播间 {}", num(&data["roomId"])),
            image: s(&data["avatarResourceId"]).into(),
            action: space_action(&data["uid"]),
            buttons,
        });
        if !s(&data["description"]).is_empty() {
            out.blocks.push(Block::Text(s(&data["description"]).into()));
        }
        return Ok(out);
    }
    let mut out = page("直播");
    let followed = p["tab"] == "followed";
    out.blocks.push(Block::Buttons(vec![
        Button::new("热门直播", filter(route, json!({"tab":"popular"}))).active(!followed),
        Button::new(
            "我的关注",
            filter(
                route,
                json!({"tab":"followed","parentAreaId":null,"areaId":null}),
            ),
        )
        .active(followed),
    ]));
    let method = if followed {
        "live.followed"
    } else {
        "live.popular"
    };
    let skip_areas = yes(&p["_skipAreas"]);
    let (data, blocked, areas) = tokio::join!(
        call(host, method, p.clone()),
        Blocklist::read(host),
        async {
            if followed {
                Ok(Value::Null)
            } else if p["_areas"].is_array() {
                Ok(json!({"items": p["_areas"]}))
            } else if skip_areas {
                Ok(Value::Null)
            } else {
                call(host, "live.areas", json!({})).await
            }
        }
    );
    if !followed {
        match areas {
            Ok(areas) if areas["items"].is_array() => {
                out.extra["areas"] = areas["items"].clone();
                area_tabs(&mut out, route, items(&areas["items"]));
            }
            Ok(_) => {}
            Err(error) => unavailable(&mut out, "直播分区", error),
        }
    }
    let mut data = data?;
    let blocked = blocked?;
    if let Some(rooms) = data["items"].as_array_mut() {
        rooms.retain(|item| !blocked.hides(&item["uid"], s(&item["title"])));
    }
    out.extra["items"] = data["items"].clone();
    rooms(&mut out, &data);
    pager(&mut out, route, &data);
    Ok(out)
}

fn area_tabs(out: &mut Page, route: &Route, areas: &[Value]) {
    let parent = num(&route.params["parentAreaId"]);
    let area = num(&route.params["areaId"]);
    let mut parents = vec![
        Button::new(
            "全部分区",
            filter(route, json!({"parentAreaId":null,"areaId":null})),
        )
        .active(parent == 0),
    ];
    for item in areas {
        let id = num(&item["id"]);
        parents.push(
            Button::new(
                s(&item["name"]),
                filter(route, json!({"parentAreaId":id,"areaId":null})),
            )
            .active(parent == id),
        );
    }
    out.blocks.push(Block::Buttons(parents));
    if let Some(selected) = areas.iter().find(|a| num(&a["id"]) == parent) {
        let mut sub =
            vec![Button::new("全部", filter(route, json!({"areaId":null}))).active(area == 0)];
        for item in items(&selected["subAreas"]) {
            let id = num(&item["id"]);
            sub.push(
                Button::new(s(&item["name"]), filter(route, json!({"areaId":id})))
                    .active(area == id),
            );
        }
        if sub.len() > 1 {
            out.blocks.push(Block::Buttons(sub));
        }
    }
}

fn rooms(out: &mut Page, data: &Value) {
    let cards = items(&data["items"]).iter().map(room_card).collect();
    grid(out, cards, "当前没有正在直播的房间");
}

pub(super) fn room_card(room: &Value) -> Card {
    let live = num(&room["liveStatus"]) == 1;
    Card {
        title: s(&room["title"]).to_owned(),
        meta: join(&[
            s(&room["uname"]),
            s(&room["areaName"]).if_empty(s(&room["cateName"])),
        ]),
        cover: s(&room["coverResourceId"])
            .if_empty(s(&room["coverUrl"]))
            .to_owned(),
        badge: if live {
            format!("直播中  {}", count(&room["online"]))
        } else {
            "未开播".into()
        },
        action: go("live", json!({"roomId":room["roomId"],"_search":room})),
    }
}
