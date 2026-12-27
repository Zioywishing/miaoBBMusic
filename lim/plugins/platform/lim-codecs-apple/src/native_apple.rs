//! Native macOS `CoreVideo` / `CoreMedia` / `AVFoundation` bridge for hardware video decode.
//!
//! Provides RAII wrappers around `CVPixelBuffer`, `CVMetalTexture`, `CVMetalTextureCache`, and
//! `AVPlayer` + `AVPlayerItemVideoOutput` configured for `kCVPixelFormatType_32BGRA` +
//! `kCVPixelBufferMetalCompatibilityKey = true`.

#![cfg(target_os = "macos")]

use std::ffi::{CStr, c_void};
use std::ptr::{self, NonNull};

use lim_codecs::{MediaTime, SeekMode, CodecError};
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{msg_send, msg_send_id};
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSString, NSURL};

/// `kCVPixelFormatType_32BGRA` (`'BGRA'`).
pub const K_CV_PIXEL_FORMAT_TYPE_32BGRA: u32 = 0x4247_5241;
/// `MTLPixelFormatBGRA8Unorm` (`80`).
pub const MTL_PIXEL_FORMAT_BGRA8_UNORM: usize = 80;

const K_CV_RETURN_SUCCESS: i32 = 0;
const K_CM_TIME_FLAGS_VALID: u32 = 1;

type CVReturn = i32;
type CVPixelBufferRef = *mut c_void;
type CVMetalTextureCacheRef = *mut c_void;
type CVMetalTextureRef = *mut c_void;
type CFAllocatorRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;

/// CoreMedia `CMTime` ABI representation (`value / timescale` seconds).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CMTime {
    /// Numerator in ticks.
    pub value: i64,
    /// Denominator in ticks per second.
    pub timescale: i32,
    /// Bitflags (`1` = valid).
    pub flags: u32,
    /// Epoch counter.
    pub epoch: i64,
}

// SAFETY: `CMTime` matches Apple's C ABI struct layout `{int64_t, int32_t, uint32_t, int64_t}`.
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            i64::ENCODING,
            i32::ENCODING,
            u32::ENCODING,
            i64::ENCODING,
        ],
    );
}

// SAFETY: Pointer to `CMTime` has standard C pointer encoding.
unsafe impl RefEncode for CMTime {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

impl CMTime {
    /// Zero `CMTime` (`0 / 1`, valid).
    pub const ZERO: Self = Self {
        value: 0,
        timescale: 1,
        flags: K_CM_TIME_FLAGS_VALID,
        epoch: 0,
    };

    /// Positive infinity `CMTime` (used for keyframe-tolerant seeks).
    pub const POSITIVE_INFINITY: Self = Self {
        value: 0,
        timescale: 0,
        flags: K_CM_TIME_FLAGS_VALID | (1 << 2),
        epoch: 0,
    };

    /// Converts a validated [`MediaTime`] into a CoreMedia [`CMTime`].
    pub fn from_media_time(time: MediaTime) -> Result<Self, CodecError> {
        time.validate()?;
        let timescale = i32::try_from(time.timescale)
            .map_err(|_| CodecError::InvalidTime("timescale exceeds i32::MAX for CMTime"))?;
        Ok(Self {
            value: time.value,
            timescale,
            flags: K_CM_TIME_FLAGS_VALID,
            epoch: 0,
        })
    }

    /// Returns `true` if this `CMTime` is valid and numeric (not indefinite/infinite).
    #[inline]
    pub const fn is_numeric(self) -> bool {
        (self.flags & K_CM_TIME_FLAGS_VALID) != 0 && self.timescale > 0 && (self.flags & 0b1_1100) == 0
    }

    /// Converts a valid numeric [`CMTime`] into [`MediaTime`].
    pub fn to_media_time(self) -> Option<MediaTime> {
        if !self.is_numeric() {
            return None;
        }
        u32::try_from(self.timescale)
            .ok()
            .filter(|&ts| ts > 0)
            .map(|timescale| MediaTime {
                value: self.value,
                timescale,
            })
    }
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: CFStringRef;
    static kCVPixelBufferMetalCompatibilityKey: CFStringRef;
    static kCVPixelBufferIOSurfacePropertiesKey: CFStringRef;

