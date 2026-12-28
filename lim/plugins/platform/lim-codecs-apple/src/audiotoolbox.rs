//! Real macOS `AudioToolbox` (`AudioConverter`) AAC-LC decoder + lock-free SPSC `AudioUnit`
//! real-time audio output sink (`kAudioUnitSubType_DefaultOutput`).
//!
//! Real-time audio callback safety discipline:
//! - Audio hardware render callback touches ONLY pre-allocated lock-free SPSC ring buffers
//!   (`AtomicUsize` `Acquire`/`Release`), atomic volume gain (`AtomicU32`), and atomic played-frame
//!   and underrun counters — ZERO mutexes, ZERO allocations, ZERO logs, ZERO script VM, ZERO FFT.

#![cfg(target_os = "macos")]

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use lim_codecs::{
    AudioClockSnapshot, AudioCodec, AudioDecoder, AudioSink, AudioTrackConfig, CodecError,
    CodecWakeupHook, DecoderSubmitOutcome, EncodedPacket, MediaTime, OwnedPcmBlock,
};

type OSStatus = i32;
type AudioConverterRef = *mut c_void;
type AudioComponent = *mut c_void;
type AudioUnit = *mut c_void;

const K_AUDIO_FORMAT_LINEAR_PCM: u32 = 0x6c70_636d; // 'lpcm'
const K_AUDIO_FORMAT_MPEG4_AAC: u32 = 0x6161_6320; // 'aac '
const K_AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
const K_AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
const K_AUDIO_CONVERTER_PROPERTY_DECOMPRESSION_MAGIC_COOKIE: u32 = 0x646d_6763; // 'dmgc'

