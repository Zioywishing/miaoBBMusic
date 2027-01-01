//! Read-only data projection and host-authoritative action resolution for
//! `Collection` creator series and season archive pages.
//!
//! Zero Skia/UiEngine drawing, zero localized UI copy, zero raw media URLs or
//! credentials cross the QuickJS boundary.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::CollectionActionOp},
    model::{Action, Card, Page, Route},
};

use super::{
    decimal_id,
    feed::{project_feed_card, resolve_card_menu_op},
    first, num, project_issues, s,
};

fn default_frame() -> Value {
    json!({
        "x": 0.0,
        "y": 0.0,
        "width": 0.0,
        "height": 0.0,
        "top": 0.0,
        "bottom": 0.0,
    })
}

fn project_frame(page: &Page) -> Value {
    if page.extra["frame"].is_object() {
        page.extra["frame"].clone()
    } else {
        default_frame()
    }
}

fn project_profile(raw: &Value, media_images: &mut MediaImageStore) -> Option<Value> {
    if !raw.is_object() {
        return None;
    }
    let avatar = first(raw, &["avatarResourceId", "avatarUrl"]);
    Some(json!({
        "mid": decimal_id(&raw["mid"]),
        "name": s(&raw["name"]),
        "sign": s(&raw["sign"]),
        "avatarAsset": media_images.register_asset(avatar),
        "fans": num(&raw["fans"]),
        "followingCount": num(&raw["followingCount"]),
        "likeNum": num(&raw["likeNum"]),
        "following": raw["following"] == true || raw["isFollowing"] == true,
    }))
}

fn collection_queue_item(card: &Card) -> Option<Value> {
    let (Action::Go(route) | Action::Replace(route)) = &card.action else {
        return None;
    };
    if route.name != "detail" {
        return None;
    }
    let video_id = s(&route.params["videoId"]);
    if video_id.is_empty() {
        return None;
    }
    let tile = &route.params["tile"];
    let part_id = first(&route.params, &["partId"]);
    let resolved_part = if part_id.is_empty() {
        s(&tile["partId"])
    } else {
        part_id
    };
    let author_id = if tile["authorId"].is_null() {
        &route.params["authorId"]
    } else {
        &tile["authorId"]
    };
    Some(json!({
        "videoId": video_id,
        "partId": resolved_part,
        "title": card.title,
        "coverId": card.cover,
        "authorName": tile["creator"],
        "authorId": author_id,
        "durationMs": num(&tile["durationMs"]),
    }))
}