    fn CVPixelBufferCreate(
        allocator: CFAllocatorRef,
        width: usize,
        height: usize,
        pixel_format_type: u32,
        pixel_buffer_attributes: CFDictionaryRef,
        pixel_buffer_out: *mut CVPixelBufferRef,
    ) -> CVReturn;
    fn CVPixelBufferRetain(texture: CVPixelBufferRef) -> CVPixelBufferRef;
    fn CVPixelBufferRelease(texture: CVPixelBufferRef);
    fn CVPixelBufferGetWidth(pixel_buffer: CVPixelBufferRef) -> usize;
    fn CVPixelBufferGetHeight(pixel_buffer: CVPixelBufferRef) -> usize;
    fn CVPixelBufferGetPixelFormatType(pixel_buffer: CVPixelBufferRef) -> u32;
    fn CVPixelBufferLockBaseAddress(pixel_buffer: CVPixelBufferRef, lock_flags: u64) -> CVReturn;
    fn CVPixelBufferUnlockBaseAddress(pixel_buffer: CVPixelBufferRef, unlock_flags: u64)
        -> CVReturn;
    fn CVPixelBufferGetBaseAddress(pixel_buffer: CVPixelBufferRef) -> *mut c_void;
    fn CVPixelBufferGetBytesPerRow(pixel_buffer: CVPixelBufferRef) -> usize;

    fn CVMetalTextureCacheCreate(
        allocator: CFAllocatorRef,
        cache_attributes: CFDictionaryRef,
        metal_device: *mut c_void,
        texture_attributes: CFDictionaryRef,
        cache_out: *mut CVMetalTextureCacheRef,
    ) -> CVReturn;
    fn CVMetalTextureCacheCreateTextureFromImage(
        allocator: CFAllocatorRef,
        texture_cache: CVMetalTextureCacheRef,
        source_image: CVPixelBufferRef,
        texture_attributes: CFDictionaryRef,
        pixel_format: usize,
        width: usize,
        height: usize,
        plane_index: usize,
        texture_out: *mut CVMetalTextureRef,
    ) -> CVReturn;
    fn CVMetalTextureCacheFlush(texture_cache: CVMetalTextureCacheRef, options: u64);
    fn CVMetalTextureGetTexture(image: CVMetalTextureRef) -> *mut c_void;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMTimeMake(value: i64, timescale: i32) -> CMTime;
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

/// Safe RAII owner of a CoreVideo `CVPixelBufferRef` (`CFRetain` / `CVPixelBufferRelease`).
pub struct OwnedCvPixelBuffer {
    raw: NonNull<c_void>,
}

// SAFETY: CoreVideo `CVPixelBufferRef` is a reference-counted CoreFoundation object safe to pass
// across threads and release from a Metal completion handler thread.
unsafe impl Send for OwnedCvPixelBuffer {}
// SAFETY: Shared references only expose immutable metadata queries and retain increments.
unsafe impl Sync for OwnedCvPixelBuffer {}

impl Clone for OwnedCvPixelBuffer {
    fn clone(&self) -> Self {
        let retained = unsafe { CVPixelBufferRetain(self.raw.as_ptr()) };
        Self {
            raw: NonNull::new(retained).expect("CVPixelBufferRetain returned null"),
        }
    }
}

impl Drop for OwnedCvPixelBuffer {
    fn drop(&mut self) {
        unsafe { CVPixelBufferRelease(self.raw.as_ptr()) };
    }
}

impl OwnedCvPixelBuffer {
    /// Takes ownership of an already-retained (`+1`) `CVPixelBufferRef`.
    ///
    /// # Safety
    /// `raw` must be a valid `+1` retained `CVPixelBufferRef` (e.g. returned by `CVPixelBufferCreate`
    /// or `-[AVPlayerItemVideoOutput copyPixelBufferForItemTime:itemTimeForDisplay:]`).
    pub unsafe fn from_owned_raw(raw: *mut c_void) -> Option<Self> {
        NonNull::new(raw).map(|raw| Self { raw })
    }