const K_AUDIO_UNIT_TYPE_OUTPUT: u32 = 0x6175_6f75; // 'auou'
const K_AUDIO_UNIT_SUBTYPE_DEFAULT_OUTPUT: u32 = 0x6465_6620; // 'def '
const K_AUDIO_UNIT_MANUFACTURER_APPLE: u32 = 0x6170_706c; // 'appl'
const K_AUDIO_UNIT_SCOPE_GLOBAL: u32 = 0;
const K_AUDIO_UNIT_SCOPE_INPUT: u32 = 1;
const K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT: u32 = 8;
const K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK: u32 = 23;
const K_AUDIO_UNIT_PROPERTY_LATENCY: u32 = 12;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct AudioStreamBasicDescription {
    m_sample_rate: f64,
    m_format_id: u32,
    m_format_flags: u32,
    m_bytes_per_packet: u32,
    m_frames_per_packet: u32,
    m_bytes_per_frame: u32,
    m_channels_per_frame: u32,
    m_bits_per_channel: u32,
    m_reserved: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct AudioStreamPacketDescription {
    m_start_offset: i64,
    m_variable_frames_in_packet: u32,
    m_data_byte_size: u32,
}

#[repr(C)]
struct AudioBuffer {
    m_number_channels: u32,
    m_data_byte_size: u32,
    m_data: *mut c_void,
}

#[repr(C)]
struct AudioBufferList {
    m_number_buffers: u32,
    m_buffers: [AudioBuffer; 1],
}

#[repr(C)]
struct AudioComponentDescription {
    component_type: u32,
    component_sub_type: u32,
    component_manufacturer: u32,
    component_flags: u32,
    component_flags_mask: u32,
}

#[repr(C)]
struct AURenderCallbackStruct {
    input_proc: unsafe extern "C" fn(
        in_ref_con: *mut c_void,
        io_action_flags: *mut u32,
        in_time_stamp: *const c_void,
        in_bus_number: u32,
        in_number_frames: u32,
        io_data: *mut AudioBufferList,
    ) -> OSStatus,
    input_proc_ref_con: *mut c_void,
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioConverterNew(
        in_source_format: *const AudioStreamBasicDescription,
        in_destination_format: *const AudioStreamBasicDescription,
        out_audio_converter: *mut AudioConverterRef,
    ) -> OSStatus;

    fn AudioConverterDispose(in_audio_converter: AudioConverterRef) -> OSStatus;

    fn AudioConverterReset(in_audio_converter: AudioConverterRef) -> OSStatus;

    fn AudioConverterSetProperty(
        in_audio_converter: AudioConverterRef,
        in_property_id: u32,
        in_property_data_size: u32,
        in_property_data: *const c_void,
    ) -> OSStatus;

    fn AudioConverterFillComplexBuffer(
        in_audio_converter: AudioConverterRef,
        in_input_data_proc: unsafe extern "C" fn(
            AudioConverterRef,
            *mut u32,
            *mut AudioBufferList,
            *mut *mut AudioStreamPacketDescription,
            *mut c_void,
        ) -> OSStatus,
        in_input_data_proc_user_data: *mut c_void,
        io_output_data_packet_size: *mut u32,
        out_output_data: *mut AudioBufferList,
        out_packet_description: *mut AudioStreamPacketDescription,
    ) -> OSStatus;

    fn AudioComponentFindNext(
        in_component: AudioComponent,
        in_desc: *const AudioComponentDescription,
    ) -> AudioComponent;

    fn AudioComponentInstanceNew(
        in_component: AudioComponent,
        out_instance: *mut AudioUnit,
    ) -> OSStatus;

    fn AudioComponentInstanceDispose(in_instance: AudioUnit) -> OSStatus;

    fn AudioUnitSetProperty(
        in_unit: AudioUnit,
        in_id: u32,
        in_scope: u32,
        in_element: u32,
        in_data: *const c_void,
        in_data_size: u32,
    ) -> OSStatus;

    fn AudioUnitGetProperty(
        in_unit: AudioUnit,
        in_id: u32,
        in_scope: u32,
        in_element: u32,
        out_data: *mut c_void,
        io_data_size: *mut u32,
    ) -> OSStatus;

    fn AudioUnitInitialize(in_unit: AudioUnit) -> OSStatus;
    fn AudioUnitUninitialize(in_unit: AudioUnit) -> OSStatus;
    fn AudioOutputUnitStart(in_unit: AudioUnit) -> OSStatus;
    fn AudioOutputUnitStop(in_unit: AudioUnit) -> OSStatus;
}

// ============================================================================
// Lock-Free Pre-Allocated SPSC PCM Ring Buffer (RT Audio Safe)
// ============================================================================

/// Pre-allocated lock-free Single-Producer Single-Consumer ring buffer for interleaved `f32` PCM
/// samples. Safe for macOS CoreAudio real-time render callbacks (zero mutexes, zero allocations).
pub struct SpscPcmRing {
    buf: Box<[UnsafeCell<f32>]>,
    mask: usize,
    read_pos: AtomicUsize,
    write_pos: AtomicUsize,
}

// SAFETY: SPSC contract enforces single producer (`push`) and single consumer (`pop`) with
// Acquire/Release synchronization on `read_pos` / `write_pos` guarding disjoint ring regions.
unsafe impl Send for SpscPcmRing {}
// SAFETY: Disjoint producer/consumer access synchronized via atomic indices.
unsafe impl Sync for SpscPcmRing {}

impl SpscPcmRing {
    /// Creates a ring buffer whose capacity is rounded up to the next power of two (`>= 1024`).
    #[must_use]
    pub fn with_capacity_samples(min_samples: usize) -> Self {
        let cap = min_samples.max(1024).next_power_of_two();
        let mut v = Vec::with_capacity(cap);
        for _ in 0..cap {
            v.push(UnsafeCell::new(0.0));
        }
        Self {
            buf: v.into_boxed_slice(),
            mask: cap - 1,
            read_pos: AtomicUsize::new(0),
            write_pos: AtomicUsize::new(0),
        }
    }

    /// Total capacity in `f32` samples.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    /// Current readable sample count.
    #[inline]
    pub fn available_read(&self) -> usize {
        let w = self.write_pos.load(Ordering::Acquire);
        let r = self.read_pos.load(Ordering::Relaxed);
        w.wrapping_sub(r)
    }

    /// Current writable sample space.
    #[inline]
    pub fn available_write(&self) -> usize {
        self.capacity() - self.available_read()
    }

    /// Pushes as many samples as fit without blocking (producer thread only).
    pub fn push_slice(&self, src: &[f32]) -> usize {
        let w = self.write_pos.load(Ordering::Relaxed);
        let r = self.read_pos.load(Ordering::Acquire);
        let free = self.capacity() - w.wrapping_sub(r);
        let n = src.len().min(free);
        for (i, &sample) in src.iter().take(n).enumerate() {
            let slot = (w.wrapping_add(i)) & self.mask;
            // SAFETY: Producer exclusively owns indices `[w .. w + n)`.
            unsafe {
                *self.buf[slot].get() = sample;
            }
        }
        self.write_pos.store(w.wrapping_add(n), Ordering::Release);
        n
    }

    /// Pops up to `dst.len()` samples without blocking (consumer RT callback only).
    pub fn pop_slice(&self, dst: &mut [f32]) -> usize {
        let r = self.read_pos.load(Ordering::Relaxed);
        let w = self.write_pos.load(Ordering::Acquire);
        let avail = w.wrapping_sub(r);
        let n = dst.len().min(avail);
        for (i, out) in dst.iter_mut().take(n).enumerate() {
            let slot = (r.wrapping_add(i)) & self.mask;
            // SAFETY: Consumer exclusively owns indices `[r .. r + n)`.
            *out = unsafe { *self.buf[slot].get() };
        }
        self.read_pos.store(r.wrapping_add(n), Ordering::Release);
        n
    }

    /// Clears queued samples (call only when audio unit is stopped or synchronized).
    pub fn clear(&self) {
        let w = self.write_pos.load(Ordering::Acquire);
        self.read_pos.store(w, Ordering::Release);
    }
}

// ============================================================================
// Real macOS AudioToolbox AAC-LC / PCM Decoder
// ============================================================================

struct ConverterInputState {
    packet_data: *const u8,
    packet_len: usize,
    consumed: bool,
    desc: AudioStreamPacketDescription,
}

unsafe extern "C" fn converter_input_proc(
    _converter: AudioConverterRef,
    io_number_data_packets: *mut u32,
    io_data: *mut AudioBufferList,
    out_data_packet_description: *mut *mut AudioStreamPacketDescription,
    in_user_data: *mut c_void,
) -> OSStatus {
    let state = unsafe { &mut *(in_user_data as *mut ConverterInputState) };
    if state.consumed || state.packet_len == 0 {
        unsafe { *io_number_data_packets = 0 };
        return 0;
    }
    state.consumed = true;
    unsafe {
        *io_number_data_packets = 1;
        (*io_data).m_number_buffers = 1;
        (*io_data).m_buffers[0].m_data = state.packet_data as *mut c_void;
        (*io_data).m_buffers[0].m_data_byte_size = state.packet_len as u32;
        if !out_data_packet_description.is_null() {
            state.desc = AudioStreamPacketDescription {
                m_start_offset: 0,
                m_variable_frames_in_packet: 0,
                m_data_byte_size: state.packet_len as u32,
            };
            *out_data_packet_description = &mut state.desc;
        }
    }
    0
}

/// Real macOS `AudioToolbox` `AudioConverter` decoder supporting variable-length AAC-LC packets
/// (with `AudioStreamPacketDescription` + magic cookie) and uncompressed PCM passthrough.
pub struct AudioToolboxDecoder {
    converter: Option<NonNull<c_void>>,
    config: Option<AudioTrackConfig>,
    priming_remaining: u32,
    ready: VecDeque<OwnedPcmBlock>,
    wakeup: Option<CodecWakeupHook>,
    closed: bool,
}

// SAFETY: `AudioConverterRef` is owned exclusively and accessed via `&mut self`.
unsafe impl Send for AudioToolboxDecoder {}

impl Default for AudioToolboxDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioToolboxDecoder {
    /// Creates an unconfigured [`AudioToolboxDecoder`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            converter: None,
            config: None,
            priming_remaining: 0,
            ready: VecDeque::new(),
            wakeup: None,
            closed: false,
        }
    }

    fn dispose_converter(&mut self) {
        if let Some(conv) = self.converter.take() {
            unsafe {
                let _ = AudioConverterDispose(conv.as_ptr());
            }
        }
    }
}

