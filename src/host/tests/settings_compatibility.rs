//! B15. Exercise the public write path, actual SQLite records and a fresh
//! host instance. Each key gets a separate database and a loopback-only source.
use std::sync::Arc;

use axum::{Router, routing::get};
use miaobb_native_core::infrastructure::{
    bilibili::BilibiliClient, storage::sqlite::SqliteUserDataStore,
};
use miaobb_native_host::{BilibiliSource, HostConfig, NativeHost};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::net::TcpListener;

struct Sandbox {
    dir: TempDir,
    origin: String,
}

impl Sandbox {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new().route(
            "/x/web-interface/nav",
            get(|| async { axum::Json(json!({"code":0,"data":{"isLogin":false}})) }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            dir: tempfile::tempdir().unwrap(),
            origin,
        }
    }

    fn store(&self) -> SqliteUserDataStore {
        SqliteUserDataStore::open(&self.dir.path().join("user-data.sqlite3")).unwrap()
    }

    async fn open(&self) -> Arc<NativeHost> {
        let client = BilibiliClient::for_test(self.origin.clone()).unwrap();
        NativeHost::with_parts(
            HostConfig {
                data_dir: self.dir.path().to_owned(),
                platform: "desktop".into(),
                source_mode: None,
            },
            self.store(),
            Arc::new(BilibiliSource::with_client(client).unwrap()),
        )
        .await
        .unwrap()
    }

    async fn restart(&self, host: Arc<NativeHost>, expected: &Value) -> Arc<NativeHost> {
        drop(host);
        let reopened = self.open().await;
        assert_eq!(&snapshot(&reopened).await, expected);
        reopened
    }
}

async fn snapshot(host: &NativeHost) -> Value {
    host.dispatch("app.getCoreSnapshot", json!({}))
        .await
        .unwrap()["settings"]
        .take()
}
async fn write(host: &NativeHost, patch: Value) -> Value {
    host.dispatch("settings.update", patch).await.unwrap()
}

// A null expectation denotes an absent DTO property. Check presence explicitly
// since serde_json's indexing also returns null for a missing property.
fn check(dto: &Value, key: &str, expected: &Value) {
    assert_eq!(
        dto.get(key),
        (!expected.is_null()).then_some(expected),
        "{key}"
    );
}

async fn exercise(key: &str, default: Value, valid: Value, invalid: Value) {
    let db = Sandbox::new().await;
    let host = db.open().await;
    check(&snapshot(&host).await, key, &default);
    if key == "restoreQueueOnLaunch" {
        write(&host, json!({"enablePlayQueue":true})).await;
    }
    let saved = write(&host, json!({(key):valid})).await;
    check(&saved, key, &valid);
    let host = db.restart(host, &saved).await;

    // An omitted field must survive an unrelated update.
    let omitted = write(&host, json!({"unknownClientSetting":true})).await;
    assert_eq!(omitted, saved);
    let changed = write(&host, json!({(key):invalid})).await;
    // These three fields were opaque in beta. The host only links recognised
    // theme strings to followSystem. Do not silently tighten storage on upgrade.
    if matches!(key, "themeMode" | "playMode" | "subtitlePreferredLan") {
        check(&changed, key, &invalid);
    } else {
        assert_eq!(changed, saved, "invalid {key}");
    }
    let host = db.restart(host, &changed).await;
    let cleared = write(&host, json!({(key):null})).await;
    let basic = matches!(key, "resumePlayback" | "followSystem");
    check(&cleared, key, if basic { &valid } else { &default });
    drop(db.restart(host, &cleared).await);
    let persisted = db.store().load_settings().unwrap();
    assert!(!persisted.extra.contains_key("unknownClientSetting"));
    match key {
        "resumePlayback" => assert!(!persisted.resume_playback),
        "followSystem" => assert!(persisted.follow_system),
        _ => assert!(!persisted.extra.contains_key(key), "stored null {key}"),
    }
}

macro_rules! setting {
    ($test:ident, $key:literal, $default:expr, $valid:expr, $invalid:expr) => {
        #[tokio::test]
        async fn $test() {
            exercise($key, json!($default), json!($valid), json!($invalid)).await;
        }
    };
    ($test:ident, $key:literal, $default:literal) => {
        setting!($test, $key, $default, !$default, "false");
    };
}

