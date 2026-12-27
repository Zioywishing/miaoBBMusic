#![cfg(feature = "test-fixtures")]

use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::{HostConfig, NativeHost, fixture};
use reqwest::{Client, StatusCode, Url};
use serde_json::json;
use std::{collections::HashSet, fs, path::Path, sync::Arc, time::Duration};

// Container header for deterministic HTTP byte tests only. The Android fixture
// APK supplies the actual synthetic H.264/AAC clip, which is not a test dependency.
const HEADER: &[u8] = b"\0\0\0\x14ftypisom\0\0\x02\0isom";

async fn host(dir: &Path, platform: &str, mode: Option<&str>) -> Arc<NativeHost> {
    let config = HostConfig {
        platform: platform.into(),
        source_mode: mode.map(str::to_owned),
        data_dir: dir.to_owned(),
    };
    let store = SqliteUserDataStore::open(&dir.join("user-data-fixtures.sqlite3")).unwrap();
    NativeHost::with_parts(config, store, fixture::source_at(dir))
        .await
        .unwrap()
}

#[tokio::test]
async fn android_fixture_serves_independent_local_lines_and_releases_groups() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("fixture-media.mp4"), HEADER).unwrap();
    let host = host(dir.path(), "android", Some("fixture")).await;
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let mut urls = HashSet::new();
    let mut ids = HashSet::new();
    for (room, count) in [(21_452_505, 3), (7_734_200, 6)] {
        let play = host
            .dispatch("live.playInfo", json!({"roomId":room,"qn":400}))
            .await
            .unwrap();
        assert_eq!(play["roomId"], room);
        assert_eq!(play["currentQn"], 400);
        assert_eq!(play["fixture"], true);
        assert_eq!(play["streamKind"], "mp4");
        assert!(!play.to_string().contains("fixture-media.mp4"));
        let lines = play["lines"].as_array().unwrap();
        assert_eq!(lines.len(), count);
        assert_eq!(play["sourceId"], lines[0]["sourceId"]);
        assert_eq!(play["streamUrl"], lines[0]["streamUrl"]);
        for (i, line) in lines.iter().enumerate() {
            assert_eq!(line["index"], i);
            assert_eq!(line["streamKind"], "mp4");
            assert_eq!(line["codec"], "avc");
            assert!(ids.insert(line["sourceId"].as_str().unwrap().to_owned()));
            let url = Url::parse(line["streamUrl"].as_str().unwrap()).unwrap();
            assert_eq!(url.scheme(), "http");
            assert_eq!(url.host_str(), Some("127.0.0.1"));
            assert!(url.path().starts_with("/media/"));
            assert!(urls.insert(url.clone()));
            let part = http
                .get(url)
                .header("Range", "bytes=4-7")
                .send()
                .await
                .unwrap();
            assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(part.headers()["content-type"], "video/mp4");
            assert_eq!(part.headers()["content-range"], "bytes 4-7/20");
            assert_eq!(part.bytes().await.unwrap().as_ref(), b"ftyp");
        }
        let child = json!({"sourceId":lines[1]["sourceId"]});
        let group = json!({"sourceId":play["sourceId"]});
        let release = |payload| host.dispatch("live.releasePlay", payload);
        assert_eq!(release(child).await.unwrap()["releasedCount"], 1);
        let main = http
            .get(play["streamUrl"].as_str().unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(main.bytes().await.unwrap().as_ref(), HEADER);
        assert_eq!(
            release(group.clone()).await.unwrap()["releasedCount"],
            count - 1
        );
        assert_eq!(release(group).await.unwrap()["releasedCount"], 0);
        for line in lines {
            let response = http
                .get(line["streamUrl"].as_str().unwrap())
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }
}

#[tokio::test]
async fn android_live_pages_label_the_sample_without_remote_image_leases() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path(), "android", Some("fixture")).await;
    for method in ["live.popular", "live.followed"] {
        let listing = host.dispatch(method, json!({})).await.unwrap();
        let rooms = listing["items"].as_array().unwrap();
        assert!(!rooms.is_empty());
        for room in rooms {
            let detail = host
                .dispatch("live.roomDetail", json!({"roomId":room["roomId"]}))
                .await
                .unwrap();
            for item in [room, &detail] {
                assert!(item["title"].as_str().unwrap().starts_with("【本地样片】"));
                assert_eq!(item["liveStatus"], 1);
                assert_eq!(item["coverResourceId"], "");
                assert_eq!(item["avatarResourceId"], "");
            }
            assert!(detail["keyframeUrl"].is_null() && detail["liveStartTs"].is_null());
        }
    }
}

#[tokio::test]
async fn bad_clip_or_room_never_falls_back_to_remote_media() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture-media.mp4");
    let host = host(dir.path(), "android", Some("fixture")).await;
    fs::write(&path, HEADER).unwrap();
    assert!(
        host.dispatch("live.playInfo", json!({"roomId":0}))
            .await
            .is_err()
    );
    for bad in [b"".as_slice(), b"#EXTM3U\ninvalid"] {
        fs::write(&path, bad).unwrap();
        assert!(
            host.dispatch("live.playInfo", json!({"roomId":1}))
                .await
                .is_err()
        );
    }
    #[cfg(unix)]
    {
        fs::remove_file(&path).unwrap();
        fs::write(dir.path().join("other.mp4"), HEADER).unwrap();
        std::os::unix::fs::symlink("other.mp4", &path).unwrap();
        assert!(
            host.dispatch("live.playInfo", json!({"roomId":1}))
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn local_clip_requires_both_android_and_fixture_mode() {
    // Only inspect registrations from the synthetic adapter. No upstream GET.
    for (platform, mode) in [("desktop", Some("fixture")), ("android", None)] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("fixture-media.mp4"), HEADER).unwrap();
        let host = host(dir.path(), platform, mode).await;
        let play = host
            .dispatch("live.playInfo", json!({"roomId":7_734_200}))
            .await
            .unwrap();
        assert_eq!(play["streamKind"], "hls-fmp4");
        assert_eq!(play["lines"][4]["streamKind"], "hls-ts");
        assert_eq!(play["lines"][5]["codec"], "hevc");
        let released = host
            .dispatch("live.releasePlay", json!({"sourceId":play["sourceId"]}))
            .await
            .unwrap();
        assert_eq!(released["releasedCount"], 6);
    }
}
