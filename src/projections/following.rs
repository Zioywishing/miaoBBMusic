//! Pure non-drawing data projection and host-authoritative action resolution
//! for the `Following` community feed page.
//!
//! No raw media URLs or credentials cross into QuickJS, and no UI copy or
//! formatting assembly occurs here.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::{
    bindings::{
        media_image::MediaImageStore,
        ui_intents::{CardMenuOp, DynamicCardOp, FollowingActionOp},
        view::PostLink,
    },
    model::{Action, Page, Route},
};

use super::{community, decimal_id, feed, first, list, num, project_issues, s};

fn is_authenticated(auth: &Value) -> bool {
    auth["status"] == "authenticated" || (auth["status"].is_null() && num(&auth["user"]["id"]) > 0)
}

fn normalized_host_mid(value: &Value) -> String {
    let raw = decimal_id(value);
    if raw == "0" { String::new() } else { raw }
}

fn project_creators(portal: &Value, media_images: &mut MediaImageStore) -> Vec<Value> {
    if !portal.is_object() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let live_iter = list(&portal["liveUsers"])
        .iter()
        .filter(|item| num(&item["roomId"]) > 0)
        .map(|item| (item, true));
    let item_iter = list(&portal["items"]).iter().map(|item| (item, false));

    let mut creators = Vec::new();
    for (item, is_live) in live_iter.chain(item_iter) {
        let mid = num(&item["mid"]);
        if mid == 0 || !seen.insert(mid) {
            continue;
        }
        let avatar = first(item, &["avatarResourceId", "avatarUrl"]);
        creators.push(json!({
            "mid": mid.to_string(),
            "name": s(&item["name"]),
            "avatarAsset": media_images.register_asset(avatar),
            "isLive": is_live,
            "hasUpdate": item["hasUpdate"] == true,
        }));
    }
    creators
}

fn dynamic_publish_ts(entry: &Value, video: &Value) -> Option<i64> {
    [&video["pubdate"], &video["pubTs"], &entry["pubTs"]]
        .into_iter()
        .find_map(|v| {
            v.as_i64()
                .or_else(|| s(v).parse::<i64>().ok())
                .filter(|&n| n > 0)
        })
}

fn project_dynamic_video_card(
    index: usize,
    entry: &Value,
    media_images: &mut MediaImageStore,
) -> Value {
    let video = &entry["video"];
    let media_key = first(video, &["bvid", "id", "videoId"]);
    let cover = first(video, &["coverResourceId", "coverUrl", "coverId"]);
    let cover_asset = media_images.register_asset(cover);
    let raw_title = s(&video["title"]);
    let title = if raw_title.is_empty() {
        media_key
    } else {
        raw_title
    };
    let raw_author = first(video, &["creator", "authorName"]);
    let author = if raw_author.is_empty() {
        s(&entry["authorName"])
    } else {
        raw_author
    };
    let author_mid = num(&video["authorId"]);
    let fallback_mid = num(&entry["authorMid"]);
    let author_id = if author_mid > 0 {
        author_mid.to_string()
    } else if fallback_mid > 0 {
        fallback_mid.to_string()
    } else {
        String::new()
    };
    let aid = video["aid"]
        .as_u64()
        .or_else(|| s(&video["aid"]).parse().ok())
        .filter(|&n| n > 0);
    let play_count = video["playCount"]
        .as_u64()
        .or_else(|| s(&video["playCount"]).parse().ok());
    let duration_ms = num(&video["durationMs"]);
    let publish_ts = dynamic_publish_ts(entry, video);
    let progress = video["progressPercent"]
        .as_f64()
        .map(|v| (v.clamp(0.0, 100.0) / 100.0) as f32)
        .filter(|&p| p > 0.0);

    json!({
        "index": index,
        "mediaKey": media_key,
        "aid": aid,
        "coverAsset": cover_asset,
        "title": title,
        "author": author,
        "authorId": author_id,
        "playCount": play_count,
        "durationMs": duration_ms,
        "publishTs": publish_ts,
        "progress": progress,
        "editorialNote": "",
        "rank": Value::Null,
    })
}

