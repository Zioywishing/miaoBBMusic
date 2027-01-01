//! Read-only data projection and host-authoritative action resolution for
//! `History` (local and cloud watch history).

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{Program, media_image::MediaImageStore, ui_intents::HistoryActionOp},
    model::{Action, Page, Route},
};

use super::{
    first,
    library::{
        Source, activity_entries, find_video_by_id, gate_required, hydrate_library_page,
        project_library_video_item, resolve_video_add_watch_later, resolve_video_block_author,
        resolve_video_enqueue, resolve_video_queue_next, resolve_video_remove,
    },
    list, s,
};

fn history_query(route: &Route) -> &str {
    first(&route.params, &["keyword", "query"])
}

fn reset_history(route: &Route) -> Action {
    let mut params = json!({
        "tab": route.params["tab"],
        "business": route.params["business"],
    });
    if !history_query(route).is_empty() {
        params["keyword"] = Value::Null;
    }
    Action::Replace(Route::new("history", params))
}

/// Builds the read-only `HistoryProjection` JSON for `History` (local & cloud).
#[allow(clippy::too_many_arguments)]
pub(crate) fn history_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let hydrated = hydrate_library_page(vm, route, page, loading);
    let page = hydrated.as_ref();
    let cloud = s(&route.params["tab"]) == "cloud";
    let gate = gate_required(page);

    if gate {
        return json!({
            "cloud": cloud,
            "authRequired": true,
            "loading": false,
            "pending": pending,
            "hasMore": false,
            "query": "",
            "activeBusiness": "all",
            "totalRecords": 0,
            "paused": false,
            "shadowError": false,
            "hasPausedState": false,
            "items": [],
            "coarse": coarse,
            "initialScrollY": 0.0,
        });
    }

    let query = history_query(route);
    let total_records = list(&page.extra["items"]).len();
    let active_business = match s(&route.params["business"]) {
        "archive" => "archive",
        "pgc" => "pgc",
        "live" => "live",
        _ => "all",
    };
    let has_paused_state = page.extra["paused"].is_boolean();
    let paused = page.extra["paused"] == true;
    let shadow_error = page.extra["shadowError"] == true;
    let entries = activity_entries(page);
    let items: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(idx, &v)| project_library_video_item(idx, v, Source::History, media_images))
        .collect();

    json!({
        "cloud": cloud,
        "authRequired": false,
        "loading": loading && entries.is_empty(),
        "pending": pending,
        "hasMore": page.next.is_some(),
        "query": query,
        "activeBusiness": active_business,
        "totalRecords": total_records,
        "paused": paused,
        "shadowError": shadow_error,
        "hasPausedState": has_paused_state,
        "items": items,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

/// Resolves a closed-enum `HistoryActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_history_action(
    op: &HistoryActionOp,
    vm: &Program,
    route: &Route,
    page: &Page,
    queue_visible: bool,
) -> Action {
    let hydrated = hydrate_library_page(vm, route, page, false);
    let page = hydrated.as_ref();

    match op {
        HistoryActionOp::SwitchTab { tab } => {
            Action::Replace(Route::new("history", json!({ "tab": tab })))
        }
        HistoryActionOp::SelectBusiness { business } => {
            let keyword = history_query(route);
            Action::Replace(Route::new(
                "history",
                json!({ "tab": "cloud", "business": business, "keyword": keyword }),
            ))
        }
        HistoryActionOp::SetQuery { query } => {
            let trimmed = query.trim();
            if trimmed.is_empty() {
                reset_history(route)
            } else {
                Action::Replace(Route::new(
                    "history",
                    json!({
                        "tab": route.params["tab"],
                        "business": route.params["business"],
                        "keyword": trimmed,
                    }),
                ))
            }
        }
        HistoryActionOp::SetCloudPaused { paused } => {
            Action::Run("history.cloudShadowSet", json!({ "paused": paused }))
        }
        HistoryActionOp::ClearSearch => reset_history(route),
        HistoryActionOp::ClearLocalHistory => Action::Run("history.clear", json!({})),
        HistoryActionOp::ClearCloudHistory => Action::Run("history.cloudClear", json!({})),
        HistoryActionOp::ResumeCloudHistory => {
            Action::Run("history.cloudShadowSet", json!({ "paused": false }))
        }
        HistoryActionOp::RetryCloudShadow => Action::Refresh,
        HistoryActionOp::OpenItem { id } => {
            let entries = activity_entries(page);
            find_video_by_id(&entries, id)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone())
        }
        HistoryActionOp::OpenAuthor { mid } => {
            Action::Go(Route::new("space", json!({ "mid": mid })))
        }
        HistoryActionOp::RemoveItem { id } => {
            let entries = activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_remove)
        }
        HistoryActionOp::QueueNext { id } => {
            if !queue_visible {
                return Action::None;
            }
            let entries = activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_queue_next)
        }
        HistoryActionOp::Enqueue { id } => {
            if !queue_visible {
                return Action::None;
            }
            let entries = activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_enqueue)
        }
        HistoryActionOp::AddWatchLater { id } => {
            let entries = activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_add_watch_later)
        }
        HistoryActionOp::BlockAuthor { id } => {
            let entries = activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_block_author)
        }
        HistoryActionOp::LoadMore => Action::Run("ui.append", Value::Null),
        HistoryActionOp::GoLogin => Action::Go(Route::root("login")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Button;

    fn test_program() -> Program {
        crate::script::Script::new().unwrap().program()
    }

    #[test]
    fn history_projection_and_actions_preserve_raw_fields_and_direct_runs() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let now_sec = 1_700_000_000_u64;
        let mut page = Page::default();
        page.activity.push(crate::library::ActivityBinding {
            open: Action::Go(Route::new("detail", json!({ "videoId": "BV1HIST00001" }))),
            remove: [Button::new(
                "remove",
                Action::Confirm(
                    "confirm cloud remove".into(),
                    Box::new(Action::Run("history.cloudRemove", json!({ "kid": "1" }))),
                ),
            )],
        });
        page.extra = json!({
            "paused": true,
            "shadowError": false,
            "items": [
                {
                    "bvid": "BV1HIST00001",
                    "videoId": "BV1HIST00001",
                    "aid": 5001,
                    "title": "Live Replay",
                    "authorName": "Music Live",
                    "authorId": 10001,
                    "durationMs": 180000,
                    "positionMs": 60000,
                    "finished": true,
                    "watchedAt": now_sec,
                    "_library": { "order": 42, "visible": true },
                    "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef"
                }
            ]
        });
        let route = Route::new("history", json!({ "tab": "cloud", "business": "archive" }));
        let proj = history_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["cloud"], true);
        assert_eq!(proj["authRequired"], false);
        assert_eq!(proj["paused"], true);
        assert_eq!(proj["shadowError"], false);
        assert_eq!(proj["hasPausedState"], true);
        assert_eq!(proj["totalRecords"], 1);
        assert_eq!(proj["activeBusiness"], "archive");
        let items = proj["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["order"], 42);
        assert_eq!(items[0]["watchedAtMs"], now_sec * 1000);
        assert_eq!(items[0]["durationMs"], 180000);
        assert_eq!(items[0]["positionMs"], 60000);
        assert_eq!(items[0]["watched"], true);
        assert_eq!(items[0]["canPlay"], true);
        assert_eq!(items[0]["canOrganize"], false);
        assert_eq!(items[0]["mediaKey"], "BV1HIST00001");
        assert!(items[0]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(!proj.to_string().contains("127.0.0.1"));

        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::ResumeCloudHistory,
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("history.cloudShadowSet", json!({ "paused": false }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::SetCloudPaused { paused: true },
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("history.cloudShadowSet", json!({ "paused": true }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::ClearCloudHistory,
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("history.cloudClear", json!({}))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::ClearLocalHistory,
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("history.clear", json!({}))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "BV1HIST00001".into(),
                },
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("history.cloudRemove", json!({ "kid": "1" }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::BlockAuthor {
                    id: "BV1HIST00001".into(),
                },
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("blocklist.addUp", json!({ "mid": 10001, "name": "Music Live" }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::AddWatchLater {
                    id: "BV1HIST00001".into(),
                },
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("watchLater.add", json!({ "videoId": "BV1HIST00001", "aid": 5001 }))
        );
    }

    #[test]
    fn history_strict_id_matching_rejects_missing_ids() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let now_sec = 1_700_000_000_u64;

        let mut hist_page = Page::default();
        hist_page.activity = vec![
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1NEW0001" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("history.cloudRemove", json!({ "kid": "archive_new" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("live", json!({ "roomId": 8842 }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("history.cloudRemove", json!({ "kid": "live_8842" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1OLD0002" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("history.cloudRemove", json!({ "kid": "archive_old" })),
                )],
            },
        ];
        hist_page.extra = json!({
            "items": [
                {
                    "bvid": "BV1NEW0001",
                    "videoId": "BV1NEW0001",
                    "title": "New History",
                    "watchedAt": now_sec,
                    "_library": { "order": 30, "visible": true }
                },
                {
                    "business": "live",
                    "kid": "live_8842",
                    "roomId": 8842,
                    "title": "Live History",
                    "watchedAt": now_sec - 10,
                    "_library": { "order": 20, "visible": true }
                },
                {
                    "bvid": "BV1OLD0002",
                    "videoId": "BV1OLD0002",
                    "title": "Old History",
                    "watchedAt": now_sec - 20,
                    "_library": { "order": 10, "visible": true }
                }
            ]
        });
        let hist_route = Route::new("history", json!({ "tab": "cloud" }));
        let hist_proj =
            history_projection(&vm, &hist_route, &hist_page, false, false, false, 0.0, &mut media);
        let projected_ids: Vec<&str> = hist_proj["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap())
            .collect();
        assert_eq!(projected_ids, vec!["BV1NEW0001", "live_8842", "BV1OLD0002"]);

        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "BV1OLD0002".into(),
                },
                &vm,
                &hist_route,
                &hist_page,
                true,
            ),
            Action::Run("history.cloudRemove", json!({ "kid": "archive_old" }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "live_8842".into(),
                },
                &vm,
                &hist_route,
                &hist_page,
                true,
            ),
            Action::Run("history.cloudRemove", json!({ "kid": "live_8842" }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "BV1GONE".into(),
                },
                &vm,
                &hist_route,
                &hist_page,
                true,
            ),
            Action::None
        );
    }
}