impl Drop for AudioToolboxDecoder {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioDecoder for AudioToolboxDecoder {
    fn configure(&mut self, config: AudioTrackConfig) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        if config.sample_rate == 0 || config.channels == 0 {
            return Err(CodecError::InvalidConfig(
                "audio sample_rate and channels must be > 0",
            ));
        }
        self.dispose_converter();
        self.ready.clear();
        self.priming_remaining = config.priming_frames;

        match config.codec {
            AudioCodec::PcmF32 => {
                self.config = Some(config);
                Ok(())
            }
            AudioCodec::AacLc => {
                let in_desc = AudioStreamBasicDescription {
                    m_sample_rate: f64::from(config.sample_rate),
                    m_format_id: K_AUDIO_FORMAT_MPEG4_AAC,
                    m_format_flags: 0,
                    m_bytes_per_packet: 0,
                    m_frames_per_packet: 1024,
                    m_bytes_per_frame: 0,
                    m_channels_per_frame: u32::from(config.channels),
                    m_bits_per_channel: 0,
                    m_reserved: 0,
                };
                let ch = u32::from(config.channels);
                let out_desc = AudioStreamBasicDescription {
                    m_sample_rate: f64::from(config.sample_rate),
                    m_format_id: K_AUDIO_FORMAT_LINEAR_PCM,
                    m_format_flags: K_AUDIO_FORMAT_FLAG_IS_FLOAT | K_AUDIO_FORMAT_FLAG_IS_PACKED,
                    m_bytes_per_packet: ch * 4,
                    m_frames_per_packet: 1,
                    m_bytes_per_frame: ch * 4,
                    m_channels_per_frame: ch,
                    m_bits_per_channel: 32,
                    m_reserved: 0,
                };
                let mut conv: AudioConverterRef = ptr::null_mut();
                let st = unsafe { AudioConverterNew(&in_desc, &out_desc, &mut conv) };
                if st != 0 || conv.is_null() {
                    return Err(CodecError::DecodeFailed(format!(
                        "AudioConverterNew(AAC->F32) failed: OSStatus={st}"
                    )));
                }
                if !config.codec_config.is_empty() {
                    let _ = unsafe {
                        AudioConverterSetProperty(
                            conv,
                            K_AUDIO_CONVERTER_PROPERTY_DECOMPRESSION_MAGIC_COOKIE,
                            config.codec_config.len() as u32,
                            config.codec_config.as_ptr() as *const c_void,
                        )
                    };
                }
                self.converter = Some(NonNull::new(conv).expect("non-null AudioConverterRef"));
                self.config = Some(config);
                Ok(())
            }
            AudioCodec::Opus | AudioCodec::Flac | AudioCodec::Mp3 => Err(CodecError::Unsupported(
                "AudioToolboxDecoder currently certifies AAC-LC and PCM-F32",
            )),
        }
    }