fn patch_following_route(route: &Route, changes: Value) -> Route {
    let mut map = route.params.as_object().cloned().unwrap_or_default();
    for key in ["offset", "next", "cursor", "page"] {
        map.remove(key);
    }
    if let Value::Object(updates) = changes {
        for (key, value) in updates {
            if value.is_null() {
                map.remove(&key);
            } else {
                map.insert(key, value);
            }
        }
    }
    Route::new("following", Value::Object(map))
}

pub(crate) fn dynamic_video_card_payload(page: &Page, video_id: &str) -> Option<Value> {
    let target = video_id.trim();
    if target.is_empty() {
        return None;
    }
    let entry = list(&page.extra["dynamics"]).iter().find(|item| {
        if !item["video"].is_object() {
            return false;
        }
        let video = &item["video"];
        s(&video["bvid"]) == target || s(&video["id"]) == target || s(&video["videoId"]) == target
    })?;
    let video = &entry["video"];
    let bvid = s(&video["bvid"]);
    let raw_author = first(video, &["creator", "authorName"]);
    let author_name = if raw_author.is_empty() {
        s(&entry["authorName"])
    } else {
        raw_author
    };
    let author_id = if num(&video["authorId"]) > 0 {
        &video["authorId"]
    } else {
        &entry["authorMid"]
    };
    let cover_url = first(video, &["coverResourceId", "coverUrl", "coverId"]);
    let raw_title = s(&video["title"]);
    Some(json!({
        "videoId": target,
        "bvid": if bvid.is_empty() { target } else { bvid },
        "aid": video["aid"],
        "partId": video["partId"],
        "title": if raw_title.is_empty() { target } else { raw_title },
        "authorName": author_name,
        "authorId": author_id,
        "coverUrl": cover_url,
        "durationMs": num(&video["durationMs"]),
    }))
}

fn dynamic_target<'a>(item: &'a Value, orig: bool) -> Option<&'a Value> {
    if !orig {
        return Some(item);
    }
    let quoted = &item["orig"];
    if quoted.is_object() && quoted["deleted"] != true {
        Some(quoted)
    } else {
        None
    }
}

fn dynamic_image_caption(target: &Value) -> &str {
    let title = s(&target["title"]);
    if !title.is_empty() {
        title
    } else {
        s(&target["authorName"])
    }
}

