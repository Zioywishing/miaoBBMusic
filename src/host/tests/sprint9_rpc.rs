use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::{Router, routing::get};
use miaobb_native_core::infrastructure::bilibili::BilibiliClient;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::BilibiliSource;
use serde_json::{Value, json};
use tokio::net::TcpListener;

async fn spawn_mock_player_v2_server(v2_hits: Arc<AtomicUsize>) -> String {
    let app = Router::new()
        .route(
            "/x/web-interface/nav",
            get(|| async {
                axum::Json(json!({
                    "code": 0,
                    "data": {
                        "isLogin": false,
                        "wbi_img": {
                            "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                            "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                        }
                    }
                }))
            }),
        )
        .route(
            "/x/player/wbi/v2",
            get(move || {
                let hits = v2_hits.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({
                        "code": 0,
                        "data": {
                            "need_login_subtitle": false,
                            "subtitle": {
                                "subtitles": [{
                                    "id_str": "sub-1",
                                    "lan": "zh-CN",
                                    "lan_doc": "中文",
                                    "subtitle_url": "//aisubtitle.hdslb.com/bfs/subtitle/s9.json",
                                    "ai_type": 0,
                                    "ai_status": 0
                                }]
                            },
                            "view_points": [
                                { "type": 1, "from": 0, "to": 15, "content": "跳过高亮" },
                                {
                                    "type": 2,
                                    "from": 0,
                                    "to": 90,
                                    "content": "第一章 · 开场",
                                    "imgUrl": "http://i0.hdslb.com/bfs/vchapter/ch1.jpg"
                                },
                                {
                                    "type": 2,
                                    "from": 90,
                                    "to": 210,
                                    "content": "第二章 · 主歌",
                                    "imgUrl": ""
                                }
                            ]
                        }
                    }))
                }
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn make_host(dir: &std::path::Path, origin: String) -> Arc<NativeHost> {
    let store = SqliteUserDataStore::open(&dir.join("user-data.sqlite3")).unwrap();
    let client = BilibiliClient::for_test(origin).unwrap();
    let source = Arc::new(BilibiliSource::with_client(client).unwrap());
    NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: dir.to_path_buf(),
            source_mode: None,
        },
        store,
        source,
    )
    .await
    .unwrap()
}

async fn envelope_call(host: &NativeHost, method: &str, payload: Value) -> Value {
    let req = json!({
        "requestId": "req-s9",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1
    })
    .to_string();
    serde_json::from_str(&host.handle_envelope_json(&req).await).unwrap()
}