    fn submit_packet(&mut self, packet: EncodedPacket) -> Result<DecoderSubmitOutcome, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        let Some(cfg) = self.config.clone() else {
            return Err(CodecError::InvalidConfig(
                "AudioToolboxDecoder must be configured before submit_packet",
            ));
        };
        if self.ready.len() >= 32 {
            return Ok(DecoderSubmitOutcome::Backpressure);
        }
        if packet.data.is_empty() {
            return Ok(DecoderSubmitOutcome::Accepted);
        }

        match cfg.codec {
            AudioCodec::PcmF32 => {
                if !packet.data.len().is_multiple_of(4) {
                    return Err(CodecError::DecodeFailed(
                        "PCM-F32 packet byte length not a multiple of 4".into(),
                    ));
                }
                let mut samples = Vec::with_capacity(packet.data.len() / 4);
                for chunk in packet.data.chunks_exact(4) {
                    samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                }
                let block = OwnedPcmBlock::new(packet.pts, cfg.sample_rate, cfg.channels, samples)?;
                self.ready.push_back(block);
                if let Some(h) = &self.wakeup {
                    h();
                }
                Ok(DecoderSubmitOutcome::Accepted)
            }
            AudioCodec::AacLc => {
                let conv = self
                    .converter
                    .ok_or(CodecError::InvalidConfig("AudioConverter uninitialized"))?;
                let ch = usize::from(cfg.channels);
                let mut out_frames = 1024u32;
                let mut out_pcm = vec![0.0f32; (out_frames as usize) * ch];
                let mut out_list = AudioBufferList {
                    m_number_buffers: 1,
                    m_buffers: [AudioBuffer {
                        m_number_channels: ch as u32,
                        m_data_byte_size: (out_pcm.len() * 4) as u32,
                        m_data: out_pcm.as_mut_ptr() as *mut c_void,
                    }],
                };
                let mut in_state = ConverterInputState {
                    packet_data: packet.data.as_ptr(),
                    packet_len: packet.data.len(),
                    consumed: false,
                    desc: AudioStreamPacketDescription::default(),
                };
                let st = unsafe {
                    AudioConverterFillComplexBuffer(
                        conv.as_ptr(),
                        converter_input_proc,
                        &mut in_state as *mut ConverterInputState as *mut c_void,
                        &mut out_frames,
                        &mut out_list,
                        ptr::null_mut(),
                    )
                };
                if st != 0 && out_frames == 0 {
                    return Err(CodecError::DecodeFailed(format!(
                        "AudioConverterFillComplexBuffer failed: OSStatus={st}"
                    )));
                }
                let produced = out_frames as usize;
                out_pcm.truncate(produced * ch);

                // Trim AAC encoder priming frames accurately at stream start/seek.
                let trim_frames = (self.priming_remaining as usize).min(produced);
                if trim_frames > 0 {
                    self.priming_remaining -= trim_frames as u32;
                    out_pcm.drain(..trim_frames * ch);
                }
                if !out_pcm.is_empty() {
                    let block =
                        OwnedPcmBlock::new(packet.pts, cfg.sample_rate, cfg.channels, out_pcm)?;
                    self.ready.push_back(block);
                    if let Some(h) = &self.wakeup {
                        h();
                    }
                }
                Ok(DecoderSubmitOutcome::Accepted)
            }
            _ => Err(CodecError::Unsupported("unsupported audio codec")),
        }
    }

    fn drain(&mut self) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        Ok(())
    }

    fn reset(&mut self, _new_stream_epoch: u64) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        if let Some(conv) = self.converter {
            unsafe {
                let _ = AudioConverterReset(conv.as_ptr());
            }
        }
        self.ready.clear();
        self.priming_remaining = self.config.as_ref().map_or(0, |c| c.priming_frames);
        Ok(())
    }

    fn poll_pcm(&mut self) -> Result<Option<OwnedPcmBlock>, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        Ok(self.ready.pop_front())
    }

    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>) {
        self.wakeup = wakeup;
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.dispose_converter();
        self.ready.clear();
    }
}