fn resolve_dynamic_card_op(op: &DynamicCardOp, page: &Page, auth: &Value) -> Action {
    let dynamic_id = match op {
        DynamicCardOp::OpenDynamic { dynamic_id }
        | DynamicCardOp::OpenDynamicVideo { dynamic_id, .. }
        | DynamicCardOp::OpenDynamicImage { dynamic_id, .. }
        | DynamicCardOp::OpenDynamicRichLink { dynamic_id, .. }
        | DynamicCardOp::OpenDynamicAttachment { dynamic_id, .. }
        | DynamicCardOp::OpenDynamicComments { dynamic_id }
        | DynamicCardOp::ToggleDynamicLike { dynamic_id, .. }
        | DynamicCardOp::CopyDynamicLink { dynamic_id } => dynamic_id.as_str(),
    };

    let Some((_, item, binding)) = community::find_dynamic_in_page(page, "dynamics", dynamic_id)
    else {
        return Action::None;
    };

    match op {
        DynamicCardOp::OpenDynamic { .. } => {
            if let Some(b) = binding {
                community::resolve_post_link(item, b.card)
            } else {
                community::dynamic_detail_action(item)
            }
        }
        DynamicCardOp::OpenDynamicVideo { orig, .. } => {
            let Some(target) = dynamic_target(item, *orig) else {
                return Action::None;
            };
            if !target["video"].is_object() {
                return Action::None;
            }
            let video = &target["video"];
            let vid = first(video, &["bvid", "id", "videoId"]);
            if vid.is_empty() {
                return Action::None;
            }
            let mut params = json!({
                "videoId": vid,
                "authorId": video["authorId"],
                "tile": video,
            });
            if !s(&video["partId"]).is_empty() {
                params["partId"] = video["partId"].clone();
            }
            Action::Go(Route::new("detail", params))
        }
        DynamicCardOp::OpenDynamicImage { index, orig, .. } => {
            let Some(target) = dynamic_target(item, *orig) else {
                return Action::None;
            };
            community::image_route_action(
                list(&target["images"]),
                *index,
                &item["id"],
                dynamic_image_caption(target),
            )
        }
        DynamicCardOp::OpenDynamicRichLink {
            url_index, orig, ..
        } => {
            let Some(target) = dynamic_target(item, *orig) else {
                return Action::None;
            };
            community::resolve_rich_url_at_index(
                target["text"].as_str().unwrap_or_default(),
                *url_index,
            )
        }
        DynamicCardOp::OpenDynamicAttachment {
            attachment_index,
            orig,
            ..
        } => {
            let Some(target) = dynamic_target(item, *orig) else {
                return Action::None;
            };
            community::resolve_attachment_action(target, *attachment_index)
        }
        DynamicCardOp::OpenDynamicComments { .. } => {
            if let Some(b) = binding {
                community::resolve_post_link(item, b.discussion)
            } else if !s(&item["commentIdStr"]).is_empty() && num(&item["commentType"]) > 0 {
                community::resolve_post_link(item, PostLink::TypedComments)
            } else if num(&item["id"]) > 0 {
                community::dynamic_detail_action(item)
            } else if num(&item["video"]["aid"]) > 0 {
                community::resolve_post_link(item, PostLink::AidComments)
            } else {
                Action::None
            }
        }
        DynamicCardOp::ToggleDynamicLike { liked, .. } => {
            if !is_authenticated(auth) {
                return Action::Go(Route::root("login"));
            }
            let auth_id = decimal_id(&item["id"]);
            if auth_id.is_empty() {
                return Action::None;
            }
            Action::Run(
                "dynamic.like",
                json!({
                    "dynamicId": item["id"],
                    "like": liked,
                }),
            )
        }
        DynamicCardOp::CopyDynamicLink { .. } => {
            community::copy_dynamic_link_action(&decimal_id(&item["id"]))
        }
    }
}

/// Builds the read-only `FollowingProjection` JSON for the `Following` page.
#[allow(clippy::too_many_arguments)]
pub(crate) fn following_projection(
    route: &Route,
    page: &Page,
    auth: &Value,
    following: Option<&crate::app::Following>,
    loading: bool,
    pending: bool,
    appending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let authenticated = is_authenticated(auth);
    let auth_known = auth["status"].is_string();
    let login_prompt = page.extra["loginPrompt"] == true;
    let portal_loading = following.is_some_and(|f| f.loading && f.portal.is_null());
    let feed_type = match s(&route.params["feedType"]) {
        "all" => "all",
        "draw" => "draw",
        _ => "video",
    };
    let host_mid = normalized_host_mid(&route.params["hostMid"]);
    let creators = following
        .map(|f| project_creators(&f.portal, media_images))
        .unwrap_or_default();

    let videos: Vec<Value> = if page.extra["dynamics"].is_array() {
        list(&page.extra["dynamics"])
            .iter()
            .filter(|entry| entry["video"].is_object())
            .enumerate()
            .map(|(i, entry)| project_dynamic_video_card(i, entry, media_images))
            .collect()
    } else {
        page.cards()
            .iter()
            .enumerate()
            .map(|(i, card)| feed::project_feed_card(i, card, false, media_images))
            .collect()
    };
    let dynamics: Vec<Value> = list(&page.extra["dynamics"])
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            community::project_dynamic_post(entry, page.posts.get(i).copied(), media_images)
        })
        .collect();

    json!({
        "frame": {
            "x": 0.0,
            "y": 0.0,
            "width": 0.0,
            "height": 0.0,
            "top": 0.0,
            "bottom": 0.0,
            "loading": loading,
            "initialScrollY": initial_scroll_y.max(0.0),
            "scrollResetToken": scroll_reset_token,
            "coarse": coarse,
        },
        "authenticated": authenticated,
        "authKnown": auth_known,
        "loginPrompt": login_prompt,
        "portalLoading": portal_loading,
        "feedType": feed_type,
        "hostMid": host_mid,
        "creators": creators,
        "videos": videos,
        "dynamics": dynamics,
        "loading": loading,
        "pending": pending,
        "appending": appending,
        "hasMore": page.next.is_some(),
        "issues": project_issues(page),
    })
}

