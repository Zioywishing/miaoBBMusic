//! Real macOS `VideoToolbox` packet-level hardware video decoder (`VTDecompressionSession`)
//! implementing [`lim_codecs::VideoDecoder`].
//!
//! Strictly isolated from legacy [`crate::AvPlayerVideoDecoder`]:
//! - Parses `avcC` (H.264 SPS/PPS) or `hvcC` (HEVC VPS/SPS/PPS) into a real
//!   `CMVideoFormatDescriptionRef`.
//! - Creates a real `VTDecompressionSession` outputting `kCVPixelFormatType_32BGRA` +
//!   `kCVPixelBufferMetalCompatibilityKey = true` + IOSurface-backed [`OwnedCvPixelBuffer`]s.
//! - Reorders B-frames cleanly in presentation timestamp (`pts`) order inside a bounded queue,
//!   separates `drain()` (`VTDecompressionSessionWaitForAsynchronousFrames`) from
//!   `reset(new_stream_epoch)` (immediate discard + epoch fence), and notifies [`CodecWakeupHook`]
//!   without ever calling into `UiEngine` or any script VM from VideoToolbox's decode thread.

#![cfg(target_os = "macos")]

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use lim_codecs::{
    CodecError, CodecWakeupHook, DecoderSubmitOutcome, EncodedPacket, FrameInfo, MediaTime,
    VideoCodec, VideoColorInfo, VideoDecoder, VideoTrackConfig,
};
use objc2::rc::Retained;
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSString};

use crate::native_apple::{
    CMTime, K_CV_PIXEL_FORMAT_TYPE_32BGRA, OwnedCvPixelBuffer,
};

type OSStatus = i32;
type CFAllocatorRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CMFormatDescriptionRef = *mut c_void;
type CMBlockBufferRef = *mut c_void;
type CMSampleBufferRef = *mut c_void;
type VTDecompressionSessionRef = *mut c_void;
type CVImageBufferRef = *mut c_void;

const K_VT_DECODE_FRAME_ENABLE_ASYNC: u32 = 1 << 0;
const K_CM_BLOCK_BUFFER_ALWAYS_COPY_DATA_FLAG: u32 = 1 << 3;
const MAX_QUEUED_DECODED_FRAMES: usize = 16;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CMSampleTimingInfo {
    duration: CMTime,
    presentation_time_stamp: CMTime,
    decode_time_stamp: CMTime,
}

#[repr(C)]
struct VTDecompressionOutputCallbackRecord {
    decompression_output_callback: unsafe extern "C" fn(
        decompression_output_ref_con: *mut c_void,
        source_frame_ref_con: *mut c_void,
        status: OSStatus,
        info_flags: u32,
        image_buffer: CVImageBufferRef,
        presentation_time_stamp: CMTime,
        presentation_duration: CMTime,
    ),
    decompression_output_ref_con: *mut c_void,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: CFStringRef;
    static kCVPixelBufferMetalCompatibilityKey: CFStringRef;
    static kCVPixelBufferIOSurfacePropertiesKey: CFStringRef;
    fn CVPixelBufferRetain(buf: CVImageBufferRef) -> CVImageBufferRef;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: CFAllocatorRef,
        parameter_set_count: usize,
        parameter_set_pointers: *const *const u8,
        parameter_set_sizes: *const usize,
        nal_unit_header_length: i32,
        format_description_out: *mut CMFormatDescriptionRef,
    ) -> OSStatus;

    fn CMVideoFormatDescriptionCreateFromHEVCParameterSets(
        allocator: CFAllocatorRef,
        parameter_set_count: usize,
        parameter_set_pointers: *const *const u8,
        parameter_set_sizes: *const usize,
        nal_unit_header_length: i32,
        extensions: CFDictionaryRef,
        format_description_out: *mut CMFormatDescriptionRef,
    ) -> OSStatus;

    fn CMBlockBufferCreateWithMemoryBlock(
        structure_allocator: CFAllocatorRef,
        memory_block: *mut c_void,
        block_length: usize,
        block_allocator: CFAllocatorRef,
        custom_block_source: *const c_void,
        offset_to_data: usize,
        data_length: usize,
        flags: u32,
        block_buffer_out: *mut CMBlockBufferRef,
    ) -> OSStatus;

    fn CMBlockBufferReplaceDataBytes(
        source_bytes: *const c_void,
        destination_buffer: CMBlockBufferRef,
        offset_into_destination: usize,
        data_length: usize,
    ) -> OSStatus;

    fn CMSampleBufferCreateReady(
        allocator: CFAllocatorRef,
        data_buffer: CMBlockBufferRef,
        format_description: CMFormatDescriptionRef,
        num_samples: isize,
        num_sample_timing_entries: isize,
        sample_timing_array: *const CMSampleTimingInfo,
        num_sample_size_entries: isize,
        sample_size_array: *const usize,
        sample_buffer_out: *mut CMSampleBufferRef,
    ) -> OSStatus;
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTDecompressionSessionCreate(
        allocator: CFAllocatorRef,
        video_format_description: CMFormatDescriptionRef,
        video_decoder_specification: CFDictionaryRef,
        destination_image_buffer_attributes: CFDictionaryRef,
        output_callback: *const VTDecompressionOutputCallbackRecord,
        decompression_session_out: *mut VTDecompressionSessionRef,
    ) -> OSStatus;

    fn VTDecompressionSessionDecodeFrame(
        session: VTDecompressionSessionRef,
        sample_buffer: CMSampleBufferRef,
        decode_flags: u32,
        source_frame_ref_con: *mut c_void,
        info_flags_out: *mut u32,
    ) -> OSStatus;

    fn VTDecompressionSessionWaitForAsynchronousFrames(
        session: VTDecompressionSessionRef,
    ) -> OSStatus;

    fn VTDecompressionSessionFinishDelayedFrames(session: VTDecompressionSessionRef) -> OSStatus;

    fn VTDecompressionSessionInvalidate(session: VTDecompressionSessionRef);
}

