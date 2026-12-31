//! Pure non-drawing data projection and host-authoritative action resolution
//! for following `Groups` management (tag list, group members, and tag assignment).
//!
//! No raw media URLs or credentials cross into QuickJS, and every mutating
//! action enforces strict stable ID validation.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::GroupsActionOp},
    model::{Action, Page, Route},
};

use super::{decimal_id, first, list, num, project_issues, s};

const MAX_TAG_NAME_CHARS: usize = 64;

fn is_authenticated(auth: &Value) -> bool {
    auth["status"] == "authenticated" || (auth["status"].is_null() && num(&auth["user"]["id"]) > 0)
}

fn signed_tag_id(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| s(value).parse::<i64>().ok())
}

fn valid_group_ids(page: &Page) -> HashSet<i64> {
    list(&page.extra["groups"])
        .iter()
        .filter_map(|tag| signed_tag_id(&tag["tagId"]))
        .collect()
}

/// Builds the read-only `GroupsProjection` JSON for the `Groups` page.
#[allow(clippy::too_many_arguments)]
pub(crate) fn groups_projection(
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
    let authenticated = is_authenticated(auth);
    let self_mid = num(&auth["user"]["id"]);
    let mid = num(&route.params["mid"]);
    let route_tag_id = signed_tag_id(&route.params["tagId"]);

    let mode = if mid > 0 {
        "assignment"
    } else if route_tag_id.is_some() {
        "members"
    } else {
        "list"
    };

    let target_mid = if mid > 0 {
        mid.to_string()
    } else {
        String::new()
    };
    let route_name = s(&route.params["name"]);
    let target_name = if !route_name.is_empty() {
        route_name
    } else {
        s(&page.extra["name"])
    };
    let matching_group = mid > 0 && mid == num(&page.extra["mid"]);

    let tag_id_str = route_tag_id.map(|id| id.to_string()).unwrap_or_default();
    let raw_groups = list(&page.extra["groups"]);
    let group_name = {
        let explicit = s(&page.extra["group"]["name"]);
        if !explicit.is_empty() {
            explicit
        } else if let Some(target_tag) = route_tag_id {
            raw_groups
                .iter()
                .find(|tag| signed_tag_id(&tag["tagId"]) == Some(target_tag))
                .map_or("", |tag| s(&tag["name"]))
        } else {
            ""
        }
    };

    let tags: Vec<Value> = raw_groups
        .iter()
        .filter_map(|tag| {
            let id = signed_tag_id(&tag["tagId"])?;
            Some(json!({
                "tagId": id.to_string(),
                "name": s(&tag["name"]),
                "count": num(&tag["count"]),
                "tip": s(&tag["tip"]),
                "editable": id > 0,
            }))
        })
        .collect();

    let stored_tag_ids: Vec<String> = list(&page.extra["tagIds"])
        .iter()
        .filter_map(signed_tag_id)
        .map(|id| id.to_string())
        .collect();

    let members: Vec<Value> = list(&page.extra["items"])
        .iter()
        .filter_map(|u| {
            let user_mid = num(&u["mid"]);
            if user_mid == 0 {
                return None;
            }
            let avatar = first(u, &["avatarResourceId", "avatarUrl"]);
            let following = u["following"] == true || u["isFollowing"] == true;
            let mutual = u["mutual"] == true;
            Some(json!({
                "mid": user_mid.to_string(),
                "name": s(&u["name"]),
                "sign": s(&u["sign"]),
                "avatarAsset": media_images.register_asset(avatar),
                "following": following,
                "mutual": mutual,
                "isSelf": self_mid > 0 && user_mid == self_mid,
            }))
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
        "mode": mode,
        "targetMid": target_mid,
        "targetName": target_name,
        "matchingGroup": matching_group,
        "tagId": tag_id_str,
        "groupName": group_name,
        "total": num(&page.extra["total"]),
        "tags": tags,
        "storedTagIds": stored_tag_ids,
        "members": members,
        "loading": loading,
        "pending": pending,
        "appending": appending,
        "hasMore": page.next.is_some(),
        "issues": project_issues(page),
    })
}

