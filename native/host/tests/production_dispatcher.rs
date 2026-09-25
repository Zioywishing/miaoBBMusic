use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::application::ports::{
    AudioSeparator, SeparationArtifacts, SeparationError, SeparationObserver, SeparationRequest,
    SeparationUpdate,
};
use miaobb_native_core::domain::catalog::{SearchPage, VideoDetail, VideoPart, VideoSummary};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::HostError;
use miaobb_native_host::source::{PlayableStream, SourceError};
use miaobb_native_host::{HostConfig, LoginState, NativeHost, SourceAdapter, SourceUser};
use serde_json::{Value, json};

#[derive(Default)]
struct FixtureSource {
    login_expires: bool,
    media_bytes: Option<Vec<u8>>,
    download_delay_ms: u64,
}

fn fixture_summary() -> VideoSummary {
    VideoSummary {
        bvid: "BV1REALPATH".into(),
        title: "生产链路测试视频".into(),
        creator: "fixture-upstream".into(),
        duration_ms: 120_000,
        play_count: 42,
        cover_url: "https://i0.hdslb.com/fixture-cover.jpg".into(),
    }
}

#[async_trait]
impl SourceAdapter for FixtureSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://passport.bilibili.com/fixture".into(),
            key: "fixture-key".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        if self.login_expires {
            return Ok(LoginState::Expired);
        }
        Ok(LoginState::Authenticated(SourceUser {
            id: "42".into(),
            name: "fixture-user".into(),
            avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
        }))
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(None)
    }

    async fn search(&self, _query: &str, page: u32) -> Result<SearchPage, SourceError> {
        Ok(SearchPage {
            items: vec![fixture_summary()],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn detail(&self, _video_id: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: fixture_summary(),
            description: "fixture detail".into(),
            parts: vec![VideoPart {
                cid: 99,
                page: 1,
                title: "P1".into(),
                duration_ms: 120_000,
            }],
        })
    }

    async fn playable(
        &self,
        _video_id: &str,
        _part_id: &str,
        _quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        Ok(PlayableStream {
            url: "https://fixture.bilivideo.com/video.mp4".into(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            bytes: self.media_bytes.clone(),
            quality: 64,
        })
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        _observer: Option<miaobb_native_host::source::DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        tokio::time::sleep(std::time::Duration::from_millis(self.download_delay_ms)).await;
        Ok(b"fixture-audio".to_vec())
    }

    fn session(&self) -> Option<String> {
        Some("SESSDATA=fixture".into())
    }

    fn logout(&self) {}
}

struct FixtureSeparator;

fn fixture_wav() -> Vec<u8> {
    let pcm = vec![0_u8; 44_100 * 4];
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36_u32 + pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&44_100_u32.to_le_bytes());
    wav.extend_from_slice(&(44_100_u32 * 4).to_le_bytes());
    wav.extend_from_slice(&4_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    wav
}

#[async_trait]
impl AudioSeparator for FixtureSeparator {
    async fn separate(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        std::fs::create_dir_all(&request.output_dir)?;
        let instrumental_path = request.output_dir.join("instrumental.wav");
        let vocal_path = request.output_dir.join("vocals.wav");
        std::fs::write(&instrumental_path, fixture_wav())?;
        std::fs::write(&vocal_path, fixture_wav())?;
        if let Some(observer) = observer {
            observer(SeparationUpdate {
                progress_permille: 500,
                total_pcm_bytes: Some(8_192),
                instrumental_pcm: vec![0; 4_096],
                vocal_pcm: vec![0; 4_096],
            });
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            observer(SeparationUpdate {
                progress_permille: 1000,
                total_pcm_bytes: None,
                instrumental_pcm: vec![0; 4_096],
                vocal_pcm: vec![0; 4_096],
            });
        }
        Ok(SeparationArtifacts {
            instrumental_path,
            vocal_path,
        })
    }
}

async fn host() -> (Arc<NativeHost>, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("model.onnx");
    std::fs::write(&model, b"model").unwrap();
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        media_executable: None,
        uvr_executable: Some(PathBuf::from("/fixture/uvr")),
        uvr_model: Some(model),
        source_mode: None,
    };
    let host = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(FixtureSeparator)),
    )
    .await
    .unwrap();
    (host, temp)
}

