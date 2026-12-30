use super::*;
use miaobb_native_host::{HostConfig, NativeHost};
use tempfile::TempDir;

async fn fixture(settings: Value) -> (TempDir, Host) {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "linux".into(),
        data_dir: dir.path().to_owned(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();
    call(&host, "settings.update", settings).await.unwrap();
    (dir, host)
}

fn row(i: u64) -> Value {
    json!({"videoId":format!("BV1FIXTURE{i:03}"), "partId":"1000",
        "title":format!("曲目 {i}"),"authorName":"音乐现场", "authorId":10001,
        "coverId":format!("cover-{i}"),"durationMs":60000})
}

fn action(i: u64) -> Action {
    Action::Play {
        video_id: format!("BV1FIXTURE{i:03}"),
        part_id: "1000".into(),
        title: format!("曲目 {i}"),
        cover: format!("cover-{i}"),
        start_ms: 0,
    }
}

async fn until(queue: &mut Queue, ready: impl Fn(&Queue) -> bool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            queue.poll();
            assert!(queue.error.is_none(), "{:?}", queue.error);
            if ready(queue) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("queue callbacks timed out");
}

fn saved_row(i: u64) -> Value {
    let mut saved = row(i);
    saved["authorId"] = json!("10001");
    saved
}

// The same sequence also runs directly against the list in queue.test.ts.
#[tokio::test]
async fn list_modes_and_insert_next_follow_the_cursor() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    assert!(!q.can_next());
    for i in 1..=2 {
        q.handle("queue.insertNext", row(i), 0).unwrap();
    }
    assert_eq!(q.list.current, None);
    assert!(q.can_next());
    assert!(!q.can_prev());
    q.next();
    assert_eq!(q.list.current, Some(0));
    q.enqueue(vec![row(3), row(4)], false);
    q.handle("queue.move", json!({"index":0,"to":2}), 0)
        .unwrap();
    assert_eq!(q.list.current, Some(2));
    q.handle(
        "queue.insertNext",
        json!({"videoId":"BV1FIXTURE001","title":"重新录制"}),
        0,
    )
    .unwrap();
    assert_eq!(q.list.current, Some(1));
    let inline = q.reading();
    assert_eq!(inline.selected, Some(1));
    assert!(std::ptr::eq(inline.items, q.list.items.as_slice()));
    assert_eq!(
        serde_json::to_value(inline.items).unwrap(),
        q.extra()["items"]
    );
    assert_eq!(q.list.items[1].video_id, "BV1FIXTURE002");
    assert_eq!(q.list.items[2].part_id, "1000");
    assert_eq!(q.list.items[2].title, "重新录制");
    assert_eq!(q.list.items[2].author_id.as_deref(), Some("10001"));
    q.handle("queue.move", json!({"index":3,"to":0}), 0)
        .unwrap();
    assert_eq!(q.list.current, Some(2));
    q.handle("queue.remove", json!({"index":0}), 0).unwrap();
    assert_eq!(q.list.current, Some(1));
    q.handle("queue.mode", json!({"mode":"shuffle"}), 0)
        .unwrap();
    for _ in 0..32 {
        for method in ["queue.next", "queue.prev"] {
            q.handle(method, Value::Null, 0).unwrap();
            assert!(matches!(q.list.current, Some(0 | 2)));
            q.handle("queue.play", json!({"index":1}), 0).unwrap();
        }
    }
    q.handle("queue.remove", json!({"index":2}), 0).unwrap();
    q.handle("queue.mode", json!({"mode":"order"}), 0).unwrap();
    assert!(!q.can_next());
    q.handle("queue.mode", json!({"mode":"loop"}), 0).unwrap();
    q.next();
    assert_eq!(q.list.current, Some(0));
    q.handle("queue.mode", json!({"mode":"single"}), 0).unwrap();
    q.prev();
    assert_eq!(q.list.current, Some(1));
    q.handle("queue.remove", json!({"index":0}), 0).unwrap();
    q.handle("queue.mode", json!({"mode":"shuffle"}), 0)
        .unwrap();
    q.next();
    assert_eq!(q.list.current, Some(0));
    q.handle("queue.remove", json!({"index":0}), 0).unwrap();
    assert_eq!(q.list.current, None);
}

