//! Plugin-owned MDX implementation. No host application or playback imports.
use std::{path::Path,sync::{Arc,Mutex}};
#[cfg(any(all(target_os="linux",target_arch="x86_64"),target_os="windows",target_os="macos",target_os="ios"))]
use ort::ep::ExecutionProvider;
#[derive(Debug)]
pub enum SeparationError {Inference(String),HardwareUnavailable(String)}
impl std::fmt::Display for SeparationError {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {match self {Self::Inference(s)|Self::HardwareUnavailable(s)=>f.write_str(s)}}}
struct InferenceRuntime {device_kind:String,provider:String,accelerated:bool,fallback_reason:Option<String>}
const SAMPLE_RATE: u32 = 44_100;
const HOP: usize = 1_024;
const FRAMES: usize = 256;
const CHUNK_SIZE: usize = HOP * (FRAMES - 1);
/// Cache identities must change when inference time mapping changes.
#[cfg(not(target_os = "android"))]
pub const MDX_INFERENCE_VERSION: &str = "mdx-centered-istft-v2";
#[cfg(target_os = "android")]
pub const MDX_INFERENCE_VERSION: &str = "mdx-centered-istft-v2-opencl-fp32-v1";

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


#[derive(Clone)]
enum MdxModel {
    #[cfg(all(target_os = "android", target_arch = "aarch64"))]
    AndroidGpu(Arc<Mutex<miaobb_separation_gpu::AndroidGpuSession>>),
    #[cfg(any(
        all(target_os = "linux", target_arch = "x86_64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    ))]
    OnnxRuntime(Arc<Mutex<ort::session::Session>>),
}

type RunnableMdx = Arc<MdxModel>;


fn load_model(
    path: &Path,
    _profile: MdxProfile,
    _assets:&Path, _cache:&Path,
) -> Result<(RunnableMdx, InferenceRuntime), SeparationError> {
    #[cfg(all(target_os = "android", target_arch = "aarch64"))]
    {
        let model = miaobb_separation_gpu::AndroidGpuSession::load(path, _assets, _cache, _profile.dim_f, FRAMES)
            .map_err(SeparationError::HardwareUnavailable)?;
        return Ok((
            Arc::new(MdxModel::AndroidGpu(Arc::new(Mutex::new(model)))),
            InferenceRuntime {
                device_kind: "gpu".into(),
                provider: "MNN OpenCL GPU".into(),
                accelerated: true,
                fallback_reason: None,
            },
        ));
    }
    #[cfg(all(
        not(target_os = "android"),
        any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "android", target_arch = "aarch64"),
            target_os = "windows",
            target_os = "macos",
            target_os = "ios"
        )
    ))]
    {
        let (session, runtime) =
            load_ort_model(path).map_err(SeparationError::HardwareUnavailable)?;
        Ok((
            Arc::new(MdxModel::OnnxRuntime(Arc::new(Mutex::new(session)))),
            runtime,
        ))
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64"),
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    )))]
    Err(SeparationError::HardwareUnavailable(
        "No supported hardware inference provider on this platform".into(),
    ))
}

#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    target_os = "windows",
    target_os = "macos",
    target_os = "ios"
))]
fn load_ort_model(path: &Path) -> Result<(ort::session::Session, InferenceRuntime), String> {
    let (provider, runtime) = accelerated_provider();
    if !provider.is_available().map_err(|error| error.to_string())? {
        return Err(format!("{} is unavailable", runtime.provider));
    }
    let builder = ort::session::Session::builder()
        .map_err(|error| error.to_string())?
        .with_execution_providers([provider.build().error_on_failure()])
        .map_err(|error| error.to_string())?;
    let session = builder
        .with_intra_threads(1)
        .map_err(|error| error.to_string())?
        .with_inter_threads(1)
        .map_err(|error| error.to_string())?
        .with_intra_op_spinning(false)
        .map_err(|error| error.to_string())?
        .with_inter_op_spinning(false)
        .map_err(|error| error.to_string())?
        .with_disable_cpu_fallback()
        .map_err(|error| error.to_string())?
        .commit_from_file(path)
        .map_err(|error| error.to_string())?;
    Ok((session, runtime))
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn accelerated_provider() -> (ort::ep::WebGPU, InferenceRuntime) {
    use ort::ep::ArbitrarilyConfigurableExecutionProvider;
    (
        // The C API prefixes provider keys itself. ort rc.13's typed WebGPU
        // setters include that prefix again, silently leaving defaults in force.
        ort::ep::WebGPU::default()
            .with_arbitrary_config("dawnBackendType", "Vulkan")
            .with_arbitrary_config("validationMode", "disabled")
            .with_arbitrary_config("maxNumPendingDispatches", "1"),
        InferenceRuntime {
            device_kind: "gpu".into(),
            provider: "WebGPU (Vulkan)".into(),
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


fn demix_chunk(
    padded: &[Vec<f32>; 2],
    take: usize,
    model: &RunnableMdx,
    profile: MdxProfile,
    spectral: &mut SpectralTransform,
) -> Result<[Vec<f32>; 2], SeparationError> {
    let input = spectral.stft(&padded[0], &padded[1]);
    let (shape, spectrum): (Vec<usize>, Vec<f32>) = match model.as_ref() {
        #[cfg(all(target_os = "android", target_arch = "aarch64"))]
        MdxModel::AndroidGpu(session) => {
            let (values, _) = input.into_raw_vec_and_offset();
            let spectrum = session
                .lock()
                .expect("GPU model lock poisoned")
                .infer(&values)
                .map_err(SeparationError::HardwareUnavailable)?;
            (vec![1, 4, profile.dim_f, FRAMES], spectrum)
        }
        #[cfg(any(
            all(target_os = "linux", target_arch = "x86_64"),
            target_os = "windows",
            target_os = "macos",
            target_os = "ios"
        ))]
        MdxModel::OnnxRuntime(session) => {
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
                .map_err(|error| SeparationError::HardwareUnavailable(error.to_string()))?;
            let (shape, values) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|error| SeparationError::Inference(error.to_string()))?;
            (
                shape
                    .iter()
                    .map(|dimension| *dimension as usize)
                    .collect::<Vec<_>>(),
                values.to_vec(),
            )
        }
    };
    let wave = spectral.istft(&spectrum, &shape)?;
    let mut primary = wave;
    let _ = take;
    for channel in &mut primary {
        for sample in channel {
            *sample *= profile.compensate;
        }
    }
    Ok(primary)
}