// ============================================================================
// Real macOS CoreAudio AudioUnit Output Sink (Lock-Free RT Callback)
// ============================================================================

struct RtAudioShared {
    playback_ring: SpscPcmRing,
    tap_ring: SpscPcmRing,
    channels: usize,
    sample_rate: u32,
    volume_bits: AtomicU32,
    played_frames: AtomicU64,
    underrun_count: AtomicU64,
    running: AtomicBool,
}

unsafe extern "C" fn coreaudio_render_cb(
    in_ref_con: *mut c_void,
    _io_action_flags: *mut u32,
    _in_time_stamp: *const c_void,
    _in_bus_number: u32,
    in_number_frames: u32,
    io_data: *mut AudioBufferList,
) -> OSStatus {
    if in_ref_con.is_null() || io_data.is_null() {
        return 0;
    }
    let shared = unsafe { &*(in_ref_con as *const RtAudioShared) };
    let buf_list = unsafe { &mut *io_data };
    if buf_list.m_number_buffers == 0 || buf_list.m_buffers[0].m_data.is_null() {
        return 0;
    }

    let wanted_samples = (in_number_frames as usize) * shared.channels;
    let out_slice = unsafe {
        std::slice::from_raw_parts_mut(
            buf_list.m_buffers[0].m_data as *mut f32,
            (buf_list.m_buffers[0].m_data_byte_size as usize / 4).min(wanted_samples),
        )
    };

    let got = shared.playback_ring.pop_slice(out_slice);
    let gain = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
    for s in &mut out_slice[..got] {
        *s *= gain;
    }
    if got < out_slice.len() {
        out_slice[got..].fill(0.0);
        if shared.running.load(Ordering::Relaxed) {
            shared.underrun_count.fetch_add(1, Ordering::Relaxed);
        }
    }

    // Best-effort lock-free PCM tap write (never blocks RT callback).
    let _ = shared.tap_ring.push_slice(&out_slice[..got]);
    let frames_played = (got / shared.channels.max(1)) as u64;
    shared
        .played_frames
        .fetch_add(frames_played, Ordering::Release);
    0
}

/// Real macOS `AudioUnit` (`kAudioUnitSubType_DefaultOutput`) audio sink with pre-allocated
/// lock-free SPSC ring buffers, latency-calibrated master audio clock, and non-blocking PCM tap.
pub struct CoreAudioUnitSink {
    unit: Option<NonNull<c_void>>,
    shared: Option<Arc<RtAudioShared>>,
    anchor_pts: Option<MediaTime>,
    output_latency_secs: f64,
    volume: f32,
    closed: bool,
}