/// Resolves a closed-enum `FollowingActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_following_action(
    op: &FollowingActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
) -> Action {
    match op {
        FollowingActionOp::SelectCreator { host_mid } => {
            let trimmed = host_mid.trim();
            if trimmed.is_empty() {
                Action::Replace(patch_following_route(
                    route,
                    json!({ "hostMid": Value::Null }),
                ))
            } else if let Ok(parsed) = trimmed.parse::<u64>()
                && parsed > 0
            {
                Action::Replace(patch_following_route(
                    route,
                    json!({ "hostMid": parsed.to_string() }),
                ))
            } else {
                Action::None
            }
        }
        FollowingActionOp::OpenRelations => {
            let self_mid = num(&auth["user"]["id"]);
            if !is_authenticated(auth) || self_mid == 0 {
                return Action::Go(Route::root("login"));
            }
            Action::Go(Route::new(
                "space",
                json!({
                    "mid": self_mid.to_string(),
                    "tab": "followings",
                    "standalone": true,
                }),
            ))
        }
        FollowingActionOp::SelectFeedType { feed_type } => {
            if !matches!(*feed_type, "video" | "all" | "draw") {
                return Action::None;
            }
            Action::Replace(patch_following_route(
                route,
                json!({ "feedType": feed_type }),
            ))
        }
        FollowingActionOp::OpenVideo { index } => {
            if page.extra["dynamics"].is_array() {
                let Some(entry) = list(&page.extra["dynamics"])
                    .iter()
                    .filter(|item| item["video"].is_object())
                    .nth(*index)
                else {
                    return Action::None;
                };
                let video = &entry["video"];
                let vid = first(video, &["bvid", "id", "videoId"]);
                if vid.is_empty() {
                    return Action::None;
                }
                let mut tile = video.clone();
                if let Some(obj) = tile.as_object_mut() {
                    obj.insert("pubTs".into(), entry["pubTs"].clone());
                    obj.insert("dynamicId".into(), entry["id"].clone());
                }
                let mut params = json!({
                    "videoId": vid,
                    "authorId": video["authorId"],
                    "tile": tile,
                });
                if !s(&video["partId"]).is_empty() {
                    params["partId"] = video["partId"].clone();
                }
                Action::Go(Route::new("detail", params))
            } else {
                page.cards()
                    .get(*index)
                    .map_or(Action::None, |card| card.action.clone())
            }
        }
        FollowingActionOp::OpenAuthor { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                Action::Go(Route::new("space", json!({ "mid": parsed })))
            } else {
                Action::None
            }
        }
        FollowingActionOp::CardMenu(card_op) => {
            let video_id = match card_op {
                CardMenuOp::QueryFacts { video_id }
                | CardMenuOp::QueueNext { video_id }
                | CardMenuOp::Enqueue { video_id }
                | CardMenuOp::AddWatchLater { video_id, .. }
                | CardMenuOp::RemoveWatchLater { video_id, .. }
                | CardMenuOp::BlockAuthor { video_id }
                | CardMenuOp::UnblockAuthor { video_id } => video_id.as_str(),
            };
            let item = feed::card_menu_item_payload(page, video_id)
                .or_else(|| dynamic_video_card_payload(page, video_id));
            let Some(item) = item else {
                return Action::None;
            };
            feed::resolve_card_menu_op_from_item(card_op, &item)
        }
        FollowingActionOp::DynamicCard(dyn_op) => resolve_dynamic_card_op(dyn_op, page, auth),
        FollowingActionOp::LoadMore => Action::Run("ui.append", Value::Null),
        FollowingActionOp::Refresh => Action::Refresh,
        FollowingActionOp::GoLogin => Action::Go(Route::root("login")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bindings::view::PostBinding, model::Card};

    #[test]
    fn following_projection_deduplicates_creators_and_masks_urls() {
        let mut store = MediaImageStore::new();
        let portal = json!({
            "liveUsers": [
                {
                    "mid": 10001,
                    "name": "LiveCreator",
                    "roomId": 777,
                    "avatarUrl": "http://127.0.0.1:18080/media/live-avatar",
                    "hasUpdate": false
                },
                {
                    "mid": 10002,
                    "name": "NotLive",
                    "roomId": 0,
                    "avatarUrl": "http://127.0.0.1:18080/media/offline"
                }
            ],
            "items": [
                {
                    "mid": 10001,
                    "name": "LiveCreatorDuplicate",
                    "avatarUrl": "http://127.0.0.1:18080/media/dup",
                    "hasUpdate": true
                },
                {
                    "mid": 10003,
                    "name": "UpdatedCreator",
                    "avatarResourceId": "http://127.0.0.1:18080/media/updated-avatar",
                    "hasUpdate": true
                }
            ]
        });

        let creators = project_creators(&portal, &mut store);
        assert_eq!(creators.len(), 2);
        assert_eq!(creators[0]["mid"], "10001");
        assert_eq!(creators[0]["isLive"], true);
        assert!(
            creators[0]["avatarAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert_eq!(creators[1]["mid"], "10003");
        assert_eq!(creators[1]["isLive"], false);
        assert_eq!(creators[1]["hasUpdate"], true);
        assert!(!json!(creators).to_string().contains("127.0.0.1"));
    }

    #[test]
    fn following_video_mode_projects_cards_and_resolves_actions() {
        let mut store = MediaImageStore::new();
        let mut page = Page::default();
        page.extra = json!({
            "dynamics": [
                {
                    "id": "9001",
                    "kind": "draw",
                    "authorMid": 10009,
                    "authorName": "Artist"
                },
                {
                    "id": "9002",
                    "kind": "av",
                    "authorMid": 10001,
                    "authorName": "Uploader",
                    "pubTs": 1_700_000_000,
                    "video": {
                        "bvid": "BV1FOLLOW001",
                        "aid": 5501,
                        "title": "Acoustic Session",
                        "creator": "Uploader",
                        "authorId": 10001,
                        "coverResourceId": "http://127.0.0.1:18080/media/cover-1",
                        "playCount": 12000,
                        "durationMs": 240000
                    }
                }
            ]
        });
        page.next = Some(Route::new("following", json!({ "offset": "next-cursor" })));

        let route = Route::new(
            "following",
            json!({ "feedType": "video", "hostMid": "10001", "offset": "cur-1" }),
        );
        let auth = json!({ "status": "authenticated", "user": { "id": 42 } });

        let proj = following_projection(
            &route, &page, &auth, None, false, false, false, true, 120.0, 3, &mut store,
        );
        assert_eq!(proj["authenticated"], true);
        assert_eq!(proj["authKnown"], true);
        assert_eq!(proj["feedType"], "video");
        assert_eq!(proj["hostMid"], "10001");
        assert_eq!(proj["hasMore"], true);
        assert_eq!(proj["frame"]["coarse"], true);
        assert_eq!(proj["frame"]["initialScrollY"], 120.0);
        assert_eq!(proj["frame"]["scrollResetToken"], 3);
        // A05: Both videos and dynamics are projected; TS selects by feedType.
        assert_eq!(proj["dynamics"].as_array().unwrap().len(), 2);
        let videos = proj["videos"].as_array().unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0]["index"], 0);
        assert_eq!(videos[0]["mediaKey"], "BV1FOLLOW001");
        assert_eq!(videos[0]["aid"], 5501);
        assert_eq!(videos[0]["publishTs"], 1_700_000_000);
        assert!(videos[0].get("canOpenMenu").is_none());
        assert!(videos[0]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(!proj.to_string().contains("127.0.0.1"));

        // B06: OpenRelations navigates to standalone followings page for authenticated self.
        assert_eq!(
            resolve_following_action(&FollowingActionOp::OpenRelations, &route, &page, &auth),
            Action::Go(Route::new(
                "space",
                json!({ "mid": "42", "tab": "followings", "standalone": true })
            ))
        );
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::OpenRelations,
                &route,
                &page,
                &json!({ "status": "guest" })
            ),
            Action::Go(Route::root("login"))
        );

        // OpenVideo uses filtered video index 0 (maps to dynamic 9002).
        let open = resolve_following_action(
            &FollowingActionOp::OpenVideo { index: 0 },
            &route,
            &page,
            &auth,
        );
        assert!(matches!(
            open,
            Action::Go(ref r) if r.name == "detail" && r.params["videoId"] == "BV1FOLLOW001"
        ));
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::OpenVideo { index: 1 },
                &route,
                &page,
                &auth,
            ),
            Action::None
        );

        // CardMenu resolves against dynamics[].video and rejects unknown video IDs.
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::CardMenu(CardMenuOp::AddWatchLater {
                    video_id: "BV1FOLLOW001".into(),
                    aid: None,
                }),
                &route,
                &page,
                &auth,
            ),
            Action::Run(
                "watchLater.add",
                json!({ "videoId": "BV1FOLLOW001", "bvid": "BV1FOLLOW001", "aid": 5501 }),
            )
        );
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::CardMenu(CardMenuOp::QueueNext {
                    video_id: "BV_SPOOFED".into(),
                }),
                &route,
                &page,
                &auth,
            ),
            Action::None
        );

        // SelectCreator clears pagination keys and removes hostMid when empty.
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::SelectCreator {
                    host_mid: String::new(),
                },
                &route,
                &page,
                &auth,
            ),
            Action::Replace(Route::new("following", json!({ "feedType": "video" })))
        );
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::SelectCreator {
                    host_mid: "0".into(),
                },
                &route,
                &page,
                &auth,
            ),
            Action::None
        );
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::SelectFeedType { feed_type: "all" },
                &route,
                &page,
                &auth,
            ),
            Action::Replace(Route::new(
                "following",
                json!({ "feedType": "all", "hostMid": "10001" }),
            ))
        );
    }

    #[test]
    fn following_dynamic_actions_enforce_authoritative_lookup_and_auth() {
        let mut store = MediaImageStore::new();
        let mut page = Page::default();
        page.posts = vec![PostBinding {
            card: PostLink::Dynamic,
            discussion: PostLink::TypedComments,
        }];
        page.extra = json!({
            "dynamics": [
                {
                    "id": "88001",
                    "kind": "draw",
                    "title": "Studio Notes",
                    "authorMid": 20001,
                    "authorName": "Painter",
                    "authorAvatarUrl": "http://127.0.0.1:18080/media/painter",
                    "text": "Check https://www.bilibili.com/opus/12345 today",
                    "commentIdStr": "70001",
                    "commentType": 11,
                    "commentCount": 5,
                    "likeCount": 10,
                    "liked": false,
                    "images": [
                        {
                            "url": "http://127.0.0.1:18080/media/pic-0",
                            "width": 1200,
                            "height": 800,
                            "caption": "Draft 1"
                        }
                    ],
                    "live": {
                        "roomId": 9090,
                        "title": "Live Painting",
                        "coverUrl": "http://127.0.0.1:18080/media/live-cover",
                        "uname": "Painter",
                        "areaName": "Art",
                        "online": 400,
                        "liveStatus": 1
                    }
                }
            ]
        });

        let route = Route::new("following", json!({ "feedType": "all" }));
        let guest = json!({ "status": "unauthenticated" });
        let authed = json!({ "status": "authenticated", "user": { "id": 7 } });

        let proj = following_projection(
            &route, &page, &authed, None, false, false, false, false, 0.0, 0, &mut store,
        );
        assert_eq!(proj["dynamics"].as_array().unwrap().len(), 1);
        assert_eq!(proj["dynamics"][0]["id"], "88001");
        assert!(!proj.to_string().contains("127.0.0.1"));

        // Guest like redirects to login; authenticated like emits dynamic.like.
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::DynamicCard(DynamicCardOp::ToggleDynamicLike {
                    dynamic_id: "88001".into(),
                    liked: true,
                }),
                &route,
                &page,
                &guest,
            ),
            Action::Go(Route::root("login"))
        );
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::DynamicCard(DynamicCardOp::ToggleDynamicLike {
                    dynamic_id: "88001".into(),
                    liked: true,
                }),
                &route,
                &page,
                &authed,
            ),
            Action::Run(
                "dynamic.like",
                json!({ "dynamicId": "88001", "like": true })
            )
        );

        // Image, attachment, rich link, comments, and copy link resolve from authoritative entry.
        let img_act = resolve_following_action(
            &FollowingActionOp::DynamicCard(DynamicCardOp::OpenDynamicImage {
                dynamic_id: "88001".into(),
                index: 0,
                orig: false,
            }),
            &route,
            &page,
            &authed,
        );
        assert!(matches!(img_act, Action::Go(ref r) if r.name == "image"));

        let att_act = resolve_following_action(
            &FollowingActionOp::DynamicCard(DynamicCardOp::OpenDynamicAttachment {
                dynamic_id: "88001".into(),
                attachment_index: 0,
                orig: false,
            }),
            &route,
            &page,
            &authed,
        );
        assert_eq!(
            att_act,
            Action::Go(Route::new("live", json!({ "roomId": 9090 })))
        );

        let link_act = resolve_following_action(
            &FollowingActionOp::DynamicCard(DynamicCardOp::OpenDynamicRichLink {
                dynamic_id: "88001".into(),
                url_index: 0,
                orig: false,
            }),
            &route,
            &page,
            &authed,
        );
        assert_eq!(
            link_act,
            Action::Run(
                "ui.openUrl",
                json!({ "url": "https://www.bilibili.com/opus/12345" }),
            )
        );

        let comment_act = resolve_following_action(
            &FollowingActionOp::DynamicCard(DynamicCardOp::OpenDynamicComments {
                dynamic_id: "88001".into(),
            }),
            &route,
            &page,
            &authed,
        );
        assert!(matches!(
            comment_act,
            Action::Go(ref r) if r.name == "comments" && r.params["oidStr"] == "70001"
        ));

        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::DynamicCard(DynamicCardOp::CopyDynamicLink {
                    dynamic_id: "88001".into(),
                }),
                &route,
                &page,
                &authed,
            ),
            Action::Run("ui.copy", json!({ "text": "https://t.bilibili.com/88001" }))
        );

        // Unknown dynamic ID is rejected.
        assert_eq!(
            resolve_following_action(
                &FollowingActionOp::DynamicCard(DynamicCardOp::CopyDynamicLink {
                    dynamic_id: "999999".into(),
                }),
                &route,
                &page,
                &authed,
            ),
            Action::None
        );

        // Legacy clips fallback still works when dynamics is absent.
        let mut legacy = Page::default();
        legacy.clips = Some(vec![Card {
            title: "Legacy Clip".into(),
            meta: "Creator".into(),
            cover: "http://127.0.0.1:18080/media/legacy".into(),
            badge: "02:30".into(),
            action: Action::Go(Route::new(
                "detail",
                json!({ "videoId": "BV1LEGACY01", "tile": { "creator": "Creator", "authorId": 77 } }),
            )),
        }]);
        let legacy_proj = following_projection(
            &Route::root("following"),
            &legacy,
            &authed,
            None,
            false,
            false,
            false,
            false,
            0.0,
            0,
            &mut store,
        );
        assert_eq!(legacy_proj["videos"][0]["mediaKey"], "BV1LEGACY01");
        assert!(matches!(
            resolve_following_action(
                &FollowingActionOp::OpenVideo { index: 0 },
                &Route::root("following"),
                &legacy,
                &authed,
            ),
            Action::Go(ref r) if r.name == "detail" && r.params["videoId"] == "BV1LEGACY01"
        ));
    }
}