#[tokio::test]
async fn disabled_queue_never_accumulates_items_but_keeps_context_and_single_loop() {
    let (_dir, host) = fixture(json!({"autoPlayNext":true})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    until(&mut q, |q| q.view.ready).await;
    assert_eq!(q.extra()["enabled"], false);
    assert!(q.reading().items.is_empty() && q.reading().selected.is_none());
    q.begin(&action(1));
    assert!(q.list.items.is_empty());
    assert_eq!(q.extra()["items"], json!([]));
    assert_eq!(q.extra()["currentIndex"], -1);
    assert_eq!(q.extra()["currentItem"]["videoId"], "BV1FIXTURE001");

    // Playing another video does not accumulate a local session queue or enable prev back to unrelated videos
    q.begin(&action(2));
    assert!(q.list.items.is_empty());
    assert!(!q.can_prev() && !q.can_next());

    // Add-to-queue and insertNext are ignored/rejected when disabled
    q.enqueue(vec![row(3)], false);
    assert!(q.list.items.is_empty());
    assert!(q.handle("queue.insertNext", row(3), 0).is_err());

    // Mode cycles strictly between order <-> single when queue is disabled
    q.handle("queue.mode", Value::Null, 0).unwrap();
    assert_eq!(q.view.mode, "single");
    q.ended();
    assert_eq!(q.take_action(), Some(action(2)));
    q.handle("queue.mode", Value::Null, 0).unwrap();
    assert_eq!(q.view.mode, "order");

    // Context navigation (parts -> season -> related) still advances cleanly without populating list
    let details = json!({
        "videoId":"BV1FIXTURE001","partId":"1000",
        "detail":{"creator":"演奏者","parts":[
            {"id":"1000","durationMs":21000},{"id":"1001","durationMs":24000}
        ],"season":{"sections":[
            {"episodes":[row(1)]},
            {"episodes":[{"epId":99,"isPgc":true,"videoId":"BV200","partId":"2500","title":"下一集"}]}
        ]}},
        "related":[{"bvid":"BV1FIXTURE002","title":"相关视频"}]
    });
    q.begin(&action(1));
    q.context(&details);
    assert!(q.can_next());
    assert!(q.list.items.is_empty());
    q.ended();
    let next = q.take_action().unwrap();
    assert!(matches!(&next, Action::Play { part_id, .. } if part_id == "1001"));
    assert!(q.list.items.is_empty());
    q.begin(&next);
    q.ended();
    assert_eq!(q.player_ui()["autoNextTarget"]["videoId"], "ep99");
    q.handle("queue.confirmAutoNext", Value::Null, 0).unwrap();
    assert!(matches!(q.take_action(), Some(Action::Play { video_id, .. }) if video_id == "ep99"));
    assert!(q.list.items.is_empty());

    // Lazy part resolution via play_all plays the first item without populating list
    q.enqueue(vec![json!({"videoId":"BV1FIXTURE001"}), row(2)], true);
    until(&mut q, |q| q.lookup.is_none()).await;
    assert!(
        matches!(q.take_action(), Some(Action::Play { video_id, part_id, .. }) if video_id == "BV1FIXTURE001" && part_id == "1000")
    );
    assert!(q.list.items.is_empty());
}

#[tokio::test]
async fn play_all_add_reorder_remove_and_clear_keep_the_active_track() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.enqueue(vec![row(1), row(2), row(3), row(1)], true);
    assert!(q.poll());
    let first = q.take_action().unwrap();
    assert_eq!(first, action(1));
    q.begin(&first);
    q.enqueue(
        vec![
            json!({"videoId":"BV1FIXTURE001","partId":1001}),
            Value::Null,
        ],
        false,
    );
    assert_eq!(q.list.items.len(), 4);
    assert!(q.can_next());
    assert!(!q.can_prev());
    let Action::Run(method, stale) = q.row_action("queue.remove", 0) else {
        panic!()
    };
    q.handle("queue.move", json!({"index":0,"to":3}), 0)
        .unwrap();
    assert!(!q.can_next());
    assert!(q.can_prev());
    assert!(q.handle(method, stale, 0).is_err());
    q.handle("queue.remove", json!({"index":0}), 0).unwrap();
    assert_eq!(q.list.current, Some(2));
    q.handle("queue.clear", Value::Null, 0).unwrap();
    assert_eq!(q.list.current, None);
    assert!(
        q.view
            .playing
            .as_ref()
            .is_some_and(|v| v.video_id == "BV1FIXTURE001")
    );
    assert!(q.take_action().is_none());
    until(&mut q, |q| q.view.ready).await;
    q.persist();
    let raw = call(&host, "app.getStoredState", json!({"key":"saved_queue_v1"}))
        .await
        .unwrap();
    assert!(raw["value"].is_null());
}