setting!(resume_playback, "resumePlayback", true);
setting!(follow_system, "followSystem", false);
setting!(theme_mode, "themeMode", Value::Null, "dark", "unknown");
setting!(auto_next, "autoNext", Value::Null, true, 1);
setting!(play_mode, "playMode", Value::Null, "loop", false);
setting!(
    danmaku,
    "danmaku",
    Value::Null,
    json!({"enabled":true,"opacity":0.75,"preventOverlap":true}),
    "invalid"
);
setting!(subtitle_enabled, "subtitleEnabled", Value::Null, true, 1);
setting!(
    subtitle_preferred_lan,
    "subtitlePreferredLan",
    Value::Null,
    "zh-CN",
    123
);
setting!(
    last_feed_category,
    "lastFeedCategory",
    Value::Null,
    "rank_music",
    "unknown"
);
setting!(
    mobile_nav_position,
    "mobileNavPosition",
    "auto",
    "top",
    "left"
);
setting!(
    glass_mode,
    "glassMode",
    if cfg!(target_os = "android") {
        "liquid"
    } else {
        "auto"
    },
    "liquidPerformance",
    "unknown"
);
setting!(
    preferred_video_quality,
    "preferredVideoQuality",
    "auto",
    "2160p",
    "8k"
);
setting!(
    preferred_video_quality_wifi,
    "preferredVideoQualityWifi",
    "highest",
    "1080p+",
    "auto"
);
setting!(
    preferred_video_quality_cellular,
    "preferredVideoQualityCellular",
    "720p",
    "480p",
    "auto"
);
setting!(
    preferred_audio_quality,
    "preferredAudioQuality",
    "auto",
    "flac",
    "unknown"
);
setting!(
    preferred_live_quality,
    "preferredLiveQuality",
    0,
    20000,
    "400"
);
setting!(enable_play_queue, "enablePlayQueue", false);
setting!(restore_queue_on_launch, "restoreQueueOnLaunch", false);
setting!(show_home_categories, "showHomeCategories", false);
setting!(show_search_discovery, "showSearchDiscovery", false);
setting!(show_search_history, "showSearchHistory", true);
setting!(show_danmaku, "showDanmaku", false);
setting!(show_subtitles, "showSubtitles", false);
setting!(auto_play_next, "autoPlayNext", false);
setting!(enable_mini_player, "enableMiniPlayer", true);
setting!(show_comments, "showComments", true);
setting!(show_related, "showRelated", true);
setting!(show_comment_badges, "showCommentBadges", false);
setting!(show_resume_prompt, "showResumePrompt", false);
setting!(show_following_nav, "showFollowingNav", false);
setting!(show_ranking_nav, "showRankingNav", false);
setting!(show_video_chapters, "showVideoChapters", false);
setting!(show_messages_nav, "showMessagesNav", false);
setting!(show_live_nav, "showLiveNav", false);
setting!(show_downloads_nav, "showDownloadsNav", false);
setting!(sync_cloud_history, "syncCloudHistory", true);
setting!(enable_player_gestures, "enablePlayerGestures", true);
setting!(auto_rotate_fullscreen, "autoRotateFullscreen", true);

#[tokio::test]
async fn legacy_values_and_unknown_extensions_survive_current_writes() {
    let db = Sandbox::new().await;
    let unknown = json!({"version":u64::MAX,"opaque":[null,true,{"nested":"value"}]});
    {
        let store = db.store();
        let mut record = store.load_settings().unwrap();
        for (key, value) in [
            ("autoNext", json!(true)),
            ("subtitleEnabled", json!(true)),
            ("showSearchDiscovery", json!(false)),
            ("preferredVideoQuality", json!("2160p")),
            ("unknownLegacyBlob", unknown.clone()),
        ] {
            record.extra.insert(key.into(), value);
        }
        store.save_settings(&record).unwrap();
    }
    let host = db.open().await;
    let old = snapshot(&host).await;
    assert_eq!(old["autoPlayNext"], true);
    assert_eq!(old["showSubtitles"], true);
    assert_eq!(old["showSearchHistory"], false);
    assert_eq!(old["preferredVideoQualityWifi"], "highest");
    assert_eq!(old["preferredVideoQualityCellular"], "720p");
    assert!(old.get("unknownLegacyBlob").is_none());
    let changed = write(
        &host,
        json!({"showSearchDiscovery":true,"preferredVideoQuality":"1080p60"}),
    )
    .await;
    assert_eq!(changed["showSearchHistory"], false);
    assert_eq!(changed["showSearchDiscovery"], true);
    assert_eq!(changed["preferredVideoQualityWifi"], "1080p60");
    let host = db.restart(host, &changed).await;
    let restored = write(
        &host,
        json!({"showSearchHistory":null,"preferredVideoQualityWifi":"2160p",
        "preferredVideoQualityCellular":"2160p"}),
    )
    .await;
    assert_eq!(restored["showSearchHistory"], true);
    assert_eq!(restored["preferredVideoQualityWifi"], "highest");
    assert_eq!(restored["preferredVideoQualityCellular"], "highest");
    drop(db.restart(host, &restored).await);
    let raw = db.store().load_settings().unwrap();
    assert_eq!(raw.extra["unknownLegacyBlob"], unknown);
    assert_eq!(raw.extra["preferredVideoQualityWifi"], "highest");
    assert_eq!(raw.extra["preferredVideoQualityCellular"], "highest");
}

