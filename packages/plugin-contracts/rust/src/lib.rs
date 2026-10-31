//! C-compatible streaming audio ABI. Buffer ownership stays with the caller.
use std::ffi::{c_char, c_void};

pub const ABI_VERSION: u32 = 1;
pub const OK: i32 = 0;
pub const INVALID_ARGUMENT: i32 = -1;
pub const UNSUPPORTED: i32 = -2;
pub const INTERNAL_ERROR: i32 = -3;

/// Interleaved f32 PCM, negotiated at instance creation. PTS is in source sample ticks.
#[repr(C)]
pub struct AudioSpan {
    pub data: *mut f32,
    pub capacity_samples: usize,
    pub frames: u32,
    pub channels: u32,
    pub sample_rate: u32,
    pub epoch: u64,
    pub pts_frames: i64,
}

#[repr(C)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u32,
    pub max_frames: u32,
}

/// Only `process` borrows media pointers; they cannot be retained after return.
/// Window/asynchronous audio uses AudioNodeApi; video negotiates separately.
#[repr(C)]
pub struct StreamingAudioApi {
    pub abi_version: u32,
    pub struct_size: u32,
    pub id: *const c_char,
    pub create: unsafe extern "C" fn(*const AudioFormat, *mut *mut c_void) -> i32,
    pub set_parameter: unsafe extern "C" fn(*mut c_void, u32, f64) -> i32,
    pub process: unsafe extern "C" fn(*mut c_void, *mut AudioSpan) -> i32,
    pub reset: unsafe extern "C" fn(*mut c_void, u64) -> i32,
    pub destroy: unsafe extern "C" fn(*mut c_void),
}

pub type Entry = unsafe extern "C" fn() -> *const StreamingAudioApi;

/// Flow control is a successful result, never a reason to bypass an effect.
pub const AGAIN: i32 = 1;
pub const END: i32 = 2;
pub const AUDIO_EOS: u32 = 1;

/// The node may copy/retain input in its own bounded window during submit.
/// Input memory is borrowed only for that call. Source sample ticks are unchanged.
#[repr(C)]
pub struct AudioInput {
    pub data: *const f32,
    pub frames: u32,
    pub channels: u32,
    pub sample_rate: u32,
    pub port: u32,
    pub flags: u32,
    pub epoch: u64,
    pub pts_frames: i64,
}
/// Output memory belongs to the plugin until release_output. It may be produced
/// asynchronously; receive itself must never block. END means all ports drained.
#[repr(C)]
pub struct AudioOutput {
    pub data: *const f32,
    pub frames: u32,
    pub channels: u32,
    pub sample_rate: u32,
    pub port: u32,
    pub epoch: u64,
    pub pts_frames: i64,
    pub token: *mut c_void,
}
#[repr(C)]
pub struct AudioNodeConfig {
    pub format: AudioFormat,
    pub node_id: *const c_char,
    /// UTF-8 JSON with immutable assets directory, private data/cache/model/temp
    /// directories and plugin-owned configuration. Never an internal app type.
    pub config_json: *const c_char,
    pub wake_context: *mut c_void,
    pub wake: unsafe extern "C" fn(*mut c_void),
}
#[repr(C)]
#[derive(Default)]
pub struct AudioPorts { pub inputs: u32, pub outputs: u32 }
#[repr(C)]
pub struct AudioNodeApi {
    pub abi_version: u32,
    pub struct_size: u32,
    pub create: unsafe extern "C" fn(*const AudioNodeConfig, *mut *mut c_void) -> i32,
    pub ports: unsafe extern "C" fn(*mut c_void, *mut AudioPorts) -> i32,
    pub set_parameter: unsafe extern "C" fn(*mut c_void, u32, f64) -> i32,
    pub submit: unsafe extern "C" fn(*mut c_void, *const AudioInput) -> i32,
    pub receive: unsafe extern "C" fn(*mut c_void, *mut AudioOutput) -> i32,
    pub release_output: unsafe extern "C" fn(*mut c_void, *mut c_void),
    /// Cancel/join plugin work for the old epoch before returning. Destroy also
    /// joins all work: no callback or borrowed data may outlive the instance.
    pub reset: unsafe extern "C" fn(*mut c_void, u64) -> i32,
    pub destroy: unsafe extern "C" fn(*mut c_void),
}
pub type AudioNodeEntry = unsafe extern "C" fn() -> *const AudioNodeApi;

