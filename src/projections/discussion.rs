//! Pure non-drawing data projection and host-authoritative action resolver for
//! comments, nested reply threads, focused comment lookups, and emote catalogs.
//!
//! Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw media URLs or
//! credentials exposed to QuickJS.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::DiscussionActionOp},
    model::{Action, Page, Route},
};

use super::{
    community::{
        image_route_action, image_url, project_emotes, project_image_items, project_mentions,
        resolve_rich_url_at_index,
    },
    decimal_id, first, list, num, project_issues, s,
};

const MAX_COMMENT_CHARS: usize = 1000;
const MAX_EMOTE_TOKEN_CHARS: usize = 64;

/// Decoupled host discussion snapshot passed into `discussion_projection`.
pub(crate) struct DiscussionSnapshotInput<'a> {
    pub(crate) target_key: String,
    pub(crate) focused: Option<&'a crate::app::FocusedComment>,
    pub(crate) thread_root_rpid: Option<u64>,
    pub(crate) thread_root: Option<&'a Value>,
    pub(crate) thread_items: &'a [Value],
    pub(crate) thread_total: u64,
    pub(crate) thread_loading: bool,
    pub(crate) thread_has_more: bool,
    pub(crate) thread_error: Option<&'a str>,
    pub(crate) thread_highlight_rpid: u64,
    pub(crate) emote_packages: &'a [Value],
    pub(crate) recent_emotes: &'a [Value],
    pub(crate) emotes_loading: bool,
    pub(crate) emotes_error: bool,
    pub(crate) post_status: &'static str, // "idle" | "sending" | "sent" | "failed"
    pub(crate) post_seq: u64,
    pub(crate) auto_reply: Option<&'a crate::app::TsAutoReply>,
}

impl Default for DiscussionSnapshotInput<'_> {
    fn default() -> Self {
        Self {
            target_key: String::new(),
            focused: None,
            thread_root_rpid: None,
            thread_root: None,
            thread_items: &[],
            thread_total: 0,
            thread_loading: false,
            thread_has_more: false,
            thread_error: None,
            thread_highlight_rpid: 0,
            emote_packages: &[],
            recent_emotes: &[],
            emotes_loading: false,
            emotes_error: false,
            post_status: "idle",
            post_seq: 0,
            auto_reply: None,
        }
    }
}

/// Host command resolved from a validated `DiscussionActionOp`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DiscussionHostCommand {
    Action(Action),
    SetSort {
        order: &'static str,
    },
    OpenThread {
        root_rpid: u64,
        highlight_rpid: Option<u64>,
    },
    CloseThread,
    LoadThreadMore,
    RetryThread,
    LoadEmotes,
    PostComment {
        target: Value,
        message: String,
        root_rpid: Option<u64>,
        parent_rpid: Option<u64>,
    },
    RecordRecentEmote {
        text: String,
    },
    None,
}

fn is_authenticated(auth: &Value) -> bool {
    s(&auth["status"]) == "authenticated"
}

fn current_user_id(auth: &Value) -> u64 {
    if !is_authenticated(auth) {
        return 0;
    }
    num(&auth["user"]["id"])
}

fn is_decimal_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.bytes().all(|b| b.is_ascii_digit())
        && raw.parse::<u64>().is_ok_and(|v| v > 0)
}

fn active_sort(route: &Route, page: &Page) -> &'static str {
    let route_sort = if route.name == "comments" {
        first(&route.params, &["sort", "commentSort"])
    } else {
        first(&route.params, &["commentSort", "sort"])
    };
    if !route_sort.is_empty() {
        if route_sort == "time" { "time" } else { "hot" }
    } else if s(&page.extra["commentSort"]) == "time" {
        "time"
    } else {
        "hot"
    }
}

