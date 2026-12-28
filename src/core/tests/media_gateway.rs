use std::sync::Arc;

use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use reqwest::Method;
use reqwest::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_EXPOSE_HEADERS, CONTENT_LENGTH, CONTENT_RANGE,
    RANGE,
};

#[tokio::test]
async fn final_file_ranges_handle_suffix_open_empty_and_head() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("media");
    std::fs::write(&path, b"0123456789").unwrap();
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let url = gateway.register(&path, "video/mp4").unwrap();
    let empty = gateway.register_bytes(vec![], "video/mp4").unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });
    let client = reqwest::Client::new();
    for (range, expected) in [
        ("bytes=-3", "789"),
        ("bytes=7-", "789"),
        ("bytes=8-99", "89"),
    ] {
        let result = client.get(&url).header(RANGE, range).send().await.unwrap();
        assert_eq!(result.status(), 206);
        assert_eq!(result.bytes().await.unwrap(), expected);
    }
    for range in ["bytes=10-", "bytes=-0", "bytes=4-2", "bytes=0-1,4-5"] {
        let result = client.get(&url).header(RANGE, range).send().await.unwrap();
        assert_eq!(result.status(), 416);
        assert_eq!(result.headers()[CONTENT_RANGE], "bytes */10");
    }
    let result = client.head(&url).send().await.unwrap();
    assert_eq!(result.status(), 200);
    assert_eq!(result.headers()[CONTENT_LENGTH], "10");
    assert!(result.bytes().await.unwrap().is_empty());
    assert_eq!(client.get(&empty).send().await.unwrap().status(), 200);
    assert_eq!(
        client
            .get(&empty)
            .header(RANGE, "bytes=0-")
            .send()
            .await
            .unwrap()
            .status(),
        416
    );
    task.abort();
}

#[tokio::test]
async fn small_range_from_sparse_eight_gib_file_is_bounded() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("large");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(8 * 1024 * 1024 * 1024)
        .unwrap();
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let url = gateway.register(&path, "video/mp4").unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });
    let result = reqwest::Client::new()
        .get(url)
        .header(RANGE, "bytes=-1024")
        .timeout(std::time::Duration::from_secs(3))
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), 206);
    assert_eq!(result.headers()[CONTENT_LENGTH], "1024");
    assert_eq!(result.bytes().await.unwrap().as_ref(), vec![0; 1024]);
    task.abort();
}

#[tokio::test]
async fn serves_registered_native_media_with_http_range_support() {
    let temp = tempfile::tempdir().unwrap();
    let media = temp.path().join("song.bin");
    std::fs::write(&media, b"0123456789").unwrap();
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let url = gateway.register(&media, "audio/mp4").unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });

    let response = reqwest::Client::new()
        .get(url)
        .header(RANGE, "bytes=2-5")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 206);
    assert_eq!(response.headers()[CONTENT_RANGE], "bytes 2-5/10");
    assert!(response.headers()[ACCESS_CONTROL_EXPOSE_HEADERS].to_str().unwrap().contains("Content-Range"));
    assert_eq!(response.headers()[CONTENT_LENGTH], "4");
    assert_eq!(response.bytes().await.unwrap(), "2345");
    task.abort();
}

#[tokio::test]
async fn accepts_webview_range_cors_preflight() {
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let origin = gateway.origin().to_owned();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });

    let response = reqwest::Client::new()
        .request(Method::OPTIONS, format!("{origin}/media/any-token"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 204);
    assert_eq!(response.headers()[ACCESS_CONTROL_ALLOW_HEADERS], "Range");
    assert_eq!(
        response.headers()[ACCESS_CONTROL_ALLOW_METHODS],
        "GET, HEAD, OPTIONS"
    );
    task.abort();
}

#[tokio::test]
async fn hides_files_that_were_not_registered() {
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let origin = gateway.origin().to_owned();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });

    let response = reqwest::get(format!("{origin}/media/not-registered"))
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    task.abort();
}