#[tokio::test]
async fn exposes_the_builtin_hugging_face_model_catalog() {
    let temp = tempfile::tempdir().unwrap();
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        media_executable: None,
        uvr_executable: None,
        uvr_model: None,
        source_mode: None,
    };
    let host = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(FixtureSeparator)),
    )
    .await
    .unwrap();

    let snapshot = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    let ids = snapshot["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| model["id"].as_str().unwrap())
        .collect::<Vec<_>>();

    assert_eq!(ids, ["uvr-karaoke-fast", "uvr-karaoke-v2", "uvr-inst-hq3"]);
}

#[tokio::test]
async fn rejects_truncated_and_same_size_corrupt_builtin_model_files() {
    let temp = tempfile::tempdir().unwrap();
    let models = temp.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    let model = models.join("UVR_MDXNET_KARA.onnx");
    let license = models.join("UVR_MDXNET_KARA.LICENSE");
    std::fs::write(&model, b"x").unwrap();
    std::fs::write(&license, b"bad").unwrap();
    std::fs::write(models.join("active-model"), b"uvr-karaoke-fast").unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            media_executable: None,
            uvr_executable: None,
            uvr_model: None,
            source_mode: None,
        },
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(FixtureSeparator)),
    )
    .await
    .unwrap();

    let truncated = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(truncated["models"][0]["status"], "failed");
    assert_eq!(truncated["models"][0]["active"], false);

    std::fs::File::create(&model)
        .unwrap()
        .set_len(29_704_436)
        .unwrap();
    std::fs::File::create(&license)
        .unwrap()
        .set_len(1_951)
        .unwrap();
    let same_size_corrupt = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(same_size_corrupt["models"][0]["status"], "failed");
    assert_eq!(same_size_corrupt["models"][0]["active"], false);
}

#[tokio::test]
async fn reports_an_expired_qr_and_rejects_further_polling_until_restart() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            media_executable: None,
            uvr_executable: None,
            uvr_model: None,
            source_mode: None,
        },
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource {
            login_expires: true,
            ..Default::default()
        }),
        Some(Arc::new(FixtureSeparator)),
    )
    .await
    .unwrap();

    host.dispatch("auth.startQrLogin", json!({})).await.unwrap();
    let expired = host.dispatch("auth.pollQrLogin", json!({})).await.unwrap();
    assert_eq!(expired["status"], "expired");
    assert!(matches!(
        host.dispatch("auth.pollQrLogin", json!({})).await,
        Err(HostError::LoginNotStarted)
    ));
}

#[tokio::test]
#[ignore = "downloads a pinned public Hugging Face model"]
async fn installs_activates_and_removes_a_pinned_hugging_face_model() {
    let temp = tempfile::tempdir().unwrap();
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        media_executable: None,
        uvr_executable: None,
        uvr_model: None,
        source_mode: None,
    };
    let host = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(FixtureSeparator)),
    )
    .await
    .unwrap();

    let task_id = host
        .dispatch("model.install", json!({ "modelId": "uvr-karaoke-fast" }))
        .await
        .unwrap()["taskId"]
        .as_str()
        .unwrap()
        .to_owned();
    wait_for_task(&host, &task_id, "completed").await;
    let model = temp.path().join("models").join("UVR_MDXNET_KARA.onnx");
    let license = temp.path().join("models").join("UVR_MDXNET_KARA.LICENSE");
    assert_eq!(std::fs::metadata(&model).unwrap().len(), 29_704_436);
    assert!(
        std::fs::read_to_string(&license)
            .unwrap()
            .contains("MIT License")
    );
    let snapshot = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(snapshot["models"][0]["status"], "installed");

    host.dispatch("model.remove", json!({ "modelId": "uvr-karaoke-fast" }))
        .await
        .unwrap();
    assert!(!model.exists());
    assert!(!license.exists());
}