fn resolve_comment_target(route: &Route, page: &Page) -> Option<Value> {
    let comments = &page.extra["comments"];
    let canonical_oid = decimal_id(&comments["oidStr"]);
    if is_decimal_id(&canonical_oid) {
        return Some(json!({
            "oidStr": canonical_oid,
            "replyType": num(&comments["replyType"]).max(1),
        }));
    }

    let detail = &page.extra["detail"];
    if detail.is_object() {
        let bvid = first(detail, &["bvid", "videoId"]);
        let aid = num(&detail["aid"]);
        if aid > 0 || !bvid.is_empty() {
            let mut target = json!({ "replyType": 1 });
            if !bvid.is_empty() {
                target["videoId"] = json!(bvid);
            }
            if aid > 0 {
                target["aid"] = json!(aid);
                target["oidStr"] = json!(aid.to_string());
            }
            return Some(target);
        }
    }

    let p = &route.params;
    let route_oid = decimal_id(&p["oidStr"]);
    let route_type = num(&p["replyType"]);
    if route.name == "dynamic" && is_decimal_id(&route_oid) && route_type == 11 {
        return Some(json!({
            "oidStr": route_oid,
            "replyType": 11,
        }));
    }

    let article = &page.extra["article"];
    if article.is_object() {
        let article_oid = decimal_id(&article["commentIdStr"]);
        if is_decimal_id(&article_oid) {
            return Some(json!({
                "oidStr": article_oid,
                "replyType": num(&article["commentType"]).max(17),
            }));
        }
        let article_id = decimal_id(&article["id"]);
        if is_decimal_id(&article_id) {
            return Some(json!({
                "oidStr": article_id,
                "replyType": num(&article["commentType"]).max(17),
            }));
        }
    }

    if is_decimal_id(&route_oid) {
        return Some(json!({
            "oidStr": route_oid,
            "replyType": route_type.max(1),
        }));
    }

    let comment_id = decimal_id(&p["commentIdStr"]);
    if is_decimal_id(&comment_id) {
        return Some(json!({
            "oidStr": comment_id,
            "replyType": num(&p["commentType"]).max(route_type).max(17),
        }));
    }

    let dynamic_id = decimal_id(&p["dynamicId"]);
    if is_decimal_id(&dynamic_id) {
        return Some(json!({
            "oidStr": dynamic_id,
            "replyType": num(&p["commentType"]).max(route_type).max(17),
        }));
    }

    let video_id = first(p, &["videoId", "bvid"]);
    let aid = num(&p["aid"]);
    if aid > 0 || !video_id.is_empty() {
        let mut target = json!({ "replyType": 1 });
        if !video_id.is_empty() {
            target["videoId"] = json!(video_id);
        }
        if aid > 0 {
            target["aid"] = json!(aid);
            target["oidStr"] = json!(aid.to_string());
        }
        return Some(target);
    }

    None
}

fn project_reply_preview(reply: &Value) -> Option<Value> {
    if !reply.is_object() {
        return None;
    }
    let rpid = decimal_id(&reply["rpid"]);
    if rpid.is_empty() || rpid == "0" {
        return None;
    }
    Some(json!({
        "rpid": rpid,
        "memberMid": decimal_id(&reply["memberMid"]),
        "memberName": s(&reply["memberName"]),
        "message": reply["message"].as_str().unwrap_or_default(),
        "hasPictures": !list(&reply["pictures"]).is_empty(),
    }))
}

fn project_comment_item(
    item: &Value,
    user_id: u64,
    media_images: &mut MediaImageStore,
) -> Option<Value> {
    if !item.is_object() {
        return None;
    }
    let rpid = decimal_id(&item["rpid"]);
    if rpid.is_empty() || rpid == "0" {
        return None;
    }
    let member_mid = num(&item["memberMid"]);
    let avatar = first(
        item,
        &["memberAvatar", "memberAvatarUrl", "memberAvatarResourceId"],
    );
    let replies_preview: Vec<Value> = list(&item["repliesPreview"])
        .iter()
        .filter_map(project_reply_preview)
        .collect();

    let member_level = {
        let direct = num(&item["memberLevel"]);
        if direct > 0 {
            direct
        } else {
            num(&item["member"]["level_info"]["current_level"])
        }
    };

    Some(json!({
        "rpid": rpid,
        "memberMid": decimal_id(&item["memberMid"]),
        "memberName": s(&item["memberName"]),
        "memberAvatarAsset": if avatar.is_empty() {
            String::new()
        } else {
            media_images.register_asset(avatar)
        },
        "memberLevel": member_level,
        "isUp": item["isUp"] == true,
        "message": item["message"].as_str().unwrap_or_default(),
        "emotes": project_emotes(&item["emotes"], media_images),
        "mentions": project_mentions(&item["mentions"]),
        "pictures": project_image_items(&item["pictures"], item.get("pictureMeta"), media_images),
        "ctime": num(&item["ctime"]),
        "location": s(&item["location"]),
        "liked": item["liked"] == true,
        "likeCount": num(&item["likeCount"]),
        "upLiked": item["upLiked"] == true,
        "pinned": item["isPinned"] == true || item["pinned"] == true,
        "replyCount": num(&item["replyCount"]),
        "repliesPreview": replies_preview,
        "canDelete": user_id > 0 && user_id == member_mid,
    }))
}

fn project_catalog_emote(item: &Value, media_images: &mut MediaImageStore) -> Option<Value> {
    if !item.is_object() {
        return None;
    }
    let text = s(&item["text"]);
    if text.is_empty() {
        return None;
    }
    let url = s(&item["url"]);
    let is_text = item["isText"] == true || url.is_empty();
    let asset_key = if url.is_empty() {
        String::new()
    } else {
        media_images.register_asset(url)
    };
    Some(json!({
        "text": text,
        "assetKey": asset_key,
        "size": num(&item["size"]).max(1),
        "isText": is_text,
    }))
}

