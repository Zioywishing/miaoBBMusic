use std::path::Path;
use std::sync::{Arc, Mutex};

use miaobb_native_core::application::ports::{
    AudioSeparator, SeparationError, SeparationRequest, SeparationUpdate,
};
use miaobb_native_core::infrastructure::uvr::MdxNetSeparator;

#[tokio::test]
async fn native_mdx_separator_rejects_missing_inputs() {
    let separator = MdxNetSeparator::new();
    let result = separator
        .separate(
            SeparationRequest {
                checkpoint: None,
                input_audio: Path::new("/missing/input.m4a").to_owned(),
                model_path: Path::new("/missing/model.onnx").to_owned(),
                output_dir: Path::new("/missing/output").to_owned(),
            },
            None,
        )
        .await;

    assert!(matches!(result, Err(SeparationError::InvalidPath)));
}

#[tokio::test]
async fn native_mdx_separator_rejects_an_unknown_model_profile() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.wav");
    let model = temp.path().join("unknown.onnx");
    std::fs::write(&input, b"audio").unwrap();
    std::fs::write(&model, b"model").unwrap();

    let result = MdxNetSeparator::new()
        .separate(
            SeparationRequest {
                checkpoint: None,
                input_audio: input,
                model_path: model,
                output_dir: temp.path().join("output"),
            },
            None,
        )
        .await;

    assert!(matches!(
        result,
        Err(SeparationError::Inference(message)) if message.contains("unsupported MDX model profile")
    ));
}

#[tokio::test]
#[ignore = "requires the public UVR MDX model"]
async fn separates_a_real_audio_chunk_with_the_public_mdx_model() {
    let model = std::env::var("MIAOBB_UVR_TEST_MODEL").unwrap();
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.wav");
    let specification = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&input, specification).unwrap();
    let seconds = std::env::var("MIAOBB_UVR_TEST_SECONDS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);
    let sample_count = 44_100 * seconds;
    for index in 0..sample_count {
        let time = index as f32 / 44_100.0;
        let center = (time * 440.0 * std::f32::consts::TAU).sin() * 0.25;
        let side = (time * 220.0 * std::f32::consts::TAU).sin() * 0.1;
        writer
            .write_sample(((center + side) * i16::MAX as f32) as i16)
            .unwrap();
        writer
            .write_sample(((center - side) * i16::MAX as f32) as i16)
            .unwrap();
    }
    writer.finalize().unwrap();

    let streamed_instrumental = Arc::new(Mutex::new(Vec::new()));
    let streamed_vocals = Arc::new(Mutex::new(Vec::new()));
    let emitted_chunk_count = Arc::new(Mutex::new(0_usize));
    let announced_total_pcm_bytes = Arc::new(Mutex::new(None));
    let instrumental_sink = streamed_instrumental.clone();
    let vocal_sink = streamed_vocals.clone();
    let chunk_count_sink = emitted_chunk_count.clone();
    let total_pcm_sink = announced_total_pcm_bytes.clone();
    let observer = Arc::new(move |update: SeparationUpdate| {
        if let Some(total_pcm_bytes) = update.total_pcm_bytes {
            *total_pcm_sink.lock().unwrap() = Some(total_pcm_bytes);
        }
        if !update.instrumental_pcm.is_empty() {
            instrumental_sink
                .lock()
                .unwrap()
                .extend_from_slice(&update.instrumental_pcm);
            vocal_sink
                .lock()
                .unwrap()
                .extend_from_slice(&update.vocal_pcm);
            *chunk_count_sink.lock().unwrap() += 1;
        }
        true
    });
    let separator = MdxNetSeparator::new();
    let artifacts = separator
        .separate(
            SeparationRequest {
                checkpoint: None,
                input_audio: input,
                model_path: Path::new(&model).to_owned(),
                output_dir: temp.path().join("output"),
            },
            Some(observer),
        )
        .await
        .unwrap();

    let runtime = separator.inference_runtime();
    eprintln!("inference runtime: {runtime:?}");
    if std::env::var("MIAOBB_REQUIRE_GPU").as_deref() == Ok("1") {
        assert!(
            runtime.accelerated,
            "GPU was required but runtime is {runtime:?}"
        );
    }
    let expected_chunks = if seconds > 5 { 2 } else { 1 };
    assert!(*emitted_chunk_count.lock().unwrap() >= expected_chunks);
    assert_eq!(
        *announced_total_pcm_bytes.lock().unwrap(),
        Some(u64::from(sample_count) * 4)
    );

    for (path, streamed) in [
        (artifacts.instrumental_path, streamed_instrumental),
        (artifacts.vocal_path, streamed_vocals),
    ] {
        let mut reader = hound::WavReader::open(path).unwrap();
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(reader.spec().sample_rate, 44_100);
        assert_eq!(reader.duration(), sample_count);
        let final_pcm = reader
            .samples::<i16>()
            .flat_map(|sample| sample.unwrap().to_le_bytes())
            .collect::<Vec<_>>();
        assert_eq!(*streamed.lock().unwrap(), final_pcm);
        assert!(final_pcm.iter().any(|sample| *sample != 0));
    }
}