#[tokio::test]
async fn routes_the_full_non_mock_hybrid_flow_through_one_dispatcher() {
    let (host, _temp) = host().await;

    let qr = host.dispatch("auth.startQrLogin", json!({})).await.unwrap();
    assert!(
        qr["qrResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    let auth = host.dispatch("auth.pollQrLogin", json!({})).await.unwrap();
    assert_eq!(auth["status"], "authenticated");
    assert!(
        auth["user"]["avatarResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let search = host
        .dispatch("search.videos", json!({ "query": "music", "cursor": "" }))
        .await
        .unwrap();
    assert_eq!(search["items"][0]["id"], "BV1REALPATH");
    assert!(
        search["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let detail = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1REALPATH" }))
        .await
        .unwrap();
    assert_eq!(detail["parts"][0]["id"], "99");
    // Legacy dual-element and growing-WAV entry points must be unavailable.
    for method in [
        "player.createSession",
        "player.setAudioMode",
        "separation.start",
    ] {
        assert!(matches!(
            host.dispatch(method, json!({})).await,
            Err(HostError::MethodNotFound)
        ));
    }
    let folder = host
        .dispatch(
            "favorite.createFolder",
            json!({ "parentId": "root", "name": "一级" }),
        )
        .await
        .unwrap();
    let folder_id = folder["nodeId"].as_str().unwrap();
    host.dispatch(
        "favorite.createFolder",
        json!({ "parentId": folder_id, "name": "二级" }),
    )
    .await
    .unwrap();
    host.dispatch(
        "favorite.addVideo",
        json!({ "folderId": folder_id, "videoId": "BV1REALPATH" }),
    )
    .await
    .unwrap();
    host.dispatch("settings.update", json!({ "wifiOnly": false }))
        .await
        .unwrap();

    let snapshot = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(
        snapshot["favorites"]["children"][0]["children"][0]["name"],
        "二级"
    );
    assert_eq!(
        snapshot["favorites"]["children"][0]["videoIds"][0],
        "BV1REALPATH"
    );
    assert_eq!(snapshot["favoriteVideos"][0]["title"], "生产链路测试视频");
    assert!(
        snapshot["favoriteVideos"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(snapshot["settings"]["wifiOnly"], false);
    assert!(snapshot["storage"]["modelBytes"].as_u64().is_some());
}

async fn wait_for_task(host: &NativeHost, task_id: &str, expected: &str) {
    // Live model downloads may take substantially longer than deterministic tasks.
    // Fast tests still return on their first matching snapshot.
    for _ in 0..6_000 {
        let snapshot = host
            .dispatch("app.getBootstrapSnapshot", json!({}))
            .await
            .unwrap();
        if snapshot["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|task| task["id"] == task_id)
            .is_some_and(|task| task["status"] == expected)
        {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("task {task_id} did not reach {expected}");
}

#[tokio::test]
async fn returns_protocol_errors_in_the_generated_envelope_shape() {
    let (host, _temp) = host().await;
    let request = json!({
        "requestId": "request-1",
        "method": "unknown.method",
        "payloadJson": "{}",
        "protocolVersion": 1,
    });
    let response: Value =
        serde_json::from_str(&host.handle_envelope_json(&request.to_string()).await).unwrap();
    assert_eq!(response["requestId"], "request-1");
    assert_eq!(response["error"]["code"], "METHOD_NOT_FOUND");
    assert_eq!(response["protocolVersion"], 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn v2_original_resource_resolves_without_any_player_or_model() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("source.mp4");
    assert!(
        std::process::Command::new("ffmpeg")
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
                "-c:a",
                "aac"
            ])
            .arg(&input)
            .status()
            .unwrap()
            .success()
    );
    let data = temp.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: data.clone(),
            uvr_executable: None,
            uvr_model: None,
            media_executable: Some(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/media-toolchain/linux/bin/ffmpeg"),
            ),
            source_mode: None,
        },
        SqliteUserDataStore::open(&data.join("user.sqlite")).unwrap(),
        Arc::new(FixtureSource {
            media_bytes: Some(std::fs::read(input).unwrap()),
            ..Default::default()
        }),
        None,
    )
    .await
    .unwrap();
    async fn request(host: &NativeHost, method: &str, payload: Value) -> Value {
        let text=host.handle_envelope_json(&json!({"requestId":"media-test","protocolVersion":2,"method":method,"payloadJson":payload.to_string()}).to_string()).await;
        let result: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(result["protocolVersion"], 2);
        assert!(result["error"].is_null(), "{result}");
        serde_json::from_str(result["resultJson"].as_str().unwrap()).unwrap()
    }
    let handshake = request(&host, "system.handshake", json!({})).await;
    assert_eq!(handshake["capabilities"], json!(["segmented-original-v1"]));
    let resolved=request(&host,"media.resolve",json!({"source":{"provider":"bilibili","videoId":"BV1RESOURCE","partId":"99","sourceVersion":""},"quality":80})).await;
    let id = resolved["resourceId"].as_str().unwrap();
    let snapshot = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let snapshot = request(&host, "media.get", json!({"resourceId":id})).await;
            if snapshot["video"]["finalized"] == true && snapshot["original"]["finalized"] == true {
                break snapshot;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let typed: miaobb_contracts::playback::MediaResourceSnapshot =
        serde_json::from_value(snapshot.clone()).unwrap();
    assert!(!typed.original.unwrap().coverage.is_empty());
    assert!(!snapshot.to_string().contains(temp.path().to_str().unwrap()));
    let bootstrap = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert!(bootstrap["player"].is_null());
    let released = request(&host, "media.release", json!({"resourceId":id})).await;
    assert_eq!(released["released"], true);
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while data.join("media-resources-v1").join(id).exists() {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("released original media must not accumulate on disk");
}

struct StartupMustNotPrepareModel;
#[async_trait]
impl AudioSeparator for StartupMustNotPrepareModel {
    fn prepare_model(&self, _: &std::path::Path) -> Result<(), SeparationError> {
        panic!("Host startup must not initialize inference")
    }
    async fn separate(
        &self,
        _: SeparationRequest,
        _: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        panic!("Media startup must not perform separation")
    }
}

#[tokio::test]
async fn startup_with_installed_model_does_not_initialize_inference() {
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("model.onnx");
    std::fs::write(&model, b"not loaded during startup").unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            media_executable: None,
            uvr_executable: None,
            uvr_model: Some(model),
            source_mode: None,
        },
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(StartupMustNotPrepareModel)),
    )
    .await
    .unwrap();
    let result = host.dispatch("system.handshake", json!({})).await.unwrap();
    assert_eq!(result["selectedProtocolVersion"], 1);
}

#[tokio::test]
async fn independent_preparation_admits_verified_audio_without_a_player() {
    use miaobb_native_core::infrastructure::separation_preparation::PreparationIdentity;
    use miaobb_native_host::separation_service::SeparationService;
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("model.onnx");
    std::fs::write(&model, b"model-fixture").unwrap();
    let identity = PreparationIdentity {
        provider: "bilibili".into(),
        video_id: "video".into(),
        part_id: "part".into(),
        source_version: "".into(),
        model_hash: format!("{:x}", Sha256::digest(b"model-fixture")),
        processing_version: "fixture-processing-v1-44100-stereo-flac16-v3".into(),
    };
    let root = temp.path().join("jobs");
    let service = SeparationService::new(
        &root,
        Arc::new(FixtureSource::default()),
        Arc::new(StartupMustNotPrepareModel),
        PathBuf::from("unused-until-inference"),
    )
    .unwrap();
    let task = service.ensure(&identity, &model, "request", 10).unwrap();
    service.preparation.release_request("request").unwrap();
    // Recreate the service before any network preparation, with no NativeHost/player.
    drop(service);
    let service = SeparationService::new(
        &root,
        Arc::new(FixtureSource::default()),
        Arc::new(StartupMustNotPrepareModel),
        PathBuf::from("unused-until-inference"),
    )
    .unwrap();
    let ready = service
        .prepare_next("native-worker")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ready.id, task.id);
    assert_eq!(ready.state, "ready");
    let inference = service.inference_task(&task.id).unwrap().unwrap();
    assert_eq!(
        inference.identity.content_hash,
        format!("{:x}", Sha256::digest(b"fixture-audio"))
    );
    assert_eq!(inference.identity.model_hash, identity.model_hash);
    assert!(
        service
            .prepare_next("native-worker")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        service.ensure(&identity, &model, "second", 10).unwrap().id,
        task.id
    );
}

#[tokio::test]
async fn v2_separation_admission_survives_host_restart_without_player_or_inference() {
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("model.onnx");
    std::fs::write(&model, b"uninitialized-model").unwrap();
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        media_executable: Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/media-toolchain/linux/bin/ffmpeg"),
        ),
        uvr_executable: None,
        uvr_model: Some(model),
        source_mode: None,
    };
    async fn call(host: &NativeHost, method: &str, payload: Value) -> Value {
        let response: Value = serde_json::from_str(
            &host
                .handle_envelope_json(
                    &json!({
                        "requestId":"separation-test", "protocolVersion":2, "method":method,
                        "payloadJson":payload.to_string()
                    })
                    .to_string(),
                )
                .await,
        )
        .unwrap();
        assert!(
            response.get("error").is_none() || response["error"].is_null(),
            "{response}"
        );
        serde_json::from_str(response["resultJson"].as_str().unwrap()).unwrap()
    }
    let host = NativeHost::with_parts(
        config.clone(),
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(StartupMustNotPrepareModel)),
    )
    .await
    .unwrap();
    let request = json!({"source":{"provider":"bilibili","videoId":"video","partId":"part","sourceVersion":""},
        "modelHash":format!("{:x}", Sha256::digest(b"uninitialized-model")),
        "processingVersion":format!("{}{}", miaobb_native_core::infrastructure::uvr::MDX_INFERENCE_VERSION,
            miaobb_native_core::infrastructure::separation_worker::OUTPUT_PROCESSING_SUFFIX),
        "requestId":"detached-request","priority":10});
    let status = call(&host, "scheduler.get", json!({})).await;
    assert_eq!(status["policy"]["revision"], 1);
    let mut policy = status["policy"].clone();
    policy["dailyBudgetSeconds"] = json!(30);
    let changed = call(&host, "scheduler.update", policy).await;
    assert_eq!(changed["policy"]["revision"], 2);
    let mut rule = request.clone();
    rule.as_object_mut().unwrap().remove("requestId");
    rule["id"] = json!("background-rule");
    rule["revision"] = json!(0);
    rule["enabled"] = json!(true);
    let saved_rule = call(&host, "scheduler.putRule", rule).await;
    assert_eq!(saved_rule["revision"], 1);
    assert_eq!(saved_rule["source"], request["source"]);
    let event_start = call(
        &host,
        "events.get",
        json!({"topic":"separation","epoch":"","cursor":0}),
    )
    .await;
    let task = call(&host, "separation.ensure", request.clone()).await;
    let event_request =
        json!({"topic":"separation","epoch":event_start["epoch"],"cursor":event_start["cursor"]});
    let events = call(&host, "events.get", event_request.clone()).await;
    assert_eq!(events["resyncRequired"], false);
    assert_eq!(events["events"][0]["objectId"], task["taskId"]);
    assert_eq!(
        call(&host, "events.get", event_request.clone()).await,
        events
    );
    assert_eq!(
        call(&host, "separation.list", json!({"afterId":"","limit":10})).await["tasks"][0]["taskId"],
        task["taskId"]
    );
    assert_eq!(task["state"], "queued");
    assert_eq!(task["phase"], "preparation");
    call(
        &host,
        "separation.releaseRequest",
        json!({"requestId":"detached-request"}),
    )
    .await;
    drop(host);
    let host = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(FixtureSource::default()),
        Some(Arc::new(StartupMustNotPrepareModel)),
    )
    .await
    .unwrap();
    assert_eq!(
        call(&host, "scheduler.get", json!({})).await["policy"],
        changed["policy"]
    );
    assert_eq!(
        call(&host, "scheduler.rules", json!({})).await["rules"],
        json!([saved_rule])
    );
    assert_eq!(
        call(&host, "events.get", event_request).await["resyncRequired"],
        true
    );
    let restored = call(&host, "separation.get", json!({"taskId":task["taskId"]})).await;
    assert_eq!(restored, task);
    let mut second_request = request;
    second_request["requestId"] = json!("second-request");
    let second = call(&host, "separation.ensure", second_request).await;
    assert_eq!(second["taskId"], task["taskId"]);
}

