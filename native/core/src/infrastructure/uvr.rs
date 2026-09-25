use std::collections::HashMap;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::{fs::File, sync::Arc, sync::Mutex};

use async_trait::async_trait;
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use tokio::process::Command;
use tract_onnx::prelude::*;

use crate::application::ports::{
    AudioSeparator, InferenceRuntime, SeparationArtifacts, SeparationError, SeparationObserver,
    SeparationRequest, SeparationUpdate,
};

#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "android", target_arch = "aarch64"),
    target_os = "windows",
    target_os = "macos",
    target_os = "ios"
))]
use ort::ep::ExecutionProvider;

pub struct UvrProcessSeparator {
    executable: PathBuf,
}

impl UvrProcessSeparator {
    pub fn new(executable: &Path) -> Self {
        Self {
            executable: executable.to_owned(),
        }
    }
}

#[async_trait]
impl AudioSeparator for UvrProcessSeparator {
    fn inference_runtime(&self) -> InferenceRuntime {
        InferenceRuntime::cpu("External UVR process", None)
    }

    async fn separate(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        if !self.executable.is_absolute()
            || !self.executable.is_file()
            || !request.input_audio.is_absolute()
            || !request.input_audio.is_file()
            || !request.model_path.is_absolute()
            || !request.model_path.is_file()
            || !request.output_dir.is_absolute()
        {
            return Err(SeparationError::InvalidPath);
        }

        std::fs::create_dir_all(&request.output_dir)?;
        if let Some(observer) = &observer {
            observer(SeparationUpdate {
                progress_permille: 200,
                total_pcm_bytes: None,
                instrumental_pcm: vec![],
                vocal_pcm: vec![],
            });
        }
        let status = Command::new(&self.executable)
            .arg("--input")
            .arg(&request.input_audio)
            .arg("--model")
            .arg(&request.model_path)
            .arg("--output")
            .arg(&request.output_dir)
            .arg("--format")
            .arg("wav")
            .kill_on_drop(true)
            .status()
            .await?;
        if !status.success() {
            return Err(SeparationError::ProcessFailed(status.code()));
        }

        let artifacts = SeparationArtifacts {
            instrumental_path: request.output_dir.join("instrumental.wav"),
            vocal_path: request.output_dir.join("vocals.wav"),
        };
        if !artifacts.instrumental_path.is_file() || !artifacts.vocal_path.is_file() {
            return Err(SeparationError::MissingOutput);
        }
        if let Some(observer) = observer {
            observer(SeparationUpdate {
                progress_permille: 1000,
                total_pcm_bytes: None,
                instrumental_pcm: vec![],
                vocal_pcm: vec![],
            });
        }
        Ok(artifacts)
    }
}

const SAMPLE_RATE: u32 = 44_100;
const HOP: usize = 1_024;
const FRAMES: usize = 256;
const CHUNK_SIZE: usize = HOP * (FRAMES - 1);
/// Cache identities must change when inference time mapping changes.
pub const MDX_INFERENCE_VERSION: &str = "mdx-centered-istft-v2";

#[derive(Clone, Copy)]
enum PrimaryStem {
    Instrumental,
    Vocals,
}

#[derive(Clone, Copy)]
struct MdxProfile {
    n_fft: usize,
    dim_f: usize,
    compensate: f32,
    primary_stem: PrimaryStem,
}

impl MdxProfile {
    fn trim(self) -> usize {
        self.n_fft / 2
    }

    fn generated_size(self) -> usize {
        CHUNK_SIZE - 2 * self.trim()
    }
}

fn model_profile(path: &Path) -> Result<MdxProfile, SeparationError> {
    let filename = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let profile = match filename {
        "UVR_MDXNET_KARA.onnx" => MdxProfile {
            n_fft: 6_144,
            dim_f: 2_048,
            compensate: 1.035,
            primary_stem: PrimaryStem::Vocals,
        },
        "UVR_MDXNET_KARA_2.onnx" | "UVR-MDX-NET-Inst_Main.onnx" => MdxProfile {
            n_fft: 5_120,
            dim_f: 2_048,
            compensate: if filename == "UVR_MDXNET_KARA_2.onnx" {
                1.065
            } else {
                1.025
            },
            primary_stem: PrimaryStem::Instrumental,
        },
        "UVR-MDX-NET-Inst_HQ_3.onnx" => MdxProfile {
            n_fft: 6_144,
            dim_f: 3_072,
            compensate: 1.022,
            primary_stem: PrimaryStem::Instrumental,
        },
        _ => {
            return Err(SeparationError::Inference(format!(
                "unsupported MDX model profile: {filename}"
            )));
        }
    };
    Ok(profile)
}