#[tokio::test]
async fn sprint9_chapters_share_player_v2_cache_and_show_video_chapters_defaults_false() {
    let hits = Arc::new(AtomicUsize::new(0));
    let origin = spawn_mock_player_v2_server(hits.clone()).await;
    let temp = tempfile::tempdir().unwrap();
    let host = make_host(temp.path(), origin.clone()).await;

    // 1. Law 5: showVideoChapters defaults to false and persists cleanly across restart
    let boot = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(boot["settings"]["showVideoChapters"], false);

    let updated = host
        .dispatch("settings.update", json!({ "showVideoChapters": true }))
        .await
        .unwrap();
    assert_eq!(updated["showVideoChapters"], true);

    // 2. subtitles.list returns both tracks AND official type==2 chapters with proxied imgUrl
    let subs = host
        .dispatch(
            "subtitles.list",
            json!({ "videoId": "BV1S9CHAP", "cid": 99001 }),
        )
        .await
        .unwrap();
    assert_eq!(subs["tracks"].as_array().unwrap().len(), 1);
    let chapters = subs["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["title"], "第一章 · 开场");
    assert_eq!(chapters[0]["fromMs"], 0);
    assert_eq!(chapters[0]["toMs"], 90_000);
    assert!(
        chapters[0]["imgUrl"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(chapters[1]["title"], "第二章 · 主歌");
    assert!(chapters[1].get("imgUrl").is_none());

    // 3. Dedicated video.chapters for the SAME cid reuses shared cache -> strictly 1 upstream hit!
    let ch_resp = host
        .dispatch(
            "video.chapters",
            json!({ "videoId": "BV1S9CHAP", "cid": 99001 }),
        )
        .await
        .unwrap();
    assert_eq!(ch_resp["cid"], 99001);
    assert_eq!(ch_resp["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // 4. Restart preserves showVideoChapters: true
    drop(host);
    let reopened = make_host(temp.path(), origin).await;
    let boot2 = reopened
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(boot2["settings"]["showVideoChapters"], true);
}

#[tokio::test]
async fn sprint9_audio_scenes_crud_validation_cap_and_atomic_backup_compat() {
    let hits = Arc::new(AtomicUsize::new(0));
    let origin = spawn_mock_player_v2_server(hits).await;
    let temp = tempfile::tempdir().unwrap();
    let host = make_host(temp.path(), origin.clone()).await;

    // 1. Initially empty
    let list0 = host.dispatch("audioScenes.list", json!({})).await.unwrap();
    assert!(list0["items"].as_array().unwrap().is_empty());

    // 2. Rejects empty nodes, $host pluginId, and >32 char names
    let empty_nodes = envelope_call(
        &host,
        "audioScenes.save",
        json!({ "name": "空场景", "nodes": [] }),
    )
    .await;
    assert_eq!(empty_nodes["error"]["code"], "INVALID_REQUEST");

    let host_plugin = envelope_call(
        &host,
        "audioScenes.save",
        json!({
            "name": "非法宿主",
            "nodes": [{ "pluginId": "$host", "nodeId": "gain" }]
        }),
    )
    .await;
    assert_eq!(host_plugin["error"]["code"], "INVALID_REQUEST");

    let long_name = envelope_call(
        &host,
        "audioScenes.save",
        json!({
            "name": "声".repeat(33),
            "nodes": [{ "pluginId": "example.audio.one", "nodeId": "main" }]
        }),
    )
    .await;
    assert_eq!(long_name["error"]["code"], "INVALID_REQUEST");

    // 3. Save strips transient instanceId, preserves generic parameters/configuration, upserts by name
    let saved1 = host
        .dispatch(
            "audioScenes.save",
            json!({
                "name": "  Night Listening  ",
                "nodes": [
                    {
                        "pluginId": "example.audio.first",
                        "nodeId": "processor",
                        "instanceId": "ephemeral-uuid-must-be-stripped",
                        "parameters": { "0": 1.5, "1": -2.0 },
                        "configuration": { "mode": "soft" }
                    }
                ]
            }),
        )
        .await
        .unwrap();
    let scene_id = saved1["item"]["id"].as_str().unwrap().to_owned();
    assert_eq!(saved1["item"]["name"], "Night Listening");
    assert!(saved1["item"]["nodes"][0].get("instanceId").is_none());
    assert_eq!(saved1["item"]["nodes"][0]["parameters"]["0"], 1.5);
    assert_eq!(saved1["item"]["nodes"][0]["configuration"]["mode"], "soft");

    // Upsert via case-insensitive name keeps the same id and createdAt
    let updated1 = host
        .dispatch(
            "audioScenes.save",
            json!({
                "name": "night listening",
                "nodes": [
                    {
                        "pluginId": "example.audio.first",
                        "nodeId": "processor",
                        "parameters": { "0": 3.0 }
                    },
                    {
                        "pluginId": "example.audio.second",
                        "nodeId": "space",
                        "configuration": { "wet": 22 }
                    }
                ]
            }),
        )
        .await
        .unwrap();
    assert_eq!(updated1["item"]["id"], scene_id);
    assert_eq!(updated1["items"].as_array().unwrap().len(), 1);
    assert_eq!(updated1["item"]["nodes"].as_array().unwrap().len(), 2);

    // 4. Export backup JSON includes audioScenes and stats.audioScenes
    let exported = host
        .dispatch("library.exportJson", json!({}))
        .await
        .unwrap();
    assert_eq!(exported["stats"]["audioScenes"], 1);
    let backup_content = exported["content"].as_str().unwrap().to_owned();

    // 5. Enforce 20-scene cap with exact message
    for i in 2..=20 {
        host.dispatch(
            "audioScenes.save",
            json!({
                "name": format!("Scene {i:02}"),
                "nodes": [{ "pluginId": "example.audio.first", "nodeId": "processor" }]
            }),
        )
        .await
        .unwrap();
    }
    let cap_err = envelope_call(
        &host,
        "audioScenes.save",
        json!({
            "name": "Scene 21",
            "nodes": [{ "pluginId": "example.audio.first", "nodeId": "processor" }]
        }),
    )
    .await;
    assert_eq!(cap_err["error"]["code"], "INVALID_REQUEST");
    assert!(cap_err["error"]["message"].as_str().unwrap().contains("20"));

    // 6. Remove scene works cleanly
    let removed = host
        .dispatch("audioScenes.remove", json!({ "id": scene_id }))
        .await
        .unwrap();
    assert_eq!(removed["removed"], true);
    assert_eq!(removed["items"].as_array().unwrap().len(), 19);

    // 7. Import into a fresh host restores audioScenes atomically AND imports Sprint 6 legacy v1 backup without audioScenes!
    let dst_dir = tempfile::tempdir().unwrap();
    let dst_host = make_host(dst_dir.path(), origin).await;

    let imported = dst_host
        .dispatch(
            "library.importJson",
            json!({ "content": backup_content, "mode": "merge" }),
        )
        .await
        .unwrap();
    assert_eq!(imported["importedAudioScenes"], 1);

    // Re-importing same backup deduplicates scene cleanly
    let reimported = dst_host
        .dispatch(
            "library.importJson",
            json!({ "content": backup_content, "mode": "merge" }),
        )
        .await
        .unwrap();
    assert_eq!(reimported["importedAudioScenes"], 0);
    assert!(reimported["skippedDuplicates"].as_u64().unwrap() >= 1);

    // Legacy Sprint 6 v1 backup (NO audioScenes key at all) imports cleanly and preserves existing scenes!
    let legacy_v1 = json!({
        "schemaVersion": 1,
        "app": "MiaoMusic",
        "exportedAt": "2026-12-12T00:00:00Z",
        "favorites": {
            "rootName": "本地收藏",
            "videoIds": ["BV1LEGACY"],
            "children": []
        },
        "videos": [{
            "videoId": "BV1LEGACY",
            "bvid": "BV1LEGACY",
            "title": "旧版备份曲目",
            "creator": "UP",
            "durationMs": 180_000,
            "coverUrl": "https://i0.hdslb.com/legacy.jpg"
        }],
        "bookmarks": []
    })
    .to_string();
    let legacy_imp = dst_host
        .dispatch(
            "library.importJson",
            json!({ "content": legacy_v1, "mode": "merge" }),
        )
        .await
        .unwrap();
    assert_eq!(legacy_imp["importedVideos"], 1);
    assert_eq!(legacy_imp["importedAudioScenes"], 0);
    let dst_scenes = dst_host
        .dispatch("audioScenes.list", json!({}))
        .await
        .unwrap();
    assert_eq!(dst_scenes["items"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn sprint9_local_lyrics_crud_lru_50_eviction_and_1mb_guard() {
    let hits = Arc::new(AtomicUsize::new(0));
    let origin = spawn_mock_player_v2_server(hits).await;
    let temp = tempfile::tempdir().unwrap();
    let host = make_host(temp.path(), origin.clone()).await;

    // 1. Missing entry returns { item: null }
    let empty = host
        .dispatch(
            "subtitles.local.get",
            json!({ "videoId": "BV1LYR001", "partId": "1001" }),
        )
        .await
        .unwrap();
    assert!(empty["item"].is_null());

    // 2. Save bilingual local LRC lyrics and read back
    let saved = host
        .dispatch(
            "subtitles.local.save",
            json!({
                "videoId": "BV1LYR001",
                "partId": "1001",
                "label": "晴天双语.lrc",
                "format": "lrc",
                "cues": [
                    { "fromMs": 1000, "toMs": 4500, "text": "故事的小黄花" },
                    { "fromMs": 4500, "toMs": 9000, "content": "从出生那年就飘着" }
                ],
                "secondaryCues": [
                    { "fromMs": 1000, "toMs": 4500, "text": "Little yellow flower of the story" }
                ]
            }),
        )
        .await
        .unwrap();
    assert_eq!(saved["item"]["scopeKey"], "BV1LYR001::1001");
    assert_eq!(saved["item"]["format"], "lrc");
    assert_eq!(saved["item"]["cues"].as_array().unwrap().len(), 2);
    assert_eq!(saved["item"]["cues"][1]["text"], "从出生那年就飘着");
    assert_eq!(saved["item"]["secondaryCues"].as_array().unwrap().len(), 1);

    // 3. Oversized > 1 MB payload is rejected with INVALID_REQUEST
    let big_line = "あ".repeat(450); // ~1350 UTF-8 bytes per cue
    let huge_cues: Vec<Value> = (0..1000_u64)
        .map(|i| {
            json!({
                "fromMs": i * 1000,
                "toMs": i * 1000 + 800,
                "text": big_line
            })
        })
        .collect();
    let oversize = envelope_call(
        &host,
        "subtitles.local.save",
        json!({
            "videoId": "BV1HUGE",
            "label": "oversize.lrc",
            "format": "lrc",
            "cues": huge_cues
        }),
    )
    .await;
    assert_eq!(oversize["error"]["code"], "INVALID_REQUEST");

    // 4. LRU cap = 50: save 51 additional scopes (total 52 attempted) -> oldest 2 evicted (BV1LYR001::1001 & BV1LRU00)
    for i in 0..51_u32 {
        host.dispatch(
            "subtitles.local.save",
            json!({
                "videoId": format!("BV1LRU{i:02}"),
                "partId": "1",
                "label": format!("track-{i}.srt"),
                "format": "srt",
                "cues": [{ "fromMs": 0, "toMs": 3000, "text": format!("Line {i}") }]
            }),
        )
        .await
        .unwrap();
    }

    // Oldest two evicted
    assert!(
        host.dispatch(
            "subtitles.local.get",
            json!({ "videoId": "BV1LYR001", "partId": "1001" })
        )
        .await
        .unwrap()["item"]
            .is_null()
    );
    assert!(
        host.dispatch(
            "subtitles.local.get",
            json!({ "videoId": "BV1LRU00", "partId": "1" })
        )
        .await
        .unwrap()["item"]
            .is_null()
    );
    // Scopes 01..=50 retained (50 entries)
    assert_eq!(
        host.dispatch(
            "subtitles.local.get",
            json!({ "videoId": "BV1LRU01", "partId": "1" })
        )
        .await
        .unwrap()["item"]["label"],
        "track-1.srt"
    );
    assert_eq!(
        host.dispatch(
            "subtitles.local.get",
            json!({ "videoId": "BV1LRU50", "partId": "1" })
        )
        .await
        .unwrap()["item"]["label"],
        "track-50.srt"
    );

    // 5. Remove + restart durability
    let rm1 = host
        .dispatch(
            "subtitles.local.remove",
            json!({ "videoId": "BV1LRU50", "partId": "1" }),
        )
        .await
        .unwrap();
    assert_eq!(rm1["removed"], true);
    let rm2 = host
        .dispatch(
            "subtitles.local.remove",
            json!({ "videoId": "BV1LRU50", "partId": "1" }),
        )
        .await
        .unwrap();
    assert_eq!(rm2["removed"], false);

    drop(host);
    let reopened = make_host(temp.path(), origin).await;
    assert_eq!(
        reopened
            .dispatch(
                "subtitles.local.get",
                json!({ "videoId": "BV1LRU49", "partId": "1" })
            )
            .await
            .unwrap()["item"]["label"],
        "track-49.srt"
    );
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint9_fixture_source_exposes_deterministic_chapters_and_empty_non_chaptered_cid() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let with_chapters = host
        .dispatch(
            "video.chapters",
            json!({ "videoId": "BV1FIXTURE001", "cid": 1000 }),
        )
        .await
        .unwrap();
    let chs = with_chapters["chapters"].as_array().unwrap();
    assert_eq!(chs.len(), 4);
    assert_eq!(chs[0]["title"], "前奏");
    assert_eq!(chs[1]["title"], "主歌 · 夜曲");
    assert_eq!(chs[2]["title"], "副歌");
    assert_eq!(chs[3]["title"], "尾奏");

    let no_chapters = host
        .dispatch(
            "video.chapters",
            json!({ "videoId": "BV1FIXTURE001", "cid": 1001 }),
        )
        .await
        .unwrap();
    assert!(no_chapters["chapters"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn local_lyrics_version_checked_under_same_guard_for_save_and_remove() {
    let origin = spawn_mock_player_v2_server(Arc::new(AtomicUsize::new(0))).await;
    let temp = tempfile::tempdir().unwrap();
    let host = make_host(temp.path(), origin).await;
    let mut payload = json!({
        "videoId": "BV1CAS", "partId": 101, "format": "lrc", "expectedVersion": null,
        "cues": [{"fromMs": 0, "toMs": 250, "text": "first"}]
    });
    let save = "subtitles.local.save";
    let remove = "subtitles.local.remove";
    let first = host.dispatch(save, payload.clone()).await.unwrap();
    let rev = first["item"]["updatedAt"].as_u64().unwrap();
    for method in [save, remove] {
        let result = host.dispatch(method, payload.clone()).await.unwrap();
        assert_eq!(result, json!({"conflict": true}));
    }
    payload["expectedVersion"] = json!(rev);
    payload["cues"][0]["text"] = json!("new");
    let next = host.dispatch(save, payload.clone()).await.unwrap();
    let next_rev = next["item"]["updatedAt"].as_u64().unwrap();
    assert!(next_rev > rev);
    for method in [save, remove] {
        let result = host.dispatch(method, payload.clone()).await.unwrap();
        assert_eq!(result, json!({"conflict": true}));
    }
    let current = host
        .dispatch("subtitles.local.get", payload.clone())
        .await
        .unwrap();
    assert_eq!(current["item"], next["item"]);
    payload["expectedVersion"] = json!(-1);
    assert!(host.dispatch(remove, payload.clone()).await.is_err());
    payload["expectedVersion"] = json!(next_rev);
    let removed = host.dispatch(remove, payload).await.unwrap();
    assert_eq!(removed["removed"], true);
}