fn window(n_fft: usize) -> Vec<f32> {
    (0..n_fft)
        .map(|index| 0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / n_fft as f32).cos())
        .collect()
}

/// Plans, windows, normalization and FFT scratch are reused for every frame and
/// inference chunk. No FFT planning or frame-sized allocation in the hot loop.
struct SpectralTransform {
    profile: MdxProfile,
    forward: Arc<dyn rustfft::Fft<f32>>,
    inverse: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    bins: Vec<rustfft::num_complex::Complex32>,
    forward_scratch: Vec<rustfft::num_complex::Complex32>,
    inverse_scratch: Vec<rustfft::num_complex::Complex32>,
    normalizer: Vec<f32>,
}
impl SpectralTransform {
    fn new(profile: MdxProfile) -> Self {
        let mut planner = rustfft::FftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(profile.n_fft);
        let inverse = planner.plan_fft_inverse(profile.n_fft);
        let zero = rustfft::num_complex::Complex32::new(0.0, 0.0);
        let window = window(profile.n_fft);
        let mut normalizer = vec![0.0; (FRAMES - 1) * HOP + profile.n_fft];
        for frame in 0..FRAMES {
            for (index, weight) in window.iter().enumerate() {
                normalizer[frame * HOP + index] += weight * weight;
            }
        }
        Self {
            profile,
            forward_scratch: vec![zero; forward.get_inplace_scratch_len()],
            inverse_scratch: vec![zero; inverse.get_inplace_scratch_len()],
            forward,
            inverse,
            window,
            normalizer,
            bins: vec![zero; profile.n_fft],
        }
    }

    fn stft(&mut self, left: &[f32], right: &[f32]) -> ndarray::Array4<f32> {
        let profile = self.profile;
        let mut input = ndarray::Array4::zeros((1, 4, profile.dim_f, FRAMES));
        let values = input.as_slice_mut().expect("contiguous spectral tensor");
        for (channel, samples) in [left, right].into_iter().enumerate() {
            let trim = profile.trim();
            let mut centered = Vec::with_capacity(samples.len() + profile.n_fft);
            centered.extend((0..trim).rev().map(|index| samples[index + 1]));
            centered.extend_from_slice(samples);
            centered.extend((0..trim).map(|index| samples[samples.len() - 2 - index]));
            for frame in 0..FRAMES {
                let start = frame * HOP;
                for ((bin, sample), weight) in self
                    .bins
                    .iter_mut()
                    .zip(&centered[start..start + profile.n_fft])
                    .zip(&self.window)
                {
                    *bin = rustfft::num_complex::Complex32::new(sample * weight, 0.0);
                }
                self.forward
                    .process_with_scratch(&mut self.bins, &mut self.forward_scratch);
                for bin in 0..profile.dim_f {
                    values[((channel * 2 * profile.dim_f + bin) * FRAMES) + frame] =
                        self.bins[bin].re;
                    values[(((channel * 2 + 1) * profile.dim_f + bin) * FRAMES) + frame] =
                        self.bins[bin].im;
                }
            }
        }
        input
    }

