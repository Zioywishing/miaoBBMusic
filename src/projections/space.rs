//! Read-only data projections and host-authoritative action resolution for
//! `Space` creator profile, archive, folder, dynamic, and relations pages.
//!
//! Zero Skia/UiEngine drawing, zero localized UI copy, zero raw media URLs or
//! credentials cross the QuickJS boundary.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{
        media_image::MediaImageStore,
        ui_intents::{DynamicCardOp, SpaceActionOp},
        view::PostLink,
    },
    model::{Action, Page, Route},
};

use super::{
    community::{
        copy_dynamic_link_action, dynamic_detail_action, find_dynamic_in_page, image_route_action,
        project_dynamic_post, resolve_attachment_action, resolve_post_link,
        resolve_rich_url_at_index,
    },
    decimal_id,
    feed::{project_feed_card, resolve_card_menu_op},
    first, list, num, project_issues, s,
};

fn normalize_space_tab(raw: &str) -> &'static str {
    match raw.trim() {
        "collections" => "collections",
        "favorites" => "favorites",
        "dynamics" => "dynamics",
        "coins" => "coins",
        "likes" => "likes",
        "followings" => "followings",
        "followers" => "followers",
        _ => "videos",
    }
}

fn normalize_space_order(raw: &str) -> &'static str {
    match raw.trim() {
        "click" => "click",
        "stow" => "stow",
        _ => "pubdate",
    }
}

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

fn project_folder_item(item: &Value, favorites: bool, media_images: &mut MediaImageStore) -> Value {
    let raw_kind = s(&item["kind"]);
    let kind = if !raw_kind.is_empty() {
        raw_kind
    } else if favorites {
        "favorite"
    } else {
        "season"
    };
    let cover = first(item, &["coverResourceId", "coverUrl", "coverId"]);
    let count = if favorites {
        num(&item["mediaCount"]).max(num(&item["total"]))
    } else {
        num(&item["total"]).max(num(&item["mediaCount"]))
    };
    json!({
        "id": decimal_id(&item["id"]),
        "kind": kind,
        "title": s(&item["title"]),
        "description": first(item, &["description", "intro"]),
        "coverAsset": media_images.register_asset(cover),
        "count": count,
        "isPrivate": item["isPrivate"] == true,
    })
}

fn project_relation_user(user: &Value, auth_mid: u64, media_images: &mut MediaImageStore) -> Value {
    let mid = decimal_id(&user["mid"]);
    let mid_num = mid.parse::<u64>().unwrap_or(0);
    let avatar = first(user, &["avatarResourceId", "avatarUrl"]);
    json!({
        "mid": mid,
        "name": s(&user["name"]),
        "sign": s(&user["sign"]),
        "avatarAsset": media_images.register_asset(avatar),
        "following": user["following"] == true || user["isFollowing"] == true,
        "mutual": user["mutual"] == true,
        "isSelf": mid_num > 0 && auth_mid == mid_num,
    })
}

fn passthrough_error(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|v| !v.is_empty())
}

fn authoritative_space_mid(route: &Route, page: &Page) -> Option<u64> {
    let route_mid = num(&route.params["mid"]);
    if route_mid > 0 {
        return Some(route_mid);
    }
    let profile_mid = num(&page.extra["profile"]["mid"]);
    (profile_mid > 0).then_some(profile_mid)
}

fn route_matches_profile(route: &Route, profile: &Value, target_mid: u64) -> bool {
    if !profile.is_object() || num(&profile["mid"]) != target_mid {
        return false;
    }
    let route_mid = num(&route.params["mid"]);
    route_mid == 0 || route_mid == target_mid
}

fn find_relation_user<'a>(page: &'a Page, target_mid: u64) -> Option<&'a Value> {
    list(&page.extra["items"])
        .iter()
        .find(|user| user.is_object() && num(&user["mid"]) == target_mid)
}

fn find_space_dynamic<'a>(
    page: &'a Page,
    dynamic_id: &str,
) -> Option<(usize, &'a Value, Option<crate::bindings::view::PostBinding>)> {
    if page.extra["items"].is_array() {
        find_dynamic_in_page(page, "items", dynamic_id)
    } else {
        find_dynamic_in_page(page, "dynamics", dynamic_id)
    }
}