#[tokio::test]
#[ignore = "requires the public MDX model and a real music clip"]
async fn resumes_verified_windows_after_restart_without_changing_pcm() {
    use miaobb_native_core::application::ports::SeparationCheckpoint;
    use sha2::{Digest, Sha256};
    let output = std::path::PathBuf::from(std::env::var("MIAOBB_RESUME_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let input = std::path::PathBuf::from(std::env::var("MIAOBB_RESUME_INPUT").unwrap());
    let model = std::path::PathBuf::from(std::env::var("MIAOBB_UVR_TEST_MODEL").unwrap());
    let mut hash = Sha256::new();
    hash.update(std::fs::read(&input).unwrap());
    hash.update(std::fs::read(&model).unwrap());
    hash.update(miaobb_native_core::infrastructure::uvr::MDX_INFERENCE_VERSION);
    let identity = format!("{:x}", hash.finalize());
    let windows = output.join("windows");
    let request = SeparationRequest {
        input_audio: input,
        model_path: model,
        output_dir: output.join("interrupted"),
        checkpoint: Some(SeparationCheckpoint {
            directory: windows.clone(),
            identity,
        }),
    };
    let first = MdxNetSeparator::new();
    let result = first
        .separate(
            request.clone(),
            Some(Arc::new(|update| update.instrumental_pcm.is_empty())),
        )
        .await;
    assert!(matches!(result, Err(SeparationError::Cancelled)));
    let cached = std::fs::read_dir(&windows)
        .unwrap()
        .map(|r| r.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(cached.len(), 1);
    let modified = std::fs::metadata(&cached[0]).unwrap().modified().unwrap();
    drop(first);
    let restarted = MdxNetSeparator::new();
    let resumed = restarted
        .separate(
            SeparationRequest {
                output_dir: output.join("resumed"),
                ..request.clone()
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        std::fs::metadata(&cached[0]).unwrap().modified().unwrap(),
        modified,
        "completed window must be reused, not re-inferred and rewritten"
    );
    assert!(
        std::fs::read_dir(&windows).unwrap().count() > 1,
        "clip must cover multiple inference windows"
    );
    let reference = restarted
        .separate(
            SeparationRequest {
                checkpoint: None,
                output_dir: output.join("reference"),
                ..request
            },
            None,
        )
        .await
        .unwrap();
    let mut hashes = Vec::new();
    for (a, b) in [
        (resumed.instrumental_path, reference.instrumental_path),
        (resumed.vocal_path, reference.vocal_path),
    ] {
        let bytes = std::fs::read(a).unwrap();
        assert_eq!(
            bytes,
            std::fs::read(b).unwrap(),
            "resumed waveform must match uninterrupted processing byte for byte"
        );
        hashes.push(format!("{:x}", Sha256::digest(&bytes)));
    }
    std::fs::write(output.join("result.json"),serde_json::to_vec_pretty(&serde_json::json!({"status":"PASS","scope":"real music, model restart and verified window replay; both stems exactly match uninterrupted processing","sha256":hashes})).unwrap()).unwrap();
}

#[tokio::test]
#[ignore = "requires the public MDX model and a real music clip"]
async fn streaming_separation_preserves_pcm_and_resume_without_standalone_wavs() {
    use miaobb_native_core::application::ports::SeparationCheckpoint;
    use sha2::{Digest, Sha256};
    let root = tempfile::tempdir().unwrap();
    let input = std::path::PathBuf::from(std::env::var("MIAOBB_RESUME_INPUT").unwrap());
    let model = std::path::PathBuf::from(std::env::var("MIAOBB_UVR_TEST_MODEL").unwrap());
    let request = SeparationRequest {
        input_audio: input.clone(),
        model_path: model,
        output_dir: root.path().join("stream"),
        checkpoint: Some(SeparationCheckpoint {
            directory: root.path().join("windows"),
            identity: format!("{:x}", Sha256::digest(std::fs::read(input).unwrap())),
        }),
    };
    let separator = MdxNetSeparator::new();
    let cancelled = separator
        .separate_streaming(
            request.clone(),
            Arc::new(|update| update.instrumental_pcm.is_empty()),
        )
        .await;
    assert!(
        matches!(cancelled, Err(SeparationError::Cancelled)),
        "{cancelled:?}"
    );
    assert_eq!(
        std::fs::read_dir(&request.output_dir).unwrap().count(),
        0,
        "cancelled streaming must leave neither decoded scratch nor unused WAVs"
    );
    let windows = request.checkpoint.as_ref().unwrap().directory.clone();
    let checkpoint = std::fs::read_dir(&windows)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let modified = std::fs::metadata(&checkpoint).unwrap().modified().unwrap();
    let pcm = Arc::new(Mutex::new((Vec::new(), Vec::new())));
    let sink = pcm.clone();
    separator
        .separate_streaming(
            request.clone(),
            Arc::new(move |update| {
                let mut samples = sink.lock().unwrap();
                samples.0.extend(update.instrumental_pcm);
                samples.1.extend(update.vocal_pcm);
                true
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        std::fs::metadata(checkpoint).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(std::fs::read_dir(&request.output_dir).unwrap().count(), 0);
    let reference = separator
        .separate(
            SeparationRequest {
                output_dir: root.path().join("export"),
                ..request
            },
            None,
        )
        .await
        .unwrap();
    let samples = pcm.lock().unwrap();
    for (path, actual) in [
        (reference.instrumental_path, &samples.0),
        (reference.vocal_path, &samples.1),
    ] {
        let mut wav = hound::WavReader::open(path).unwrap();
        let expected = wav
            .samples::<i16>()
            .flat_map(|sample| sample.unwrap().to_le_bytes())
            .collect::<Vec<_>>();
        assert!(expected.iter().any(|sample| *sample != 0));
        assert_eq!(
            *actual, expected,
            "streaming PCM must match standalone export exactly"
        );
    }
}
