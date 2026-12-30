use super::*;
use crate::bindings::Program;

#[derive(Deserialize)]
struct Creators {
    live: Vec<usize>,
    items: Vec<usize>,
}

pub(crate) async fn following_portal(host: &Host, owner: &impl CatalogOwner) -> Result<Value> {
    let (portal, blocked) = tokio::join!(
        call(host, "following.portal", json!({})),
        Blocklist::read(host)
    );
    let mut portal = portal?;
    let blocked = blocked?;
    let project = |key: &str| {
        items(&portal[key])
            .iter()
            .map(|user| {
                json!({
                    "mid":comments::id(&user["mid"]),"live":num(&user["roomId"])>0,
                    "blocked":blocked.creators.contains(&num(&user["mid"]))
                })
            })
            .collect::<Vec<_>>()
    };
    let selection: Creators = owner
        .decide(json!({"type":"creators","live":project("liveUsers"),"items":project("items")}))
        .await?;
    for (key, indices) in [("items", selection.items), ("liveUsers", selection.live)] {
        if let Some(users) = portal[key].as_array_mut() {
            *users = select(users, indices)?;
        }
    }
    Ok(portal)
}

pub(super) fn select(data: &mut [Value], indices: Vec<usize>) -> Result<Vec<Value>> {
    indices
        .into_iter()
        .map(|i| {
            data.get_mut(i)
                .map(Value::take)
                .ok_or_else(|| "列表索引无效".to_owned())
        })
        .collect()
}

#[derive(Deserialize)]
pub(super) struct Feed {
    mode: String,
    source: String,
    tabs: Vec<(String, String)>,
}

pub(super) fn feed_plan(program: &Program, route: &Route) -> Result<Feed> {
    program
        .social(&json!({"type":"feed","mode":token(&route.params["feedType"])}))
        .map_err(|_| "关注分类加载失败，请重试".into())
}