#[tokio::test]
async fn auto_next_is_opt_in_countdown_cancels_and_single_repeats_even_when_off() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.enqueue(vec![row(1), row(2)], false);
    q.begin(&action(1));
    q.ended();
    assert!(q.take_action().is_none() && q.countdown.is_none());
    q.handle("queue.mode", Value::Null, 0).unwrap();
    assert_eq!(q.view.mode, "loop");
    q.prev();
    assert_eq!(q.take_action(), Some(action(2)));
    q.begin(&action(2));
    q.handle("queue.mode", Value::Null, 0).unwrap();
    assert_eq!(q.view.mode, "single");
    q.ended();
    q.ended();
    assert_eq!(q.take_action(), Some(action(2)));
    assert!(q.take_action().is_none());
    q.begin(&action(2));
    q.next();
    assert_eq!(q.take_action(), Some(action(1)));
    q.handle("queue.mode", Value::Null, 0).unwrap();
    assert_eq!(q.view.mode, "shuffle");
    q.handle("queue.mode", Value::Null, 0).unwrap();
    q.handle("queue.autoNext", json!({"enabled":true}), 0)
        .unwrap();
    q.begin(&action(1));
    q.ended();
    assert_eq!(q.page().extra["autoNextSeconds"], 3);
    q.handle("queue.cancelAutoNext", Value::Null, 0).unwrap();
    assert!(q.countdown.is_none() && q.take_action().is_none());
    q.begin(&action(1));
    q.ended();
    q.countdown.as_mut().unwrap().started -= Duration::from_secs(3);
    assert!(q.poll());
    assert_eq!(q.take_action(), Some(action(2)));
    q.begin(&action(2));
    q.ended();
    assert!(q.countdown.is_none() && q.take_action().is_none());
    until(&mut q, |q| !q.view.updating).await;
    let settings = call(&host, "app.getCoreSnapshot", json!({})).await.unwrap();
    assert_eq!(settings["settings"]["autoPlayNext"], true);
    assert_eq!(settings["settings"]["playMode"], "order");
}

#[tokio::test]
async fn resolves_missing_parts_lazily_and_drops_stale_callbacks() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    let tile = json!({"videoId":"BV1FIXTURE001"});
    q.enqueue(vec![tile.clone(), row(2)], true);
    assert!(q.take_action().is_none());
    q.next();
    assert_eq!(q.take_action(), Some(action(2)));
    q.begin(&action(2));
    until(&mut q, |q| q.view.ready).await;
    assert!(q.take_action().is_none());
    q.prev();
    until(&mut q, |q| q.lookup.is_none()).await;
    let resolved = q.take_action().unwrap();
    assert!(matches!(&resolved, Action::Play{video_id,part_id,cover,..}
        if video_id=="BV1FIXTURE001" && part_id=="1000" && !cover.is_empty()));
    q.begin(&resolved);
    assert_eq!(q.list.items.len(), 2);
    assert_eq!(q.list.items[0].duration_ms, 60_000);
    q.enqueue(vec![json!({"videoId":"ss24439"})], true);
    until(&mut q, |q| q.lookup.is_none()).await;
    assert!(
        matches!(q.take_action(), Some(Action::Play { video_id, part_id, .. })
        if video_id=="ep216794" && part_id=="44308001")
    );
    q.enqueue(vec![tile], true);
    q.handle("queue.clear", Value::Null, 0).unwrap();
    tokio::task::yield_now().await;
    q.poll();
    assert!(q.take_action().is_none() && q.list.items.is_empty());
}

