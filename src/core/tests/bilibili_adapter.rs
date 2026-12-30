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
async fn rcmd_feed_advances_fresh_idx_across_scroll_pages_and_refreshes() {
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

    for (expected_idx, bvid) in [
        ("1", "BV1PAGE1"),
        ("2", "BV1PAGE2"),
        ("3", "BV1PAGE3"),
        ("33", "BV1REFRESH2P1"),
        ("34", "BV1REFRESH2P2"),
    ] {
        Mock::given(method("GET"))
            .and(path("/x/web-interface/wbi/index/top/feed/rcmd"))
            .and(query_param("fresh_idx", expected_idx))
            .and(query_param("fresh_idx_1h", expected_idx))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0,
                "data": {
                    "item": [{
                        "bvid": bvid,
                        "cid": 100,
                        "title": format!("Video {bvid}"),
                        "pic": "https://i0.hdslb.com/v.jpg",
                        "duration": 120,
                        "owner": { "mid": 1, "name": "UP" },
                        "stat": { "view": 100 }
                    }]
                }
            })))
            .expect(1)
            .mount(&server)
            .await;
    }

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let p1 = client.recommended_feed("rcmd", 1, 1).await.unwrap();
    let p2 = client.recommended_feed("rcmd", 2, 1).await.unwrap();
    let p3 = client.recommended_feed("rcmd", 3, 1).await.unwrap();
    let r2p1 = client.recommended_feed("rcmd", 1, 2).await.unwrap();
    let r2p2 = client.recommended_feed("rcmd", 2, 2).await.unwrap();

    assert_eq!(p1.items[0].bvid, "BV1PAGE1");
    assert_eq!(p2.items[0].bvid, "BV1PAGE2");
    assert_eq!(p3.items[0].bvid, "BV1PAGE3");
    assert_eq!(r2p1.items[0].bvid, "BV1REFRESH2P1");
    assert_eq!(r2p2.items[0].bvid, "BV1REFRESH2P2");
    assert_eq!(p2.page, 2);
    assert_eq!(p2.fresh_idx, 1);
    assert_eq!(r2p1.fresh_idx, 2);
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
async fn numeric_comment_continuations_never_restart_at_the_first_wbi_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/v2/reply/wbi/main")).respond_with(ResponseTemplate::new(500))
        .expect(0).mount(&server).await;
    for cursor in 2..=4 {
        Mock::given(method("GET"))
            .and(path("/x/v2/reply/main"))
            .and(wiremock::matchers::query_param("next", cursor.to_string()))
            .and(wiremock::matchers::query_param("mode", "2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0, "data":{"replies":[], "cursor":{
                    "all_count":80, "next":cursor+1, "is_end":cursor==4
                }}
            }))).expect(1).mount(&server).await;
    }
    let client=BilibiliClient::for_test(server.uri()).unwrap();
    for cursor in 2..=4 {
        let page=client.comments_main(777,"time",cursor,None).await.unwrap();
        assert_eq!(page.next,cursor+1);
        assert_eq!(page.is_end,cursor==4);
    }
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
                            "pictures": [{ "img_src": "//i0.hdslb.com/pic1.webp", "img_width": "900", "img_height": 1600 }]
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
    assert_eq!(pinned.pictures.len(), 1);
    let picture = &pinned.pictures[0];
    assert_eq!(picture.url, "https://i0.hdslb.com/pic1.webp");
    assert_eq!((picture.width, picture.height), (900, 1600));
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

#[test]
fn parse_cn_count_handles_wan_yi_commas_and_dashes() {
    use miaobb_native_core::infrastructure::bilibili::parse_cn_count;

    assert_eq!(parse_cn_count("1.2万"), 12_000);
    assert_eq!(parse_cn_count("12.35万"), 123_500);
    assert_eq!(parse_cn_count("3.4亿"), 340_000_000);
    assert_eq!(parse_cn_count("850"), 850);
    assert_eq!(parse_cn_count("1,234"), 1_234);
    assert_eq!(parse_cn_count("-"), 0);
    assert_eq!(parse_cn_count("--"), 0);
    assert_eq!(parse_cn_count("   "), 0);
}

#[tokio::test]
async fn following_feed_and_portal_parse_cn_counts_skip_non_archive_and_require_auth() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param("type", "video"))
        .and(query_param("host_mid", "888"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "offset": "dyn-offset-2",
                "has_more": true,
                "items": [
                    {
                        "id_str": "dyn-non-archive",
                        "modules": {
                            "module_author": { "mid": 888, "name": "音乐台", "face": "//i0.hdslb.com/up.jpg", "pub_ts": 1700000100, "pub_time": "1小时前" },
                            "module_dynamic": { "major": { "draw": { "id": 1 } } }
                        }
                    },
                    {
                        "id_str": "dyn-video-1",
                        "modules": {
                            "module_author": { "mid": 888, "name": "音乐台", "face": "//i0.hdslb.com/up.jpg", "pub_ts": 1700000000, "pub_time": "2小时前" },
                            "module_dynamic": {
                                "major": {
                                    "archive": {
                                        "bvid": "BV1DYN001",
                                        "aid": "55501",
                                        "title": "最新现场Live",
                                        "cover": "http://i0.hdslb.com/dyn.jpg",
                                        "duration_text": "04:15",
                                        "stat": { "play": "1.2万", "danmaku": "-" }
                                    }
                                }
                            }
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/portal"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "up_list": [{
                    "mid": 888,
                    "uname": "音乐台",
                    "face": "//i0.hdslb.com/up.jpg",
                    "has_update": true
                }]
            }
        })))
        .mount(&server)
        .await;

    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        anon.following_feed(None, None).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        anon.following_portal().await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=csrf"))
            .unwrap();
    let feed = authed.following_feed(None, Some("888")).await.unwrap();
    assert!(feed.has_more);
    assert_eq!(feed.offset, "dyn-offset-2");
    assert_eq!(feed.items.len(), 1);
    assert_eq!(feed.items[0].dynamic_id, "dyn-video-1");
    assert_eq!(feed.items[0].pub_time_label, "2小时前");
    assert_eq!(feed.items[0].summary.bvid, "BV1DYN001");
    assert_eq!(feed.items[0].summary.aid, Some(55501));
    assert_eq!(feed.items[0].summary.play_count, 12_000);
    assert_eq!(feed.items[0].summary.danmaku_count, Some(0));
    assert_eq!(feed.items[0].summary.duration_ms, 255_000);
    assert_eq!(feed.items[0].summary.cover_url, "https://i0.hdslb.com/dyn.jpg");
    assert_eq!(
        feed.items[0].summary.author_avatar.as_deref(),
        Some("https://i0.hdslb.com/up.jpg")
    );

    let portal = authed.following_portal().await.unwrap();
    assert_eq!(portal.len(), 1);
    assert_eq!(portal[0].mid, "888");
    assert_eq!(portal[0].name, "音乐台");
    assert_eq!(portal[0].avatar_url, "https://i0.hdslb.com/up.jpg");
    assert!(portal[0].has_update);
}

#[tokio::test]
async fn watch_later_list_handles_negative_progress_and_mutations_require_csrf() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::body_string_contains;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/v2/history/toview"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "count": 3,
                "list": [
                    {
                        "aid": 1001,
                        "bvid": "BV1WLFIN",
                        "cid": 2001,
                        "title": "已看完视频",
                        "pic": "http://i0.hdslb.com/wl1.jpg",
                        "duration": 200,
                        "add_at": 1700000100,
                        "progress": -1,
                        "state": 0,
                        "owner": { "mid": 77, "name": "UP1", "face": "//i0.hdslb.com/f1.jpg" },
                        "stat": { "view": 5000, "danmaku": 30 }
                    },
                    {
                        "aid": 1002,
                        "bvid": "BV1WLHALF",
                        "cid": 2002,
                        "title": "看了一半",
                        "pic": "https://i0.hdslb.com/wl2.jpg",
                        "duration": 200,
                        "add_at": 1700000200,
                        "progress": 100,
                        "state": 0,
                        "owner": { "mid": 78, "name": "UP2" },
                        "stat": { "view": 1000, "danmaku": 5 }
                    },
                    {
                        "aid": 1003,
                        "bvid": "BV1WLDEAD",
                        "title": "已失效",
                        "pic": "",
                        "duration": 0,
                        "progress": 0,
                        "state": -1
                    }
                ]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/history/toview/add"))
        .and(body_string_contains("bvid=BV1ADD"))
        .and(body_string_contains("csrf=jct-s4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/history/toview/del"))
        .and(body_string_contains("aid=1001"))
        .and(body_string_contains("csrf=jct-s4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/history/toview/del"))
        .and(body_string_contains("viewed=true"))
        .and(body_string_contains("csrf=jct-s4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;

    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        anon.watch_later_list().await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        anon.watch_later_add(Some("BV1ADD"), None).await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=s; bili_jct=jct-s4"))
            .unwrap();
    let page = authed.watch_later_list().await.unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.items.len(), 3);
    // progress == -1 -> watched=true, progress_percent=100, progress_ms == duration_ms
    assert!(page.items[0].watched);
    assert_eq!(page.items[0].progress_percent, 100);
    assert_eq!(page.items[0].progress_ms, 200_000);
    assert_eq!(page.items[0].part_id.as_deref(), Some("2001"));
    assert!(!page.items[0].invalid);
    // partial progress 100s / 200s -> 50%, watched=false
    assert!(!page.items[1].watched);
    assert_eq!(page.items[1].progress_percent, 50);
    assert_eq!(page.items[1].progress_ms, 100_000);
    // state < 0 -> invalid=true
    assert!(page.items[2].invalid);

    authed.watch_later_add(Some("BV1ADD"), None).await.unwrap();
    authed.watch_later_remove(1001).await.unwrap();
    authed.watch_later_clear_viewed().await.unwrap();
}

#[tokio::test]
async fn cloud_history_list_and_remove_filter_non_archive_and_post_archive_kid() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_string_contains, query_param};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/cursor"))
        .and(query_param("business", "archive"))
        .and(query_param("ps", "20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "max": 88002, "view_at": 1700000500, "ps": 20 },
                "list": [
                    {
                        "title": "直播间跳过",
                        "cover": "https://i0.hdslb.com/live.jpg",
                        "history": { "oid": 1, "bvid": "", "cid": 0, "business": "live" }
                    },
                    {
                        "title": "云端历史视频",
                        "cover": "//i0.hdslb.com/ch1.jpg",
                        "author_name": "音乐UP",
                        "author_mid": 4200,
                        "duration": 180,
                        "progress": -1,
                        "view_at": 1700000600,
                        "history": { "oid": 88001, "bvid": "BV1CH001", "cid": 33001, "page": 1, "business": "archive" }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/history/delete"))
        .and(body_string_contains("kid=archive_88001"))
        .and(body_string_contains("csrf=jct-hist"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;

    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        anon.cloud_history_list(None, None, 20).await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=s; bili_jct=jct-hist"))
            .unwrap();
    let page = authed.cloud_history_list(None, None, 20).await.unwrap();
    assert!(page.has_more);
    assert_eq!(page.max, 88002);
    assert_eq!(page.view_at, 1700000500);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].video_id, "BV1CH001");
    assert_eq!(page.items[0].aid, 88001);
    assert_eq!(page.items[0].part_id.as_deref(), Some("33001"));
    assert!(page.items[0].finished);
    assert_eq!(page.items[0].progress_percent, 100);
    assert_eq!(page.items[0].position_ms, 180_000);
    assert_eq!(page.items[0].cover_url, "https://i0.hdslb.com/ch1.jpg");

    authed.cloud_history_remove(88001).await.unwrap();
}

#[tokio::test]
async fn get_video_detail_parses_ugc_season_and_delete_comment_posts_csrf() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::body_string_contains;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1SEASON",
                "aid": 90001,
                "title": "合集第一集",
                "desc": "系列演出",
                "pic": "https://i0.hdslb.com/ep1.jpg",
                "duration": 240,
                "stat": { "view": 10000 },
                "owner": { "mid": 42, "name": "音乐台" },
                "pages": [{ "cid": 7001, "page": 1, "part": "P1", "duration": 240 }],
                "ugc_season": {
                    "id": 9765160,
                    "title": "精选合集",
                    "cover": "http://archive.biliimg.com/bfs/archive/season.jpg",
                    "ep_count": 2,
                    "sections": [{
                        "id": 11,
                        "title": "正片",
                        "episodes": [
                            {
                                "id": 101,
                                "aid": 90001,
                                "cid": 7001,
                                "bvid": "BV1SEASON",
                                "title": "合集第一集",
                                "arc": { "pic": "http://i2.hdslb.com/ep1.jpg", "duration": 240 },
                                "page": { "cid": 7001, "duration": 240 }
                            },
                            {
                                "id": 102,
                                "aid": 90002,
                                "cid": 0,
                                "bvid": "BV1SEASON2",
                                "title": "合集第二集",
                                "arc": { "pic": "//i2.hdslb.com/ep2.jpg", "duration": 180 },
                                "page": { "cid": 7002, "duration": 185 }
                            }
                        ]
                    }]
                }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/reply/del"))
        .and(body_string_contains("type=1"))
        .and(body_string_contains("oid=90001"))
        .and(body_string_contains("rpid=55555"))
        .and(body_string_contains("csrf=jct-del"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );
    let anon = BilibiliClient::for_test(server.uri()).unwrap();
    let detail = anon.get_video_detail("BV1SEASON", &signer).await.unwrap();
    let season = detail.season.expect("ugc_season should be parsed");
    assert_eq!(season.season_id, 9_765_160);
    assert_eq!(season.title, "精选合集");
    assert_eq!(
        season.cover_url.as_deref(),
        Some("https://archive.biliimg.com/bfs/archive/season.jpg")
    );
    assert_eq!(season.ep_count, 2);
    assert_eq!(season.sections.len(), 1);
    assert_eq!(season.sections[0].episodes.len(), 2);
    assert_eq!(season.sections[0].episodes[1].cid, 7002);
    assert_eq!(season.sections[0].episodes[1].duration_ms, 185_000);
    assert_eq!(
        season.sections[0].episodes[1].cover_url,
        "https://i2.hdslb.com/ep2.jpg"
    );

    assert!(matches!(
        anon.delete_comment(90001, 55555).await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=s; bili_jct=jct-del"))
            .unwrap();
    authed.delete_comment(90001, 55555).await.unwrap();
}

#[tokio::test]
async fn get_video_detail_resolves_av_ids_to_canonical_bvid() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .and(query_param("aid", "170001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV17x411w7KC",
                "aid": 170001,
                "title": "经典测试 AV 视频",
                "desc": "通过 aid 解析",
                "duration": 240,
                "pic": "//i0.hdslb.com/bfs/archive/av170001.jpg",
                "pubdate": 1_700_000_000_u64,
                "owner": { "mid": 1001, "name": "UP主", "face": "//i0.hdslb.com/face.jpg" },
                "stat": { "view": 50000, "danmaku": 300, "like": 2000, "coin": 500, "favorite": 1000, "reply": 120, "share": 80 },
                "pages": [{ "cid": 279786, "page": 1, "part": "P1", "duration": 240 }]
            }
        })))
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let lower = client.get_video_detail("av170001", &signer).await.unwrap();
    assert_eq!(lower.summary.bvid, "BV17x411w7KC");
    assert_eq!(lower.aid, Some(170001));
    assert_eq!(lower.parts.len(), 1);

    let upper = client.get_video_detail("AV170001", &signer).await.unwrap();
    assert_eq!(upper.summary.bvid, "BV17x411w7KC");
    assert_eq!(upper.aid, Some(170001));
}

#[tokio::test]
async fn weekly_chart_seeds_buvid3_parses_plain_rcmd_reason_and_keeps_guest_unauthenticated() {
    use wiremock::matchers::{header_exists, query_param};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "TEST-BUVID3-INFOC", "b_4": "TEST-BUVID4" }
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [
                    { "number": 403, "name": "2026第403期 12.04 - 12.10", "subject": "周榜主题" }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/one"))
        .and(query_param("number", "403"))
        .and(header_exists("cookie"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "config": {
                    "number": 403,
                    "name": "2026第403期 12.04 - 12.10",
                    "label": "第403期(1211更新)"
                },
                "list": [
                    {
                        "bvid": "BV1WEEKLY001",
                        "aid": 88001,
                        "title": "每周必看音乐现场",
                        "pic": "http://i0.hdslb.com/weekly1.jpg",
                        "duration": 215,
                        "pubdate": 1_700_000_111_u64,
                        "owner": { "mid": 77, "name": "现场音乐人", "face": "//i0.hdslb.com/f77.jpg" },
                        "stat": { "view": 1200000, "danmaku": 4500 },
                        "rcmd_reason": "百万播放神仙现场"
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(client.session().is_none());

    let page = client.recommended_feed("weekly", 1, 1).await.unwrap();
    assert_eq!(page.category, "weekly");
    assert_eq!(
        page.chart_label.as_deref(),
        Some("2026第403期 12.04 - 12.10")
    );
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].bvid, "BV1WEEKLY001");
    assert_eq!(
        page.items[0].rcmd_reason.as_deref(),
        Some("百万播放神仙现场")
    );
    assert_eq!(page.items[0].cover_url, "https://i0.hdslb.com/weekly1.jpg");
    // Guest buvid3 must NOT masquerade as an authenticated user session!
    assert!(client.session().is_none());
    // Second call reuses seeded buvid3 without hitting /spi a second time (expect(1) verifies this).
    let page2 = client.recommended_feed("weekly", 1, 1).await.unwrap();
    assert_eq!(page2.items.len(), 1);
}

#[tokio::test]
async fn weekly_chart_falls_back_to_popular_when_series_one_returns_minus_352() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "TEST-B3" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "list": [{ "number": 403, "name": "2026第403期" }] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/one"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -352,
            "message": "risk control"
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
                    "bvid": "BV1POPFALLBACK",
                    "aid": 99001,
                    "title": "热门兜底视频",
                    "pic": "https://i0.hdslb.com/pop.jpg",
                    "duration": 180,
                    "owner": { "mid": 11, "name": "热门UP" },
                    "stat": { "view": 500000, "danmaku": 1200 }
                }]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let page = client.recommended_feed("weekly", 1, 1).await.unwrap();
    assert_eq!(page.category, "weekly");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].bvid, "BV1POPFALLBACK");
}

#[tokio::test]
async fn rank_music_and_rank_cover_parse_region_schema_and_enrich_to_20_items() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    // 25 items in ranking/v2?rid=3: 12 are cover/performance (tid 31/59), rest are other music tids
    let mut v2_list = Vec::new();
    for i in 0..25_u64 {
        let tid = if i == 0 {
            31 // duplicate of region item 0 to test deduplication
        } else if i <= 12 {
            if i % 2 == 0 { 31 } else { 59 }
        } else {
            28
        };
        let bvid = if i == 0 {
            "BV1COVREG00".to_owned()
        } else {
            format!("BV1MUSV2_{i:02}")
        };
        v2_list.push(serde_json::json!({
            "bvid": bvid,
            "aid": 30000 + i,
            "tid": tid,
            "title": format!("音乐榜第{}首", i + 1),
            "pic": "http://i1.hdslb.com/m.jpg",
            "duration": 200 + i,
            "owner": { "mid": 500 + i, "name": "音乐人", "face": "//i1.hdslb.com/f.jpg" },
            "stat": { "view": 100000 - i * 1000, "danmaku": 500 }
        }));
    }

    Mock::given(method("GET"))
        .and(path("/x/web-interface/ranking/v2"))
        .and(query_param("rid", "3"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "list": v2_list }
        })))
        .mount(&server)
        .await;

    // 9 items from ranking/region?rid=31&day=7&original=0 with STRING aid and "M:SS" duration!
    let mut region_list = Vec::new();
    for i in 0..9_u64 {
        region_list.push(serde_json::json!({
            "aid": format!("{}", 114273007174600_u64 + i),
            "bvid": format!("BV1COVREG{i:02}"),
            "title": format!("翻唱榜单曲 {i}"),
            "author": "翻唱UP主",
            "mid": 88000 + i,
            "pic": "http://i2.hdslb.com/cover.jpg",
            "duration": "3:45",
            "play": 2733738 - i * 1000,
            "video_review": 29654
        }));
    }

    Mock::given(method("GET"))
        .and(path("/x/web-interface/ranking/region"))
        .and(query_param("rid", "31"))
        .and(query_param("day", "7"))
        .and(query_param("original", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": region_list
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();

    // 1. rank_music paginates 20 items on page 1 with has_more = true
    let music_p1 = client.recommended_feed("rank_music", 1, 1).await.unwrap();
    assert_eq!(music_p1.category, "rank_music");
    assert_eq!(music_p1.chart_label.as_deref(), Some("音乐区热门榜"));
    assert_eq!(music_p1.items.len(), 20);
    assert!(music_p1.has_more);
    let music_p2 = client.recommended_feed("rank_music", 2, 2).await.unwrap();
    assert_eq!(music_p2.items.len(), 5);
    assert!(!music_p2.has_more);

    // 2. rank_cover parses string aid + "3:45" duration (225_000 ms), deduplicates BV1COVREG00,
    //    and enriches from tid 31/59 in ranking/v2 up to 20 items!
    let cover = client.recommended_feed("rank_cover", 1, 1).await.unwrap();
    assert_eq!(cover.category, "rank_cover");
    assert_eq!(cover.chart_label.as_deref(), Some("翻唱区热门榜"));
    assert_eq!(cover.items.len(), 20);
    assert!(!cover.has_more);
    assert_eq!(cover.items[0].bvid, "BV1COVREG00");
    assert_eq!(cover.items[0].aid, Some(114273007174600));
    assert_eq!(cover.items[0].duration_ms, 225_000);
    assert_eq!(cover.items[0].creator, "翻唱UP主");
    assert_eq!(cover.items[0].cover_url, "https://i2.hdslb.com/cover.jpg");
    // Enriched items come from tid 31/59 entries (BV1MUSV2_01..BV1MUSV2_11) with zero duplicates
    let unique: std::collections::HashSet<&str> =
        cover.items.iter().map(|i| i.bvid.as_str()).collect();
    assert_eq!(unique.len(), 20);
    assert_eq!(cover.items[9].bvid, "BV1MUSV2_01");
}

#[tokio::test]
#[ignore = "hits live public Bilibili endpoints for Sprint 6 schema verification"]
async fn live_smoke_sprint6_charts_and_av() {
    let client = BilibiliClient::new().unwrap();
    let weekly = client.recommended_feed("weekly", 1, 1).await.unwrap();
    assert!(!weekly.items.is_empty(), "weekly feed should have items");
    assert!(weekly.chart_label.is_some(), "weekly should expose chart_label");
    assert!(client.session().is_none(), "guest session stays None after buvid3 seeding");

    let rank_music = client.recommended_feed("rank_music", 1, 1).await.unwrap();
    assert_eq!(rank_music.items.len(), 20);

    let rank_cover = client.recommended_feed("rank_cover", 1, 1).await.unwrap();
    assert!(rank_cover.items.len() >= 10);

    let signer = client.get_wbi_signer().await.unwrap();
    let detail = client.get_video_detail("av170001", &signer).await.unwrap();
    assert!(detail.summary.bvid.starts_with("BV"), "av170001 should resolve to BV...");
}

#[tokio::test]
async fn get_play_streams_requests_fnval_4048_parses_flac_metadata_and_ignores_dolby() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .and(query_param("fnval", "4048"))
        .and(query_param("fourk", "1"))
        .and(query_param("bvid", "BV1HIRES001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "dash": {
                    "video": [
                        {
                            "id": 120,
                            "baseUrl": "https://upos.bilivideo.com/4k.m4s",
                            "base_url": "https://upos.bilivideo.com/4k.m4s",
                            "backupUrl": ["https://backup.bilivideo.com/4k.m4s"],
                            "backup_url": ["https://backup.bilivideo.com/4k.m4s"],
                            "codecs": "hev1.1.6.L150",
                            "width": 3840,
                            "height": 2160,
                            "bandwidth": 11_800_000,
                            "frameRate": "60.000",
                            "frame_rate": "60.000",
                            "mimeType": "video/mp4",
                            "mime_type": "video/mp4"
                        },
                        {
                            "id": 80,
                            "base_url": "https://upos.bilivideo.com/1080.m4s",
                            "backup_url": null,
                            "codecs": "avc1.640028",
                            "width": 1920,
                            "height": 1080,
                            "bandwidth": 3_400_000,
                            "frame_rate": "30000/1001",
                            "mime_type": "video/mp4"
                        }
                    ],
                    "audio": [
                        {
                            "id": 30280,
                            "baseUrl": "https://upos.bilivideo.com/aac192.m4s",
                            "codecs": "mp4a.40.2",
                            "bandwidth": 192_000,
                            "mimeType": "audio/mp4"
                        }
                    ],
                    "flac": {
                        "display": true,
                        "audio": {
                            "id": 30251,
                            "baseUrl": "https://upos.bilivideo.com/hires.m4s",
                            "backupUrl": ["https://backup.bilivideo.com/hires.m4s"],
                            "codecs": "fLaC",
                            "bandwidth": 1_580_000,
                            "mimeType": "audio/mp4"
                        }
                    },
                    "dolby": {
                        "type": 2,
                        "audio": [
                            {
                                "id": 30255,
                                "baseUrl": "https://upos.bilivideo.com/dolby.m4s",
                                "codecs": "ec-3",
                                "bandwidth": 768_000,
                                "mimeType": "audio/mp4"
                            }
                        ]
                    }
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .and(query_param("fnval", "4048"))
        .and(query_param("fourk", "1"))
        .and(query_param("bvid", "BV1NOFLAC01"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "dash": {
                    "video": [
                        {
                            "id": 80,
                            "baseUrl": "https://upos.bilivideo.com/v80.m4s",
                            "codecs": "avc1.640028",
                            "width": 1920,
                            "height": 1080,
                            "bandwidth": 2_500_000,
                            "frameRate": "30"
                        }
                    ],
                    "audio": [
                        {
                            "id": 30280,
                            "baseUrl": "https://upos.bilivideo.com/a192.m4s",
                            "codecs": "mp4a.40.2",
                            "bandwidth": 192_000
                        }
                    ],
                    "flac": null,
                    "dolby": { "type": 1, "audio": null }
                }
            }
        })))
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let streams = client
        .get_play_streams("BV1HIRES001", 1001, 120, &signer)
        .await
        .unwrap();
    assert_eq!(streams.video.len(), 2);
    assert_eq!(streams.video[0].width, 3840);
    assert_eq!(streams.video[0].height, 2160);
    assert_eq!(streams.video[0].bandwidth, 11_800_000);
    assert_eq!(streams.video[0].frame_rate, "60.000");
    assert_eq!(streams.video[1].url, "https://upos.bilivideo.com/1080.m4s");
    assert_eq!(streams.video[1].frame_rate, "30000/1001");

    // Audio includes 30280 AAC + 30251 Hi-Res FLAC, and NEVER includes Dolby 30255 ec-3!
    assert_eq!(streams.audio.len(), 2);
    assert!(streams.audio.iter().any(|s| s.quality == 30251 && s.codecs == "fLaC" && s.bandwidth == 1_580_000));
    assert!(streams.audio.iter().any(|s| s.quality == 30280 && s.codecs == "mp4a.40.2"));
    assert!(!streams.audio.iter().any(|s| s.quality == 30255 || s.codecs == "ec-3"));

    // Handles dash.flac: null gracefully
    let no_flac = client
        .get_play_streams("BV1NOFLAC01", 1002, 80, &signer)
        .await
        .unwrap();
    assert_eq!(no_flac.audio.len(), 1);
    assert_eq!(no_flac.audio[0].quality, 30280);
}