    /// Allocates a real IOSurface-backed, Metal-compatible `kCVPixelFormatType_32BGRA`
    /// `CVPixelBuffer` directly through CoreVideo.
    pub fn new_metal_compatible_bgra(width: usize, height: usize) -> Result<Self, CodecError> {
        if width == 0 || height == 0 {
            return Err(CodecError::InvalidConfig(
                "CVPixelBuffer width and height must be > 0",
            ));
        }

        let attrs = build_metal_bgra_pixel_buffer_attributes(true);
        let mut out: CVPixelBufferRef = ptr::null_mut();
        let status = unsafe {
            CVPixelBufferCreate(
                ptr::null(),
                width,
                height,
                K_CV_PIXEL_FORMAT_TYPE_32BGRA,
                Retained::as_ptr(&attrs) as CFDictionaryRef,
                &mut out,
            )
        };
        if status != K_CV_RETURN_SUCCESS || out.is_null() {
            return Err(CodecError::DecodeFailed(format!(
                "CVPixelBufferCreate failed with CVReturn={status}"
            )));
        }
        Ok(Self {
            raw: NonNull::new(out).expect("non-null CVPixelBufferRef"),
        })
    }

    /// Writes tightly packed `BGRA8888` rows into this `CVPixelBuffer` using
    /// `CVPixelBufferLockBaseAddress` / `CVPixelBufferUnlockBaseAddress`.
    pub fn write_bgra_pixels(&mut self, bgra: &[u8]) -> Result<(), CodecError> {
        let w = self.width();
        let h = self.height();
        let expected_row = w
            .checked_mul(4)
            .ok_or(CodecError::InvalidConfig("CVPixelBuffer row byte overflow"))?;
        let expected_len = expected_row
            .checked_mul(h)
            .ok_or(CodecError::InvalidConfig("CVPixelBuffer total size overflow"))?;
        if bgra.len() != expected_len {
            return Err(CodecError::InvalidConfig(
                "BGRA slice length does not match CVPixelBuffer dimensions",
            ));
        }

        let lock_status = unsafe { CVPixelBufferLockBaseAddress(self.raw.as_ptr(), 0) };
        if lock_status != K_CV_RETURN_SUCCESS {
            return Err(CodecError::DecodeFailed(format!(
                "CVPixelBufferLockBaseAddress failed with CVReturn={lock_status}"
            )));
        }

        let base = unsafe { CVPixelBufferGetBaseAddress(self.raw.as_ptr()) } as *mut u8;
        let stride = unsafe { CVPixelBufferGetBytesPerRow(self.raw.as_ptr()) };
        if base.is_null() || stride < expected_row {
            unsafe { CVPixelBufferUnlockBaseAddress(self.raw.as_ptr(), 0) };
            return Err(CodecError::DecodeFailed(
                "CVPixelBuffer base address null or stride smaller than row width".into(),
            ));
        }

        for row in 0..h {
            let src = &bgra[row * expected_row..(row + 1) * expected_row];
            unsafe {
                ptr::copy_nonoverlapping(src.as_ptr(), base.add(row * stride), expected_row);
            }
        }

        let unlock_status = unsafe { CVPixelBufferUnlockBaseAddress(self.raw.as_ptr(), 0) };
        if unlock_status != K_CV_RETURN_SUCCESS {
            return Err(CodecError::DecodeFailed(format!(
                "CVPixelBufferUnlockBaseAddress failed with CVReturn={unlock_status}"
            )));
        }
        Ok(())
    }

    /// Pixel width of the underlying `CVPixelBuffer`.
    #[inline]
    pub fn width(&self) -> usize {
        unsafe { CVPixelBufferGetWidth(self.raw.as_ptr()) }
    }

    /// Pixel height of the underlying `CVPixelBuffer`.
    #[inline]
    pub fn height(&self) -> usize {
        unsafe { CVPixelBufferGetHeight(self.raw.as_ptr()) }
    }