#[tokio::test]
async fn dormant_preview_and_current_use_first_row_without_a_restored_cursor() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true,"restoreQueueOnLaunch":true})).await;
    call(
        &host,
        "queue.save",
        json!({"items":[saved_row(1),saved_row(2)],"currentIndex":-1}),
    )
    .await
    .unwrap();
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| !q.list.items.is_empty()).await;
    assert_eq!(
        q.dormant_item(),
        Some(json!({
            "videoId":"BV1FIXTURE001", "partId":"1000", "authorName":"音乐现场",
            "title":"曲目 1", "coverId":"cover-1", "durationMs":60000
        }))
    );
    assert_eq!(q.player_ui()["dormant"], true);
    assert_eq!(q.list.current, None);
    assert!(q.take_action().is_none() && q.save_at.is_none());
    q.handle("queue.current", Value::Null, 0).unwrap();
    assert_eq!(q.list.current, Some(0));
    assert_eq!(q.take_action(), Some(action(1)));
}

#[tokio::test]
async fn dormant_preview_respects_restore_selection_active_playback_and_live() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.enqueue(vec![row(1), row(2)], false);
    assert!(q.dormant_item().is_none());
    assert_eq!(q.player_ui()["dormant"], false);
    q.handle("queue.restore", json!({"enabled":true}), 0)
        .unwrap();
    until(&mut q, |q| !q.view.updating).await;
    q.begin(&action(2));
    assert!(q.dormant_item().is_none());
    q.handle("queue.close", Value::Null, 0).unwrap();
    assert_eq!(q.dormant_item().unwrap()["videoId"], row(2)["videoId"]);
    q.handle("queue.current", Value::Null, 0).unwrap();
    assert_eq!(q.take_action(), Some(action(2)));
    q.begin(&Action::Live {
        room_id: 1,
        title: "直播".into(),
        cover: String::new(),
    });
    assert!(q.dormant_item().is_none());
    q.handle("queue.close", Value::Null, 0).unwrap();
    q.handle("queue.clear", Value::Null, 0).unwrap();
    assert!(q.dormant_item().is_none());
    assert!(q.handle("queue.current", Value::Null, 0).is_err());
    assert!(q.take_action().is_none());
}

#[tokio::test]
async fn restores_only_when_enabled_without_autoplay_and_preserves_early_user_edits() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true,"restoreQueueOnLaunch": true})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.enqueue((1..112).map(row).collect(), false);
    q.handle("queue.play", json!({"index":110}), 0).unwrap();
    q.handle("queue.mode", json!({"mode":"loop"}), 0).unwrap();
    until(&mut q, |q| {
        q.view.ready && !q.view.updating && q.save_at.is_none()
    })
    .await;
    assert_eq!(q.list.items.len(), 111);
    let mut reopened = Queue::new(host.clone(), Handle::current());
    until(&mut reopened, |q| !q.list.items.is_empty()).await;
    assert_eq!(reopened.list.current, Some(99));
    assert_eq!(reopened.list.items.len(), 100);
    assert_eq!(reopened.view.mode, "loop");
    assert!(reopened.take_action().is_none() && reopened.save_at.is_none());
    assert!(!reopened.poll());

    let mut raced = Queue::new(host.clone(), Handle::current());
    until(&mut raced, |q| q.view.ready).await;
    raced.handle("queue.clear", Value::Null, 0).unwrap();
    raced.begin(&action(3));
    assert_eq!(raced.list.items.len(), 1);
    assert_eq!(raced.list.items[0].video_id, "BV1FIXTURE003");
    raced
        .handle("queue.restore", json!({"enabled":false}), 0)
        .unwrap();
    until(&mut raced, |q| !q.view.updating).await;
    let raw = call(&host, "app.getStoredState", json!({"key":"saved_queue_v1"}))
        .await
        .unwrap();
    assert!(raw["value"].is_null());
}

