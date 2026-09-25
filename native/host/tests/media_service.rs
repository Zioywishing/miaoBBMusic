use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use miaobb_native_host::media_service::MediaResourceService;
use miaobb_native_host::source::{PlayableStream, PlaybackSources};
use std::process::Command;
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn media_consumer_release_revokes_urls_and_other_resources_continue() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=30:duration=7",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=44100:duration=7",
                "-c:v",
                "libx264",
                "-g",
                "60",
                "-bf",
                "2",
                "-c:a",
                "aac"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    let bytes = std::fs::read(source).unwrap();
    let streams = || PlaybackSources {
        video: PlayableStream {
            url: String::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            bytes: Some(bytes.clone()),
            quality: 80,
        },
        audio: None,
    };
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let serving = gateway.clone();
    let server = tokio::spawn(async move { serving.serve().await });
    let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/media-toolchain/linux/bin/ffmpeg");
    let service = MediaResourceService::new(&root.path().join("resources"), &bin, gateway).unwrap();
    let first = service.resolve(streams()).await.unwrap();
    let second = service.resolve(streams()).await.unwrap();
    let completed = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let snapshot = service.snapshot(&first.resource_id).unwrap();
            assert!(snapshot.error.is_none());
            if snapshot.video.manifest.finalized && snapshot.original.manifest.finalized {
                break snapshot;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert!(!completed.original.coverage_ticks.is_empty());
    assert_eq!(
        service
            .snapshot(&first.resource_id)
            .unwrap()
            .original
            .fragment_urls,
        completed.original.fragment_urls
    );
    let client = reqwest::Client::new();
    let url = &completed.original.fragment_urls[0];
    assert_eq!(client.get(url).send().await.unwrap().status(), 200);
    assert!(service.release(&first.resource_id));
    assert!(!service.release(&first.resource_id));
    assert!(service.snapshot(&first.resource_id).is_err());
    assert_eq!(client.get(url).send().await.unwrap().status(), 404);
    assert!(service.snapshot(&second.resource_id).is_ok());
    service.release(&second.resource_id);
    drop(service);
    server.abort();
}