pub const MEDIA_AUDIO:u32=1;
pub const MEDIA_VIDEO:u32=2;
pub const MEDIA_METADATA:u32=3;
pub const MEMORY_CPU:u32=1;
pub const MEMORY_DRM:u32=2;
pub const MEMORY_ANDROID:u32=3;
pub const FORMAT_F32_INTERLEAVED:u32=1;
pub const FORMAT_RGBA:u32=u32::from_le_bytes(*b"AB24");
pub const FORMAT_BGRA:u32=u32::from_le_bytes(*b"AR24");
pub const FORMAT_RGBA_F16:u32=u32::from_le_bytes(*b"AB4H");
pub const FORMAT_NATIVE:u32=0;
pub type MediaHandle=u64;
#[repr(C)]
#[derive(Clone,Copy,Default)]
pub struct MediaPlane {
    pub data:*mut u8,pub length:usize,pub stride:i64,pub offset:u64,
    pub fd:i32,pub reserved:u32,pub modifier:u64,
}
#[repr(C)]
#[derive(Clone,Copy,Default)]
pub struct MediaInfo {
    pub struct_size:u32,pub kind:u32,pub format:u32,pub memory:u32,
    pub width:u32,pub height:u32,pub channels:u32,pub sample_rate:u32,pub frames:u32,
    /// Visible x/y/width/height inside the coded allocation; all-zero means full frame.
    pub crop_rect:[u32;4],
    pub plane_count:u32,pub planes:[MediaPlane;4],pub native_handle:u64,
    pub epoch:u64,pub pts:i64,pub duration:i64,pub time_base_num:i32,pub time_base_den:i32,
    pub color_primaries:u32,pub color_transfer:u32,pub color_matrix:u32,pub color_range:u32,
    /// Borrowed sync-file descriptor. Duplicate before importing into an API that consumes it.
    pub ready_fence_fd:i32,pub flags:u32,
    pub mastering_display:[f32;10],pub content_light:[u32;2],
}
#[repr(C)]
#[derive(Clone,Copy,Default)]
pub struct NativeGpuContext {pub backend:u32,pub device:u64,pub context:u64,pub surface:u64}
#[repr(C)]
pub struct MediaHostApi {
    pub abi_version:u32,pub struct_size:u32,pub context:*mut c_void,
    pub retain:unsafe extern "C" fn(*mut c_void,MediaHandle),
    pub release:unsafe extern "C" fn(*mut c_void,MediaHandle),
    /// Consumes a reference and its GPU completion fence; buffers are reclaimed
    /// only after every GPU consumer is complete. -1 means no outstanding GPU use.
    pub release_after:unsafe extern "C" fn(*mut c_void,MediaHandle,i32),
    pub describe:unsafe extern "C" fn(*mut c_void,MediaHandle,*mut MediaInfo)->i32,
    pub allocate:unsafe extern "C" fn(*mut c_void,*const MediaInfo,*mut MediaHandle)->i32,
    pub make_writable:unsafe extern "C" fn(*mut c_void,*mut MediaHandle)->i32,
    /// Explicit conversion/readback. CPU wait is allowed here, never implicit at
    /// every GPU node. Returns an owned reference in the requested storage/format.
    pub convert:unsafe extern "C" fn(*mut c_void,MediaHandle,*const MediaInfo,*mut MediaHandle)->i32,
    /// Consumes a completion fence (including on error) for an exclusive output.
    /// The producer must include dependencies of all previous uses in this fence.
    pub set_ready_fence:unsafe extern "C" fn(*mut c_void,MediaHandle,i32)->i32,
    /// Current-thread group context; backend 1 is GLES3. Handles are borrowed.
    pub gpu_context:unsafe extern "C" fn(*mut c_void,*mut NativeGpuContext)->i32,
    /// GPU additive composition/color gain into an exclusive allocated output.
    /// Dependencies are enqueued on the GPU; no CPU readback or intermediate encode.
    pub gpu_compose:unsafe extern "C" fn(*mut c_void,*const MediaHandle,*const f64,u32,MediaHandle)->i32,
}
#[repr(C)]
#[derive(Clone,Copy,Default)]
pub struct MediaPort {pub kind:u32,pub storage_mask:u32,pub format:u32,pub sample_rate:u32,pub channels:u32,pub flags:u32,pub retained_frames:u32,pub reserved:u32,pub latency_us:u64}
pub const PORT_OWNED_INPUT:u32=1;
pub const MEDIA_OWNED_INPUT:u32=2;
/// Backing storage is borrowed from a finite decoder pool. A retaining node
/// declares retained_frames so the group can detach storage at that boundary.
pub const MEDIA_PRODUCER_POOL:u32=4;
pub const MEDIA_SYNC_OWNED:u64=1;
#[repr(C)]
pub struct MediaNodeConfig {
    pub struct_size:u32,pub node_id:*const c_char,pub config_json:*const c_char,
    pub host:*const MediaHostApi,pub wake_context:*mut c_void,pub wake:unsafe extern "C" fn(*mut c_void),
}
#[repr(C)]
#[derive(Default)]
pub struct MediaOutput {pub port:u32,pub frame:MediaHandle}
#[repr(C)]
pub struct MediaNodeApi {
    pub abi_version:u32,pub struct_size:u32,
    pub capabilities:u64,
    pub create:unsafe extern "C" fn(*const MediaNodeConfig,*mut *mut c_void)->i32,
    /// Direction 0=input, 1=output. A null array queries count. Ports are static
    /// for an instance; formats are negotiated before connecting source data.
    pub ports:unsafe extern "C" fn(*mut c_void,u32,*mut MediaPort,*mut u32)->i32,
    pub set_parameter:unsafe extern "C" fn(*mut c_void,u32,f64)->i32,
    /// Borrowed input; retain when asynchronous work outlives submit. EOS uses
    /// frame=0. AGAIN leaves the input with its caller, OK accepts it.
    pub submit:unsafe extern "C" fn(*mut c_void,u32,MediaHandle,u32)->i32,
    /// Nonblocking; OK transfers an owned host-allocated frame to the caller.
    pub receive:unsafe extern "C" fn(*mut c_void,*mut MediaOutput)->i32,
    pub reset:unsafe extern "C" fn(*mut c_void,u64)->i32,
    pub destroy:unsafe extern "C" fn(*mut c_void),
}
pub type MediaNodeEntry=unsafe extern "C" fn()->*const MediaNodeApi;