pub struct MdxNetSeparator {
    models: Arc<Mutex<HashMap<PathBuf, PreparedMdx>>>,
    runtime: Arc<Mutex<InferenceRuntime>>,
}

impl MdxNetSeparator {
    pub fn new() -> Self {
        Self {
            models: Arc::new(Mutex::new(HashMap::new())),
            runtime: Arc::new(Mutex::new(preferred_runtime())),
        }
    }
}

impl Default for MdxNetSeparator {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AudioSeparator for MdxNetSeparator {
    fn inference_runtime(&self) -> InferenceRuntime {
        self.runtime
            .lock()
            .expect("inference runtime lock poisoned")
            .clone()
    }

    fn prepare_model(&self, model_path: &Path) -> Result<(), SeparationError> {
        prepare_mdx_model(model_path, &self.models, &self.runtime)
    }

    async fn separate(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        self.run(request, observer, true).await
    }

    async fn separate_streaming(
        &self,
        request: SeparationRequest,
        observer: SeparationObserver,
    ) -> Result<(), SeparationError> {
        self.run(request, Some(observer), false).await.map(|_| ())
    }
}

impl MdxNetSeparator {
    async fn run(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
        write_stems: bool,
    ) -> Result<SeparationArtifacts, SeparationError> {
        if !request.input_audio.is_absolute()
            || !request.input_audio.is_file()
            || !request.model_path.is_absolute()
            || !request.model_path.is_file()
            || !request.output_dir.is_absolute()
        {
            return Err(SeparationError::InvalidPath);
        }
        let models = self.models.clone();
        let runtime = self.runtime.clone();
        tokio::task::spawn_blocking(move || {
            separate_mdx(request, observer, &models, &runtime, write_stems)
        })
        .await
        .map_err(|error| SeparationError::Inference(error.to_string()))?
    }
}

fn separate_mdx(
    request: SeparationRequest,
    observer: Option<SeparationObserver>,
    models: &Mutex<HashMap<PathBuf, PreparedMdx>>,
    runtime: &Mutex<InferenceRuntime>,
    write_stems: bool,
) -> Result<SeparationArtifacts, SeparationError> {
    let profile = model_profile(&request.model_path)?;
    prepare_mdx_model(&request.model_path, models, runtime)?;
    let model = models
        .lock()
        .expect("MDX model cache lock poisoned")
        .get(&request.model_path)
        .map(|prepared| prepared.model.clone())
        .ok_or_else(|| SeparationError::Inference("prepared MDX model is missing".into()))?;
    std::fs::create_dir_all(&request.output_dir)?;
    let decoded_path = request.output_dir.join("decoded-stereo.f32le");
    let sample_count =
        match decode_stereo_to_raw(&request.input_audio, &decoded_path, observer.as_ref()) {
            Ok(sample_count) => sample_count,
            Err(error) => {
                let _ = std::fs::remove_file(&decoded_path);
                return Err(error);
            }
        };
    if let Some(observer) = &observer
        && !observer(SeparationUpdate {
            progress_permille: 160,
            total_pcm_bytes: Some(sample_count as u64 * 4),
            instrumental_pcm: vec![],
            vocal_pcm: vec![],
        })
    {
        let _ = std::fs::remove_file(&decoded_path);
        return Err(SeparationError::Cancelled);
    }
    let artifacts = SeparationArtifacts {
        instrumental_path: request.output_dir.join("instrumental.wav"),
        vocal_path: request.output_dir.join("vocals.wav"),
    };
    let result = demix_to_outputs(
        &decoded_path,
        sample_count,
        &model,
        profile,
        observer.as_ref(),
        write_stems.then_some(&artifacts),
        request.checkpoint.as_ref(),
    );
    let _ = std::fs::remove_file(decoded_path);
    result.map(|()| artifacts)
}

fn prepare_mdx_model(
    model_path: &Path,
    models: &Mutex<HashMap<PathBuf, PreparedMdx>>,
    runtime: &Mutex<InferenceRuntime>,
) -> Result<(), SeparationError> {
    if let Some(selected_runtime) = models
        .lock()
        .expect("MDX model cache lock poisoned")
        .get(model_path)
        .map(|prepared| prepared.runtime.clone())
    {
        restore_runtime(runtime, selected_runtime);
        return Ok(());
    }
    let profile = model_profile(model_path)?;
    let (model, selected_runtime) = load_model(model_path, profile)?;
    restore_runtime(runtime, selected_runtime.clone());
    models
        .lock()
        .expect("MDX model cache lock poisoned")
        .insert(
            model_path.to_owned(),
            PreparedMdx {
                model,
                runtime: selected_runtime,
            },
        );
    Ok(())
}

fn restore_runtime(runtime: &Mutex<InferenceRuntime>, selected_runtime: InferenceRuntime) {
    *runtime.lock().expect("inference runtime lock poisoned") = selected_runtime;
}

fn decode_stereo_to_raw(
    path: &Path,
    output_path: &Path,
    observer: Option<&SeparationObserver>,
) -> Result<usize, SeparationError> {
    let source = File::open(path)?;
    let stream = MediaSourceStream::new(Box::new(source), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| SeparationError::Audio(error.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| SeparationError::Audio("audio track not found".into()))?;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|value| value.audio())
        .ok_or_else(|| SeparationError::Audio("audio codec parameters are missing".into()))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(|error| SeparationError::Audio(error.to_string()))?;
    let track_id = track.id;
    let mut output = BufWriter::new(File::create(output_path)?);
    let mut source_rate = None;
    let mut previous = None;
    let mut source_index = 0_u64;
    let mut next_output_position = 0_f64;
    let mut output_samples = 0_usize;
    let mut last_check = None::<std::time::Instant>;
    while let Some(packet) = format
        .next_packet()
        .map_err(|error| SeparationError::Audio(error.to_string()))?
    {
        if last_check.is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(100)) {
            if let Some(observer) = observer
                && !observer(SeparationUpdate {
                    progress_permille: 0,
                    total_pcm_bytes: None,
                    instrumental_pcm: vec![],
                    vocal_pcm: vec![],
                })
            {
                return Err(SeparationError::Cancelled);
            }
            last_check = Some(std::time::Instant::now());
        }
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(value) => value,
            Err(SymphoniaError::DecodeError(_)) | Err(SymphoniaError::IoError(_)) => continue,
            Err(error) => return Err(SeparationError::Audio(error.to_string())),
        };
        let decoded_rate = decoded.spec().rate();
        if source_rate.is_some_and(|rate| rate != decoded_rate) {
            return Err(SeparationError::Audio(
                "audio sample rate changed during decoding".into(),
            ));
        }
        source_rate = Some(decoded_rate);
        let channels = decoded.spec().channels().count();
        let mut samples = vec![f32::MID; decoded.samples_interleaved()];
        decoded.copy_to_slice_interleaved(&mut samples);
        for frame in samples.chunks(channels) {
            let current = (frame[0], *frame.get(1).unwrap_or(&frame[0]));
            let Some(previous_frame) = previous else {
                previous = Some(current);
                continue;
            };
            source_index += 1;
            let rate = f64::from(decoded_rate);
            while next_output_position <= source_index as f64 {
                let fraction = (next_output_position - (source_index - 1) as f64) as f32;
                write_raw_frame(
                    &mut output,
                    previous_frame.0 + (current.0 - previous_frame.0) * fraction,
                    previous_frame.1 + (current.1 - previous_frame.1) * fraction,
                )?;
                output_samples += 1;
                next_output_position += rate / f64::from(SAMPLE_RATE);
            }
            previous = Some(current);
        }
    }
    if output_samples == 0
        && let Some((left, right)) = previous
    {
        write_raw_frame(&mut output, left, right)?;
        output_samples = 1;
    }
    output.flush()?;
    if output_samples == 0 {
        return Err(SeparationError::Audio("decoded audio is empty".into()));
    }
    Ok(output_samples)
}

