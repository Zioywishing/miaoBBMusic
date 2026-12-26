use super::*;
use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use miaobb_native_host::HostConfig;
use std::process::Command;
use tokio::time::sleep;

fn request() -> Value {
    json!({"videoId":"BV1FIXTURE001", "partId":"1000", "title":"LIM 播放器测试"})
}

async fn host(dir: &Path) -> Arc<NativeHost> {
    NativeHost::new(HostConfig {
        platform: "linux".into(),
        data_dir: dir.into(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap()
}

async fn until(playback: &mut Playback, predicate: impl Fn(&Playback) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(7);
    loop {
        playback.poll();
        if predicate(playback) {
            return;
        }
        assert!(
            playback.status.error.is_none() && Instant::now() < deadline,
            "unexpected player state: {:?}",
            playback.status
        );
        sleep(Duration::from_millis(12)).await;
    }
}

#[test]
fn preferences_respect_explicit_quality_and_pgc_identity() {
    let settings = json!({"preferredVideoQuality":"1080p60","preferredAudioQuality":"high","preferredLiveQuality":400});
    let mut req = json!({"videoId":"ep1024"});
    preferences(&mut req, &settings, false);
    assert_eq!(
        req,
        json!({"videoId":"ep1024","epId":1024,"quality":116,"audioQuality":30280})
    );
    let mut req = json!({"quality":64,"audioQuality":30232});
    preferences(&mut req, &settings, false);
    assert_eq!(req, json!({"quality":64,"audioQuality":30232}));
    let mut live = json!({"roomId":42});
    preferences(&mut live, &settings, true);
    assert_eq!(live["qn"], 400);
    assert_eq!(
        quality_ids(&json!([{"qn":10000},{"qn":250}])),
        vec![10000, 250]
    );
}

#[test]
fn stream_info_exposes_only_track_fields_and_preserves_codec_profiles() {
    let source = json!({
        "videoUrl": "https://private.invalid/play?token=secret",
        "audioUrl": "https://private.invalid/audio",
        "sourceId": "secret",
        "streamInfo": {
            "videoCodec": "avc1.640028",
            "videoCodecLabel": "secret",
            "videoWidth": 1280, "videoHeight": 720, "fps": 30,
            "audioCodec": "mp4a.40.2", "audioBitrateKbps": 192,
            "videoBitrateKbps": "https://private.invalid/",
            "headers": {"Authorization": "secret"},
            "audioFallbackReason": "flac-to-aac",
        },
    });
    let mut info = stream::resolved(&source, &Status::default());
    assert!(!stream::observed(&mut info, "videoCodec", json!("h264")));
    assert!(!stream::observed(&mut info, "audioCodec", json!("aac")));
    assert!(stream::observed(&mut info, "videoWidth", json!(1920)));
    assert!(stream::observed(&mut info, "videoHeight", json!(1080)));
    assert!(stream::observed(&mut info, "fps", json!(23.976)));
    assert!(stream::observed(&mut info, "videoBitrateKbps", json!(4000)));
    assert!(!stream::observed(&mut info, "audioBitrateKbps", json!(170)));
    assert!(!stream::observed(
        &mut info,
        "videoCodec",
        json!("https://private.invalid/")
    ));
    assert!(!stream::observed(&mut info, "audioCodec", json!("secret")));
    assert_eq!(
        info,
        json!({
            "offline": false, "audioOnly": false,
            "videoCodec": "avc1.640028", "videoCodecLabel": "H.264 (AVC)",
            "videoWidth": 1920, "videoHeight": 1080, "fps": 23.976,
            "audioCodec": "mp4a.40.2", "audioCodecLabel": "AAC-LC",
            "videoBitrateKbps": 4000, "audioBitrateKbps": 192,
            "audioFallbackReason": "flac-to-aac",
        })
    );
    let mut offline = source;
    offline["videoUrl"] = json!("");
    let info = stream::resolved(
        &offline,
        &Status {
            offline: true,
            ..Status::default()
        },
    );
    assert_eq!(info["offline"], true);
    assert_eq!(info["audioOnly"], true);
    assert!(info["videoCodec"].is_null() && info["fps"].is_null());
}

#[tokio::test]
async fn snapshot_preserves_exact_filename_and_rgba_pixels_without_overwrite() {
    use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo, image::CachingHint};
    let dir = tempfile::tempdir().unwrap();
    let mut playback = Playback::new(host(dir.path()).await, Handle::current());
    let path = dir.path().join("截帧").join("用户选择.png");
    assert!(playback.snapshot(&path).is_err());
    assert!(!path.exists());
    let pixels = [255u8, 0, 0, 255, 0, 0, 255, 255];
    playback.frame = Some(Frame {
        width: 2,
        height: 1,
        rgba: Arc::from(pixels),
        serial: 1,
    });
    playback.status.video_ready = true;
    playback.snapshot(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let image = Image::from_encoded(Data::new_copy(&bytes)).unwrap();
    assert_eq!((image.width(), image.height()), (2, 1));
    let info = ImageInfo::new((2, 1), ColorType::RGBA8888, AlphaType::Opaque, None);
    let mut decoded = [0u8; 8];
    assert!(image.read_pixels(&info, &mut decoded, 8, (0, 0), CachingHint::Disallow));
    assert_eq!(decoded, pixels);
    assert!(playback.snapshot(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    playback.status.audio_only = true;
    let hidden = dir.path().join("hidden.png");
    assert!(playback.snapshot(&hidden).is_err());
    assert!(!hidden.exists());
}

#[tokio::test]
async fn stale_results_cannot_resurrect_an_old_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut playback = Playback::new(host(dir.path()).await, Handle::current());
    playback.play_live(json!({"roomId":42}));
    assert!(playback.status.loading && playback.status.live);
    playback.play(request());
    assert!(playback.status.loading);
    let stale = playback.active.clone().unwrap();
    playback.play(json!({"videoId":"BV1CHEESE001","partId":"1000"}));
    assert!(stale.lock().unwrap().stopped);
    until(&mut playback, |p| p.status.error.is_some()).await;
    assert!(playback.status.error.as_ref().unwrap().contains("课堂"));
    assert!(!playback.status.loading);
    playback.toggle();
    assert!(playback.status.loading && playback.status.error.is_none());
    playback.stop();
    sleep(Duration::from_millis(40)).await;
    assert!(!playback.poll());
    assert!(playback.frame.is_none());
    assert_eq!(playback.status, Status::default());
}

// The integration tests use the real system decoder. Generate short silent media
// on demand, keeping binary assets and network dependencies out of the repo.
fn clip(path: &Path, options: &[&str]) {
    let output = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=24:d=3",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=d=3",
            "-threads",
            "1",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
        ])
        .args(options)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires ffmpeg and libmpv2"]
async fn gateway_video_controls_history_replay_and_release() {
    let dir = tempfile::tempdir().unwrap();
    clip(
        &dir.path().join("fixture-media.mp4"),
        &["-movflags", "+faststart"],
    );
    let host = host(dir.path()).await;
    host.dispatch(
        "settings.update",
        json!({"preferredVideoQuality":"720p","preferredAudioQuality":"high"}),
    )
    .await
    .unwrap();
    let mut p = Playback::new(host.clone(), Handle::current());
    p.play(request());
    until(&mut p, |p| {
        !p.status.loading && p.status.position_ms >= 180 && p.frame.is_some()
    })
    .await;
    assert_eq!(p.status.quality, 64);
    assert_eq!(p.status.audio_quality, 30280);
    assert!(p.status.duration_ms.abs_diff(3000) < 50); // AAC encoder delay
    let f = p.frame.clone().unwrap();
    assert_eq!((f.width, f.height), (320, 180));
    assert_eq!(f.rgba.len(), 320 * 180 * 4);
    assert!(f.rgba.chunks_exact(4).all(|px| px[3] == 255));
    assert!(f.rgba.chunks_exact(4).any(|px| px[0] > 128));
    let source_id = p
        .active
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .source_id
        .clone()
        .unwrap();
    let id = json!({"sourceId":source_id});
    assert!(
        host.dispatch("media.getSourceIdentity", id.clone())
            .await
            .is_ok()
    );
    p.toggle();
    assert!(p.status.paused);
    sleep(Duration::from_millis(100)).await;
    p.poll();
    let paused = p.status.position_ms;
    sleep(Duration::from_millis(160)).await;
    p.poll();
    assert_eq!(p.status.position_ms, paused);
    p.set_volume(0.35);
    p.set_speed(1.5);
    p.seek(700);
    p.seek(1500);
    assert_eq!(p.status.position_ms, 1500);
    until(&mut p, |p| {
        !p.status.loading && p.frame.as_ref().unwrap().serial != f.serial
    })
    .await;
    assert!(p.status.position_ms.abs_diff(1500) < 90);
    assert_ne!(p.frame.as_ref().unwrap().rgba, f.rgba);
    p.change_quality(32);
    until(&mut p, |p| !p.status.loading && p.status.quality == 32).await;
    assert!(p.status.paused && p.status.position_ms.abs_diff(1500) < 90);
    assert_eq!((p.status.volume, p.status.speed), (0.35, 1.5));
    p.toggle();
    until(&mut p, |p| p.status.ended).await;
    assert_eq!(p.status.position_ms, p.status.duration_ms);
    assert!(host.dispatch("media.getSourceIdentity", id).await.is_err());
    sleep(Duration::from_millis(80)).await;
    let history = host.dispatch("history.list", json!({})).await.unwrap();
    assert_eq!(history["items"][0]["positionMs"], p.status.duration_ms);
    p.toggle();
    until(&mut p, |p| !p.status.loading && p.status.position_ms > 50).await;
    assert!(p.status.position_ms < 1000);
    p.stop();
    assert!(p.frame.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires ffmpeg and libmpv2"]
async fn switching_video_keeps_audio_clock_and_restores_a_paused_frame() {
    let dir = tempfile::tempdir().unwrap();
    clip(
        &dir.path().join("fixture-media.mp4"),
        &["-movflags", "+faststart"],
    );
    let mut player = Playback::new(host(dir.path()).await, Handle::current());
    assert!(player.set_audio_only(true).is_err());
    player.play(request());
    until(&mut player, |p| {
        !p.status.loading && p.status.position_ms >= 180 && p.status.video_ready
    })
    .await;
    let session = player.active.clone().unwrap();
    let serial = player.frame.as_ref().unwrap().serial;
    let info = &player.status.stream_info;
    assert_eq!(info["videoWidth"], 320);
    assert_eq!(info["videoHeight"], 180);
    assert_eq!(info["fps"].as_f64(), Some(24.));
    assert_eq!(info["videoCodec"], "mpeg4");
    assert_eq!(info["audioChannels"], 2);
    assert_eq!(info["audioSampleRate"], 44100);
    player.set_audio_only(true).unwrap();
    until(&mut player, |p| p.status.audio_only).await;
    assert_eq!(player.status.stream_info["audioOnly"], false);
    assert!(!player.status.video_ready && player.frame.is_none());
    let audio_start = player.status.position_ms;
    until(&mut player, |p| p.status.position_ms >= audio_start + 180).await;
    player.toggle();
    sleep(Duration::from_millis(120)).await;
    player.poll();
    let paused = player.status.position_ms;
    player.set_audio_only(false).unwrap();
    until(&mut player, |p| {
        !p.status.audio_only && p.status.video_ready
    })
    .await;
    assert!(player.status.paused && player.status.position_ms.abs_diff(paused) < 110);
    assert_ne!(player.frame.as_ref().unwrap().serial, serial);
    assert!(Arc::ptr_eq(&session, player.active.as_ref().unwrap()));
    player.toggle();
    until(&mut player, |p| p.status.position_ms > paused + 120).await;

    player.toggle();
    player.set_audio_only(true).unwrap();
    until(&mut player, |p| p.status.audio_only).await;
    player.change_quality(32);
    until(&mut player, |p| {
        assert!(p.status.audio_only && p.frame.is_none());
        !p.status.loading && p.status.quality == 32
    })
    .await;
    assert_eq!(player.status.stream_info["audioOnly"], false);
    player.set_audio_only(false).unwrap();
    until(&mut player, |p| {
        !p.status.audio_only && p.status.video_ready
    })
    .await;
    assert!(player.status.paused);
    player.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires ffmpeg and libmpv2"]
async fn split_gateway_tracks_produce_audio_and_video_together() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("video.mp4");
    let audio = dir.path().join("audio.m4a");
    clip(&video, &["-an"]);
    clip(&audio, &["-vn"]);
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let video = gateway
        .register_bytes(std::fs::read(video).unwrap(), "video/mp4")
        .unwrap();
    let audio = gateway
        .register_bytes(std::fs::read(audio).unwrap(), "audio/mp4")
        .unwrap();
    let server = tokio::spawn(gateway.clone().serve());
    tokio::task::spawn_blocking(move || {
        let mut player = mpv::Player::open(&video, Some(&audio), &Status::default(), "").unwrap();
        let mut has_audio = false;
        let mut frames = 0;
        let deadline = Instant::now() + Duration::from_secs(6);
        while !has_audio || frames < 3 {
            assert!(
                Instant::now() < deadline,
                "audio={has_audio}, frames={frames}"
            );
            while let Some(event) = player.event().unwrap() {
                if matches!(event, mpv::Event::Audio(_)) {
                    has_audio = true;
                }
            }
            if player.frame().unwrap().is_some() {
                frames += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })
    .await
    .unwrap();
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires ffmpeg and libmpv2"]
async fn live_fails_over_to_extensionless_hls_and_skips_watch_history() {
    let dir = tempfile::tempdir().unwrap();
    let segment = dir.path().join("segment.ts");
    clip(&segment, &["-f", "mpegts"]);
    let host = host(dir.path()).await;
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let segment = gateway
        .register_bytes(std::fs::read(segment).unwrap(), "video/mp2t")
        .unwrap();
    let playlist = format!(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:3\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:3.0,\n{segment}\n#EXT-X-ENDLIST\n"
    );
    let url = gateway
        .register_bytes(playlist.into_bytes(), "application/vnd.apple.mpegurl")
        .unwrap();
    let bad_url = gateway
        .register_bytes(b"invalid".to_vec(), "video/x-flv")
        .unwrap();
    let server = tokio::spawn(gateway.clone().serve());
    let source = json!({
        "currentQn":400,"acceptQn":[{"qn":400},{"qn":250}],
        "lines":[{"label":"主线","streamUrl":bad_url},{"label":"备用","streamUrl":url},{"label":"兼容","streamUrl":url}],
    });
    let session = Arc::new(Mutex::new(Session {
        status: Status {
            live: true,
            loading: true,
            ..Status::default()
        },
        ..Session::default()
    }));
    let worker_session = session.clone();
    let worker =
        tokio::task::spawn_blocking(move || play_source(&worker_session, &source, true, None));
    let mut player = Playback::new(host.clone(), Handle::current());
    player.active = Some(session.clone());
    until(&mut player, |p| !p.status.loading && p.frame.is_some()).await;
    assert_eq!(player.status.line, 1);
    assert_eq!(player.status.duration_ms, 0);
    assert_eq!(player.status.qualities, [400, 250]);
    let original = player.frame.as_ref().unwrap().serial;
    player.change_line(2);
    assert_eq!(player.status.line, 2);
    assert!(player.status.loading);
    until(&mut player, |p| {
        !p.status.loading && p.frame.as_ref().unwrap().serial != original
    })
    .await;
    assert_eq!(player.status.line, 2);
    assert!(Arc::ptr_eq(&session, player.active.as_ref().unwrap()));
    player.stop();
    worker.await.unwrap().unwrap();
    let history = host.dispatch("history.list", json!({})).await.unwrap();
    assert_eq!(history["items"], json!([]));
    server.abort();
}

#[tokio::test]
async fn effects_follow_stage_order_and_reject_untrusted_filters_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Playback::new(host(dir.path()).await, Handle::current());
    let nodes = vec![
        json!({"pluginId":"org.miaobb.reverb","nodeId":"reverb","configuration":{"preset":"studio"}}),
        json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","parameters":{"1":44,"3":"1,volume=100"},"configuration":{"preset":"vocal"}}),
        json!({"pluginId":"org.miaobb.pitch","nodeId":"pitch","parameters":{"0":-12}}),
        json!({"pluginId":"org.miaobb.dynamics","nodeId":"dynamics","configuration":{"preset":"headphone"}}),
    ];
    player.set_nodes(nodes.clone()).unwrap();
    let expected = [2usize, 1, 3, 0].map(|i| nodes[i].clone());
    assert_eq!(player.active_nodes(), expected.as_slice());
    let graph = player.filters.as_ref();
    assert!(!graph.contains("volume"));
    let ordered = [
        "rubberband=pitch=0.50000000",
        "equalizer=f=62:t=q:w=1.4:g=12.",
        "acompressor=",
        "afir=",
    ]
    .map(|marker| graph.find(marker).unwrap());
    assert!(ordered.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(
        player
            .set_nodes(vec![
                json!({"pluginId":"org.miaobb.separation","nodeId":"mix"})
            ])
            .is_err()
    );
    assert_eq!(player.active_nodes(), expected.as_slice());
    player.set_nodes(vec![]).unwrap();
    assert!(player.filters.is_empty());
    let flat =
        json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","configuration":{"preset":"flat"}});
    let disabled =
        json!({"pluginId":"org.miaobb.dynamics","nodeId":"dynamics","parameters":{"0":0}});
    let (_, graph) = filters::compile(vec![flat, disabled]).unwrap();
    assert!(graph.is_empty());

    // Moving one pitch instance ahead of the other must change both the
    // presented node list and the actual filter order, leaving EQ last.
    let mut high = nodes[2].clone();
    high["parameters"]["0"] = json!(12);
    let low = nodes[2].clone();
    for (first, second, first_ratio, second_ratio) in [
        (&high, &low, "pitch=2.00000000", "pitch=0.50000000"),
        (&low, &high, "pitch=0.50000000", "pitch=2.00000000"),
    ] {
        player
            .set_nodes(vec![first.clone(), nodes[1].clone(), second.clone()])
            .unwrap();
        assert_eq!(
            player.active_nodes(),
            &[first.clone(), second.clone(), nodes[1].clone()]
        );
        let graph = player.filters.as_ref();
        assert!(graph.find(first_ratio).unwrap() < graph.find(second_ratio).unwrap());
        assert!(graph.find(second_ratio).unwrap() < graph.find("equalizer=").unwrap());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires libmpv2 and the built-in media fixture"]
async fn failed_decoder_releases_source_and_can_retry_into_audio_only_playback() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("fixture-media.mp4");
    std::fs::write(&media, b"bad file").unwrap();
    let host = host(dir.path()).await;
    host.dispatch("settings.update", json!({"resumePlayback":true}))
        .await
        .unwrap();
    host.dispatch(
        "history.upsert",
        json!({"videoId":"BV1FIXTURE001","partId":"1000","positionMs":7800,"durationMs":60000}),
    )
    .await
    .unwrap();
    let mut player = Playback::new(host.clone(), Handle::current());
    player.play(request());
    until(&mut player, |p| p.status.error.is_some()).await;
    let id = player
        .active
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .source_id
        .clone()
        .unwrap();
    assert!(
        host.dispatch("media.getSourceIdentity", json!({"sourceId":id}))
            .await
            .is_err()
    );
    std::fs::remove_file(media).unwrap();
    player.retry();
    until(&mut player, |p| {
        !p.status.loading && p.status.audio_only && p.status.position_ms > 7800
    })
    .await;
    assert!(player.frame.is_none());
    assert!(!player.status.video_ready);
    assert_eq!(player.status.stream_info["audioOnly"], true);
    assert!(player.status.stream_info["videoCodec"].is_null());
    assert!(player.set_audio_only(true).is_ok());
    assert!(player.set_audio_only(false).is_err());
    assert!(player.snapshot(&dir.path().join("audio.png")).is_err());
    player.set_nodes(vec![json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","configuration":{"preset":"rock"}})]).unwrap();
    let before = player.status.position_ms;
    until(&mut player, |p| p.status.position_ms > before + 230).await;
    player.change_audio_quality(30232);
    until(&mut player, |p| {
        !p.status.loading && p.status.audio_quality == 30232
    })
    .await;
    assert_eq!(player.active_nodes().len(), 1);
    player.set_nodes(vec![]).unwrap();
    let mut from_start = request();
    from_start["startMs"] = json!(0);
    player.play(from_start);
    until(&mut player, |p| {
        !p.status.loading && p.status.position_ms > 60
    })
    .await;
    assert!(player.status.position_ms < 1000);
    player.stop();
}