    /// CoreVideo FourCC pixel format (e.g. [`K_CV_PIXEL_FORMAT_TYPE_32BGRA`]).
    #[inline]
    pub fn pixel_format(&self) -> u32 {
        unsafe { CVPixelBufferGetPixelFormatType(self.raw.as_ptr()) }
    }

    /// Raw `CVPixelBufferRef` pointer.
    #[inline]
    pub fn as_raw(&self) -> *mut c_void {
        self.raw.as_ptr()
    }
}

/// Safe RAII owner of a `CVMetalTextureRef` plus a retained clone of its parent
/// [`OwnedCvPixelBuffer`], guaranteeing the pixel buffer outlives Metal GPU sampling.
pub struct OwnedCvMetalTexture {
    raw: NonNull<c_void>,
    _pixel_buffer: OwnedCvPixelBuffer,
}

// SAFETY: `CVMetalTextureRef` is a reference-counted CoreFoundation object whose lifetime may be
// safely ended on the Metal command buffer completion thread.
unsafe impl Send for OwnedCvMetalTexture {}

impl Drop for OwnedCvMetalTexture {
    fn drop(&mut self) {
        unsafe { CFRelease(self.raw.as_ptr() as CFTypeRef) };
    }
}

impl OwnedCvMetalTexture {
    /// Returns the borrowed `id<MTLTexture>` pointer owned by this `CVMetalTextureRef`.
    #[inline]
    pub fn mtl_texture_ptr(&self) -> *mut c_void {
        unsafe { CVMetalTextureGetTexture(self.raw.as_ptr()) }
    }

    /// Returns a borrowed `&metal::TextureRef` tied to the lifetime of this `OwnedCvMetalTexture`.
    #[cfg(feature = "metal")]
    pub fn mtl_texture_ref(&self) -> Result<&metal::TextureRef, CodecError> {
        use metal::foreign_types::ForeignTypeRef;
        let ptr = self.mtl_texture_ptr();
        if ptr.is_null() {
            return Err(CodecError::DecodeFailed(
                "CVMetalTextureGetTexture returned null".into(),
            ));
        }
        // SAFETY: `CVMetalTextureGetTexture` returns a valid `id<MTLTexture>` alive for `&self`.
        Ok(unsafe { metal::TextureRef::from_ptr(ptr as *mut metal::MTLTexture) })
    }
}

/// Safe wrapper around Apple's `CVMetalTextureCacheRef` mapping `CVPixelBuffer` frames to
/// `MTLTexture` handles without CPU pixel readback.
pub struct CvMetalTextureCacheBridge {
    raw: NonNull<c_void>,
}

// SAFETY: `CVMetalTextureCacheRef` is a CoreFoundation refcounted cache; callers synchronize usage
// on the GPU owner thread.
unsafe impl Send for CvMetalTextureCacheBridge {}

impl Drop for CvMetalTextureCacheBridge {
    fn drop(&mut self) {
        unsafe {
            CVMetalTextureCacheFlush(self.raw.as_ptr(), 0);
            CFRelease(self.raw.as_ptr() as CFTypeRef);
        }
    }
}

impl CvMetalTextureCacheBridge {
    /// Creates a `CVMetalTextureCache` bound to `mtl_device_ptr` (`id<MTLDevice>`).
    ///
    /// # Safety
    /// `mtl_device_ptr` must be a valid non-null Objective-C `id<MTLDevice>` pointer.
    pub unsafe fn new_from_raw_device(mtl_device_ptr: *mut c_void) -> Result<Self, CodecError> {
        if mtl_device_ptr.is_null() {
            return Err(CodecError::InvalidConfig("MTLDevice pointer is null"));
        }
        let mut cache: CVMetalTextureCacheRef = ptr::null_mut();
        let status = unsafe {
            CVMetalTextureCacheCreate(
                ptr::null(),
                ptr::null(),
                mtl_device_ptr,
                ptr::null(),
                &mut cache,
            )
        };
        if status != K_CV_RETURN_SUCCESS || cache.is_null() {
            return Err(CodecError::DecodeFailed(format!(
                "CVMetalTextureCacheCreate failed with CVReturn={status}"
            )));
        }
        Ok(Self {
            raw: NonNull::new(cache).expect("non-null CVMetalTextureCacheRef"),
        })
    }