fn write_raw_frame(
    output: &mut BufWriter<File>,
    left: f32,
    right: f32,
) -> Result<(), SeparationError> {
    output.write_all(&left.to_le_bytes())?;
    output.write_all(&right.to_le_bytes())?;
    Ok(())
}

#[derive(Clone)]
enum MdxModel {
    Tract(Arc<TypedRunnableModel>),
    #[cfg(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    ))]
    Accelerated(Arc<Mutex<ort::session::Session>>),
}

type RunnableMdx = Arc<MdxModel>;

#[derive(Clone)]
struct PreparedMdx {
    model: RunnableMdx,
    runtime: InferenceRuntime,
}

fn load_model(
    path: &Path,
    profile: MdxProfile,
) -> Result<(RunnableMdx, InferenceRuntime), SeparationError> {
    #[cfg(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    ))]
    match load_accelerated_model(path) {
        Ok((session, runtime)) => Ok((
            Arc::new(MdxModel::Accelerated(Arc::new(Mutex::new(session)))),
            runtime,
        )),
        Err(acceleration_error) => {
            let model = load_tract_model(path, profile)?;
            Ok((
                Arc::new(MdxModel::Tract(model)),
                InferenceRuntime::cpu("tract CPU", Some(acceleration_error)),
            ))
        }
    }

    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    )))]
    {
        let model = load_tract_model(path, profile)?;
        Ok((
            Arc::new(MdxModel::Tract(model)),
            InferenceRuntime::cpu("tract CPU", Some("GPU provider is unavailable".into())),
        ))
    }
}

