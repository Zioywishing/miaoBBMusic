use miaobb_native_core::infrastructure::artifact_leases::ArtifactLeases;
use miaobb_native_core::infrastructure::fragmented_media::{
    FragmentManifest, MediaFragment, MediaInit,
};
use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;

fn publish(root: &std::path::Path) -> FragmentManifest {
    std::fs::write(root.join("init.mp4"), b"init").unwrap();
    std::fs::write(root.join("1.m4s"), b"fragment").unwrap();
    let manifest = FragmentManifest {
        generation: "test-generation".into(),
        revision: 2,
        init: Some(MediaInit {
            mime: "audio/mp4; codecs=\"mp4a.40.2\"".into(),
            timescale: 44100,
            default_duration: 1024,
            sha256: format!("{:x}", Sha256::digest(b"init")),
            path: "init.mp4".into(),
        }),
        fragments: vec![MediaFragment {
            sequence: 1,
            start_ticks: 0,
            duration_ticks: 88200,
            byte_length: 8,
            sha256: format!("{:x}", Sha256::digest(b"fragment")),
            path: "1.m4s".into(),
        }],
        timestamp_offset_ticks: -1024,
        timeline_ready: true,
        valid_duration_ticks: Some(100000),
        finalized: false,
        error: None,
    };
    save(root, &manifest);
    manifest
}
fn save(root: &std::path::Path, manifest: &FragmentManifest) {
    std::fs::write(
        root.join("manifest.json"),
        serde_json::to_vec(manifest).unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn polling_reuses_urls_and_release_revokes_only_its_consumer() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("generation");
    std::fs::create_dir(&dir).unwrap();
    let mut manifest = publish(&dir);
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let server = gateway.clone();
    let task = tokio::spawn(async move { server.serve().await });
    let leases = ArtifactLeases::new(root.path(), gateway, Duration::from_secs(60)).unwrap();
    let first = leases.acquire(&dir).unwrap();
    let other = leases.acquire(&dir).unwrap();
    assert_eq!(first.coverage_ticks, vec![[0, 87176]]);
    for _ in 0..30 {
        assert_eq!(
            leases.snapshot(&first.lease_id).unwrap().fragment_urls,
            first.fragment_urls
        );
    }
    std::fs::write(dir.join("2.m4s"), b"fragment").unwrap();
    let mut next = manifest.fragments[0].clone();
    next.sequence = 2;
    next.start_ticks = 88200;
    next.path = "2.m4s".into();
    manifest.fragments.push(next);
    manifest.revision += 1;
    save(&dir, &manifest);
    let grown = leases.snapshot(&first.lease_id).unwrap();
    assert_eq!(grown.fragment_urls[0], first.fragment_urls[0]);
    assert_eq!(grown.coverage_ticks, vec![[0, 100000]]);
    manifest.fragments[0].start_ticks += 1;
    manifest.revision += 1;
    save(&dir, &manifest);
    assert!(leases.snapshot(&first.lease_id).is_err());
    let client = reqwest::Client::new();
    assert!(leases.protects(&dir));
    assert!(leases.release(&first.lease_id));
    assert!(leases.protects(&dir));
    assert!(!leases.release(&first.lease_id));
    assert_eq!(
        client
            .get(&first.fragment_urls[0])
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        client
            .get(&other.fragment_urls[0])
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert!(dir.join("1.m4s").exists());
    drop(leases);
    assert_eq!(
        client
            .get(&other.fragment_urls[0])
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    task.abort();
}

#[tokio::test]
async fn expired_consumers_cannot_renew_and_corrupt_or_escaped_files_cannot_publish() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("generation");
    std::fs::create_dir(&dir).unwrap();
    let mut manifest = publish(&dir);
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let leases = ArtifactLeases::new(root.path(), gateway, Duration::from_secs(2)).unwrap();
    let first = leases.acquire(&dir).unwrap();
    tokio::time::sleep(Duration::from_millis(2100)).await;
    assert!(!leases.protects(&dir));
    assert!(leases.renew(&first.lease_id).is_err());
    assert!(leases.snapshot(&first.lease_id).is_err());
    std::fs::write(dir.join("1.m4s"), b"tampered").unwrap();
    assert!(leases.acquire(&dir).is_err());
    manifest.fragments[0].path = "../outside".into();
    save(&dir, &manifest);
    assert!(leases.acquire(&dir).is_err());
    let outside = tempfile::tempdir().unwrap();
    assert!(leases.acquire(outside.path()).is_err());
}