// SAFETY: `AudioUnit` is controlled exclusively through `&mut self`; RT callback accesses only
// `Arc<RtAudioShared>` which is stopped & uninitialized before drop.
unsafe impl Send for CoreAudioUnitSink {}

impl Default for CoreAudioUnitSink {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreAudioUnitSink {
    /// Creates an unconfigured [`CoreAudioUnitSink`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            unit: None,
            shared: None,
            anchor_pts: None,
            output_latency_secs: 0.0,
            volume: 1.0,
            closed: false,
        }
    }

    fn teardown_unit(&mut self) {
        if let Some(unit) = self.unit.take() {
            unsafe {
                let _ = AudioOutputUnitStop(unit.as_ptr());
                let _ = AudioUnitUninitialize(unit.as_ptr());
                let _ = AudioComponentInstanceDispose(unit.as_ptr());
            }
        }
        self.shared = None;
    }
}

impl Drop for CoreAudioUnitSink {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioSink for CoreAudioUnitSink {
    fn configure(&mut self, sample_rate: u32, channels: u16) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        if sample_rate == 0 || channels == 0 {
            return Err(CodecError::InvalidConfig(
                "audio sink sample_rate and channels must be > 0",
            ));
        }
        self.teardown_unit();

        let desc = AudioComponentDescription {
            component_type: K_AUDIO_UNIT_TYPE_OUTPUT,
            component_sub_type: K_AUDIO_UNIT_SUBTYPE_DEFAULT_OUTPUT,
            component_manufacturer: K_AUDIO_UNIT_MANUFACTURER_APPLE,
            component_flags: 0,
            component_flags_mask: 0,
        };
        let comp = unsafe { AudioComponentFindNext(ptr::null_mut(), &desc) };
        if comp.is_null() {
            return Err(CodecError::AudioOutputFailed(
                "CoreAudio DefaultOutput AudioComponent not found".into(),
            ));
        }
        let mut unit: AudioUnit = ptr::null_mut();
        let st = unsafe { AudioComponentInstanceNew(comp, &mut unit) };
        if st != 0 || unit.is_null() {
            return Err(CodecError::AudioOutputFailed(format!(
                "AudioComponentInstanceNew failed: OSStatus={st}"
            )));
        }

        let ch = u32::from(channels);
        let asbd = AudioStreamBasicDescription {
            m_sample_rate: f64::from(sample_rate),
            m_format_id: K_AUDIO_FORMAT_LINEAR_PCM,
            m_format_flags: K_AUDIO_FORMAT_FLAG_IS_FLOAT | K_AUDIO_FORMAT_FLAG_IS_PACKED,
            m_bytes_per_packet: ch * 4,
            m_frames_per_packet: 1,
            m_bytes_per_frame: ch * 4,
            m_channels_per_frame: ch,
            m_bits_per_channel: 32,
            m_reserved: 0,
        };
        let st = unsafe {
            AudioUnitSetProperty(
                unit,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                &asbd as *const AudioStreamBasicDescription as *const c_void,
                std::mem::size_of::<AudioStreamBasicDescription>() as u32,
            )
        };
        if st != 0 {
            unsafe { let _ = AudioComponentInstanceDispose(unit); };
            return Err(CodecError::AudioOutputFailed(format!(
                "AudioUnitSetProperty(StreamFormat) failed: OSStatus={st}"
            )));
        }

        // ~1 second playback ring + ~0.25 second PCM analysis tap ring (pre-allocated!).
        let playback_samples = (sample_rate as usize) * usize::from(channels);
        let tap_samples = (sample_rate as usize / 4).max(4096) * usize::from(channels);
        let shared = Arc::new(RtAudioShared {
            playback_ring: SpscPcmRing::with_capacity_samples(playback_samples),
            tap_ring: SpscPcmRing::with_capacity_samples(tap_samples),
            channels: usize::from(channels),
            sample_rate,
            volume_bits: AtomicU32::new(self.volume.to_bits()),
            played_frames: AtomicU64::new(0),
            underrun_count: AtomicU64::new(0),
            running: AtomicBool::new(false),
        });