#[tokio::test]
async fn artifact_consumers_read_separation_without_a_player_and_release_independently() {
    use miaobb_native_core::application::separation::SeparationTaskRepository;
    use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
    use miaobb_native_core::infrastructure::separation_preparation::PreparationIdentity;
    use miaobb_native_host::artifact_service::SeparationArtifactService;
    use miaobb_native_host::separation_service::SeparationService;
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("model.onnx");
    std::fs::write(&model, b"model-fixture").unwrap();
    let root = temp.path().join("jobs");
    let service = SeparationService::new(
        &root,
        Arc::new(FixtureSource::default()),
        Arc::new(FixtureSeparator),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/media-toolchain/linux/bin/ffmpeg"),
    )
    .unwrap();
    let task = service
        .ensure(
            &PreparationIdentity {
                provider: "bilibili".into(),
                video_id: "video".into(),
                part_id: "part".into(),
                source_version: "".into(),
                model_hash: format!("{:x}", Sha256::digest(b"model-fixture")),
                processing_version: "fixture-44100-stereo-flac16-v3".into(),
            },
            &model,
            "request",
            10,
        )
        .unwrap();
    let event_start = service
        .events(miaobb_contracts::playback::EventRequest {
            topic: "artifact".into(),
            epoch: String::new(),
            cursor: 0,
        })
        .unwrap();
    assert!(event_start.resync_required);
    let initial = service.snapshot(&task.id).unwrap();
    service.prepare_next("preparer").await.unwrap();
    let admitted = service.snapshot(&task.id).unwrap();
    assert!(admitted.revision > initial.revision);
    let completed = service.worker.run_next("worker").await.unwrap().unwrap();
    let produced = service.snapshot(&task.id).unwrap();
    assert!(produced.revision > admitted.revision);
    let event_request = miaobb_contracts::playback::EventRequest {
        topic: "artifact".into(),
        epoch: event_start.epoch,
        cursor: event_start.cursor,
    };
    let published = service.events(event_request.clone()).unwrap();
    assert!(!published.resync_required);
    assert_eq!(published.events.len(), 1);
    let event = &published.events[0];
    assert_eq!(event.topic, "artifact");
    assert_eq!(Some(&event.object_id), produced.artifact_key.as_ref());
    let directory = service
        .worker
        .generation_directory(&completed)
        .unwrap()
        .join("instrumental");
    let manifest =
        miaobb_native_core::infrastructure::fragmented_media::FragmentManifest::read(&directory)
            .unwrap();
    assert_eq!(event.generation, manifest.generation);
    assert_eq!(event.revision, manifest.revision);
    // Replaying the same cursor is stable, and the task topic does not consume
    // or renumber the independently replayable artifact topic.
    service
        .events(miaobb_contracts::playback::EventRequest {
            topic: "separation".into(),
            epoch: String::new(),
            cursor: 0,
        })
        .unwrap();
    assert_eq!(service.events(event_request).unwrap(), published);
    let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
    let server = gateway.clone();
    let server_task = tokio::spawn(async move { server.serve().await });
    let artifacts =
        SeparationArtifactService::new(service.clone(), &root.join("artifacts"), gateway).unwrap();
    assert!(artifacts.acquire("../../outside").is_err());
    let first = artifacts.acquire(&completed.artifact_key).unwrap();
    let second = artifacts.acquire(&completed.artifact_key).unwrap();
    assert_eq!(artifacts.clear_obsolete().unwrap(), 0);
    assert_ne!(first.lease_id, second.lease_id);
    assert_eq!(first.mime, "audio/mp4; codecs=\"fLaC\"");
    let init = reqwest::get(second.init_url.as_ref().unwrap())
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(init)),
        second.init_sha256.unwrap()
    );
    assert!(artifacts.release(&first.lease_id));
    assert!(artifacts.get(&first.lease_id).is_err());
    assert!(artifacts.get(&second.lease_id).unwrap().finalized);
    assert_eq!(
        service.queue.get(&completed.task_id).unwrap().revision,
        completed.revision
    );
    assert!(artifacts.release(&second.lease_id));
    server_task.abort();
}

