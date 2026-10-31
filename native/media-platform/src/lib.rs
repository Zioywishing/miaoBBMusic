//! Device adapters. Called by a native output worker, never by the Web UI.
#[cfg(target_os = "android")]
mod aaudio;
#[cfg(target_os = "linux")]
mod alsa;
#[cfg(feature = "decoder")]
pub mod decoder;
#[cfg(feature = "decoder")]
pub mod resample;
#[cfg(unix)]
pub mod video_transport;
#[cfg(all(feature="decoder",target_os="linux"))]
pub mod gbm_video;
#[cfg(all(feature="decoder",target_os="android"))]
pub mod android_video;
#[cfg(all(feature="decoder",target_os="android"))]
pub mod android_gpu;
#[cfg(all(feature="decoder",target_os="linux"))]
pub mod linux_gpu;
#[cfg(all(feature="decoder",target_os="linux"))]
pub use linux_gpu as native_gpu;
#[cfg(all(feature="decoder",target_os="android"))]
pub use android_gpu as native_gpu;
#[cfg(unix)]
pub mod fence;
#[cfg(unix)]
pub mod retire;

#[derive(Debug)]
pub enum Error {
    Library(String),
    Device(i32),
    InvalidFormat,
    Unsupported,
    PauseUnsupported,
}
impl Error {
    pub fn device_disconnected(&self)->bool {matches!(self,Self::Device(-899|-19|-86))}
}

#[derive(Clone, Copy, Debug)]
pub struct DevicePosition {
    pub frame: u64,
    pub monotonic_ns: i64,
}

pub trait AudioDevice {
    fn diagnostics(&self)->Option<String> {None}
    fn priming_frames(&self)->usize {0}
    fn write(&mut self, pcm: &[f32]) -> Result<usize, Error>;
    fn position(&self) -> Result<Option<DevicePosition>, Error>;
    fn pause(&mut self, paused: bool) -> Result<(), Error>;
    fn discard(&mut self) -> Result<(), Error>;
}

#[cfg(target_os = "linux")]
pub type NativeAudioDevice = alsa::AlsaDevice;
#[cfg(target_os = "android")]
pub type NativeAudioDevice = aaudio::AAudioDevice;

fn monotonic_ns() -> i64 {
    let mut value = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut value) };
    value
        .tv_sec
        .saturating_mul(1_000_000_000)
        .saturating_add(value.tv_nsec)
}
pub fn monotonic_time_ns()->i64 {monotonic_ns()}