/// Builds the read-only `CollectionProjection` JSON for `Collection` pages.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collection_projection(
    route: &Route,
    page: &Page,
    auth: &Value,
    loading: bool,
    pending: bool,
    appending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let route_mid = decimal_id(&route.params["mid"]);
    let profile_raw = &page.extra["profile"];
    let mid = if !route_mid.is_empty() && route_mid != "0" {
        route_mid
    } else {
        decimal_id(&profile_raw["mid"])
    };
    let mid_num = mid.parse::<u64>().unwrap_or(0);
    let authenticated = auth["status"] == "authenticated";
    let is_self = mid_num > 0 && num(&auth["user"]["id"]) == mid_num;

    let profile = project_profile(profile_raw, media_images);
    let episodes: Vec<Value> = page
        .cards()
        .iter()
        .enumerate()
        .map(|(i, card)| project_feed_card(i, card, false, media_images))
        .collect();

    let raw_folder = &page.extra["folder"];
    let folder_id = {
        let from_folder = decimal_id(&raw_folder["id"]);
        if !from_folder.is_empty() && from_folder != "0" {
            from_folder
        } else {
            decimal_id(&route.params["id"])
        }
    };
    let folder_kind = {
        let from_folder = s(&raw_folder["kind"]);
        if !from_folder.is_empty() {
            from_folder
        } else {
            let from_route = s(&route.params["kind"]);
            if !from_route.is_empty() {
                from_route
            } else {
                "season"
            }
        }
    };
    let folder_title = {
        let from_folder = s(&raw_folder["title"]);
        if !from_folder.is_empty() {
            from_folder
        } else {
            page.title.trim()
        }
    };
    let folder_description = first(raw_folder, &["description", "intro"]);
    let total = num(&page.extra["total"])
        .max(num(&raw_folder["total"]))
        .max(episodes.len() as u64);

    json!({
        "frame": project_frame(page),
        "mid": mid,
        "authenticated": authenticated,
        "isSelf": is_self,
        "profile": profile,
        "folder": {
            "id": folder_id,
            "kind": folder_kind,
            "title": folder_title,
            "description": folder_description,
            "total": total,
        },
        "episodes": episodes,
        "loading": loading,
        "pending": pending,
        "appending": appending,
        "hasMore": page.next.is_some(),
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

/// Resolves a closed-enum `CollectionActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_collection_action(
    op: &CollectionActionOp,
    _route: &Route,
    page: &Page,
) -> Action {
    match op {
        CollectionActionOp::OpenVideo { index } => page
            .cards()
            .get(*index)
            .map_or(Action::None, |card| card.action.clone()),
        CollectionActionOp::OpenAuthor { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                Action::Go(Route::new("space", json!({ "mid": parsed })))
            } else {
                Action::None
            }
        }
        CollectionActionOp::CardMenu(card_op) => resolve_card_menu_op(card_op, page),
        CollectionActionOp::PlayAll | CollectionActionOp::EnqueueAll => {
            let items: Vec<Value> = page
                .cards()
                .iter()
                .filter_map(collection_queue_item)
                .collect();
            if items.is_empty() {
                return Action::None;
            }
            let cmd = if matches!(op, CollectionActionOp::PlayAll) {
                "ui.playAll"
            } else {
                "ui.enqueueAll"
            };
            Action::Run(cmd, json!({ "items": items }))
        }
        CollectionActionOp::LoadMore => Action::Run("ui.append", json!({})),
        CollectionActionOp::Refresh => Action::Refresh,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::ui_intents::CardMenuOp;

    fn sample_episode(index: usize, bvid: &str) -> Card {
        Card {
            title: format!("Episode {index}"),
            meta: "Acoustic Studio".into(),
            cover: format!("http://127.0.0.1:18080/media/ep-{index}"),
            badge: "05:30".into(),
            action: Action::Go(Route::new(
                "detail",
                json!({
                    "videoId": bvid,
                    "partId": format!("{}", 100 + index),
                    "tile": {
                        "aid": 700 + index as u64,
                        "creator": "Acoustic Studio",
                        "authorId": 10001,
                        "playCount": 15000,
                        "durationMs": 330000
                    }
                }),
            )),
        }
    }

    #[test]
    fn collection_projection_maps_folder_profile_and_masks_urls() {
        let mut store = MediaImageStore::new();
        let route = Route::new(
            "collection",
            json!({ "mid": 10001, "id": 77, "kind": "season" }),
        );
        let mut page = Page {
            title: "Fallback Season".into(),
            ..Page::default()
        };
        page.clips = Some(vec![
            sample_episode(1, "BV1COL000001"),
            sample_episode(2, "BV1COL000002"),
        ]);
        page.extra = json!({
            "total": 10,
            "profile": {
                "mid": 10001,
                "name": "Acoustic Studio",
                "sign": "Live sessions",
                "avatarResourceId": "http://127.0.0.1:18080/media/avatar-10001",
                "fans": 42000,
                "followingCount": 88,
                "likeNum": 310000,
                "following": false
            },
            "folder": {
                "id": 77,
                "kind": "season",
                "title": "Summer Sessions",
                "description": "Full archive",
                "total": 10
            }
        });
        page.next = Some(Route::new(
            "collection",
            json!({ "mid": 10001, "id": 77, "kind": "season", "page": 2 }),
        ));

        let proj = collection_projection(
            &route,
            &page,
            &json!({ "status": "authenticated", "user": { "id": 10001 } }),
            false,
            false,
            false,
            false,
            0.0,
            0,
            &mut store,
        );

        assert_eq!(proj["mid"], "10001");
        assert_eq!(proj["authenticated"], true);
        assert_eq!(proj["isSelf"], true);
        assert_eq!(proj["folder"]["id"], "77");
        assert_eq!(proj["folder"]["kind"], "season");
        assert_eq!(proj["folder"]["title"], "Summer Sessions");
        assert_eq!(proj["folder"]["description"], "Full archive");
        assert_eq!(proj["folder"]["total"], 10);
        assert_eq!(proj["episodes"].as_array().unwrap().len(), 2);
        assert_eq!(proj["hasMore"], true);
        assert!(
            proj["profile"]["avatarAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert!(
            proj["episodes"][0]["coverAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert!(!proj.to_string().contains("127.0.0.1"));
    }

    #[test]
    fn collection_resolver_builds_authoritative_queue_and_actions() {
        let route = Route::new(
            "collection",
            json!({ "mid": 10001, "id": 77, "kind": "season" }),
        );
        let mut page = Page::default();
        page.clips = Some(vec![
            sample_episode(1, "BV1COL000001"),
            sample_episode(2, "BV1COL000002"),
        ]);

        let Action::Run("ui.playAll", play_payload) =
            resolve_collection_action(&CollectionActionOp::PlayAll, &route, &page)
        else {
            panic!("expected ui.playAll");
        };
        let items = play_payload["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["videoId"], "BV1COL000001");
        assert_eq!(items[0]["partId"], "101");
        assert_eq!(items[0]["authorId"], 10001);
        assert_eq!(items[0]["durationMs"], 330000);
        assert_eq!(items[0]["coverId"], "http://127.0.0.1:18080/media/ep-1");

        let Action::Run("ui.enqueueAll", enqueue_payload) =
            resolve_collection_action(&CollectionActionOp::EnqueueAll, &route, &page)
        else {
            panic!("expected ui.enqueueAll");
        };
        assert_eq!(enqueue_payload["items"].as_array().unwrap().len(), 2);

        assert_eq!(
            resolve_collection_action(&CollectionActionOp::OpenVideo { index: 1 }, &route, &page),
            page.cards()[1].action
        );
        assert_eq!(
            resolve_collection_action(
                &CollectionActionOp::OpenAuthor {
                    mid: "10001".into(),
                },
                &route,
                &page,
            ),
            Action::Go(Route::new("space", json!({ "mid": 10001 })))
        );
        assert_eq!(
            resolve_collection_action(
                &CollectionActionOp::CardMenu(CardMenuOp::QueueNext {
                    video_id: "BV1COL000001".into(),
                }),
                &route,
                &page,
            ),
            Action::Run(
                "queue.insertNext",
                json!({
                    "videoId": "BV1COL000001",
                    "partId": "101",
                    "title": "Episode 1",
                    "authorName": "Acoustic Studio",
                    "authorId": 10001,
                    "coverId": "http://127.0.0.1:18080/media/ep-1",
                    "durationMs": 330000,
                }),
            )
        );
        assert_eq!(
            resolve_collection_action(&CollectionActionOp::LoadMore, &route, &page),
            Action::Run("ui.append", json!({}))
        );
        assert_eq!(
            resolve_collection_action(&CollectionActionOp::Refresh, &route, &page),
            Action::Refresh
        );

        let empty_page = Page::default();
        assert_eq!(
            resolve_collection_action(&CollectionActionOp::PlayAll, &route, &empty_page),
            Action::None
        );
    }
}
