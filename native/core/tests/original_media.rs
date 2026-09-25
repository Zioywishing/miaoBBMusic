use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use miaobb_native_core::infrastructure::original_media::OriginalMediaProducer;
use std::process::Command;
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_gateway_avc_aac_source_is_remuxed_without_a_model_and_keeps_track_offsets() {
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("source.mp4");
    let status = Command::new("ffmpeg")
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
            "-filter:v",
            "setpts=PTS+5/TB",
            "-filter:a",
            "asetpts=PTS+5.125/TB",
            "-copyts",
            "-fps_mode",
            "passthrough",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-g",
            "60",
            "-bf",
            "2",
            "-c:a",
            "aac",
        ])
        .arg(&input)
        .status()
        .unwrap();
    assert!(status.success());
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let url = gateway.register(&input, "video/mp4").unwrap();
    let server = gateway.clone();
    let server_task = tokio::spawn(async move { server.serve().await });
    let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/media-toolchain/linux/bin");
    assert!(
        OriginalMediaProducer::start(
            &bin.join("ffmpeg"),
            &bin.join("ffprobe"),
            &gateway,
            "https://example.com/source",
            None,
            &root.path().join("rejected")
        )
        .await
        .is_err()
    );
    assert!(!root.path().join("rejected").exists());
    let producer = OriginalMediaProducer::start(
        &bin.join("ffmpeg"),
        &bin.join("ffprobe"),
        &gateway,
        &url,
        None,
        &root.path().join("output"),
    )
    .await
    .unwrap();
    let start = producer.timeline.audio_start_micros;
    assert!(
        start > 50_000 && start < 150_000,
        "source audio offset must survive probing: {start}"
    );
    let (video, audio) = tokio::task::spawn_blocking(move || producer.finish())
        .await
        .unwrap()
        .unwrap();
    assert!(video.finalized && audio.finalized && video.timeline_ready && audio.timeline_ready);
    assert!(video.fragments.len() >= 3 && audio.fragments.len() >= 3);
    assert_eq!(video.init.as_ref().unwrap().timescale, 90000);
    assert_eq!(audio.init.as_ref().unwrap().timescale, 44100);
    assert_eq!(
        video.fragments[0].start_ticks + video.timestamp_offset_ticks,
        0
    );
    let mapped_audio = audio.fragments[0].start_ticks + audio.timestamp_offset_ticks + 1024;
    assert!((mapped_audio as f64 / 44100.0 - start as f64 / 1_000_000.0).abs() < 1.0 / 44100.0);
    server_task.abort();
}