fn project_emote_catalog(
    input: &DiscussionSnapshotInput<'_>,
    media_images: &mut MediaImageStore,
) -> Value {
    let packages: Vec<Value> = input
        .emote_packages
        .iter()
        .filter_map(|pkg| {
            let emotes: Vec<Value> = list(&pkg["emotes"])
                .iter()
                .filter_map(|e| project_catalog_emote(e, media_images))
                .collect();
            if emotes.is_empty() {
                return None;
            }
            let icon_url = first(pkg, &["iconUrl", "url"]);
            Some(json!({
                "name": first(pkg, &["name", "text"]),
                "iconAsset": if icon_url.is_empty() {
                    String::new()
                } else {
                    media_images.register_asset(icon_url)
                },
                "emotes": emotes,
            }))
        })
        .collect();
    let recent: Vec<Value> = input
        .recent_emotes
        .iter()
        .filter_map(|e| project_catalog_emote(e, media_images))
        .collect();

    json!({
        "packages": packages,
        "recent": recent,
        "loading": input.emotes_loading,
        "error": input.emotes_error,
    })
}

fn project_focused(
    route: &Route,
    page: &Page,
    host_focused: Option<&crate::app::FocusedComment>,
    user_id: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    if let Some(f) = host_focused {
        let root = f
            .root
            .as_ref()
            .and_then(|item| project_comment_item(item, user_id, media_images));
        let replies: Vec<Value> = f
            .replies
            .iter()
            .filter_map(|item| project_comment_item(item, user_id, media_images))
            .collect();
        let error = f.error.as_deref().map(str::trim).filter(|v| !v.is_empty());
        return json!({
            "key": f.key,
            "rootRpid": f.root_rpid.to_string(),
            "targetRpid": if f.target_rpid > 0 { f.target_rpid.to_string() } else { String::new() },
            "loading": f.loading,
            "error": error,
            "root": root,
            "replies": replies,
        });
    }
    let focused_raw = &page.extra["focused"];
    if focused_raw.is_object() {
        let root_rpid = decimal_id(&focused_raw["rootRpid"]);
        let target_rpid = decimal_id(&focused_raw["targetRpid"]);
        let root = project_comment_item(&focused_raw["root"], user_id, media_images);
        let replies: Vec<Value> = list(&focused_raw["replies"])
            .iter()
            .filter_map(|item| project_comment_item(item, user_id, media_images))
            .collect();
        let error = focused_raw["error"]
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty());
        return json!({
            "key": s(&focused_raw["key"]),
            "rootRpid": root_rpid,
            "targetRpid": target_rpid,
            "loading": focused_raw["loading"] == true,
            "error": error,
            "root": root,
            "replies": replies,
        });
    }

    if route.params["watchFocusDismissed"] == true {
        return Value::Null;
    }
    let focus_root = num(&route.params["focusRootRpid"]);
    let focus_target = num(&route.params["focusRpid"]);
    let effective_root = if focus_root > 0 {
        focus_root
    } else {
        focus_target
    };
    if effective_root == 0 {
        return Value::Null;
    }
    let found = find_comment_by_rpid(page, None, None, &[], effective_root);
    let root = found.and_then(|item| project_comment_item(item, user_id, media_images));
    json!({
        "key": format!("{}:{}:{}", route.name, effective_root, focus_target),
        "rootRpid": effective_root.to_string(),
        "targetRpid": if focus_target > 0 { focus_target.to_string() } else { String::new() },
        "loading": false,
        "error": Value::Null,
        "root": root,
        "replies": [],
    })
}

/// Authoritatively locates a comment JSON object by `rpid` across pinned, main
/// comments, focused comment, and active thread state.
pub(crate) fn find_comment_by_rpid<'a>(
    page: &'a Page,
    focused: Option<&'a crate::app::FocusedComment>,
    thread_root: Option<&'a Value>,
    thread_items: &'a [Value],
    rpid: u64,
) -> Option<&'a Value> {
    if rpid == 0 {
        return None;
    }
    let comments = &page.extra["comments"];
    if comments["pinned"].is_object() && num(&comments["pinned"]["rpid"]) == rpid {
        return Some(&comments["pinned"]);
    }
    for item in list(&comments["items"]) {
        if num(&item["rpid"]) == rpid {
            return Some(item);
        }
    }
    if let Some(f) = focused {
        if let Some(root) = f.root.as_ref()
            && root.is_object()
            && num(&root["rpid"]) == rpid
        {
            return Some(root);
        }
        for item in &f.replies {
            if num(&item["rpid"]) == rpid {
                return Some(item);
            }
        }
    }
    let focused_extra = &page.extra["focused"];
    if focused_extra["root"].is_object() && num(&focused_extra["root"]["rpid"]) == rpid {
        return Some(&focused_extra["root"]);
    }
    for item in list(&focused_extra["replies"]) {
        if num(&item["rpid"]) == rpid {
            return Some(item);
        }
    }
    if let Some(root) = thread_root
        && root.is_object()
        && num(&root["rpid"]) == rpid
    {
        return Some(root);
    }
    for item in thread_items {
        if num(&item["rpid"]) == rpid {
            return Some(item);
        }
    }
    for item in list(&comments["items"]) {
        for preview in list(&item["repliesPreview"]) {
            if num(&preview["rpid"]) == rpid {
                return Some(preview);
            }
        }
    }
    None
}