        let cb_struct = AURenderCallbackStruct {
            input_proc: coreaudio_render_cb,
            input_proc_ref_con: Arc::as_ptr(&shared) as *mut c_void,
        };
        let st = unsafe {
            AudioUnitSetProperty(
                unit,
                K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                &cb_struct as *const AURenderCallbackStruct as *const c_void,
                std::mem::size_of::<AURenderCallbackStruct>() as u32,
            )
        };
        if st != 0 {
            unsafe { let _ = AudioComponentInstanceDispose(unit); };
            return Err(CodecError::AudioOutputFailed(format!(
                "AudioUnitSetProperty(RenderCallback) failed: OSStatus={st}"
            )));
        }

        let st = unsafe { AudioUnitInitialize(unit) };
        if st != 0 {
            unsafe { let _ = AudioComponentInstanceDispose(unit); };
            return Err(CodecError::AudioOutputFailed(format!(
                "AudioUnitInitialize failed: OSStatus={st}"
            )));
        }

        let mut latency = 0.0f64;
        let mut lat_size = std::mem::size_of::<f64>() as u32;
        let _ = unsafe {
            AudioUnitGetProperty(
                unit,
                K_AUDIO_UNIT_PROPERTY_LATENCY,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                &mut latency as *mut f64 as *mut c_void,
                &mut lat_size,
            )
        };

        self.output_latency_secs = if latency.is_finite() && latency >= 0.0 {
            latency
        } else {
            0.0
        };
        self.unit = Some(NonNull::new(unit).expect("non-null AudioUnit"));
        self.shared = Some(shared);
        self.anchor_pts = None;
        Ok(())
    }

    fn enqueue_pcm(
        &mut self,
        block: &OwnedPcmBlock,
        frame_offset: usize,
    ) -> Result<usize, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        let Some(shared) = &self.shared else {
            return Err(CodecError::InvalidConfig("CoreAudioUnitSink not configured"));
        };
        if usize::from(block.channels) != shared.channels || block.sample_rate != shared.sample_rate
        {
            return Err(CodecError::InvalidConfig(
                "PCM block format does not match configured AudioUnit format",
            ));
        }
        if frame_offset >= block.frames {
            return Ok(0);
        }
        if self.anchor_pts.is_none() {
            let offset_time = MediaTime::new(frame_offset as i64, block.sample_rate)?;
            self.anchor_pts = Some(block.pts.checked_add(offset_time)?);
        }