    /// Creates a `CVMetalTextureCache` directly from a `metal::DeviceRef`.
    #[cfg(feature = "metal")]
    pub fn from_metal_device(device: &metal::DeviceRef) -> Result<Self, CodecError> {
        use metal::foreign_types::ForeignTypeRef;
        // SAFETY: `device.as_ptr()` is a valid live `id<MTLDevice>`.
        unsafe { Self::new_from_raw_device(device.as_ptr() as *mut c_void) }
    }

    /// Creates an [`OwnedCvMetalTexture`] (`MTLPixelFormatBGRA8Unorm`, plane 0) backed by
    /// `pixel_buffer` via `CVMetalTextureCacheCreateTextureFromImage`.
    pub fn create_bgra_texture(
        &self,
        pixel_buffer: &OwnedCvPixelBuffer,
    ) -> Result<OwnedCvMetalTexture, CodecError> {
        self.create_texture_from_image(
            pixel_buffer,
            MTL_PIXEL_FORMAT_BGRA8_UNORM,
            pixel_buffer.width(),
            pixel_buffer.height(),
            0,
        )
    }

    /// Creates an [`OwnedCvMetalTexture`] for any plane and Metal pixel format via
    /// `CVMetalTextureCacheCreateTextureFromImage`.
    pub fn create_texture_from_image(
        &self,
        pixel_buffer: &OwnedCvPixelBuffer,
        mtl_pixel_format: usize,
        width: usize,
        height: usize,
        plane_index: usize,
    ) -> Result<OwnedCvMetalTexture, CodecError> {
        if width == 0 || height == 0 {
            return Err(CodecError::InvalidConfig(
                "CVMetalTexture width and height must be > 0",
            ));
        }
        let mut out: CVMetalTextureRef = ptr::null_mut();
        let status = unsafe {
            CVMetalTextureCacheCreateTextureFromImage(
                ptr::null(),
                self.raw.as_ptr(),
                pixel_buffer.as_raw(),
                ptr::null(),
                mtl_pixel_format,
                width,
                height,
                plane_index,
                &mut out,
            )
        };
        if status != K_CV_RETURN_SUCCESS || out.is_null() {
            return Err(CodecError::DecodeFailed(format!(
                "CVMetalTextureCacheCreateTextureFromImage failed with CVReturn={status}"
            )));
        }
        Ok(OwnedCvMetalTexture {
            raw: NonNull::new(out).expect("non-null CVMetalTextureRef"),
            _pixel_buffer: pixel_buffer.clone(),
        })
    }