#[tokio::test]
async fn canonical_aliases_win_conflicts_and_both_directions_reset() {
    let db = Sandbox::new().await;
    let mut host = db.open().await;
    for (key, legacy) in [
        ("autoPlayNext", "autoNext"),
        ("showSubtitles", "subtitleEnabled"),
    ] {
        for (source, target) in [(legacy, key), (key, legacy)] {
            let on = write(&host, json!({(source):true})).await;
            assert_eq!(on[target], true);
            let off = write(&host, json!({(legacy):true,(key):false})).await;
            assert_eq!(off[key], false);
            assert_eq!(off[legacy], false);
            host = db.restart(host, &off).await;
            let reset = write(&host, json!({(source):null})).await;
            assert_eq!(reset[key], false);
            assert!(reset.get(legacy).is_none());
            host = db.restart(host, &reset).await;
        }
    }
    for mode in ["system", "light", "system", "dark"] {
        let state = write(
            &host,
            json!({"themeMode":mode,"followSystem":mode!="system"}),
        )
        .await;
        assert_eq!(state["followSystem"], mode == "system");
        assert_eq!(state["themeMode"], mode);
        host = db.restart(host, &state).await;
    }
}

#[tokio::test]
async fn nested_track_patches_and_global_gate_are_independent() {
    let db = Sandbox::new().await;
    let host = db.open().await;
    let first=write(&host,json!({"showDanmaku":true,"danmaku":{"enabled":false,"opacity":0.75,"blockTop":true,"extra":42}})).await;
    assert_eq!(first["showDanmaku"], true);
    assert_eq!(
        first["danmaku"],
        json!({"enabled":false,"opacity":0.75,"blockTop":true,"preventOverlap":true})
    );
    let merged = write(
        &host,
        json!({"danmaku":{"speed":20,"area":0.1,"fontSize":5}}),
    )
    .await;
    assert_eq!(
        merged["danmaku"],
        json!({"enabled":false,"opacity":0.75,"blockTop":true,"preventOverlap":true,"speed":1.6,"area":0.25,"fontSize":14.0})
    );
    let host = db.restart(host, &merged).await;
    let on = write(&host, json!({"showDanmaku":true})).await;
    assert_eq!(on["danmaku"]["enabled"], true);
    let off = write(
        &host,
        json!({"showDanmaku":false,"danmaku":{"enabled":true}}),
    )
    .await;
    assert_eq!(off["danmaku"]["enabled"], false);
    assert_eq!(off["danmaku"]["opacity"], 0.75);
    drop(db.restart(host, &off).await);
}

#[tokio::test]
async fn disabling_queue_or_restore_purges_saved_entries_across_restart() {
    let db = Sandbox::new().await;
    let mut host = db.open().await;
    for patch in [
        json!({"enablePlayQueue":false,"restoreQueueOnLaunch":true}),
        json!({"restoreQueueOnLaunch":false}),
        json!({"restoreQueueOnLaunch":null}),
    ] {
        write(
            &host,
            json!({"enablePlayQueue":true,"restoreQueueOnLaunch":true}),
        )
        .await;
        let saved = host
            .dispatch(
                "queue.save",
                json!({
                    "items":[{"videoId":"BV1ONE","partId":"1","title":"测试","authorName":"UP"}],
                    "currentIndex":0,"playMode":"order"
                }),
            )
            .await
            .unwrap();
        assert_eq!(saved["savedCount"], 1);
        let state = write(&host, patch).await;
        assert_eq!(state["restoreQueueOnLaunch"], false);
        host = db.restart(host, &state).await;
        let raw = host
            .dispatch("app.getStoredState", json!({"key":"saved_queue_v1"}))
            .await
            .unwrap();
        assert!(raw["value"].is_null());
        write(
            &host,
            json!({"enablePlayQueue":true,"restoreQueueOnLaunch":true}),
        )
        .await;
        let restored = host.dispatch("queue.getSaved", json!({})).await.unwrap();
        assert_eq!(restored["items"], json!([]));
    }
}