#[tokio::test]
async fn cloud_favorite_resources_passes_type_0_order_mtime_and_encodes_or_omits_keyword() {
    use wiremock::matchers::{query_param, query_param_is_missing};

    let server = MockServer::start().await;

    // 1. Non-empty keyword sends type=0, order=mtime, and cleanly URL-encoded keyword (trimmed)
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/resource/list"))
        .and(query_param("media_id", "3709891227"))
        .and(query_param("pn", "1"))
        .and(query_param("ps", "20"))
        .and(query_param("order", "mtime"))
        .and(query_param("type", "0"))
        .and(query_param("platform", "web"))
        .and(query_param("keyword", "周杰伦 Live & 晴天"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": true,
                "info": {
                    "id": 3709891227_u64,
                    "title": "默认收藏夹",
                    "cover": "https://i0.hdslb.com/folder.jpg",
                    "media_count": 509
                },
                "medias": [
                    {
                        "id": 10001,
                        "bvid": "BV1SEARCHHIT",
                        "title": "周杰伦 Live & 晴天 现场",
                        "cover": "https://i0.hdslb.com/hit.jpg",
                        "duration": 240,
                        "attr": 0,
                        "upper": { "mid": 88, "name": "音乐现场", "face": "https://i0.hdslb.com/u88.jpg" },
                        "cnt_info": { "play": 120000, "danmaku": 450 }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // 2. Empty / whitespace keyword omits `keyword` param completely while still passing type=0 & order=mtime
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/resource/list"))
        .and(query_param("media_id", "3709891227"))
        .and(query_param("pn", "2"))
        .and(query_param("ps", "20"))
        .and(query_param("order", "mtime"))
        .and(query_param("type", "0"))
        .and(query_param("platform", "web"))
        .and(query_param_is_missing("keyword"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": false,
                "info": {
                    "id": 3709891227_u64,
                    "title": "默认收藏夹",
                    "media_count": 509
                },
                "medias": null
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let hit = client
        .cloud_favorite_resources(3_709_891_227, 1, 20, Some("  周杰伦 Live & 晴天  "))
        .await
        .unwrap();
    assert_eq!(hit.folder_id, 3_709_891_227);
    assert_eq!(hit.media_count, 509);
    assert!(hit.has_more);
    assert_eq!(hit.items.len(), 1);
    assert_eq!(hit.items[0].summary.bvid, "BV1SEARCHHIT");

    let omitted_none = client
        .cloud_favorite_resources(3_709_891_227, 2, 20, None)
        .await
        .unwrap();
    assert!(omitted_none.items.is_empty());
    assert!(!omitted_none.has_more);
    assert_eq!(omitted_none.media_count, 509);

    let omitted_blank = client
        .cloud_favorite_resources(3_709_891_227, 2, 20, Some("   \t  "))
        .await
        .unwrap();
    assert!(omitted_blank.items.is_empty());
    assert_eq!(omitted_blank.media_count, 509);
}

#[tokio::test]
async fn player_v2_parses_type_2_chapters_deduplicates_cache_and_isolates_auth_state() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "isLogin": false,
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/player/wbi/v2"))
        .and(query_param("cid", "29177677875"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "need_login_subtitle": true,
                "subtitle": { "subtitles": [] },
                "view_points": [
                    { "type": 1, "from": 10, "to": 30, "content": "高能进度条提示", "imgUrl": "http://i0.hdslb.com/ad.jpg" },
                    { "type": 2, "from": 50, "to": 60, "content": "   ", "imgUrl": "" },
                    { "type": 2, "from": 100, "to": 100, "content": "无效零长章节", "imgUrl": "" },
                    {
                        "type": 2,
                        "from": 224,
                        "to": 410,
                        "content": "第二首",
                        "imgUrl": "http://i0.hdslb.com/bfs/vchapter/c2.jpg",
                        "img_url": "http://i0.hdslb.com/bfs/vchapter/c2.jpg"
                    },
                    {
                        "type": 2,
                        "from": 0,
                        "to": 224,
                        "content": "星と仆らと",
                        "imgUrl": "//i0.hdslb.com/bfs/vchapter/c1.jpg"
                    }
                ]
            }
        })))
        .expect(2) // 1 hit for guest (shared across subtitle_tracks + video_chapters), 1 hit after auth change
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    let tracks_page = guest
        .subtitle_tracks(Some("BV1bdZxYCEXi"), None, 29177677875)
        .await
        .unwrap();
    assert!(tracks_page.need_login);
    assert_eq!(tracks_page.chapters.len(), 2);
    assert_eq!(tracks_page.chapters[0].title, "星と仆らと");
    assert_eq!(tracks_page.chapters[0].from_ms, 0);
    assert_eq!(tracks_page.chapters[0].to_ms, 224_000);
    assert_eq!(
        tracks_page.chapters[0].img_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/vchapter/c1.jpg")
    );
    assert_eq!(tracks_page.chapters[1].title, "第二首");
    assert_eq!(tracks_page.chapters[1].from_ms, 224_000);
    assert_eq!(tracks_page.chapters[1].to_ms, 410_000);
    assert_eq!(
        tracks_page.chapters[1].img_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/vchapter/c2.jpg")
    );

    // Calling video_chapters for the exact same cid MUST hit the cache (0 additional HTTP calls!)
    let chapters_page = guest
        .video_chapters(Some("BV1bdZxYCEXi"), None, 29177677875)
        .await
        .unwrap();
    assert_eq!(chapters_page.cid, 29177677875);
    assert_eq!(chapters_page.chapters, tracks_page.chapters);

    // Authenticated client has distinct auth state & does NOT reuse guest cache entry
    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jct9"))
            .unwrap();
    let authed_chapters = authed
        .video_chapters(Some("BV1bdZxYCEXi"), None, 29177677875)
        .await
        .unwrap();
    assert_eq!(authed_chapters.chapters.len(), 2);
}

#[tokio::test]
async fn video_videoshot_normalizes_protocol_strips_double_zero_degrades_gracefully_and_caches_16() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/player/videoshot"))
        .and(query_param("bvid", "BV1SHOT0001"))
        .and(query_param("cid", "137649199"))
        .and(query_param("index", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "img_x_len": 0,
                "img_y_len": 10,
                "img_x_size": 0,
                "img_y_size": 90,
                "image": [
                    "//i0.hdslb.com/bfs/videoshot/137649199.jpg",
                    "http://i1.hdslb.com/bfs/videoshot/137649199-1.jpg",
                    ""
                ],
                "index": [0, 0, 5, 11, 17, 23]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/player/videoshot"))
        .and(query_param("cid", "200001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -404,
            "message": "not found",
            "data": null
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/player/videoshot"))
        .and(query_param("cid", "200002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "img_x_len": 10,
                "img_y_len": 10,
                "img_x_size": 160,
                "img_y_size": 90,
                "image": [],
                "index": []
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let shot = client
        .video_videoshot(Some("BV1SHOT0001"), None, 137649199)
        .await
        .unwrap();
    assert!(shot.available);
    assert_eq!(shot.img_x_len, 10);
    assert_eq!(shot.img_y_len, 10);
    assert_eq!(shot.img_x_size, 160);
    assert_eq!(shot.img_y_size, 90);
    assert_eq!(
        shot.images,
        vec![
            "https://i0.hdslb.com/bfs/videoshot/137649199.jpg",
            "https://i1.hdslb.com/bfs/videoshot/137649199-1.jpg",
        ]
    );
    // Redundant leading `0` sentinel stripped cleanly: [0, 0, 5, 11, 17, 23] -> [0, 5, 11, 17, 23]
    assert_eq!(shot.index, vec![0, 5, 11, 17, 23]);

    // Second call hits 16-entry cache (mock expects strictly 1 request!)
    let cached = client
        .video_videoshot(Some("BV1SHOT0001"), None, 137649199)
        .await
        .unwrap();
    assert_eq!(cached, shot);

    // Non-zero code and empty images both degrade cleanly to available = false
    let err_shot = client
        .video_videoshot(Some("BV1ERR"), None, 200001)
        .await
        .unwrap();
    assert!(!err_shot.available);
    assert!(err_shot.images.is_empty());

    let empty_shot = client
        .video_videoshot(None, Some(80433022), 200002)
        .await
        .unwrap();
    assert!(!empty_shot.available);

    // Verify bounded 16-entry FIFO eviction: fill 16 distinct cids to evict cid 137649199
    let evict_server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/player/videoshot"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "img_x_len": 10,
                "img_y_len": 10,
                "img_x_size": 160,
                "img_y_size": 90,
                "image": ["//i0.hdslb.com/bfs/videoshot/evict.jpg"],
                "index": [0, 10]
            }
        })))
        .expect(18)
        .mount(&evict_server)
        .await;
    let evict_client = BilibiliClient::for_test(evict_server.uri()).unwrap();
    for cid in 1_u64..=17 {
        let s = evict_client
            .video_videoshot(Some("BV1EVICT"), None, cid)
            .await
            .unwrap();
        assert!(s.available);
    }
    // cid 1 was evicted when cid 17 was inserted, so fetching cid 1 triggers the 18th HTTP call;
    // cid 17 is still cached so fetching cid 17 triggers 0 HTTP calls!
    evict_client
        .video_videoshot(Some("BV1EVICT"), None, 1)
        .await
        .unwrap();
    evict_client
        .video_videoshot(Some("BV1EVICT"), None, 17)
        .await
        .unwrap();
}

#[tokio::test]
async fn video_tags_dedups_case_insensitively_caps_at_12_caches_and_degrades_on_error() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    let mut raw_tags = vec![
        serde_json::json!({ "tag_id": 1, "tag_name": "  " }),
        serde_json::json!({ "tag_id": 2, "tag_name": "Live" }),
        serde_json::json!({ "tag_id": 3, "tag_name": "live" }),
        serde_json::json!({ "tag_id": 4, "tag_name": "原创音乐" }),
    ];
    for idx in 5..=20 {
        raw_tags.push(serde_json::json!({
            "tag_id": idx,
            "tag_name": format!("Tag{idx}")
        }));
    }

    Mock::given(method("GET"))
        .and(path("/x/tag/archive/tags"))
        .and(query_param("bvid", "BV1TAGS0001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": raw_tags
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/tag/archive/tags"))
        .and(query_param("aid", "99999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -404,
            "message": "missing",
            "data": null
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let tags = client.video_tags(Some("BV1TAGS0001"), None).await.unwrap();
    assert_eq!(tags.len(), 12);
    assert_eq!(tags[0].tag_id, 2);
    assert_eq!(tags[0].tag_name, "Live");
    assert_eq!(tags[1].tag_id, 4);
    assert_eq!(tags[1].tag_name, "原创音乐");
    assert_eq!(tags[2].tag_name, "Tag5");

    // Second fetch hits 32-entry cache (strictly 1 HTTP request!)
    let cached = client.video_tags(Some("BV1TAGS0001"), None).await.unwrap();
    assert_eq!(cached, tags);

    // Non-zero API code degrades cleanly to empty vec
    let empty = client.video_tags(None, Some(99999)).await.unwrap();
    assert!(empty.is_empty());
}

#[tokio::test]
async fn comments_parse_up_action_like_and_emote_meta_size() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "isLogin": false,
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf8b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v2/reply/wbi/main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "upper": { "mid": 888 },
                "cursor": { "all_count": 2, "is_end": true, "next": 0 },
                "replies": [
                    {
                        "rpid": 1001,
                        "root": 0,
                        "parent": 0,
                        "like": 55,
                        "action": 0,
                        "rcount": 0,
                        "ctime": 1700000000,
                        "up_action": { "like": true, "reply": false },
                        "member": {
                            "mid": "2001",
                            "uname": "乐迷",
                            "avatar": "//i0.hdslb.com/bfs/face/u1.jpg",
                            "level_info": { "current_level": 6 }
                        },
                        "content": {
                            "message": "[doge][大表情][异常大小]",
                            "emote": {
                                "[doge]": {
                                    "text": "[doge]",
                                    "url": "//i0.hdslb.com/bfs/emote/doge.png",
                                    "meta": { "size": 1 }
                                },
                                "[大表情]": {
                                    "text": "[大表情]",
                                    "url": "//i0.hdslb.com/bfs/emote/big.png",
                                    "meta": { "size": 2 }
                                },
                                "[异常大小]": {
                                    "text": "[异常大小]",
                                    "url": "//i0.hdslb.com/bfs/emote/odd.png",
                                    "meta": { "size": 9 }
                                }
                            }
                        }
                    },
                    {
                        "rpid": 1002,
                        "root": 0,
                        "parent": 0,
                        "like": 1,
                        "action": 0,
                        "rcount": 0,
                        "ctime": 1700000005,
                        "member": {
                            "mid": "2002",
                            "uname": "路人",
                            "avatar": "https://i0.hdslb.com/bfs/face/u2.jpg"
                        },
                        "content": {
                            "message": "没有up_action字段"
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let page = client.comments_main(80433022, "hot", 0, None).await.unwrap();
    assert_eq!(page.items.len(), 2);
    assert!(page.items[0].up_liked);
    assert!(!page.items[1].up_liked);

    let find_size = |name: &str| {
        page.items[0]
            .emotes
            .iter()
            .find(|e| e.text == name)
            .map(|e| e.size)
    };
    assert_eq!(find_size("[doge]"), Some(1));
    assert_eq!(find_size("[大表情]"), Some(2));
    assert_eq!(find_size("[异常大小]"), Some(1));
}

#[tokio::test]
async fn get_play_url_passes_try_look_falls_back_to_durl_and_classifies_errors() {
    use miaobb_native_core::infrastructure::bilibili::{BilibiliError, ResolvedPlayUrl};
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    // 1. Progressive durl fallback when dash is absent (with try_look=1)
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .and(query_param("bvid", "BV1DURL0001"))
        .and(query_param("try_look", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "quality": 64,
                "dash": null,
                "durl": [
                    {
                        "url": "https://upos-sz-mirrorcos.bilivideo.com/fallback.mp4",
                        "backup_url": ["https://upos-sz-mirrorali.bilivideo.com/fallback.mp4"]
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // 2. Region restricted (-10403)
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .and(query_param("bvid", "BV1REGION01"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -10403,
            "message": "抱歉您所在地区不可观看"
        })))
        .mount(&server)
        .await;

    // 3. Cheese course video discovered via get_video_detail redirect_url -> playurl error surfaces PLAYBACK_CHEESE_UNSUPPORTED
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .and(query_param("bvid", "BV1PGC00001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1PGC00001",
                "aid": 555001,
                "title": "B站课堂课程",
                "pic": "https://i0.hdslb.com/cheese.jpg",
                "duration": 1440,
                "redirect_url": "https://www.bilibili.com/cheese/play/ep123456",
                "stat": { "view": 1000 },
                "owner": { "name": "哔哩哔哩课堂" },
                "pages": [{ "cid": 777001, "page": 1, "part": "第1课", "duration": 1440 }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .and(query_param("bvid", "BV1PGC00001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -404,
            "message": "啥都木有"
        })))
        .mount(&server)
        .await;

    // 4. Charging/upower exclusive video discovered via get_video_detail -> PLAYBACK_VIP_OR_CHARGING_REQUIRED
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .and(query_param("bvid", "BV1CHARGE01"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1CHARGE01",
                "aid": 555002,
                "title": "充电专属视频",
                "pic": "https://i0.hdslb.com/charge.jpg",
                "duration": 300,
                "is_upower_exclusive": true,
                "stat": { "view": 500 },
                "owner": { "name": "UP主" },
                "pages": [{ "cid": 777002, "page": 1, "part": "正片", "duration": 300 }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/playurl"))
        .and(query_param("bvid", "BV1CHARGE01"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "dash": null, "durl": [] }
        })))
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf8b70ac45",
    );
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    // Progressive fallback works cleanly without hard error!
    let resolved = client
        .get_play_url("BV1DURL0001", 101, 80, &signer)
        .await
        .unwrap();
    match resolved {
        ResolvedPlayUrl::Progressive(stream) => {
            assert_eq!(stream.quality, 64);
            assert_eq!(stream.url, "https://upos-sz-mirrorcos.bilivideo.com/fallback.mp4");
            assert_eq!(stream.backup_urls.len(), 1);
        }
        other => panic!("expected Progressive fallback, got {other:?}"),
    }

    // Region restricted prefix
    let err = client
        .get_play_url("BV1REGION01", 102, 80, &signer)
        .await
        .unwrap_err();
    match err {
        BilibiliError::Api { code: -10403, message } => {
            assert!(message.starts_with("PLAYBACK_REGION_RESTRICTED"), "got: {message}");
        }
        other => panic!("unexpected err: {other:?}"),
    }

    // Cheese hint enriches -404 -> PLAYBACK_CHEESE_UNSUPPORTED (distinct from playable PGC!)
    client.get_video_detail("BV1PGC00001", &signer).await.unwrap();
    let cheese_err = client
        .get_play_url("BV1PGC00001", 777001, 80, &signer)
        .await
        .unwrap_err();
    match cheese_err {
        BilibiliError::Api { message, .. } => {
            assert!(message.starts_with("PLAYBACK_CHEESE_UNSUPPORTED"), "got: {message}");
        }
        other => panic!("unexpected cheese err: {other:?}"),
    }

    // Upower/charging hint enriches missing streams -> PLAYBACK_VIP_OR_CHARGING_REQUIRED
    client.get_video_detail("BV1CHARGE01", &signer).await.unwrap();
    let charge_err = client
        .get_play_url("BV1CHARGE01", 777002, 80, &signer)
        .await
        .unwrap_err();
    match charge_err {
        BilibiliError::Api { message, .. } => {
            assert!(
                message.starts_with("PLAYBACK_VIP_OR_CHARGING_REQUIRED"),
                "got: {message}"
            );
        }
        other => panic!("unexpected charge err: {other:?}"),
    }
}

#[tokio::test]
async fn space_collections_and_archives_merge_seasons_and_series_with_cover_fallback() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "buvid3-s12-test" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-space/seasons_series_list"))
        .and(query_param("mid", "12345"))
        .and(query_param("page_num", "1"))
        .and(query_param("page_size", "20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "items_lists": {
                    "page": { "page_num": 1, "page_size": 20, "total": 2 },
                    "seasons_list": [
                        {
                            "meta": {
                                "season_id": 8801,
                                "mid": 12345,
                                "name": "合集·不插电现场",
                                "title": "",
                                "cover": "//i0.hdslb.com/bfs/archive/season-cover.jpg",
                                "description": "合集简介",
                                "total": 5,
                                "ptime": 1700100000
                            },
                            "archives": []
                        }
                    ],
                    "series_list": [
                        {
                            "meta": {
                                "series_id": 9901,
                                "mid": 12345,
                                "name": "幕后花絮系列",
                                "description": "系列简介",
                                "total": 3,
                                "mtime": 1700090000
                            },
                            "archives": [
                                {
                                    "aid": 5001,
                                    "bvid": "BV1SER000001",
                                    "title": "第1期",
                                    "pic": "//i1.hdslb.com/bfs/archive/series-fallback.jpg",
                                    "duration": 180
                                }
                            ]
                        }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/polymer/web-space/seasons_archives_list"))
        .and(query_param("mid", "12345"))
        .and(query_param("season_id", "8801"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "meta": { "title": "不插电现场" },
                "page": { "page_num": 1, "page_size": 20, "total": 1 },
                "archives": [
                    {
                        "aid": 7001,
                        "bvid": "BV1SEA000001",
                        "title": "晴天 · 现场",
                        "pic": "//i0.hdslb.com/bfs/archive/ep1.jpg",
                        "duration": 245,
                        "pubdate": 1700100000,
                        "stat": { "view": 88000, "danmaku": 420 }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/series/archives"))
        .and(query_param("mid", "12345"))
        .and(query_param("series_id", "9901"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "page": { "num": 1, "size": 20, "total": 1 },
                "archives": [
                    {
                        "aid": 7002,
                        "bvid": "BV1SER000002",
                        "title": "彩排花絮",
                        "pic": "http://i0.hdslb.com/bfs/archive/ser2.jpg",
                        "duration": 120,
                        "pubdate": 1700090000,
                        "stat": { "view": 12000, "danmaku": 66 }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let cols = client.space_collections("12345", 1, 20).await.unwrap();
    assert_eq!(cols.items.len(), 2);
    assert_eq!(cols.items[0].kind, "season");
    assert_eq!(cols.items[0].id, 8801);
    assert_eq!(cols.items[0].title, "不插电现场");
    assert_eq!(
        cols.items[0].cover_url,
        "https://i0.hdslb.com/bfs/archive/season-cover.jpg"
    );
    assert_eq!(cols.items[1].kind, "series");
    assert_eq!(cols.items[1].id, 9901);
    assert_eq!(
        cols.items[1].cover_url,
        "https://i1.hdslb.com/bfs/archive/series-fallback.jpg"
    );

    let season_page = client
        .space_collection_archives("12345", "season", 8801, 1, 20)
        .await
        .unwrap();
    assert_eq!(season_page.kind, "season");
    assert_eq!(season_page.title, "不插电现场");
    assert_eq!(season_page.items.len(), 1);
    assert_eq!(season_page.items[0].bvid, "BV1SEA000001");
    assert_eq!(season_page.items[0].author_id.as_deref(), Some("12345"));
    assert_eq!(season_page.items[0].duration_ms, 245_000);

    let series_page = client
        .space_collection_archives("12345", "series", 9901, 1, 20)
        .await
        .unwrap();
    assert_eq!(series_page.kind, "series");
    assert_eq!(series_page.items[0].bvid, "BV1SER000002");
    assert_eq!(
        series_page.items[0].cover_url,
        "https://i0.hdslb.com/bfs/archive/ser2.jpg"
    );
}

#[tokio::test]
async fn space_dynamics_sends_space_referer_origin_and_parses_dual_opus_draw_forward_word() {
    use wiremock::matchers::{header, query_param};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "buvid3-space-dyn" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/space"))
        .and(query_param("host_mid", "946974"))
        .and(query_param("features", "itemOpusStyle"))
        .and(header("referer", "https://space.bilibili.com/946974/dynamic"))
        .and(header("origin", "https://space.bilibili.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": true,
                "offset": "next-dyn-cur",
                "items": [
                    {
                        "id_str": "1001",
                        "type": "DYNAMIC_TYPE_DRAW",
                        "modules": {
                            "module_author": { "mid": 946974, "name": "影视飓风", "face": "//i0.hdslb.com/face.jpg", "pub_ts": 1700200000, "pub_time": "1小时前" },
                            "module_stat": { "forward": { "count": 10 }, "comment": { "count": 20 }, "like": { "count": 300, "status": true } },
                            "module_dynamic": {
                                "major": {
                                    "type": "MAJOR_TYPE_OPUS",
                                    "opus": {
                                        "title": "新棚搭建完成",
                                        "summary": {
                                            "text": "快来看看[doge]",
                                            "rich_text_nodes": [
                                                { "emoji": { "text": "[doge]", "icon_url": "//i0.hdslb.com/doge.png", "size": 1 } }
                                            ]
                                        },
                                        "pics": [
                                            { "url": "//i0.hdslb.com/opus1.jpg", "width": 1920, "height": 1080 }
                                        ]
                                    }
                                }
                            }
                        }
                    },
                    {
                        "id_str": "1002",
                        "type": "DYNAMIC_TYPE_DRAW",
                        "modules": {
                            "module_author": { "mid": 946974, "name": "影视飓风", "face": "//i0.hdslb.com/face.jpg", "pub_ts": 1700190000, "pub_time": "2小时前" },
                            "module_dynamic": {
                                "desc": { "text": "旧版图文格式" },
                                "major": {
                                    "type": "MAJOR_TYPE_DRAW",
                                    "draw": {
                                        "items": [
                                            { "src": "//i0.hdslb.com/legacy-draw.jpg", "width": 800, "height": 600 }
                                        ]
                                    }
                                }
                            }
                        }
                    },
                    {
                        "id_str": "1003",
                        "type": "DYNAMIC_TYPE_FORWARD",
                        "modules": {
                            "module_author": { "mid": 946974, "name": "影视飓风", "face": "//i0.hdslb.com/face.jpg", "pub_ts": 1700180000, "pub_time": "3小时前" },
                            "module_dynamic": { "desc": { "text": "转发这条" } }
                        },
                        "orig": {
                            "id_str": "999",
                            "type": "DYNAMIC_TYPE_NONE",
                            "modules": {
                                "module_dynamic": {
                                    "major": { "type": "MAJOR_TYPE_NONE", "none": { "tips": "源动态已被作者删除" } }
                                }
                            }
                        }
                    },
                    {
                        "id_str": "1004",
                        "type": "DYNAMIC_TYPE_WORD",
                        "modules": {
                            "module_author": { "mid": 946974, "name": "影视飓风", "face": "//i0.hdslb.com/face.jpg", "pub_ts": 1700170000, "pub_time": "昨天" },
                            "module_dynamic": { "desc": { "text": "纯文字动态" } }
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let page = client.space_dynamics("946974", None).await.unwrap();
    assert!(page.has_more);
    assert_eq!(page.offset, "next-dyn-cur");
    assert_eq!(page.items.len(), 4);

    // 1. MAJOR_TYPE_OPUS
    assert_eq!(page.items[0].kind, "draw");
    assert_eq!(page.items[0].title.as_deref(), Some("新棚搭建完成"));
    assert_eq!(page.items[0].text, "快来看看[doge]");
    assert_eq!(page.items[0].emotes.len(), 1);
    assert_eq!(page.items[0].emotes[0].url, "https://i0.hdslb.com/doge.png");
    assert_eq!(page.items[0].images[0].url, "https://i0.hdslb.com/opus1.jpg");
    assert_eq!(page.items[0].like_count, 300);
    assert!(page.items[0].liked);

    // 2. Legacy MAJOR_TYPE_DRAW
    assert_eq!(page.items[1].kind, "draw");
    assert_eq!(
        page.items[1].images[0].url,
        "https://i0.hdslb.com/legacy-draw.jpg"
    );

    // 3. Forward with deleted origin
    assert_eq!(page.items[2].kind, "forward");
    let orig = page.items[2].orig.as_ref().unwrap();
    assert!(orig.deleted);
    assert_eq!(orig.deleted_reason.as_deref(), Some("源动态已被作者删除"));

    // 4. Word
    assert_eq!(page.items[3].kind, "word");
    assert_eq!(page.items[3].text, "纯文字动态");
}

#[tokio::test]
async fn following_dynamic_feed_filters_draw_across_2_pages_and_dynamic_like_posts_csrf_json() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_json, query_param};

    let server = MockServer::start().await;
    // Page 1: only AV -> 0 draw matches, has_more = true
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param("type", "all"))
        .and(query_param("features", "itemOpusStyle"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": true,
                "offset": "page-2-cursor",
                "items": [
                    {
                        "id_str": "av-only-1",
                        "type": "DYNAMIC_TYPE_AV",
                        "modules": {
                            "module_author": { "mid": 100, "name": "UP", "face": "https://i0.hdslb.com/u.jpg", "pub_ts": 1700000001 },
                            "module_dynamic": {
                                "major": {
                                    "archive": { "bvid": "BV1AVONLY001", "title": "视频", "cover": "https://i0.hdslb.com/c.jpg", "duration_text": "03:00" }
                                }
                            }
                        }
                    }
                ]
            }
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    // Page 2 with offset=page-2-cursor -> contains a draw item!
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param("offset", "page-2-cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": true,
                "offset": "page-3-cursor",
                "items": [
                    {
                        "id_str": "draw-hit-2",
                        "type": "DYNAMIC_TYPE_DRAW",
                        "modules": {
                            "module_author": { "mid": 100, "name": "UP", "face": "https://i0.hdslb.com/u.jpg", "pub_ts": 1700000000 },
                            "module_dynamic": {
                                "major": {
                                    "type": "MAJOR_TYPE_OPUS",
                                    "opus": {
                                        "summary": { "text": "图文命中" },
                                        "pics": [{ "url": "//i0.hdslb.com/hit.jpg", "width": 500, "height": 500 }]
                                    }
                                }
                            }
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/dynamic/feed/operate/like"))
        .and(query_param("csrf", "jct12"))
        .and(body_json(serde_json::json!({ "dyn_id_str": "draw-hit-2", "up": 1 })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0, "data": {} })))
        .expect(1)
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        guest.dynamic_like("draw-hit-2", true).await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jct12"))
            .unwrap();
    let page = authed
        .following_dynamic_feed("draw", None, None)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, "draw-hit-2");
    assert_eq!(page.offset, "page-3-cursor");
    assert!(page.has_more);

    authed.dynamic_like("draw-hit-2", true).await.unwrap();
}

#[tokio::test]
async fn messages_unread_reply_at_like_and_system_sanitize_markup_and_extract_targets() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/msgfeed/unread"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "reply": 3, "at": 2, "like": 5, "sys_msg": 1 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/msgfeed/reply"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "id": 500, "time": 1700000100, "is_end": false },
                "items": [
                    {
                        "id": 501,
                        "user": { "mid": 77, "nickname": "听众A", "avatar": "//i0.hdslb.com/a.jpg" },
                        "item": {
                            "subject_id": 80433022,
                            "root_id": 1001,
                            "source_id": 1002,
                            "business_id": 1,
                            "title": "经典视频",
                            "image": "//i0.hdslb.com/cover.jpg",
                            "uri": "https://www.bilibili.com/video/BV1GJ411x7h7",
                            "source_content": "回复你啦",
                            "target_reply_content": "我的原评论"
                        },
                        "reply_time": 1700000200
                    },
                    {
                        "id": 502,
                        "user": { "mid": 78, "nickname": "听众B", "avatar": "" },
                        "item": {
                            "subject_id": 170001,
                            "business_id": 1,
                            "title": "仅aid目标",
                            "uri": "",
                            "source_content": "赞同"
                        },
                        "reply_time": 1700000150
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/msgfeed/at"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "id": 600, "time": 1700000050, "is_end": true },
                "items": [
                    {
                        "id": 601,
                        "user": { "mid": 88, "nickname": "朋友", "avatar": "//i0.hdslb.com/b.jpg" },
                        "item": {
                            "subject_id": 999,
                            "business_id": 1,
                            "title": "现场版",
                            "uri": "https://www.bilibili.com/video/BV1ATTEST001",
                            "source_content": "@你 快听"
                        },
                        "at_time": 1700000050
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/msgfeed/like"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "latest": {
                    "items": [
                        {
                            "id": 701,
                            "users": [{ "mid": 91, "nickname": "乐迷1", "avatar": "//i0.hdslb.com/l1.jpg" }],
                            "item": { "subject_id": 123, "business_id": 1, "title": "我的评论", "uri": "https://www.bilibili.com/video/BV1LIKE00001" },
                            "counts": 4,
                            "like_time": 1700000300
                        }
                    ]
                },
                "total": {
                    "cursor": { "id": 700, "time": 1700000200, "is_end": true },
                    "items": [
                        {
                            "id": 701,
                            "users": [{ "mid": 91, "nickname": "乐迷1", "avatar": "//i0.hdslb.com/l1.jpg" }],
                            "item": { "subject_id": 123, "business_id": 1, "title": "我的评论", "uri": "https://www.bilibili.com/video/BV1LIKE00001" },
                            "counts": 4,
                            "like_time": 1700000300
                        },
                        {
                            "id": 700,
                            "users": [{ "mid": 92, "nickname": "乐迷2", "avatar": "//i0.hdslb.com/l2.jpg" }],
                            "item": { "subject_id": 124, "business_id": 1, "title": "旧评论", "uri": "" },
                            "counts": 1,
                            "like_time": 1700000200
                        }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/sys-msg/query_user_notify"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": 800,
                "system_notify_list": [
                    {
                        "id": 801,
                        "title": "<b>安全通知</b>",
                        "content": "点击#{查看详情}{\"https://www.bilibili.com/test\"}了解<script>alert(1)</script>详情",
                        "time_at": "2026-04-12 18:30:00"
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(guest.messages_unread().await, Err(BilibiliError::NotAuthenticated)));
    assert!(matches!(guest.messages_system(None).await, Err(BilibiliError::NotAuthenticated)));

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jct12"))
            .unwrap();
    let unread = authed.messages_unread().await.unwrap();
    assert_eq!(unread.reply, 3);
    assert_eq!(unread.at, 2);
    assert_eq!(unread.like, 5);
    assert_eq!(unread.system, 1);
    assert_eq!(unread.total, 11);

    let replies = authed.messages_reply(None, None).await.unwrap();
    assert_eq!(replies.items.len(), 2);
    assert!(replies.has_more);
    assert_eq!(
        replies.items[0].target.as_ref().unwrap().bvid.as_deref(),
        Some("BV1GJ411x7h7")
    );
    assert_eq!(replies.items[0].target.as_ref().unwrap().rpid, Some(1002));
    assert_eq!(
        replies.items[1].target.as_ref().unwrap().bvid.as_deref(),
        Some("av170001")
    );

    let ats = authed.messages_at(None, None).await.unwrap();
    assert_eq!(ats.items.len(), 1);
    assert_eq!(
        ats.items[0].target.as_ref().unwrap().bvid.as_deref(),
        Some("BV1ATTEST001")
    );

    let likes = authed.messages_like(None, None).await.unwrap();
    // Deduped id 701 from latest + total -> 2 distinct items total!
    assert_eq!(likes.items.len(), 2);
    assert_eq!(likes.items[0].extra_actors_count, 3);
    assert_eq!(likes.items[1].extra_actors_count, 0);
    assert_eq!(
        likes.items[1].target.as_ref().unwrap().bvid.as_deref(),
        Some("av124")
    );

    let sys = authed.messages_system(None).await.unwrap();
    assert_eq!(sys.items.len(), 1);
    assert_eq!(sys.items[0].title.as_deref(), Some("安全通知"));
    assert_eq!(sys.items[0].content, "点击查看详情了解alert(1)详情");
    assert!(!sys.items[0].content.contains("#{"));
    assert!(!sys.items[0].content.contains('<'));
    assert!(sys.items[0].time > 1_700_000_000);
    // A partial response must never advance past a missing source.
    assert_eq!(sys.read_cursor, None);
}

#[tokio::test]
async fn system_notifications_read_only_the_newest_displayed_cursor() {
    use wiremock::matchers::query_param;
    let server = MockServer::start().await;
    let client = BilibiliClient::for_test_with_session(
        server.uri(), Some("SESSDATA=ok; bili_jct=sample")
    ).unwrap();
    for (path_name, size, list) in [
        ("query_unified_notify", "10", serde_json::json!([
            {"id": 7, "cursor": "9007199254740993"}, {"id": 42, "cursor": 31}
        ])),
        ("query_user_notify", "20", serde_json::json!([
            {"id": 99, "cursor": "32"}, {"id": 42, "cursor": 31}
        ])),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/x/sys-msg/{path_name}")))
            .and(query_param("page_size", size))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0, "data": {"cursor": 20, "system_notify_list": list}
            })))
            .expect(1).mount(&server).await;
    }
    Mock::given(method("GET"))
        .and(path("/x/sys-msg/query_notify_list"))
        .and(query_param("cursor", "31"))
        .and(query_param("data_type", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0, "data": [{"id": 22, "cursor": "12"}]
        })))
        .expect(1).mount(&server).await;
    let page = client.messages_system(None).await.unwrap();
    assert_eq!(page.items.iter().map(|v| v.id).collect::<Vec<_>>(), [7, 99, 42]);
    assert_eq!(page.read_cursor, Some(9_007_199_254_740_993));
    assert_eq!(page.cursor_id, Some(31));
    let more = client.messages_system(page.cursor_id).await.unwrap();
    assert_eq!(more.read_cursor, None);
    assert_eq!(more.items[0].id, 22);
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
    Mock::given(method("GET"))
        .and(path("/x/sys-msg/update_cursor"))
        .and(query_param("cursor", "9007199254740993"))
        .and(query_param("has_up", "0"))
        .and(query_param("csrf", "sample"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"code":0})))
        .expect(1).mount(&server).await;
    client.messages_read_system(page.read_cursor.unwrap()).await.unwrap();
    Mock::given(method("GET"))
        .and(path("/x/sys-msg/update_cursor"))
        .and(query_param("cursor", "31"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"code":-101})))
        .expect(1).mount(&server).await;
    assert!(client.messages_read_system(31).await.is_err());
    assert!(client.messages_read_system(0).await.is_err());
}

#[tokio::test]
#[ignore = "hits live public Bilibili endpoints for Sprint 12 space collections/archives/dynamics verification"]
async fn live_smoke_sprint12_space_collections_archives_and_dynamics() {
    let client = BilibiliClient::new().unwrap();
    let cols = client.space_collections("946974", 1, 10).await.unwrap();
    assert!(!cols.items.is_empty(), "expected non-empty collections for mid 946974");
    let first = &cols.items[0];
    let archives = client
        .space_collection_archives("946974", &first.kind, first.id, 1, 10)
        .await
        .unwrap();
    assert!(!archives.items.is_empty(), "expected archives inside first collection");

    let dynamics = client.space_dynamics("946974", None).await.unwrap();
    // Guest IP may receive 0 items when unauthenticated; deserializing code=0 cleanly proves schema & headers work.
    assert!(dynamics.items.len() <= 50);
}

#[tokio::test]
async fn ranking_board_precious_slices_pages_with_achievement_and_ranks_all_14_boards() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "buvid3-s13-rank" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "isLogin": false,
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf8b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    let precious_list: Vec<_> = (1..=25)
        .map(|i| {
            serde_json::json!({
                "bvid": format!("BV1PREC{:05}", i),
                "aid": 900000 + i,
                "title": format!("必刷经典 #{i}"),
                "pic": format!("//i0.hdslb.com/bfs/archive/p{i}.jpg"),
                "duration": 200 + i,
                "owner": { "mid": 1000 + i, "name": "经典UP" },
                "stat": { "view": 1_000_000 + i, "danmaku": 5000 },
                "achievement": format!("入选第 {i} 期镇站之宝")
            })
        })
        .collect();
    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/precious"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "title": "入站必刷", "list": precious_list }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/ranking/v2"))
        .and(query_param("rid", "0"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [
                    {
                        "bvid": "BV1ALL000001",
                        "aid": 111,
                        "title": "全站第一",
                        "pic": "https://i0.hdslb.com/all1.jpg",
                        "duration": 300,
                        "owner": { "mid": 1, "name": "全站UP" },
                        "stat": { "view": 5000000, "danmaku": 12000 }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/ranking/v2"))
        .and(query_param("rid", "188"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [
                    {
                        "bvid": "BV1TECH00001",
                        "aid": 222,
                        "title": "科技前沿",
                        "pic": "https://i0.hdslb.com/tech1.jpg",
                        "duration": 420,
                        "owner": { "mid": 2, "name": "科技UP" },
                        "stat": { "view": 800000, "danmaku": 2100 }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let p1 = client.ranking_board("precious", 1).await.unwrap();
    assert_eq!(p1.category, "precious");
    assert_eq!(p1.chart_label.as_deref(), Some("入站必刷"));
    assert_eq!(p1.items.len(), 20);
    assert!(p1.has_more);
    assert_eq!(
        p1.items[0].editorial_note.as_deref(),
        Some("入选第 1 期镇站之宝")
    );

    let p2 = client.ranking_board("precious", 2).await.unwrap();
    assert_eq!(p2.items.len(), 5);
    assert!(!p2.has_more);
    assert_eq!(p2.items[0].bvid, "BV1PREC00021");

    let rank_all = client.ranking_board("rank_all", 1).await.unwrap();
    assert_eq!(rank_all.items[0].bvid, "BV1ALL000001");
    assert_eq!(rank_all.chart_label.as_deref(), Some("全站排行榜"));

    let rank_tech = client.ranking_board("rank_tech", 1).await.unwrap();
    assert_eq!(rank_tech.items[0].bvid, "BV1TECH00001");
    assert_eq!(rank_tech.chart_label.as_deref(), Some("科技排行榜"));
}

#[tokio::test]
async fn live_popular_followed_detail_play_info_danmu_and_send_danmaku() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_string_contains, header, query_param};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "buvid3-live-test" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "isLogin": true,
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf8b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/room/v3/area/getRoomList"))
        .and(header("referer", "https://live.bilibili.com/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": 1,
                "list": [
                    {
                        "roomid": 21452505,
                        "uid": 946974,
                        "title": "直播间测试",
                        "uname": "测试主播",
                        "face": "//i0.hdslb.com/live-face.jpg",
                        "cover": "//i0.hdslb.com/live-cover.jpg",
                        "online": 12345,
                        "area_name": "音乐现场",
                        "parent_name": "娱乐"
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/xlive/web-ucenter/v1/xfetter/GetWebList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "count": 1,
                "rooms": [
                    {
                        "room_id": 21452505,
                        "uid": 946974,
                        "title": "关注主播直播中",
                        "uname": "测试主播",
                        "face": "//i0.hdslb.com/live-face.jpg",
                        "cover_from_user": "//i0.hdslb.com/followed-cover.jpg",
                        "online": 9999,
                        "area_v2_name": "音乐现场",
                        "area_v2_parent_name": "娱乐",
                        "live_status": 1
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/room/v1/Room/get_info"))
        .and(query_param("room_id", "21452505"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "room_id": 21452505,
                "short_id": 101,
                "uid": 946974,
                "title": "今晚现场直播",
                "description": "<p>欢迎收听</p>",
                "user_cover": "//i0.hdslb.com/u-cover.jpg",
                "keyframe": "//i0.hdslb.com/kf.jpg",
                "area_name": "音乐现场",
                "online": 20000,
                "live_status": 1
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/live_user/v1/Master/info"))
        .and(query_param("uid", "946974"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "info": { "uname": "测试主播", "face": "//i0.hdslb.com/master.jpg" } }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/xlive/web-room/v2/index/getRoomPlayInfo"))
        .and(query_param("room_id", "21452505"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "room_id": 21452505,
                "playurl_info": {
                    "playurl": {
                        "g_qn_desc": [
                            { "qn": 10000, "desc": "原画" },
                            { "qn": 400, "desc": "蓝光" }
                        ],
                        "stream": [
                            {
                                "protocol_name": "http_stream",
                                "format": [{
                                    "format_name": "flv",
                                    "codec": [{
                                        "codec_name": "avc",
                                        "current_qn": 10000,
                                        "accept_qn": [10000, 400],
                                        "base_url": "/live.flv",
                                        "url_info": [{ "host": "https://flv.bilivideo.com", "extra": "?k=1" }]
                                    }]
                                }]
                            },
                            {
                                "protocol_name": "http_hls",
                                "format": [{
                                    "format_name": "fmp4",
                                    "codec": [{
                                        "codec_name": "avc",
                                        "current_qn": 10000,
                                        "accept_qn": [10000, 400],
                                        "base_url": "/live-bvc/index.m3u8",
                                        "url_info": [
                                            { "host": "https://d1--cn-gotcha01.bilivideo.com", "extra": "?t=1" },
                                            { "host": "https://d1--cn-gotcha04.bilivideo.com", "extra": "?t=2" }
                                        ]
                                    }]
                                }]
                            }
                        ]
                    }
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/xlive/web-room/v1/index/getDanmuInfo"))
        .and(query_param("id", "21452505"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "token": "danmu-tok-xyz",
                "host_list": [
                    { "host": "broadcastlv.chat.bilibili.com", "port": 2243, "wss_port": 443, "ws_port": 2244 }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/msg/send"))
        .and(body_string_contains("csrf=jct13"))
        .and(body_string_contains("roomid=21452505"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(guest.live_followed(1).await, Err(BilibiliError::NotAuthenticated)));
    assert!(matches!(
        guest.live_send_danmaku(21452505, "hello", None, None).await,
        Err(BilibiliError::NotAuthenticated)
    ));

    let pop = guest.live_popular(1).await.unwrap();
    assert_eq!(pop.items.len(), 1);
    assert!(pop.has_more);
    assert_eq!(pop.items[0].cover_url, "https://i0.hdslb.com/live-cover.jpg");

    let detail = guest.live_room_detail(21452505).await.unwrap();
    assert_eq!(detail.uname, "测试主播");
    assert_eq!(detail.avatar_url, "https://i0.hdslb.com/master.jpg");
    assert_eq!(detail.description, "欢迎收听");

    let play = guest.live_play_info(21452505, Some(10000)).await.unwrap();
    // Ranks http_hls/fmp4/avc ahead of http_stream/flv/avc!
    assert_eq!(play.stream_kind, "hls-fmp4");
    assert_eq!(play.urls.len(), 2);
    assert_eq!(play.urls[0], "https://d1--cn-gotcha01.bilivideo.com/live-bvc/index.m3u8?t=1");
    assert_eq!(play.accept_qn[0].label, "原画");

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=ok; bili_jct=jct13; DedeUserID=424242; buvid3=b3-cookie"),
    )
    .unwrap();
    let followed = authed.live_followed(1).await.unwrap();
    assert_eq!(followed.items[0].room_id, 21452505);

    let danmu = authed.live_danmu_info(21452505).await.unwrap();
    assert_eq!(danmu.uid, 424242);
    assert_eq!(danmu.buvid, "b3-cookie");
    assert_eq!(danmu.token, "danmu-tok-xyz");
    assert_eq!(danmu.hosts[0].wss_port, 443);

    authed
        .live_send_danmaku(21452505, "晚上好！", None, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn report_heartbeat_silently_noops_for_guest_and_posts_csrf_form_when_authed() {
    use wiremock::matchers::body_string_contains;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/x/click-interface/web/heartbeat"))
        .and(body_string_contains("bvid=BV1HB000001"))
        .and(body_string_contains("played_time=45"))
        .and(body_string_contains("csrf=jcthb"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/click-interface/web/heartbeat"))
        .and(body_string_contains("played_time=-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .expect(1)
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(!guest.report_heartbeat("BV1HB000001", Some(10), 20, 45, false).await.unwrap());

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jcthb"))
            .unwrap();
    assert!(authed.report_heartbeat("BV1HB000001", Some(10), 20, 45, false).await.unwrap());
    assert!(authed.report_heartbeat("BV1HB000001", Some(10), 20, 120, true).await.unwrap());
}

#[tokio::test]
#[ignore = "hits live public Bilibili endpoints for Sprint 13 rankings & live schema verification"]
async fn live_smoke_sprint13_rankings_and_live_public_endpoints() {
    let client = BilibiliClient::new().unwrap();
    let precious = client.ranking_board("precious", 1).await.unwrap();
    assert!(!precious.items.is_empty());
    assert!(precious.items.iter().any(|item| item.editorial_note.is_some()));

    let rank_all = client.ranking_board("rank_all", 1).await.unwrap();
    assert!(!rank_all.items.is_empty());

    let live_pop = client.live_popular(1).await.unwrap();
    assert!(!live_pop.items.is_empty());
    let room_id = live_pop.items[0].room_id;

    let detail = client.live_room_detail(room_id).await.unwrap();
    assert_eq!(detail.room_id, room_id);

    let play = client.live_play_info(room_id, None).await.unwrap();
    assert!(!play.urls.is_empty());

    let danmu = client.live_danmu_info(room_id).await.unwrap();
    assert!(!danmu.token.is_empty());
    assert!(!danmu.hosts.is_empty());
}



#[tokio::test]
async fn pgc_detail_handles_ep_ss_bv_redirect_duration_ms_and_old_anime_aid_zero() {
    use wiremock::matchers::query_param;
    let server = MockServer::start().await;

    let doc_season_payload = serde_json::json!({
        "code": 0,
        "message": "success",
        "result": {
            "season_id": 24439,
            "media_id": 102392,
            "type": 3,
            "season_title": "人生一串",
            "title": "人生一串",
            "evaluate": "市井烟火气，最抚凡人心。",
            "cover": "http://i0.hdslb.com/bfs/bangumi/doc-cover.jpg",
            "horizontal_cover_169": "http://i0.hdslb.com/bfs/bangumi/doc-169.jpg",
            "total": 6,
            "new_ep": { "desc": "已完结, 全6集" },
            "rating": { "score": 9.8, "count": 50000 },
            "stat": {
                "views": 142000000,
                "likes": 2300000,
                "coins": 850000,
                "favorites": 4100000,
                "reply": 98000,
                "danmakus": 580000,
                "share": 310000
            },
            "up_info": {
                "mid": 7584632,
                "uname": "哔哩哔哩纪录片",
                "avatar": "http://i0.hdslb.com/bfs/face/doc.jpg"
            },
            "user_status": {
                "follow": 1,
                "progress": { "last_ep_id": 216795 }
            },
            "episodes": [
                {
                    "id": 216794,
                    "aid": 25241484,
                    "bvid": "BV16s411j727",
                    "cid": 44308001,
                    "title": "1",
                    "long_title": "无肉不欢",
                    "cover": "http://i0.hdslb.com/bfs/archive/ep1.jpg",
                    "duration": 1869000,
                    "pub_time": 1529492400,
                    "badge": ""
                },
                {
                    "id": 216795,
                    "aid": 25241485,
                    "bvid": "BV16s411j728",
                    "cid": 44308002,
                    "title": "2",
                    "long_title": "暗黑料理",
                    "cover": "http://i0.hdslb.com/bfs/archive/ep2.jpg",
                    "duration": 1845000,
                    "pub_time": 1530097200,
                    "badge": "限免"
                }
            ],
            "section": [
                {
                    "id": 301,
                    "title": "预告与花絮",
                    "episodes": [
                        {
                            "id": 216799,
                            "aid": 25241499,
                            "bvid": "BV16s411j799",
                            "cid": 44308099,
                            "title": "PV1",
                            "long_title": "终极预告",
                            "cover": "http://i0.hdslb.com/bfs/archive/pv1.jpg",
                            "duration": 95000,
                            "badge": "预告"
                        }
                    ]
                }
            ]
        }
    });

    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("ep_id", "216794"))
        .respond_with(ResponseTemplate::new(200).set_body_json(doc_season_payload.clone()))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("season_id", "24439"))
        .respond_with(ResponseTemplate::new(200).set_body_json(doc_season_payload))
        .mount(&server)
        .await;

    // BV redirect -> seamless PGC while preserving original summary.bvid!
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .and(query_param("bvid", "BV1ORIGCARD1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1ORIGCARD1",
                "aid": 25241484,
                "title": "人生一串 第1集",
                "pic": "https://i0.hdslb.com/bfs/archive/ep1.jpg",
                "duration": 1869,
                "redirect_url": "https://www.bilibili.com/bangumi/play/ep216794",
                "stat": { "view": 1000 },
                "owner": { "name": "哔哩哔哩纪录片" },
                "pages": [{ "cid": 44308001, "page": 1, "part": "第1集", "duration": 1869 }]
            }
        })))
        .mount(&server)
        .await;

    // Old anime with aid == 0 & single-episode movie title dedup
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("ep_id", "999001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "season_id": 99900,
                "media_id": 99900,
                "type": 2,
                "season_title": "天空之城",
                "evaluate": "单集电影测试",
                "episodes": [{
                    "id": 999001,
                    "aid": 0,
                    "bvid": "",
                    "cid": 99900001,
                    "title": "正片",
                    "long_title": "",
                    "cover": "https://i0.hdslb.com/movie.jpg",
                    "duration": 7440000,
                    "badge": "会员"
                }]
            }
        })))
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf8b70ac45",
    );
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    // 1. Direct ep216794
    let ep_detail = client.get_video_detail("ep216794", &signer).await.unwrap();
    assert_eq!(ep_detail.summary.duration_ms, 1_869_000, "duration is already ms; must NOT multiply by 1000");
    assert_eq!(ep_detail.parts[0].duration_ms, 1_869_000);
    assert_eq!(ep_detail.summary.title, "《人生一串》第1集 无肉不欢");
    let pgc = ep_detail.pgc.as_ref().expect("pgc meta");
    assert_eq!(pgc.season_id, 24439);
    assert_eq!(pgc.ep_id, 216794);
    assert_eq!(pgc.season_type, 3);
    assert_eq!(pgc.rating_score.as_deref(), Some("9.8"));
    assert_eq!(pgc.publish_status, "已完结, 全6集");
    assert!(pgc.following);
    assert!(pgc.can_interact);
    let season = ep_detail.season.as_ref().expect("season sections");
    assert_eq!(season.sections.len(), 2);
    assert_eq!(season.sections[0].title, "正片");
    assert_eq!(season.sections[0].episodes[1].badge.as_deref(), Some("限免"));
    assert!(season.sections[0].episodes[0].is_pgc);
    assert_eq!(season.sections[1].title, "预告与花絮");
    assert_eq!(season.sections[1].episodes[0].badge.as_deref(), Some("预告"));

    // 2. ss24439 resumes at user_status.progress.last_ep_id (216795)
    let ss_detail = client.get_video_detail("ss24439", &signer).await.unwrap();
    assert_eq!(ss_detail.pgc.as_ref().unwrap().ep_id, 216795);
    assert_eq!(ss_detail.parts[0].cid, 44308002);
    assert_eq!(ss_detail.summary.duration_ms, 1_845_000);

    // 3. BV redirect preserves original summary.bvid & populates pgc_ep_map
    let bv_redirect_detail = client.get_video_detail("BV1ORIGCARD1", &signer).await.unwrap();
    assert_eq!(bv_redirect_detail.summary.bvid, "BV1ORIGCARD1");
    assert_eq!(bv_redirect_detail.pgc.as_ref().unwrap().ep_id, 216794);
    assert_eq!(client.lookup_pgc_ep_id("BV1ORIGCARD1", 44308001), Some(216794));

    // 4. Old anime / single-episode movie: aid == 0 -> can_interact == false, non-duplicated title
    let old_detail = client.get_video_detail("ep999001", &signer).await.unwrap();
    assert_eq!(old_detail.aid, None);
    assert_eq!(old_detail.summary.title, "天空之城");
    let old_pgc = old_detail.pgc.unwrap();
    assert!(!old_pgc.can_interact);
    assert_eq!(old_pgc.badge.as_deref(), Some("会员"));
}

#[tokio::test]
async fn pgc_play_url_handles_dash_flac_vip_preview_durl_region_and_follow_401() {
    use miaobb_native_core::infrastructure::bilibili::{BilibiliError, ResolvedPlayUrl};
    use wiremock::matchers::{body_string_contains, header, query_param};
    let server = MockServer::start().await;

    // Free ep DASH + FLAC + Dolby (Dolby MUST be ignored!)
    Mock::given(method("GET"))
        .and(path("/pgc/player/web/playurl"))
        .and(query_param("ep_id", "216794"))
        .and(query_param("fnval", "4048"))
        .and(query_param("try_look", "1"))
        .and(header("referer", "https://www.bilibili.com/bangumi/play/ep216794"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "quality": 80,
                "is_preview": 0,
                "dash": {
                    "video": [{
                        "id": 80,
                        "baseUrl": "https://upos-sz-mirrorcos.bilivideo.com/pgc-v.m4s",
                        "codecs": "avc1.640028",
                        "mimeType": "video/mp4"
                    }],
                    "audio": [{
                        "id": 30280,
                        "baseUrl": "https://upos-sz-mirrorcos.bilivideo.com/pgc-a.m4s",
                        "codecs": "mp4a.40.2",
                        "mimeType": "audio/mp4"
                    }],
                    "flac": {
                        "display": true,
                        "audio": {
                            "id": 30251,
                            "baseUrl": "https://upos-sz-mirrorcos.bilivideo.com/pgc-flac.m4s",
                            "codecs": "fLaC",
                            "mimeType": "audio/mp4"
                        }
                    },
                    "dolby": {
                        "type": 2,
                        "audio": [{
                            "id": 30250,
                            "baseUrl": "https://upos-sz-mirrorcos.bilivideo.com/pgc-dolby.m4s",
                            "codecs": "ec-3",
                            "mimeType": "audio/mp4"
                        }]
                    }
                }
            }
        })))
        .mount(&server)
        .await;

    // VIP preview ep -> is_preview == 1 + durl progressive stream
    Mock::given(method("GET"))
        .and(path("/pgc/player/web/playurl"))
        .and(query_param("ep_id", "199612"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "quality": 64,
                "is_preview": 1,
                "dash": null,
                "durl": [{
                    "url": "https://upos-sz-mirrorcos.bilivideo.com/vip-preview.mp4",
                    "backup_url": ["https://upos-sz-mirrorhw.bilivideo.com/vip-preview-bk.mp4"]
                }]
            }
        })))
        .mount(&server)
        .await;

    // Region restricted (-10403)
    Mock::given(method("GET"))
        .and(path("/pgc/player/web/playurl"))
        .and(query_param("ep_id", "777777"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -10403,
            "message": "抱歉您所在地区不可观看"
        })))
        .mount(&server)
        .await;

    // Follow add (-401 when guest cookie invalid / 0 when authed)
    Mock::given(method("POST"))
        .and(path("/pgc/web/follow/add"))
        .and(body_string_contains("season_id=24439"))
        .and(body_string_contains("csrf=valid_csrf"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "success",
            "result": { "status": 2 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/pgc/web/follow/del"))
        .and(body_string_contains("season_id=24439"))
        .and(body_string_contains("csrf=expired_csrf"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -401,
            "message": "账号未登录"
        })))
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    let free = guest.get_pgc_play_url(216794, 44308001, 80).await.unwrap();
    assert!(!free.is_preview);
    match free.resolved {
        ResolvedPlayUrl::Dash(streams) => {
            assert_eq!(streams.video.len(), 1);
            assert!(streams.audio.iter().any(|s| s.quality == 30251));
            assert!(!streams.audio.iter().any(|s| s.quality == 30250), "dolby must be ignored");
        }
        other => panic!("expected Dash, got {other:?}"),
    }

    let preview = guest.get_pgc_play_url(199612, 40199612, 80).await.unwrap();
    assert!(preview.is_preview);
    match preview.resolved {
        ResolvedPlayUrl::Progressive(stream) => {
            assert_eq!(stream.quality, 64);
            assert_eq!(stream.url, "https://upos-sz-mirrorcos.bilivideo.com/vip-preview.mp4");
        }
        other => panic!("expected Progressive preview, got {other:?}"),
    }

    let region_err = guest.get_pgc_play_url(777777, 1, 80).await.unwrap_err();
    assert!(matches!(region_err, BilibiliError::Api { code: -10403, ref message } if message.starts_with("PLAYBACK_REGION_RESTRICTED")));

    // Guest follow -> NotAuthenticated without hitting network
    assert!(matches!(guest.pgc_follow(24439, true).await, Err(BilibiliError::NotAuthenticated)));

    // Expired cookie returning -401 -> NotAuthenticated!
    let expired = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=expired; bili_jct=expired_csrf"),
    )
    .unwrap();
    assert!(matches!(
        expired.pgc_follow(24439, false).await,
        Err(BilibiliError::NotAuthenticated)
    ));

    // Authed follow -> Ok(true)
    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=ok; bili_jct=valid_csrf"),
    )
    .unwrap();
    assert!(authed.pgc_follow(24439, true).await.unwrap());
}

#[tokio::test]
async fn cloud_favorites_filters_collected_type_11_degrades_gracefully_and_supports_crud() {
    use wiremock::matchers::{body_string_contains, query_param};
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "10001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [{
                    "id": 1001,
                    "fid": 10,
                    "mid": 10001,
                    "attr": 0,
                    "title": "默认收藏夹",
                    "intro": "自建默认",
                    "media_count": 5
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/collected/list"))
        .and(query_param("up_mid", "10001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [
                    {
                        "id": 2001,
                        "fid": 20,
                        "mid": 88888,
                        "attr": 0,
                        "title": "真实订阅收藏夹",
                        "type": 11,
                        "state": 0,
                        "media_count": 18,
                        "upper": { "name": "音乐策展人" }
                    },
                    {
                        "id": 2002,
                        "fid": 21,
                        "mid": 99999,
                        "attr": 0,
                        "title": "UGC合集空壳必须剔除",
                        "type": 21,
                        "state": 0,
                        "media_count": 30,
                        "upper": { "name": "合集作者" }
                    },
                    {
                        "id": 2003,
                        "fid": 22,
                        "mid": 77777,
                        "attr": 0,
                        "title": "已失效收藏夹",
                        "type": 11,
                        "state": 1,
                        "media_count": 0
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // When rid != None, ONLY created/list-all is called
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list-all"))
        .and(query_param("up_mid", "10001"))
        .and(query_param("rid", "55555"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [{
                    "id": 1001,
                    "fid": 10,
                    "mid": 10001,
                    "attr": 0,
                    "title": "默认收藏夹",
                    "media_count": 5,
                    "fav_state": 1
                }]
            }
        })))
        .mount(&server)
        .await;

    // Degraded collected/list (HTTP 500) must NOT block created/list for mid=10002
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "10002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [{
                    "id": 1002,
                    "fid": 11,
                    "mid": 10002,
                    "attr": 0,
                    "title": "自建收藏夹",
                    "media_count": 3
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/collected/list"))
        .and(query_param("up_mid", "10002"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    // CRUD: create / edit / delete
    Mock::given(method("POST"))
        .and(path("/x/v3/fav/folder/add"))
        .and(body_string_contains("privacy=1"))
        .and(body_string_contains("csrf=csrf_ok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "id": 3001,
                "fid": 30,
                "mid": 10001,
                "attr": 3,
                "title": "新建私密歌单",
                "intro": "深夜独听",
                "media_count": 0
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/v3/fav/folder/edit"))
        .and(body_string_contains("media_id=3001"))
        .and(body_string_contains("privacy=0"))
        .and(body_string_contains("csrf=csrf_ok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "id": 3001,
                "fid": 30,
                "mid": 10001,
                "attr": 2,
                "title": "更新后公开歌单",
                "intro": "已公开",
                "media_count": 0
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/v3/fav/folder/del"))
        .and(body_string_contains("media_ids=3001"))
        .and(body_string_contains("csrf=csrf_ok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": null
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=ok; bili_jct=csrf_ok"),
    )
    .unwrap();

    // Library list: created + ONLY type==11 collected (type==21 & state==1 filtered!)
    let folders = client.cloud_favorite_folders("10001", None).await.unwrap();
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0].ownership, "created");
    assert_eq!(folders[1].id, 2001);
    assert_eq!(folders[1].ownership, "collected");
    assert_eq!(folders[1].owner_name.as_deref(), Some("音乐策展人"));
    assert!(!folders[1].is_default);

    // Picker list (rid != None): strictly created only
    let picker = client.cloud_favorite_folders("10001", Some(55555)).await.unwrap();
    assert_eq!(picker.len(), 1);
    assert_eq!(picker[0].ownership, "created");
    assert!(picker[0].fav_state);

    // Graceful degradation on collected/list 500
    let degraded = client.cloud_favorite_folders("10002", None).await.unwrap();
    assert_eq!(degraded.len(), 1);
    assert_eq!(degraded[0].id, 1002);

    // CRUD + validation
    let created = client
        .cloud_favorite_create("新建私密歌单", Some("深夜独听"), true)
        .await
        .unwrap();
    assert_eq!(created.id, 3001);
    assert!(created.is_private);
    assert!(!created.is_default);
    assert_eq!(created.ownership, "created");

    let edited = client
        .cloud_favorite_edit(3001, "更新后公开歌单", Some("已公开"), false)
        .await
        .unwrap();
    assert_eq!(edited.title, "更新后公开歌单");
    assert!(!edited.is_private);

    client.cloud_favorite_delete(3001).await.unwrap();

    // Validation bounds: empty title / >20 chars / >200 intro rejected client-side
    assert!(client.cloud_favorite_create("   ", None, false).await.is_err());
    assert!(client.cloud_favorite_create(&"名".repeat(21), None, false).await.is_err());
    assert!(client.cloud_favorite_create("合规标题", Some(&"简".repeat(201)), false).await.is_err());
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili PGC endpoints for Sprint 15 verification"]
async fn live_smoke_sprint15_pgc_real_bilibili_readonly() {
    let client = BilibiliClient::new().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    // 1. Free documentary season ss24439 & ep216794 (《人生一串》)
    let ss_detail = client.get_video_detail("ss24439", &signer).await.unwrap();
    let ss_pgc = ss_detail.pgc.as_ref().expect("ss24439 should return PgcMeta");
    assert_eq!(ss_pgc.season_id, 24439);
    assert!(
        (600_000..=7_200_000).contains(&ss_detail.summary.duration_ms),
        "duration_ms must be in milliseconds (not *1000), got {}",
        ss_detail.summary.duration_ms
    );

    let ep_detail = client.get_video_detail("ep216794", &signer).await.unwrap();
    let ep_pgc = ep_detail.pgc.as_ref().expect("ep216794 should return PgcMeta");
    assert_eq!(ep_pgc.ep_id, 216794);
    assert_eq!(ep_pgc.season_id, 24439);
    let ep_cid = ep_detail.parts[0].cid;
    let free_play = client.get_pgc_play_url(216794, ep_cid, 80).await.unwrap();
    assert!(!free_play.is_preview, "ep216794 is a free documentary episode");

    // 2. BV redirect preserves original bvid for cover transition animation!
    let bv_detail = client.get_video_detail("BV16s411j727", &signer).await.unwrap();
    assert_eq!(bv_detail.summary.bvid, "BV16s411j727");
    assert_eq!(bv_detail.pgc.as_ref().unwrap().ep_id, 216794);

    // 3. VIP episode ep199612 returns is_preview == true without login
    let vip_detail = client.get_video_detail("ep199612", &signer).await.unwrap();
    let vip_cid = vip_detail.parts[0].cid;
    let vip_play = client.get_pgc_play_url(199612, vip_cid, 80).await.unwrap();
    assert!(vip_play.is_preview, "unauthenticated ep199612 should be VIP preview");
}


#[tokio::test]
async fn search_pgc_strips_html_entities_splits_styles_and_falls_back_on_v_voucher() {
    use wiremock::matchers::{header, query_param};
    let server = MockServer::start().await;

    // 1. Seed buvid3 spi
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "MOCK-BUVID3-S16", "b_4": "MOCK-BUVID4-S16" }
        })))
        .mount(&server)
        .await;

    // 2. WBI search returns v_voucher risk control with empty result -> triggers automatic fallback!
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "media_bangumi"))
        .and(header("referer", "https://search.bilibili.com/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "v_voucher": "voucher_mock_12345",
                "numResults": 0,
                "numPages": 0,
                "result": []
            }
        })))
        .mount(&server)
        .await;

    // 3. Fallback /x/web-interface/search/type returns full PGC results with <em> HTML & entities
    Mock::given(method("GET"))
        .and(path("/x/web-interface/search/type"))
        .and(query_param("search_type", "media_bangumi"))
        .and(query_param("keyword", "凡人"))
        .and(header("referer", "https://search.bilibili.com/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 25,
                "numPages": 2,
                "result": [
                    {
                        "season_id": 28747,
                        "media_id": 28229233,
                        "title": "<em class=\"keyword\">凡人</em>修仙传 &amp; &#39;序章&#39;",
                        "org_title": "<em>Mortals</em> &quot;Journey&quot;",
                        "cover": "//i0.hdslb.com/bfs/bangumi/fanren.jpg",
                        "season_type": 4,
                        "season_type_name": "国创",
                        "areas": "中国大陆",
                        "styles": "小说改/玄幻/热血/励志",
                        "pubtime": 1595692800,
                        "index_show": "更新至第120话",
                        "ep_size": 120,
                        "media_score": { "score": 9.7, "user_count": 280000 },
                        "desc": "看&lt;em&gt;韩立&lt;/em&gt;步步为营",
                        "badges": [{ "text": "出品" }]
                    },
                    {
                        "season_id": 0,
                        "title": "无效零ID需过滤"
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf8b70ac45",
    );
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    // Invalid search_type rejected cleanly
    assert!(client.search_pgc("凡人", "video", 1, &signer).await.is_err());

    let page = client
        .search_pgc("凡人", "media_bangumi", 1, &signer)
        .await
        .unwrap();
    assert_eq!(page.search_type, "media_bangumi");
    assert_eq!(page.total, 25);
    assert!(page.has_more);
    assert_eq!(page.items.len(), 1);
    let item = &page.items[0];
    assert_eq!(item.season_id, 28747);
    assert_eq!(item.title, "凡人修仙传 & '序章'");
    assert!(!item.title.contains('<'));
    assert_eq!(item.org_title, "Mortals \"Journey\"");
    assert_eq!(item.cover_url, "https://i0.hdslb.com/bfs/bangumi/fanren.jpg");
    assert_eq!(item.styles, vec!["小说改", "玄幻"]);
    assert_eq!(item.score.as_deref(), Some("9.7"));
    assert_eq!(item.score_users, 280000);
    assert_eq!(item.badge.as_deref(), Some("出品"));
    assert_eq!(item.desc, "看<em>韩立</em>步步为营");
}

#[tokio::test]
async fn resolve_short_link_enforces_full_ssrf_matrix_and_cleans_tracking_params() {
    use miaobb_native_core::infrastructure::bilibili::{
        BilibiliError, classify_bilibili_url, validate_hop_url, validate_short_link_entry,
    };

    // 1. Production SSRF rejection matrix (zero network requests!)
    let prod = BilibiliClient::new().unwrap();
    let bad_urls = [
        "https://b23.tv@evil.com/abc",
        "https://user:pass@b23.tv/abc",
        "https://b23.tv.evil.com/abc",
        "https://evilb23.tv/abc",
        "http://127.0.0.1/abc",
        "http://[::1]/abc",
        "http://localhost/abc",
        "https://b23.tv:8443/abc",
        "ftp://b23.tv/abc",
        "https://www.bilibili.com/video/BV16s411j727",
    ];
    for bad in bad_urls {
        let err = prod.resolve_short_link(bad).await.unwrap_err();
        assert!(
            matches!(err, BilibiliError::InvalidShortLink(_)),
            "expected InvalidShortLink for {bad}, got {err:?}"
        );
    }

    // Production entry & hop validators allow exact hosts
    assert!(validate_short_link_entry(&reqwest::Url::parse("https://b23.tv/abc").unwrap()).is_ok());
    assert!(validate_short_link_entry(&reqwest::Url::parse("https://www.b23.tv/abc").unwrap()).is_ok());
    assert!(validate_short_link_entry(&reqwest::Url::parse("https://bili2233.cn/abc").unwrap()).is_ok());
    assert!(validate_hop_url(&reqwest::Url::parse("https://www.bilibili.com/video/BV16s411j727").unwrap()).is_ok());
    assert!(validate_hop_url(&reqwest::Url::parse("https://live.bilibili.com/12345").unwrap()).is_ok());
    assert!(validate_hop_url(&reqwest::Url::parse("https://space.bilibili.com/946974").unwrap()).is_ok());
    assert!(validate_hop_url(&reqwest::Url::parse("https://bilibili.com.evil.com/x").unwrap()).is_err());

    // 2. Wiremock multi-hop redirect + HEAD 405 -> GET fallback + mid-chain SSRF block + >3 hops block
    let server = MockServer::start().await;
    // Hop 1: HEAD returns 405 -> falls back to GET -> 302 to Hop 2
    Mock::given(method("HEAD"))
        .and(path("/s1"))
        .respond_with(ResponseTemplate::new(405))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/s1"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", format!("{}/s2", server.uri())),
        )
        .mount(&server)
        .await;
    // Hop 2: HEAD returns 302 to final bilibili video with tracking params + p + t=1m23s
    Mock::given(method("HEAD"))
        .and(path("/s2"))
        .respond_with(ResponseTemplate::new(302).insert_header(
            "location",
            "https://www.bilibili.com/video/BV16s411j727?p=2&t=1m23s&vd_source=secret&spm_id_from=333",
        ))
        .mount(&server)
        .await;

    // Mid-chain SSRF hop to external domain MUST be blocked
    Mock::given(method("HEAD"))
        .and(path("/evil-hop"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", "https://evil.example.com/phish"),
        )
        .mount(&server)
        .await;

    // >3 hops loop MUST be blocked
    Mock::given(method("HEAD"))
        .and(path("/loop"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", format!("{}/loop", server.uri())),
        )
        .mount(&server)
        .await;

    let test_client = BilibiliClient::for_test(server.uri()).unwrap();
    let resolved = test_client
        .resolve_short_link(&format!("{}/s1", server.uri()))
        .await
        .unwrap();
    assert_eq!(resolved.target_kind, "video");
    assert_eq!(resolved.video_id.as_deref(), Some("BV16s411j727"));
    assert_eq!(resolved.page, Some(2));
    assert_eq!(resolved.start_seconds, Some(83));
    assert_eq!(
        resolved.resolved_url,
        "https://www.bilibili.com/video/BV16s411j727?p=2&t=83"
    );
    assert!(!resolved.resolved_url.contains("vd_source"));
    assert!(!resolved.resolved_url.contains("spm_id_from"));

    let evil_err = test_client
        .resolve_short_link(&format!("{}/evil-hop", server.uri()))
        .await
        .unwrap_err();
    assert!(matches!(evil_err, BilibiliError::InvalidShortLink(_)));

    let loop_err = test_client
        .resolve_short_link(&format!("{}/loop", server.uri()))
        .await
        .unwrap_err();
    assert!(matches!(loop_err, BilibiliError::InvalidShortLink(_)));

    // 3. classify_bilibili_url covers PGC ep/ss, live, space, cheese unsupported
    let ep = classify_bilibili_url(
        &reqwest::Url::parse("https://www.bilibili.com/bangumi/play/ep216794?t=42&share_source=copy").unwrap(),
    );
    assert_eq!(ep.target_kind, "pgc");
    assert_eq!(ep.ep_id, Some(216794));
    assert_eq!(ep.start_seconds, Some(42));
    assert_eq!(ep.resolved_url, "https://www.bilibili.com/bangumi/play/ep216794?t=42");

    let ss = classify_bilibili_url(
        &reqwest::Url::parse("https://m.bilibili.com/bangumi/play/ss24439?vd_source=x").unwrap(),
    );
    assert_eq!(ss.target_kind, "pgc");
    assert_eq!(ss.season_id, Some(24439));

    let live = classify_bilibili_url(
        &reqwest::Url::parse("https://live.bilibili.com/h5/12345?broadcast_type=0").unwrap(),
    );
    assert_eq!(live.target_kind, "live");
    assert_eq!(live.room_id, Some(12345));

    let space = classify_bilibili_url(
        &reqwest::Url::parse("https://space.bilibili.com/946974/dynamic").unwrap(),
    );
    assert_eq!(space.target_kind, "space");
    assert_eq!(space.mid.as_deref(), Some("946974"));

    let cheese = classify_bilibili_url(
        &reqwest::Url::parse("https://www.bilibili.com/cheese/play/ep12345").unwrap(),
    );
    assert_eq!(cheese.target_kind, "unsupported");
}

#[tokio::test]
async fn pgc_follow_list_parses_areas_objects_progress_and_validates_type() {
    use wiremock::matchers::{header, query_param};
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/space/bangumi/follow/list"))
        .and(query_param("vmid", "10001"))
        .and(query_param("type", "1"))
        .and(query_param("pn", "1"))
        .and(query_param("ps", "15"))
        .and(header("referer", "https://space.bilibili.com/10001/bangumi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "total": 20,
                "list": [
                    {
                        "season_id": 28747,
                        "media_id": 28229233,
                        "title": "凡人修仙传",
                        "cover": "http://i0.hdslb.com/bfs/bangumi/fanren.jpg",
                        "season_type": 4,
                        "season_type_name": "国创",
                        "areas": [{ "id": 1, "name": "中国大陆" }],
                        "badge": "出品",
                        "is_finish": 0,
                        "total_count": -1,
                        "new_ep": { "index_show": "更新至第284话" },
                        "progress": "看到第120话 08:15",
                        "first_ep_info": { "id": 333111 }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(client.pgc_follow_list("10001", 3, 1, 15).await.is_err());

    let page = client.pgc_follow_list("10001", 1, 1, 15).await.unwrap();
    assert_eq!(page.follow_type, 1);
    assert_eq!(page.total, 20);
    assert!(page.has_more);
    assert_eq!(page.items.len(), 1);
    let item = &page.items[0];
    assert_eq!(item.season_id, 28747);
    assert_eq!(item.cover_url, "https://i0.hdslb.com/bfs/bangumi/fanren.jpg");
    assert_eq!(item.areas, vec!["中国大陆"]);
    assert_eq!(item.badge.as_deref(), Some("出品"));
    assert!(!item.is_finish);
    assert_eq!(item.total_count, -1);
    assert_eq!(item.index_show, "更新至第284话");
    assert_eq!(item.progress, "看到第120话 08:15");
    assert_eq!(item.first_ep_id, Some(333111));
}

#[tokio::test]
async fn dynamic_basic_comment_metadata_and_64bit_snowflake_typed_comments() {
    use wiremock::matchers::{body_string_contains, query_param};
    let server = MockServer::start().await;
    let snowflake_oid_str = "1029384756192837465";
    let snowflake_oid: u64 = snowflake_oid_str.parse().unwrap();

    // Dynamic feed with basic.comment_id_str (19-digit snowflake!) & basic.comment_type
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": false,
                "offset": "",
                "items": [
                    {
                        "id_str": snowflake_oid_str,
                        "type": "DYNAMIC_TYPE_FORWARD",
                        "basic": {
                            "comment_id_str": snowflake_oid_str,
                            "comment_type": 17
                        },
                        "modules": {
                            "module_author": { "mid": 1001, "name": "作者", "face": "https://i0.hdslb.com/a.jpg", "pub_ts": 1700000000, "pub_time": "1分钟前" },
                            "module_dynamic": { "desc": { "text": "转发这条动态", "rich_text_nodes": [] } },
                            "module_stat": { "comment": { "count": 5 }, "forward": { "count": 1 }, "like": { "count": 9, "status": false } }
                        },
                        "orig": {
                            "id_str": "888888",
                            "type": "DYNAMIC_TYPE_WORD",
                            "modules": {
                                "module_author": { "mid": 2002, "name": "原作者", "face": "" },
                                "module_dynamic": { "desc": { "text": "原文内容", "rich_text_nodes": [] } }
                            }
                        }
                    },
                    {
                        "id_str": "1029384756192837466",
                        "type": "DYNAMIC_TYPE_WORD",
                        "modules": {
                            "module_author": { "mid": 1001, "name": "作者", "face": "https://i0.hdslb.com/a.jpg", "pub_ts": 1700000000, "pub_time": "2分钟前" },
                            "module_dynamic": { "desc": { "text": "无 basic 兜底纯文字动态", "rich_text_nodes": [] } },
                            "module_stat": { "comment": { "count": 2 } }
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // Typed comments (type=17, 19-digit oid!)
    Mock::given(method("GET"))
        .and(path("/x/v2/reply/main"))
        .and(query_param("oid", snowflake_oid_str))
        .and(query_param("type", "17"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "all_count": 1, "next": 0, "is_end": true },
                "replies": [{
                    "rpid": 555001,
                    "root": 0,
                    "parent": 0,
                    "ctime": 1700000100,
                    "like": 7,
                    "action": 0,
                    "rcount": 1,
                    "member": { "mid": "2002", "uname": "评论者", "avatar": "https://i0.hdslb.com/c.jpg", "level_info": { "current_level": 5 } },
                    "content": { "message": "动态评论精确命中19位雪花ID！" }
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/v2/reply/reply"))
        .and(query_param("oid", snowflake_oid_str))
        .and(query_param("type", "17"))
        .and(query_param("root", "555001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "page": { "count": 1 },
                "replies": [{
                    "rpid": 555002,
                    "root": 555001,
                    "parent": 555001,
                    "ctime": 1700000200,
                    "like": 1,
                    "member": { "mid": "3003", "uname": "回复者", "avatar": "https://i0.hdslb.com/r.jpg" },
                    "content": { "message": "楼中楼回复" }
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/v2/reply/add"))
        .and(body_string_contains(&format!("oid={snowflake_oid_str}")))
        .and(body_string_contains("type=17"))
        .and(body_string_contains("csrf=s16_csrf"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "rpid": 555999 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/v2/reply/action"))
        .and(body_string_contains(&format!("oid={snowflake_oid_str}")))
        .and(body_string_contains("type=17"))
        .and(body_string_contains("rpid=555001"))
        .and(body_string_contains("action=1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": null
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/v2/reply/del"))
        .and(body_string_contains(&format!("oid={snowflake_oid_str}")))
        .and(body_string_contains("type=17"))
        .and(body_string_contains("rpid=555999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": null
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=ok; bili_jct=s16_csrf"),
    )
    .unwrap();

    // 1. Dynamic feed extracts basic.comment_id_str + comment_type & falls back for word dynamic
    let dyn_page = client.following_dynamic_feed("all", None, None).await.unwrap();
    assert_eq!(dyn_page.items.len(), 2);
    assert_eq!(dyn_page.items[0].comment_id_str.as_deref(), Some(snowflake_oid_str));
    assert_eq!(dyn_page.items[0].comment_type, Some(17));
    assert_eq!(dyn_page.items[1].comment_id_str.as_deref(), Some("1029384756192837466"));
    assert_eq!(dyn_page.items[1].comment_type, Some(17));

    // 2. All 5 typed comment endpoints preserve full 64-bit snowflake oid & type=17
    let list = client
        .comments_main_typed(snowflake_oid, 17, "hot", 0, None)
        .await
        .unwrap();
    assert_eq!(list.oid_str, snowflake_oid_str);
    assert_eq!(list.reply_type, 17);
    assert_eq!(list.items.len(), 1);
    assert_eq!(list.items[0].rpid, 555001);

    let replies = client
        .comments_replies_typed(snowflake_oid, 17, 555001, 1, 10)
        .await
        .unwrap();
    assert_eq!(replies.items.len(), 1);
    assert_eq!(replies.items[0].rpid, 555002);

    let posted = client
        .post_comment_typed(snowflake_oid, 17, "测试动态发评", None, None)
        .await
        .unwrap();
    assert_eq!(posted.rpid, 555999);

    client
        .like_comment_typed(snowflake_oid, 17, 555001, true)
        .await
        .unwrap();
    client
        .delete_comment_typed(snowflake_oid, 17, 555999)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili PGC search endpoints for Sprint 16 verification"]
async fn live_smoke_sprint16_search_pgc_real_bilibili_readonly() {
    let client = BilibiliClient::new().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    let ft = client
        .search_pgc("人生一串", "media_ft", 1, &signer)
        .await
        .unwrap();
    assert!(
        !ft.items.is_empty(),
        "live search_pgc(人生一串, media_ft) should return real items"
    );
    for item in &ft.items {
        assert!(!item.title.contains("<em"), "HTML tag leaked in title: {}", item.title);
        assert!(!item.title.contains("</em>"), "HTML tag leaked in title: {}", item.title);
    }

    let bangumi = client
        .search_pgc("三体", "media_bangumi", 1, &signer)
        .await
        .unwrap();
    assert!(
        !bangumi.items.is_empty(),
        "live search_pgc(三体, media_bangumi) should return real items"
    );
    for item in &bangumi.items {
        assert!(!item.title.contains("<em"), "HTML tag leaked in title: {}", item.title);
        assert!(!item.title.contains("</em>"), "HTML tag leaked in title: {}", item.title);
    }
}


#[tokio::test]
async fn cloud_history_full_types_cursor_backfill_search_kid_clear_and_shadow() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_string_contains, query_param, query_param_is_missing};

    let server = MockServer::start().await;

    // 1. Full-type `all` with archive + pgc + live + unsupported article/cheese
    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/cursor"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "max": 77001, "view_at": 1700000100, "business": "live" },
                "list": [
                    {
                        "title": "专栏文章跳过",
                        "history": { "oid": 11, "business": "article" }
                    },
                    {
                        "title": "B站课堂跳过",
                        "history": { "oid": 12, "business": "cheese" }
                    },
                    {
                        "title": "普通视频历史",
                        "cover": "//i0.hdslb.com/a.jpg",
                        "author_name": "UP主A",
                        "author_mid": 1001,
                        "duration": 120,
                        "progress": 60,
                        "view_at": 1700000300,
                        "kid": "archive_55001",
                        "history": { "oid": 55001, "bvid": "BV1S17ARCH1", "cid": 8801, "business": "archive" }
                    },
                    {
                        "title": "人生一串",
                        "covers": ["//i0.hdslb.com/pgc.jpg"],
                        "author_name": "哔哩哔哩纪录片",
                        "duration": 1869,
                        "progress": 300,
                        "view_at": 1700000200,
                        "badge": "纪录片",
                        "show_title": "第1集 无肉不欢",
                        "kid": "pgc_24439",
                        "history": { "oid": 24439, "epid": 216794, "cid": 44308001, "business": "pgc" }
                    },
                    {
                        "title": "深夜钢琴直播",
                        "cover": "//i0.hdslb.com/live.jpg",
                        "author_name": "钢琴主播",
                        "author_mid": 2002,
                        "view_at": 1700000150,
                        "live_status": 1,
                        "kid": "live_22637261",
                        "history": { "oid": 22637261, "business": "live" }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // 2. Auto-backfill for `pgc`: page 1 returns only archive, page 2 (via cursor) returns pgc!
    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/cursor"))
        .and(query_param("type", "archive"))
        .and(query_param("business", "pgc"))
        .and(query_param_is_missing("max"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "max": 9001, "view_at": 1700001000, "business": "archive" },
                "list": [{
                    "title": "被过滤的视频",
                    "history": { "oid": 9001, "bvid": "BV1FILTERED", "business": "archive" }
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/cursor"))
        .and(query_param("type", "archive"))
        .and(query_param("max", "9001"))
        .and(query_param("view_at", "1700001000"))
        .and(query_param("business", "archive"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "max": 9002, "view_at": 1700000900, "business": "pgc" },
                "list": [{
                    "title": "人生一串",
                    "cover": "https://i0.hdslb.com/pgc2.jpg",
                    "duration": 1800,
                    "progress": 600,
                    "view_at": 1700000900,
                    "history": { "oid": 24439, "epid": 216794, "cid": 44308001, "business": "pgc" }
                }]
            }
        })))
        .mount(&server)
        .await;

    // 3. Server-side cloud history search with <em> tags
    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/search"))
        .and(query_param("keyword", "人生"))
        .and(query_param("pn", "1"))
        .and(query_param("business", "pgc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": false,
                "list": [{
                    "title": "<em class=\"keyword\">人生</em>一串 &amp; 烧烤",
                    "cover": "//i0.hdslb.com/pgc-s.jpg",
                    "duration": 1869,
                    "progress": 100,
                    "view_at": 1700000800,
                    "history": { "oid": 24439, "epid": 216794, "business": "pgc" }
                }]
            }
        })))
        .mount(&server)
        .await;

    // 4. kid delete + clear + shadow get/set
    Mock::given(method("POST"))
        .and(path("/x/v2/history/delete"))
        .and(body_string_contains("kid=live_22637261"))
        .and(body_string_contains("csrf=jct-s17"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/history/clear"))
        .and(body_string_contains("csrf=jct-s17"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/v2/history/shadow"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0, "data": true })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/x/v2/history/shadow/set"))
        .and(body_string_contains("switch=true"))
        .and(body_string_contains("csrf=jct-s17"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "code": 0 })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s17; bili_jct=jct-s17"),
    )
    .unwrap();

    // Full-type list preserves cursor_business & drops article/cheese
    let all_page = authed
        .cloud_history_list_filtered("all", None, None, None, 20)
        .await
        .unwrap();
    assert_eq!(all_page.items.len(), 3);
    assert_eq!(all_page.cursor_business, "live");
    assert_eq!(all_page.max, 77001);
    assert!(all_page.has_more);
    assert_eq!(all_page.items[0].business, "archive");
    assert_eq!(all_page.items[0].kid, "archive_55001");
    assert_eq!(all_page.items[1].business, "pgc");
    assert_eq!(all_page.items[1].video_id, "ep216794");
    assert_eq!(all_page.items[1].ep_id, Some(216794));
    assert_eq!(all_page.items[1].season_id, Some(24439));
    assert_eq!(all_page.items[1].show_title.as_deref(), Some("第1集 无肉不欢"));
    assert_eq!(all_page.items[1].cover_url, "https://i0.hdslb.com/pgc.jpg");
    assert_eq!(all_page.items[2].business, "live");
    assert_eq!(all_page.items[2].room_id, Some(22637261));
    assert_eq!(all_page.items[2].live_status, Some(1));
    assert_eq!(all_page.items[2].kid, "live_22637261");

    // Auto-backfill skipped archive-only page 1 and fetched pgc on page 2
    let pgc_page = authed
        .cloud_history_list_filtered("pgc", None, None, None, 20)
        .await
        .unwrap();
    assert_eq!(pgc_page.items.len(), 1);
    assert_eq!(pgc_page.items[0].ep_id, Some(216794));
    assert_eq!(pgc_page.max, 9002);
    assert_eq!(pgc_page.cursor_business, "pgc");

    // Search cleans HTML tags & entities
    let search_res = authed.cloud_history_search("人生", "pgc", 1, 20).await.unwrap();
    assert_eq!(search_res.items.len(), 1);
    assert_eq!(search_res.items[0].title, "人生一串 & 烧烤");
    assert!(!search_res.items[0].title.contains("<em"));

    // kid remove validates format
    assert!(matches!(
        authed.cloud_history_remove_kid("article_123").await,
        Err(BilibiliError::InvalidInput(_))
    ));
    authed.cloud_history_remove_kid("live_22637261").await.unwrap();
    authed.cloud_history_clear().await.unwrap();
    assert!(authed.cloud_history_shadow_get().await.unwrap());
    assert!(authed.cloud_history_shadow_set(true).await.unwrap());
}

#[tokio::test]
async fn search_live_rooms_v_voucher_fallback_array_and_object_html_clean_and_live_areas_honesty() {
    use wiremock::matchers::{header, query_param};
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "MOCK-BUVID3-S17", "b_4": "MOCK-BUVID4-S17" }
        })))
        .mount(&server)
        .await;

    // 1. WBI returns v_voucher -> auto fallback to non-WBI Array result
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "live_room"))
        .and(query_param("keyword", "虚拟"))
        .and(header("referer", "https://search.bilibili.com/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "v_voucher": "voucher_live_001", "numResults": 0, "result": [] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/search/type"))
        .and(query_param("search_type", "live_room"))
        .and(query_param("keyword", "虚拟"))
        .and(header("referer", "https://search.bilibili.com/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 42,
                "numPages": 3,
                "result": [{
                    "roomid": 22637261,
                    "uid": 946974,
                    "title": "<em class=\"keyword\">虚拟</em>夜谈 &amp; 歌回",
                    "uname": "<em>星夜</em>主播",
                    "uface": "//i0.hdslb.com/bfs/face/live.jpg",
                    "user_cover": "//i0.hdslb.com/bfs/live/cover.jpg",
                    "online": 18500,
                    "cate_name": "<em class=\"keyword\">虚拟</em>日常",
                    "live_status": 1
                }]
            }
        })))
        .mount(&server)
        .await;

    // 2. Object `{ live_room: [...] }` result compatibility
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "live_room"))
        .and(query_param("keyword", "obj"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "numPages": 1,
                "result": {
                    "live_room": [{
                        "roomid": 888999,
                        "uid": 10086,
                        "title": "对象格式<em>直播</em>",
                        "uname": "测试主播",
                        "uface": "//i0.hdslb.com/face2.jpg",
                        "cover": "//i0.hdslb.com/cover2.jpg",
                        "online": 1200,
                        "cate_name": "音乐",
                        "live_status": 0
                    }]
                }
            }
        })))
        .mount(&server)
        .await;

    // 3. Official parent areas (expect 1 call due to 30m cache!)
    Mock::given(method("GET"))
        .and(path("/xlive/web-interface/v1/index/getWebAreaList"))
        .and(query_param("source_id", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "data": [
                    { "id": 1, "name": "娱乐" },
                    { "id": 2, "name": "网游" },
                    { "id": 9, "name": "虚拟主播" }
                ]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    // 4. Area 9 succeeds with `has_more: null`; Area 2 fails 500 and MUST NOT fall back to getMoreRecList!
    Mock::given(method("GET"))
        .and(path("/room/v3/area/getRoomList"))
        .and(query_param("parent_area_id", "9"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": null,
                "list": [{
                    "roomid": 90001,
                    "uid": 777,
                    "title": "虚拟分区直播间",
                    "uname": "虚拟主播A",
                    "face": "//i0.hdslb.com/v-face.jpg",
                    "cover": "//i0.hdslb.com/v-cover.jpg",
                    "online": 9900,
                    "area_name": "虚拟日常",
                    "parent_name": "虚拟主播"
                }]
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/room/v3/area/getRoomList"))
        .and(query_param("parent_area_id", "2"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/xlive/web-interface/v1/webMain/getMoreRecList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "recommend_room_list": [{ "roomid": 111, "title": "不应混入的全站推荐" }] }
        })))
        .expect(0)
        .mount(&server)
        .await;

    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf8b70ac45",
    );
    let client = BilibiliClient::for_test(server.uri()).unwrap();

    let live_res = client.search_live_rooms("虚拟", 1, &signer).await.unwrap();
    assert_eq!(live_res.total, 42);
    assert!(live_res.has_more);
    assert_eq!(live_res.items.len(), 1);
    assert_eq!(live_res.items[0].title, "虚拟夜谈 & 歌回");
    assert_eq!(live_res.items[0].uname, "星夜主播");
    assert_eq!(live_res.items[0].cate_name, "虚拟日常");
    assert_eq!(live_res.items[0].avatar_url, "https://i0.hdslb.com/bfs/face/live.jpg");
    assert_eq!(live_res.items[0].cover_url, "https://i0.hdslb.com/bfs/live/cover.jpg");

    let obj_res = client.search_live_rooms("obj", 1, &signer).await.unwrap();
    assert_eq!(obj_res.items.len(), 1);
    assert_eq!(obj_res.items[0].room_id, 888999);
    assert_eq!(obj_res.items[0].title, "对象格式直播");
    assert_eq!(obj_res.items[0].live_status, 0);

    // live_areas caches across 2 calls
    let areas1 = client.live_areas().await.unwrap();
    let areas2 = client.live_areas().await.unwrap();
    assert_eq!(areas1.len(), 3);
    assert_eq!(areas1, areas2);

    // Area 9 handles has_more: null cleanly
    let area9 = client.live_popular_by_area(1, 9).await.unwrap();
    assert_eq!(area9.items.len(), 1);
    assert_eq!(area9.items[0].parent_area_name, "虚拟主播");
    assert!(!area9.has_more);

    // Area 2 error MUST NOT silently fallback to getMoreRecList (expect(0) enforces this!)
    assert!(client.live_popular_by_area(1, 2).await.is_err());
}

#[tokio::test]
async fn space_relations_followings_followers_search_name_and_privacy_codes() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::query_param;
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/relation/followings"))
        .and(query_param("vmid", "10001"))
        .and(query_param("pn", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "total": 2,
                "list": [
                    { "mid": 2001, "uname": "互关好友", "face": "//i0.hdslb.com/f1.jpg", "sign": "hi", "attribute": 6, "mtime": 1700000010 },
                    { "mid": 2002, "uname": "单向关注", "face": "//i0.hdslb.com/f2.jpg", "sign": "yo", "attribute": 2, "mtime": 1700000005 }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/relation/followings/search"))
        .and(query_param("vmid", "10001"))
        .and(query_param("name", "好友"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "total": 1,
                "list": [
                    { "mid": 2001, "uname": "互关好友", "face": "https://i0.hdslb.com/f1.jpg", "sign": "hi", "attribute": 6, "mtime": 1700000010 }
                ]
            }
        })))
        .mount(&server)
        .await;

    // 22115 privacy hidden
    Mock::given(method("GET"))
        .and(path("/x/relation/followings"))
        .and(query_param("vmid", "999999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 22115,
            "message": "用户已设置隐私，无法查看"
        })))
        .mount(&server)
        .await;

    // 22007 limited to 5 pages
    Mock::given(method("GET"))
        .and(path("/x/relation/followers"))
        .and(query_param("vmid", "888888"))
        .and(query_param("pn", "6"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 22007,
            "message": "只支持查看前5页"
        })))
        .mount(&server)
        .await;

    // Guest -352 -> NotAuthenticated
    Mock::given(method("GET"))
        .and(path("/x/relation/followers"))
        .and(query_param("vmid", "777777"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -352,
            "message": "风控校验失败"
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s17; bili_jct=jct-s17"),
    )
    .unwrap();
    let guest = BilibiliClient::for_test(server.uri()).unwrap();

    let followings = authed.space_followings("10001", 1, 20, None).await.unwrap();
    assert_eq!(followings.items.len(), 2);
    assert!(followings.items[0].following && followings.items[0].mutual);
    assert!(followings.items[1].following && !followings.items[1].mutual);
    assert_eq!(followings.items[0].avatar_url, "https://i0.hdslb.com/f1.jpg");

    let searched = authed
        .space_followings("10001", 1, 20, Some("好友"))
        .await
        .unwrap();
    assert_eq!(searched.items.len(), 1);
    assert_eq!(searched.items[0].mid, "2001");

    let hidden = authed.space_followings("999999", 1, 20, None).await.unwrap();
    assert!(hidden.privacy_hidden);
    assert!(!hidden.has_more);

    let limited = authed.space_followers("888888", 6, 20).await.unwrap();
    assert!(limited.limited_by_privacy);
    assert!(!limited.has_more);

    assert!(matches!(
        guest.space_followers("777777", 1, 20).await,
        Err(BilibiliError::NotAuthenticated)
    ));
}

#[tokio::test]
async fn cloud_history_real_integer_kid_null_covers_and_numeric_has_more_deserialize_cleanly() {
    use serde_json::json;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/cursor"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "0",
            "data": {
                "cursor": {
                    "max": 21452505,
                    "view_at": 1730000100,
                    "business": "live",
                    "ps": 20
                },
                "list": [
                    {
                        "title": "真机实测投稿视频",
                        "cover": null,
                        "covers": [null, "//i0.hdslb.com/a.jpg"],
                        "author_name": "今春杪",
                        "author_mid": 40870994,
                        "duration": 240,
                        "progress": 60,
                        "view_at": 1730000300,
                        "badge": null,
                        "show_title": null,
                        "live_status": null,
                        "kid": 1145141919,
                        "history": {
                            "oid": 1145141919,
                            "epid": 0,
                            "bvid": "BV1RealKid001",
                            "cid": 555001,
                            "business": "archive"
                        }
                    },
                    {
                        "title": "人生一串",
                        "cover": null,
                        "covers": ["//i0.hdslb.com/pgc.jpg"],
                        "author_name": null,
                        "author_mid": 0,
                        "duration": 1800,
                        "progress": -1,
                        "view_at": 1730000200,
                        "badge": "纪录片",
                        "show_title": "第1集",
                        "live_status": 0,
                        "kid": 24439,
                        "history": {
                            "oid": 24439,
                            "epid": 216794,
                            "bvid": "",
                            "cid": 99001,
                            "business": "pgc"
                        }
                    },
                    {
                        "title": "深夜音乐直播间",
                        "cover": "//i0.hdslb.com/live.jpg",
                        "covers": null,
                        "author_name": "现场主播",
                        "author_mid": 10001,
                        "duration": 0,
                        "progress": 0,
                        "view_at": 1730000100,
                        "badge": "直播",
                        "show_title": "",
                        "live_status": 1,
                        "kid": 21452505,
                        "history": {
                            "oid": 21452505,
                            "epid": 0,
                            "bvid": "",
                            "cid": 0,
                            "business": "live"
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/history/search"))
        .and(query_param("keyword", "音乐"))
        .and(query_param("pn", "1"))
        .and(query_param("business", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "0",
            "data": {
                "has_more": 1,
                "page": { "pn": 1, "ps": 20, "total": 42 },
                "list": [
                    {
                        "title": "深夜<em class=\"keyword\">音乐</em>现场 &amp; 不插电",
                        "cover": null,
                        "covers": [null, "//i0.hdslb.com/search_hit.jpg"],
                        "author_name": "音乐现场",
                        "author_mid": 10001,
                        "duration": 300,
                        "progress": 120,
                        "view_at": 1730000400,
                        "badge": null,
                        "show_title": null,
                        "live_status": 0,
                        "kid": 1145141919,
                        "history": {
                            "oid": 1145141919,
                            "epid": 0,
                            "bvid": "BV1RealKid001",
                            "cid": 555001,
                            "business": "archive"
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=demo; bili_jct=csrf_tok; DedeUserID=40870994"),
    )
    .unwrap();

    let cursor_page = authed
        .cloud_history_list_filtered("all", None, None, None, 20)
        .await
        .unwrap();
    assert_eq!(cursor_page.items.len(), 3);
    assert_eq!(cursor_page.items[0].business, "archive");
    assert_eq!(cursor_page.items[0].kid, "archive_1145141919");
    assert_eq!(cursor_page.items[0].cover_url, "https://i0.hdslb.com/a.jpg");
    assert_eq!(cursor_page.items[1].business, "pgc");
    assert_eq!(cursor_page.items[1].kid, "pgc_24439");
    assert_eq!(cursor_page.items[1].video_id, "ep216794");
    assert!(cursor_page.items[1].finished);
    assert_eq!(cursor_page.items[2].business, "live");
    assert_eq!(cursor_page.items[2].kid, "live_21452505");
    assert_eq!(cursor_page.items[2].room_id, Some(21452505));

    let search_page = authed
        .cloud_history_search("音乐", "all", 1, 20)
        .await
        .unwrap();
    assert!(search_page.has_more);
    assert_eq!(search_page.items.len(), 1);
    assert_eq!(search_page.items[0].kid, "archive_1145141919");
    assert_eq!(search_page.items[0].title, "深夜音乐现场 & 不插电");
    assert!(!search_page.items[0].title.contains("<em"));
    assert_eq!(search_page.items[0].cover_url, "https://i0.hdslb.com/search_hit.jpg");
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 17 verification"]
async fn live_smoke_sprint17_live_search_areas_and_relations_readonly() {
    let client = BilibiliClient::new().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    // 1. Live room search: real items, zero <em> HTML tag leaks, normalized https URLs
    let live_search = client
        .search_live_rooms("英雄联盟", 1, &signer)
        .await
        .unwrap();
    assert!(
        !live_search.items.is_empty(),
        "live search_live_rooms(英雄联盟) should return real rooms"
    );
    for item in &live_search.items {
        assert!(!item.title.contains("<em"), "HTML leaked in title: {}", item.title);
        assert!(!item.cate_name.contains("<em"), "HTML leaked in cate_name: {}", item.cate_name);
        if !item.cover_url.is_empty() {
            assert!(item.cover_url.starts_with("https://"), "non-https cover: {}", item.cover_url);
        }
    }

    // 2. Live parent areas: >= 8 official parent areas
    let areas = client.live_areas().await.unwrap();
    assert!(
        areas.len() >= 8,
        "expected >= 8 official live parent areas, got {}",
        areas.len()
    );

    // 3. Area 9 (虚拟主播) real live list
    let area9 = client.live_popular_by_area(1, 9).await.unwrap();
    assert!(
        !area9.items.is_empty(),
        "live_popular_by_area(1, 9) should return real rooms"
    );

    // 4. Space relations probe (either real deserialized page or NotAuthenticated for guest)
    let rel_res = client.space_followings("2", 1, 10, None).await;
    assert!(
        rel_res.is_ok()
            || matches!(
                rel_res,
                Err(miaobb_native_core::infrastructure::bilibili::BilibiliError::NotAuthenticated)
            ),
        "unexpected space_followings error: {rel_res:?}"
    );
}


#[tokio::test]
async fn sprint18_message_targets_preserve_64bit_snowflake_like_item_id_and_comment_not_found() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use serde_json::json;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/msgfeed/reply"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "cursor": { "is_end": true, "id": 0, "time": 0 },
                "items": [
                    {
                        "id": 9101,
                        "reply_time": 1730001000,
                        "user": { "mid": 2001, "nickname": "动态好友", "avatar": "//i0.hdslb.com/u1.jpg" },
                        "item": {
                            "subject_id": "9876543210123456789",
                            "root_id": 88001,
                            "source_id": 88002,
                            "business_id": 17,
                            "type": "reply",
                            "business": "dynamic",
                            "title": "今晚排练动态",
                            "uri": "https://t.bilibili.com/9876543210123456789",
                            "source_content": "雪花动态楼中楼回复"
                        }
                    },
                    {
                        "id": 9102,
                        "reply_time": 1730000900,
                        "user": { "mid": 2002, "nickname": "追番同好", "avatar": "" },
                        "item": {
                            "subject_id": 216794,
                            "root_id": 0,
                            "source_id": 0,
                            "business_id": 1,
                            "type": "reply",
                            "title": "人生一串",
                            "uri": "https://www.bilibili.com/bangumi/play/ep216794#reply77001",
                            "source_content": "纪录片剧集回复"
                        }
                    },
                    {
                        "id": 9103,
                        "reply_time": 1730000800,
                        "user": { "mid": 2003, "nickname": "专栏读者", "avatar": "" },
                        "item": {
                            "subject_id": 556677,
                            "root_id": 0,
                            "source_id": 77009,
                            "business_id": 12,
                            "type": "reply",
                            "business": "article",
                            "title": "乐理专栏",
                            "uri": "https://www.bilibili.com/read/cv556677",
                            "source_content": "专栏评论"
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/msgfeed/like"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "latest": { "items": [] },
                "total": {
                    "cursor": { "is_end": true, "id": 0, "time": 0 },
                    "items": [
                        {
                            "id": 9201,
                            "like_time": 1730001200,
                            "counts": 2,
                            "users": [{ "mid": 3001, "nickname": "点赞同学", "avatar": "" }],
                            "item": {
                                "item_id": 66554433,
                                "subject_id": 114514,
                                "root_id": 0,
                                "source_id": 0,
                                "business_id": 1,
                                "type": "reply",
                                "business": "archive",
                                "title": "点赞了我的视频评论",
                                "uri": "https://www.bilibili.com/video/BV1LikeTest1"
                            }
                        }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/v2/reply/reply"))
        .and(query_param("root", "999999999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 12006,
            "message": "没有该评论",
            "data": null
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=demo; bili_jct=csrf_tok; DedeUserID=40870994"),
    )
    .unwrap();

    let replies = authed.messages_reply(None, None).await.unwrap();
    assert_eq!(replies.items.len(), 3);

    // 1. Dynamic type=17 with lossless 19-digit snowflake oid_str
    let dyn_t = replies.items[0].target.as_ref().unwrap();
    assert_eq!(dyn_t.kind, "dynamic");
    assert_eq!(dyn_t.oid_str.as_deref(), Some("9876543210123456789"));
    assert_eq!(dyn_t.reply_type, Some(17));
    assert_eq!(dyn_t.rpid, Some(88002));
    assert_eq!(dyn_t.root_rpid, Some(88001));
    assert_eq!(dyn_t.bvid, None);

    // 2. PGC ep target + #reply hash rpid fallback
    let pgc_t = replies.items[1].target.as_ref().unwrap();
    assert_eq!(pgc_t.kind, "video");
    assert_eq!(pgc_t.bvid.as_deref(), Some("ep216794"));
    assert_eq!(pgc_t.rpid, Some(77001));
    assert_eq!(pgc_t.reply_type, Some(1));

    // 3. Article business_id=12 cleanly stays kind="other"
    let other_t = replies.items[2].target.as_ref().unwrap();
    assert_eq!(other_t.kind, "other");
    assert_eq!(other_t.reply_type, Some(12));
    assert_eq!(other_t.oid_str.as_deref(), Some("556677"));

    // 4. Like feed comment recovers rpid from item_id when source_id == 0
    let likes = authed.messages_like(None, None).await.unwrap();
    assert_eq!(likes.items.len(), 1);
    let like_t = likes.items[0].target.as_ref().unwrap();
    assert_eq!(like_t.kind, "video");
    assert_eq!(like_t.bvid.as_deref(), Some("BV1LikeTest1"));
    assert_eq!(like_t.rpid, Some(66554433));

    // 5. Deleted/missing root comment returns Api { code: 12006 }
    let missing_err = authed
        .comments_replies_typed(114514, 1, 999_999_999, 1, 10)
        .await
        .unwrap_err();
    assert!(matches!(missing_err, BilibiliError::Api { code: 12006, .. }));
}

#[tokio::test]
async fn sprint18_space_public_favorites_privacy_and_media_id_subscribe_unsubscribe() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use serde_json::json;
    use wiremock::matchers::{body_string_contains, header, query_param};

    let server = MockServer::start().await;

    // Public space favorites: filters private (attr & 1 == 1), normalizes http:// cover
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "12515683"))
        .and(query_param("pn", "1"))
        .and(query_param("ps", "20"))
        .and(header("referer", "https://space.bilibili.com/12515683/favlist"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "count": 2,
                "has_more": false,
                "list": [
                    {
                        "id": 4078704583u64,
                        "fid": 40787045u64,
                        "mid": 12515683u64,
                        "attr": 22,
                        "title": "公开精选夹",
                        "cover": "http://i2.hdslb.com/bfs/archive/pub.jpg",
                        "intro": "音乐精选",
                        "media_count": 28,
                        "fav_state": 0
                    },
                    {
                        "id": 4078704584u64,
                        "fid": 40787046u64,
                        "mid": 12515683u64,
                        "attr": 23,
                        "title": "私密夹不应返回",
                        "cover": null,
                        "intro": null,
                        "media_count": 3,
                        "fav_state": 0
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // Privacy-hidden space favorites (code 22115)
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "999999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 22115,
            "message": "用户已设置隐私，无法查看",
            "data": null
        })))
        .mount(&server)
        .await;

    // Empty list: null space favorites
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/folder/created/list"))
        .and(query_param("up_mid", "208259"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": { "count": 0, "has_more": false, "list": null }
        })))
        .mount(&server)
        .await;

    // Cloud fav resource/list with fav_state=1 & intro
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/resource/list"))
        .and(query_param("media_id", "4078704583"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "info": {
                    "id": 4078704583u64,
                    "title": "公开精选夹",
                    "intro": "精选歌单简介",
                    "cover": "http://i2.hdslb.com/bfs/archive/pub.jpg",
                    "media_count": 28,
                    "fav_state": 1
                },
                "medias": [],
                "has_more": false
            }
        })))
        .mount(&server)
        .await;

    // Subscribe POST strictly uses media_id + csrf (NOT rid!)
    Mock::given(method("POST"))
        .and(path("/x/v3/fav/folder/fav"))
        .and(header("referer", "https://space.bilibili.com/"))
        .and(body_string_contains("media_id=4078704583"))
        .and(body_string_contains("csrf=csrf_tok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "0"
        })))
        .expect(1)
        .mount(&server)
        .await;

    // Unsubscribe POST strictly uses media_id + csrf + idempotent 11202
    Mock::given(method("POST"))
        .and(path("/x/v3/fav/folder/unfav"))
        .and(header("referer", "https://space.bilibili.com/"))
        .and(body_string_contains("media_id=4078704583"))
        .and(body_string_contains("csrf=csrf_tok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 11202,
            "message": "already unsubscribed"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=demo; bili_jct=csrf_tok; DedeUserID=40870994"),
    )
    .unwrap();

    let pub_page = guest.space_favorite_folders("12515683", 1, 20).await.unwrap();
    assert!(!pub_page.privacy_hidden);
    assert_eq!(pub_page.items.len(), 1);
    assert_eq!(pub_page.items[0].id, 4_078_704_583);
    assert_eq!(
        pub_page.items[0].cover_url.as_deref(),
        Some("https://i2.hdslb.com/bfs/archive/pub.jpg")
    );
    assert!(!pub_page.items[0].is_private);

    let priv_page = guest.space_favorite_folders("999999", 1, 20).await.unwrap();
    assert!(priv_page.privacy_hidden);
    assert!(priv_page.items.is_empty());

    let empty_page = guest.space_favorite_folders("208259", 1, 20).await.unwrap();
    assert!(!empty_page.privacy_hidden);
    assert!(empty_page.items.is_empty());

    let res_page = authed
        .cloud_favorite_resources(4_078_704_583, 1, 20, None)
        .await
        .unwrap();
    assert!(res_page.is_subscribed);
    assert_eq!(res_page.intro.as_deref(), Some("精选歌单简介"));

    assert!(matches!(
        guest.cloud_favorite_subscribe(4_078_704_583).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    authed.cloud_favorite_subscribe(4_078_704_583).await.unwrap();
    authed.cloud_favorite_unsubscribe(4_078_704_583).await.unwrap();
}

#[tokio::test]
async fn sprint18_search_tids_voucher_fallback_and_weekly_series_cache_honesty() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use serde_json::json;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    // 1. WBI search returns v_voucher -> must fall back to /x/web-interface/search/type preserving tids=36
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("tids", "36"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": { "v_voucher": "voucher_demo_123", "numResults": 0, "result": [] }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/search/type"))
        .and(query_param("search_type", "video"))
        .and(query_param("tids", "36"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "result": [{
                    "bvid": "BV1KnowTid36A",
                    "aid": 36001,
                    "title": "知识区<em class=\"keyword\">教程</em>",
                    "author": "知识UP",
                    "duration": "10:00",
                    "play": 5000,
                    "pic": "//i0.hdslb.com/k.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    // Invalid tid coerces to tids=0
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("tids", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "result": [{
                    "bvid": "BV1AllTid000A",
                    "aid": 10001,
                    "title": "全站视频",
                    "author": "UP",
                    "duration": "03:00",
                    "play": 1000,
                    "pic": "//i0.hdslb.com/a.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    // 2. Weekly series list cached for 30m (strictly 1 HTTP call across 2 calls)
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": { "b_3": "buvid3_sprint18_test" }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "list": [
                    { "number": 371, "subject": "本期主题", "name": "2026第371期" },
                    { "number": 370, "subject": "往期主题", "name": "" }
                ]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    // Direct historical issue fetch (number=300)
    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/one"))
        .and(query_param("number", "300"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "config": { "name": "2024第300期", "label": "第300期", "subject": "经典300期" },
                "list": [{
                    "bvid": "BV1Week300001",
                    "aid": 30001,
                    "title": "第300期精选",
                    "owner": { "mid": 1001, "name": "UP300" },
                    "duration": 180,
                    "stat": { "view": 88888 },
                    "pic": "https://i0.hdslb.com/w300.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    // Explicit invalid historical issue (number=99999) MUST error honestly and NEVER hit /popular
    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular/series/one"))
        .and(query_param("number", "99999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": -404,
            "message": "期数不存在"
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/popular"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "code": 0, "data": { "list": [] } })))
        .expect(0)
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let signer = WbiSigner::new(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    );

    let tid36 = client
        .search_videos_with_tid("教程", 1, None, None, Some(36), &signer)
        .await
        .unwrap();
    assert_eq!(tid36.items.len(), 1);
    assert_eq!(tid36.items[0].bvid, "BV1KnowTid36A");

    let coerced = client
        .search_videos_with_tid("教程", 1, None, None, Some(99_999), &signer)
        .await
        .unwrap();
    assert_eq!(coerced.items[0].bvid, "BV1AllTid000A");

    let issues1 = client.weekly_series_list().await.unwrap();
    let issues2 = client.weekly_series_list().await.unwrap();
    assert_eq!(issues1.len(), 2);
    assert_eq!(issues1, issues2);
    assert_eq!(issues1[0].label, "2026第371期");
    assert_eq!(issues1[1].label, "第 370 期");

    let issue300 = client
        .ranking_board_with_issue("weekly", 1, Some(300))
        .await
        .unwrap();
    assert_eq!(issue300.items.len(), 1);
    assert_eq!(issue300.items[0].bvid, "BV1Week300001");
    assert_eq!(issue300.chart_label.as_deref(), Some("2024第300期"));

    let missing_issue = client
        .ranking_board_with_issue("weekly", 1, Some(99_999))
        .await;
    assert!(matches!(
        missing_issue,
        Err(BilibiliError::Api { code: -404, .. })
    ));
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 18 verification"]
async fn live_smoke_sprint18_space_favorites_tids_and_weekly_readonly() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    let client = BilibiliClient::new().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    // 1. Public space favorite folders (uid 12515683)
    let favs = client.space_favorite_folders("12515683", 1, 20).await.unwrap();
    assert!(!favs.privacy_hidden);
    assert!(!favs.items.is_empty(), "expected public favorite folders for 12515683");
    for f in &favs.items {
        assert!(!f.is_private, "private folder leaked: {}", f.id);
        if let Some(cover) = f.cover_url.as_deref() {
            assert!(cover.starts_with("https://"), "non-https cover: {cover}");
        }
    }

    // 2. Search videos with official tid=36 (知识)
    let searched = client
        .search_videos_with_tid("教程", 1, None, None, Some(36), &signer)
        .await
        .unwrap();
    assert!(
        !searched.items.is_empty(),
        "expected real videos for search_videos_with_tid(tid=36)"
    );

    // 3. Weekly series list + specific historical issue
    let issues = client.weekly_series_list().await.unwrap();
    assert!(issues.len() >= 10, "expected >= 10 weekly issues, got {}", issues.len());
    let sample_issue = &issues[issues.len().min(3) - 1];
    assert!(!sample_issue.label.is_empty());
    let weekly_feed = client
        .ranking_board_with_issue("weekly", 1, Some(sample_issue.number))
        .await
        .unwrap();
    assert!(!weekly_feed.items.is_empty(), "expected items for weekly issue {}", sample_issue.number);
    assert!(weekly_feed.chart_label.is_some());

    // 4. Non-existent root comment returns 12006 / 12022 / -404
    let reply_err = client
        .comments_replies_typed(117_773_673_960_863, 1, 999_999_999_999_999, 1, 5)
        .await
        .unwrap_err();
    assert!(
        matches!(
            reply_err,
            BilibiliError::Api {
                code: 12006 | 12022 | -404,
                ..
            }
        ),
        "unexpected deleted comment error: {reply_err:?}"
    );
}


#[tokio::test]
async fn sprint19_live_room_detail_parses_cst_live_time_and_concurrent_following_status() {
    use serde_json::json;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/room/v1/Room/get_info"))
        .and(query_param("room_id", "24158116"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "room_id": 24158116,
                "short_id": 0,
                "uid": 10001,
                "title": "深夜现场直播",
                "description": "不插电歌单",
                "user_cover": "//i0.hdslb.com/live_cover.jpg",
                "keyframe": "",
                "area_name": "弹唱",
                "online": 12345,
                "live_status": 1,
                "live_time": "2026-12-13 18:36:49"
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/room/v1/Room/get_info"))
        .and(query_param("room_id", "24158117"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "room_id": 24158117,
                "uid": 10002,
                "title": "未开播房间",
                "live_status": 0,
                "live_time": "0000-00-00 00:00:00"
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/live_user/v1/Master/info"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": { "info": { "uname": "音乐现场", "face": "//i0.hdslb.com/face.jpg" } }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/relation"))
        .and(query_param("fid", "10001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": { "attribute": 2 }
        })))
        .mount(&server)
        .await;

    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    let guest_detail = guest.live_room_detail(24_158_116).await.unwrap();
    // 2026-12-13 18:36:49 CST (UTC+8) == 2026-12-13 10:36:49 UTC == 1797158209
    assert_eq!(guest_detail.live_start_ts, Some(1_797_158_209));
    assert_eq!(guest_detail.following, None);

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=demo; bili_jct=csrf_tok; DedeUserID=40870994"),
    )
    .unwrap();
    let authed_detail = authed.live_room_detail(24_158_116).await.unwrap();
    assert_eq!(authed_detail.live_start_ts, Some(1_797_158_209));
    assert_eq!(authed_detail.following, Some(true));

    let offline = authed.live_room_detail(24_158_117).await.unwrap();
    assert_eq!(offline.live_status, 0);
    assert_eq!(offline.live_start_ts, None);
}

#[tokio::test]
async fn sprint19_dynamic_live_rcmd_pgc_has_full_article_and_opus_detail_with_fallback() {
    use miaobb_native_core::domain::catalog::DynamicArticleBlock;
    use serde_json::json;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    let live_rcmd_json = json!({
        "live_play_info": {
            "room_id": 21452505,
            "title": "今晚不插电<em>现场</em>",
            "cover": "//i0.hdslb.com/live-card.jpg",
            "area_name": "弹唱",
            "live_status": 1,
            "online": 18200,
            "watched_show": { "text_large": "2.4万人看过" }
        }
    })
    .to_string();

    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/space"))
        .and(query_param("host_mid", "10001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "has_more": false,
                "offset": "",
                "items": [
                    {
                        "id_str": "190001",
                        "type": "DYNAMIC_TYPE_LIVE_RCMD",
                        "basic": { "comment_id_str": "190001", "comment_type": 17 },
                        "modules": {
                            "module_author": { "mid": 10001, "name": "音乐现场", "face": "//i0.hdslb.com/a.jpg", "pub_time": "刚刚" },
                            "module_dynamic": {
                                "major": {
                                    "type": "MAJOR_TYPE_LIVE_RCMD",
                                    "live_rcmd": { "content": live_rcmd_json }
                                }
                            },
                            "module_stat": { "comment": { "count": 5 }, "like": { "count": 20, "status": false } }
                        }
                    },
                    {
                        "id_str": "190002",
                        "type": "DYNAMIC_TYPE_PGC_UNION",
                        "basic": { "comment_id_str": "190002", "comment_type": 17 },
                        "modules": {
                            "module_author": { "mid": 7584632, "name": "纪录片", "face": "//i0.hdslb.com/b.jpg", "pub_time": "1小时前" },
                            "module_dynamic": {
                                "major": {
                                    "type": "MAJOR_TYPE_PGC",
                                    "pgc": {
                                        "epid": 216794,
                                        "season_id": 24439,
                                        "title": "人生一串 第1集",
                                        "cover": "http://i0.hdslb.com/pgc.jpg",
                                        "badge": { "text": "纪录片" },
                                        "stat": { "play": "120万" },
                                        "duration_text": "31:09",
                                        "jump_url": "https://www.bilibili.com/bangumi/play/ep216794"
                                    }
                                }
                            }
                        }
                    },
                    {
                        "id_str": "190003",
                        "type": "DYNAMIC_TYPE_FORWARD",
                        "modules": {
                            "module_author": { "mid": 10001, "name": "转发者", "face": "", "pub_time": "2小时前" },
                            "module_dynamic": { "desc": { "text": "安利这部纪录片" } }
                        },
                        "orig": {
                            "id_str": "190002",
                            "type": "DYNAMIC_TYPE_PGC",
                            "modules": {
                                "module_author": { "mid": 7584632, "name": "纪录片", "face": "" },
                                "module_dynamic": {
                                    "major": {
                                        "type": "MAJOR_TYPE_PGC",
                                        "pgc": {
                                            "title": "人生一串",
                                            "cover": "//i0.hdslb.com/pgc2.jpg",
                                            "badge": { "text": "番剧" },
                                            "jump_url": "https://www.bilibili.com/bangumi/play/ep216794"
                                        }
                                    }
                                }
                            }
                        }
                    },
                    {
                        "id_str": "190004",
                        "type": "DYNAMIC_TYPE_ARTICLE",
                        "modules": {
                            "module_author": { "mid": 10001, "name": "专栏作者", "face": "", "pub_time": "昨天" },
                            "module_dynamic": {
                                "major": {
                                    "type": "MAJOR_TYPE_OPUS",
                                    "opus": {
                                        "title": "录音棚拾音指南",
                                        "fold_action": "展开",
                                        "summary": { "text": "这是一篇长文摘要..." },
                                        "pics": []
                                    }
                                }
                            }
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // Primary opus/detail with all paragraph block types
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/opus/detail"))
        .and(query_param("id", "190004"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "item": {
                    "id_str": "190004",
                    "basic": { "comment_id_str": "190004", "comment_type": 17 },
                    "modules": [
                        { "module_type": "MODULE_TYPE_TITLE", "module_title": { "text": "录音棚拾音指南" } },
                        { "module_type": "MODULE_TYPE_AUTHOR", "module_author": { "mid": 10001, "name": "专栏作者", "face": "//i0.hdslb.com/a.jpg", "pub_time": "2026-12-13" } },
                        {
                            "module_type": "MODULE_TYPE_CONTENT",
                            "module_content": {
                                "paragraphs": [
                                    { "para_type": 1, "text": { "nodes": [{ "node_type": "TEXT_NODE_TYPE_WORD", "word": { "words": "大标题章节", "font_size": 22 } }] } },
                                    { "para_type": 1, "text": { "nodes": [
                                        { "node_type": "TEXT_NODE_TYPE_WORD", "word": { "words": "正文内容 ", "font_size": 16 } },
                                        { "node_type": "TEXT_NODE_TYPE_RICH", "rich": { "text": "BV1Test123456" } }
                                    ] } },
                                    { "para_type": 2, "pic": { "pics": [{ "url": "//i0.hdslb.com/pic1.jpg", "width": 1200, "height": 800, "alt": "图注" }] } },
                                    { "para_type": 3 },
                                    { "para_type": 4, "text": { "nodes": [{ "node_type": "TEXT_NODE_TYPE_WORD", "word": { "words": "引用名言", "font_size": 16 } }] } },
                                    { "para_type": 5, "list": { "style": 1, "items": [{ "nodes": [{ "node_type": "TEXT_NODE_TYPE_WORD", "word": { "words": "第一步" } }] }] } },
                                    { "para_type": 7, "code": { "lang": "rust", "content": "fn main() {}" } }
                                ]
                            }
                        },
                        { "module_type": "MODULE_TYPE_STAT", "module_stat": { "comment": { "count": 42 }, "like": { "count": 128 } } }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    // Fallback test: opus/detail returns item: null -> falls back to web-dynamic/v1/detail
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/opus/detail"))
        .and(query_param("id", "190005"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": { "item": null, "fallback": { "type": 2, "id": "cv123" } }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/detail"))
        .and(query_param("id", "190005"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "item": {
                    "id_str": "190005",
                    "type": "DYNAMIC_TYPE_DRAW",
                    "basic": { "comment_id_str": "555001", "comment_type": 11 },
                    "modules": {
                        "module_author": { "mid": 10001, "name": "回退作者", "face": "//i0.hdslb.com/f.jpg", "pub_time": "昨天" },
                        "module_dynamic": {
                            "major": {
                                "type": "MAJOR_TYPE_OPUS",
                                "opus": {
                                    "title": "回退标题",
                                    "summary": { "text": "第一段\n第二段" },
                                    "pics": [{ "url": "//i0.hdslb.com/fb.jpg", "width": 800, "height": 600 }]
                                }
                            }
                        },
                        "module_stat": { "comment": { "count": 7 }, "like": { "count": 33 } }
                    }
                }
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let feed = client.space_dynamics("10001", None).await.unwrap();
    assert_eq!(feed.items.len(), 4);

    assert_eq!(feed.items[0].kind, "live");
    let live = feed.items[0].live.as_ref().unwrap();
    assert_eq!(live.room_id, 21_452_505);
    assert_eq!(live.title, "今晚不插电现场");
    assert_eq!(live.cover_url, "https://i0.hdslb.com/live-card.jpg");
    assert_eq!(live.watched_text, "2.4万人看过");

    assert_eq!(feed.items[1].kind, "pgc");
    let pgc = feed.items[1].pgc.as_ref().unwrap();
    assert_eq!(pgc.ep_id, Some(216_794));
    assert_eq!(pgc.season_id, Some(24_439));
    assert_eq!(pgc.cover_url, "https://i0.hdslb.com/pgc.jpg");
    assert_eq!(pgc.badge, "纪录片");

    assert_eq!(feed.items[2].kind, "forward");
    let orig = feed.items[2].orig.as_ref().unwrap();
    assert_eq!(orig.kind, "pgc");
    assert_eq!(orig.pgc.as_ref().unwrap().ep_id, Some(216_794));

    assert!(feed.items[3].has_full_article);

    // Opus detail primary path
    let art = client.dynamic_detail("190004").await.unwrap();
    assert_eq!(art.title, "录音棚拾音指南");
    assert_eq!(art.comment_count, 42);
    assert_eq!(art.blocks.len(), 7);
    assert!(matches!(art.blocks[0], DynamicArticleBlock::Heading { ref text } if text == "大标题章节"));
    assert!(matches!(art.blocks[1], DynamicArticleBlock::Paragraph { ref text } if text.contains("BV1Test123456")));
    assert!(matches!(art.blocks[2], DynamicArticleBlock::Image { ref url, .. } if url == "https://i0.hdslb.com/pic1.jpg"));
    assert!(matches!(art.blocks[3], DynamicArticleBlock::Divider));
    assert!(matches!(art.blocks[4], DynamicArticleBlock::Quote { ref text } if text == "引用名言"));
    assert!(matches!(art.blocks[5], DynamicArticleBlock::List { ordered: true, .. }));
    assert!(matches!(art.blocks[6], DynamicArticleBlock::Code { ref lang, .. } if lang == "rust"));

    // Opus item=null fallback path
    let fb = client.dynamic_detail("190005").await.unwrap();
    assert_eq!(fb.title, "回退标题");
    assert_eq!(fb.comment_id_str.as_deref(), Some("555001"));
    assert_eq!(fb.comment_type, Some(11));
    assert_eq!(fb.blocks.len(), 3);
}

#[tokio::test]
async fn sprint19_comments_main_short_circuits_terminal_404_and_12002() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use serde_json::json;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "data": {
                "isLogin": false,
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/v2/reply/wbi/main"))
        .and(query_param("oid", "404404"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": -404,
            "message": "啥都木有"
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/v2/reply/wbi/main"))
        .and(query_param("oid", "120002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 12002,
            "message": "评论区已关闭"
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/v2/reply/main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "code": 0 })))
        .expect(0)
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let e404 = client
        .comments_main_typed(404_404, 17, "hot", 0, None)
        .await
        .unwrap_err();
    assert!(matches!(e404, BilibiliError::Api { code: -404, .. }));

    let e12002 = client
        .comments_main_typed(120_002, 1, "hot", 0, None)
        .await
        .unwrap_err();
    assert!(matches!(e12002, BilibiliError::Api { code: 12002, .. }));
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 19 verification"]
async fn live_smoke_sprint19_live_time_multi_cdn_and_terminal_comment_readonly() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;

    let client = BilibiliClient::new().unwrap();

    // 1. Real live room detail parses live_time -> live_start_ts + multi-CDN play info
    let popular = client.live_popular(1).await.unwrap();
    let live_room = popular
        .items
        .iter()
        .find(|r| r.live_status == 1 && r.room_id > 0)
        .expect("at least one active live room");
    let detail = client.live_room_detail(live_room.room_id).await.unwrap();
    assert_eq!(detail.room_id, live_room.room_id);
    if detail.live_status == 1 {
        assert!(
            detail.live_start_ts.unwrap_or(0) > 1_600_000_000,
            "expected valid live_start_ts for live room {}, got {:?}",
            detail.room_id,
            detail.live_start_ts
        );
    }
    let play = client.live_play_info(live_room.room_id, None).await.unwrap();
    assert!(!play.urls.is_empty(), "expected live play CDN URLs");

    // 2. Real non-existent dynamic comment area returns terminal -404 / 12022 / 12002
    let err = client
        .comments_main_typed(999_999_999_999_999, 17, "hot", 0, None)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            BilibiliError::Api {
                code: -404 | 12022 | 12002 | 12006,
                ..
            }
        ),
        "unexpected terminal comment error: {err:?}"
    );
}


#[tokio::test]
async fn sprint20_live_play_info_retains_multi_format_candidates_in_priority_order() {
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "buvid3-s20-live" }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/xlive/web-room/v2/index/getRoomPlayInfo"))
        .and(query_param("room_id", "7734200"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "room_id": 7734200,
                "playurl_info": {
                    "playurl": {
                        "g_qn_desc": [
                            { "qn": 10000, "desc": "原画" },
                            { "qn": 400, "desc": "蓝光" }
                        ],
                        "stream": [
                            {
                                "protocol_name": "http_stream",
                                "format": [{
                                    "format_name": "flv",
                                    "codec": [
                                        {
                                            "codec_name": "avc",
                                            "current_qn": 10000,
                                            "accept_qn": [10000, 400],
                                            "base_url": "/live/avc.flv",
                                            "url_info": [{ "host": "https://flv-avc.bilivideo.com", "extra": "?k=1" }]
                                        },
                                        {
                                            "codec_name": "hevc",
                                            "current_qn": 10000,
                                            "accept_qn": [10000, 400],
                                            "base_url": "/live/hevc.flv",
                                            "url_info": [{ "host": "https://flv-hevc.bilivideo.com", "extra": "?k=2" }]
                                        }
                                    ]
                                }]
                            },
                            {
                                "protocol_name": "http_hls",
                                "format": [
                                    {
                                        "format_name": "ts",
                                        "codec": [
                                            {
                                                "codec_name": "avc",
                                                "current_qn": 10000,
                                                "accept_qn": [10000, 400],
                                                "base_url": "/live/ts_avc.m3u8",
                                                "url_info": [
                                                    { "host": "https://ts1.bilivideo.com", "extra": "?t=1" },
                                                    { "host": "https://ts2.bilivideo.com", "extra": "?t=2" }
                                                ]
                                            },
                                            {
                                                "codec_name": "hevc",
                                                "current_qn": 10000,
                                                "accept_qn": [10000, 400],
                                                "base_url": "/live/ts_hevc.m3u8",
                                                "url_info": [{ "host": "https://ts-h.bilivideo.com", "extra": "?t=3" }]
                                            }
                                        ]
                                    },
                                    {
                                        "format_name": "fmp4",
                                        "codec": [
                                            {
                                                "codec_name": "hevc",
                                                "current_qn": 10000,
                                                "accept_qn": [10000, 400],
                                                "base_url": "/live/fmp4_hevc.m3u8",
                                                "url_info": [{ "host": "https://fmp4-h.bilivideo.com", "extra": "?f=3" }]
                                            },
                                            {
                                                "codec_name": "avc",
                                                "current_qn": 10000,
                                                "accept_qn": [10000, 400],
                                                "base_url": "/live/fmp4_avc.m3u8",
                                                "url_info": [
                                                    { "host": "https://gotcha204.bilivideo.com", "extra": "?f=1" },
                                                    { "host": "https://gotcha209.bilivideo.com", "extra": "?f=2" }
                                                ]
                                            }
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                }
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let info = client.live_play_info(7_734_200, Some(10_000)).await.unwrap();
    assert_eq!(info.stream_kind, "hls-fmp4");
    assert_eq!(info.urls.len(), 2);
    assert_eq!(info.candidates.len(), 6);
    let pairs: Vec<(&str, &str)> = info
        .candidates
        .iter()
        .map(|c| (c.stream_kind.as_str(), c.codec.as_str()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("hls-fmp4", "avc"),
            ("hls-ts", "avc"),
            ("hls-fmp4", "hevc"),
            ("hls-ts", "hevc"),
            ("flv", "avc"),
            ("flv", "hevc"),
        ]
    );
    assert_eq!(info.candidates[1].urls.len(), 2);
}

#[tokio::test]
async fn sprint20_cloud_fav_clean_move_copy_and_watch_later_clear_all() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_string_contains, header};

    let server = MockServer::start().await;

    // 1. Guest must fail with NotAuthenticated on all 4 write methods
    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        guest.cloud_favorite_clean_invalid(101).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        guest.cloud_favorite_move_resources(101, 202, &[111]).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        guest.cloud_favorite_copy_resources(101, 202, &[111]).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        guest.watch_later_clear_all().await,
        Err(BilibiliError::NotAuthenticated)
    ));

    // 2. Clean invalid POST form validation
    Mock::given(method("POST"))
        .and(path("/x/v3/fav/resource/clean"))
        .and(header("referer", "https://space.bilibili.com/"))
        .and(body_string_contains("media_id=3709891227"))
        .and(body_string_contains("platform=web"))
        .and(body_string_contains("csrf=csrf-s20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    // 3. Move resources POST with DedeUserID mid + resources={aid}:2
    Mock::given(method("POST"))
        .and(path("/x/v3/fav/resource/move"))
        .and(header("referer", "https://space.bilibili.com/"))
        .and(body_string_contains("resources=111%3A2%2C222%3A2"))
        .and(body_string_contains("src_media_id=101"))
        .and(body_string_contains("tar_media_id=202"))
        .and(body_string_contains("mid=40870994"))
        .and(body_string_contains("platform=web"))
        .and(body_string_contains("csrf=csrf-s20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    // 4. Copy resources POST with /x/web-interface/nav fallback mid + 11201 error propagation
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "isLogin": true, "mid": 998877, "uname": "测试号", "face": "" }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/v3/fav/resource/copy"))
        .and(header("referer", "https://space.bilibili.com/"))
        .and(body_string_contains("resources=333%3A2"))
        .and(body_string_contains("src_media_id=101"))
        .and(body_string_contains("tar_media_id=202"))
        .and(body_string_contains("mid=998877"))
        .and(body_string_contains("platform=web"))
        .and(body_string_contains("csrf=csrf-s20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 11201,
            "message": "already in target folder"
        })))
        .mount(&server)
        .await;

    // 5. Watch later clear all POST
    Mock::given(method("POST"))
        .and(path("/x/v2/history/toview/clear"))
        .and(header("referer", "https://www.bilibili.com/list/watchlater"))
        .and(body_string_contains("csrf=csrf-s20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=sess-s20; bili_jct=csrf-s20; DedeUserID=40870994"),
    )
    .unwrap();

    authed
        .cloud_favorite_clean_invalid(3_709_891_227)
        .await
        .unwrap();
    authed
        .cloud_favorite_move_resources(101, 202, &[111, 111, 0, 222])
        .await
        .unwrap();
    authed.watch_later_clear_all().await.unwrap();

    // Validation guards: same folder, empty aids, >50 aids
    assert!(matches!(
        authed.cloud_favorite_move_resources(101, 101, &[111]).await,
        Err(BilibiliError::InvalidInput(_))
    ));
    assert!(matches!(
        authed.cloud_favorite_move_resources(101, 202, &[]).await,
        Err(BilibiliError::InvalidInput(_))
    ));
    let too_many: Vec<u64> = (1..=51).collect();
    assert!(matches!(
        authed.cloud_favorite_copy_resources(101, 202, &too_many).await,
        Err(BilibiliError::InvalidInput(_))
    ));

    // Session without DedeUserID falls back to /x/web-interface/nav for mid and surfaces code 11201
    let authed_no_uid = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=sess-s20; bili_jct=csrf-s20"),
    )
    .unwrap();
    let copy_err = authed_no_uid
        .cloud_favorite_copy_resources(101, 202, &[333])
        .await
        .unwrap_err();
    assert!(matches!(copy_err, BilibiliError::Api { code: 11201, .. }));
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 20 verification"]
async fn live_smoke_sprint20_multi_format_live_play_and_nested_m3u8_readonly() {
    use std::sync::Arc;
    use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;

    let client = BilibiliClient::new().unwrap();

    // Try room 7734200 first; fall back to first online popular room if 7734200 is offline
    let mut target_room_id = 7_734_200u64;
    let mut play = client.live_play_info(target_room_id, Some(10_000)).await.unwrap();
    if play.urls.is_empty() {
        let popular = client.live_popular(1).await.unwrap();
        let active = popular
            .items
            .iter()
            .find(|r| r.live_status == 1 && r.room_id > 0)
            .expect("at least one active live room");
        target_room_id = active.room_id;
        play = client.live_play_info(target_room_id, Some(10_000)).await.unwrap();
    }
    println!(
        "Sprint 20 live smoke room={} stream_kind={} urls={} candidates={:?}",
        target_room_id,
        play.stream_kind,
        play.urls.len(),
        play.candidates
            .iter()
            .map(|c| format!("{}/{}({})", c.stream_kind, c.codec, c.urls.len()))
            .collect::<Vec<_>>()
    );
    assert!(!play.urls.is_empty(), "expected non-empty live URLs");
    assert!(!play.candidates.is_empty(), "expected non-empty live candidates");

    // Proxy first HLS candidate through NativeMediaGateway and verify recursive .m3u8 rewrite!
    if let Some(hls_cand) = play.candidates.iter().find(|c| c.stream_kind.starts_with("hls")) {
        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });
        let proxied_pl = gateway.register_live_hls(&hls_cand.urls).unwrap();
        let http = reqwest::Client::new();
        let pl_resp = http.get(&proxied_pl).send().await.unwrap();
        assert!(pl_resp.status().is_success(), "playlist status={}", pl_resp.status());
        let pl_body = pl_resp.text().await.unwrap();
        assert!(pl_body.trim_start().starts_with("#EXTM3U"));
        let first_entry = pl_body
            .lines()
            .find(|l| l.starts_with("/live-hls/"))
            .expect("rewritten /live-hls/ entry");
        if pl_body.contains("#EXT-X-STREAM-INF") {
            // Nested Master Playlist! Fetch child playlist and assert recursive rewrite!
            let child_resp = http
                .get(format!("{}{first_entry}", gateway.origin()))
                .send()
                .await
                .unwrap();
            assert!(child_resp.status().is_success());
            let child_body = child_resp.text().await.unwrap();
            assert!(child_body.trim_start().starts_with("#EXTM3U"));
            let has_rewritten_seg = child_body.lines().any(|l| l.starts_with("/live-hls/"));
            assert!(has_rewritten_seg, "nested child playlist must rewrite segments: {child_body}");
            let has_raw_m4s = child_body
                .lines()
                .any(|l| !l.starts_with('#') && !l.trim().is_empty() && !l.starts_with("/live-hls/"));
            assert!(!has_raw_m4s, "nested child playlist leaked unrewritten segment: {child_body}");
            println!("Sprint 20 live smoke verified nested Master -> Child .m3u8 recursive rewrite!");
        }
        assert!(gateway.unregister_live_hls(&proxied_pl));
    }
}


#[tokio::test]
async fn sprint21_player_v2_cloud_progress_shared_cache_heartbeat_eviction_and_pgc_progress_status() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use wiremock::matchers::{body_string_contains, query_param};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "isLogin": true,
                "mid": 40870994,
                "uname": "测试",
                "face": "",
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf8b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    // 1. Guest short-circuits with 0 HTTP calls to /x/player/wbi/v2
    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert_eq!(
        guest
            .video_cloud_progress(Some("BV1S21TEST01"), None, 21001)
            .await
            .unwrap(),
        None
    );

    // 2. Authed: first call returns last_play_time=95000 (ms), second (after heartbeat) returns -1000 (finished)
    let call_count = Arc::new(AtomicUsize::new(0));
    let counter = call_count.clone();
    Mock::given(method("GET"))
        .and(path("/x/player/wbi/v2"))
        .and(query_param("cid", "21001"))
        .respond_with(move |_req: &wiremock::Request| {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "code": 0,
                    "data": {
                        "last_play_time": 95000,
                        "last_play_cid": "21002",
                        "need_login_subtitle": false,
                        "subtitle": { "subtitles": [] },
                        "view_points": []
                    }
                }))
            } else {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "code": 0,
                    "data": {
                        "last_play_time": -1000,
                        "last_play_cid": 21001,
                        "need_login_subtitle": false,
                        "subtitle": { "subtitles": [] },
                        "view_points": []
                    }
                }))
            }
        })
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/click-interface/web/heartbeat"))
        .and(body_string_contains("cid=21002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s21; bili_jct=csrf-s21; DedeUserID=40870994"),
    )
    .unwrap();

    // Shared cache: subtitle_tracks + video_cloud_progress issue strictly 1 HTTP call
    let _subs = authed
        .subtitle_tracks(Some("BV1S21TEST01"), None, 21001)
        .await
        .unwrap();
    let prog1 = authed
        .video_cloud_progress(Some("BV1S21TEST01"), None, 21001)
        .await
        .unwrap()
        .expect("cloud progress");
    assert_eq!(call_count.load(Ordering::SeqCst), 1);
    assert_eq!(prog1.position_ms, 95_000);
    assert_eq!(prog1.cid, Some(21002));
    assert!(!prog1.finished);

    // Heartbeat on part 2 (cid=21002) with same bvid evicts cached cid=21001 entry too!
    assert!(authed
        .report_heartbeat("BV1S21TEST01", Some(1001), 21002, 180, true)
        .await
        .unwrap());
    let prog2 = authed
        .video_cloud_progress(Some("BV1S21TEST01"), None, 21001)
        .await
        .unwrap()
        .expect("finished progress");
    assert_eq!(call_count.load(Ordering::SeqCst), 2);
    assert!(prog2.finished);
    assert_eq!(prog2.position_ms, 0);

    // 3. PGC detail parses progress.last_time (seconds -> ms, -1 -> finished) & user_status.follow_status
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("ep_id", "216794"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "season_id": 24439,
                "media_id": 102392,
                "season_title": "人生一串",
                "type": 3,
                "cover": "//i0.hdslb.com/pgc.jpg",
                "user_status": {
                    "follow": 1,
                    "follow_status": 2,
                    "progress": {
                        "last_ep_id": 216794,
                        "last_time": 125
                    }
                },
                "episodes": [{
                    "id": 216794,
                    "aid": 25951636,
                    "bvid": "BV1Ws411V75v",
                    "cid": 44308001,
                    "title": "1",
                    "long_title": "无肉不欢",
                    "duration": 1869000,
                    "cover": "//i0.hdslb.com/ep1.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    let signer = authed.get_wbi_signer().await.unwrap();
    let pgc = authed.get_video_detail("ep216794", &signer).await.unwrap();
    let meta = pgc.pgc.expect("pgc meta");
    assert_eq!(meta.last_ep_id, Some(216_794));
    assert_eq!(meta.last_time_ms, Some(125_000));
    assert!(!meta.last_finished);
    assert_eq!(meta.follow_status, Some(2));
}

#[tokio::test]
async fn sprint21_pgc_follow_list_status_filter_and_status_update_401_auth() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_string_contains, header, query_param};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/space/bangumi/follow/list"))
        .and(query_param("vmid", "40870994"))
        .and(query_param("type", "1"))
        .and(query_param("follow_status", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "total": 1,
                "list": [{
                    "season_id": 23850,
                    "media_id": 100850,
                    "title": "经典番剧",
                    "cover": "//i0.hdslb.com/a.jpg",
                    "season_type": 1,
                    "season_type_name": "番剧",
                    "areas": [{ "id": 2, "name": "日本" }],
                    "follow_status": 2,
                    "progress": "看到第3话 05:12",
                    "first_ep": 199612
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/pgc/web/follow/status/update"))
        .and(header("referer", "https://www.bilibili.com/bangumi/play/ss23850"))
        .and(body_string_contains("season_id=23850"))
        .and(body_string_contains("status=3"))
        .and(body_string_contains("csrf=csrf-s21"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "success"
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/pgc/web/follow/status/update"))
        .and(body_string_contains("season_id=99999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -401,
            "message": "未授权"
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s21; bili_jct=csrf-s21; DedeUserID=40870994"),
    )
    .unwrap();

    let page = authed
        .pgc_follow_list_filtered("40870994", 1, 2, 1, 15)
        .await
        .unwrap();
    assert_eq!(page.follow_status, 2);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].follow_status, 2);

    assert!(matches!(
        authed.pgc_follow_list_filtered("40870994", 1, 4, 1, 15).await,
        Err(BilibiliError::InvalidInput(_))
    ));
    assert_eq!(authed.pgc_follow_status_update(23_850, 3).await.unwrap(), 3);
    assert!(matches!(
        authed.pgc_follow_status_update(99_999, 1).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        authed.pgc_follow_status_update(23_850, 0).await,
        Err(BilibiliError::InvalidInput(_))
    ));
}

#[tokio::test]
async fn sprint21_relation_tags_full_crud_members_and_system_tag_hard_guard() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{body_string_contains, header, query_param};

    let server = MockServer::start().await;

    // Guest returns NotAuthenticated
    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(guest.relation_tags().await, Err(BilibiliError::NotAuthenticated)));
    assert!(matches!(guest.relation_tag_members(-10, 1, 20).await, Err(BilibiliError::NotAuthenticated)));
    assert!(matches!(guest.relation_user_tags("10001").await, Err(BilibiliError::NotAuthenticated)));
    assert!(matches!(guest.relation_set_user_tags("10001", &[-10]).await, Err(BilibiliError::NotAuthenticated)));
    assert!(matches!(guest.relation_create_tag("音乐").await, Err(BilibiliError::NotAuthenticated)));

    Mock::given(method("GET"))
        .and(path("/x/relation/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": [
                { "tagid": -10, "name": "特别关注", "count": 2, "tip": "星标" },
                { "tagid": 0, "name": "默认分组", "count": 10, "tip": "" },
                { "tagid": 501, "name": "乐队现场", "count": 3, "tip": "" }
            ]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/relation/tag"))
        .and(query_param("mid", "40870994"))
        .and(query_param("tagid", "-10"))
        .and(query_param("pn", "1"))
        .and(query_param("ps", "20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": [
                {
                    "mid": 10001,
                    "uname": "音乐现场",
                    "face": "//i0.hdslb.com/u1.jpg",
                    "sign": "Live",
                    "attribute": 6,
                    "mtime": 1700000001
                },
                {
                    "mid": 10002,
                    "uname": "无attribute真实成员",
                    "face": "//i0.hdslb.com/u2.jpg",
                    "sign": "Real Bilibili /x/relation/tag omits attribute",
                    "mtime": 1700000002
                }
            ]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/relation/tag/user"))
        .and(query_param("fid", "10001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "501": "乐队现场", "-10": "特别关注" }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/relation/tag/user"))
        .and(query_param("fid", "10002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": []
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/relation/tags/addUsers"))
        .and(body_string_contains("fids=10001"))
        .and(body_string_contains("tagids=0"))
        .and(body_string_contains("csrf=csrf-s21"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/relation/tag/create"))
        .and(header("referer", "https://space.bilibili.com/"))
        .and(body_string_contains("tag=%E6%96%B0%E5%88%86%E7%BB%84"))
        .and(body_string_contains("csrf=csrf-s21"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "tagid": 777 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/relation/tag/update"))
        .and(body_string_contains("tagid=777"))
        .and(body_string_contains("name=%E6%94%B9%E5%90%8D%E5%90%8E"))
        .and(body_string_contains("csrf=csrf-s21"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/x/relation/tag/del"))
        .and(body_string_contains("tagid=777"))
        .and(body_string_contains("csrf=csrf-s21"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "0"
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s21; bili_jct=csrf-s21; DedeUserID=40870994"),
    )
    .unwrap();

    // System tag hard guard: tag_id <= 0 rejected BEFORE any HTTP request
    assert!(matches!(authed.relation_rename_tag(-10, "坏改").await, Err(BilibiliError::InvalidInput(_))));
    assert!(matches!(authed.relation_rename_tag(0, "坏改").await, Err(BilibiliError::InvalidInput(_))));
    assert!(matches!(authed.relation_delete_tag(-10).await, Err(BilibiliError::InvalidInput(_))));
    assert!(matches!(authed.relation_delete_tag(0).await, Err(BilibiliError::InvalidInput(_))));
    assert!(matches!(authed.relation_create_tag("   ").await, Err(BilibiliError::InvalidInput(_))));
    assert!(matches!(authed.relation_create_tag("一二三四五六七八九十十一十二十三十四十五十六十七").await, Err(BilibiliError::InvalidInput(_))));

    let tags = authed.relation_tags().await.unwrap();
    assert_eq!(tags.len(), 3);
    assert!(tags[0].is_special && !tags[0].is_default && tags[0].tag_id == -10);
    assert!(tags[1].is_default && !tags[1].is_special && tags[1].tag_id == 0);

    let members = authed.relation_tag_members(-10, 1, 20).await.unwrap();
    assert_eq!(members.items.len(), 2);
    assert_eq!(members.items[0].mid, "10001");
    assert!(members.items[0].following);
    assert!(members.items[0].mutual);
    assert_eq!(members.items[1].mid, "10002");
    assert!(
        members.items[1].following,
        "/x/relation/tag omits attribute on live Bilibili responses; group members must always be marked following=true"
    );
    assert!(!members.items[1].mutual);

    assert_eq!(authed.relation_user_tags("10001").await.unwrap(), vec![-10, 501]);
    assert!(authed.relation_user_tags("10002").await.unwrap().is_empty());

    // Empty tag_ids normalizes to [0] (default group)
    assert_eq!(authed.relation_set_user_tags("10001", &[]).await.unwrap(), vec![0]);

    let created = authed.relation_create_tag("新分组").await.unwrap();
    assert_eq!(created.tag_id, 777);
    assert_eq!(created.name, "新分组");
    authed.relation_rename_tag(777, "改名后").await.unwrap();
    authed.relation_delete_tag(777).await.unwrap();
}

#[tokio::test]
async fn sprint21_pgc_detail_merges_authenticated_user_status_and_degrades_gracefully() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use wiremock::matchers::{header, query_param};
    use wiremock::{Request, Respond};

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    // Case 1: CDN-cached `/pgc/view/web/season` returns zeroed user_status without progress,
    // while authenticated `/pgc/view/web/season/user/status?season_id=34430` returns real follow & progress.
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("season_id", "34430"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "season_id": 34430,
                "media_id": 28229899,
                "season_title": "咒术回战",
                "type": 1,
                "cover": "//i0.hdslb.com/jjk.jpg",
                "user_status": {
                    "area_limit": 0,
                    "ban_area_show": 0,
                    "follow": 0,
                    "follow_status": 0,
                    "login": 0,
                    "pay": 0,
                    "sponsor": 0
                },
                "episodes": [
                    {
                        "id": 374625,
                        "aid": 111001,
                        "bvid": "BV1JJK000001",
                        "cid": 500001,
                        "title": "1",
                        "long_title": "两面宿傩",
                        "duration": 1440000,
                        "cover": "//i0.hdslb.com/ep1.jpg"
                    },
                    {
                        "id": 374626,
                        "aid": 111002,
                        "bvid": "BV1JJK000002",
                        "cid": 500002,
                        "title": "2",
                        "long_title": "为了自己",
                        "duration": 1440000,
                        "cover": "//i0.hdslb.com/ep2.jpg"
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    struct CountingUserStatusResponder(Arc<AtomicUsize>);
    impl Respond for CountingUserStatusResponder {
        fn respond(&self, _request: &Request) -> ResponseTemplate {
            self.0.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0,
                "message": "success",
                "result": {
                    "area_limit": 0,
                    "follow": 1,
                    "follow_status": 2,
                    "login": 1,
                    "progress": {
                        "last_ep_id": 374626,
                        "last_ep_index": "第2话",
                        "last_time": 248
                    }
                }
            }))
        }
    }

    let status_calls = Arc::new(AtomicUsize::new(0));
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season/user/status"))
        .and(query_param("season_id", "34430"))
        .and(header("referer", "https://www.bilibili.com/bangumi/play/ss34430"))
        .respond_with(CountingUserStatusResponder(status_calls.clone()))
        .mount(&server)
        .await;

    // Case 2: Unfollowed user gets Bilibili placeholder `follow: 0, follow_status: 2` + finished progress (`last_time: -1`).
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("season_id", "34431"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "season_id": 34431,
                "media_id": 28229900,
                "season_title": "未追番剧",
                "type": 1,
                "cover": "//i0.hdslb.com/unfollowed.jpg",
                "episodes": [{
                    "id": 374701,
                    "aid": 111011,
                    "bvid": "BV1UNF000001",
                    "cid": 500011,
                    "title": "1",
                    "duration": 1200000,
                    "cover": "//i0.hdslb.com/u1.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season/user/status"))
        .and(query_param("season_id", "34431"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "message": "success",
            "result": {
                "follow": 0,
                "follow_status": 2,
                "login": 1,
                "progress": {
                    "last_ep_id": 374701,
                    "last_time": -1
                }
            }
        })))
        .mount(&server)
        .await;

    // Case 3: `/pgc/view/web/season/user/status` returns HTTP 500 -> graceful degradation without blocking detail load.
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("season_id", "34432"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "season_id": 34432,
                "media_id": 28229901,
                "season_title": "降级测试番",
                "type": 1,
                "cover": "//i0.hdslb.com/fallback.jpg",
                "user_status": {
                    "follow": 1,
                    "follow_status": 3,
                    "progress": {
                        "last_ep_id": 374801,
                        "last_time": 60
                    }
                },
                "episodes": [{
                    "id": 374801,
                    "aid": 111021,
                    "bvid": "BV1FBK000001",
                    "cid": 500021,
                    "title": "1",
                    "duration": 1500000,
                    "cover": "//i0.hdslb.com/f1.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season/user/status"))
        .and(query_param("season_id", "34432"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s21; bili_jct=csrf-s21; DedeUserID=40870994"),
    )
    .unwrap();
    let signer = authed.get_wbi_signer().await.unwrap();

    // Verify Case 1: merged authenticated status & automatic last_ep_id target selection
    let d1 = authed.get_video_detail("ss34430", &signer).await.unwrap();
    let p1 = d1.pgc.expect("pgc meta");
    assert_eq!(status_calls.load(Ordering::SeqCst), 1);
    assert!(p1.following);
    assert_eq!(p1.follow_status, Some(2));
    assert_eq!(p1.last_ep_id, Some(374_626));
    assert_eq!(p1.last_time_ms, Some(248_000));
    assert!(!p1.last_finished);
    assert_eq!(p1.ep_id, 374_626);
    assert!(d1.relation.expect("relation").following);

    // Verify Case 2: unfollowed placeholder `follow_status: 2` maps to `None` while finished progress is preserved
    let d2 = authed.get_video_detail("ss34431", &signer).await.unwrap();
    let p2 = d2.pgc.expect("pgc meta");
    assert!(!p2.following);
    assert_eq!(p2.follow_status, None);
    assert_eq!(p2.last_ep_id, Some(374_701));
    assert_eq!(p2.last_time_ms, None);
    assert!(p2.last_finished);

    // Verify Case 3: HTTP 500 on user/status gracefully falls back to season.user_status
    let d3 = authed.get_video_detail("ss34432", &signer).await.unwrap();
    let p3 = d3.pgc.expect("pgc meta");
    assert!(p3.following);
    assert_eq!(p3.follow_status, Some(3));
    assert_eq!(p3.last_ep_id, Some(374_801));
    assert_eq!(p3.last_time_ms, Some(60_000));

    // Verify Case 4: Guest does not call `/pgc/view/web/season/user/status`
    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    let d4 = guest.get_video_detail("ss34430", &signer).await.unwrap();
    let p4 = d4.pgc.expect("pgc meta");
    assert_eq!(status_calls.load(Ordering::SeqCst), 1);
    assert!(!p4.following);
    assert_eq!(p4.follow_status, None);
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 21 verification"]
async fn live_smoke_sprint21_pgc_follow_status_filter_and_player_v2_readonly() {
    let client = BilibiliClient::new().unwrap();

    // 1. Live read-only verify /x/space/bangumi/follow/list?follow_status={0,2,3}
    let all = client
        .pgc_follow_list_filtered("12515683", 1, 0, 1, 5)
        .await
        .unwrap();
    assert_eq!(all.follow_status, 0);
    assert!(all.total > 0, "expected public user 12515683 to have bangumi follows");

    let watching = client
        .pgc_follow_list_filtered("12515683", 1, 2, 1, 5)
        .await
        .unwrap();
    assert_eq!(watching.follow_status, 2);
    for item in &watching.items {
        assert_eq!(item.follow_status, 2);
    }

    // 2. Guest video_cloud_progress short-circuits cleanly to None (0 errors)
    assert_eq!(
        client
            .video_cloud_progress(Some("BV1xx411c7mD"), None, 62131)
            .await
            .unwrap(),
        None
    );

    // 3. Player v2 real schema (including last_play_time & last_play_cid) deserializes cleanly
    let subs = client
        .subtitle_tracks(Some("BV1xx411c7mD"), None, 62131)
        .await
        .unwrap();
    assert_eq!(subs.cid, 62131);

    // 4. Live read-only check of `/pgc/view/web/season` + `/pgc/view/web/season/user/status?season_id=34430`
    let probe_client = BilibiliClient::for_test_with_session(
        "https://api.bilibili.com".to_string(),
        Some("DedeUserID=0"),
    )
    .unwrap();
    let signer = probe_client.get_wbi_signer().await.unwrap();
    let pgc = probe_client
        .get_video_detail("ss34430", &signer)
        .await
        .unwrap();
    let meta = pgc.pgc.expect("pgc meta for ss34430");
    assert_eq!(meta.season_id, 34_430);
    assert!(!meta.following);
    assert_eq!(meta.follow_status, None);
}

#[tokio::test]
async fn sprint22_comment_mentions_message_like_state_and_pgc_timeline_cache_refresh() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{header, query_param};
    use wiremock::{Request, Respond};

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    // 1. Comments `content.members` (string mid, numeric mid, invalid mid filtered, sub-reply mentions)
    Mock::given(method("GET"))
        .and(path("/x/v2/reply/wbi/main"))
        .and(query_param("oid", "22001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "all_count": 1, "next": 1, "is_end": true },
                "replies": [{
                    "rpid": 326986585040_u64,
                    "root": 0,
                    "parent": 0,
                    "like": 15,
                    "rcount": 1,
                    "ctime": 1700000100,
                    "action": 0,
                    "member": { "mid": "10001", "uname": "评论者A", "avatar": "//i0.hdslb.com/a.jpg", "level_info": { "current_level": 6 } },
                    "content": {
                        "message": "@滑稽子- @带空格.用户 一起看现场",
                        "members": [
                            { "mid": "1418029998", "uname": "滑稽子-" },
                            { "mid": 20002, "uname": "带空格.用户" },
                            { "mid": "0", "uname": "无效零ID" },
                            { "mid": "not-a-num", "uname": "非数字ID" },
                            { "mid": "30003", "uname": "   " }
                        ]
                    },
                    "replies": [{
                        "rpid": 326986585041_u64,
                        "root": 326986585040_u64,
                        "parent": 326986585040_u64,
                        "like": 2,
                        "rcount": 0,
                        "ctime": 1700000200,
                        "action": 0,
                        "member": { "mid": "10002", "uname": "楼中楼B", "avatar": "//i0.hdslb.com/b.jpg", "level_info": { "current_level": 5 } },
                        "content": {
                            "message": "回复 @滑稽子- : 冲！",
                            "members": [
                                { "mid": "1418029998", "uname": "滑稽子-" }
                            ]
                        }
                    }]
                }]
            }
        })))
        .mount(&server)
        .await;

    // 2. Message `like_state` dual-position parsing (inside `item` vs on `entry`)
    Mock::given(method("GET"))
        .and(path("/x/msgfeed/reply"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "id": 0, "time": 0, "is_end": true },
                "items": [{
                    "id": 2201,
                    "reply_time": 1700001000,
                    "like_state": 0,
                    "user": { "mid": 10002, "nickname": "吉他听众", "avatar": "//i0.hdslb.com/u.jpg" },
                    "item": {
                        "subject_id": 22001,
                        "root_id": 9001,
                        "source_id": 9002,
                        "business_id": 1,
                        "type": "reply",
                        "title": "现场版",
                        "uri": "https://www.bilibili.com/video/BV1S22TEST01",
                        "source_content": "太好听了",
                        "like_state": 1
                    }
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/msgfeed/at"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "id": 0, "time": 0, "is_end": true },
                "items": [
                    {
                        "id": 2202,
                        "at_time": 1700002000,
                        "like_state": 1,
                        "user": { "mid": 10003, "nickname": "乐队官号", "avatar": "//i0.hdslb.com/u2.jpg" },
                        "item": {
                            "subject_id": 9876543210123456789_u64,
                            "root_id": 0,
                            "source_id": 9010,
                            "business_id": 17,
                            "type": "dynamic",
                            "business": "dynamic",
                            "title": "排练动态",
                            "uri": "https://t.bilibili.com/9876543210123456789",
                            "source_content": "@今春杪 来看动态"
                        }
                    },
                    {
                        "id": 2203,
                        "at_time": 1700001500,
                        "like_state": 0,
                        "user": { "mid": 10004, "nickname": "听众C", "avatar": "//i0.hdslb.com/u3.jpg" },
                        "item": {
                            "subject_id": 22001,
                            "source_id": 9011,
                            "business_id": 1,
                            "title": "现场版",
                            "uri": "https://www.bilibili.com/video/BV1S22TEST01",
                            "source_content": "未赞@通知"
                        }
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    // 3. `/pgc/web/timeline` result/data envelopes, follows="-" cleanup, 10m cache & force_refresh bypass
    struct TimelineCounter(Arc<AtomicUsize>);
    impl Respond for TimelineCounter {
        fn respond(&self, _request: &Request) -> ResponseTemplate {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0,
                "message": "success",
                "result": [{
                    "date": "12-14",
                    "date_ts": 1797177600,
                    "day_of_week": 1,
                    "is_today": 1,
                    "episodes": [{
                        "season_id": 34430,
                        "episode_id": 374625,
                        "title": format!("咒术回战 #{n}"),
                        "cover": "",
                        "square_cover": "",
                        "ep_cover": "http://i0.hdslb.com/bfs/ep.jpg",
                        "pub_time": "00:30",
                        "pub_ts": 1797179400,
                        "pub_index": "第12话",
                        "published": 1,
                        "delay": 0,
                        "delay_index": "",
                        "delay_reason": "",
                        "follows": "-"
                    }]
                }]
            }))
        }
    }

    let anime_calls = Arc::new(AtomicUsize::new(0));
    Mock::given(method("GET"))
        .and(path("/pgc/web/timeline"))
        .and(header("referer", "https://www.bilibili.com/anime/timeline/"))
        .and(query_param("types", "1"))
        .and(query_param("before", "6"))
        .and(query_param("after", "6"))
        .respond_with(TimelineCounter(anime_calls.clone()))
        .mount(&server)
        .await;

    // Guochuang (types=4) using `data` fallback envelope + `ep_id` alias + delay=1
    Mock::given(method("GET"))
        .and(path("/pgc/web/timeline"))
        .and(query_param("types", "4"))
        .and(query_param("before", "2"))
        .and(query_param("after", "3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": [{
                "date": "12-14",
                "date_ts": 1797177600,
                "day_of_week": 1,
                "is_today": true,
                "episodes": [{
                    "season_id": 40001,
                    "ep_id": 700001,
                    "title": "凡人修仙传",
                    "cover": "//i0.hdslb.com/bfs/gc.jpg",
                    "pub_time": "11:00",
                    "pub_ts": 1797217200,
                    "pub_index": "第118话",
                    "published": 0,
                    "delay": 1,
                    "delay_index": "第118话",
                    "delay_reason": "本周停更",
                    "follows": "912万追番"
                }]
            }]
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s22; bili_jct=csrf-s22; DedeUserID=40870994"),
    )
    .unwrap();

    // Assert Pillar 1 mentions parsing
    let comments = authed.comments_main(22_001, "hot", 0, None).await.unwrap();
    assert_eq!(comments.items.len(), 1);
    let c0 = &comments.items[0];
    assert_eq!(c0.mentions.len(), 2);
    assert_eq!(c0.mentions.get("滑稽子-").map(String::as_str), Some("1418029998"));
    assert_eq!(c0.mentions.get("带空格.用户").map(String::as_str), Some("20002"));
    assert_eq!(
        c0.replies_preview[0].mentions.get("滑稽子-").map(String::as_str),
        Some("1418029998")
    );

    // Assert Pillar 2 dual-position like_state
    let replies_msg = authed.messages_reply(None, None).await.unwrap();
    assert!(replies_msg.items[0].target.as_ref().unwrap().liked);
    let at_msg = authed.messages_at(None, None).await.unwrap();
    assert!(at_msg.items[0].target.as_ref().unwrap().liked);
    assert!(!at_msg.items[1].target.as_ref().unwrap().liked);

    // Assert Pillar 3 pgc_timeline validation, follows="-" cleanup, http->https cover, cache & force_refresh
    assert!(matches!(
        authed.pgc_timeline(2, 6, 6, false).await,
        Err(BilibiliError::InvalidInput(_))
    ));
    let t1 = authed.pgc_timeline(1, 9, 8, false).await.unwrap();
    assert_eq!(anime_calls.load(Ordering::SeqCst), 1);
    assert_eq!(t1.timeline_type, 1);
    assert_eq!(t1.days.len(), 1);
    assert!(t1.days[0].is_today);
    let ep = &t1.days[0].episodes[0];
    assert_eq!(ep.title, "咒术回战 #1");
    assert_eq!(ep.cover_url, "https://i0.hdslb.com/bfs/ep.jpg");
    assert_eq!(ep.follows, "");
    assert!(ep.published);
    assert!(!ep.delayed);

    // Second call hits 10m TTL cache
    let t1_cached = authed.pgc_timeline(1, 6, 6, false).await.unwrap();
    assert_eq!(anime_calls.load(Ordering::SeqCst), 1);
    assert_eq!(t1_cached.days[0].episodes[0].title, "咒术回战 #1");

    // force_refresh bypasses cache
    let t1_fresh = authed.pgc_timeline(1, 6, 6, true).await.unwrap();
    assert_eq!(anime_calls.load(Ordering::SeqCst), 2);
    assert_eq!(t1_fresh.days[0].episodes[0].title, "咒术回战 #2");

    // Guest works too & `data` fallback envelope works
    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    let t4 = guest.pgc_timeline(4, 2, 3, false).await.unwrap();
    assert_eq!(t4.timeline_type, 4);
    let ep4 = &t4.days[0].episodes[0];
    assert_eq!(ep4.ep_id, 700_001);
    assert_eq!(ep4.cover_url, "https://i0.hdslb.com/bfs/gc.jpg");
    assert!(ep4.delayed);
    assert_eq!(ep4.delay_reason, "本周停更");
    assert_eq!(ep4.follows, "912万追番");
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili /pgc/web/timeline endpoints for Sprint 22 verification"]
async fn live_smoke_sprint22_pgc_timeline_readonly() {
    let client = BilibiliClient::new().unwrap();

    for timeline_type in [1_u8, 4_u8] {
        let res = client.pgc_timeline(timeline_type, 6, 6, false).await.unwrap();
        assert_eq!(res.timeline_type, timeline_type);
        assert!(res.days.len() >= 7, "expected >= 7 days for type {timeline_type}");
        assert_eq!(
            res.days.iter().filter(|d| d.is_today).count(),
            1,
            "expected exactly 1 today entry for type {timeline_type}"
        );
        for day in &res.days {
            assert!((1..=7).contains(&day.day_of_week));
            for ep in &day.episodes {
                assert_ne!(ep.follows, "-", "follows='-' must be normalized to empty string");
                assert!(
                    !ep.cover_url.starts_with("http://"),
                    "cover_url must be normalized to https: {}",
                    ep.cover_url
                );
            }
        }
    }
}

#[tokio::test]
async fn sprint23_ai_summary_states_cache_clear_and_emote_panel_fallback_text_guard() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use miaobb_native_core::infrastructure::bilibili::BilibiliError;
    use wiremock::matchers::{header, query_param};
    use wiremock::{Request, Respond};

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    // 1. AI Summary: available (counted), empty (code=1), unsupported (code=-1)
    struct AiSummaryCounter(Arc<AtomicUsize>);
    impl Respond for AiSummaryCounter {
        fn respond(&self, _request: &Request) -> ResponseTemplate {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0,
                "data": {
                    "code": 0,
                    "model_result": {
                        "result_type": 2,
                        "summary": format!("<b>核心摘要 #{n}</b>：吉他前奏与副歌编排"),
                        "outline": [{
                            "title": "<em>前奏段落</em>",
                            "timestamp": "18",
                            "part_outline": [
                                { "timestamp": 18, "content": "分解和弦引入" },
                                { "timestamp": "75", "content": "鼓组切入" }
                            ]
                        }]
                    }
                }
            }))
        }
    }

    let ai_calls = Arc::new(AtomicUsize::new(0));
    Mock::given(method("GET"))
        .and(path("/x/web-interface/view/conclusion/get"))
        .and(query_param("bvid", "BV1S23AVAIL1"))
        .and(query_param("cid", "23001"))
        .and(query_param("up_mid", "10001"))
        .and(header("referer", "https://www.bilibili.com/video/BV1S23AVAIL1"))
        .respond_with(AiSummaryCounter(ai_calls.clone()))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/view/conclusion/get"))
        .and(query_param("bvid", "BV1S23EMPTY1"))
        .and(query_param("cid", "23002"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "code": 1, "model_result": { "result_type": 0, "summary": "", "outline": [] } }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/view/conclusion/get"))
        .and(query_param("bvid", "BV1S23UNSUP1"))
        .and(query_param("cid", "23003"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "code": -1, "model_result": null }
        })))
        .mount(&server)
        .await;

    // 2. Emote panel: authed user panel (reply -> non-empty, dynamic -> empty triggers fallback to package?ids=1,4)
    let user_panel_calls = Arc::new(AtomicUsize::new(0));
    struct UserPanelCounter(Arc<AtomicUsize>);
    impl Respond for UserPanelCounter {
        fn respond(&self, _request: &Request) -> ResponseTemplate {
            self.0.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0,
                "data": {
                    "packages": [
                        {
                            "id": 1,
                            "text": "小黄脸",
                            "url": "//i0.hdslb.com/bfs/emote/pkg1.png",
                            "type": 1,
                            "emote": [
                                {
                                    "id": 101,
                                    "text": "[doge]",
                                    "url": "http://i0.hdslb.com/bfs/emote/doge.png",
                                    "type": 1,
                                    "meta": { "size": 1 }
                                },
                                {
                                    "id": 102,
                                    "text": "[热词系列_妙啊]",
                                    "url": "//i0.hdslb.com/bfs/emote/miao.png",
                                    "type": 2,
                                    "meta": { "size": 2 }
                                }
                            ]
                        },
                        {
                            "id": 4,
                            "text": "颜文字",
                            "url": "https://i0.hdslb.com/bfs/emote/kaomoji.png",
                            "type": 4,
                            "emote": [
                                {
                                    "id": 2185,
                                    "text": "( ゜- ゜)つロ",
                                    "url": "( ゜- ゜)つロ",
                                    "type": 4,
                                    "meta": { "size": 1 }
                                }
                            ]
                        }
                    ]
                }
            }))
        }
    }

    Mock::given(method("GET"))
        .and(path("/x/emote/user/panel/web"))
        .and(query_param("business", "reply"))
        .respond_with(UserPanelCounter(user_panel_calls.clone()))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/emote/user/panel/web"))
        .and(query_param("business", "dynamic"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "packages": [] }
        })))
        .mount(&server)
        .await;

    let public_pkg_calls = Arc::new(AtomicUsize::new(0));
    struct PublicPkgCounter(Arc<AtomicUsize>);
    impl Respond for PublicPkgCounter {
        fn respond(&self, _request: &Request) -> ResponseTemplate {
            self.0.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "code": 0,
                "data": {
                    "packages": [
                        {
                            "id": 1,
                            "text": "小黄脸",
                            "url": "https://i0.hdslb.com/bfs/emote/pub1.png",
                            "type": 1,
                            "emote": [{
                                "id": 100,
                                "text": "[微笑]",
                                "url": "https://i0.hdslb.com/bfs/emote/smile.png",
                                "type": 1,
                                "meta": { "size": 1 }
                            }]
                        },
                        {
                            "id": 4,
                            "text": "颜文字",
                            "url": "not-a-url",
                            "type": 4,
                            "emote": [{
                                "id": 2185,
                                "text": "( ゜- ゜)つロ",
                                "url": "( ゜- ゜)つロ",
                                "type": 4,
                                "meta": { "size": 1 }
                            }]
                        }
                    ]
                }
            }))
        }
    }

    Mock::given(method("GET"))
        .and(path("/x/emote/package"))
        .and(query_param("ids", "1,4"))
        .respond_with(PublicPkgCounter(public_pkg_calls.clone()))
        .mount(&server)
        .await;

    // Guest short-circuits AI summary (0 HTTP calls) and fetches public emote package directly
    let guest = BilibiliClient::for_test(server.uri()).unwrap();
    assert!(matches!(
        guest.video_ai_summary("BV1S23AVAIL1", 23_001, Some("10001")).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert_eq!(ai_calls.load(Ordering::SeqCst), 0);

    let guest_panel = guest.comments_emote_panel("reply").await.unwrap();
    assert_eq!(public_pkg_calls.load(Ordering::SeqCst), 1);
    assert_eq!(user_panel_calls.load(Ordering::SeqCst), 0);
    assert_eq!(guest_panel.packages.len(), 2);
    assert_eq!(guest_panel.packages[1].icon_url, None);
    assert_eq!(guest_panel.packages[1].emotes[0].url, None);
    assert!(guest_panel.packages[1].emotes[0].is_text);
    // Cache hit for guest
    let _ = guest.comments_emote_panel("reply").await.unwrap();
    assert_eq!(public_pkg_calls.load(Ordering::SeqCst), 1);

    // Authenticated client tests
    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s23; bili_jct=csrf-s23; DedeUserID=40870994"),
    )
    .unwrap();

    // Reject PGC IDs
    assert!(matches!(
        authed.video_ai_summary("ep374625", 23_001, None).await,
        Err(BilibiliError::InvalidInput(_))
    ));

    // Available + HTML stripped + 15m cache hit
    let s1 = authed
        .video_ai_summary("BV1S23AVAIL1", 23_001, Some("10001"))
        .await
        .unwrap();
    assert_eq!(ai_calls.load(Ordering::SeqCst), 1);
    assert_eq!(s1.status, "available");
    assert_eq!(s1.summary, "核心摘要 #1：吉他前奏与副歌编排");
    assert_eq!(s1.outline[0].title, "前奏段落");
    assert_eq!(s1.outline[0].timestamp, 18);
    assert_eq!(s1.outline[0].part_outline[1].timestamp, 75);

    let s1_cached = authed
        .video_ai_summary("BV1S23AVAIL1", 23_001, Some("10001"))
        .await
        .unwrap();
    assert_eq!(ai_calls.load(Ordering::SeqCst), 1);
    assert_eq!(s1_cached.summary, s1.summary);

    // Empty & Unsupported
    let s_empty = authed
        .video_ai_summary("BV1S23EMPTY1", 23_002, None)
        .await
        .unwrap();
    assert_eq!(s_empty.status, "empty");
    let s_unsup = authed
        .video_ai_summary("BV1S23UNSUP1", 23_003, None)
        .await
        .unwrap();
    assert_eq!(s_unsup.status, "unsupported");

    // Authed emote panel (reply hits user/panel/web, normalizes http/protocol-relative to https, preserves size=2 & text guard)
    let auth_panel = authed.comments_emote_panel("reply").await.unwrap();
    assert_eq!(user_panel_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        auth_panel.packages[0].icon_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/emote/pkg1.png")
    );
    assert_eq!(
        auth_panel.packages[0].emotes[0].url.as_deref(),
        Some("https://i0.hdslb.com/bfs/emote/doge.png")
    );
    assert_eq!(auth_panel.packages[0].emotes[1].size, 2);
    assert_eq!(auth_panel.packages[1].emotes[0].url, None);
    assert!(auth_panel.packages[1].emotes[0].is_text);

    // Authed empty user/panel/web for dynamic falls back to /x/emote/package?ids=1,4
    let dyn_panel = authed.comments_emote_panel("dynamic").await.unwrap();
    assert_eq!(public_pkg_calls.load(Ordering::SeqCst), 2);
    assert_eq!(dyn_panel.business, "dynamic");
    assert_eq!(dyn_panel.packages.len(), 2);

    // Invalid business rejected
    assert!(matches!(
        authed.comments_emote_panel("invalid").await,
        Err(BilibiliError::InvalidInput(_))
    ));

    // clear_session() evicts both ai_summary_cache & emote_panel_cache
    authed.clear_session();
    assert!(matches!(
        authed.video_ai_summary("BV1S23AVAIL1", 23_001, Some("10001")).await,
        Err(BilibiliError::NotAuthenticated)
    ));
    // After clear_session, client is guest -> hits /x/emote/package instead of cached authed user panel
    let post_logout_panel = authed.comments_emote_panel("reply").await.unwrap();
    assert_eq!(public_pkg_calls.load(Ordering::SeqCst), 3);
    assert_eq!(post_logout_panel.packages[0].emotes[0].text, "[微笑]");
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili /x/emote/package endpoint for Sprint 23 verification"]
async fn live_smoke_sprint23_emote_panel_readonly() {
    let client = BilibiliClient::new().unwrap();
    let panel = client.comments_emote_panel("reply").await.unwrap();
    assert_eq!(panel.business, "reply");
    assert!(
        panel.packages.len() >= 2,
        "expected >= 2 public emote packages (ids=1,4)"
    );
    let yellow = panel
        .packages
        .iter()
        .find(|p| p.id == 1)
        .expect("package id=1 小黄脸");
    assert!(
        yellow.emotes.len() >= 100,
        "expected >= 100 yellow-face emotes, got {}",
        yellow.emotes.len()
    );
    assert!(yellow.emotes.iter().all(|e| {
        e.url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://"))
            && !e.is_text
    }));

    let kaomoji = panel
        .packages
        .iter()
        .find(|p| p.id == 4)
        .expect("package id=4 颜文字");
    assert!(
        kaomoji.emotes.len() >= 20,
        "expected >= 20 kaomoji items, got {}",
        kaomoji.emotes.len()
    );
    assert!(
        kaomoji.emotes.iter().all(|e| e.url.is_none() && e.is_text),
        "all type=4 kaomoji emotes must have url=None and is_text=true"
    );
}

#[tokio::test]
async fn sprint24_cloud_fav_sort_search_pubtime_portal_live_and_space_coins_likes() {
    use miaobb_native_core::infrastructure::bilibili::{
        BilibiliError, normalize_cloud_favorite_order, resolve_pubtime_bounds,
    };
    use wiremock::matchers::{header, query_param, query_param_is_missing};

    // Pure helper checks
    assert_eq!(normalize_cloud_favorite_order(None), "mtime");
    assert_eq!(normalize_cloud_favorite_order(Some("view")), "view");
    assert_eq!(normalize_cloud_favorite_order(Some("pubtime")), "pubtime");
    assert_eq!(normalize_cloud_favorite_order(Some("bad_order")), "mtime");
    assert_eq!(resolve_pubtime_bounds(None, 1_750_000_000), None);
    assert_eq!(resolve_pubtime_bounds(Some("all"), 1_750_000_000), None);
    assert_eq!(
        resolve_pubtime_bounds(Some("1d"), 1_750_000_000),
        Some((1_750_000_000 - 86_400, 1_750_000_000))
    );
    assert_eq!(
        resolve_pubtime_bounds(Some("7d"), 1_750_000_000),
        Some((1_750_000_000 - 7 * 86_400, 1_750_000_000))
    );
    assert_eq!(
        resolve_pubtime_bounds(Some("180d"), 1_750_000_000),
        Some((1_750_000_000 - 180 * 86_400, 1_750_000_000))
    );

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "TEST-BUVID3-S24", "b_4": "TEST-BUVID4-S24" }
        })))
        .mount(&server)
        .await;

    // 1a. Cloud favorite resources with `order=view` + `keyword`
    Mock::given(method("GET"))
        .and(path("/x/v3/fav/resource/list"))
        .and(query_param("media_id", "4078704583"))
        .and(query_param("order", "view"))
        .and(query_param("type", "0"))
        .and(query_param("keyword", "现场"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "info": { "id": 4078704583_u64, "title": "精选现场", "media_count": 2 },
                "medias": [{
                    "id": 1001,
                    "bvid": "BV1S24VIEW01",
                    "title": "高播现场",
                    "cover": "http://i0.hdslb.com/v1.jpg",
                    "duration": 210,
                    "pubtime": 1700000100,
                    "fav_time": 1700000200,
                    "attr": 0,
                    "upper": { "mid": 10001, "name": "UP" },
                    "cnt_info": { "play": 5000000, "danmaku": 1200 }
                }],
                "has_more": false
            }
        })))
        .mount(&server)
        .await;

    // 1b. Search pubtimeRange: `all` omits pubtime_begin_s/end_s; `1d` triggers v_voucher fallback WITH pubtime params
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("keyword", "不限时间"))
        .and(query_param_is_missing("pubtime_begin_s"))
        .and(query_param_is_missing("pubtime_end_s"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "result": [{
                    "bvid": "BV1S24ALL001",
                    "title": "全时段视频",
                    "author": "UP",
                    "duration": "03:20",
                    "play": 1200,
                    "pic": "//i0.hdslb.com/a.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("keyword", "一天内热点"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "v_voucher": "voucher_guest_blocked",
                "numResults": 0,
                "result": []
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/search/type"))
        .and(query_param("keyword", "一天内热点"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "result": [{
                    "bvid": "BV1S24DAY001",
                    "title": "24小时内降级命中",
                    "author": "新闻台",
                    "duration": "04:15",
                    "play": 9800,
                    "pic": "//i0.hdslb.com/day.jpg"
                }]
            }
        })))
        .mount(&server)
        .await;

    // 2. Following portal with `live_users.items` (including `room_id: 0` fallback from `jump_url`)
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/portal"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "up_list": [{
                    "mid": 10001,
                    "uname": "音乐现场",
                    "face": "//i0.hdslb.com/up1.jpg",
                    "has_update": true
                }],
                "live_users": {
                    "count": 2,
                    "items": [
                        {
                            "mid": 10001,
                            "uname": "音乐现场",
                            "face": "http://i0.hdslb.com/live1.jpg",
                            "room_id": 21452505,
                            "title": "深夜吉他弹唱"
                        },
                        {
                            "mid": "10002",
                            "uname": "黑胶留声机",
                            "face": "//i0.hdslb.com/live2.jpg",
                            "room_id": 0,
                            "jump_url": "https://live.bilibili.com/22637261?broadcast_type=0",
                            "title": "<em>爵士</em>专场"
                        },
                        {
                            "mid": "10003",
                            "uname": "无房间号忽略",
                            "face": "//i0.hdslb.com/live3.jpg",
                            "room_id": 0,
                            "jump_url": "https://www.bilibili.com/"
                        }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    // 3. Space coined (Array) / liked ({ list: [] }) / privacy (53013) / unauthed (-101)
    Mock::given(method("GET"))
        .and(path("/x/space/coin/video"))
        .and(query_param("vmid", "208259"))
        .and(header("referer", "https://space.bilibili.com/208259/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": [{
                "bvid": "BV1S24COIN01",
                "aid": 24001,
                "title": "投币精选",
                "pic": "http://i2.hdslb.com/bfs/archive/coin1.jpg",
                "duration": 994,
                "pubdate": 1795665600,
                "owner": { "mid": 125526, "name": "-LKs-", "face": "//i0.hdslb.com/lks.jpg" },
                "stat": { "view": 1038674, "danmaku": 1783 }
            }]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/space/like/video"))
        .and(query_param("vmid", "208259"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "list": [{
                    "bvid": "BV1S24LIKE01",
                    "aid": 24002,
                    "title": "点赞精选",
                    "pic": "//i1.hdslb.com/bfs/archive/like1.jpg",
                    "duration": 305,
                    "pubdate": 1795665700,
                    "owner": { "mid": "946974", "name": "影视飓风", "face": "http://i0.hdslb.com/ms.jpg" },
                    "stat": { "view": 500000, "danmaku": 900 }
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/space/coin/video"))
        .and(query_param("vmid", "946974"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 53013,
            "message": "用户隐私设置未公开",
            "data": null
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/space/like/video"))
        .and(query_param("vmid", "401401"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": -101,
            "message": "账号未登录"
        })))
        .mount(&server)
        .await;

    let authed = BilibiliClient::for_test_with_session(
        server.uri(),
        Some("SESSDATA=s24; bili_jct=csrf-s24; DedeUserID=40870994"),
    )
    .unwrap();
    let signer = authed.get_wbi_signer().await.unwrap();

    // Verify 1a
    let fav_page = authed
        .cloud_favorite_resources_with_order(4_078_704_583, 1, 20, Some("现场"), Some("view"))
        .await
        .unwrap();
    assert_eq!(fav_page.items.len(), 1);
    assert_eq!(fav_page.items[0].summary.bvid, "BV1S24VIEW01");

    // Verify 1b (`all` omits pubtime params; `1d` forwards pubtime params to both WBI and fallback)
    let all_res = authed
        .search_videos_with_filters("不限时间", 1, None, None, None, Some("all"), &signer)
        .await
        .unwrap();
    assert_eq!(all_res.items[0].bvid, "BV1S24ALL001");

    let day_res = authed
        .search_videos_with_filters("一天内热点", 1, None, None, None, Some("1d"), &signer)
        .await
        .unwrap();
    assert_eq!(day_res.items[0].bvid, "BV1S24DAY001");
    let received = server.received_requests().await.unwrap();
    let fallback_req = received
        .iter()
        .find(|req| req.url.path() == "/x/web-interface/search/type")
        .expect("fallback non-WBI search request");
    let fb_query: std::collections::HashMap<_, _> = fallback_req.url.query_pairs().collect();
    assert!(fb_query.contains_key("pubtime_begin_s"));
    assert!(fb_query.contains_key("pubtime_end_s"));

    // Verify 2
    let portal = authed.following_portal_full().await.unwrap();
    assert_eq!(portal.ups.len(), 1);
    assert_eq!(portal.live_users.len(), 2);
    assert_eq!(portal.live_users[0].room_id, 21_452_505);
    assert_eq!(portal.live_users[0].avatar_url, "https://i0.hdslb.com/live1.jpg");
    assert_eq!(portal.live_users[1].room_id, 22_637_261);
    assert_eq!(portal.live_users[1].title, "爵士专场");

    // Verify 3
    let coins = authed.space_coined_videos("208259").await.unwrap();
    assert!(!coins.privacy_hidden);
    assert_eq!(coins.items.len(), 1);
    assert_eq!(coins.items[0].bvid, "BV1S24COIN01");
    assert_eq!(coins.items[0].duration_ms, 994_000);
    assert_eq!(
        coins.items[0].cover_url,
        "https://i2.hdslb.com/bfs/archive/coin1.jpg"
    );

    let likes = authed.space_liked_videos("208259").await.unwrap();
    assert!(!likes.privacy_hidden);
    assert_eq!(likes.items.len(), 1);
    assert_eq!(likes.items[0].bvid, "BV1S24LIKE01");

    let priv_res = authed.space_coined_videos("946974").await.unwrap();
    assert!(priv_res.privacy_hidden);
    assert!(priv_res.items.is_empty());

    assert!(matches!(
        authed.space_liked_videos("401401").await,
        Err(BilibiliError::NotAuthenticated)
    ));
    assert!(matches!(
        authed.space_coined_videos("bad-mid").await,
        Err(BilibiliError::InvalidInput(_))
    ));
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 24 verification"]
async fn live_smoke_sprint24_readonly() {
    let client = BilibiliClient::new().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    // 1. Cloud favorites sort (view + pubtime)
    let by_view = client
        .cloud_favorite_resources_with_order(4_078_704_583, 1, 5, None, Some("view"))
        .await
        .unwrap();
    assert!(!by_view.items.is_empty());
    let by_pub = client
        .cloud_favorite_resources_with_order(4_078_704_583, 1, 5, None, Some("pubtime"))
        .await
        .unwrap();
    assert!(!by_pub.items.is_empty());

    // 2. Search pubtimeRange (7d)
    let search_7d = client
        .search_videos_with_filters("音乐", 1, None, None, Some(3), Some("7d"), &signer)
        .await
        .unwrap();
    assert!(!search_7d.items.is_empty());

    // 3. Space coined (Array), liked ({ list }), and privacy (53013)
    let coins = client.space_coined_videos("208259").await.unwrap();
    assert!(!coins.privacy_hidden);
    assert!(!coins.items.is_empty());
    assert!(coins.items.iter().all(|v| !v.cover_url.starts_with("http://")));

    let likes = client.space_liked_videos("208259").await.unwrap();
    assert!(!likes.privacy_hidden);
    assert!(!likes.items.is_empty());

    let priv_coins = client.space_coined_videos("946974").await.unwrap();
    assert!(priv_coins.privacy_hidden);
    assert!(priv_coins.items.is_empty());
}

#[tokio::test]
async fn sprint25_staff_pgc_seasons_live_sub_areas_and_search_users_filter() {
    use wiremock::matchers::{query_param, query_param_is_missing};

    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/nav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "wbi_img": {
                    "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                    "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                }
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/frontend/finger/spi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "b_3": "TEST-BUVID3-S25", "b_4": "TEST-BUVID4-S25" }
        })))
        .mount(&server)
        .await;

    // 1A. Co-created video with staff[] vs solo video without staff
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .and(query_param("bvid", "BV1STAFF2501"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1STAFF2501",
                "aid": 25001,
                "title": "联合投稿测试",
                "desc": "合作演出",
                "pic": "http://i0.hdslb.com/c.jpg",
                "duration": 240,
                "owner": { "mid": 417583826, "name": "主创A", "face": "//i0.hdslb.com/a.jpg" },
                "stat": { "view": 10000, "danmaku": 50 },
                "pages": [{ "cid": 250010, "page": 1, "part": "P1", "duration": 240 }],
                "staff": [
                    { "mid": 417583826, "title": "UP主", "name": "主创A", "face": "http://i0.hdslb.com/a.jpg", "follower": 99000 },
                    { "mid": "946974", "title": "参演", "name": "合作者B", "face": "//i0.hdslb.com/b.jpg", "follower": "123456" },
                    { "mid": 0, "title": "无效", "name": "应忽略", "face": "" }
                ]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/view"))
        .and(query_param("bvid", "BV1SINGLE251"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "bvid": "BV1SINGLE251",
                "aid": 25002,
                "title": "单人投稿",
                "desc": "",
                "pic": "//i0.hdslb.com/s.jpg",
                "duration": 180,
                "owner": { "mid": 10001, "name": "单人UP", "face": "//i0.hdslb.com/u.jpg" },
                "stat": { "view": 500, "danmaku": 2 },
                "pages": [{ "cid": 250020, "page": 1, "part": "P1", "duration": 180 }]
            }
        })))
        .mount(&server)
        .await;

    // 1B. Multi-season PGC (dedupe, http->https cover, fallback season_title)
    Mock::given(method("GET"))
        .and(path("/pgc/view/web/season"))
        .and(query_param("season_id", "34430"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "result": {
                "season_id": 34430,
                "media_id": 28229899,
                "season_title": "咒术回战",
                "type": 1,
                "cover": "http://i0.hdslb.com/jjk.jpg",
                "episodes": [{
                    "id": 374625,
                    "aid": 111001,
                    "bvid": "BV1JJK000001",
                    "cid": 500001,
                    "title": "1",
                    "duration": 1440000,
                    "cover": "//i0.hdslb.com/ep1.jpg"
                }],
                "seasons": [
                    { "season_id": 34430, "season_title": "第一季", "badge": "会员", "cover": "http://i0.hdslb.com/s1.jpg" },
                    { "season_id": 45574, "season_title": "第二季", "badge": "独家", "cover": "//i0.hdslb.com/s2.jpg" },
                    { "season_id": 45574, "season_title": "重复季应去重", "badge": "", "cover": "" },
                    { "season_id": 48001, "season_title": "", "title": "剧场版", "badge": "", "cover": "http://i0.hdslb.com/s3.jpg" },
                    { "season_id": 39190, "season_title": "", "title": "", "badge": "", "cover": "" }
                ]
            }
        })))
        .mount(&server)
        .await;

    // 2. Live getWebAreaList with STRING sub-area ids + 30 items (hot_status priority & <= 24 cap)
    let mut raw_subs = Vec::new();
    for i in 1..=26_u32 {
        raw_subs.push(serde_json::json!({
            "id": format!("{}", 100 + i),
            "parent_id": "2",
            "name": format!("普通游戏{i}"),
            "hot_status": 0
        }));
    }
    raw_subs.push(serde_json::json!({
        "id": "86",
        "parent_id": "2",
        "name": "英雄联盟",
        "hot_status": 1
    }));
    raw_subs.push(serde_json::json!({
        "id": "329",
        "parent_id": "2",
        "name": "无畏契约",
        "hot_status": 1
    }));

    Mock::given(method("GET"))
        .and(path("/xlive/web-interface/v1/index/getWebAreaList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "data": [{
                    "id": 2,
                    "name": "网游",
                    "list": raw_subs
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/room/v3/area/getRoomList"))
        .and(query_param("parent_area_id", "2"))
        .and(query_param("area_id", "86"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": 0,
                "list": [{
                    "roomid": 7734200,
                    "uid": 1001,
                    "title": "英雄联盟排位",
                    "uname": "召唤师",
                    "face": "//i0.hdslb.com/f.jpg",
                    "cover": "http://i0.hdslb.com/c.jpg",
                    "online": 12000,
                    "area_name": "英雄联盟",
                    "parent_name": "网游"
                }]
            }
        })))
        .mount(&server)
        .await;

    // 3. Search users: WBI v_voucher triggers non-WBI fallback preserving order=fans&order_sort=0&user_type=3
    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "bili_user"))
        .and(query_param("keyword", "音乐"))
        .and(query_param("order", "fans"))
        .and(query_param("order_sort", "0"))
        .and(query_param("user_type", "3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": { "v_voucher": "voucher_s25", "numResults": 0, "numPages": 0, "result": [] }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/search/type"))
        .and(query_param("search_type", "bili_user"))
        .and(query_param("keyword", "音乐"))
        .and(query_param("order", "fans"))
        .and(query_param("order_sort", "0"))
        .and(query_param("user_type", "3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "numPages": 1,
                "result": [{
                    "mid": 946974,
                    "uname": "<em class=\"keyword\">音乐</em>官方号",
                    "upic": "//i0.hdslb.com/up.jpg",
                    "usign": "认证账号",
                    "fans": 8240000,
                    "videos": 120,
                    "level": 6,
                    "official_verify": { "type": 1, "desc": "知名音乐机构" }
                }]
            }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/x/web-interface/wbi/search/type"))
        .and(query_param("search_type", "bili_user"))
        .and(query_param("keyword", "默认用户"))
        .and(query_param_is_missing("order"))
        .and(query_param_is_missing("order_sort"))
        .and(query_param_is_missing("user_type"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "numResults": 1,
                "numPages": 1,
                "result": [{
                    "mid": 10001,
                    "uname": "默认用户",
                    "upic": "//i0.hdslb.com/u1.jpg",
                    "fans": 10,
                    "videos": 0,
                    "level": 4
                }]
            }
        })))
        .mount(&server)
        .await;

    let client = BilibiliClient::for_test(server.uri()).unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    // Assert 1A
    let collab = client.get_video_detail("BV1STAFF2501", &signer).await.unwrap();
    assert_eq!(collab.staff.len(), 2);
    assert_eq!(collab.staff[0].mid, "417583826");
    assert_eq!(collab.staff[0].title, "UP主");
    assert_eq!(collab.staff[0].avatar_url, "https://i0.hdslb.com/a.jpg");
    assert_eq!(collab.staff[1].mid, "946974");
    assert_eq!(collab.staff[1].follower, 123_456);

    let solo = client.get_video_detail("BV1SINGLE251", &signer).await.unwrap();
    assert!(solo.staff.is_empty());

    // Assert 1B
    let pgc = client.get_video_detail("ss34430", &signer).await.unwrap();
    let seasons = &pgc.pgc.expect("pgc").seasons;
    assert_eq!(seasons.len(), 4);
    assert_eq!(seasons[0].season_id, 34_430);
    assert_eq!(seasons[0].cover_url, "https://i0.hdslb.com/s1.jpg");
    assert_eq!(seasons[1].season_title, "第二季");
    assert_eq!(seasons[2].season_title, "剧场版");
    assert_eq!(seasons[3].season_title, "第 39190 季");

    // Assert 2
    let areas = client.live_areas().await.unwrap();
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].sub_areas.len(), 24);
    assert_eq!(areas[0].sub_areas[0].id, 86);
    assert!(areas[0].sub_areas[0].hot);
    assert_eq!(areas[0].sub_areas[1].id, 329);
    assert!(areas[0].sub_areas[1].hot);

    let lol_rooms = client.live_popular_by_area_and_sub(1, 2, 86).await.unwrap();
    assert_eq!(lol_rooms.items.len(), 1);
    assert_eq!(lol_rooms.items[0].area_name, "英雄联盟");

    // Assert 3
    let filtered = client
        .search_users_filtered("音乐", 1, Some("fans"), Some(3), &signer)
        .await
        .unwrap();
    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.items[0].mid, "946974");
    assert_eq!(filtered.items[0].name, "音乐官方号");

    let default_users = client
        .search_users_filtered("默认用户", 1, Some("default"), Some(0), &signer)
        .await
        .unwrap();
    assert_eq!(default_users.items.len(), 1);
}

#[tokio::test]
#[ignore = "hits live read-only public Bilibili endpoints for Sprint 25 verification"]
async fn live_smoke_sprint25_readonly() {
    let client = BilibiliClient::new().unwrap();
    let signer = client.get_wbi_signer().await.unwrap();

    // 1A. Real co-created video BV1KpCCzbEdB staff[]
    let collab = client.get_video_detail("BV1KpCCzbEdB", &signer).await.unwrap();
    assert!(
        collab.staff.len() >= 2,
        "expected BV1KpCCzbEdB to have >= 2 staff members, got {}",
        collab.staff.len()
    );
    assert!(
        collab.staff.iter().all(|m| !m.avatar_url.starts_with("http://")),
        "staff avatars must be normalized to https"
    );

    // 1B. Real multi-season anime ss34430 (4 seasons)
    let jjk = client.get_video_detail("ss34430", &signer).await.unwrap();
    let seasons = &jjk.pgc.expect("pgc meta for ss34430").seasons;
    assert!(
        seasons.len() >= 4,
        "expected ss34430 to have >= 4 seasons, got {}",
        seasons.len()
    );
    assert!(
        seasons.iter().all(|s| !s.cover_url.starts_with("http://")),
        "season covers must be normalized to https"
    );

    // 2. Real getWebAreaList sub_areas + area_id=86 (英雄联盟)
    let areas = client.live_areas().await.unwrap();
    let online_game = areas
        .iter()
        .find(|a| a.id == 2)
        .expect("parent area 2 网游");
    assert!(!online_game.sub_areas.is_empty() && online_game.sub_areas.len() <= 24);
    assert!(online_game.sub_areas.iter().any(|s| s.id == 86));

    let lol = client.live_popular_by_area_and_sub(1, 2, 86).await.unwrap();
    assert!(!lol.items.is_empty(), "expected live rooms for area_id=86");
    assert!(
        lol.items.iter().all(|r| r.area_name == "英雄联盟"),
        "expected all rooms in area_id=86 to be 英雄联盟"
    );

    // 3. Real search_users_filtered (order=fans, user_type=3)
    let users = client
        .search_users_filtered("音乐", 1, Some("fans"), Some(3), &signer)
        .await
        .unwrap();
    assert!(!users.items.is_empty(), "expected verified music users");
}

#[tokio::test]
async fn bilibili_client_reset_network_connections_preserves_session_cookies_and_opens_fresh_socket() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let accepts = Arc::new(AtomicUsize::new(0));
    let accepts_srv = Arc::clone(&accepts);
    tokio::spawn(async move {
        let body = r#"{"code":0,"message":"0","data":{"isLogin":true,"mid":42,"uname":"Miao","face":"https://i0.hdslb.com/face.jpg"}}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
            body.len()
        );
        while let Ok((mut socket, _)) = listener.accept().await {
            accepts_srv.fetch_add(1, Ordering::SeqCst);
            let reply = reply.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                loop {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let req = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                            assert!(
                                req.contains("sessdata=keepme") && req.contains("bili_jct=csrf123"),
                                "session cookies must survive reset: {req}"
                            );
                            if socket.write_all(reply.as_bytes()).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
    });

    let client = BilibiliClient::for_test_with_session(
        format!("http://{addr}"),
        Some("SESSDATA=keepme; bili_jct=csrf123"),
    )
    .unwrap();

    let first = client.current_user().await.unwrap().unwrap();
    assert_eq!(first.id, "42");
    assert_eq!(accepts.load(Ordering::SeqCst), 1);

    // Reuses pooled socket before reset.
    let second = client.current_user().await.unwrap().unwrap();
    assert_eq!(second.name, "Miao");
    assert_eq!(accepts.load(Ordering::SeqCst), 1);

    // Resets connection pool while retaining the shared cookie jar.
    client.reset_network_connections();
    let third = client.current_user().await.unwrap().unwrap();
    assert_eq!(third.id, "42");
    assert_eq!(client.csrf_token().as_deref(), Some("csrf123"));
    assert_eq!(accepts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn extract_message_target_separates_draw_dynamic_id_from_album_oid() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/msgfeed/reply"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "cursor": { "id": 0, "time": 0, "is_end": true },
                "items": [
                    {
                        "id": 901,
                        "user": { "mid": 77, "nickname": "听众A", "avatar": "//i0.hdslb.com/a.jpg" },
                        "item": {
                            "subject_id": 123456,
                            "root_id": 5001,
                            "source_id": 5002,
                            "business_id": 11,
                            "title": "画册图文动态",
                            "uri": "https://t.bilibili.com/9876543210123456789",
                            "source_content": "很好看！",
                            "target_reply_content": "原评论"
                        },
                        "reply_time": 1700000200,
                        "like_state": 0
                    },
                    {
                        "id": 902,
                        "user": { "mid": 78, "nickname": "听众B", "avatar": "//i0.hdslb.com/b.jpg" },
                        "item": {
                            "subject_id": 654321,
                            "root_id": 6001,
                            "source_id": 6001,
                            "business_id": 11,
                            "title": "Opus图文动态",
                            "uri": "https://www.bilibili.com/opus/8876543210123456789?from=msg",
                            "source_content": "拍得不错"
                        },
                        "reply_time": 1700000100,
                        "like_state": 1
                    }
                ]
            }
        })))
        .mount(&server)
        .await;

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jct12"))
            .unwrap();
    let page = authed.messages_reply(None, None).await.unwrap();
    assert_eq!(page.items.len(), 2);
    let t0 = page.items[0].target.as_ref().unwrap();
    assert_eq!(t0.kind, "dynamic");
    assert_eq!(t0.reply_type, Some(11));
    assert_eq!(t0.oid_str.as_deref(), Some("123456"));
    assert_eq!(t0.dynamic_id.as_deref(), Some("9876543210123456789"));
    assert!(!t0.liked);

    let t1 = page.items[1].target.as_ref().unwrap();
    assert_eq!(t1.kind, "dynamic");
    assert_eq!(t1.reply_type, Some(11));
    assert_eq!(t1.oid_str.as_deref(), Some("654321"));
    assert_eq!(t1.dynamic_id.as_deref(), Some("8876543210123456789"));
    assert!(t1.liked);
}

#[tokio::test]
async fn opus_detail_populates_liked_forward_following_emotes_and_top_pics() {
    use miaobb_native_core::domain::catalog::DynamicArticleBlock;
    use wiremock::matchers::query_param;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/opus/detail"))
        .and(query_param("id", "9876543210123456789"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "item": {
                    "id_str": "9876543210123456789",
                    "basic": {
                        "comment_id_str": "456789",
                        "comment_type": 11
                    },
                    "modules": [
                        {
                            "module_type": "MODULE_TYPE_TITLE",
                            "module_title": { "text": "图文标题" }
                        },
                        {
                            "module_type": "MODULE_TYPE_AUTHOR",
                            "module_author": {
                                "mid": 10001,
                                "name": "音乐现场",
                                "face": "//i0.hdslb.com/face.jpg",
                                "pub_time": "2026年12月30日",
                                "following": true
                            }
                        },
                        {
                            "module_type": "MODULE_TYPE_TOP",
                            "module_top": {
                                "display": {
                                    "album": {
                                        "pics": [
                                            { "url": "//i0.hdslb.com/top1.jpg", "width": 1200, "height": 800 }
                                        ]
                                    }
                                }
                            }
                        },
                        {
                            "module_type": "MODULE_TYPE_CONTENT",
                            "module_content": {
                                "paragraphs": [
                                    {
                                        "para_type": 1,
                                        "text": {
                                            "nodes": [
                                                { "type": "TEXT_NODE_TYPE_WORD", "word": { "words": "现场超棒" } },
                                                {
                                                    "type": "TEXT_NODE_TYPE_EMOJI",
                                                    "emoji": {
                                                        "text": "[doge]",
                                                        "url": "//i0.hdslb.com/doge.png",
                                                        "size": 1
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                ]
                            }
                        },
                        {
                            "module_type": "MODULE_TYPE_STAT",
                            "module_stat": {
                                "like": { "count": 128, "status": true },
                                "comment": { "count": 33 },
                                "forward": { "count": 42 }
                            }
                        }
                    ]
                }
            }
        })))
        .mount(&server)
        .await;

    let client =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jct12"))
            .unwrap();
    let detail = client.dynamic_detail("9876543210123456789").await.unwrap();
    assert_eq!(detail.title, "图文标题");
    assert_eq!(detail.comment_id_str.as_deref(), Some("456789"));
    assert_eq!(detail.comment_type, Some(11));
    assert!(detail.liked);
    assert_eq!(detail.like_count, 128);
    assert_eq!(detail.comment_count, 33);
    assert_eq!(detail.forward_count, 42);
    assert_eq!(detail.following, Some(true));
    assert!(detail.blocks.iter().any(|b| matches!(
        b,
        DynamicArticleBlock::Image { url, .. } if url == "https://i0.hdslb.com/top1.jpg"
    )));
    assert_eq!(detail.emotes.len(), 1);
    assert_eq!(detail.emotes[0].text, "[doge]");
}

#[tokio::test]
async fn following_dynamic_feed_draw_backfills_up_to_5_pages() {
    use wiremock::matchers::{query_param, query_param_is_missing};

    let server = MockServer::start().await;
    let video_item = |id: &str| {
        serde_json::json!({
            "id_str": id,
            "type": "DYNAMIC_TYPE_AV",
            "modules": {
                "module_author": { "mid": 100, "name": "UP", "face": "https://i0.hdslb.com/u.jpg", "pub_ts": 1700000000 },
                "module_dynamic": {
                    "major": {
                        "type": "MAJOR_TYPE_ARCHIVE",
                        "archive": { "bvid": "BV1TEST00001", "title": "视频", "cover": "//i0.hdslb.com/v.jpg" }
                    }
                }
            }
        })
    };
    // Pages 1..3 have only videos; page 4 has a draw post.
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param_is_missing("offset"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0, "data": { "has_more": true, "offset": "c2", "items": [video_item("v1")] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param("offset", "c2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0, "data": { "has_more": true, "offset": "c3", "items": [video_item("v2")] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param("offset", "c3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0, "data": { "has_more": true, "offset": "c4", "items": [video_item("v3")] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/x/polymer/web-dynamic/v1/feed/all"))
        .and(query_param("offset", "c4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "data": {
                "has_more": true,
                "offset": "c5",
                "items": [{
                    "id_str": "draw-page-4",
                    "type": "DYNAMIC_TYPE_DRAW",
                    "modules": {
                        "module_author": { "mid": 100, "name": "UP", "face": "https://i0.hdslb.com/u.jpg", "pub_ts": 1700000000 },
                        "module_dynamic": {
                            "major": {
                                "type": "MAJOR_TYPE_OPUS",
                                "opus": { "summary": { "text": "第4页图文" }, "pics": [{ "url": "//i0.hdslb.com/p4.jpg", "width": 800, "height": 600 }] }
                            }
                        }
                    }
                }]
            }
        })))
        .mount(&server)
        .await;

    let authed =
        BilibiliClient::for_test_with_session(server.uri(), Some("SESSDATA=ok; bili_jct=jct12"))
            .unwrap();
    let page = authed
        .following_dynamic_feed("draw", None, None)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, "draw-page-4");
    assert_eq!(page.offset, "c5");
}