/// Hardware-decoded VideoToolbox frame pairing [`FrameInfo`] with a Metal-compatible
/// [`OwnedCvPixelBuffer`] ready for `MetalExternalTextureImporter::import_cv_pixel_buffer`.
#[derive(Clone)]
pub struct VtDecodedFrame {
    /// Epoch, serial, presentation timestamp, dimensions, and colorimetry.
    pub info: FrameInfo,
    /// IOSurface-backed, Metal-compatible `kCVPixelFormatType_32BGRA` pixel buffer.
    pub pixel_buffer: OwnedCvPixelBuffer,
}

struct VtCallbackShared {
    active_epoch: AtomicU64,
    next_serial: AtomicU64,
    /// Presentation-order reorder queue keyed by `(pts_us, serial)` for accurate B-frame output.
    ready: Mutex<BTreeMap<(i64, u64), VtDecodedFrame>>,
    last_error: Mutex<Option<String>>,
    wakeup: Mutex<Option<CodecWakeupHook>>,
    color: Mutex<VideoColorInfo>,
    display_size: Mutex<[u32; 2]>,
}

struct FrameToken {
    stream_epoch: u64,
    pts: MediaTime,
    duration: Option<MediaTime>,
}

unsafe extern "C" fn vt_output_callback(
    decompression_output_ref_con: *mut c_void,
    source_frame_ref_con: *mut c_void,
    status: OSStatus,
    _info_flags: u32,
    image_buffer: CVImageBufferRef,
    presentation_time_stamp: CMTime,
    presentation_duration: CMTime,
) {
    if decompression_output_ref_con.is_null() {
        if !source_frame_ref_con.is_null() {
            let _ = unsafe { Box::from_raw(source_frame_ref_con as *mut FrameToken) };
        }
        return;
    }

    // SAFETY: `decompression_output_ref_con` is a raw pointer into the `Arc<VtCallbackShared>`
    // kept alive by `VtVideoDecoder` until after `VTDecompressionSessionInvalidate`.
    let shared = unsafe { &*(decompression_output_ref_con as *const VtCallbackShared) };
    let token = if !source_frame_ref_con.is_null() {
        Some(unsafe { Box::from_raw(source_frame_ref_con as *mut FrameToken) })
    } else {
        None
    };

    let current_epoch = shared.active_epoch.load(Ordering::Acquire);
    let frame_epoch = token.as_ref().map_or(current_epoch, |t| t.stream_epoch);
    if frame_epoch != current_epoch {
        return;
    }

    if status != 0 || image_buffer.is_null() {
        if status != 0
            && let Ok(mut err) = shared.last_error.lock()
        {
            *err = Some(format!("VideoToolbox decode callback OSStatus={status}"));
        }
        return;
    }

    let retained = unsafe { CVPixelBufferRetain(image_buffer) };
    let Some(pixel_buffer) = (unsafe { OwnedCvPixelBuffer::from_owned_raw(retained) }) else {
        return;
    };

    let pts = presentation_time_stamp
        .to_media_time()
        .or_else(|| token.as_ref().map(|t| t.pts))
        .unwrap_or(MediaTime::ZERO);
    let duration = presentation_duration
        .to_media_time()
        .or_else(|| token.as_ref().and_then(|t| t.duration));
    let coded_size = [pixel_buffer.width() as u32, pixel_buffer.height() as u32];
    let display_size = shared
        .display_size
        .lock()
        .map(|g| if g[0] > 0 && g[1] > 0 { *g } else { coded_size })
        .unwrap_or(coded_size);
    let color = shared
        .color
        .lock()
        .map(|g| *g)
        .unwrap_or_else(|_| VideoColorInfo::bt709_limited());

    let serial = shared.next_serial.fetch_add(1, Ordering::Relaxed);
    let pts_us = pts.to_micros().unwrap_or(0);
    let frame = VtDecodedFrame {
        info: FrameInfo {
            stream_epoch: frame_epoch,
            serial,
            pts,
            duration,
            coded_size,
            display_size,
            color,
        },
        pixel_buffer,
    };

    let hook = {
        let mut ready = shared.ready.lock().unwrap_or_else(|p| p.into_inner());
        if ready.len() < MAX_QUEUED_DECODED_FRAMES {
            ready.insert((pts_us, serial), frame);
        }
        shared
            .wakeup
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    };
    if let Some(h) = hook {
        h();
    }
}

