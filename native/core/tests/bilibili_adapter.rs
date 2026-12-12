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

#[tokio::test]
async fn caches_wbi_signer_across_repeated_requests() {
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
        .expect(1)
        .mount(&server)
        .await;
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let first = client.get_wbi_signer().await.unwrap();
    let second = client.get_wbi_signer().await.unwrap();
    assert_eq!(
        first.sign_at(&[("bvid", "BV1TEST")], 1_700_000_000),
        second.sign_at(&[("bvid", "BV1TEST")], 1_700_000_000)
    );
}

#[tokio::test]
async fn fetches_recommended_popular_region_feeds_and_fallbacks() {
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
        .and(path("/x/web-interface/wbi/index/top/feed/rcmd"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "item": [] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "no_more": false,
                "list": [{
                    "bvid": "BV1POPULAR",
                    "aid": 12345,
                    "title": "热门音乐现场",
                    "pic": "http://i0.hdslb.com/pop.jpg",
                    "duration": 210,
                    "pubdate": 1700000000,
                    "owner": { "mid": 888, "name": "音乐台", "face": "//i0.hdslb.com/up.jpg" },
                    "stat": { "view": 99999, "danmaku": 456 },
                    "rcmd_reason": { "content": "百万播放" }
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/dynamic/region"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "archives": [], "page": { "size": 20, "count": 0 } }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/ranking/v2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [{
                    "bvid": "BV1RANK",
                    "aid": 54321,
                    "title": "音乐区排行第一",
                    "pic": "https://i0.hdslb.com/rank.jpg",
                    "duration": 180,
                    "owner": { "mid": 777, "name": "翻唱达人" },
                    "stat": { "view": 500000, "danmaku": 1200 }
                }]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let rcmd = client.recommended_feed("rcmd", 1, 2).await.unwrap();
    assert_eq!(rcmd.category, "rcmd");
    assert_eq!(rcmd.items.len(), 1);
    assert_eq!(rcmd.items[0].bvid, "BV1POPULAR");
    assert_eq!(rcmd.items[0].aid, Some(12345));
    assert_eq!(rcmd.items[0].author_id.as_deref(), Some("888"));
    assert_eq!(
        rcmd.items[0].author_avatar.as_deref(),
        Some("https://i0.hdslb.com/up.jpg")
    );
    assert_eq!(rcmd.items[0].danmaku_count, Some(456));
    assert_eq!(rcmd.items[0].rcmd_reason.as_deref(), Some("百万播放"));
    assert!(rcmd.has_more);

    let music = client.recommended_feed("music", 1, 1).await.unwrap();
    assert_eq!(music.category, "music");
    assert_eq!(music.items.len(), 1);
    assert_eq!(music.items[0].bvid, "BV1RANK");
}

#[tokio::test]
async fn fetches_related_videos_and_authenticated_video_relation() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/archive/related"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": [{
                "bvid": "BV1REL",
                "aid": 9001,
                "title": "相关推荐视频",
                "pic": "//i0.hdslb.com/rel.jpg",
                "duration": 125,
                "owner": { "mid": 42, "name": "UP主" },
                "stat": { "view": 8888, "danmaku": 99 }
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/archive/has/like"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": 1
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/archive/coins"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "multiply": 2 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v2/fav/video/favoured"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "favoured": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/relation"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "attribute": 6 }
        })))
        .mount(&server)
        .await;

    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    let related = anon.related_videos("BV1TEST").await.unwrap();
    assert_eq!(related.len(), 1);
    assert_eq!(related[0].bvid, "BV1REL");
    let anon_rel = anon.video_relation("BV1TEST", Some("42")).await;
    assert!(!anon_rel.liked && anon_rel.coined == 0 && !anon_rel.favorited && !anon_rel.following);

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=csrf123"))
            .unwrap();
    assert_eq!(authed.csrf_token().as_deref(), Some("csrf123"));
    let rel = authed.video_relation("BV1TEST", Some("42")).await;
    assert!(rel.liked);
    assert_eq!(rel.coined, 2);
    assert!(rel.favorited);
    assert!(rel.following);
}