#[tokio::test]
async fn scheduler_stops_preparation_on_budget_and_waits_for_native_conditions_without_a_player() {
    use miaobb_native_core::infrastructure::separation_preparation::PreparationIdentity;
    use miaobb_native_host::separation_runner::SeparationRunner;
    use miaobb_native_host::separation_service::SeparationService;
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("model");
    std::fs::write(&model, b"model").unwrap();
    let service = SeparationService::new(
        &temp.path().join("tasks"),
        Arc::new(FixtureSource {
            download_delay_ms: 10000,
            ..Default::default()
        }),
        Arc::new(StartupMustNotPrepareModel),
        PathBuf::from("unused-ffmpeg"),
    )
    .unwrap();
    let task = service
        .ensure(
            &PreparationIdentity {
                provider: "bilibili".into(),
                video_id: "video".into(),
                part_id: "part".into(),
                source_version: "".into(),
                model_hash: format!("{:x}", Sha256::digest(b"model")),
                processing_version: format!(
                    "test{}",
                    miaobb_native_core::infrastructure::separation_worker::OUTPUT_PROCESSING_SUFFIX
                ),
            },
            &model,
            "request",
            80,
        )
        .unwrap();
    let mut policy = service.scheduler.policy().unwrap();
    policy.charging_only = true;
    policy.daily_budget_seconds = 1;
    service.scheduler.update_policy(policy).unwrap();
    let runner = SeparationRunner::new(service.clone());
    runner.start();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(service.preparation.get(&task.id).unwrap().state, "queued");
    assert_eq!(
        service.scheduler.reason().unwrap().as_deref(),
        Some("CHARGING_REQUIRED")
    );
    runner.set_conditions(true, true, true);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if service.preparation.get(&task.id).unwrap().state == "running" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if service.scheduler.reason().unwrap().as_deref() == Some("DAILY_BUDGET_EXHAUSTED") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(service.preparation.get(&task.id).unwrap().state, "queued");
    assert!(!runner.is_busy());
    runner.stop();
}