/// Builds the read-only `SpaceProjection` JSON for `Space` profile and relations views.
#[allow(clippy::too_many_arguments)]
pub(crate) fn space_projection(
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
    let auth_mid = num(&auth["user"]["id"]);
    let is_self = mid_num > 0 && auth_mid == mid_num;
    let standalone = route.params["standalone"] == true;
    let tab = normalize_space_tab(s(&route.params["tab"]));
    let order = normalize_space_order(s(&route.params["order"]));
    let keyword = s(&route.params["keyword"]).to_owned();

    let profile = project_profile(profile_raw, media_images);
    let profile_blocked = page.extra["profileBlocked"].as_bool();
    let profile_error = passthrough_error(&page.extra["profileError"]);
    let feed_error = passthrough_error(&page.extra["feedError"]);
    let privacy_hidden = page.extra["privacyHidden"] == true;
    let limited_by_privacy = page.extra["limitedByPrivacy"] == true;

    let videos: Vec<Value> = if matches!(tab, "videos" | "coins" | "likes") {
        page.cards()
            .iter()
            .enumerate()
            .map(|(i, card)| project_feed_card(i, card, false, media_images))
            .collect()
    } else {
        Vec::new()
    };

    let dynamics: Vec<Value> = if tab == "dynamics" {
        let raw_dynamics = if page.extra["items"].is_array() {
            list(&page.extra["items"])
        } else {
            list(&page.extra["dynamics"])
        };
        raw_dynamics
            .iter()
            .enumerate()
            .map(|(i, item)| project_dynamic_post(item, page.posts.get(i).copied(), media_images))
            .collect()
    } else {
        Vec::new()
    };

    let folders: Vec<Value> = if matches!(tab, "collections" | "favorites") {
        let is_favorites = tab == "favorites";
        list(&page.extra["items"])
            .iter()
            .map(|item| project_folder_item(item, is_favorites, media_images))
            .collect()
    } else {
        Vec::new()
    };

    let relations: Vec<Value> = if matches!(tab, "followings" | "followers") {
        list(&page.extra["items"])
            .iter()
            .map(|user| project_relation_user(user, auth_mid, media_images))
            .collect()
    } else {
        Vec::new()
    };

    let active_len = match tab {
        "videos" | "coins" | "likes" => videos.len() as u64,
        "dynamics" => dynamics.len() as u64,
        "collections" | "favorites" => folders.len() as u64,
        "followings" | "followers" => relations.len() as u64,
        _ => 0,
    };
    let total = num(&page.extra["total"]).max(active_len);

    json!({
        "frame": project_frame(page),
        "mid": mid,
        "authenticated": authenticated,
        "isSelf": is_self,
        "standalone": standalone,
        "tab": tab,
        "order": order,
        "keyword": keyword,
        "profile": profile,
        "profileBlocked": profile_blocked,
        "profileError": profile_error,
        "feedError": feed_error,
        "privacyHidden": privacy_hidden,
        "limitedByPrivacy": limited_by_privacy,
        "videos": videos,
        "dynamics": dynamics,
        "folders": folders,
        "relations": relations,
        "total": total,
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

fn resolve_space_dynamic_op(op: &DynamicCardOp, page: &Page, auth: &Value) -> Action {
    match op {
        DynamicCardOp::OpenDynamic { dynamic_id } => {
            let Some((_, item, binding)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            binding.map_or_else(
                || dynamic_detail_action(item),
                |b| resolve_post_link(item, b.card),
            )
        }
        DynamicCardOp::OpenDynamicVideo { dynamic_id, orig } => {
            let Some((_, item, _)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            let target = if *orig { &item["orig"] } else { item };
            let video = &target["video"];
            let vid = first(video, &["bvid", "id", "videoId"]);
            if !video.is_object() || vid.is_empty() {
                return Action::None;
            }
            Action::Go(Route::new(
                "detail",
                json!({
                    "videoId": vid,
                    "authorId": video["authorId"],
                    "tile": video,
                }),
            ))
        }
        DynamicCardOp::OpenDynamicImage {
            dynamic_id,
            index,
            orig,
        } => {
            let Some((_, item, _)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            let target = if *orig { &item["orig"] } else { item };
            image_route_action(
                list(&target["images"]),
                *index,
                &item["id"],
                s(&target["title"]),
            )
        }
        DynamicCardOp::OpenDynamicRichLink {
            dynamic_id,
            url_index,
            orig,
        } => {
            let Some((_, item, _)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            let target = if *orig { &item["orig"] } else { item };
            resolve_rich_url_at_index(target["text"].as_str().unwrap_or_default(), *url_index)
        }
        DynamicCardOp::OpenDynamicAttachment {
            dynamic_id,
            attachment_index,
            orig,
        } => {
            let Some((_, item, _)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            let target = if *orig { &item["orig"] } else { item };
            resolve_attachment_action(target, *attachment_index)
        }
        DynamicCardOp::OpenDynamicComments { dynamic_id } => {
            let Some((_, item, binding)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            if let Some(b) = binding {
                return resolve_post_link(item, b.discussion);
            }
            if !s(&item["commentIdStr"]).is_empty() && num(&item["commentType"]) > 0 {
                resolve_post_link(item, PostLink::TypedComments)
            } else {
                dynamic_detail_action(item)
            }
        }
        DynamicCardOp::ToggleDynamicLike { dynamic_id, liked } => {
            let Some((_, item, _)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            if auth["status"] != "authenticated" {
                return Action::Go(Route::root("login"));
            }
            let id = decimal_id(&item["id"]);
            if id.is_empty() {
                return Action::None;
            }
            let next_like = item["liked"].as_bool().map_or(*liked, |cur| !cur);
            Action::Run(
                "dynamic.like",
                json!({
                    "dynamicId": item["id"],
                    "like": next_like,
                }),
            )
        }
        DynamicCardOp::CopyDynamicLink { dynamic_id } => {
            let Some((_, item, _)) = find_space_dynamic(page, dynamic_id) else {
                return Action::None;
            };
            copy_dynamic_link_action(&decimal_id(&item["id"]))
        }
    }
}

/// Resolves a closed-enum `SpaceActionOp` into a host-authoritative `Action`.
///
/// Mutating intents (`ToggleFollow`, `ToggleBlock`, `OpenGroups`, `DynamicCard`)
/// strictly validate target IDs against authoritative host `route`/`page` state.
pub(crate) fn resolve_space_action(
    op: &SpaceActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
) -> Action {
    let tab = normalize_space_tab(s(&route.params["tab"]));
    let authenticated = auth["status"] == "authenticated";
    let self_mid = num(&auth["user"]["id"]);

    match op {
        SpaceActionOp::SelectTab { tab: next_tab } => {
            let Some(space_mid) = authoritative_space_mid(route, page) else {
                return Action::None;
            };
            let mut params = json!({
                "mid": space_mid,
                "tab": next_tab,
            });
            if route.params["standalone"] == true && matches!(*next_tab, "followings" | "followers")
            {
                params["standalone"] = json!(true);
            }
            Action::Replace(Route::new("space", params))
        }
        SpaceActionOp::SetOrder { order } => {
            let Some(space_mid) = authoritative_space_mid(route, page) else {
                return Action::None;
            };
            let mut params = json!({
                "mid": space_mid,
                "tab": "videos",
                "order": order,
            });
            let kw = s(&route.params["keyword"]);
            if !kw.is_empty() {
                params["keyword"] = json!(kw);
            }
            Action::Replace(Route::new("space", params))
        }
        SpaceActionOp::SetKeyword { keyword } => {
            let Some(space_mid) = authoritative_space_mid(route, page) else {
                return Action::None;
            };
            let mut params = json!({
                "mid": space_mid,
                "tab": tab,
            });
            if route.params["standalone"] == true && matches!(tab, "followings" | "followers") {
                params["standalone"] = json!(true);
            }
            if tab == "videos" {
                let ord = s(&route.params["order"]);
                if !ord.is_empty() {
                    params["order"] = json!(normalize_space_order(ord));
                }
            }
            let trimmed = keyword.trim();
            if !trimmed.is_empty() {
                params["keyword"] = json!(trimmed);
            }
            Action::Replace(Route::new("space", params))
        }
        SpaceActionOp::ToggleFollow { mid, follow } => {
            let Ok(target_mid) = mid.trim().parse::<u64>() else {
                return Action::None;
            };
            if target_mid == 0 || (self_mid > 0 && target_mid == self_mid) {
                return Action::None;
            }
            let in_profile = route_matches_profile(route, &page.extra["profile"], target_mid);
            let in_relations = matches!(tab, "followings" | "followers")
                && find_relation_user(page, target_mid).is_some();
            if !in_profile && !in_relations {
                return Action::None;
            }
            if !authenticated {
                return Action::Go(Route::root("login"));
            }
            Action::Run(
                "video.interact",
                json!({
                    "targetMid": target_mid,
                    "action": if *follow { "follow" } else { "unfollow" },
                }),
            )
        }
        SpaceActionOp::ToggleBlock { mid, block } => {
            let Ok(target_mid) = mid.trim().parse::<u64>() else {
                return Action::None;
            };
            if target_mid == 0 || (self_mid > 0 && target_mid == self_mid) {
                return Action::None;
            }
            if authoritative_space_mid(route, page) != Some(target_mid) {
                return Action::None;
            }
            let profile = &page.extra["profile"];
            if profile.is_object() && num(&profile["mid"]) != target_mid {
                return Action::None;
            }
            if *block {
                let raw_name = s(&profile["name"]);
                let name = if raw_name.is_empty() {
                    format!("UID {target_mid}")
                } else {
                    raw_name.to_owned()
                };
                Action::Run(
                    "blocklist.addUp",
                    json!({ "mid": target_mid, "name": name }),
                )
            } else {
                Action::Run("blocklist.removeUp", json!({ "mid": target_mid }))
            }
        }
        SpaceActionOp::OpenGroups { mid } => {
            let Ok(target_mid) = mid.trim().parse::<u64>() else {
                return Action::None;
            };
            if target_mid == 0 {
                return Action::None;
            }
            if !authenticated {
                return Action::Go(Route::root("login"));
            }
            if self_mid > 0 && target_mid == self_mid {
                return Action::Go(Route::root("groups"));
            }
            let profile = &page.extra["profile"];
            let matched = if route_matches_profile(route, profile, target_mid) {
                Some(profile)
            } else if matches!(tab, "followings" | "followers") {
                find_relation_user(page, target_mid)
            } else {
                None
            };
            let Some(user) = matched else {
                return Action::None;
            };
            Action::Go(Route::new(
                "groups",
                json!({
                    "mid": target_mid,
                    "name": s(&user["name"]),
                }),
            ))
        }
        SpaceActionOp::OpenAuthor { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                Action::Go(Route::new("space", json!({ "mid": parsed })))
            } else {
                Action::None
            }
        }
        SpaceActionOp::OpenRelations {
            tab: rel_tab,
            standalone,
        } => {
            let Some(space_mid) = authoritative_space_mid(route, page) else {
                return Action::None;
            };
            let mut params = json!({
                "mid": space_mid,
                "tab": rel_tab,
            });
            if *standalone {
                params["standalone"] = json!(true);
            }
            Action::Go(Route::new("space", params))
        }
        SpaceActionOp::OpenVideo { index } => page
            .cards()
            .get(*index)
            .map_or(Action::None, |card| card.action.clone()),
        SpaceActionOp::OpenFolder { index } => {
            let Some(folder) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            let folder_id = decimal_id(&folder["id"]);
            if folder_id.is_empty() || folder_id == "0" {
                return Action::None;
            }
            if tab == "favorites" {
                Action::Go(Route::new(
                    "favorites",
                    json!({
                        "tab": "cloud",
                        "folderId": folder["id"],
                        "readOnly": true,
                    }),
                ))
            } else if tab == "collections" {
                let kind = s(&folder["kind"]);
                if !matches!(kind, "season" | "series") {
                    return Action::None;
                }
                let Some(space_mid) = authoritative_space_mid(route, page).or_else(|| {
                    let m = num(&folder["mid"]);
                    (m > 0).then_some(m)
                }) else {
                    return Action::None;
                };
                Action::Go(Route::new(
                    "collection",
                    json!({
                        "id": folder["id"],
                        "kind": kind,
                        "mid": space_mid,
                    }),
                ))
            } else {
                Action::None
            }
        }
        SpaceActionOp::CardMenu(card_op) => resolve_card_menu_op(card_op, page),
        SpaceActionOp::DynamicCard(dyn_op) => resolve_space_dynamic_op(dyn_op, page, auth),
        SpaceActionOp::LoadMore => Action::Run("ui.append", json!({})),
        SpaceActionOp::Refresh | SpaceActionOp::RetryProfile | SpaceActionOp::RetryFeed => {
            Action::Refresh
        }
        SpaceActionOp::GoLogin => Action::Go(Route::root("login")),
        SpaceActionOp::Back => Action::Back,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::ui_intents::CardMenuOp;
    use crate::bindings::view::PostBinding;
    use crate::model::Card;

    fn sample_auth(uid: u64) -> Value {
        json!({
            "status": "authenticated",
            "user": { "id": uid, "name": "Viewer" }
        })
    }

    #[test]
    fn space_projection_maps_profile_videos_and_masks_urls() {
        let mut store = MediaImageStore::new();
        let route = Route::new(
            "space",
            json!({ "mid": 10001, "tab": "videos", "order": "click", "keyword": "live" }),
        );
        let mut page = Page::default();
        page.extra = json!({
            "profile": {
                "mid": 10001,
                "name": "Acoustic Studio",
                "sign": "Weekly sessions",
                "avatarResourceId": "http://127.0.0.1:18080/media/avatar-10001",
                "fans": 42000,
                "followingCount": 88,
                "likeNum": 310000,
                "following": true
            },
            "profileBlocked": false,
            "privacyHidden": false,
            "limitedByPrivacy": false,
            "total": 12
        });
        page.clips = Some(vec![Card {
            title: "Session #1".into(),
            meta: "Acoustic Studio".into(),
            cover: "http://127.0.0.1:18080/media/cover-1".into(),
            badge: "04:12".into(),
            action: Action::Go(Route::new(
                "detail",
                json!({
                    "videoId": "BV1SPACE0001",
                    "tile": {
                        "aid": 501,
                        "creator": "Acoustic Studio",
                        "authorId": 10001,
                        "playCount": 9800,
                        "durationMs": 252000
                    }
                }),
            )),
        }]);
        page.next = Some(Route::new("space", json!({ "mid": 10001, "page": 2 })));

        let proj = space_projection(
            &route,
            &page,
            &sample_auth(99999),
            false,
            false,
            false,
            false,
            120.0,
            2,
            &mut store,
        );

        assert_eq!(proj["mid"], "10001");
        assert_eq!(proj["authenticated"], true);
        assert_eq!(proj["isSelf"], false);
        assert_eq!(proj["standalone"], false);
        assert_eq!(proj["tab"], "videos");
        assert_eq!(proj["order"], "click");
        assert_eq!(proj["keyword"], "live");
        assert_eq!(proj["profileBlocked"], false);
        assert_eq!(proj["total"], 12);
        assert_eq!(proj["hasMore"], true);
        assert!(
            proj["profile"]["avatarAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert!(
            proj["videos"][0]["coverAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert!(!proj.to_string().contains("127.0.0.1"));
    }

    #[test]
    fn space_resolver_enforces_authoritative_follow_and_block_ids() {
        let route = Route::new("space", json!({ "mid": 10001, "tab": "followings" }));
        let mut page = Page::default();
        page.extra = json!({
            "profile": { "mid": 10001, "name": "Creator A" },
            "items": [
                { "mid": 20002, "name": "Creator B", "following": false, "mutual": false }
            ]
        });
        let auth = sample_auth(99999);
        let guest = json!({ "status": "guest" });

        // Reject arbitrary mid absent from both profile and relations.
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleFollow {
                    mid: "88888".into(),
                    follow: true,
                },
                &route,
                &page,
                &auth,
            ),
            Action::None
        );

        // Reject self follow.
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleFollow {
                    mid: "99999".into(),
                    follow: true,
                },
                &route,
                &page,
                &auth,
            ),
            Action::None
        );

        // Guest redirects to login when target mid is authoritative.
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleFollow {
                    mid: "10001".into(),
                    follow: true,
                },
                &route,
                &page,
                &guest,
            ),
            Action::Go(Route::root("login"))
        );

        // Authenticated follow on relation row succeeds.
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleFollow {
                    mid: "20002".into(),
                    follow: true,
                },
                &route,
                &page,
                &auth,
            ),
            Action::Run(
                "video.interact",
                json!({ "targetMid": 20002, "action": "follow" }),
            )
        );

        // Block requires matching space mid and uses authoritative profile name.
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleBlock {
                    mid: "20002".into(),
                    block: true,
                },
                &route,
                &page,
                &auth,
            ),
            Action::None
        );
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleBlock {
                    mid: "10001".into(),
                    block: true,
                },
                &route,
                &page,
                &auth,
            ),
            Action::Run(
                "blocklist.addUp",
                json!({ "mid": 10001, "name": "Creator A" }),
            )
        );
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::ToggleBlock {
                    mid: "10001".into(),
                    block: false,
                },
                &route,
                &page,
                &auth,
            ),
            Action::Run("blocklist.removeUp", json!({ "mid": 10001 }))
        );
    }

    #[test]
    fn space_resolver_opens_folders_dynamics_and_card_menus() {
        let auth = sample_auth(99999);

        let col_route = Route::new("space", json!({ "mid": 10001, "tab": "collections" }));
        let mut col_page = Page::default();
        col_page.extra = json!({
            "items": [{ "id": 77, "kind": "season", "title": "Tour 2026", "total": 5 }]
        });
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::OpenFolder { index: 0 },
                &col_route,
                &col_page,
                &auth
            ),
            Action::Go(Route::new(
                "collection",
                json!({ "id": 77, "kind": "season", "mid": 10001 }),
            ))
        );

        let fav_route = Route::new("space", json!({ "mid": 10001, "tab": "favorites" }));
        let mut fav_page = Page::default();
        fav_page.extra = json!({
            "items": [{ "id": 9001, "title": "Favorites", "mediaCount": 8 }]
        });
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::OpenFolder { index: 0 },
                &fav_route,
                &fav_page,
                &auth
            ),
            Action::Go(Route::new(
                "favorites",
                json!({ "tab": "cloud", "folderId": 9001, "readOnly": true }),
            ))
        );

        let dyn_route = Route::new("space", json!({ "mid": 10001, "tab": "dynamics" }));
        let mut dyn_page = Page::default();
        dyn_page.extra = json!({
            "items": [{
                "id": "987654321",
                "kind": "draw",
                "title": "Behind the scenes",
                "text": "Check https://www.bilibili.com/video/BV123456789 and https://www.bilibili.com/read/cv123",
                "liked": false,
                "commentIdStr": "987654321",
                "commentType": 11
            }]
        });
        dyn_page.posts.push(PostBinding {
            card: PostLink::Dynamic,
            discussion: PostLink::TypedComments,
        });

        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::DynamicCard(DynamicCardOp::ToggleDynamicLike {
                    dynamic_id: "987654321".into(),
                    liked: false,
                }),
                &dyn_route,
                &dyn_page,
                &auth,
            ),
            Action::Run(
                "dynamic.like",
                json!({ "dynamicId": "987654321", "like": true })
            )
        );
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::DynamicCard(DynamicCardOp::CopyDynamicLink {
                    dynamic_id: "987654321".into(),
                }),
                &dyn_route,
                &dyn_page,
                &auth,
            ),
            Action::Run(
                "ui.copy",
                json!({ "text": "https://t.bilibili.com/987654321" })
            )
        );

        // Card menu delegates through feed resolver and rejects unknown video IDs.
        assert_eq!(
            resolve_space_action(
                &SpaceActionOp::CardMenu(CardMenuOp::QueueNext {
                    video_id: "BV_UNKNOWN".into(),
                }),
                &col_route,
                &col_page,
                &auth,
            ),
            Action::None
        );
    }
}
