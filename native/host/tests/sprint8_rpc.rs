use std::collections::HashMap;
use std::sync::Arc;

use axum::{Router, extract::Query, routing::get};
use miaobb_native_core::infrastructure::bilibili::BilibiliClient;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::BilibiliSource;
use serde_json::{Value, json};
use tokio::net::TcpListener;

async fn spawn_mock_cloud_fav_server() -> String {
    let app = Router::new().route(
        "/x/v3/fav/resource/list",
        get(|Query(params): Query<HashMap<String, String>>| async move {
            // Sprint 8 invariant: always lock search to media_id (type=0) with order=mtime
            assert_eq!(params.get("type").map(String::as_str), Some("0"));
            assert_eq!(params.get("order").map(String::as_str), Some("mtime"));
            assert_eq!(params.get("platform").map(String::as_str), Some("web"));

            let media_id: u64 = params
                .get("media_id")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let pn: usize = params
                .get("pn")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1)
                .max(1);
            let ps: usize = params
                .get("ps")
                .and_then(|s| s.parse().ok())
                .unwrap_or(20)
                .clamp(1, 20);
            let keyword = params.get("keyword").map(|s| s.to_lowercase());
            // Whitespace-only or empty keyword must never be sent
            if let Some(kw) = params.get("keyword") {
                assert!(!kw.trim().is_empty(), "empty keyword must be omitted");
            }

            let catalog: Vec<(u64, &str, &str, &str)> = vec![
                (1001, "BV1S8A01", "晴天 Live · 现场版", "音乐现场"),
                (1002, "BV1S8A02", "Midnight Acoustic Session", "城市留声机"),
                (1003, "BV1S8A03", "夜曲 · 乐队现场", "BlueNote Studio"),
                (1004, "BV1S8A04", "晴天 Unplugged Piano", "BlueNote Studio"),
                (1005, "BV1S8A05", "一路向北 · Live", "音乐现场"),
            ];
            let total_folder_count = catalog.len();
            let filtered: Vec<_> = catalog
                .into_iter()
                .filter(|(_, _, title, creator)| match keyword.as_deref() {
                    Some(needle) => {
                        title.to_lowercase().contains(needle)
                            || creator.to_lowercase().contains(needle)
                    }
                    None => true,
                })
                .collect();
            let start = (pn - 1) * ps;
            let page_slice: Vec<Value> = filtered
                .iter()
                .skip(start)
                .take(ps)
                .map(|(aid, bvid, title, creator)| {
                    json!({
                        "id": aid,
                        "bvid": bvid,
                        "title": title,
                        "cover": "https://i0.hdslb.com/bfs/archive/s8.jpg",
                        "duration": 220,
                        "attr": 0,
                        "fav_time": 1_710_000_000_u64,
                        "upper": { "mid": 7001, "name": creator, "face": "https://i0.hdslb.com/bfs/face/s8.jpg" },
                        "cnt_info": { "play": 55_000, "danmaku": 210 }
                    })
                })
                .collect();
            let has_more = pn * ps < filtered.len() && !page_slice.is_empty();
            let medias_value = if page_slice.is_empty() {
                Value::Null
            } else {
                Value::Array(page_slice)
            };

            axum::Json(json!({
                "code": 0,
                "data": {
                    "has_more": has_more,
                    "info": {
                        "id": media_id,
                        "title": "默认收藏夹",
                        "cover": "https://i0.hdslb.com/bfs/archive/s8.jpg",
                        "media_count": total_folder_count
                    },
                    "medias": medias_value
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

#[tokio::test]
async fn sprint8_cloud_favorites_resources_keyword_search_pagination_and_validation() {
    let origin = spawn_mock_cloud_fav_server().await;
    let temp = tempfile::tempdir().unwrap();
    let store = SqliteUserDataStore::open(&temp.path().join("user-data.sqlite3")).unwrap();
    let client =
        BilibiliClient::for_test_with_session(origin, Some("SESSDATA=ok; bili_jct=csrf8")).unwrap();
    let source = Arc::new(BilibiliSource::with_client(client).unwrap());
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            source_mode: None,
        },
        store,
        source,
    )
    .await
    .unwrap();

    // 1. Case-insensitive title search via alias `fav.cloud.resources`
    let title_hits = host
        .dispatch(
            "fav.cloud.resources",
            json!({
                "folderId": 3_709_891_227_u64,
                "page": 1,
                "pageSize": 20,
                "keyword": "LIVE"
            }),
        )
        .await
        .unwrap();
    assert_eq!(title_hits["mediaCount"], 5);
    let items = title_hits["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["bvid"], "BV1S8A01");
    assert_eq!(items[1]["bvid"], "BV1S8A05");
    assert_eq!(title_hits["hasMore"], false);

    // 2. Case-insensitive creator search with pagination (`page=1` vs `page=2`)
    let creator_p1 = host
        .dispatch(
            "cloudFavorites.resources",
            json!({
                "folderId": 3_709_891_227_u64,
                "page": 1,
                "pageSize": 1,
                "keyword": "bluenote"
            }),
        )
        .await
        .unwrap();
    assert_eq!(creator_p1["items"].as_array().unwrap().len(), 1);
    assert_eq!(creator_p1["items"][0]["bvid"], "BV1S8A03");
    assert_eq!(creator_p1["hasMore"], true);

    let creator_p2 = host
        .dispatch(
            "cloudFavorites.resources",
            json!({
                "folderId": 3_709_891_227_u64,
                "page": 2,
                "pageSize": 1,
                "keyword": "bluenote"
            }),
        )
        .await
        .unwrap();
    assert_eq!(creator_p2["items"].as_array().unwrap().len(), 1);
    assert_eq!(creator_p2["items"][0]["bvid"], "BV1S8A04");
    assert_eq!(creator_p2["hasMore"], false);

    // 3. Zero-hit search returns empty list with medias: null safely handled & total mediaCount preserved
    let zero_hit = host
        .dispatch(
            "fav.cloud.resources",
            json!({
                "folderId": 3_709_891_227_u64,
                "page": 1,
                "pageSize": 20,
                "keyword": "不存在的视频关键词"
            }),
        )
        .await
        .unwrap();
    assert!(zero_hit["items"].as_array().unwrap().is_empty());
    assert_eq!(zero_hit["hasMore"], false);
    assert_eq!(zero_hit["mediaCount"], 5);

    // 4. Whitespace-only keyword omits `keyword` param cleanly (enforced in mock server assert)
    let all_p1 = host
        .dispatch(
            "fav.cloud.resources",
            json!({
                "folderId": 3_709_891_227_u64,
                "page": 1,
                "pageSize": 3,
                "keyword": "   "
            }),
        )
        .await
        .unwrap();
    assert_eq!(all_p1["items"].as_array().unwrap().len(), 3);
    assert_eq!(all_p1["hasMore"], true);

    // 5. Invalid folderId (0 / missing) returns INVALID_REQUEST envelope
    let invalid_req = json!({
        "requestId": "req-invalid-folder",
        "method": "fav.cloud.resources",
        "payloadJson": json!({ "folderId": 0, "page": 1 }).to_string(),
        "protocolVersion": 1
    })
    .to_string();
    let invalid_resp: Value =
        serde_json::from_str(&host.handle_envelope_json(&invalid_req).await).unwrap();
    assert_eq!(invalid_resp["error"]["code"], "INVALID_REQUEST");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint8_fixture_cloud_favorites_has_15_items_and_case_insensitive_search() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // 1. Default cloud folder reports >= 15 items (15); secondary folder stays small (2 < 12)
    let folders_resp = host
        .dispatch("fav.cloud.folders", json!({}))
        .await
        .unwrap();
    let folders = folders_resp["folders"].as_array().unwrap();
    assert_eq!(folders[0]["id"], 3_709_891_227_u64);
    assert_eq!(folders[0]["mediaCount"], 15);
    assert_eq!(folders[1]["id"], 3_709_891_228_u64);
    assert_eq!(folders[1]["mediaCount"], 2);

    // 2. Full folder pagination: 10 on page 1 (hasMore=true), 5 on page 2 (hasMore=false)
    let p1 = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 1, "pageSize": 10 }),
        )
        .await
        .unwrap();
    assert_eq!(p1["items"].as_array().unwrap().len(), 10);
    assert_eq!(p1["hasMore"], true);
    assert_eq!(p1["mediaCount"], 15);

    let p2 = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 2, "pageSize": 10 }),
        )
        .await
        .unwrap();
    assert_eq!(p2["items"].as_array().unwrap().len(), 5);
    assert_eq!(p2["hasMore"], false);
    assert_eq!(p2["mediaCount"], 15);

    // 3. Case-insensitive title search ("midnight") & creator search ("bluenote")
    let by_title = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 1, "pageSize": 10, "keyword": "MIDNIGHT" }),
        )
        .await
        .unwrap();
    assert_eq!(by_title["items"].as_array().unwrap().len(), 1);
    assert_eq!(by_title["items"][0]["bvid"], "BV1FIXTURE013");
    assert_eq!(by_title["mediaCount"], 15);
    assert_eq!(by_title["hasMore"], false);

    let by_creator = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 1, "pageSize": 10, "keyword": "bluenote" }),
        )
        .await
        .unwrap();
    assert_eq!(by_creator["items"].as_array().unwrap().len(), 1);
    assert_eq!(by_creator["items"][0]["bvid"], "BV1FIXTURE014");
    assert_eq!(by_creator["mediaCount"], 15);

    // 4. Case-insensitive multi-page search ("live" matches 4 "一路向北 · Live" items -> pageSize 2 slices 2+2)
    let live_p1 = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 1, "pageSize": 2, "keyword": "live" }),
        )
        .await
        .unwrap();
    assert_eq!(live_p1["items"].as_array().unwrap().len(), 2);
    assert_eq!(live_p1["hasMore"], true);
    assert_eq!(live_p1["mediaCount"], 15);

    let live_p2 = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 2, "pageSize": 2, "keyword": "live" }),
        )
        .await
        .unwrap();
    assert_eq!(live_p2["items"].as_array().unwrap().len(), 2);
    assert_eq!(live_p2["hasMore"], false);
    assert_eq!(live_p2["mediaCount"], 15);

    // 5. Zero-hit search returns empty list without shrinking folder total mediaCount
    let empty = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 1, "pageSize": 20, "keyword": "NO_SUCH_TRACK_999" }),
        )
        .await
        .unwrap();
    assert!(empty["items"].as_array().unwrap().is_empty());
    assert_eq!(empty["hasMore"], false);
    assert_eq!(empty["mediaCount"], 15);
}