#[tokio::test]
async fn bookmarks_round_trip_by_part_and_live_resets_practice() {
    let (_dir, host) = fixture(json!({"autoPlayNext":true})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    q.begin(&action(1));
    q.handle("queue.loopB", Value::Null, 3_000).unwrap();
    assert!(q.loop_seek(3_400).is_none());
    q.handle("queue.loopA", Value::Null, 1_000).unwrap();
    assert_eq!(q.loop_seek(3_000), Some(1_000));
    assert_eq!(q.loop_seek(3_050), None);
    assert_eq!(q.loop_seek(1_000), None);
    assert_eq!(q.loop_seek(3_100), Some(1_000));
    assert_eq!(q.player_ui()["loopCount"], 2);
    q.ended();
    assert!(q.take_action().is_none());
    q.handle("queue.bookmarkSave", json!({"label":"第一段"}), 0)
        .unwrap();
    assert!(q.handle("queue.bookmarkSave", json!({}), 0).is_err());
    until(&mut q, |q| q.practice.bookmarks.len() == 1).await;
    let saved = q.practice.bookmarks[0].clone();
    assert_eq!(saved["label"], "第一段");
    q.handle("queue.loopClear", Value::Null, 0).unwrap();
    assert_eq!(q.loop_seek(3500), None);

    let mut second = action(1);
    if let Action::Play { part_id, .. } = &mut second {
        *part_id = "1001".into();
    }
    q.begin(&action(1));
    q.begin(&second);
    tokio::task::yield_now().await;
    q.poll();
    assert!(q.practice.bookmarks.is_empty());
    assert!(q.handle("queue.bookmarkApply", saved.clone(), 0).is_err());
    q.begin(&action(1));
    until(&mut q, |q| !q.practice.bookmarks.is_empty()).await;
    q.handle("queue.bookmarkApply", saved.clone(), 0).unwrap();
    assert_eq!(q.loop_seek(0), Some(1_000));
    q.handle("queue.bookmarkRemove", saved, 0).unwrap();
    until(&mut q, |q| q.practice.bookmarks.is_empty()).await;
    q.begin(&Action::Live {
        room_id: 42,
        title: "直播".into(),
        cover: String::new(),
    });
    assert_eq!(q.loop_seek(6_000), None);
    assert!(!q.can_next() && !q.can_prev());
    q.ended();
    assert!(q.take_action().is_none());
}

#[tokio::test]
async fn history_resumes_the_right_part_and_never_resumes_a_finished_item() {
    let (_dir, host) = fixture(json!({"resumePlayback":true,"enablePlayQueue":true})).await;
    call(
        &host,
        "history.upsert",
        json!({
            "videoId":"BV1FIXTURE001","partId":"1002","positionMs":12400,"durationMs":60000
        }),
    )
    .await
    .unwrap();
    let mut q = Queue::new(host.clone(), Handle::current());
    until(&mut q, |q| q.view.ready && q.view.history_size > 0).await;
    q.enqueue(vec![json!({"videoId":"BV1FIXTURE001"})], true);
    until(&mut q, |q| q.lookup.is_none()).await;
    let resumed = q.take_action().unwrap();
    assert!(matches!(&resumed, Action::Play { part_id, start_ms:12400, .. } if part_id=="1002"));
    q.begin(&resumed);
    q.loop_seek(28_000);
    q.begin(&action(2));
    tokio::task::yield_now().await;
    let history = call(&host, "history.list", json!({})).await.unwrap();
    assert_eq!(history["items"][0]["positionMs"], 28000);
    q.begin(&resumed);
    q.ended();
    q.begin(&action(2));
    q.prev();
    assert!(matches!(
        q.take_action(),
        Some(Action::Play { start_ms: 0, .. })
    ));
}

#[tokio::test]
async fn catalog_context_advances_in_priority_order_and_preserves_explicit_queue() {
    let (_dir, host) = fixture(json!({"autoPlayNext":true,"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    let details = json!({
        "videoId":"BV1FIXTURE001","partId":"1000",
        "detail":{"creator":"演奏者","parts":[
            {"id":"1000","durationMs":21000},{"id":"1001","durationMs":24000}
        ],"season":{"sections":[
            {"episodes":[row(1)]},
            {"episodes":[{"epId":99,"isPgc":true,"videoId":"BV200","partId":"2500","title":"下一集"}]}
        ]}},
        "related":[{"bvid":"BV1FIXTURE002","title":"相关视频"}]
    });
    q.begin(&action(1));
    q.context(&details);
    assert!(q.can_next());
    assert_eq!(q.list.items[0].author_name, "演奏者");
    assert_eq!(q.list.items[0].duration_ms, 21000);
    q.ended();
    let next = q.take_action().unwrap();
    assert!(matches!(&next,Action::Play{part_id,..} if part_id=="1001"));
    q.begin(&next);
    q.ended();
    assert_eq!(q.player_ui()["autoNextTarget"]["videoId"], "ep99");
    q.handle("queue.confirmAutoNext", Value::Null, 0).unwrap();
    assert!(matches!(q.take_action(),Some(Action::Play{video_id,..}) if video_id=="ep99"));

    q.enqueue(vec![row(1), row(3)], true);
    q.begin(&action(1));
    q.context(&details);
    q.next();
    assert_eq!(q.take_action(), Some(action(3)));
    q.begin(&action(3));
    q.context(&details); // late supplement must not change this item's neighbors
    assert!(!q.can_next());
    q.handle("queue.clear", Value::Null, 0).unwrap();
    q.begin(&next);
    let mut latest = details;
    latest["partId"] = json!("1001");
    latest["detail"]["season"] = Value::Null;
    latest["settings"] = json!({"showRelated":false});
    q.context(&latest);
    assert!(!q.can_next());
    q.prev();
    assert_eq!(q.take_action(), Some(action(1)));
    q.begin(&action(1));
    q.next();
    assert_eq!(q.take_action(), Some(next.clone()));
    q.begin(&next);
    latest["settings"]["showRelated"] = json!(true);
    q.context(&latest);
    q.ended();
    assert_eq!(q.player_ui()["autoNextTarget"]["videoId"], "BV1FIXTURE002");
    q.loop_seek(0);
    q.poll();
    assert!(q.countdown.is_none());
    q.ended();
    assert!(q.countdown.is_some());
}

#[tokio::test]
async fn external_setting_changes_save_and_purge_an_existing_queue() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.enqueue(vec![row(1)], false);
    q.persist();
    call(
        &host,
        "settings.update",
        json!({"autoNext":true,"restoreQueueOnLaunch":true,"playMode":"shuffle"}),
    )
    .await
    .unwrap();
    q.handle("queue.refresh", Value::Null, 0).unwrap();
    until(&mut q, |q| q.view.restore && q.view.auto).await;
    assert_eq!(q.view.mode, "shuffle");
    assert!(q.save_at.is_some());
    q.persist();
    tokio::task::yield_now().await;
    let saved = call(&host, "queue.getSaved", json!({})).await.unwrap();
    assert_eq!(saved["items"][0]["videoId"], row(1)["videoId"]);
    assert_eq!(saved["playMode"], "shuffle");
    call(
        &host,
        "settings.update",
        json!({"restoreQueueOnLaunch":false,"autoPlayNext":false}),
    )
    .await
    .unwrap();
    q.handle("queue.refresh", Value::Null, 0).unwrap();
    until(&mut q, |q| !q.view.restore && !q.view.auto).await;
    assert_eq!(q.list.items.len(), 1);
    let saved = call(&host, "queue.getSaved", json!({})).await.unwrap();
    assert_eq!(saved["items"], json!([]));

    // Disabling enablePlayQueue clears the in-memory session list immediately
    call(&host, "settings.update", json!({"enablePlayQueue":false}))
        .await
        .unwrap();
    q.handle("queue.refresh", Value::Null, 0).unwrap();
    until(&mut q, |q| !q.view.enabled).await;
    assert!(q.list.items.is_empty());
}

#[tokio::test]
async fn drawer_actions_use_scoped_ids_and_a_b_handles_reversed_points() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.begin(&action(1));
    let page = q.page();
    let button = |op: &str| {
        page.blocks
            .iter()
            .filter_map(|b| match b {
                Block::Buttons(v) => Some(v.as_slice()),
                _ => None,
            })
            .flatten()
            .find_map(|button| match &button.action {
                Action::Run(method, payload) if *method == op => Some(payload.clone()),
                _ => None,
            })
            .unwrap()
    };
    q.handle("queue.loopA", button("queue.loopA"), 5_000)
        .unwrap();
    q.handle("queue.loopB", button("queue.loopB"), 2_000)
        .unwrap();
    assert_eq!(q.practice.range(), Some((2_000, 5_000)));
    q.handle("queue.nudgeA", json!({"deltaMs":500}), 0).unwrap();
    assert_eq!(q.loop_seek(5_000), Some(2_500));
    q.handle("queue.loopRange", json!({"startMs":180,"endMs":700}), 0)
        .unwrap();
    assert_eq!(q.loop_seek(0), Some(180));
    assert!(
        q.handle("queue.loopRange", json!({"startMs":300,"endMs":301}), 0)
            .is_err()
    );
    q.begin(&action(2));
    assert!(
        q.handle("queue.loopB", button("queue.loopB"), 3_000)
            .is_err()
    );
    assert!(q.practice.range().is_none());
    q.handle("queue.close", Value::Null, 0).unwrap();
    assert!(q.view.playing.is_none() && q.take_action().is_none());
    q.handle("queue.current", Value::Null, 0).unwrap();
    assert_eq!(q.take_action(), Some(action(2)));
}