/// Real macOS `VideoToolbox` hardware video decoder (`VTDecompressionSession`).
pub struct VtVideoDecoder {
    session: Option<NonNull<c_void>>,
    format_desc: Option<NonNull<c_void>>,
    shared: Arc<VtCallbackShared>,
    max_in_flight: usize,
    closed: bool,
}

// SAFETY: `VTDecompressionSessionRef` and `CMFormatDescriptionRef` are thread-safe CF objects
// serialized through `&mut self` on the decoder owner thread.
unsafe impl Send for VtVideoDecoder {}

impl Default for VtVideoDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl VtVideoDecoder {
    /// Creates an unconfigured [`VtVideoDecoder`]. Call [`VideoDecoder::configure`] with an H.264
    /// (`avcC`) or HEVC (`hvcC`) [`VideoTrackConfig`] before submitting packets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            session: None,
            format_desc: None,
            shared: Arc::new(VtCallbackShared {
                active_epoch: AtomicU64::new(1),
                next_serial: AtomicU64::new(1),
                ready: Mutex::new(BTreeMap::new()),
                last_error: Mutex::new(None),
                wakeup: Mutex::new(None),
                color: Mutex::new(VideoColorInfo::bt709_limited()),
                display_size: Mutex::new([0, 0]),
            }),
            max_in_flight: MAX_QUEUED_DECODED_FRAMES,
            closed: false,
        }
    }

    fn teardown_session(&mut self) {
        if let Some(sess) = self.session.take() {
            unsafe {
                let _ = VTDecompressionSessionWaitForAsynchronousFrames(sess.as_ptr());
                VTDecompressionSessionInvalidate(sess.as_ptr());
                CFRelease(sess.as_ptr() as CFTypeRef);
            }
        }
        if let Some(fmt) = self.format_desc.take() {
            unsafe {
                CFRelease(fmt.as_ptr() as CFTypeRef);
            }
        }
    }
}

impl Drop for VtVideoDecoder {
    fn drop(&mut self) {
        self.close();
    }
}

impl VideoDecoder for VtVideoDecoder {
    type Frame = VtDecodedFrame;

    fn configure(&mut self, config: VideoTrackConfig) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        self.teardown_session();

        let format_desc = match config.codec {
            VideoCodec::H264 => create_h264_format_desc(&config.codec_config)?,
            VideoCodec::Hevc => create_hevc_format_desc(&config.codec_config)?,
            VideoCodec::Av1 | VideoCodec::Vp9 => {
                return Err(CodecError::Unsupported(
                    "VideoToolbox packet decoder currently certifies H.264 and HEVC",
                ));
            }
        };

