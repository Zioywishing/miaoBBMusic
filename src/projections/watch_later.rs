//! Read-only data projection and host-authoritative action resolution for `WatchLater`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{Program, media_image::MediaImageStore, ui_intents::WatchLaterActionOp},
    library::Picker,
    model::{Action, Page, Route},
};

use super::{
    library::{
        Source, Video, activity_entries, all_activity_entries, find_video_by_id, gate_required,
        hydrate_library_page, project_library_video_item, queue_action, resolve_video_block_author,
        resolve_video_enqueue, resolve_video_queue_next, resolve_video_remove,
        switch_library_top_tab,
    },
    list, s,
};

/// Builds the read-only `WatchLaterProjection` JSON for `WatchLater`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn watch_later_projection(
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
    let gate = gate_required(page);

    if gate {
        return json!({
            "authRequired": true,
            "loading": false,
            "pending": pending,
            "filterPending": false,
            "totalCount": 0,
            "items": [],
            "coarse": coarse,
            "initialScrollY": 0.0,
        });
    }

    let raw_items = list(&page.extra["items"]);
    let total = raw_items.len();
    let filter_pending = page.extra["_library"]["pending"] == true
        || route.params["pending"] == true
        || s(&route.params["filter"]) == "unwatched";
    let show_loading = loading && total == 0;
    let entries = all_activity_entries(page);
    let items: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(idx, &v)| project_library_video_item(idx, v, Source::Later, media_images))
        .collect();

    json!({
        "authRequired": false,
        "loading": show_loading,
        "pending": pending,
        "filterPending": filter_pending,
        "totalCount": total,
        "items": items,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

/// Resolves a closed-enum `WatchLaterActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_watch_later_action(
    op: &WatchLaterActionOp,
    vm: &Program,
    route: &Route,
    page: &Page,
    queue_visible: bool,
) -> Action {
    let hydrated = hydrate_library_page(vm, route, page, false);
    let page = hydrated.as_ref();

    match op {
        WatchLaterActionOp::SwitchTopTab { tab } => {
            switch_library_top_tab(tab, false, false, &Picker::default())
        }
        WatchLaterActionOp::SetFilter { pending } => {
            let next = if *pending {
                Route::new("later", json!({ "pending": true }))
            } else {
                Route::root("later")
            };
            Action::Replace(next)
        }
        WatchLaterActionOp::PlayAll | WatchLaterActionOp::EnqueueAll => {
            let start = matches!(op, WatchLaterActionOp::PlayAll);
            let entries = activity_entries(page);
            let items: Vec<Value> = entries
                .iter()
                .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                .map(Video::queue)
                .collect();
            queue_action(start, &items)
        }
        WatchLaterActionOp::ClearViewed => Action::Run("watchLater.clearViewed", json!({})),
        WatchLaterActionOp::ClearAll => Action::Run("watchLater.clearAll", json!({})),
        WatchLaterActionOp::OpenItem { id } => {
            let entries = all_activity_entries(page);
            find_video_by_id(&entries, id)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone())
        }
        WatchLaterActionOp::OpenAuthor { mid } => {
            Action::Go(Route::new("space", json!({ "mid": mid })))
        }
        WatchLaterActionOp::RemoveItem { id } => {
            let entries = all_activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_remove)
        }
        WatchLaterActionOp::QueueNext { id } => {
            if !queue_visible {
                return Action::None;
            }
            let entries = all_activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_queue_next)
        }
        WatchLaterActionOp::Enqueue { id } => {
            if !queue_visible {
                return Action::None;
            }
            let entries = all_activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_enqueue)
        }
        WatchLaterActionOp::BlockAuthor { id } => {
            let entries = all_activity_entries(page);
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_block_author)
        }
        WatchLaterActionOp::GoLogin => Action::Go(Route::root("login")),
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
    fn watch_later_projection_handles_unavailable_items_and_direct_clean_actions() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut page = Page::default();
        page.extra = json!({
            "items": [
                {
                    "bvid": "BV1LATER0001",
                    "videoId": "BV1LATER0001",
                    "title": "Valid Video",
                    "authorName": "Author",
                    "authorId": 42,
                    "durationMs": 90000,
                    "progressMs": 45000,
                    "watched": true,
                    "playCount": 12000
                },
                {
                    "bvid": "BV1LATER0002",
                    "videoId": "BV1LATER0002",
                    "title": "Invalid Video",
                    "invalid": true,
                    "durationMs": 0
                }
            ]
        });
        let route = Route::root("later");
        let proj = watch_later_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["authRequired"], false);
        assert_eq!(proj["totalCount"], 2);
        assert!(proj.get("watchedCount").is_none());
        assert!(proj.get("queueVisible").is_none());
        let items = proj["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["unavailable"], false);
        assert_eq!(items[0]["watched"], true);
        assert_eq!(items[0]["positionMs"], 45000);
        assert_eq!(items[0]["playCount"], 12000);
        assert_eq!(items[0]["canPlay"], true);
        assert_eq!(items[1]["unavailable"], true);
        assert_eq!(items[1]["canOpen"], false);
        assert_eq!(items[1]["canPlay"], false);

        let play_all = resolve_watch_later_action(
            &WatchLaterActionOp::PlayAll,
            &vm,
            &route,
            &page,
            true,
        );
        match play_all {
            Action::Run("ui.playAll", payload) => {
                assert_eq!(payload["items"].as_array().unwrap().len(), 1);
            }
            other => panic!("expected ui.playAll with 1 playable item, got {other:?}"),
        }
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::ClearViewed,
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("watchLater.clearViewed", json!({}))
        );
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::ClearAll,
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("watchLater.clearAll", json!({}))
        );
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::BlockAuthor {
                    id: "BV1LATER0001".into(),
                },
                &vm,
                &route,
                &page,
                true,
            ),
            Action::Run("blocklist.addUp", json!({ "mid": 42, "name": "Author" }))
        );
    }

    #[test]
    fn watch_later_strict_id_matching_rejects_missing_ids() {
        let vm = test_program();

        let mut later_page = Page::default();
        later_page.activity = vec![
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1LATER_A" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_A" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1LATER_B" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_B" })),
                )],
            },
        ];
        later_page.extra = json!({
            "_library": { "count": 2 },
            "items": [
                { "videoId": "BV1LATER_A", "bvid": "BV1LATER_A", "title": "A", "_library": { "visible": true } },
                { "videoId": "BV1LATER_B", "bvid": "BV1LATER_B", "title": "B", "_library": { "visible": true } },
            ]
        });
        let later_route = Route::root("later");
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::RemoveItem {
                    id: "BV1LATER_B".into(),
                },
                &vm,
                &later_route,
                &later_page,
                true,
            ),
            Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_B" }))
        );
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::RemoveItem {
                    id: "BV1LATER_MISSING".into(),
                },
                &vm,
                &later_route,
                &later_page,
                true,
            ),
            Action::None
        );
    }
}