#[tokio::test]
async fn handoff_does_not_overwrite_the_decoder_checkpoint() {
    let (_dir, host) = fixture(json!({})).await;
    let mut q = Queue::new(host.clone(), Handle::current());
    q.begin(&action(1));
    q.loop_seek(9_900);
    call(
        &host,
        "history.upsert",
        json!({"videoId":"BV1FIXTURE001", "partId":"1000",
        "positionMs":10110,"durationMs":60031}),
    )
    .await
    .unwrap();
    q.begin(&action(2));
    q.handle("queue.mode", Value::Null, 0).unwrap();
    until(&mut q, |q| !q.view.updating).await;
    let history = call(&host, "history.list", json!({})).await.unwrap();
    assert_eq!(history["items"][0]["positionMs"], 10110);
    assert_eq!(history["items"][0]["durationMs"], 60031);
}

#[test]
fn queue_projection_keeps_large_identifiers_exact_and_hides_native_resources() {
    let mut covers = Covers::default();
    let cid = u64::MAX;
    let data = json!({
        "videoId":"BV1", "partId":cid, "authorId":cid,
        "coverResourceId":"https://test.invalid/secret-cover",
        "localPath":"/private/location","cookies":"sensitive",
        "parts":[{"id":cid,"durationMs":30000,"url":"https://test.invalid/secret-media"}],
        "season":{"sections":[{"episodes":[{"epId":cid,"isPgc":true}]}]}
    });
    let detail = covers.detail(&data);
    assert_eq!(detail["authorId"], cid.to_string());
    assert_eq!(detail["partId"], cid.to_string());
    assert_eq!(detail["parts"][0]["id"], cid.to_string());
    assert_eq!(detail["episodes"][0]["epId"], cid.to_string());
    for private in ["test.invalid", "/private/", "sensitive"] {
        assert!(!detail.to_string().contains(private));
    }
}