fn comment_pictures_for_route(item: &Value) -> Vec<Value> {
    let pics = list(&item["pictures"]);
    let meta = &item["pictureMeta"];
    let author = s(&item["memberName"]);
    pics.iter()
        .enumerate()
        .filter_map(|(i, pic)| {
            let url = image_url(pic);
            if url.is_empty() {
                return None;
            }
            let m = if pic.is_object() { pic } else { &meta[i] };
            let cap = if !s(&m["caption"]).is_empty() {
                s(&m["caption"])
            } else {
                author
            };
            Some(json!({
                "url": url,
                "caption": cap,
                "width": m["width"],
                "height": m["height"],
                "originalUrl": m["originalUrl"],
            }))
        })
        .collect()
}

/// Builds the read-only `DiscussionProjection` JSON matching
/// `app/contracts/discussion.ts::DiscussionProjection`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn discussion_projection(
    route: &Route,
    page: &Page,
    auth: &Value,
    settings: &Value,
    input: &DiscussionSnapshotInput<'_>,
    loading: bool,
    pending: bool,
    appending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let user_id = current_user_id(auth);
    let authenticated = is_authenticated(auth);
    let show_comment_badges = settings["showCommentBadges"] == true;
    let comments = &page.extra["comments"];
    let sort = active_sort(route, page);

    let pinned = project_comment_item(&comments["pinned"], user_id, media_images);
    let items: Vec<Value> = list(&comments["items"])
        .iter()
        .filter_map(|item| project_comment_item(item, user_id, media_images))
        .collect();

    let total = if comments["total"].is_number() {
        num(&comments["total"])
    } else {
        num(&route.params["commentCount"]).max(items.len() as u64)
    };

    let closed = page.extra["commentsClosed"] == true;
    let comments_error = page.extra["commentsError"]
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let comments_more_error = page.extra["commentsMoreError"]
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty());

    let has_more = if route.name == "comments" {
        page.next.is_some()
    } else {
        comments["isEnd"] == false
            && (num(&comments["next"]) > 0 || !s(&comments["nextOffset"]).is_empty())
    };

    let focused = project_focused(route, page, input.focused, user_id, media_images);

    let thread = match input.thread_root_rpid.filter(|&id| id > 0) {
        Some(root_rpid) => {
            let root_val = input
                .thread_root
                .or_else(|| find_comment_by_rpid(page, input.focused, None, &[], root_rpid));
            let projected_root =
                root_val.and_then(|v| project_comment_item(v, user_id, media_images));
            let projected_items: Vec<Value> = input
                .thread_items
                .iter()
                .filter_map(|v| project_comment_item(v, user_id, media_images))
                .collect();
            let thread_error = input.thread_error.map(str::trim).filter(|v| !v.is_empty());
            let highlight_rpid = if input.thread_highlight_rpid > 0 {
                input.thread_highlight_rpid.to_string()
            } else {
                String::new()
            };
            json!({
                "rootRpid": root_rpid.to_string(),
                "root": projected_root,
                "items": projected_items,
                "total": input.thread_total,
                "loading": input.thread_loading,
                "hasMore": input.thread_has_more,
                "error": thread_error,
                "highlightRpid": highlight_rpid,
            })
        }
        None => Value::Null,
    };

    let emotes = project_emote_catalog(input, media_images);
    let post_status = match input.post_status {
        "sending" | "sent" | "failed" => input.post_status,
        _ => "idle",
    };

    let target_key = if !input.target_key.is_empty() {
        input.target_key.clone()
    } else if let Some(target) = resolve_comment_target(route, page) {
        let oid = first(&target, &["oidStr", "videoId"]);
        format!("{}:{}", oid, num(&target["replyType"]).max(1))
    } else {
        route.name.to_owned()
    };

    let auto_reply = input.auto_reply.map_or(Value::Null, |ar| {
        json!({
            "seq": ar.seq,
            "rootRpid": if ar.root_rpid > 0 { ar.root_rpid.to_string() } else { String::new() },
            "parentRpid": if ar.parent_rpid > 0 { ar.parent_rpid.to_string() } else { String::new() },
            "replyToName": ar.name,
            "quote": ar.quote,
        })
    });

    json!({
        "frame": {
            "x": 0.0,
            "y": 0.0,
            "width": 0.0,
            "height": 0.0,
            "top": 0.0,
            "bottom": 0.0,
        },
        "targetKey": target_key,
        "authenticated": authenticated,
        "showCommentBadges": show_comment_badges,
        "sort": sort,
        "total": total,
        "closed": closed,
        "commentsError": comments_error,
        "commentsMoreError": comments_more_error,
        "pinned": pinned,
        "items": items,
        "loading": loading && items.is_empty() && pinned.is_none(),
        "pending": pending,
        "appending": appending,
        "hasMore": has_more,
        "focused": focused,
        "thread": thread,
        "emotes": emotes,
        "postStatus": post_status,
        "postSeq": input.post_seq,
        "autoReply": auto_reply,
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

/// Resolves a closed-enum `DiscussionActionOp` into a host-authoritative
/// `DiscussionHostCommand`. All write, delete, copy, picture, and rich-link
/// intents are verified against native host page/thread state.
pub(crate) fn resolve_discussion_action(
    op: &DiscussionActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
    focused: Option<&crate::app::FocusedComment>,
    thread_root: Option<&Value>,
    thread_items: &[Value],
) -> DiscussionHostCommand {
    match op {
        DiscussionActionOp::SetSort { sort } => {
            let order = if *sort == "time" { "time" } else { "hot" };
            if route.name == "comments" {
                let mut next = route.params.clone();
                if !next.is_object() {
                    next = json!({});
                }
                if let Some(map) = next.as_object_mut() {
                    map.insert("sort".into(), json!(order));
                    map.insert("commentSort".into(), json!(order));
                    map.remove("next");
                    map.remove("offset");
                    map.remove("page");
                }
                DiscussionHostCommand::Action(Action::Replace(Route::new("comments", next)))
            } else {
                DiscussionHostCommand::SetSort { order }
            }
        }
        DiscussionActionOp::OpenAuthor { mid } => {
            let trimmed = mid.trim();
            if !is_decimal_id(trimmed) {
                return DiscussionHostCommand::None;
            }
            DiscussionHostCommand::Action(Action::Go(Route::new(
                "space",
                json!({ "mid": trimmed }),
            )))
        }
        DiscussionActionOp::OpenThread {
            root_rpid,
            highlight_rpid,
        } => {
            if *root_rpid == 0 {
                return DiscussionHostCommand::None;
            }
            let exists = find_comment_by_rpid(page, focused, thread_root, thread_items, *root_rpid)
                .is_some()
                || focused.is_some_and(|f| f.root_rpid == *root_rpid)
                || num(&page.extra["focused"]["rootRpid"]) == *root_rpid
                || num(&route.params["focusRootRpid"]) == *root_rpid
                || num(&route.params["focusRpid"]) == *root_rpid;
            if !exists {
                return DiscussionHostCommand::None;
            }
            let clean_highlight = highlight_rpid.filter(|&id| id > 0);
            DiscussionHostCommand::OpenThread {
                root_rpid: *root_rpid,
                highlight_rpid: clean_highlight,
            }
        }
        DiscussionActionOp::CloseThread => DiscussionHostCommand::CloseThread,
        DiscussionActionOp::ToggleLike { rpid, liked } => {
            if find_comment_by_rpid(page, focused, thread_root, thread_items, *rpid).is_none() {
                return DiscussionHostCommand::None;
            }
            if !is_authenticated(auth) {
                return DiscussionHostCommand::Action(Action::Go(Route::root("login")));
            }
            let Some(mut target) = resolve_comment_target(route, page) else {
                return DiscussionHostCommand::None;
            };
            target["rpid"] = json!(rpid);
            target["liked"] = json!(liked);
            DiscussionHostCommand::Action(Action::Run("comments.like", target))
        }
        DiscussionActionOp::DeleteComment { rpid } => {
            let user_id = current_user_id(auth);
            if user_id == 0 {
                return DiscussionHostCommand::None;
            }
            let Some(item) = find_comment_by_rpid(page, focused, thread_root, thread_items, *rpid)
            else {
                return DiscussionHostCommand::None;
            };
            if num(&item["memberMid"]) != user_id {
                return DiscussionHostCommand::None;
            }
            let Some(mut target) = resolve_comment_target(route, page) else {
                return DiscussionHostCommand::None;
            };
            target["rpid"] = json!(rpid);
            DiscussionHostCommand::Action(Action::Run("comments.delete", target))
        }
        DiscussionActionOp::CopyComment { rpid } => {
            let Some(item) = find_comment_by_rpid(page, focused, thread_root, thread_items, *rpid)
            else {
                return DiscussionHostCommand::None;
            };
            let text = item["message"].as_str().unwrap_or_default();
            if text.is_empty() {
                return DiscussionHostCommand::None;
            }
            DiscussionHostCommand::Action(Action::Run("ui.copy", json!({ "text": text })))
        }
        DiscussionActionOp::OpenPicture { rpid, index } => {
            let Some(item) = find_comment_by_rpid(page, focused, thread_root, thread_items, *rpid)
            else {
                return DiscussionHostCommand::None;
            };
            let pics = comment_pictures_for_route(item);
            let action = image_route_action(&pics, *index, &Value::Null, s(&item["memberName"]));
            if matches!(action, Action::None) {
                DiscussionHostCommand::None
            } else {
                DiscussionHostCommand::Action(action)
            }
        }
        DiscussionActionOp::OpenRichLink { rpid, url_index } => {
            let Some(item) = find_comment_by_rpid(page, focused, thread_root, thread_items, *rpid)
            else {
                return DiscussionHostCommand::None;
            };
            let msg = item["message"].as_str().unwrap_or_default();
            let action = resolve_rich_url_at_index(msg, *url_index);
            if matches!(action, Action::None) {
                DiscussionHostCommand::None
            } else {
                DiscussionHostCommand::Action(action)
            }
        }
        DiscussionActionOp::LoadEmotes => DiscussionHostCommand::LoadEmotes,
        DiscussionActionOp::PostComment {
            message,
            root_rpid,
            parent_rpid,
        } => {
            if !is_authenticated(auth) {
                return DiscussionHostCommand::Action(Action::Go(Route::root("login")));
            }
            let trimmed = message.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_COMMENT_CHARS {
                return DiscussionHostCommand::None;
            }
            if matches!(root_rpid, Some(0)) || matches!(parent_rpid, Some(0)) {
                return DiscussionHostCommand::None;
            }
            let Some(target) = resolve_comment_target(route, page) else {
                return DiscussionHostCommand::None;
            };
            let effective_root = (*root_rpid).or(*parent_rpid);
            if let Some(root) = effective_root {
                let Some(root_item) =
                    find_comment_by_rpid(page, focused, thread_root, thread_items, root)
                else {
                    return DiscussionHostCommand::None;
                };
                if let Some(parent) = *parent_rpid
                    && parent != root
                {
                    let in_thread = thread_root.is_some_and(|r| num(&r["rpid"]) == root)
                        && thread_items.iter().any(|item| num(&item["rpid"]) == parent);
                    let in_focused = focused.is_some_and(|f| {
                        f.root_rpid == root
                            && f.replies.iter().any(|item| num(&item["rpid"]) == parent)
                    });
                    let in_preview = list(&root_item["repliesPreview"])
                        .iter()
                        .any(|item| num(&item["rpid"]) == parent);
                    if !in_thread && !in_focused && !in_preview {
                        return DiscussionHostCommand::None;
                    }
                }
            }
            DiscussionHostCommand::PostComment {
                target,
                message: trimmed.to_owned(),
                root_rpid: effective_root,
                parent_rpid: *parent_rpid,
            }
        }
        DiscussionActionOp::RecordRecentEmote { text } => {
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_EMOTE_TOKEN_CHARS {
                return DiscussionHostCommand::None;
            }
            DiscussionHostCommand::RecordRecentEmote {
                text: trimmed.to_owned(),
            }
        }
        DiscussionActionOp::LoadMore => {
            if route.name == "comments" {
                DiscussionHostCommand::Action(Action::Run("ui.append", Value::Null))
            } else {
                let data = &page.extra["comments"];
                if data["isEnd"] == false
                    && (num(&data["next"]) > 0 || !s(&data["nextOffset"]).is_empty())
                {
                    DiscussionHostCommand::Action(Action::Run(
                        "ui.comments",
                        json!({
                            "commentNext": data["next"],
                            "commentOffset": data["nextOffset"],
                        }),
                    ))
                } else {
                    DiscussionHostCommand::None
                }
            }
        }
        DiscussionActionOp::LoadThreadMore => DiscussionHostCommand::LoadThreadMore,
        DiscussionActionOp::RetryComments => {
            if route.name != "comments" && page.extra["commentsMoreError"].is_string() {
                let data = &page.extra["comments"];
                DiscussionHostCommand::Action(Action::Run(
                    "ui.comments",
                    json!({
                        "commentNext": data["next"],
                        "commentOffset": data["nextOffset"],
                    }),
                ))
            } else {
                DiscussionHostCommand::Action(Action::Refresh)
            }
        }
        DiscussionActionOp::RetryThread => DiscussionHostCommand::RetryThread,
        DiscussionActionOp::RetryFocused => {
            DiscussionHostCommand::Action(Action::Run("watch.retryFocus", Value::Null))
        }
        DiscussionActionOp::Refresh => DiscussionHostCommand::Action(Action::Refresh),
        DiscussionActionOp::GoLogin => {
            DiscussionHostCommand::Action(Action::Go(Route::root("login")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_comment(rpid: u64, mid: u64, msg: &str) -> Value {
        json!({
            "rpid": rpid,
            "memberMid": mid,
            "memberName": format!("user_{mid}"),
            "memberAvatar": "http://127.0.0.1:18080/media/avatar01",
            "message": msg,
            "emotes": [
                { "text": "[smile]", "url": "https://i0.hdslb.com/bfs/emote/smile.png", "size": 1 }
            ],
            "mentions": { "Alice": "2002" },
            "pictures": ["http://127.0.0.1:18080/media/pic01"],
            "pictureMeta": [
                {
                    "width": 1200,
                    "height": 800,
                    "originalUrl": "https://i0.hdslb.com/bfs/new_dyn/pic01.jpg"
                }
            ],
            "ctime": 1_700_000_000,
            "location": "Tokyo",
            "liked": false,
            "likeCount": 42,
            "upLiked": true,
            "isPinned": false,
            "replyCount": 3,
            "repliesPreview": [
                {
                    "rpid": rpid + 1000,
                    "memberMid": 999,
                    "memberName": "replier",
                    "message": "nice",
                    "pictures": []
                }
            ]
        })
    }

    fn sample_page() -> Page {
        let mut page = Page::default();
        page.extra = json!({
            "comments": {
                "oidStr": "987654321",
                "replyType": 17,
                "total": 12,
                "isEnd": false,
                "next": 2,
                "nextOffset": "cursor_2",
                "pinned": sample_comment(100, 1001, "pinned note https://www.bilibili.com/read/cv123"),
                "items": [
                    sample_comment(101, 1002, "hello [smile] https://example.org/docs"),
                    sample_comment(102, 2000, "my own comment")
                ]
            },
            "commentSort": "hot",
            "commentsClosed": false
        });
        page
    }

    #[test]
    fn discussion_projection_registers_opaque_assets_and_enforces_ownership() {
        let route = Route::new(
            "comments",
            json!({ "oidStr": "987654321", "replyType": 17 }),
        );
        let page = sample_page();
        let auth = json!({ "status": "authenticated", "user": { "id": 2000 } });
        let settings = json!({ "showCommentBadges": true });
        let packages = [
            json!({
                "name": "classic",
                "iconUrl": "https://i0.hdslb.com/bfs/emote/pkg.png",
                "emotes": [
                    { "text": "[smile]", "url": "https://i0.hdslb.com/bfs/emote/smile.png", "size": 1, "isText": false }
                ]
            }),
            json!({
                "name": "kaomoji",
                "iconUrl": "",
                "emotes": [
                    { "text": "(^_^)", "url": null, "size": 1, "isText": true }
                ]
            }),
        ];
        let recent = [
            json!({ "text": "[smile]", "url": "https://i0.hdslb.com/bfs/emote/smile.png", "size": 1 }),
        ];
        let thread_root = sample_comment(101, 1002, "thread root");
        let thread_items = [sample_comment(501, 2000, "nested reply")];
        let input = DiscussionSnapshotInput {
            target_key: "987654321:17".into(),
            focused: None,
            thread_root_rpid: Some(101),
            thread_root: Some(&thread_root),
            thread_items: &thread_items,
            thread_total: 1,
            thread_loading: false,
            thread_has_more: true,
            thread_error: None,
            thread_highlight_rpid: 501,
            emote_packages: &packages,
            recent_emotes: &recent,
            emotes_loading: false,
            emotes_error: false,
            post_status: "sent",
            post_seq: 7,
            auto_reply: None,
        };

        let mut media = MediaImageStore::new();
        let proj = discussion_projection(
            &route, &page, &auth, &settings, &input, false, false, false, true, 120.0, 3,
            &mut media,
        );

        assert_eq!(proj["authenticated"], true);
        assert_eq!(proj["showCommentBadges"], true);
        assert_eq!(proj["sort"], "hot");
        assert_eq!(proj["total"], 12);
        assert_eq!(proj["closed"], false);
        assert_eq!(proj["postStatus"], "sent");
        assert_eq!(proj["postSeq"], 7);

        let serialized = proj.to_string();
        assert!(!serialized.contains("127.0.0.1"));
        assert!(!serialized.contains("hdslb.com"));

        assert_eq!(proj["items"][0]["canDelete"], false);
        assert_eq!(proj["items"][1]["canDelete"], true);
        assert!(!s(&proj["items"][0]["memberAvatarAsset"]).is_empty());
        assert!(!s(&proj["items"][0]["pictures"][0]["assetKey"]).is_empty());
        assert_eq!(proj["emotes"]["packages"].as_array().unwrap().len(), 2);
        assert_eq!(proj["emotes"]["packages"][1]["emotes"][0]["isText"], true);
        assert_eq!(proj["emotes"]["packages"][1]["emotes"][0]["text"], "(^_^)");
        assert_eq!(proj["thread"]["rootRpid"], "101");
        assert_eq!(proj["thread"]["highlightRpid"], "501");
        assert_eq!(proj["thread"]["items"][0]["canDelete"], true);
    }

    #[test]
    fn resolve_discussion_action_enforces_authoritative_delete_like_copy_picture_and_links() {
        let route = Route::new(
            "comments",
            json!({ "oidStr": "987654321", "replyType": 17 }),
        );
        let page = sample_page();
        let auth = json!({ "status": "authenticated", "user": { "id": 2000 } });
        let guest = json!({ "status": "guest" });
        let thread_items = [sample_comment(501, 2000, "thread own reply")];

        // Deleting someone else's comment MUST be rejected.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::DeleteComment { rpid: 101 },
                &route,
                &page,
                &auth,
                None,
                None,
                &thread_items,
            ),
            DiscussionHostCommand::None
        );

        // Deleting own comment resolves authoritative oidStr/replyType/rpid.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::DeleteComment { rpid: 102 },
                &route,
                &page,
                &auth,
                None,
                None,
                &thread_items,
            ),
            DiscussionHostCommand::Action(Action::Run(
                "comments.delete",
                json!({ "oidStr": "987654321", "replyType": 17, "rpid": 102 })
            ))
        );

        // Deleting own comment inside thread_items succeeds.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::DeleteComment { rpid: 501 },
                &route,
                &page,
                &auth,
                None,
                None,
                &thread_items,
            ),
            DiscussionHostCommand::Action(Action::Run(
                "comments.delete",
                json!({ "oidStr": "987654321", "replyType": 17, "rpid": 501 })
            ))
        );

        // Guest like redirects to login; unknown rpid returns None.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::ToggleLike {
                    rpid: 101,
                    liked: true
                },
                &route,
                &page,
                &guest,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::Action(Action::Go(Route::root("login")))
        );
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::ToggleLike {
                    rpid: 999_999,
                    liked: true
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::None
        );
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::ToggleLike {
                    rpid: 101,
                    liked: true
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::Action(Action::Run(
                "comments.like",
                json!({ "oidStr": "987654321", "replyType": 17, "rpid": 101, "liked": true })
            ))
        );

        // Copy uses authoritative message.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::CopyComment { rpid: 102 },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::Action(Action::Run(
                "ui.copy",
                json!({ "text": "my own comment" })
            ))
        );

        // OpenRichLink: trusted bilibili -> openUrl, external -> copy.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::OpenRichLink {
                    rpid: 100,
                    url_index: 0
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::Action(Action::Run(
                "ui.openUrl",
                json!({ "url": "https://www.bilibili.com/read/cv123" })
            ))
        );
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::OpenRichLink {
                    rpid: 101,
                    url_index: 0
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::Action(Action::Run(
                "ui.copy",
                json!({ "text": "https://example.org/docs" })
            ))
        );

        // OpenPicture builds authoritative image route.
        match resolve_discussion_action(
            &DiscussionActionOp::OpenPicture {
                rpid: 101,
                index: 0,
            },
            &route,
            &page,
            &auth,
            None,
            None,
            &[],
        ) {
            DiscussionHostCommand::Action(Action::Go(img_route)) => {
                assert_eq!(img_route.name, "image");
                assert_eq!(img_route.params["index"], 0);
                assert_eq!(
                    img_route.params["imageMeta"][0]["originalUrl"],
                    "https://i0.hdslb.com/bfs/new_dyn/pic01.jpg"
                );
            }
            other => panic!("expected image route action, got {other:?}"),
        }

        // PostComment resolves authoritative target & normalizes root from parent.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::PostComment {
                    message: "  great video  ".into(),
                    root_rpid: None,
                    parent_rpid: Some(101),
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::PostComment {
                target: json!({ "oidStr": "987654321", "replyType": 17 }),
                message: "great video".into(),
                root_rpid: Some(101),
                parent_rpid: Some(101),
            }
        );

        // A06: Forged root_rpid or cross-thread parent_rpid MUST be rejected.
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::PostComment {
                    message: "forged root".into(),
                    root_rpid: Some(999_999),
                    parent_rpid: Some(999_999),
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::None
        );
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::PostComment {
                    message: "forged parent not in thread".into(),
                    root_rpid: Some(101),
                    parent_rpid: Some(501),
                },
                &route,
                &page,
                &auth,
                None,
                None,
                &[],
            ),
            DiscussionHostCommand::None
        );
        let thread_root_101 = sample_comment(101, 1002, "root 101");
        assert_eq!(
            resolve_discussion_action(
                &DiscussionActionOp::PostComment {
                    message: "valid nested reply".into(),
                    root_rpid: Some(101),
                    parent_rpid: Some(501),
                },
                &route,
                &page,
                &auth,
                None,
                Some(&thread_root_101),
                &thread_items,
            ),
            DiscussionHostCommand::PostComment {
                target: json!({ "oidStr": "987654321", "replyType": 17 }),
                message: "valid nested reply".into(),
                root_rpid: Some(101),
                parent_rpid: Some(501),
            }
        );
    }
}