    /// Evicts unused textures from the underlying `CVMetalTextureCache`.
    pub fn flush(&self) {
        unsafe { CVMetalTextureCacheFlush(self.raw.as_ptr(), 0) };
    }
}

/// Builds a `NSDictionary<NSString, NSObject>` with:
/// - `kCVPixelBufferPixelFormatTypeKey` = `kCVPixelFormatType_32BGRA`
/// - `kCVPixelBufferMetalCompatibilityKey` = `true`
/// - optionally `kCVPixelBufferIOSurfacePropertiesKey` = `{}` (required for `CVPixelBufferCreate`)
fn build_metal_bgra_pixel_buffer_attributes(
    include_iosurface: bool,
) -> Retained<NSDictionary<NSString, NSObject>> {
    // SAFETY: CoreVideo exports constant `CFStringRef`s that are toll-free bridged to `NSString`.
    let key_pixel_fmt: &NSString = unsafe { &*(kCVPixelBufferPixelFormatTypeKey as *const NSString) };
    let key_metal: &NSString =
        unsafe { &*(kCVPixelBufferMetalCompatibilityKey as *const NSString) };

    let val_pixel_fmt: Retained<NSObject> =
        Retained::into_super(Retained::into_super(NSNumber::new_u32(
            K_CV_PIXEL_FORMAT_TYPE_32BGRA,
        )));
    let val_metal: Retained<NSObject> =
        Retained::into_super(Retained::into_super(NSNumber::new_bool(true)));

    if include_iosurface {
        let key_iosurface: &NSString =
            unsafe { &*(kCVPixelBufferIOSurfacePropertiesKey as *const NSString) };
        let empty_dict: Retained<NSDictionary<NSString, NSObject>> =
            NSDictionary::from_vec::<NSString>(&[], Vec::new());
        let val_iosurface: Retained<NSObject> = Retained::into_super(empty_dict);
        NSDictionary::from_vec(
            &[key_pixel_fmt, key_metal, key_iosurface],
            vec![val_pixel_fmt, val_metal, val_iosurface],
        )
    } else {
        NSDictionary::from_vec(&[key_pixel_fmt, key_metal], vec![val_pixel_fmt, val_metal])
    }
}

/// Native macOS `AVPlayer` + `AVPlayerItemVideoOutput` hardware decoder bridge.
///
/// Configures `AVPlayerItemVideoOutput` with `kCVPixelBufferPixelFormatTypeKey =
/// kCVPixelFormatType_32BGRA` and `kCVPixelBufferMetalCompatibilityKey = true` so decoded frames
/// are pulled directly as Metal-compatible [`OwnedCvPixelBuffer`]s for [`CvMetalTextureCacheBridge`]
/// without ever attaching an `AVPlayerLayer`.
pub struct AvPlayerVideoDecoder {
    player: Option<Retained<AnyObject>>,
    item: Option<Retained<AnyObject>>,
    video_output: Option<Retained<AnyObject>>,
    closed: bool,
}

impl AvPlayerVideoDecoder {
    /// Opens a remote or local URL string (e.g. `https://...` or `file:///...`) in `AVPlayer`
    /// with an attached Metal-compatible `AVPlayerItemVideoOutput`.
    pub fn open_url(url: &str) -> Result<Self, CodecError> {
        if url.is_empty() {
            return Err(CodecError::InvalidConfig("AVPlayer URL must not be empty"));
        }
        let ns_url_str = NSString::from_str(url);
        let ns_url: Option<Retained<NSURL>> =
            unsafe { NSURL::URLWithString(&ns_url_str) };
        let ns_url = ns_url.ok_or(CodecError::InvalidConfig(
            "failed to parse NSURL for AVPlayerVideoDecoder",
        ))?;
        Self::open_nsurl(&ns_url)
    }

    /// Opens a local filesystem path in `AVPlayer` via `NSURL::fileURLWithPath:`.
    pub fn open_file(path: &str) -> Result<Self, CodecError> {
        if path.is_empty() {
            return Err(CodecError::InvalidConfig("AVPlayer file path must not be empty"));
        }
        let ns_path = NSString::from_str(path);
        let ns_url = unsafe { NSURL::fileURLWithPath(&ns_path) };
        Self::open_nsurl(&ns_url)
    }