#[tokio::test]
async fn controller_snapshot_is_bounded_and_select_rechecks_both_ids() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    let mut first = row(1);
    first["partId"] = json!(u64::MAX);
    first["authorId"] = json!(u64::MAX);
    let mut entries = vec![first.clone()];
    entries.extend((1..=110).map(row));
    q.enqueue(entries, false);
    let controller = q.controller();
    let snapshot = &controller["queue"];
    assert_eq!(snapshot["items"].as_array().unwrap().len(), 100);
    assert_eq!(snapshot["items"][0]["partId"], u64::MAX.to_string());
    assert_eq!(snapshot["items"][0]["authorId"], u64::MAX.to_string());
    assert!(!snapshot.to_string().contains("cover-"));
    let revision = snapshot["revision"].as_str().unwrap().to_owned();
    assert!(!revision.is_empty() && revision.bytes().all(|c| c.is_ascii_digit()));
    let mut stale = snapshot["items"][0].clone();
    stale["index"] = json!(0);
    stale["revision"] = json!(revision);
    q.handle("queue.down", stale.clone(), 0).unwrap();
    assert!(q.handle("queue.play", stale.clone(), 0).is_err());
    let mut wrong_part = stale.clone();
    wrong_part["revision"] = q.controller()["queue"]["revision"].clone();
    assert!(q.handle("queue.play", wrong_part, 0).is_err());
    q.handle("queue.up", json!({"index":1}), 0).unwrap();
    assert_ne!(q.controller()["queue"]["revision"], revision);
    assert_eq!(
        q.controller()["queue"]["items"][0]["partId"],
        stale["partId"]
    );
    assert!(q.handle("queue.play", stale.clone(), 0).is_err());
    stale["revision"] = json!(u64::MAX);
    assert!(q.handle("queue.play", stale.clone(), 0).is_err());
    q.handle("queue.down", json!({"index":0}), 0).unwrap();
    assert!(q.take_action().is_none());
    let current = q.controller()["queue"]["revision"].clone();
    q.handle(
        "queue.play",
        json!({"index":1,"videoId":first["videoId"],"partId":u64::MAX.to_string(),"revision":current}),
        0,
    )
    .unwrap();
    assert!(
        matches!(q.take_action(),Some(Action::Play{part_id,cover,..}) if part_id==u64::MAX.to_string() && cover=="cover-1")
    );
}