        let dest_attrs = build_vt_dest_bgra_attributes();
        let cb_record = VTDecompressionOutputCallbackRecord {
            decompression_output_callback: vt_output_callback,
            decompression_output_ref_con: Arc::as_ptr(&self.shared) as *mut c_void,
        };

        let mut session: VTDecompressionSessionRef = ptr::null_mut();
        let status = unsafe {
            VTDecompressionSessionCreate(
                ptr::null(),
                format_desc.as_ptr(),
                ptr::null(),
                Retained::as_ptr(&dest_attrs) as CFDictionaryRef,
                &cb_record,
                &mut session,
            )
        };
        if status != 0 || session.is_null() {
            unsafe { CFRelease(format_desc.as_ptr() as CFTypeRef) };
            return Err(CodecError::DecodeFailed(format!(
                "VTDecompressionSessionCreate failed with OSStatus={status}"
            )));
        }

        *self.shared.color.lock().unwrap_or_else(|p| p.into_inner()) = config.color;
        *self
            .shared
            .display_size
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = config.display_size;
        *self
            .shared
            .last_error
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = None;

        self.format_desc = Some(format_desc);
        self.session = Some(NonNull::new(session).expect("non-null VTDecompressionSessionRef"));
        Ok(())
    }

    fn submit_packet(&mut self, packet: EncodedPacket) -> Result<DecoderSubmitOutcome, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        let (Some(session), Some(fmt)) = (self.session, self.format_desc) else {
            return Err(CodecError::InvalidConfig(
                "VtVideoDecoder must be configured before submitting packets",
            ));
        };

        let queued = self
            .shared
            .ready
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len();
        if queued >= self.max_in_flight {
            return Ok(DecoderSubmitOutcome::Backpressure);
        }

        if packet.data.is_empty() {
            return Ok(DecoderSubmitOutcome::Accepted);
        }

        let mut block_buf: CMBlockBufferRef = ptr::null_mut();
        let status = unsafe {
            CMBlockBufferCreateWithMemoryBlock(
                ptr::null(),
                ptr::null_mut(),
                packet.data.len(),
                ptr::null(),
                ptr::null(),
                0,
                packet.data.len(),
                K_CM_BLOCK_BUFFER_ALWAYS_COPY_DATA_FLAG,
                &mut block_buf,
            )
        };
        if status != 0 || block_buf.is_null() {
            return Err(CodecError::DecodeFailed(format!(
                "CMBlockBufferCreateWithMemoryBlock failed: OSStatus={status}"
            )));
        }
        let rep_status = unsafe {
            CMBlockBufferReplaceDataBytes(
                packet.data.as_ptr() as *const c_void,
                block_buf,
                0,
                packet.data.len(),
            )
        };
        if rep_status != 0 {
            unsafe { CFRelease(block_buf as CFTypeRef) };
            return Err(CodecError::DecodeFailed(format!(
                "CMBlockBufferReplaceDataBytes failed: OSStatus={rep_status}"
            )));
        }

        let timing = CMSampleTimingInfo {
            duration: packet
                .duration
                .and_then(|d| CMTime::from_media_time(d).ok())
                .unwrap_or(CMTime::ZERO),
            presentation_time_stamp: CMTime::from_media_time(packet.pts)?,
            decode_time_stamp: CMTime::from_media_time(packet.dts)?,
        };
        let sample_size = packet.data.len();
        let mut sample_buf: CMSampleBufferRef = ptr::null_mut();
        let sb_status = unsafe {
            CMSampleBufferCreateReady(
                ptr::null(),
                block_buf,
                fmt.as_ptr(),
                1,
                1,
                &timing,
                1,
                &sample_size,
                &mut sample_buf,
            )
        };
        unsafe { CFRelease(block_buf as CFTypeRef) };
        if sb_status != 0 || sample_buf.is_null() {
            return Err(CodecError::DecodeFailed(format!(
                "CMSampleBufferCreateReady failed: OSStatus={sb_status}"
            )));
        }

        let token = Box::into_raw(Box::new(FrameToken {
            stream_epoch: self.shared.active_epoch.load(Ordering::Acquire),
            pts: packet.pts,
            duration: packet.duration,
        }));
        let mut info_flags = 0u32;
        let dec_status = unsafe {
            VTDecompressionSessionDecodeFrame(
                session.as_ptr(),
                sample_buf,
                K_VT_DECODE_FRAME_ENABLE_ASYNC,
                token as *mut c_void,
                &mut info_flags,
            )
        };
        unsafe { CFRelease(sample_buf as CFTypeRef) };
        if dec_status != 0 {
            // VideoToolbox does not invoke the output callback when DecodeFrame returns error.
            let _ = unsafe { Box::from_raw(token) };
            return Err(CodecError::DecodeFailed(format!(
                "VTDecompressionSessionDecodeFrame failed: OSStatus={dec_status}"
            )));
        }

        Ok(DecoderSubmitOutcome::Accepted)
    }

    fn drain(&mut self) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        if let Some(session) = self.session {
            let st = unsafe { VTDecompressionSessionWaitForAsynchronousFrames(session.as_ptr()) };
            if st != 0 {
                return Err(CodecError::DecodeFailed(format!(
                    "VTDecompressionSessionWaitForAsynchronousFrames failed: OSStatus={st}"
                )));
            }
        }
        Ok(())
    }

    fn reset(&mut self, new_stream_epoch: u64) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        self.shared.active_epoch.store(new_stream_epoch, Ordering::Release);
        if let Some(session) = self.session {
            unsafe {
                let _ = VTDecompressionSessionFinishDelayedFrames(session.as_ptr());
                let _ = VTDecompressionSessionWaitForAsynchronousFrames(session.as_ptr());
            }
        }
        self.shared
            .ready
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        *self
            .shared
            .last_error
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }

    fn poll_frame(&mut self) -> Result<Option<Self::Frame>, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        if let Some(err) = self
            .shared
            .last_error
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            return Err(CodecError::DecodeFailed(err));
        }
        let mut ready = self.shared.ready.lock().unwrap_or_else(|p| p.into_inner());
        let first_key = ready.keys().next().copied();
        Ok(first_key.and_then(|k| ready.remove(&k)))
    }

    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>) {
        *self
            .shared
            .wakeup
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = wakeup;
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.teardown_session();
        self.shared
            .ready
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }
}