#[tokio::test]
async fn exclusive_runtime_ownership_prevents_live_cleanup_and_reaps_only_abandoned_resources() {
    async fn open(config: &HostConfig) -> Result<Arc<NativeHost>, HostError> {
        NativeHost::with_parts(
            config.clone(),
            SqliteUserDataStore::open(&config.data_dir.join("user-data.sqlite3")).unwrap(),
            Arc::new(FixtureSource::default()),
            None,
        )
        .await
    }
    let directory = tempfile::tempdir().unwrap();
    let config = HostConfig {
        platform: "mobile".into(),
        data_dir: directory.path().into(),
        media_executable: None,
        uvr_executable: None,
        uvr_model: None,
        source_mode: None,
    };
    let first = open(&config).await.unwrap();
    let root = directory.path().join("media-resources-v1");
    let abandoned = root.join("730fc21d-180d-4ce1-a0d6-c7e97a5da4b5");
    std::fs::create_dir_all(&abandoned).unwrap();
    std::fs::write(abandoned.join("partial.m4s"), b"partial").unwrap();
    std::fs::write(root.join("sentinel.txt"), b"preserve").unwrap();
    assert!(
        matches!(open(&config).await, Err(HostError::Storage(message)) if message == "DATA_DIRECTORY_IN_USE")
    );
    assert!(abandoned.exists());
    assert!(!first.start_separation_runner());
    drop(first);
    let second = open(&config).await.unwrap();
    assert!(!abandoned.exists());
    assert_eq!(
        std::fs::read(root.join("sentinel.txt")).unwrap(),
        b"preserve"
    );
    drop(second);
}