/// Blocking source cursors for background work, independent of playback seek.
/// Each read transfers a host-owned raw frame; close does not invalidate leases.
#[repr(C)]
pub struct MediaSourceApi {
    pub abi_version:u32,pub struct_size:u32,pub context:*mut c_void,
    pub open:unsafe extern "C" fn(*mut c_void,*const c_char,u32,u32,u32,*mut *mut c_void)->i32,
    pub read:unsafe extern "C" fn(*mut c_void,*mut c_void,*mut MediaHandle)->i32,
    pub seek:unsafe extern "C" fn(*mut c_void,*mut c_void,i64)->i32,
    pub close:unsafe extern "C" fn(*mut c_void,*mut c_void),
}
#[repr(C)]
pub struct TaskContext {
    pub struct_size:u32,pub job_id:*const c_char,pub kind:*const c_char,
    pub config_json:*const c_char,pub request_json:*const c_char,
    pub media:*const MediaHostApi,pub sources:*const MediaSourceApi,
    pub context:*mut c_void,
    pub cancelled:unsafe extern "C" fn(*mut c_void)->u32,
    /// Borrowed JSON values; plugins throttle progress themselves. The host only
    /// keeps the latest progress/result. Durable jobs/checkpoints belong to plugins.
    pub progress:unsafe extern "C" fn(*mut c_void,*const c_char)->i32,
    pub result:unsafe extern "C" fn(*mut c_void,*const c_char)->i32,
}
#[repr(C)]
pub struct TaskApi {
    pub abi_version:u32,pub struct_size:u32,
    /// Runs on a background worker. Check cancellation at chunk boundaries.
    /// Before returning, join callbacks and release all source cursors. Buffers
    /// may outlive execute only through their host-owned references/fences.
    pub execute:unsafe extern "C" fn(*const TaskContext)->i32,
}
pub type TaskEntry=unsafe extern "C" fn()->*const TaskApi;

/// Optional export `miaobb_parameter_event_v1`, callable with the same instance
/// pointer as its media/audio descriptor. Copy the event before returning.
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct ParameterEvent {pub struct_size:u32,pub key:u32,pub value:f64,pub epoch:u64,pub effective_us:i64,pub ramp_us:u64}
pub type ParameterEventFn=unsafe extern "C" fn(*mut c_void,*const ParameterEvent)->i32;

/// Optional nonblocking async work-status export. state 0=idle, 1=computing,
/// 2=backpressure, 3=input wait. Only computing has a progress deadline.
#[repr(C)]#[derive(Clone,Copy,Default)]
pub struct WorkStatus {pub struct_size:u32,pub state:u32,pub progress:u64,pub elapsed_us:u64,pub budget_us:u64}
pub type WorkStatusFn=unsafe extern "C" fn(*mut c_void,*mut WorkStatus)->i32;
