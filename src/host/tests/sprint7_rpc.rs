use std::sync::Arc;

use axum::{Router, routing::get};
use miaobb_native_core::infrastructure::bilibili::BilibiliClient;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::BilibiliSource;
use serde_json::{Value, json};
use tokio::net::TcpListener;

async fn spawn_mock_bilibili() -> String {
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
            "/x/web-interface/wbi/view",
            get(|| async {
                axum::Json(json!({
                    "code": 0,
                    "data": {
                        "bvid": "BV1S7HIRES",
                        "aid": 77001,
                        "title": "无损 Hi-Res 现场测试",
                        "desc": "Sprint 7 端到端测试",
                        "duration": 240,
                        "pic": "https://i0.hdslb.com/bfs/archive/s7.jpg",
                        "pubdate": 1_710_000_000_u64,
                        "owner": { "mid": 7001, "name": "音乐现场", "face": "https://i0.hdslb.com/bfs/face/s7.jpg" },
                        "stat": { "view": 100000, "danmaku": 500, "like": 8000, "coin": 2000, "favorite": 4000, "reply": 300, "share": 150 },
                        "pages": [{ "cid": 770011, "page": 1, "part": "完整版", "duration": 240 }]
                    }
                }))
            }),
        )
        .route(
            "/x/player/wbi/playurl",
            get(|| async {
                axum::Json(json!({
                    "code": 0,
                    "data": {
                        "dash": {
                            "video": [
                                {
                                    "id": 120,
                                    "baseUrl": "https://upos.bilivideo.com/s7-4k-av1.m4s",
                                    "codecs": "av01.0.08M.08",
                                    "width": 3840,
                                    "height": 2160,
                                    "bandwidth": 9_000_000,
                                    "frameRate": "60"
                                },
                                {
                                    "id": 120,
                                    "baseUrl": "https://upos.bilivideo.com/s7-4k-hevc.m4s",
                                    "codecs": "hev1.1.6.L150",
                                    "width": 3840,
                                    "height": 2160,
                                    "bandwidth": 12_400_000,
                                    "frameRate": "60000/1001",
                                    "mimeType": "video/mp4"
                                },
                                {
                                    "id": 80,
                                    "baseUrl": "https://upos.bilivideo.com/s7-1080-avc.m4s",
                                    "codecs": "avc1.640028",
                                    "width": 1920,
                                    "height": 1080,
                                    "bandwidth": 3_600_000,
                                    "frameRate": "30",
                                    "mimeType": "video/mp4"
                                }
                            ],
                            "audio": [
                                {
                                    "id": 30216,
                                    "baseUrl": "https://upos.bilivideo.com/s7-64k.m4s",
                                    "codecs": "mp4a.40.2",
                                    "bandwidth": 64_000,
                                    "mimeType": "audio/mp4"
                                },
                                {
                                    "id": 30232,
                                    "baseUrl": "https://upos.bilivideo.com/s7-132k.m4s",
                                    "codecs": "mp4a.40.2",
                                    "bandwidth": 132_000,
                                    "mimeType": "audio/mp4"
                                },
                                {
                                    "id": 30280,
                                    "baseUrl": "https://upos.bilivideo.com/s7-192k.m4s",
                                    "codecs": "mp4a.40.2",
                                    "bandwidth": 192_000,
                                    "mimeType": "audio/mp4"
                                }
                            ],
                            "flac": {
                                "display": true,
                                "audio": {
                                    "id": 30251,
                                    "baseUrl": "https://upos.bilivideo.com/s7-flac.m4s",
                                    "codecs": "fLaC",
                                    "bandwidth": 1_620_000,
                                    "mimeType": "audio/mp4"
                                }
                            },
                            "dolby": {
                                "type": 2,
                                "audio": [
                                    {
                                        "id": 30255,
                                        "baseUrl": "https://upos.bilivideo.com/s7-dolby.m4s",
                                        "codecs": "ec-3",
                                        "bandwidth": 768_000,
                                        "mimeType": "audio/mp4"
                                    }
                                ]
                            }
                        }
                    }
                }))
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn make_host_with_origin(dir: &std::path::Path, origin: String) -> Arc<NativeHost> {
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

#[tokio::test]
async fn sprint7_media_resolve_ranks_flac_above_aac_excludes_dolby_and_emits_stream_info() {
    let origin = spawn_mock_bilibili().await;
    let temp = tempfile::tempdir().unwrap();
    let host = make_host_with_origin(temp.path(), origin).await;

    // 1. Default allowFlac=true + auto audio selects 30251 Hi-Res FLAC and 120 HEVC (excluding AV1 & Dolby)
    let resolved = host
        .dispatch(
            "media.resolve",
            json!({
                "videoId": "BV1S7HIRES",
                "partId": "770011",
                "quality": 120
            }),
        )
        .await
        .unwrap();
    assert_eq!(resolved["selection"]["videoQuality"], 120);
    assert_eq!(resolved["selection"]["audioQuality"], 30251);
    assert_eq!(
        resolved["selection"]["audioQualities"],
        json!([30216, 30232, 30280, 30251])
    );
    let info = &resolved["streamInfo"];
    assert_eq!(info["videoQuality"], 120);
    assert_eq!(info["videoCodec"], "hev1.1.6.L150");
    assert_eq!(info["videoCodecLabel"], "H.265 (HEVC)");
    assert_eq!(info["videoWidth"], 3840);
    assert_eq!(info["videoHeight"], 2160);
    assert_eq!(info["fps"], 59.94);
    assert_eq!(info["videoBitrateKbps"], 12_400);
    assert_eq!(info["audioQuality"], 30251);
    assert_eq!(info["audioCodec"], "fLaC");
    assert_eq!(info["audioCodecLabel"], "Hi-Res FLAC");
    assert_eq!(info["audioBitrateKbps"], 1_620);

    // 2. allowFlac=false excludes 30251 upfront and cleanly falls back to 30280 AAC-LC
    let fallback = host
        .dispatch(
            "media.resolve",
            json!({
                "videoId": "BV1S7HIRES",
                "partId": "770011",
                "quality": 80,
                "audioQuality": 30251,
                "allowFlac": false
            }),
        )
        .await
        .unwrap();
    assert_eq!(fallback["selection"]["videoQuality"], 80);
    assert_eq!(fallback["selection"]["audioQuality"], 30280);
    assert_eq!(
        fallback["selection"]["audioQualities"],
        json!([30216, 30232, 30280])
    );
    assert_eq!(fallback["streamInfo"]["videoCodecLabel"], "H.264 (AVC)");
    assert_eq!(fallback["streamInfo"]["audioCodecLabel"], "AAC-LC");
    assert_eq!(fallback["streamInfo"]["audioBitrateKbps"], 192);
}

#[tokio::test]
async fn sprint7_settings_quality_prefs_and_law5_queue_persistence_with_autoclear() {
    let origin = spawn_mock_bilibili().await;
    let temp = tempfile::tempdir().unwrap();
    let host = make_host_with_origin(temp.path(), origin.clone()).await;

    // 1. Fresh defaults follow Law 5 strictly
    let boot = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(boot["settings"]["preferredVideoQuality"], "auto");
    assert_eq!(boot["settings"]["preferredVideoQualityWifi"], "highest");
    assert_eq!(boot["settings"]["preferredVideoQualityCellular"], "720p");
    assert_eq!(boot["settings"]["preferredAudioQuality"], "auto");
    assert_eq!(boot["settings"]["enablePlayQueue"], false);
    assert_eq!(boot["settings"]["restoreQueueOnLaunch"], false);

    // 2. Invalid preference strings are ignored; valid ones persist
    let invalid_update = host
        .dispatch(
            "settings.update",
            json!({
                "preferredVideoQuality": "8k-bogus",
                "preferredVideoQualityWifi": "8k-bogus",
                "preferredVideoQualityCellular": "16k-bogus",
                "preferredAudioQuality": "dolby-atmos"
            }),
        )
        .await
        .unwrap();
    assert_eq!(invalid_update["preferredVideoQuality"], "auto");
    assert_eq!(invalid_update["preferredVideoQualityWifi"], "highest");
    assert_eq!(invalid_update["preferredVideoQualityCellular"], "720p");
    assert_eq!(invalid_update["preferredAudioQuality"], "auto");

    // 3. Law 5 zero-persistence invariant: while enablePlayQueue / restoreQueueOnLaunch are OFF, queue.save writes NOTHING!
    let refused_restore_without_queue = host
        .dispatch("settings.update", json!({ "restoreQueueOnLaunch": true }))
        .await
        .unwrap();
    assert_eq!(refused_restore_without_queue["enablePlayQueue"], false);
    assert_eq!(refused_restore_without_queue["restoreQueueOnLaunch"], false);

    let refused = host
        .dispatch(
            "queue.save",
            json!({
                "items": [{
                    "videoId": "BV1S7HIRES",
                    "partId": "770011",
                    "title": "不应落盘",
                    "authorName": "UP",
                    "durationMs": 200_000
                }],
                "currentIndex": 0,
                "playMode": "order"
            }),
        )
        .await
        .unwrap();
    assert_eq!(refused["savedCount"], 0);
    let raw_off = host
        .dispatch("app.getStoredState", json!({ "key": "saved_queue_v1" }))
        .await
        .unwrap();
    assert!(raw_off["value"].is_null());

    // 4. Enable enablePlayQueue + restoreQueueOnLaunch + set preferred qualities; save 110 items -> capped at 100
    let detail = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1S7HIRES" }))
        .await
        .unwrap();
    let proxied_cover = detail["coverResourceId"].as_str().unwrap().to_owned();
    assert!(proxied_cover.starts_with("http://127.0.0.1:"));

    let enabled = host
        .dispatch(
            "settings.update",
            json!({
                "preferredVideoQuality": "2160p",
                "preferredVideoQualityWifi": "1080p60",
                "preferredVideoQualityCellular": "480p",
                "preferredAudioQuality": "flac",
                "enablePlayQueue": true,
                "restoreQueueOnLaunch": true
            }),
        )
        .await
        .unwrap();
    assert_eq!(enabled["preferredVideoQuality"], "2160p");
    assert_eq!(enabled["preferredVideoQualityWifi"], "1080p60");
    assert_eq!(enabled["preferredVideoQualityCellular"], "480p");
    assert_eq!(enabled["preferredAudioQuality"], "flac");
    assert_eq!(enabled["enablePlayQueue"], true);
    assert_eq!(enabled["restoreQueueOnLaunch"], true);

    let mut queue_items: Vec<Value> = Vec::new();
    for i in 0..110_u64 {
        queue_items.push(json!({
            "videoId": if i == 0 { "BV1S7HIRES".to_owned() } else { format!("BV1S7ITEM{i:03}") },
            "partId": format!("{}", 770011 + i),
            "title": format!("队列曲目 {i}"),
            "authorName": "音乐现场",
            "authorId": "7001",
            "coverId": if i == 0 { proxied_cover.clone() } else { format!("https://i0.hdslb.com/bfs/archive/q{i}.jpg") },
            "durationMs": 240_000
        }));
    }
    let saved = host
        .dispatch(
            "queue.save",
            json!({
                "items": queue_items,
                "currentIndex": 150,
                "playMode": "loop"
            }),
        )
        .await
        .unwrap();
    assert_eq!(saved["savedCount"], 100);

    // 5. Restart host -> settings + 100-item queue restore with fresh proxied covers!
    drop(host);
    let reopened = make_host_with_origin(temp.path(), origin).await;
    let boot2 = reopened
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(boot2["settings"]["preferredVideoQuality"], "2160p");
    assert_eq!(boot2["settings"]["preferredVideoQualityWifi"], "1080p60");
    assert_eq!(boot2["settings"]["preferredVideoQualityCellular"], "480p");
    assert_eq!(boot2["settings"]["preferredAudioQuality"], "flac");
    assert_eq!(boot2["settings"]["enablePlayQueue"], true);
    assert_eq!(boot2["settings"]["restoreQueueOnLaunch"], true);

    let restored = reopened.dispatch("queue.getSaved", json!({})).await.unwrap();
    let restored_items = restored["items"].as_array().unwrap();
    assert_eq!(restored_items.len(), 100);
    assert_eq!(restored["currentIndex"], 99);
    assert_eq!(restored["playMode"], "loop");
    assert!(
        restored_items[0]["coverId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    // 6. Toggling restoreQueueOnLaunch -> false immediately auto-clears saved_queue_v1 from SQLite!
    let disabled = reopened
        .dispatch("settings.update", json!({ "restoreQueueOnLaunch": false }))
        .await
        .unwrap();
    assert_eq!(disabled["restoreQueueOnLaunch"], false);

    let after_clear = reopened
        .dispatch("app.getStoredState", json!({ "key": "saved_queue_v1" }))
        .await
        .unwrap();
    assert!(after_clear["value"].is_null());

    let empty_queue = reopened.dispatch("queue.getSaved", json!({})).await.unwrap();
    assert!(empty_queue["items"].as_array().unwrap().is_empty());
    assert_eq!(empty_queue["currentIndex"], -1);

    // 7. queue.clearSaved returns cleared=false when already empty, cleared=true when present
    let clr_empty = reopened
        .dispatch("queue.clearSaved", json!({}))
        .await
        .unwrap();
    assert_eq!(clr_empty["cleared"], false);

    reopened
        .dispatch("settings.update", json!({ "restoreQueueOnLaunch": true }))
        .await
        .unwrap();
    reopened
        .dispatch(
            "queue.save",
            json!({
                "items": [{ "videoId": "BV1ONE", "partId": "1", "title": "一首", "authorName": "UP" }],
                "currentIndex": 0,
                "playMode": "single"
            }),
        )
        .await
        .unwrap();
    let clr_present = reopened
        .dispatch("queue.clearSaved", json!({}))
        .await
        .unwrap();
    assert_eq!(clr_present["cleared"], true);

    // 8. Disabling enablePlayQueue clears restoreQueueOnLaunch and purges saved queue
    reopened
        .dispatch(
            "queue.save",
            json!({
                "items": [{ "videoId": "BV1TWO", "partId": "2", "title": "第二首", "authorName": "UP" }],
                "currentIndex": 0,
                "playMode": "order"
            }),
        )
        .await
        .unwrap();
    let queue_off = reopened
        .dispatch("settings.update", json!({ "enablePlayQueue": false }))
        .await
        .unwrap();
    assert_eq!(queue_off["enablePlayQueue"], false);
    assert_eq!(queue_off["restoreQueueOnLaunch"], false);
    let purged = reopened.dispatch("queue.getSaved", json!({})).await.unwrap();
    assert!(purged["items"].as_array().unwrap().is_empty());
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn wifi_and_cellular_default_video_quality_resolution() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "android".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // Unmetered Wi-Fi defaults to highest (capped at 4K = 120)
    host.sync_network_conditions(true);
    let wifi = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1FIXTURE001", "partId": "1000" }),
        )
        .await
        .unwrap();
    assert_eq!(wifi["selection"]["videoQuality"], 120);

    // Metered Wi-Fi / cellular defaults to 720P (64)
    host.sync_network_conditions(false);
    let cellular = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1FIXTURE001", "partId": "1000" }),
        )
        .await
        .unwrap();
    assert_eq!(cellular["selection"]["videoQuality"], 64);

    // Explicit manual quality overrides network default
    let manual = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1FIXTURE001", "partId": "1000", "quality": 116 }),
        )
        .await
        .unwrap();
    assert_eq!(manual["selection"]["videoQuality"], 116);

    // Custom Wi-Fi / cellular preferences take effect immediately
    host.dispatch(
        "settings.update",
        json!({
            "preferredVideoQualityWifi": "1080p",
            "preferredVideoQualityCellular": "480p",
        }),
    )
    .await
    .unwrap();
    let cellular_480 = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1FIXTURE001", "partId": "1000" }),
        )
        .await
        .unwrap();
    assert_eq!(cellular_480["selection"]["videoQuality"], 32);

    host.sync_network_conditions(true);
    let wifi_1080 = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1FIXTURE001", "partId": "1000" }),
        )
        .await
        .unwrap();
    assert_eq!(wifi_1080["selection"]["videoQuality"], 80);
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint7_fixture_source_media_resolve_emits_stream_info_and_respects_allow_flac() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let with_flac = host
        .dispatch(
            "media.resolve",
            json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "quality": 120
            }),
        )
        .await
        .unwrap();
    assert_eq!(with_flac["selection"]["audioQuality"], 30251);
    assert_eq!(
        with_flac["selection"]["audioQualities"],
        json!([30216, 30232, 30280, 30251])
    );
    assert_eq!(with_flac["streamInfo"]["audioCodecLabel"], "Hi-Res FLAC");
    assert_eq!(with_flac["streamInfo"]["videoWidth"], 3840);

    let without_flac = host
        .dispatch(
            "media.resolve",
            json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "quality": 80,
                "allowFlac": false
            }),
        )
        .await
        .unwrap();
    assert_eq!(without_flac["selection"]["audioQuality"], 30280);
    assert_eq!(
        without_flac["selection"]["audioQualities"],
        json!([30216, 30232, 30280])
    );
    assert_eq!(without_flac["streamInfo"]["audioCodecLabel"], "AAC-LC");
}