    fn open_nsurl(url: &NSURL) -> Result<Self, CodecError> {
        let cls_item = AnyClass::get(c_str_str(c"AVPlayerItem"))
            .ok_or(CodecError::Unsupported("AVPlayerItem class unavailable"))?;
        let cls_player = AnyClass::get(c_str_str(c"AVPlayer"))
            .ok_or(CodecError::Unsupported("AVPlayer class unavailable"))?;
        let cls_output = AnyClass::get(c_str_str(c"AVPlayerItemVideoOutput"))
            .ok_or(CodecError::Unsupported("AVPlayerItemVideoOutput class unavailable"))?;

        let attrs = build_metal_bgra_pixel_buffer_attributes(false);
        let video_output: Option<Retained<AnyObject>> = unsafe {
            let alloc: objc2::rc::Allocated<AnyObject> = msg_send_id![cls_output, alloc];
            msg_send_id![alloc, initWithPixelBufferAttributes: &*attrs]
        };
        let video_output = video_output.ok_or_else(|| {
            CodecError::DecodeFailed("failed to initialize AVPlayerItemVideoOutput".into())
        })?;

        let item: Option<Retained<AnyObject>> =
            unsafe { msg_send_id![cls_item, playerItemWithURL: url] };
        let item = item.ok_or_else(|| {
            CodecError::DecodeFailed("AVPlayerItem::playerItemWithURL returned nil".into())
        })?;

        unsafe {
            let _: () = msg_send![&*item, addOutput: &*video_output];
        }

        let player: Option<Retained<AnyObject>> =
            unsafe { msg_send_id![cls_player, playerWithPlayerItem: &*item] };
        let player = player.ok_or_else(|| {
            CodecError::DecodeFailed("AVPlayer::playerWithPlayerItem returned nil".into())
        })?;

        Ok(Self {
            player: Some(player),
            item: Some(item),
            video_output: Some(video_output),
            closed: false,
        })
    }

    fn ensure_open(&self) -> Result<&AnyObject, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        self.player.as_deref().ok_or(CodecError::Closed)
    }

    /// Starts or resumes `AVPlayer` playback.
    pub fn play(&mut self) -> Result<(), CodecError> {
        let player = self.ensure_open()?;
        unsafe {
            let _: () = msg_send![player, play];
        }
        Ok(())
    }

    /// Pauses `AVPlayer` playback.
    pub fn pause(&mut self) -> Result<(), CodecError> {
        let player = self.ensure_open()?;
        unsafe {
            let _: () = msg_send![player, pause];
        }
        Ok(())
    }

    /// Sets `AVPlayer.rate`.
    pub fn set_rate(&mut self, rate: f32) -> Result<(), CodecError> {
        if !rate.is_finite() || rate == 0.0 {
            return Err(CodecError::InvalidRate(f64::from(rate)));
        }
        let player = self.ensure_open()?;
        unsafe {
            let _: () = msg_send![player, setRate: rate];
        }
        Ok(())
    }

    /// Sets `AVPlayer.volume` in `[0.0, 1.0]`.
    pub fn set_volume(&mut self, volume: f32) -> Result<(), CodecError> {
        if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
            return Err(CodecError::InvalidVolume(volume));
        }
        let player = self.ensure_open()?;
        unsafe {
            let _: () = msg_send![player, setVolume: volume];
        }
        Ok(())
    }

    /// Seeks `AVPlayer` to `position`, honoring [`SeekMode::Exact`] (`tolerance = 0`) vs
    /// [`SeekMode::NearestKeyframe`] (`tolerance = +∞`).
    pub fn seek_to(&mut self, position: MediaTime, mode: SeekMode) -> Result<(), CodecError> {
        let player = self.ensure_open()?;
        if position.value < 0 {
            return Err(CodecError::InvalidTime("seek position must be >= 0"));
        }
        let cm_target = CMTime::from_media_time(position)?;
        let tolerance = match mode {
            SeekMode::Exact => unsafe { CMTimeMake(0, 1) },
            SeekMode::NearestKeyframe => CMTime::POSITIVE_INFINITY,
        };
        unsafe {
            let _: () = msg_send![
                player,
                seekToTime: cm_target,
                toleranceBefore: tolerance,
                toleranceAfter: tolerance
            ];
        }
        Ok(())
    }

    /// Reads the authoritative `AVPlayer` media clock as [`MediaTime`].
    pub fn current_time(&self) -> Result<Option<MediaTime>, CodecError> {
        let player = self.ensure_open()?;
        let cm: CMTime = unsafe { msg_send![player, currentTime] };
        Ok(cm.to_media_time())
    }

    /// Queries `-[AVPlayerItemVideoOutput hasNewPixelBufferForItemTime:]`.
    pub fn has_new_pixel_buffer_for_item_time(&self, time: MediaTime) -> Result<bool, CodecError> {
        let _ = self.ensure_open()?;
        let output = self.video_output.as_deref().ok_or(CodecError::Closed)?;
        let cm = CMTime::from_media_time(time)?;
        let has_new: Bool = unsafe { msg_send![output, hasNewPixelBufferForItemTime: cm] };
        Ok(has_new.as_bool())
    }