#[derive(Deserialize)]
struct Posts {
    selected: Vec<Post>,
    refill: bool,
    next: bool,
}
#[derive(Deserialize)]
struct Post {
    index: usize,
    visible: bool,
    origin: Origin,
    comments: CommentLink,
    like: bool,
    article: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Origin {
    Deleted,
    Show,
    Hide,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum CommentLink {
    Typed,
    Video,
    None,
}

fn typed(item: &Value) -> bool {
    !s(&item["commentIdStr"]).is_empty() && num(&item["commentType"]) != 0
}

fn post_rows(list: &Value, blocked: &Blocklist) -> Vec<Value> {
    items(list).iter().map(|item|{
        let origin=&item["orig"];
        json!({
            "kind":token(&item["kind"]),"video":item["video"].is_object(),
            "blocked":blocked.hides(&item["authorMid"],s(&item["text"]))
                ||blocked.hides(&item["video"]["authorId"],s(&item["video"]["title"])),
            "deleted":yes(&origin["deleted"]),
            "origin":origin.is_object()&&!blocked.hides(&origin["authorMid"],s(&origin["text"])),
            "typed":typed(item),"aid":num(&item["video"]["aid"])>0,
            "article":yes(&item["hasFullArticle"]),"liked":yes(&item["liked"]),
        })
    }).collect()
}

fn planned_tabs(route: &Route, key: &str, entries: &[(String, String)]) -> Block {
    let options = entries
        .iter()
        .map(|(id, label)| (id.as_str(), label.as_str()))
        .collect::<Vec<_>>();
    tabs(route, key, &options)
}

pub(super) async fn following(
    host: &Host,
    route: &Route,
    plan: Feed,
    owner: &impl CatalogOwner,
) -> Result<Page> {
    let mut out = page("关注动态");
    let p = &route.params;
    let mut payload = json!({"feedType":plan.source,"offset":p["offset"],"hostMid":p["hostMid"]});
    let (mut feed, blocked) = tokio::join!(
        call(host, "following.feed", payload.clone()),
        Blocklist::read(host)
    );
    let blocked = blocked?;
    out.blocks.push(planned_tabs(route, "feedType", &plan.tabs));
    let mut offsets = HashSet::from([s(&p["offset"]).to_owned()]);
    let mut attempt = 1;
    loop {
        let mut data = match feed {
            Err(error) => {
                unavailable(&mut out, "关注动态", error);
                out.blocks.push(Block::Buttons(vec![Button::new(
                    "登录 B 站",
                    Action::Go(Route::root("login")),
                )]));
                break;
            }
            Ok(data) => data,
        };
        let offset = s(&data["offset"]);
        let result:Posts=owner.decide(json!({
            "type":"posts","mode":plan.mode,"attempt":attempt,"rich":data["dynamics"].is_array(),
            "rows":post_rows(&data["dynamics"],&blocked),"more":yes(&data["hasMore"]),
            "fresh":!offset.is_empty()&&offsets.insert(offset.to_owned()),
        })).await?;
        if result.refill {
            payload["offset"] = data["offset"].take();
            attempt += 1;
            feed = call(host, "following.feed", payload.clone()).await;
            continue;
        }
        out.extra["feedLoaded"] = true.into();
        if data["dynamics"].is_array() {
            dynamics(&mut out, &mut data["dynamics"], "dynamics", result.selected)?;
        } else {
            blocked.clips(&mut out, &data);
        }
        if result.next {
            next_offset(&mut out, route, &data);
        }
        break;
    }
    Ok(out)
}

fn next_offset(out: &mut Page, route: &Route, data: &Value) {
    let target = Route::new(
        route.name,
        merge(&route.params, json!({"offset":s(&data["offset"])})),
    );
    out.next = Some(target.clone());
    out.blocks.push(Block::Buttons(vec![Button::new(
        "更早的动态",
        Action::Go(target),
    )]));
}

fn dynamics(out: &mut Page, list: &mut Value, key: &str, posts: Vec<Post>) -> Result<()> {
    let rows = list.as_array_mut().ok_or("无效的动态列表")?;
    let mut selected = Vec::with_capacity(posts.len());
    let mut shown = 0;
    for post in posts {
        let item = rows.get_mut(post.index).ok_or("动态索引无效")?;
        if post.visible {
            shown += 1;
            out.blocks.push(author(item));
            dynamic_body(out, item, post.article);
            let origin = &item["orig"];
            match post.origin {
                Origin::Deleted => out.blocks.push(Block::Text(
                    s(&origin["deletedReason"]).if_empty("原动态已删除").into(),
                )),
                Origin::Show => {
                    out.blocks.push(Block::Row {
                        title: format!("转发自 {}", s(&origin["authorName"])),
                        meta: String::new(),
                        image: String::new(),
                        action: space_action(&origin["authorMid"]),
                        buttons: vec![],
                    });
                    dynamic_body(out, origin, yes(&origin["hasFullArticle"]));
                }
                Origin::Hide => {}
            }
            let mut buttons = vec![
                Button::new(
                    format!(
                        "{} {}",
                        if post.like { "点赞" } else { "已赞" },
                        count(&item["likeCount"])
                    ),
                    Action::Run(
                        "dynamic.like",
                        json!({"dynamicId":item["id"],"like":post.like}),
                    ),
                )
                .active(!post.like),
            ];
            if let Some(button) = comments_button(item, post.comments) {
                buttons.push(button);
            }
            out.blocks.push(Block::Buttons(buttons));
        }
        selected.push(item.take());
    }
    out.extra[key] = Value::Array(selected);
    if shown == 0 {
        out.blocks.push(Block::Empty("暂无可显示的动态".into()));
    }
    Ok(())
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

fn comments_button(item: &Value, link: CommentLink) -> Option<Button> {
    let params = match link {
        CommentLink::Typed => {
            json!({"oidStr":s(&item["commentIdStr"]),"replyType":num(&item["commentType"])})
        }
        CommentLink::Video => json!({"aid":item["video"]["aid"]}),
        CommentLink::None => return None,
    };
    Some(Button::new(
        format!("评论 {}", count(&item["commentCount"])),
        go("comments", params),
    ))
}

fn dynamic_body(out: &mut Page, item: &Value, article: bool) {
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
    if article {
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

#[derive(Deserialize)]
struct Article {
    comments: CommentLink,
    blocks: Vec<String>,
}

pub(super) async fn article(host: &Host, route: &Route, owner: &impl CatalogOwner) -> Result<Page> {
    let (data, core) = tokio::join!(
        call(host, "dynamic.detail", route.params.clone()),
        call(host, "app.getCoreSnapshot", json!({})),
    );
    let data = data?;
    let core = core.unwrap_or_default();
    let mut out = page(s(&data["title"]).if_empty("动态详情"));
    out.extra = json!({
        "article": data,
        "auth": core["auth"],
        "settings": core["settings"],
        "supplemented": false,
    });
    let data = &out.extra["article"];
    out.blocks.push(author(data));
    let blocks = items(&data["blocks"]);
    let plan: Article = owner
        .decide(
            json!({"type":"article","typed":typed(data),"aid":num(&data["video"]["aid"])>0,
        "blocks":blocks.iter().map(|v|token(&v["kind"])).collect::<Vec<_>>()}),
        )
        .await?;
    if plan.blocks.len() != blocks.len() {
        return Err("动态正文不完整".into());
    }
    for (block, kind) in blocks.iter().zip(plan.blocks) {
        let text = s(&block["text"]);
        match kind.as_str() {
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
    if let Some(comments) = comments_button(data, plan.comments) {
        out.blocks.push(Block::Buttons(vec![comments]));
    }
    Ok(out)
}

pub async fn dynamic_supplement(
    host: &Host,
    route: &Route,
    extra: &Value,
    query: CommentQuery,
) -> Result<Value> {
    let article = &extra["article"];
    if !article.is_object() || route.name != "dynamic" {
        return Err("缺少动态详情".into());
    }
    let mut result = extra.clone();
    result["supplemented"] = json!(true);
    let p = &route.params;
    let Some(payload) = query.target.clone() else {
        return Ok(result);
    };
    let append = query.append;
    result["commentSort"] = json!(query.sort);
    if !p["_retryNonce"].is_null() {
        result["_retryHandled"] = p["_retryNonce"].clone();
    }
    let (comments, blocked) = tokio::join!(query.panel(host, p, payload), Blocklist::read(host),);
    match blocked {
        Ok(blocked) => video::set_watch_comments(&mut result, comments, append, &blocked),
        Err(error) if append => result["commentsMoreError"] = json!(error),
        Err(error) => {
            result["comments"] = Value::Null;
            result["commentsError"] = json!(error);
        }
    }
    Ok(result)
}

pub fn apply_dynamic_supplement(page: &mut Page, extra: Value) {
    if !extra["article"].is_object() || page.extra["article"]["id"] != extra["article"]["id"] {
        return;
    }
    // Only the discussion fields belong to this response.
    // The article may already contain an acknowledged like or follow.
    for field in [
        "supplemented",
        "commentSort",
        "comments",
        "commentsError",
        "commentsMoreError",
        "_retryHandled",
    ] {
        if let Some(value) = extra.get(field) {
            page.extra[field] = value.clone();
        } else if let Some(fields) = page.extra.as_object_mut() {
            fields.remove(field);
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Space {
    tab: String,
    tabs: Vec<(String, String)>,
    orders: Vec<(String, String)>,
    profile: Profile,
    search: Option<String>,
}
#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Profile {
    Reuse,
    Skip,
    Fetch,
}
#[derive(Deserialize)]
struct SpaceResult {
    actions: bool,
    assign: bool,
    unblock: bool,
    manage: bool,
    content: String,
    limited: bool,
    pager: bool,
    next: bool,
}

pub(super) fn space_plan(program: &Program, route: &Route, profile: &Value) -> Result<Space> {
    let p = &route.params;
    program
        .social(
            &json!({"type":"space","tab":token(&p["tab"]),"mid":comments::id(&p["mid"]),
        "profile":comments::id(&profile["mid"]),"skip":yes(&p["_skipProfile"]),
        "collection":route.name=="collection"}),
        )
        .map_err(|_| "空间分类加载失败，请重试".into())
}

pub(super) async fn space(
    host: &Host,
    route: &Route,
    plan: Space,
    owner: &impl CatalogOwner,
    resources: ReadResources,
) -> Result<Page> {
    let p = &route.params;
    let mid = num(&p["mid"]);
    if mid == 0 {
        return Err("无效的 UP 主 ID".into());
    }
    if plan.tab == "collection" {
        let (data, blocked) = tokio::join!(
            call(host, "space.collectionArchives", p.clone()),
            Blocklist::read(host)
        );
        let data = data?;
        let mut out = page(s(&data["title"]).if_empty("合集"));
        let profile = (plan.profile == Profile::Reuse).then_some(&resources.profile);
        out.extra = json!({"total":data["total"],"profile":profile,"folder":resources.folder});
        blocked?.clips(&mut out, &data);
        pager(&mut out, route, &data, owner).await?;
        return Ok(out);
    }
    let tab = plan.tab.as_str();
    let method = match tab {
        "dynamics" => "space.dynamics",
        "collections" => "space.collections",
        "favorites" => "space.favorites",
        "coins" => "space.coinedVideos",
        "likes" => "space.likedVideos",
        "followings" => "space.followings",
        "followers" => "space.followers",
        "videos" => "space.videos",
        _ => return Err("无效的空间分类".into()),
    };

    let (profile, data, blocked, core) = tokio::join!(
        async {
            match plan.profile {
                Profile::Reuse => Ok(resources.profile),
                Profile::Skip => Ok(Value::Null),
                Profile::Fetch => call(host, "space.profile", json!({"mid":mid})).await,
            }
        },
        call(host, method, p.clone()),
        Blocklist::read(host),
        call(host, "app.getCoreSnapshot", json!({})),
    );
    let blocked = blocked?;
    let result = data.as_ref().ok().unwrap_or(&Value::Null);
    let offset = s(&result["offset"]);
    let view: SpaceResult = owner
        .decide(json!({
            "type":"spaceResult","tab":tab,"account":core.is_ok(),
            "self":core.as_ref().is_ok_and(|snapshot|num(&snapshot["auth"]["user"]["id"])==mid),
            "following":profile.as_ref().is_ok_and(|user|yes(&user["following"])),
            "blocked":blocked.creators.contains(&mid),"hidden":yes(&result["privacyHidden"]),
            "limited":yes(&result["limitedByPrivacy"]),"empty":items(&result["items"]).is_empty(),
            "more":yes(&result["hasMore"]),"fresh":!offset.is_empty()&&offset!=s(&p["offset"]),
        }))
        .await?;
    let mut out = page("个人空间");
    match profile {
        Ok(user) if user.is_object() => {
            out.extra["profile"] = user.clone();
            let mut actions = Vec::new();
            if view.actions {
                actions.push(follow_button(&user["mid"], yes(&user["following"])));
                if view.assign {
                    actions.push(groups::assign_button(&user));
                }
                if view.unblock {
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
        Ok(_) => {}
        Err(error) => out.extra["profileError"] = Value::String(error),
    }
    out.blocks.push(Block::Buttons(
        plan.tabs
            .iter()
            .map(|(kind, label)| {
                Button::new(
                    label,
                    Action::Replace(Route::new("space", json!({"mid":mid,"tab":kind}))),
                )
                .active(kind == tab)
            })
            .collect(),
    ));
    if !plan.orders.is_empty() {
        out.blocks.push(planned_tabs(route, "order", &plan.orders));
    }
    if let Some(label) = plan.search.as_deref() {
        let keyword = s(&p["keyword"]);
        let mut search = vec![Button::new(
            label,
            input(label, keyword, filter(route, json!({"keyword":"$input"}))),
        )];
        if view.manage {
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
    let mut data = match data {
        Err(error) => {
            out.extra["feedError"] = Value::String(error);
            return Ok(out);
        }
        Ok(data) => data,
    };
    for key in ["privacyHidden", "limitedByPrivacy", "total"] {
        out.extra[key] = data[key].clone();
    }
    if view.content == "hidden" {
        out.blocks
            .push(Block::Empty("这位用户没有公开此列表".into()));
        return Ok(out);
    }
    let list = items(&data["items"]);
    match view.content.as_str() {
        "empty" => out.blocks.push(Block::Empty("此列表暂无内容".into())),
        "posts" => {
            let posts: Posts = owner
                .decide(json!({"type":"posts","mode":"all","attempt":1,"rich":true,
                "rows":post_rows(&data["items"],&blocked),"fresh":false,"more":false}))
                .await?;
            dynamics(&mut out, &mut data["items"], "items", posts.selected)?;
        }
        "users" => {
            for user in list {
                out.blocks.push(browse::user_row(user));
            }
        }
        "collections" | "favorites" => {
            for folder in list {
                let (count_key, target) = if view.content == "collections" {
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
        "videos" => blocked.clips(&mut out, &data),
        _ => return Err("空间内容类型无效".into()),
    }
    if view.content != "posts" {
        out.extra["items"] = data["items"].take();
    }
    if view.next {
        next_offset(&mut out, route, &data);
    }
    if view.limited {
        out.blocks
            .push(Block::Text("受隐私设置限制，只能查看部分内容。".into()));
    }
    if view.pager {
        pager(&mut out, route, &data, owner).await?;
    }
    Ok(out)
}