/// Resolves a closed-enum `GroupsActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_groups_action(op: &GroupsActionOp, route: &Route, page: &Page) -> Action {
    match op {
        GroupsActionOp::OpenGroup { tag_id } => {
            if !valid_group_ids(page).contains(tag_id) {
                return Action::None;
            }
            Action::Go(Route::new("groups", json!({ "tagId": tag_id })))
        }
        GroupsActionOp::OpenUser { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                Action::Go(Route::new("space", json!({ "mid": parsed })))
            } else {
                Action::None
            }
        }
        GroupsActionOp::OpenAssign { mid } => {
            let Ok(parsed) = mid.trim().parse::<u64>() else {
                return Action::None;
            };
            if parsed == 0 {
                return Action::None;
            }
            let mut params = json!({ "mid": parsed });
            if let Some(member) = list(&page.extra["items"])
                .iter()
                .find(|u| num(&u["mid"]) == parsed)
            {
                let name = s(&member["name"]);
                if !name.is_empty() {
                    params["name"] = Value::String(name.to_owned());
                }
            }
            Action::Go(Route::new("groups", params))
        }
        GroupsActionOp::CreateGroup { name } => {
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_TAG_NAME_CHARS {
                return Action::None;
            }
            Action::Run("relation.createTag", json!({ "name": trimmed }))
        }
        GroupsActionOp::RenameGroup { tag_id, name } => {
            if *tag_id <= 0 || !valid_group_ids(page).contains(tag_id) {
                return Action::None;
            }
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_TAG_NAME_CHARS {
                return Action::None;
            }
            Action::Run(
                "relation.renameTag",
                json!({ "tagId": tag_id, "name": trimmed }),
            )
        }
        GroupsActionOp::DeleteGroup { tag_id } => {
            if *tag_id <= 0 || !valid_group_ids(page).contains(tag_id) {
                return Action::None;
            }
            Action::Run("relation.deleteTag", json!({ "tagId": tag_id }))
        }
        GroupsActionOp::SetUserTags { fid, tag_ids } => {
            let fid_trimmed = fid.trim();
            let expected_mid = decimal_id(&page.extra["mid"]);
            if fid_trimmed.is_empty() || fid_trimmed != expected_mid {
                return Action::None;
            }
            let Ok(fid_num) = fid_trimmed.parse::<u64>() else {
                return Action::None;
            };
            if fid_num == 0 {
                return Action::None;
            }
            let route_mid = num(&route.params["mid"]);
            if route_mid > 0 && route_mid != fid_num {
                return Action::None;
            }
            let allowed = valid_group_ids(page);
            if allowed.is_empty() || tag_ids.is_empty() {
                return Action::None;
            }
            if !tag_ids.iter().all(|id| allowed.contains(id)) {
                return Action::None;
            }
            let mut deduped = Vec::with_capacity(tag_ids.len());
            for &id in tag_ids {
                if !deduped.contains(&id) {
                    deduped.push(id);
                }
            }
            if deduped.len() > 1 {
                deduped.retain(|&id| id != 0);
            }
            Action::Run(
                "relation.setUserTags",
                json!({ "fid": fid_num, "tagIds": deduped }),
            )
        }
        GroupsActionOp::LoadMore => Action::Run("ui.append", Value::Null),
        GroupsActionOp::Refresh => Action::Refresh,
        GroupsActionOp::GoLogin => Action::Go(Route::root("login")),
        GroupsActionOp::Back => Action::Back,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_groups() -> Value {
        json!([
            { "tagId": -10, "name": "Special", "count": 2, "tip": "Priority" },
            { "tagId": 0, "name": "Default", "count": 15, "tip": "" },
            { "tagId": 101, "name": "Music", "count": 4, "tip": "Live" }
        ])
    }

    #[test]
    fn groups_projection_supports_list_members_and_assignment_modes() {
        let mut store = MediaImageStore::new();
        let auth = json!({ "status": "authenticated", "user": { "id": 999 } });

        // List mode.
        let mut list_page = Page::default();
        list_page.extra = json!({ "groups": sample_groups() });
        let list_proj = groups_projection(
            &Route::root("groups"),
            &list_page,
            &auth,
            false,
            false,
            false,
            false,
            0.0,
            0,
            &mut store,
        );
        assert_eq!(list_proj["mode"], "list");
        assert_eq!(list_proj["authenticated"], true);
        let tags = list_proj["tags"].as_array().unwrap();
        assert_eq!(tags.len(), 3);
        assert_eq!(tags[0]["tagId"], "-10");
        assert_eq!(tags[0]["editable"], false);
        assert_eq!(tags[1]["tagId"], "0");
        assert_eq!(tags[1]["editable"], false);
        assert_eq!(tags[2]["tagId"], "101");
        assert_eq!(tags[2]["editable"], true);

        // Members mode.
        let mut members_page = Page::default();
        members_page.extra = json!({
            "groups": sample_groups(),
            "group": { "tagId": -10, "name": "Special" },
            "total": 2,
            "items": [
                {
                    "mid": 10001,
                    "name": "Alice",
                    "sign": "Composer",
                    "avatarResourceId": "http://127.0.0.1:18080/media/alice",
                    "following": true,
                    "mutual": true
                },
                {
                    "mid": 999,
                    "name": "SelfUser",
                    "sign": "",
                    "avatarUrl": "http://127.0.0.1:18080/media/self",
                    "following": false
                }
            ]
        });
        let members_route = Route::new("groups", json!({ "tagId": -10 }));
        let members_proj = groups_projection(
            &members_route,
            &members_page,
            &auth,
            false,
            false,
            false,
            true,
            40.0,
            2,
            &mut store,
        );
        assert_eq!(members_proj["mode"], "members");
        assert_eq!(members_proj["tagId"], "-10");
        assert_eq!(members_proj["groupName"], "Special");
        assert_eq!(members_proj["total"], 2);
        assert_eq!(members_proj["frame"]["coarse"], true);
        assert_eq!(members_proj["frame"]["initialScrollY"], 40.0);
        let members = members_proj["members"].as_array().unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0]["mid"], "10001");
        assert_eq!(members[0]["mutual"], true);
        assert_eq!(members[0]["isSelf"], false);
        assert!(
            members[0]["avatarAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert_eq!(members[1]["isSelf"], true);
        assert!(!members_proj.to_string().contains("127.0.0.1"));

        // Assignment mode.
        let mut assign_page = Page::default();
        assign_page.extra = json!({
            "groups": sample_groups(),
            "mid": 10001,
            "name": "Alice",
            "tagIds": [-10, 101]
        });
        let assign_route = Route::new("groups", json!({ "mid": 10001 }));
        let assign_proj = groups_projection(
            &assign_route,
            &assign_page,
            &auth,
            false,
            false,
            false,
            false,
            0.0,
            0,
            &mut store,
        );
        assert_eq!(assign_proj["mode"], "assignment");
        assert_eq!(assign_proj["targetMid"], "10001");
        assert_eq!(assign_proj["targetName"], "Alice");
        assert_eq!(assign_proj["matchingGroup"], true);
        assert_eq!(assign_proj["storedTagIds"], json!(["-10", "101"]));
    }

    #[test]
    fn groups_resolver_enforces_authoritative_tag_and_mid_guards() {
        let mut page = Page::default();
        page.extra = json!({
            "groups": sample_groups(),
            "mid": 10001,
            "tagIds": [-10, 101],
            "items": [{ "mid": 10001, "name": "Alice" }]
        });
        let route = Route::new("groups", json!({ "mid": 10001 }));

        // Rename / delete reject system tags (<= 0) and missing tags.
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::RenameGroup {
                    tag_id: -10,
                    name: "Hack".into(),
                },
                &route,
                &page,
            ),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::RenameGroup {
                    tag_id: 0,
                    name: "Hack".into(),
                },
                &route,
                &page,
            ),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::RenameGroup {
                    tag_id: 9999,
                    name: "Ghost".into(),
                },
                &route,
                &page,
            ),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(&GroupsActionOp::DeleteGroup { tag_id: -10 }, &route, &page,),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(&GroupsActionOp::DeleteGroup { tag_id: 9999 }, &route, &page,),
            Action::None
        );

        // Valid custom tag rename / delete / create succeed with relation.* host write keys.
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::RenameGroup {
                    tag_id: 101,
                    name: "  Jazz  ".into(),
                },
                &route,
                &page,
            ),
            Action::Run(
                "relation.renameTag",
                json!({ "tagId": 101, "name": "Jazz" })
            )
        );
        assert_eq!(
            resolve_groups_action(&GroupsActionOp::DeleteGroup { tag_id: 101 }, &route, &page,),
            Action::Run("relation.deleteTag", json!({ "tagId": 101 }))
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::CreateGroup {
                    name: "  New Group  ".into(),
                },
                &route,
                &page,
            ),
            Action::Run("relation.createTag", json!({ "name": "New Group" }))
        );

        // SetUserTags rejects mismatched fid, empty tagIds, and unknown tagIds.
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::SetUserTags {
                    fid: "20002".into(),
                    tag_ids: vec![101],
                },
                &route,
                &page,
            ),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::SetUserTags {
                    fid: "10001".into(),
                    tag_ids: vec![101, 404],
                },
                &route,
                &page,
            ),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::SetUserTags {
                    fid: "10001".into(),
                    tag_ids: vec![],
                },
                &route,
                &page,
            ),
            Action::None
        );
        // Valid SetUserTags deduplicates and strips default 0 when combined with non-zero tags.
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::SetUserTags {
                    fid: "10001".into(),
                    tag_ids: vec![0, -10, 101, -10],
                },
                &route,
                &page,
            ),
            Action::Run(
                "relation.setUserTags",
                json!({ "fid": 10001, "tagIds": [-10, 101] }),
            )
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::SetUserTags {
                    fid: "10001".into(),
                    tag_ids: vec![0],
                },
                &route,
                &page,
            ),
            Action::Run(
                "relation.setUserTags",
                json!({ "fid": 10001, "tagIds": [0] })
            )
        );

        // OpenGroup validates existence; OpenAssign carries member name when present.
        assert_eq!(
            resolve_groups_action(&GroupsActionOp::OpenGroup { tag_id: -10 }, &route, &page),
            Action::Go(Route::new("groups", json!({ "tagId": -10 })))
        );
        assert_eq!(
            resolve_groups_action(&GroupsActionOp::OpenGroup { tag_id: 404 }, &route, &page),
            Action::None
        );
        assert_eq!(
            resolve_groups_action(
                &GroupsActionOp::OpenAssign {
                    mid: "10001".into(),
                },
                &route,
                &page,
            ),
            Action::Go(Route::new(
                "groups",
                json!({ "mid": 10001, "name": "Alice" })
            ))
        );
    }
}