fn load_tract_model(
    path: &Path,
    profile: MdxProfile,
) -> Result<Arc<TypedRunnableModel>, SeparationError> {
    tract_onnx::onnx()
        .model_for_path(path)
        .and_then(|model| model.with_input_fact(0, f32::fact([1, 4, profile.dim_f, FRAMES]).into()))
        .and_then(|model| model.into_optimized())
        .and_then(|model| model.into_runnable())
        .map_err(|error| SeparationError::Inference(error.to_string()))
}

#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "android", target_arch = "aarch64"),
    target_os = "windows",
    target_os = "macos",
    target_os = "ios"
))]
fn load_accelerated_model(
    path: &Path,
) -> Result<(ort::session::Session, InferenceRuntime), String> {
    let (provider, runtime) = accelerated_provider();
    if !provider.is_available().map_err(|error| error.to_string())? {
        return Err(format!("{} is unavailable", runtime.provider));
    }
    let session = ort::session::Session::builder()
        .map_err(|error| error.to_string())?
        .with_execution_providers([provider.build().error_on_failure()])
        .map_err(|error| error.to_string())?
        .with_disable_cpu_fallback()
        .map_err(|error| error.to_string())?
        .commit_from_file(path)
        .map_err(|error| error.to_string())?;
    Ok((session, runtime))
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn accelerated_provider() -> (ort::ep::WebGPU, InferenceRuntime) {
    (
        ort::ep::WebGPU::default()
            .with_dawn_backend_type(ort::ep::webgpu::DawnBackendType::Vulkan)
            .with_validation_mode(ort::ep::webgpu::ValidationMode::Disabled),
        InferenceRuntime {
            device_kind: "gpu".into(),
            provider: "WebGPU (Vulkan)".into(),
            accelerated: true,
            fallback_reason: None,
        },
    )
}

#[cfg(all(target_os = "android", target_arch = "aarch64"))]
fn accelerated_provider() -> (ort::ep::NNAPI, InferenceRuntime) {
    (
        ort::ep::NNAPI::default().with_disable_cpu(true),
        InferenceRuntime {
            device_kind: "gpu".into(),
            provider: "NNAPI (GPU/NPU)".into(),
            accelerated: true,
            fallback_reason: None,
        },
    )
}

#[cfg(target_os = "windows")]
fn accelerated_provider() -> (ort::ep::DirectML, InferenceRuntime) {
    (
        ort::ep::DirectML::default()
            .with_performance_preference(ort::ep::directml::PerformancePreference::HighPerformance)
            .with_device_filter(ort::ep::directml::DeviceFilter::Gpu),
        InferenceRuntime {
            device_kind: "gpu".into(),
            provider: "DirectML".into(),
            accelerated: true,
            fallback_reason: None,
        },
    )
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn accelerated_provider() -> (ort::ep::CoreML, InferenceRuntime) {
    (
        ort::ep::CoreML::default()
            .with_compute_units(ort::ep::coreml::ComputeUnits::CPUAndGPU)
            .with_static_input_shapes(true),
        InferenceRuntime {
            device_kind: "gpu".into(),
            provider: "CoreML (GPU)".into(),
            accelerated: true,
            fallback_reason: None,
        },
    )
}

fn preferred_runtime() -> InferenceRuntime {
    #[cfg(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    ))]
    {
        let (provider, runtime) = accelerated_provider();
        if provider.is_available().unwrap_or(false) {
            runtime
        } else {
            InferenceRuntime::cpu(
                "tract CPU",
                Some(format!("{} is unavailable", runtime.provider)),
            )
        }
    }

    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    )))]
    InferenceRuntime::cpu("tract CPU", Some("GPU provider is unavailable".into()))
}