#[tokio::test]
async fn fetches_comments_replies_and_posts_or_likes_with_csrf() {
    use wiremock::matchers::body_string_contains;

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
        .and(path("/x/v2/reply/wbi/main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": {
                    "all_count": 120,
                    "next": 2,
                    "is_end": false,
                    "pagination_reply": { "next_offset": "cursor-token-2" }
                },
                "upper": { "mid": 999 },
                "top": {
                    "upper": {
                        "rpid": 1000,
                        "root": 0,
                        "parent": 0,
                        "like": 500,
                        "action": 1,
                        "rcount": 2,
                        "ctime": 1700000000,
                        "member": {
                            "mid": "999",
                            "uname": "音乐UP",
                            "avatar": "//i0.hdslb.com/up-face.jpg",
                            "level_info": { "current_level": 6 }
                        },
                        "content": {
                            "message": "置顶评论[doge]",
                            "emote": {
                                "[doge]": { "text": "[doge]", "url": "http://i0.hdslb.com/doge.png" }
                            },
                            "pictures": [{ "img_src": "//i0.hdslb.com/pic1.webp" }]
                        },
                        "reply_control": { "location": "IP属地：上海" },
                        "replies": null
                    }
                },
                "replies": [{
                    "rpid": 1001,
                    "root": 0,
                    "parent": 0,
                    "like": 15,
                    "action": 0,
                    "rcount": 1,
                    "ctime": 1700000050,
                    "member": {
                        "mid": "1234",
                        "uname": "听众A",
                        "avatar": "https://i0.hdslb.com/a.jpg",
                        "level_info": { "current_level": 5 }
                    },
                    "content": {
                        "message": "前奏一响DNA动了",
                        "emote": null,
                        "pictures": null
                    },
                    "replies": [{
                        "rpid": 1002,
                        "root": 1001,
                        "parent": 1001,
                        "like": 3,
                        "action": 0,
                        "rcount": 0,
                        "ctime": 1700000060,
                        "member": {
                            "mid": "999",
                            "uname": "音乐UP",
                            "avatar": "https://i0.hdslb.com/up-face.jpg",
                            "level_info": { "current_level": 6 }
                        },
                        "content": { "message": "谢谢支持！" }
                    }]
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v2/reply/reply"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "page": { "num": 1, "size": 10, "count": 1 },
                "upper": { "mid": 999 },
                "root": {
                    "rpid": 1001,
                    "member": { "mid": "1234", "uname": "听众A", "avatar": "https://i0.hdslb.com/a.jpg" },
                    "content": { "message": "前奏一响DNA动了" }
                },
                "replies": [{
                    "rpid": 1002,
                    "root": 1001,
                    "parent": 1001,
                    "member": { "mid": "999", "uname": "音乐UP", "avatar": "https://i0.hdslb.com/up-face.jpg" },
                    "content": { "message": "谢谢支持！" }
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/reply/add"))
        .and(body_string_contains("csrf=csrf-token-1"))
        .and(body_string_contains("oid=777"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "rpid": 2001,
                "reply": {
                    "rpid": 2001,
                    "root": 0,
                    "parent": 0,
                    "member": { "mid": "555", "uname": "我", "avatar": "https://i0.hdslb.com/me.jpg" },
                    "content": { "message": "太好听了！" }
                }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/reply/action"))
        .and(body_string_contains("csrf=csrf-token-1"))
        .and(body_string_contains("action=1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    let page = anon.comments_main(777, "hot", 0, None).await.unwrap();
    assert_eq!(page.total, 120);
    assert_eq!(page.next_offset.as_deref(), Some("cursor-token-2"));
    let pinned = page.pinned.unwrap();
    assert!(pinned.is_pinned);
    assert!(pinned.is_up);
    assert!(pinned.liked);
    assert_eq!(pinned.emotes.len(), 1);
    assert_eq!(pinned.emotes[0].url, "https://i0.hdslb.com/doge.png");
    assert_eq!(pinned.pictures, vec!["https://i0.hdslb.com/pic1.webp"]);
    assert_eq!(pinned.location.as_deref(), Some("IP属地：上海"));
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].replies_preview.len(), 1);
    assert!(page.items[0].replies_preview[0].is_up);

    let sub = anon.comments_replies(777, 1001, 1, 10).await.unwrap();
    assert_eq!(sub.total, 1);
    assert!(!sub.has_more);
    assert_eq!(sub.items[0].rpid, 1002);

    assert!(anon.post_comment(777, "hi", None, None).await.is_err());
    assert!(anon.like_comment(777, 1001, true).await.is_err());

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("bili_jct=csrf-token-1")).unwrap();
    let posted = authed.post_comment(777, "太好听了！", None, None).await.unwrap();
    assert_eq!(posted.rpid, 2001);
    assert_eq!(posted.message, "太好听了！");
    authed.like_comment(777, 1001, true).await.unwrap();
}

#[tokio::test]
async fn interacts_with_videos_and_creator_relation() {
    use wiremock::matchers::body_string_contains;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/x/web-interface/archive/like"))
        .and(body_string_contains("like=1"))
        .and(body_string_contains("csrf=jct99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/web-interface/coin/add"))
        .and(body_string_contains("multiply=2"))
        .and(body_string_contains("select_like=1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "like": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/web-interface/archive/like/triple"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "like": true, "coin": true, "fav": true, "multiply": 2 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/relation/modify"))
        .and(body_string_contains("fid=888"))
        .and(body_string_contains("act=1"))
        .and(body_string_contains("re_src=11"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;

    let client =
        BilibiliClient::for_test_with_session(server.uri(), Some("bili_jct=jct99")).unwrap();
    let liked = client
        .interact_video("BV1TEST", "like", 1, true, None)
        .await
        .unwrap();
    assert_eq!(liked.liked, Some(true));

    let coined = client
        .interact_video("BV1TEST", "coin", 2, true, None)
        .await
        .unwrap();
    assert_eq!(coined.coined, Some(2));
    assert_eq!(coined.liked, Some(true));

    let triple = client
        .interact_video("BV1TEST", "triple", 2, true, None)
        .await
        .unwrap();
    assert_eq!(triple.liked, Some(true));
    assert_eq!(triple.coined, Some(2));
    assert_eq!(triple.favorited, Some(true));

    let follow = client
        .interact_video("BV1TEST", "follow", 1, false, Some("888"))
        .await
        .unwrap();
    assert_eq!(follow.following, Some(true));
}

#[tokio::test]
async fn fetches_space_profile_and_videos_with_lenient_fields() {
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
        .and(path("/x/web-interface/card"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "card": {
                    "mid": "9988",
                    "name": "深夜留声机",
                    "face": "//i0.hdslb.com/face.jpg",
                    "sign": "音乐现场合集",
                    "fans": 54321,
                    "attention": 12,
                    "level_info": { "current_level": 6 }
                },
                "space": { "l_img": "http://i0.hdslb.com/banner.jpg", "s_img": "" },
                "following": true,
                "archive_count": 48,
                "follower": 54321,
                "like_num": 123456
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/space/wbi/arc/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": {
                    "vlist": [{
                        "bvid": "BV1SPACE1",
                        "aid": 333,
                        "title": "经典不插电",
                        "author": "深夜留声机",
                        "mid": 9988,
                        "pic": "//i0.hdslb.com/v1.jpg",
                        "length": "05:12",
                        "play": "--",
                        "video_review": 88,
                        "created": 1700000100
                    }]
                },
                "page": { "pn": 1, "ps": 20, "count": 48 }
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let profile = client.space_profile("9988").await.unwrap();
    assert_eq!(profile.name, "深夜留声机");
    assert_eq!(profile.avatar_url, "https://i0.hdslb.com/face.jpg");
    assert_eq!(
        profile.top_photo.as_deref(),
        Some("https://i0.hdslb.com/banner.jpg")
    );
    assert_eq!(profile.fans, 54321);
    assert!(profile.following);

    let videos = client
        .space_videos("9988", 1, 20, "pubdate", Some("不插电"))
        .await
        .unwrap();
    assert_eq!(videos.total, 48);
    assert!(videos.has_more);
    assert_eq!(videos.items[0].bvid, "BV1SPACE1");
    assert_eq!(videos.items[0].play_count, 0);
    assert_eq!(videos.items[0].duration_ms, 312_000);
}

#[tokio::test]
async fn decompresses_and_parses_deflate_danmaku_xml_with_entities() {
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use std::io::Write;

    let xml = r#"<?xml version="1.0" encoding="UTF-8"?><i>
        <d p="12.500,5,25,16711680,1700000010,0,user2,9002">Rock &amp; Roll &lt;Live&gt; &#x266a;</d>
        <d p="2.250,1,25,255,1700000005,0,user1,9001">&quot;前排&quot; &apos;打卡&#39;</d>
        <d p="5.000,1,25,16777215,1700000008,0,user3,9003">   </d>
    </i>"#;
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(xml.as_bytes()).unwrap();
    let compressed = encoder.finish().unwrap();

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/v1/dm/list.so"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(compressed))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let items = client.danmaku_list(123456).await.unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, "9001");
    assert_eq!(items[0].time_ms, 2_250);
    assert_eq!(items[0].color, "#0000ff");
    assert_eq!(items[0].text, "\"前排\" '打卡'");
    assert_eq!(items[1].id, "9002");
    assert_eq!(items[1].time_ms, 12_500);
    assert_eq!(items[1].mode, 5);
    assert_eq!(items[1].color, "#ff0000");
    assert_eq!(items[1].text, "Rock & Roll <Live> ♪");
}

#[tokio::test]
async fn fetches_hot_search_and_suggestions() {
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
        .and(path("/x/web-interface/wbi/search/square"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "trending": {
                    "list": [{
                        "keyword": "周杰伦",
                        "show_name": "周杰伦演唱会",
                        "icon": "//i0.hdslb.com/hot.png",
                        "position": 1
                    }]
                }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/main/suggest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "tag": [
                    { "value": "周杰伦 晴天", "name": "<em>周杰伦</em> 晴天" },
                    { "term": "周杰伦 夜曲" }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let hot = client.search_hot().await.unwrap();
    assert_eq!(hot.len(), 1);
    assert_eq!(hot[0].keyword, "周杰伦");
    assert_eq!(hot[0].show_name, "周杰伦演唱会");
    assert_eq!(hot[0].icon.as_deref(), Some("https://i0.hdslb.com/hot.png"));

    let suggestions = client.search_suggest("周杰伦").await.unwrap();
    assert_eq!(suggestions, vec!["周杰伦 晴天", "周杰伦 夜曲"]);
}

#[tokio::test]
async fn search_videos_filtered_sends_order_and_duration_params() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "video"))
        .and(query_param("order", "click"))
        .and(query_param("duration", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "result": [{
                    "bvid": "BV1FILT01",
                    "aid": 888,
                    "title": "<em class=\"keyword\">现场</em> 精选",
                    "author": "音乐台",
                    "mid": 99,
                    "duration": "15:30",
                    "play": 42000,
                    "video_review": 321,
                    "pubdate": 1700000000,
                    "pic": "//i0.hdslb.com/filt.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );
    let page = client
        .search_videos_filtered("现场", 1, Some("click"), Some(2), &signer)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].bvid, "BV1FILT01");
    assert_eq!(page.items[0].title, "现场 精选");
    assert_eq!(page.items[0].duration_ms, 930_000);
}

#[tokio::test]
async fn search_users_strips_html_normalizes_avatars_and_handles_null_result() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "bili_user"))
        .and(query_param("keyword", "音乐"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 25,
                "numPages": 2,
                "result": [{
                    "mid": 123456,
                    "uname": "<em class=\"keyword\">音乐</em>现场官号",
                    "upic": "//i1.hdslb.com/bfs/face/up.jpg",
                    "usign": "每周更新现场",
                    "fans": 987654,
                    "videos": 120,
                    "level": 6,
                    "is_live": 1,
                    "official_verify": { "type": 0, "desc": "bilibili 知名音乐UP主" }
                }, {
                    "mid": 654321,
                    "uname": "普通翻唱",
                    "upic": "http://i1.hdslb.com/bfs/face/u2.jpg",
                    "usign": "",
                    "fans": 500,
                    "videos": 5,
                    "level": 4,
                    "is_live": 0,
                    "official_verify": { "type": -1, "desc": "" }
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "bili_user"))
        .and(query_param("keyword", "empty"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "numResults": 0, "numPages": 0, "result": null }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );
    let page = client.search_users("音乐", 1, &signer).await.unwrap();
    assert_eq!(page.total, 25);
    assert!(page.has_more);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].mid, "123456");
    assert_eq!(page.items[0].name, "音乐现场官号");
    assert_eq!(page.items[0].avatar_url, "https://i1.hdslb.com/bfs/face/up.jpg");
    assert_eq!(
        page.items[0].official_desc.as_deref(),
        Some("bilibili 知名音乐UP主")
    );
    assert!(page.items[0].is_live);
    assert!(!page.items[0].is_following);
    assert_eq!(page.items[1].official_desc, None);
    assert_eq!(page.items[1].avatar_url, "https://i1.hdslb.com/bfs/face/u2.jpg");

    let empty = client.search_users("empty", 1, &signer).await.unwrap();
    assert!(empty.items.is_empty());
    assert!(!empty.has_more);
}

#[tokio::test]
async fn cloud_favorite_folders_routes_list_and_list_all_and_handles_null() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [
                    {
                        "id": 3709891227_u64,
                        "fid": 37098912_u64,
                        "mid": 42,
                        "attr": 0,
                        "title": "默认收藏夹",
                        "cover": "http://i0.hdslb.com/fav1.jpg",
                        "intro": "我的歌单",
                        "media_count": 18,
                        "fav_state": 0
                    },
                    {
                        "id": 3709891228_u64,
                        "fid": 37098913_u64,
                        "mid": 42,
                        "attr": 3,
                        "title": "私密歌单",
                        "cover": "",
                        "intro": "",
                        "media_count": 5,
                        "fav_state": 0
                    }
                ]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list-all"))
        .and(query_param("up_mid", "42"))
        .and(query_param("type", "2"))
        .and(query_param("rid", "555"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [{
                    "id": 3709891227_u64,
                    "fid": 37098912_u64,
                    "mid": 42,
                    "attr": 0,
                    "title": "默认收藏夹",
                    "media_count": 18,
                    "fav_state": 1
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": null
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let folders = client.cloud_favorite_folders("42", None).await.unwrap();
    assert_eq!(folders.len(), 2);
    assert!(folders[0].is_default);
    assert!(!folders[0].is_private);
    assert_eq!(
        folders[0].cover_url.as_deref(),
        Some("https://i0.hdslb.com/fav1.jpg")
    );
    assert_eq!(folders[0].intro.as_deref(), Some("我的歌单"));
    assert!(folders[1].is_private);
    assert!(!folders[1].is_default);
    assert_eq!(folders[1].cover_url, None);

    let with_rid = client.cloud_favorite_folders("42", Some(555)).await.unwrap();
    assert_eq!(with_rid.len(), 1);
    assert!(with_rid[0].fav_state);
    assert_eq!(with_rid[0].cover_url, None);

    let empty = client.cloud_favorite_folders("99", None).await.unwrap();
    assert!(empty.is_empty());
}

#[tokio::test]
async fn cloud_favorite_resources_clamps_ps_handles_null_and_marks_invalid() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/resource/list"))
        .and(query_param("media_id", "3709891227"))
        .and(query_param("ps", "20"))
        .and(query_param("platform", "web"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": true,
                "info": {
                    "id": 3709891227_u64,
                    "title": "默认收藏夹",
                    "cover": "http://i0.hdslb.com/folder.jpg",
                    "media_count": 30
                },
                "medias": [
                    {
                        "id": 10001,
                        "bvid": "BV1VALID01",
                        "title": "有效音乐",
                        "cover": "http://i0.hdslb.com/v1.jpg",
                        "duration": 210,
                        "upper": { "mid": 77, "name": "音乐UP", "face": "//i0.hdslb.com/f.jpg" },
                        "cnt_info": { "play": 5000, "danmaku": 45 },
                        "pubtime": 1700000000,
                        "fav_time": 1700000500,
                        "attr": 0
                    },
                    {
                        "id": 10002,
                        "bvid": "BV1DEAD002",
                        "title": "已失效视频",
                        "cover": "",
                        "duration": 0,
                        "upper": { "mid": 0, "name": "" },
                        "cnt_info": { "play": 0, "danmaku": 0 },
                        "attr": 9
                    }
                ]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/resource/list"))
        .and(query_param("media_id", "123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "has_more": false, "info": { "id": 123, "title": "空夹", "media_count": 0 }, "medias": null }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    // Pass ps=50 to verify clamping to 20!
    let page = client
        .cloud_favorite_resources(3_709_891_227, 1, 50, None)
        .await
        .unwrap();
    assert_eq!(page.page_size, 20);
    assert!(page.has_more);
    assert_eq!(page.title, "默认收藏夹");
    assert_eq!(page.items.len(), 2);
    assert!(!page.items[0].invalid);
    assert_eq!(page.items[0].summary.bvid, "BV1VALID01");
    assert_eq!(page.items[0].summary.duration_ms, 210_000);
    assert_eq!(page.items[0].fav_time, Some(1_700_000_500));
    assert!(page.items[1].invalid);

    let empty = client.cloud_favorite_resources(123, 1, 20, None).await.unwrap();
    assert!(empty.items.is_empty());
    assert!(!empty.has_more);
}

#[tokio::test]
async fn cloud_favorite_deal_and_send_danmaku_enforce_csrf_validation_and_errors() {
    use miaobb_native_core::domain::catalog::DanmakuSendRequest;
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::body_string_contains;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/x/v3/fav/resource/deal"))
        .and(body_string_contains("rid=555"))
        .and(body_string_contains("type=2"))
        .and(body_string_contains("add_media_ids=101%2C102"))
        .and(body_string_contains("del_media_ids=201"))
        .and(body_string_contains("csrf=csrf-s2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "prompt": false }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/dm/post"))
        .and(body_string_contains("oid=777001"))
        .and(body_string_contains("progress=12500"))
        .and(body_string_contains("color=6737151"))
        .and(body_string_contains("mode=5"))
        .and(body_string_contains("csrf=csrf-s2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "dmid": 99887766_u64, "dmid_str": "99887766", "visible": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/dm/post"))
        .and(body_string_contains("oid=777002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 36703,
            "message": "您的频率过快"
        })))
        .mount(&server)
        .await;

    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        anon.cloud_favorite_deal(555, &[101], &[]).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        anon.send_danmaku(&DanmakuSendRequest {
            cid: 777001,
            bvid: Some("BV1TEST".into()),
            text: "hello".into(),
            time_ms: 12_500,
            color: 0x66CCFF,
            mode: 5,
            font_size: 25,
        })
        .await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=s; bili_jct=csrf-s2"))
            .unwrap();
    let dealt = authed
        .cloud_favorite_deal(555, &[101, 102], &[201])
        .await
        .unwrap();
    assert_eq!(dealt.aid, 555);
    assert_eq!(dealt.added_folder_ids, vec![101, 102]);
    assert_eq!(dealt.removed_folder_ids, vec![201]);
    assert!(dealt.favorited);

    // Length validation (0 or >100 chars)
    assert!(matches!(
        authed
            .send_danmaku(&DanmakuSendRequest {
                cid: 777001,
                bvid: None,
                text: "   ".into(),
                time_ms: 0,
                color: 0xFFFFFF,
                mode: 1,
                font_size: 25,
            })
            .await,
        Err(BilibiliError::Api { code: 36701, .. })
    ));
    assert!(matches!(
        authed
            .send_danmaku(&DanmakuSendRequest {
                cid: 777001,
                bvid: None,
                text: "喵".repeat(101),
                time_ms: 0,
                color: 0xFFFFFF,
                mode: 1,
                font_size: 25,
            })
            .await,
        Err(BilibiliError::Api { code: 36701, .. })
    ));

    let sent = authed
        .send_danmaku(&DanmakuSendRequest {
            cid: 777001,
            bvid: Some("BV1TEST".into()),
            text: "绝了！".into(),
            time_ms: 12_500,
            color: 0x66CCFF,
            mode: 5,
            font_size: 25,
        })
        .await
        .unwrap();
    assert_eq!(sent.cid, 777001);
    assert_eq!(sent.dmid, "99887766");
    assert_eq!(sent.item.color, "#66ccff");
    assert_eq!(sent.item.mode, 5);
    assert_eq!(sent.item.text, "绝了！");

    assert!(matches!(
        authed
            .send_danmaku(&DanmakuSendRequest {
                cid: 777002,
                bvid: None,
                text: "too fast".into(),
                time_ms: 500,
                color: 0xFFFFFF,
                mode: 1,
                font_size: 25,
            })
            .await,
        Err(BilibiliError::Api { code: 36703, .. })
    ));
}

#[tokio::test]
async fn subtitle_tracks_handles_need_login_and_normalizes_track_urls() {
    use wiremock::matchers::query_param;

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
        .and(path("/x/player/wbi/v2"))
        .and(query_param("cid", "1001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "need_login_subtitle": true,
                "subtitle": { "subtitles": [] }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/v2"))
        .and(query_param("cid", "1002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "need_login_subtitle": false,
                "subtitle": {
                    "subtitles": [
                        {
                            "id": 111,
                            "id_str": "111",
                            "lan": "zh-CN",
                            "lan_doc": "中文（简体）",
                            "subtitle_url": "//i0.hdslb.com/bfs/subtitle/zh.json",
                            "ai_type": 0,
                            "ai_status": 0
                        },
                        {
                            "id": 222,
                            "id_str": "222",
                            "lan": "ai-zh",
                            "lan_doc": "中文（自动生成）",
                            "subtitle_url": "http://aisubtitle.hdslb.com/bfs/ai_subtitle/ai.json",
                            "ai_type": 1,
                            "ai_status": 2
                        },
                        {
                            "id": 333,
                            "lan": "en-US",
                            "lan_doc": "English",
                            "subtitle_url": ""
                        }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let guest = client
        .subtitle_tracks(Some("BV1SUB"), None, 1001)
        .await
        .unwrap();
    assert!(guest.need_login);
    assert!(guest.tracks.is_empty());

    let authed = client
        .subtitle_tracks(Some("BV1SUB"), None, 1002)
        .await
        .unwrap();
    assert!(!authed.need_login);
    assert_eq!(authed.tracks.len(), 2);
    assert_eq!(authed.tracks[0].lan, "zh-CN");
    assert!(!authed.tracks[0].is_ai);
    assert_eq!(
        authed.tracks[0].subtitle_url,
        "https://i0.hdslb.com/bfs/subtitle/zh.json"
    );
    assert_eq!(authed.tracks[1].lan, "ai-zh");
    assert!(authed.tracks[1].is_ai);
    assert_eq!(authed.tracks[1].ai_type, 1);
    assert_eq!(authed.tracks[1].ai_status, 2);
    assert_eq!(
        authed.tracks[1].subtitle_url,
        "https://aisubtitle.hdslb.com/bfs/ai_subtitle/ai.json"
    );
}

#[tokio::test]
async fn fetch_subtitle_cues_parses_sorts_and_enforces_strict_ssrf_allowlist() {
    use miaobb_native_core::infrastructure::bilibili::{BilibiliError, is_allowed_subtitle_url};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/bfs/subtitle/demo.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "body": [
                { "from": 5.5, "to": 9.25, "content": "  第二句歌词  " },
                { "from": 1.2, "to": 4.8, "content": "第一句歌词" },
                { "from": 10.0, "to": 12.0, "content": "   " }
            ]
        })))
        .mount(&server)
        .await;

    let test_client = BilibiliClient::for_test(server.uri()).unwrap();
    let cues = test_client
        .fetch_subtitle_cues(&format!("{}/bfs/subtitle/demo.json", server.uri()))
        .await
        .unwrap();
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].index, 0);
    assert_eq!(cues[0].from_ms, 1_200);
    assert_eq!(cues[0].to_ms, 4_800);
    assert_eq!(cues[0].text, "第一句歌词");
    assert_eq!(cues[1].index, 1);
    assert_eq!(cues[1].from_ms, 5_500);
    assert_eq!(cues[1].to_ms, 9_250);
    assert_eq!(cues[1].text, "第二句歌词");

    // SSRF allowlist checks on production client (no test-origin override!)
    let prod_client = BilibiliClient::new().unwrap();
    for blocked in [
        "http://127.0.0.1:8080/secret.json",
        "http://169.254.169.254/latest/meta-data",
        "https://evil.example.com/sub.json",
        "https://bilibili.com.evil.com/sub.json",
        "https://hdslb.com.attacker.net/sub.json",
        "http://i0.hdslb.com/bfs/subtitle/cleartext.json",
        "file:///etc/passwd",
        "https://user:pass@i0.hdslb.com/bfs/subtitle/auth.json",
    ] {
        let err = prod_client.fetch_subtitle_cues(blocked).await.unwrap_err();
        assert!(
            matches!(err, BilibiliError::InvalidSubtitleUrl),
            "expected InvalidSubtitleUrl for {blocked}, got {err:?}"
        );
    }

    // Valid Bilibili CDN HTTPS URLs pass allowlist
    for allowed in [
        "https://aisubtitle.hdslb.com/bfs/ai_subtitle/test.json",
        "https://i0.hdslb.com/bfs/subtitle/test.json",
        "https://api.bilibili.com/sub.json",
        "https://upos-sz-mirror.bilivideo.com/sub.json",
    ] {
        let parsed = reqwest::Url::parse(allowed).unwrap();
        assert!(is_allowed_subtitle_url(&parsed, None), "should allow {allowed}");
    }
}

#[tokio::test]
async fn fetch_subtitle_cues_rejects_stopped_ssrf_and_exhausted_redirects() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;

    let server = MockServer::start().await;
    // 1. Redirect to disallowed host (even with valid JSON body on the 302!)
    Mock::given(method("GET"))
        .and(path("/bfs/subtitle/redirect-evil.json"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", "http://169.254.169.254/latest/meta-data")
                .set_body_json(serde_json::json!({
                    "body": [{ "from": 0.0, "to": 1.0, "content": "should never parse" }]
                })),
        )
        .mount(&server)
        .await;

    // 2. Self-redirect loop exhausting max redirect hops (5)
    Mock::given(method("GET"))
        .and(path("/bfs/subtitle/redirect-loop.json"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", format!("{}/bfs/subtitle/redirect-loop.json", server.uri()))
                .set_body_json(serde_json::json!({
                    "body": [{ "from": 0.0, "to": 1.0, "content": "loop body" }]
                })),
        )
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let evil_err = client
        .fetch_subtitle_cues(&format!("{}/bfs/subtitle/redirect-evil.json", server.uri()))
        .await
        .unwrap_err();
    assert!(
        matches!(evil_err, BilibiliError::InvalidSubtitleUrl),
        "expected InvalidSubtitleUrl on blocked 302 redirect, got {evil_err:?}"
    );

    let loop_err = client
        .fetch_subtitle_cues(&format!("{}/bfs/subtitle/redirect-loop.json", server.uri()))
        .await
        .unwrap_err();
    assert!(
        matches!(loop_err, BilibiliError::InvalidSubtitleUrl),
        "expected InvalidSubtitleUrl when max redirects exhausted, got {loop_err:?}"
    );
}