fn build_vt_dest_bgra_attributes() -> Retained<NSDictionary<NSString, NSObject>> {
    let key_pixel_fmt: &NSString =
        unsafe { &*(kCVPixelBufferPixelFormatTypeKey as *const NSString) };
    let key_metal: &NSString =
        unsafe { &*(kCVPixelBufferMetalCompatibilityKey as *const NSString) };
    let key_iosurface: &NSString =
        unsafe { &*(kCVPixelBufferIOSurfacePropertiesKey as *const NSString) };

    let val_pixel_fmt: Retained<NSObject> =
        Retained::into_super(Retained::into_super(NSNumber::new_u32(
            K_CV_PIXEL_FORMAT_TYPE_32BGRA,
        )));
    let val_metal: Retained<NSObject> =
        Retained::into_super(Retained::into_super(NSNumber::new_bool(true)));
    let empty_dict: Retained<NSDictionary<NSString, NSObject>> =
        NSDictionary::from_vec::<NSString>(&[], Vec::new());
    let val_iosurface: Retained<NSObject> = Retained::into_super(empty_dict);

    NSDictionary::from_vec(
        &[key_pixel_fmt, key_metal, key_iosurface],
        vec![val_pixel_fmt, val_metal, val_iosurface],
    )
}

/// Parses an ISO 14496-15 `avcC` configuration record into a CoreMedia H.264 format description.
fn create_h264_format_desc(avcc: &[u8]) -> Result<NonNull<c_void>, CodecError> {
    if avcc.len() < 7 {
        return Err(CodecError::InvalidConfig("avcC record too short (< 7 bytes)"));
    }
    let nal_len_size = i32::from((avcc[4] & 0x03) + 1);
    let num_sps = (avcc[5] & 0x1f) as usize;
    let mut pos = 6usize;
    let mut ptrs: Vec<*const u8> = Vec::new();
    let mut sizes: Vec<usize> = Vec::new();

    for _ in 0..num_sps {
        if pos + 2 > avcc.len() {
            return Err(CodecError::InvalidConfig("avcC SPS length truncated"));
        }
        let len = u16::from_be_bytes([avcc[pos], avcc[pos + 1]]) as usize;
        pos += 2;
        if pos + len > avcc.len() {
            return Err(CodecError::InvalidConfig("avcC SPS payload truncated"));
        }
        ptrs.push(avcc[pos..].as_ptr());
        sizes.push(len);
        pos += len;
    }

    if pos >= avcc.len() {
        return Err(CodecError::InvalidConfig("avcC missing PPS count"));
    }
    let num_pps = avcc[pos] as usize;
    pos += 1;
    for _ in 0..num_pps {
        if pos + 2 > avcc.len() {
            return Err(CodecError::InvalidConfig("avcC PPS length truncated"));
        }
        let len = u16::from_be_bytes([avcc[pos], avcc[pos + 1]]) as usize;
        pos += 2;
        if pos + len > avcc.len() {
            return Err(CodecError::InvalidConfig("avcC PPS payload truncated"));
        }
        ptrs.push(avcc[pos..].as_ptr());
        sizes.push(len);
        pos += len;
    }

    if ptrs.is_empty() {
        return Err(CodecError::InvalidConfig("avcC contains no SPS/PPS sets"));
    }

    let mut desc: CMFormatDescriptionRef = ptr::null_mut();
    let status = unsafe {
        CMVideoFormatDescriptionCreateFromH264ParameterSets(
            ptr::null(),
            ptrs.len(),
            ptrs.as_ptr(),
            sizes.as_ptr(),
            nal_len_size,
            &mut desc,
        )
    };
    if status != 0 || desc.is_null() {
        return Err(CodecError::DecodeFailed(format!(
            "CMVideoFormatDescriptionCreateFromH264ParameterSets failed: OSStatus={status}"
        )));
    }
    Ok(NonNull::new(desc).expect("non-null CMFormatDescriptionRef"))
}