fn demix_to_outputs(
    decoded_path: &Path,
    sample_count: usize,
    model: &RunnableMdx,
    profile: MdxProfile,
    observer: Option<&SeparationObserver>,
    artifacts: Option<&SeparationArtifacts>,
    checkpoint: Option<&crate::application::ports::SeparationCheckpoint>,
) -> Result<(), SeparationError> {
    let cache = checkpoint
        .map(|c| super::separation_checkpoint::WindowCache::new(&c.directory, &c.identity))
        .transpose()?;
    let generated_size = profile.generated_size();
    let trim = profile.trim();
    let pad = (generated_size - sample_count % generated_size) % generated_size;
    let chunk_count = (sample_count + pad).div_ceil(generated_size);
    let specification = wav_specification();
    let mut writers = artifacts
        .map(|artifacts| {
            Ok::<_, SeparationError>((
                hound::WavWriter::create(&artifacts.instrumental_path, specification)
                    .map_err(|error| SeparationError::Audio(error.to_string()))?,
                hound::WavWriter::create(&artifacts.vocal_path, specification)
                    .map_err(|error| SeparationError::Audio(error.to_string()))?,
            ))
        })
        .transpose()?;
    let offsets = (0..sample_count + pad)
        .step_by(generated_size)
        .collect::<Vec<_>>();
    for offset in offsets {
        // Preserve the media timeline and publish every chunk as soon as its inference finishes.
        // Waiting for a parallel batch here would make a completed first chunk unnecessarily
        // block behind the next one and defeats progressive playback.
        let take = generated_size.min(sample_count.saturating_sub(offset));
        let cached = cache
            .as_ref()
            .map(|c| c.load(offset, take, sample_count))
            .transpose()?
            .flatten();
        let (instrumental, vocals) = if let Some(pair) = cached {
            pair
        } else {
            let padded = read_padded_chunk(decoded_path, sample_count, trim, offset)?;
            let original = read_raw_frames(decoded_path, offset, take)?;
            let primary_chunk = demix_chunk(&padded, take, model, profile)?;
            let complement = [
                original[0]
                    .iter()
                    .zip(&primary_chunk[0])
                    .map(|(mix, stem)| mix - stem)
                    .collect::<Vec<_>>(),
                original[1]
                    .iter()
                    .zip(&primary_chunk[1])
                    .map(|(mix, stem)| mix - stem)
                    .collect::<Vec<_>>(),
            ];
            let pair = match profile.primary_stem {
                PrimaryStem::Instrumental => (primary_chunk, complement),
                PrimaryStem::Vocals => (complement, primary_chunk),
            };
            if let Some(cache) = &cache {
                cache.save(offset, sample_count, &pair.0, &pair.1)?;
            }
            pair
        };
        if let Some((instrumental_writer, vocal_writer)) = &mut writers {
            write_wav_chunk(instrumental_writer, &instrumental)?;
            write_wav_chunk(vocal_writer, &vocals)?;
        }
        if let Some(observer) = observer {
            let chunk_index = offset / generated_size;
            let progress_permille = 200 + (((chunk_index + 1) * 800 / chunk_count.max(1)) as u32);
            if !observer(SeparationUpdate {
                progress_permille,
                total_pcm_bytes: None,
                instrumental_pcm: pcm16_stereo(&instrumental),
                vocal_pcm: pcm16_stereo(&vocals),
            }) {
                return Err(SeparationError::Cancelled);
            }
        }
    }
    if let Some((instrumental_writer, vocal_writer)) = writers {
        instrumental_writer
            .finalize()
            .map_err(|error| SeparationError::Audio(error.to_string()))?;
        vocal_writer
            .finalize()
            .map_err(|error| SeparationError::Audio(error.to_string()))?;
    }
    Ok(())
}