#[tokio::test]
async fn sleep_timer_consumes_an_end_before_single_repeat_and_skips_nonplaying_states() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true,"playMode":"single"})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.begin(&action(1));
    let timer = q.timer(0., Some("end-of-track")).unwrap();
    assert_eq!(timer.stop_at.as_deref(), Some("end-of-track"));
    assert!(q.end_edge(false).unwrap());
    assert!(!q.end_edge(false).unwrap());
    assert!(q.take_action().is_none());
    assert_eq!(q.timer(5., None).unwrap().seconds, Some(300));
    assert!(!q.expired(true, true, false, false, false).unwrap());
    assert!(!q.expired(true, false, true, false, false).unwrap());
    assert!(!q.expired(false, false, false, false, false).unwrap());
    assert!(q.expired(true, false, false, false, false).unwrap());
}

#[tokio::test]
async fn drawer_can_remove_an_unresolved_insert_without_accepting_missing_identity() {
    let (_dir, host) = fixture(json!({"enablePlayQueue":true})).await;
    let mut q = Queue::new(host, Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.begin(&action(1));
    q.handle("queue.insertNext", json!({"videoId":"BV1FIXTURE002"}), 0)
        .unwrap();
    let Action::Run(method, payload) = q.row_action("queue.remove", 1) else {
        panic!()
    };
    assert_eq!(payload["partId"], "");
    for bad in [Value::Null, json!("bad/url"), json!(true)] {
        let mut invalid = payload.clone();
        invalid["partId"] = bad;
        assert!(q.handle(method, invalid, 0).is_err());
    }
    let mut missing = payload.clone();
    missing.as_object_mut().unwrap().remove("partId");
    assert!(q.handle(method, missing, 0).is_err());
    q.handle(method, payload, 0).unwrap();
    assert_eq!(q.list.items.len(), 1);
    assert_eq!(q.list.current, Some(0));
}