/// Parses an ISO 14496-15 `hvcC` configuration record into a CoreMedia HEVC format description.
fn create_hevc_format_desc(hvcc: &[u8]) -> Result<NonNull<c_void>, CodecError> {
    if hvcc.len() < 23 {
        return Err(CodecError::InvalidConfig("hvcC record too short (< 23 bytes)"));
    }
    let nal_len_size = i32::from((hvcc[21] & 0x03) + 1);
    let num_arrays = hvcc[22] as usize;
    let mut pos = 23usize;
    let mut ptrs: Vec<*const u8> = Vec::new();
    let mut sizes: Vec<usize> = Vec::new();

    for _ in 0..num_arrays {
        if pos + 3 > hvcc.len() {
            return Err(CodecError::InvalidConfig("hvcC array header truncated"));
        }
        let num_nalus = u16::from_be_bytes([hvcc[pos + 1], hvcc[pos + 2]]) as usize;
        pos += 3;
        for _ in 0..num_nalus {
            if pos + 2 > hvcc.len() {
                return Err(CodecError::InvalidConfig("hvcC NALU length truncated"));
            }
            let len = u16::from_be_bytes([hvcc[pos], hvcc[pos + 1]]) as usize;
            pos += 2;
            if pos + len > hvcc.len() {
                return Err(CodecError::InvalidConfig("hvcC NALU payload truncated"));
            }
            ptrs.push(hvcc[pos..].as_ptr());
            sizes.push(len);
            pos += len;
        }
    }

    if ptrs.is_empty() {
        return Err(CodecError::InvalidConfig("hvcC contains no parameter sets"));
    }

    let mut desc: CMFormatDescriptionRef = ptr::null_mut();
    let status = unsafe {
        CMVideoFormatDescriptionCreateFromHEVCParameterSets(
            ptr::null(),
            ptrs.len(),
            ptrs.as_ptr(),
            sizes.as_ptr(),
            nal_len_size,
            ptr::null(),
            &mut desc,
        )
    };
    if status != 0 || desc.is_null() {
        return Err(CodecError::DecodeFailed(format!(
            "CMVideoFormatDescriptionCreateFromHEVCParameterSets failed: OSStatus={status}"
        )));
    }
    Ok(NonNull::new(desc).expect("non-null CMFormatDescriptionRef"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_codecs::{VideoFraming, contract_tests};

    const K_CM_VIDEO_CODEC_TYPE_H264: u32 = 0x6176_6331; // 'avc1'

    #[link(name = "VideoToolbox", kind = "framework")]
    unsafe extern "C" {
        fn VTCompressionSessionCreate(
            allocator: CFAllocatorRef,
            width: i32,
            height: i32,
            codec_type: u32,
            encoder_specification: CFDictionaryRef,
            source_image_buffer_attributes: CFDictionaryRef,
            compressed_data_allocator: CFAllocatorRef,
            output_callback: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                OSStatus,
                u32,
                CMSampleBufferRef,
            ),
            output_callback_ref_con: *mut c_void,
            compression_session_out: *mut *mut c_void,
        ) -> OSStatus;

        fn VTCompressionSessionEncodeFrame(
            session: *mut c_void,
            image_buffer: CVImageBufferRef,
            presentation_time_stamp: CMTime,
            duration: CMTime,
            frame_properties: CFDictionaryRef,
            source_frame_ref_con: *mut c_void,
            info_flags_out: *mut u32,
        ) -> OSStatus;

        fn VTCompressionSessionCompleteFrames(
            session: *mut c_void,
            complete_until_pts: CMTime,
        ) -> OSStatus;

        fn VTCompressionSessionInvalidate(session: *mut c_void);
    }

    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        fn CMSampleBufferGetFormatDescription(sbuf: CMSampleBufferRef) -> CMFormatDescriptionRef;
        fn CMSampleBufferGetDataBuffer(sbuf: CMSampleBufferRef) -> CMBlockBufferRef;
        fn CMBlockBufferGetDataLength(buf: CMBlockBufferRef) -> usize;
        fn CMBlockBufferCopyDataBytes(
            buf: CMBlockBufferRef,
            offset: usize,
            len: usize,
            dest: *mut c_void,
        ) -> OSStatus;
        fn CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            desc: CMFormatDescriptionRef,
            index: usize,
            ptr_out: *mut *const u8,
            size_out: *mut usize,
            count_out: *mut usize,
            nal_len_out: *mut i32,
        ) -> OSStatus;
    }

    struct EncodedCapture {
        avcc: Option<Vec<u8>>,
        packets: Vec<(i64, Vec<u8>)>,
    }

    unsafe extern "C" fn encode_cb(
        refcon: *mut c_void,
        _src_refcon: *mut c_void,
        status: OSStatus,
        _flags: u32,
        sbuf: CMSampleBufferRef,
    ) {
        if status != 0 || sbuf.is_null() {
            return;
        }
        let cap = unsafe { &mut *(refcon as *mut EncodedCapture) };
        if cap.avcc.is_none() {
            let desc = unsafe { CMSampleBufferGetFormatDescription(sbuf) };
            let mut sps_ptr: *const u8 = ptr::null();
            let mut sps_len = 0usize;
            let mut pps_ptr: *const u8 = ptr::null();
            let mut pps_len = 0usize;
            let mut count = 0usize;
            let mut nal_len = 4i32;
            let st0 = unsafe {
                CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    desc,
                    0,
                    &mut sps_ptr,
                    &mut sps_len,
                    &mut count,
                    &mut nal_len,
                )
            };
            let st1 = unsafe {
                CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    desc,
                    1,
                    &mut pps_ptr,
                    &mut pps_len,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if st0 == 0 && st1 == 0 && sps_len >= 4 {
                let sps = unsafe { std::slice::from_raw_parts(sps_ptr, sps_len) };
                let pps = unsafe { std::slice::from_raw_parts(pps_ptr, pps_len) };
                let mut avcc = vec![
                    0x01,
                    sps[1],
                    sps[2],
                    sps[3],
                    0xfc | ((nal_len as u8).saturating_sub(1) & 0x03),
                    0xe1,
                ];
                avcc.extend_from_slice(&(sps_len as u16).to_be_bytes());
                avcc.extend_from_slice(sps);
                avcc.push(1);
                avcc.extend_from_slice(&(pps_len as u16).to_be_bytes());
                avcc.extend_from_slice(pps);
                cap.avcc = Some(avcc);
            }
        }
        let bbuf = unsafe { CMSampleBufferGetDataBuffer(sbuf) };
        if !bbuf.is_null() {
            let len = unsafe { CMBlockBufferGetDataLength(bbuf) };
            let mut bytes = vec![0u8; len];
            if unsafe { CMBlockBufferCopyDataBytes(bbuf, 0, len, bytes.as_mut_ptr() as *mut c_void) }
                == 0
            {
                let idx = cap.packets.len() as i64;
                cap.packets.push((idx * 3000, bytes));
            }
        }
    }

    #[test]
    fn videotoolbox_decodes_real_h264_bitstream_and_passes_async_lifecycle_contract() {
        // 1. Verify async decoder lifecycle contract (no synthetic frames after reset).
        let mut lifecycle = VtVideoDecoder::new();
        contract_tests::verify_async_decoder_lifecycle_contract(&mut lifecycle);

        // 2. Encode 4 real 64x64 H.264 frames using macOS VTCompressionSession!
        let mut capture = Box::new(EncodedCapture {
            avcc: None,
            packets: Vec::new(),
        });
        let mut enc_sess: *mut c_void = ptr::null_mut();
        let st = unsafe {
            VTCompressionSessionCreate(
                ptr::null(),
                64,
                64,
                K_CM_VIDEO_CODEC_TYPE_H264,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                encode_cb,
                &mut *capture as *mut EncodedCapture as *mut c_void,
                &mut enc_sess,
            )
        };
        assert_eq!(st, 0, "VTCompressionSessionCreate must succeed on macOS");
        assert!(!enc_sess.is_null());

        for i in 0..4i64 {
            let mut pb = OwnedCvPixelBuffer::new_metal_compatible_bgra(64, 64).unwrap();
            let mut bgra = vec![0u8; 64 * 64 * 4];
            for px in bgra.chunks_exact_mut(4) {
                px[0] = (40 + i * 40) as u8;
                px[1] = (200 - i * 30) as u8;
                px[2] = (30 + i * 50) as u8;
                px[3] = 255;
            }
            pb.write_bgra_pixels(&bgra).unwrap();
            let pts = CMTime::from_media_time(MediaTime::new(i * 3000, 90_000).unwrap()).unwrap();
            let dur = CMTime::from_media_time(MediaTime::new(3000, 90_000).unwrap()).unwrap();
            let est = unsafe {
                VTCompressionSessionEncodeFrame(
                    enc_sess,
                    pb.as_raw(),
                    pts,
                    dur,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            assert_eq!(est, 0, "encode frame {i}");
        }
        unsafe {
            let _ = VTCompressionSessionCompleteFrames(enc_sess, CMTime::POSITIVE_INFINITY);
            VTCompressionSessionInvalidate(enc_sess);
            CFRelease(enc_sess as CFTypeRef);
        }

        let avcc = capture.avcc.expect("VTCompressionSession produced avcC");
        assert!(capture.packets.len() >= 4, "expected 4 real H.264 packets");

        // 3. Decode ALL 4 real H.264 packets via VtVideoDecoder -> Metal-compatible CVPixelBuffers!
        let mut decoder = VtVideoDecoder::new();
        decoder
            .configure(VideoTrackConfig {
                source_id: 0,
                track_id: 1,
                track_config_gen: 1,
                codec: VideoCodec::H264,
                coded_size: [64, 64],
                display_size: [64, 64],
                timescale: 90_000,
                duration: None,
                framing: VideoFraming::LengthPrefixedAvcc { length_size: 4 },
                codec_config: Arc::from(avcc),
                color: VideoColorInfo::bt709_limited(),
                has_b_frames: false,
            })
            .expect("configure real VideoToolbox H.264 decoder");

        for (idx, (pts_ticks, payload)) in capture.packets.into_iter().enumerate() {
            let outcome = decoder
                .submit_packet(EncodedPacket {
                    source_id: 0,
                    track_id: 1,
                    stream_epoch: 1,
                    track_config_gen: 1,
                    dts: MediaTime::new(pts_ticks, 90_000).unwrap(),
                    pts: MediaTime::new(pts_ticks, 90_000).unwrap(),
                    duration: Some(MediaTime::new(3000, 90_000).unwrap()),
                    is_keyframe: idx == 0,
                    data: Arc::from(payload),
                })
                .expect("submit real H.264 packet");
            assert_eq!(outcome, DecoderSubmitOutcome::Accepted);
        }
        decoder.drain().expect("drain VideoToolbox frames");

        let mut decoded = Vec::new();
        while let Some(frame) = decoder.poll_frame().expect("poll decoded frame") {
            assert_eq!(frame.pixel_buffer.width(), 64);
            assert_eq!(frame.pixel_buffer.height(), 64);
            assert_eq!(frame.pixel_buffer.pixel_format(), K_CV_PIXEL_FORMAT_TYPE_32BGRA);
            decoded.push(frame);
        }
        assert_eq!(decoded.len(), 4, "all 4 H.264 frames must decode cleanly");
        // Verify PTS monotonic presentation ordering
        for w in decoded.windows(2) {
            assert!(w[0].info.pts.value <= w[1].info.pts.value);
        }
        decoder.close();
    }
}