fn demix_chunk(
    padded: &[Vec<f32>; 2],
    take: usize,
    model: &RunnableMdx,
    profile: MdxProfile,
) -> Result<[Vec<f32>; 2], SeparationError> {
    let input = stft(&padded[0], &padded[1], profile);
    let (shape, spectrum) = match model.as_ref() {
        MdxModel::Tract(model) => {
            let result = model
                .run(tvec!(Tensor::from(input).into()))
                .map_err(|error| SeparationError::Inference(error.to_string()))?;
            let spectrum = result[0]
                .to_plain_array_view::<f32>()
                .map_err(|error| SeparationError::Inference(error.to_string()))?;
            (
                spectrum.shape().to_vec(),
                spectrum.iter().copied().collect::<Vec<_>>(),
            )
        }
        #[cfg(any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "android", target_arch = "aarch64"),
            target_os = "windows",
            target_os = "macos",
            target_os = "ios"
        ))]
        MdxModel::Accelerated(session) => {
            let (values, offset) = input.into_raw_vec_and_offset();
            if offset != Some(0) {
                return Err(SeparationError::Inference(
                    "MDX input tensor is not contiguous".into(),
                ));
            }
            let input =
                ort::value::Tensor::from_array(([1_usize, 4, profile.dim_f, FRAMES], values))
                    .map_err(|error| SeparationError::Inference(error.to_string()))?;
            let mut session = session.lock().expect("accelerated model lock poisoned");
            let outputs = session
                .run(ort::inputs![input])
                .map_err(|error| SeparationError::Inference(error.to_string()))?;
            let (shape, values) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|error| SeparationError::Inference(error.to_string()))?;
            (
                shape.iter().map(|dimension| *dimension as usize).collect(),
                values.to_vec(),
            )
        }
    };
    let wave = istft(&spectrum, &shape, profile)?;
    let trim = profile.trim();
    let mut primary = [
        wave[0][trim..trim + take].to_vec(),
        wave[1][trim..trim + take].to_vec(),
    ];
    for channel in &mut primary {
        for sample in channel {
            *sample *= profile.compensate;
        }
    }
    Ok(primary)
}

fn read_padded_chunk(
    decoded_path: &Path,
    sample_count: usize,
    trim: usize,
    offset: usize,
) -> Result<[Vec<f32>; 2], SeparationError> {
    let mut padded = [vec![0.0; CHUNK_SIZE], vec![0.0; CHUNK_SIZE]];
    let padded_end = offset.saturating_add(CHUNK_SIZE);
    let source_padded_start = offset.max(trim);
    let source_padded_end = padded_end.min(trim.saturating_add(sample_count));
    if source_padded_start < source_padded_end {
        let source_start = source_padded_start - trim;
        let source_count = source_padded_end - source_padded_start;
        let source = read_raw_frames(decoded_path, source_start, source_count)?;
        let destination = source_padded_start - offset;
        padded[0][destination..destination + source_count].copy_from_slice(&source[0]);
        padded[1][destination..destination + source_count].copy_from_slice(&source[1]);
    }
    Ok(padded)
}