#[tokio::test]
async fn serves_in_memory_native_resources() {
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let url = gateway
        .register_bytes(b"native-resource".to_vec(), "image/svg+xml")
        .unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });

    let response = reqwest::get(url).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.bytes().await.unwrap(), "native-resource");
    task.abort();
}

#[tokio::test]
async fn released_registration_rejects_new_requests_without_touching_other_media() {
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let old = gateway.register_bytes(vec![1, 2, 3], "audio/mp4").unwrap();
    let current = gateway.register_bytes(vec![4, 5, 6], "audio/mp4").unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });
    assert!(!gateway.unregister(&old.replace("127.0.0.1", "example.com")));
    assert!(gateway.unregister(&old));
    assert!(!gateway.unregister(&old));
    let client = reqwest::Client::new();
    assert_eq!(client.get(old).send().await.unwrap().status(), 404);
    assert_eq!(
        client
            .get(current)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .as_ref(),
        [4, 5, 6]
    );
    task.abort();
}

#[tokio::test]
async fn deduplicates_remote_registrations_by_url_and_cookie() {
    let gateway = NativeMediaGateway::bind_local().await.unwrap();
    let first = gateway
        .register_remote("https://i0.hdslb.com/bfs/face/avatar.jpg", "image/jpeg", None)
        .unwrap();
    let second = gateway
        .register_remote("https://i0.hdslb.com/bfs/face/avatar.jpg", "image/jpeg", None)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(gateway.entry_count(), 1);
    assert_eq!(
        gateway.remote_url_for(&first).as_deref(),
        Some("https://i0.hdslb.com/bfs/face/avatar.jpg")
    );

    let bili_a = gateway
        .register_remote(
            "https://api.bilibili.com/cover.jpg",
            "image/jpeg",
            Some("SESSDATA=alpha"),
        )
        .unwrap();
    let bili_a_dup = gateway
        .register_remote(
            "https://api.bilibili.com/cover.jpg",
            "image/jpeg",
            Some("SESSDATA=alpha"),
        )
        .unwrap();
    let bili_b = gateway
        .register_remote(
            "https://api.bilibili.com/cover.jpg",
            "image/jpeg",
            Some("SESSDATA=beta"),
        )
        .unwrap();
    assert_eq!(bili_a, bili_a_dup);
    assert_ne!(bili_a, bili_b);
    assert_eq!(gateway.entry_count(), 3);
}

#[tokio::test]
async fn evicts_oldest_entries_when_registry_reaches_capacity() {
    let gateway = NativeMediaGateway::bind_local_with_max_entries(3).await.unwrap();
    let u1 = gateway
        .register_remote("https://i0.hdslb.com/1.jpg", "image/jpeg", None)
        .unwrap();
    let u2 = gateway
        .register_remote("https://i0.hdslb.com/2.jpg", "image/jpeg", None)
        .unwrap();
    let u3 = gateway
        .register_remote("https://i0.hdslb.com/3.jpg", "image/jpeg", None)
        .unwrap();
    // Touch u1 by re-registering it so u2 becomes the oldest unused entry.
    let u1_again = gateway
        .register_remote("https://i0.hdslb.com/1.jpg", "image/jpeg", None)
        .unwrap();
    assert_eq!(u1, u1_again);
    assert_eq!(gateway.entry_count(), 3);

    let u4 = gateway
        .register_remote("https://i0.hdslb.com/4.jpg", "image/jpeg", None)
        .unwrap();
    assert_eq!(gateway.entry_count(), 3);
    assert!(gateway.contains_registration(&u1));
    assert!(!gateway.contains_registration(&u2));
    assert!(gateway.contains_registration(&u3));
    assert!(gateway.contains_registration(&u4));
}