    /// Pulls a decoded Metal-compatible [`OwnedCvPixelBuffer`] and its display timestamp via
    /// `-[AVPlayerItemVideoOutput copyPixelBufferForItemTime:itemTimeForDisplay:]`.
    pub fn copy_pixel_buffer_for_item_time(
        &self,
        time: MediaTime,
    ) -> Result<Option<(OwnedCvPixelBuffer, MediaTime)>, CodecError> {
        let _ = self.ensure_open()?;
        let output = self.video_output.as_deref().ok_or(CodecError::Closed)?;
        let cm = CMTime::from_media_time(time)?;
        let mut display_time = CMTime::ZERO;
        let raw_buf: CVPixelBufferRef = unsafe {
            msg_send![
                output,
                copyPixelBufferForItemTime: cm,
                itemTimeForDisplay: &mut display_time as *mut CMTime
            ]
        };
        if raw_buf.is_null() {
            return Ok(None);
        }
        // SAFETY: `copyPixelBufferForItemTime:itemTimeForDisplay:` follows CoreFoundation Create/Copy
        // ownership rules and returns a `+1` retained `CVPixelBufferRef`.
        let owned = unsafe { OwnedCvPixelBuffer::from_owned_raw(raw_buf) }
            .expect("non-null CVPixelBufferRef");
        let display_media_time = display_time.to_media_time().unwrap_or(time);
        Ok(Some((owned, display_media_time)))
    }

    /// Permanently stops playback, detaches `AVPlayerItemVideoOutput`, and releases ObjC handles.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        if let Some(player) = self.player.as_deref() {
            unsafe {
                let _: () = msg_send![player, pause];
            }
        }
        if let (Some(item), Some(output)) = (self.item.as_deref(), self.video_output.as_deref()) {
            unsafe {
                let _: () = msg_send![item, removeOutput: output];
            }
        }
        self.player = None;
        self.item = None;
        self.video_output = None;
    }
}

impl Drop for AvPlayerVideoDecoder {
    fn drop(&mut self) {
        self.close();
    }
}

/// Retains a raw CoreFoundation pointer (`CFRetain`), used when bridging raw CF handles.
#[allow(dead_code)]
pub(crate) unsafe fn cf_retain_raw(ptr: CFTypeRef) -> CFTypeRef {
    unsafe { CFRetain(ptr) }
}

#[inline]
fn c_str_str(c: &CStr) -> &str {
    c.to_str().expect("ASCII ObjC class name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmtime_roundtrip_and_avplayer_init() {
        let mt = MediaTime::new(48, 24).unwrap();
        let cm = CMTime::from_media_time(mt).unwrap();
        assert!(cm.is_numeric());
        assert_eq!(cm.to_media_time(), Some(mt));

        let mut decoder = AvPlayerVideoDecoder::open_url("file:///nonexistent_lim_probe.mp4")
            .expect("AVPlayer + AVPlayerItemVideoOutput should construct cleanly on macOS");
        decoder.set_volume(0.5).unwrap();
        decoder.pause().unwrap();
        assert!(!decoder.has_new_pixel_buffer_for_item_time(mt).unwrap());
        decoder.close();
        assert_eq!(decoder.play(), Err(CodecError::Closed));
    }

    #[test]
    fn cv_pixel_buffer_alloc_and_write() {
        let mut pb = OwnedCvPixelBuffer::new_metal_compatible_bgra(32, 16)
            .expect("allocate Metal-compatible BGRA CVPixelBuffer");
        assert_eq!(pb.width(), 32);
        assert_eq!(pb.height(), 16);
        assert_eq!(pb.pixel_format(), K_CV_PIXEL_FORMAT_TYPE_32BGRA);

        let bgra = vec![0xAAu8; 32 * 16 * 4];
        pb.write_bgra_pixels(&bgra).expect("write BGRA pixels");
    }
}