fn read_raw_frames(
    decoded_path: &Path,
    start: usize,
    count: usize,
) -> Result<[Vec<f32>; 2], SeparationError> {
    let mut file = File::open(decoded_path)?;
    file.seek(SeekFrom::Start((start as u64).saturating_mul(8)))?;
    let mut bytes = vec![0_u8; count.saturating_mul(8)];
    file.read_exact(&mut bytes)?;
    let mut channels = [Vec::with_capacity(count), Vec::with_capacity(count)];
    for frame in bytes.chunks_exact(8) {
        channels[0].push(f32::from_le_bytes(
            frame[0..4].try_into().expect("four bytes"),
        ));
        channels[1].push(f32::from_le_bytes(
            frame[4..8].try_into().expect("four bytes"),
        ));
    }
    Ok(channels)
}

fn pcm16_stereo(channels: &[Vec<f32>; 2]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(channels[0].len().min(channels[1].len()) * 4);
    for index in 0..channels[0].len().min(channels[1].len()) {
        for channel in channels {
            let sample = (channel[index].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bytes
}

fn window(n_fft: usize) -> Vec<f32> {
    (0..n_fft)
        .map(|index| 0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / n_fft as f32).cos())
        .collect()
}

fn stft(left: &[f32], right: &[f32], profile: MdxProfile) -> tract_ndarray::Array4<f32> {
    let mut input = tract_ndarray::Array4::zeros((1, 4, profile.dim_f, FRAMES));
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let transform = planner.plan_fft_forward(profile.n_fft);
    let window = window(profile.n_fft);
    for (channel, samples) in [left, right].into_iter().enumerate() {
        let trim = profile.trim();
        let mut centered = Vec::with_capacity(samples.len() + profile.n_fft);
        centered.extend((0..trim).rev().map(|index| samples[index + 1]));
        centered.extend_from_slice(samples);
        centered.extend((0..trim).map(|index| samples[samples.len() - 2 - index]));
        for frame in 0..FRAMES {
            let start = frame * HOP;
            let mut spectrum: Vec<rustfft::num_complex::Complex32> = centered
                [start..start + profile.n_fft]
                .iter()
                .zip(&window)
                .map(|(sample, weight)| rustfft::num_complex::Complex32::new(sample * weight, 0.0))
                .collect();
            transform.process(&mut spectrum);
            for bin in 0..profile.dim_f {
                input[[0, channel * 2, bin, frame]] = spectrum[bin].re;
                input[[0, channel * 2 + 1, bin, frame]] = spectrum[bin].im;
            }
        }
    }
    input
}

fn istft(
    spectrum: &[f32],
    shape: &[usize],
    profile: MdxProfile,
) -> Result<[Vec<f32>; 2], SeparationError> {
    if shape != [1, 4, profile.dim_f, FRAMES] {
        return Err(SeparationError::Inference(format!(
            "unexpected MDX output shape: {shape:?}"
        )));
    }
    let window = window(profile.n_fft);
    let output_len = (FRAMES - 1) * HOP + profile.n_fft;
    let mut output = [vec![0.0; output_len], vec![0.0; output_len]];
    let mut normalizer = vec![0.0; output_len];
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let inverse = planner.plan_fft_inverse(profile.n_fft);
    for frame in 0..FRAMES {
        let start = frame * HOP;
        for (channel, channel_output) in output.iter_mut().enumerate() {
            let mut bins = vec![rustfft::num_complex::Complex32::new(0.0, 0.0); profile.n_fft];
            for (bin, value) in bins.iter_mut().enumerate().take(profile.dim_f) {
                let real_index = ((channel * 2 * profile.dim_f + bin) * FRAMES) + frame;
                let imaginary_index = (((channel * 2 + 1) * profile.dim_f + bin) * FRAMES) + frame;
                *value = rustfft::num_complex::Complex32::new(
                    spectrum[real_index],
                    spectrum[imaginary_index],
                );
            }
            for bin in 1..profile.n_fft / 2 {
                bins[profile.n_fft - bin] = bins[bin].conj();
            }
            inverse.process(&mut bins);
            for index in 0..profile.n_fft {
                channel_output[start + index] +=
                    bins[index].re * window[index] / profile.n_fft as f32;
                if channel == 0 {
                    normalizer[start + index] += window[index] * window[index];
                }
            }
        }
    }
    for channel in &mut output {
        for (sample, weight) in channel.iter_mut().zip(&normalizer) {
            if *weight > 1e-8 {
                *sample /= *weight;
            }
        }
    }
    // stft() uses centered reflection padding, like torch.stft(center=True).
    // Remove that padding here, independently of demix_chunk's context trim.
    // Keeping it delayed the primary stem by n_fft/2 samples before subtracting
    // it from the original mixture, producing vocal leakage and phase errors.
    let center = profile.trim();
    Ok(output.map(|channel| channel[center..channel.len() - center].to_vec()))
}

fn wav_specification() -> hound::WavSpec {
    hound::WavSpec {
        channels: 2,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    }
}

fn write_wav_chunk<W: Write + Seek>(
    writer: &mut hound::WavWriter<W>,
    channels: &[Vec<f32>; 2],
) -> Result<(), SeparationError> {
    for index in 0..channels[0].len().min(channels[1].len()) {
        for channel in channels {
            let sample = (channel[index].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer
                .write_sample(sample)
                .map_err(|error| SeparationError::Audio(error.to_string()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{InferenceRuntime, Mutex, restore_runtime};

    #[test]
    fn centered_stft_inverse_restores_sample_positions_for_every_profile() {
        for name in [
            "UVR_MDXNET_KARA.onnx",
            "UVR-MDX-NET-Inst_Main.onnx",
            "UVR-MDX-NET-Inst_HQ_3.onnx",
        ] {
            let profile = super::model_profile(std::path::Path::new(name)).unwrap();
            let left: Vec<_> = (0..super::CHUNK_SIZE)
                .map(|i| {
                    (std::f32::consts::TAU * 17.0 * i as f32 / profile.n_fft as f32).sin() * 0.2
                })
                .collect();
            let right: Vec<_> = (0..super::CHUNK_SIZE)
                .map(|i| {
                    (std::f32::consts::TAU * 13.0 * i as f32 / profile.n_fft as f32).cos() * 0.3
                })
                .collect();
            let spectrum = super::stft(&left, &right, profile);
            let restored =
                super::istft(spectrum.as_slice().unwrap(), spectrum.shape(), profile).unwrap();
            assert_eq!(
                restored[0].len(),
                super::CHUNK_SIZE,
                "{name}: centered padding must be removed"
            );
            for (original, actual) in [(&left, &restored[0]), (&right, &restored[1])] {
                let margin = profile.n_fft;
                let error = original[margin..original.len() - margin]
                    .iter()
                    .zip(&actual[margin..actual.len() - margin])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0_f32, f32::max);
                assert!(
                    error < 0.0001,
                    "{name}: sample positions shifted, max error {error}"
                );
            }
        }
    }

    #[test]
    fn restoring_a_cached_model_also_restores_its_execution_provider() {
        let current = Mutex::new(InferenceRuntime::cpu(
            "tract CPU",
            Some("GPU model was unavailable".into()),
        ));
        let gpu = InferenceRuntime {
            device_kind: "gpu".into(),
            provider: "WebGPU (Vulkan)".into(),
            accelerated: true,
            fallback_reason: None,
        };

        restore_runtime(&current, gpu.clone());
        assert_eq!(*current.lock().unwrap(), gpu);

        let cpu = InferenceRuntime::cpu("tract CPU", Some("NNAPI rejected an op".into()));
        restore_runtime(&current, cpu.clone());
        assert_eq!(*current.lock().unwrap(), cpu);
    }
}

#[cfg(test)]
mod decode_cancellation_tests {
    use super::*;
    #[test]
    fn cancelled_owner_stops_during_decode_before_materializing_whole_source() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input.wav");
        let output = root.path().join("decoded.f32le");
        let mut writer = hound::WavWriter::create(
            &input,
            hound::WavSpec {
                channels: 2,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..44100 * 2 {
            writer.write_sample(123_i16).unwrap();
        }
        writer.finalize().unwrap();
        let observer: SeparationObserver = Arc::new(|_| false);
        assert!(matches!(
            decode_stereo_to_raw(&input, &output, Some(&observer)),
            Err(SeparationError::Cancelled)
        ));
        assert!(std::fs::metadata(&output).unwrap().len() < 44100 * 8);
        assert_eq!(decode_stereo_to_raw(&input, &output, None).unwrap(), 44100);
    }
}