#[tokio::test]
async fn preserves_upstream_content_type_and_falls_back_on_octet_stream() {
    use reqwest::header::{CONTENT_TYPE, HeaderMap};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/emote.webp"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/webp")
                .set_body_bytes(b"RIFFWEBP".to_vec()),
        )
        .mount(&upstream)
        .await;
    Mock::given(method("GET"))
        .and(path("/fallback.jpg"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/octet-stream")
                .set_body_bytes(b"JPEGDATA".to_vec()),
        )
        .mount(&upstream)
        .await;

    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let webp_url = gateway
        .register_remote_headers(
            &format!("{}/emote.webp", upstream.uri()),
            "image/jpeg",
            HeaderMap::new(),
        )
        .unwrap();
    let fallback_url = gateway
        .register_remote_headers(
            &format!("{}/fallback.jpg", upstream.uri()),
            "image/jpeg",
            HeaderMap::new(),
        )
        .unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });

    let resp_webp = reqwest::get(webp_url).await.unwrap();
    assert_eq!(resp_webp.status(), 200);
    assert_eq!(resp_webp.headers()[CONTENT_TYPE], "image/webp");
    assert_eq!(resp_webp.bytes().await.unwrap().as_ref(), b"RIFFWEBP");

    let resp_fallback = reqwest::get(fallback_url).await.unwrap();
    assert_eq!(resp_fallback.status(), 200);
    assert_eq!(resp_fallback.headers()[CONTENT_TYPE], "image/jpeg");
    assert_eq!(resp_fallback.bytes().await.unwrap().as_ref(), b"JPEGDATA");

    task.abort();
}