    fn istft(
        &mut self,
        spectrum: &[f32],
        shape: &[usize],
    ) -> Result<[Vec<f32>; 2], SeparationError> {
        let profile = self.profile;
        if shape != [1, 4, profile.dim_f, FRAMES] {
            return Err(SeparationError::Inference(format!(
                "unexpected MDX output shape: {shape:?}"
            )));
        }
        let mut output = [
            vec![0.0; self.normalizer.len()],
            vec![0.0; self.normalizer.len()],
        ];
        for frame in 0..FRAMES {
            let start = frame * HOP;
            for (channel, channel_output) in output.iter_mut().enumerate() {
                self.bins
                    .fill(rustfft::num_complex::Complex32::new(0.0, 0.0));
                for (bin, value) in self.bins.iter_mut().enumerate().take(profile.dim_f) {
                    let real_index = ((channel * 2 * profile.dim_f + bin) * FRAMES) + frame;
                    let imaginary_index =
                        (((channel * 2 + 1) * profile.dim_f + bin) * FRAMES) + frame;
                    *value = rustfft::num_complex::Complex32::new(
                        spectrum[real_index],
                        spectrum[imaginary_index],
                    );
                }
                for bin in 1..profile.n_fft / 2 {
                    self.bins[profile.n_fft - bin] = self.bins[bin].conj();
                }
                self.inverse
                    .process_with_scratch(&mut self.bins, &mut self.inverse_scratch);
                for index in 0..profile.n_fft {
                    channel_output[start + index] +=
                        self.bins[index].re * self.window[index] / profile.n_fft as f32;
                }
            }
        }
        for channel in &mut output {
            for (sample, weight) in channel.iter_mut().zip(&self.normalizer) {
                if *weight > 1e-8 {
                    *sample /= *weight;
                }
            }
        }
        let center = profile.trim();
        Ok(output.map(|channel| channel[center..channel.len() - center].to_vec()))
    }
}


struct CachedModel {model:std::sync::Weak<MdxModel>,provider:String}
type ModelSlot=Arc<Mutex<Option<CachedModel>>>;
static MODELS:std::sync::OnceLock<Mutex<std::collections::HashMap<String,ModelSlot>>>=std::sync::OnceLock::new();
fn models()->&'static Mutex<std::collections::HashMap<String,ModelSlot>> {MODELS.get_or_init(||Mutex::new(std::collections::HashMap::new()))}
type FileStamp=(std::path::PathBuf,u64,std::time::SystemTime);
static IDENTITIES:std::sync::OnceLock<Mutex<std::collections::HashMap<FileStamp,String>>>=std::sync::OnceLock::new();
fn model_identity(path:&Path)->Result<String,String> {
    use sha2::{Digest,Sha256};use std::io::Read;
    let metadata=std::fs::metadata(path).map_err(|e|e.to_string())?;let stamp=(path.to_owned(),metadata.len(),metadata.modified().map_err(|e|e.to_string())?);
    let mut identities=IDENTITIES.get_or_init(||Mutex::new(std::collections::HashMap::new())).lock().unwrap();if let Some(identity)=identities.get(&stamp) {return Ok(identity.clone());}
    let mut file=std::fs::File::open(path).map_err(|e|e.to_string())?;let mut hash=Sha256::new();let mut buffer=[0u8;65536];
    loop {let count=file.read(&mut buffer).map_err(|e|e.to_string())?;if count==0 {break;}hash.update(&buffer[..count]);}
    let identity=format!("{}:{}:{:x}",MDX_INFERENCE_VERSION,path.file_name().unwrap().to_string_lossy(),hash.finalize());identities.insert(stamp,identity.clone());Ok(identity)
}
pub struct Model {profile:MdxProfile,model:RunnableMdx,spectral:SpectralTransform,pub provider:String,pub identity:String}
impl Model {
    pub fn load(path:&Path,assets:&Path,cache:&Path)->Result<Self,String> {
        let profile=model_profile(path).map_err(|e|e.to_string())?;let identity=model_identity(path)?;
        let slot=models().lock().unwrap().entry(identity.clone()).or_insert_with(||Arc::new(Mutex::new(None))).clone();
        // The registry lock is never held while initializing a backend. Only
        // callers for this same model wait for its one shared initialization.
        let mut cached=slot.lock().unwrap();let existing=cached.as_ref().and_then(|entry|entry.model.upgrade().map(|model|(model,entry.provider.clone())));
        let (model,provider)=if let Some(existing)=existing {existing}else {
            let (model,runtime)=load_model(path,profile,assets,cache).map_err(|e|e.to_string())?;*cached=Some(CachedModel {model:Arc::downgrade(&model),provider:runtime.provider.clone()});(model,runtime.provider)
        };drop(cached);
        Ok(Self {profile,model,spectral:SpectralTransform::new(profile),provider,identity})
    }
    pub fn trim(&self)->usize {self.profile.trim()}
    pub fn hop(&self)->usize {self.profile.generated_size()}
    pub fn window(&self)->usize {CHUNK_SIZE}
    pub fn primary_is_vocal(&self)->bool {matches!(self.profile.primary_stem,PrimaryStem::Vocals)}
    pub fn infer(&mut self,input:&[Vec<f32>;2])->Result<[Vec<f32>;2],String> {demix_chunk(input,self.hop(),&self.model,self.profile,&mut self.spectral).map_err(|e|e.to_string())}
}