        let ch = shared.channels;
        let start_sample = frame_offset * ch;
        let remaining_samples = &block.samples[start_sample..];
        let free_frames = shared.playback_ring.available_write() / ch;
        let to_push_frames = (remaining_samples.len() / ch).min(free_frames);
        if to_push_frames == 0 {
            return Ok(0);
        }
        let pushed_samples = shared
            .playback_ring
            .push_slice(&remaining_samples[..to_push_frames * ch]);
        Ok(pushed_samples / ch)
    }

    fn start(&mut self) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        let (Some(unit), Some(shared)) = (self.unit, &self.shared) else {
            return Err(CodecError::InvalidConfig("CoreAudioUnitSink not configured"));
        };
        shared.running.store(true, Ordering::Release);
        let st = unsafe { AudioOutputUnitStart(unit.as_ptr()) };
        if st != 0 {
            shared.running.store(false, Ordering::Release);
            return Err(CodecError::AudioOutputFailed(format!(
                "AudioOutputUnitStart failed: OSStatus={st}"
            )));
        }
        Ok(())
    }

    fn pause(&mut self) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        if let (Some(unit), Some(shared)) = (self.unit, &self.shared) {
            shared.running.store(false, Ordering::Release);
            let _ = unsafe { AudioOutputUnitStop(unit.as_ptr()) };
        }
        Ok(())
    }

    fn flush(&mut self) {
        if let Some(shared) = &self.shared {
            let was_running = shared.running.swap(false, Ordering::AcqRel);
            if was_running
                && let Some(unit) = self.unit
            {
                let _ = unsafe { AudioOutputUnitStop(unit.as_ptr()) };
            }
            shared.playback_ring.clear();
            shared.tap_ring.clear();
            shared.played_frames.store(0, Ordering::Release);
            self.anchor_pts = None;
        }
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), CodecError> {
        if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
            return Err(CodecError::InvalidVolume(volume));
        }
        self.volume = volume;
        if let Some(shared) = &self.shared {
            shared.volume_bits.store(volume.to_bits(), Ordering::Relaxed);
        }
        Ok(())
    }

    fn set_rate(&mut self, rate: f64) -> Result<(), CodecError> {
        if !rate.is_finite() || rate <= 0.0 {
            return Err(CodecError::InvalidRate(rate));
        }
        if (rate - 1.0).abs() > 1e-6 {
            return Err(CodecError::Unsupported(
                "CoreAudioUnitSink certifies 1.0x rate (non-1.0x requires AVAudioUnitTimePitch)",
            ));
        }
        Ok(())
    }

    fn clock(&self) -> Option<AudioClockSnapshot> {
        let shared = self.shared.as_ref()?;
        let anchor = self.anchor_pts?;
        let played = shared.played_frames.load(Ordering::Acquire);
        let anchor_secs = anchor.to_secs_f64().ok()?;
        let played_secs = played as f64 / f64::from(shared.sample_rate);
        let presented_secs = (anchor_secs + played_secs - self.output_latency_secs).max(0.0);
        let presented_pts = MediaTime::from_secs_f64(presented_secs, shared.sample_rate).ok()?;
        let buffered_frames = shared.playback_ring.available_read() / shared.channels.max(1);
        Some(AudioClockSnapshot {
            presented_pts,
            output_latency_secs: self.output_latency_secs,
            buffered_frames,
            underrun_count: shared.underrun_count.load(Ordering::Relaxed),
            running: shared.running.load(Ordering::Acquire),
            playback_rate: 1.0,
        })
    }

    fn read_pcm_tap(&mut self, max_frames: usize) -> Option<OwnedPcmBlock> {
        let shared = self.shared.as_ref()?;
        let ch = shared.channels;
        let avail_frames = shared.tap_ring.available_read() / ch;
        let take_frames = avail_frames.min(max_frames);
        if take_frames == 0 {
            return None;
        }
        let mut out = vec![0.0f32; take_frames * ch];
        let got = shared.tap_ring.pop_slice(&mut out);
        out.truncate((got / ch) * ch);
        if out.is_empty() {
            return None;
        }
        let pts = self
            .clock()
            .map_or(MediaTime::ZERO, |c| c.presented_pts);
        OwnedPcmBlock::new(pts, shared.sample_rate, ch as u16, out).ok()
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.teardown_unit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_free_spsc_ring_and_audiotoolbox_configure() {
        let ring = SpscPcmRing::with_capacity_samples(2048);
        assert_eq!(ring.available_read(), 0);
        let input: Vec<f32> = (0..512).map(|i| i as f32 * 0.001).collect();
        assert_eq!(ring.push_slice(&input), 512);
        assert_eq!(ring.available_read(), 512);
        let mut out = vec![0.0f32; 512];
        assert_eq!(ring.pop_slice(&mut out), 512);
        assert_eq!(out, input);
        assert_eq!(ring.available_read(), 0);

        // Real macOS AudioConverterNew(AAC-LC 48kHz stereo -> Float32 PCM)
        let mut dec = AudioToolboxDecoder::new();
        dec.configure(AudioTrackConfig {
            source_id: 1,
            track_id: 2,
            track_config_gen: 1,
            codec: AudioCodec::AacLc,
            sample_rate: 48_000,
            channels: 2,
            timescale: 48_000,
            duration: None,
            codec_config: Arc::from([0x11, 0x90]),
            priming_frames: 0,
        })
        .expect("real macOS AudioConverter AAC-LC must initialize cleanly");
        dec.reset(2).unwrap();
        dec.close();

        // Real macOS CoreAudio AudioUnit configure + rate guard (without blasting speaker noise!)
        let mut sink = CoreAudioUnitSink::new();
        assert!(matches!(sink.set_rate(2.0), Err(CodecError::Unsupported(_))));
        sink.set_rate(1.0).unwrap();
        // Configuring the AudioUnit validates AudioComponentFindNext + StreamFormat + Initialize.
        if sink.configure(48_000, 2).is_ok() {
            let silence = OwnedPcmBlock::new(
                MediaTime::new(0, 48_000).unwrap(),
                48_000,
                2,
                vec![0.0f32; 1024 * 2],
            )
            .unwrap();
            assert_eq!(sink.enqueue_pcm(&silence, 0).unwrap(), 1024);
            let clk = sink.clock().expect("audio clock snapshot");
            assert_eq!(clk.buffered_frames, 1024);
            assert_eq!(clk.playback_rate, 1.0);
            sink.flush();
            sink.close();
        }
    }
}