#[tokio::test]
async fn variant_query_falls_back_on_400_and_remote_url_for_strips_query() {
    use miaobb_native_core::infrastructure::image_variants::{
        ImageFormatPref, ImageTier, ImageVariantResolver,
    };
    use reqwest::header::{CONTENT_TYPE, HeaderMap};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct TestSuffixResolver;
    impl ImageVariantResolver for TestSuffixResolver {
        fn try_resolve(
            &self,
            base_url: &str,
            tier: ImageTier,
            fmt: ImageFormatPref,
            _preserve_animation: bool,
        ) -> Option<Vec<String>> {
            let width = tier.max_edge_px()?;
            if fmt == ImageFormatPref::Avif {
                Some(vec![
                    format!("{base_url}@{width}w.avif"),
                    format!("{base_url}@{width}w.webp"),
                    base_url.to_owned(),
                ])
            } else {
                Some(vec![format!("{base_url}@{width}w.webp"), base_url.to_owned()])
            }
        }
    }

    let upstream = MockServer::start().await;
    // AVIF returns 400 -> gateway must transparently fail over to WebP.
    Mock::given(method("GET"))
        .and(path("/bfs/archive/cover.jpg@672w.avif"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&upstream)
        .await;
    Mock::given(method("GET"))
        .and(path("/bfs/archive/cover.jpg@672w.webp"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/webp")
                .set_body_bytes(b"RIFFWEBP672".to_vec()),
        )
        .mount(&upstream)
        .await;
    Mock::given(method("GET"))
        .and(path("/bfs/archive/cover.jpg"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/jpeg")
                .set_body_bytes(b"ORIGJPG".to_vec()),
        )
        .mount(&upstream)
        .await;

    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    gateway.push_image_resolver(Box::new(TestSuffixResolver));
    let origin_url = format!("{}/bfs/archive/cover.jpg", upstream.uri());
    let proxied = gateway
        .register_remote_headers(&origin_url, "image/jpeg", HeaderMap::new())
        .unwrap();
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });

    let variant_url = format!("{proxied}?tier=medium&fmt=avif&anim=0");
    assert_eq!(gateway.remote_url_for(&variant_url).as_deref(), Some(origin_url.as_str()));

    let resp_variant = reqwest::get(&variant_url).await.unwrap();
    assert_eq!(resp_variant.status(), 200);
    assert_eq!(resp_variant.headers()[CONTENT_TYPE], "image/webp");
    assert_eq!(resp_variant.bytes().await.unwrap().as_ref(), b"RIFFWEBP672");

    // Plain proxy URL without query still serves the original untouched.
    let resp_orig = reqwest::get(&proxied).await.unwrap();
    assert_eq!(resp_orig.status(), 200);
    assert_eq!(resp_orig.bytes().await.unwrap().as_ref(), b"ORIGJPG");

    task.abort();
}

#[tokio::test]
#[ignore = "hits live Bilibili overseas CDN mirrors (cosov + akamaized)"]
async fn live_overseas_bilibili_cdns_stream_cleanly_without_range_and_with_open_range() {
    use miaobb_native_core::infrastructure::bilibili::BilibiliClient;

    let bili = BilibiliClient::new().unwrap();
    let signer = bili.get_wbi_signer().await.unwrap();
    let feed = bili.recommended_feed("all", 1, 1).await.unwrap();
    let first = feed.items.first().expect("at least one recommended video");
    let detail = bili.get_video_detail(&first.bvid, &signer).await.unwrap();
    let cid = detail.parts.first().expect("at least one part").cid;
    let streams = bili.get_play_streams(&first.bvid, cid, 80, &signer).await.unwrap();
    let audio = streams.audio.first().expect("at least one audio stream");
    let video = streams.video.first().expect("at least one video stream");

    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. Test full-file (no Range) AND open-ended Range on EVERY audio mirror individually.
    let mut audio_urls = vec![audio.url.clone()];
    audio_urls.extend(audio.backup_urls.clone());
    let mut reference_audio: Option<Vec<u8>> = None;
    for raw_url in &audio_urls {
        let host = reqwest::Url::parse(raw_url).unwrap().host_str().unwrap().to_owned();
        let proxied = gateway
            .register_remote(raw_url, "audio/mp4", None)
            .unwrap();
        let full = client.get(&proxied).send().await.unwrap();
        assert_eq!(
            full.status(),
            reqwest::StatusCode::OK,
            "audio no-Range failed on {host}"
        );
        let full_bytes = full.bytes().await.unwrap().to_vec();
        assert!(!full_bytes.is_empty(), "empty audio from {host}");
        if let Some(ref expected) = reference_audio {
            assert_eq!(full_bytes, *expected, "audio byte mismatch on {host}");
        } else {
            reference_audio = Some(full_bytes.clone());
        }

        if full_bytes.len() > 16384 {
            let seek = client
                .get(&proxied)
                .header(RANGE, "bytes=8192-")
                .send()
                .await
                .unwrap();
            assert_eq!(
                seek.status(),
                reqwest::StatusCode::PARTIAL_CONTENT,
                "audio open-Range failed on {host}"
            );
            let seek_bytes = seek.bytes().await.unwrap().to_vec();
            assert_eq!(seek_bytes, full_bytes[8192..], "audio seek mismatch on {host}");
        }
        eprintln!("[LIVE OK] audio host={host} bytes={}", full_bytes.len());
    }

    // 2. Test video mirror(s) across >4MiB bounded-chunk boundary with no Range AND open Range.
    let mut video_urls = vec![video.url.clone()];
    video_urls.extend(video.backup_urls.clone());
    for raw_url in &video_urls {
        let host = reqwest::Url::parse(raw_url).unwrap().host_str().unwrap().to_owned();
        let proxied = gateway
            .register_remote(raw_url, "video/mp4", None)
            .unwrap();
        let mut resp = client.get(&proxied).send().await.unwrap();
        assert_eq!(
            resp.status(),
            reqwest::StatusCode::OK,
            "video no-Range failed on {host}"
        );
        let cl: u64 = resp.headers()[CONTENT_LENGTH]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        // Read past the 4 MiB chunk boundary (5 MiB or full video if smaller) to verify chunk stitching!
        let target = cl.min(5 * 1024 * 1024);
        let mut read = 0u64;
        while read < target {
            let Some(chunk) = resp.chunk().await.unwrap() else {
                break;
            };
            read += chunk.len() as u64;
        }
        assert!(read >= target, "video stream truncated on {host}: {read}/{target}");
        eprintln!("[LIVE OK] video host={host} content_length={cl} verified_prefix={read}");
    }

    task.abort();
}
