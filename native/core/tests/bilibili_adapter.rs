use miaobb_native_core::infrastructure::bilibili::{BilibiliClient, LoginPollState, WbiSigner};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn wbi_signature_is_stable_and_filters_forbidden_characters() {
    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );
    let signed = signer.sign_at(
        &[("keyword", "hello!'()*world"), ("page", "1")],
        1_700_000_000,
    );

    assert!(signed.contains("keyword=helloworld"));
    assert!(signed.contains("page=1"));
    assert!(signed.contains("wts=1700000000"));
    assert_eq!(signed.split("w_rid=").nth(1).unwrap().len(), 32);
}

#[tokio::test]
async fn starts_and_polls_the_official_qr_login_flow() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/passport-login/web/qrcode/generate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "url": "https://passport.bilibili.com/qr", "qrcode_key": "qr-key" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/passport-login/web/qrcode/poll"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "code": 86101, "message": "未扫码" }
        })))
        .mount(&server)
        .await;
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let qr = client.start_qr_login().await.unwrap();
    assert_eq!(qr.key, "qr-key");
    assert_eq!(
        client.poll_qr_login(&qr.key).await.unwrap(),
        LoginPollState::Waiting
    );
}

#[tokio::test]
async fn maps_search_results_to_native_domain_models() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "result": [
                    {
                        "bvid": "BV1TEST",
                        "title": "<em class=\"keyword\">晴天</em> Live",
                        "author": "音乐现场",
                        "duration": "04:05",
                        "play": 1200,
                        "pic": "//i0.hdslb.com/test.jpg"
                    },
                    {
                        "bvid": "",
                        "title": "搜索推广位",
                        "author": "",
                        "duration": "",
                        "play": 0,
                        "pic": "http://i0.hdslb.com/promotion.jpg"
                    }
                ]
            }
        })))
        .mount(&server)
        .await;
    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );

    let page = client.search_videos("晴天", 1, &signer).await.unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].title, "晴天 Live");
    assert_eq!(page.items[0].duration_ms, 245_000);
    assert_eq!(page.items[0].cover_url, "https://i0.hdslb.com/test.jpg");
}

#[tokio::test]
async fn resolves_wbi_keys_video_parts_and_dash_streams() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "wbi_img": {
                "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
            }}
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1TEST", "title": "晴天", "desc": "现场",
                "pic": "https://i0.hdslb.com/cover.jpg", "duration": 245,
                "stat": { "view": 99 }, "owner": { "name": "音乐现场" },
                "pages": [{ "cid": 123, "page": 1, "part": "完整现场版", "duration": 245 }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "dash": {
                "video": [{ "id": 80, "baseUrl": "https://media.test/video.m4s", "backupUrl": [] }],
                "audio": [{ "id": 30280, "baseUrl": "https://media.test/audio.m4s", "backupUrl": [] }]
            }}
        })))
        .mount(&server)
        .await;
    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let signer = client.get_wbi_signer().await.unwrap();
    let detail = client.get_video_detail("BV1TEST", &signer).await.unwrap();
    let streams = client
        .get_play_streams("BV1TEST", detail.parts[0].cid, 80, &signer)
        .await
        .unwrap();

    assert_eq!(detail.parts[0].title, "完整现场版");
    assert_eq!(streams.video[0].quality, 80);
    assert_eq!(streams.audio[0].url, "https://media.test/audio.m4s");
}

#[tokio::test]
async fn restores_identity_and_resolves_a_progressive_player_stream() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "isLogin": true,
                "mid": 42,
                "uname": "本地用户",
                "face": "//i0.hdslb.com/avatar.jpg",
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "quality": 64, "durl": [{ "url": "https://media.test/combined.mp4", "backup_url": [] }] }
        })))
        .mount(&server)
        .await;
    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let user = client.current_user().await.unwrap().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();
    let stream = client
        .get_progressive_stream("BV1TEST", 123, 80, &signer)
        .await
        .unwrap();

    assert_eq!(user.id, "42");
    assert_eq!(user.avatar_url, "https://i0.hdslb.com/avatar.jpg");
    assert_eq!(stream.url, "https://media.test/combined.mp4");
    assert_eq!(stream.quality, 64);
}
