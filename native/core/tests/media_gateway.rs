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
