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
    binding: crate::bindings::view::PostBinding,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Origin {
    Deleted,
    Show,
    Hide,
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
            "hasId":!s(&item["id"]).is_empty(), "dynamic":num(&item["id"])>0,
            "videoId":(["bvid","id","videoId"].iter().any(|k|!s(&item["video"][k]).is_empty())),
            "videoComments":matches!(num(&item["commentType"]),0|1),
            "article":yes(&item["hasFullArticle"]),"liked":yes(&item["liked"]),
        })
    }).collect()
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
    let mut offsets = HashSet::from([s(&p["offset"]).to_owned()]);
    let mut attempt = 1;
    loop {
        let mut data = match feed {
            Err(error) => {
                unavailable(&mut out, "关注动态", error);
                out.extra["loginPrompt"] = true.into();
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
    out.next = Some(target);
}

fn dynamics(out: &mut Page, list: &mut Value, key: &str, posts: Vec<Post>) -> Result<()> {
    let rows = list.as_array_mut().ok_or("无效的动态列表")?;
    let mut selected = Vec::with_capacity(posts.len());
    for post in posts {
        let mut item = rows
            .get_mut(post.index)
            .filter(|v| v.is_object())
            .ok_or("动态索引无效")?
            .take();
        if !post.visible {
            continue;
        }
        match post.origin {
            Origin::Hide => {
                item.as_object_mut().unwrap().remove("orig");
            }
            Origin::Deleted => {
                let reason = item["orig"]["deletedReason"].take();
                item["orig"] = json!({"deleted":true,"deletedReason":reason});
            }
            Origin::Show => {}
        }
        out.posts.push(post.binding);
        selected.push(item);
    }
    out.extra[key] = Value::Array(selected);
    Ok(())
}

#[cfg(test)]
#[test]
fn opaque_dynamic_ids_keep_a_card_target_without_becoming_numeric_comment_ids() {
    use crate::bindings::view::PostLink;
    let program = crate::script::Script::new().unwrap().program();
    let blocked = Blocklist {
        creators: HashSet::new(),
        keywords: vec![],
    };
    let data = json!([
        {"kind":"draw","id":"dyn-draw-2","commentType":11,"commentIdStr":"700001"},
        {"kind":"forward","id":"opaque"},
        {"kind":"draw","id":""},
        {"kind":"draw","id":"18446744073709551615"},
    ]);
    let plan: Posts = program
        .social(
            &json!({"type":"posts","mode":"all","rows":post_rows(&data,&blocked),
       "attempt":1,"rich":true,"more":false,"fresh":false}),
        )
        .unwrap();
    assert_eq!(plan.selected.len(), 4);
    let links = |i: usize| plan.selected[i].binding;
    assert!(matches!(links(0).card, PostLink::Dynamic));
    assert!(matches!(links(0).discussion, PostLink::TypedComments));
    assert!(matches!(links(1).card, PostLink::Dynamic));
    assert!(matches!(links(1).discussion, PostLink::None));
    assert!(matches!(links(2).card, PostLink::None));
    assert!(matches!(links(3).discussion, PostLink::Dynamic));
}

#[cfg(test)]
#[test]
fn visible_posts_and_reposts_follow_the_catalog_blocklist() {
    let program = crate::script::Script::new().unwrap().program();
    let blocked = Blocklist {
        creators: HashSet::from([4, 2]),
        keywords: vec![],
    };
    let mut list = json!([{"id":"1","orig":{"id":"4","authorMid":"4"}},{"id":"2","authorMid":"2"},{"id":"3","orig":{"id":"5","authorMid":"5"}}]);
    let plan: Posts = program
        .social(
            &json!({"type":"posts","mode":"all","rows":post_rows(&list,&blocked),
        "attempt":1,"rich":true,"more":false,"fresh":false}),
        )
        .unwrap();
    let mut page = page("关注动态");
    dynamics(&mut page, &mut list, "dynamics", plan.selected).unwrap();
    assert_eq!(
        page.extra["dynamics"],
        json!([{"id":"1"},{"id":"3","orig":{"id":"5","authorMid":"5"}}])
    );
    page.extra["unrelated"] = json!("转发自 无关内容");
    let visible: Vec<_> = page.extra["dynamics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (s(&v["id"]), v["orig"].is_object()))
        .collect();
    assert_eq!(visible, vec![("1", false), ("3", true)]);
}

#[derive(Deserialize)]
struct Article {
    blocks: Vec<String>,
}

pub(super) async fn article(host: &Host, route: &Route, owner: &impl CatalogOwner) -> Result<Page> {
    let (data, core) = tokio::join!(
        call(host, "dynamic.detail", route.params.clone()),
        call(host, "app.getCoreSnapshot", json!({})),
    );
    let mut data = data?;
    let mut core = core.unwrap_or_default();
    let mut out = page(s(&data["title"]).if_empty("动态详情"));
    let blocks = items(&data["blocks"]);
    let plan: Article = owner
        .decide(
            json!({"type":"article","typed":typed(&data),"aid":num(&data["video"]["aid"])>0,
        "blocks":blocks.iter().map(|v|token(&v["kind"])).collect::<Vec<_>>()}),
        )
        .await?;
    if plan.blocks.len() != blocks.len() {
        return Err("动态正文不完整".into());
    }
    if let Some(blocks) = data["blocks"].as_array_mut() {
        for (block, kind) in blocks.iter_mut().zip(plan.blocks) {
            let fields = block.as_object_mut().ok_or("动态正文格式无效")?;
            fields.insert("kind".into(), Value::String(kind));
        }
    }
    out.extra["article"] = data;
    out.extra["auth"] = core["auth"].take();
    out.extra["settings"] = core["settings"].take();
    out.extra["supplemented"] = false.into();
    Ok(out)
}

pub async fn dynamic_supplement(
    host: &Host,
    route: &Route,
    extra: &Value,
    query: CommentQuery,
) -> Result<Value> {
    let article = &extra["article"];
    if !article.is_object() || !matches!(route.name, "dynamic" | "article") {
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
    profile: Profile,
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
    unblock: bool,
    content: String,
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
            if view.actions && num(&user["mid"]) == mid {
                out.extra["profileBlocked"] = view.unblock.into();
            }
            out.extra["profile"] = user;
        }
        Ok(_) => {}
        Err(error) => out.extra["profileError"] = Value::String(error),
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
    match view.content.as_str() {
        "hidden" => return Ok(out),
        "empty" | "users" | "collections" | "favorites" => {}
        "posts" => {
            let posts: Posts = owner
                .decide(json!({"type":"posts","mode":"all","attempt":1,"rich":true,
                "rows":post_rows(&data["items"],&blocked),"fresh":false,"more":false}))
                .await?;
            dynamics(&mut out, &mut data["items"], "items", posts.selected)?;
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
    if view.pager {
        pager(&mut out, route, &data, owner).await?;
    }
    Ok(out)
}
