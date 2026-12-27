//! Portable LIM image decoding, async background worker, byte-bounded LRU raster cache, and
//! pure-Rust ThumbHash progressive placeholders.
//!
//! Zero networking, zero horizontal plugin dependencies, and `#![forbid(unsafe_code)]`. Decoded
//! images are materialized as native `skia_safe::Image` values ready for `lim-ui-core`'s unified
//! renderer (`DrawOp::Image` + `Slot<Option<sk::Image>>`).
//!
//! A shared [DecodedImageCache::default] grows on demand from a 256 MiB
//! allowance to a 512 MiB ceiling. Neither amount is reserved up front.
//! Hosts can forward lifecycle and memory signals using
//! [DecodedImageCache::set_pressure]. Send [ImageCachePressure::Normal]
//! after recovery to resume growth. For application-specific bounds use
//! [DecodedImageCache::with_growth] or a fixed [DecodedImageCache::new].

#![forbid(unsafe_code)]

pub mod async_decoder;
pub mod cache;
pub mod thumbhash;

use std::fmt;

use lim_ui_core::{EngineError, Slot, UiEngine};
use skia_safe as sk;

pub use async_decoder::{
    AsyncDecoderConfig, AsyncImageDecoder, DecodeCompletion, DecodeId, DecoderExecutionMode,
};
pub use cache::{DecodedImageCache, ImageCacheKey, ImageCachePressure};
pub use thumbhash::{
    decode_thumbhash, decode_thumbhash_rgba, encode_thumbhash, thumbhash_aspect_ratio,
};

/// Default per-image decoded pixel memory budget (64 MiB).
pub const DEFAULT_MAX_DECODE_MEMORY_BYTES: usize = 64 * 1024 * 1024;

/// Errors returned by `lim-image` decoding, caching, ThumbHash, and slot synchronization APIs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// Input encoded byte buffer is empty.
    EmptyInput,
    /// Native Skia codec or image materialization failed.
    DecodeFailed(String),
    /// Provided image, target, or ThumbHash dimensions are invalid or overflow checked arithmetic.
    InvalidDimensions(&'static str),
    /// Requested decode subset is empty, out of bounds, or unsupported by the image codec.
    InvalidSubset(&'static str),
    /// Raw pixel buffer byte length does not match `width * height * 4`.
    PixelBufferMismatch {
        /// Expected exact byte length.
        expected: usize,
        /// Actual provided byte length.
        actual: usize,
    },
    /// Encoded ThumbHash payload is malformed or truncated.
    InvalidThumbHash(&'static str),
    /// Cache capacity configuration is invalid (e.g. zero bytes).
    InvalidCapacity(&'static str),
    /// Decoder input or output exceeded its configured memory budget.
    MemoryLimitExceeded(&'static str),
    /// Async decoder queue reached its bounded job, byte, or pending-completion limit.
    QueueFull(&'static str),
    /// Decode identifier is unknown, already completed, or already cancelled.
    UnknownDecode(DecodeId),
    /// Underlying `lim-ui-core` engine error.
    Engine(EngineError),
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => f.write_str("encoded image input is empty"),
            Self::DecodeFailed(msg) => write!(f, "image decode failed: {msg}"),
            Self::InvalidDimensions(msg) => write!(f, "invalid image dimensions: {msg}"),
            Self::InvalidSubset(msg) => write!(f, "invalid decode subset: {msg}"),
            Self::PixelBufferMismatch { expected, actual } => write!(
                f,
                "RGBA8888 pixel buffer length mismatch: expected {expected} bytes, got {actual}"
            ),
            Self::InvalidThumbHash(msg) => write!(f, "invalid ThumbHash: {msg}"),
            Self::InvalidCapacity(msg) => write!(f, "invalid cache capacity: {msg}"),
            Self::MemoryLimitExceeded(msg) => write!(f, "image memory limit exceeded: {msg}"),
            Self::QueueFull(msg) => write!(f, "image decoder queue full: {msg}"),
            Self::UnknownDecode(id) => write!(f, "unknown or inactive decode job {id:?}"),
            Self::Engine(err) => write!(f, "engine error: {err}"),
        }
    }
}

impl std::error::Error for ImageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Engine(err) => Some(err),
            _ => None,
        }
    }
}

impl From<EngineError> for ImageError {
    fn from(err: EngineError) -> Self {
        Self::Engine(err)
    }
}

/// Synchronous or asynchronous image decode request backed by native `skia_safe` types.
#[derive(Debug, Clone)]
pub struct DecodeRequest {
    /// Encoded image bytes (PNG, WebP, JPEG, GIF, etc. supported by Skia codecs).
    pub data: sk::Data,
    /// Optional target output dimensions (both width and height must be `> 0`).
    pub target_size: Option<sk::ISize>,
    /// Optional rectangular subset in encoded coordinates (validated via `Codec::valid_subset`).
    pub subset: Option<sk::IRect>,
    /// Zero-based frame index for animated or multi-frame containers.
    pub frame_index: usize,
    /// Optional destination color space; defaults to the codec's color space or sRGB.
    pub color_space: Option<sk::ColorSpace>,
    /// Optional per-image decoded pixel memory limit in bytes (defaults to
    /// [`DEFAULT_MAX_DECODE_MEMORY_BYTES`]).
    pub max_decode_memory: Option<usize>,
}

impl DecodeRequest {
    /// Creates a decode request for frame `0` at full encoded dimensions.
    pub fn new(data: impl Into<sk::Data>) -> Self {
        Self {
            data: data.into(),
            target_size: None,
            subset: None,
            frame_index: 0,
            color_space: None,
            max_decode_memory: Some(DEFAULT_MAX_DECODE_MEMORY_BYTES),
        }
    }
}

/// Materialized raster decode result accompanied by encoded metadata.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    /// Materialized CPU raster `skia_safe::Image` (never lazy/deferred).
    pub image: sk::Image,
    /// Original encoded dimensions reported by `Codec::dimensions()`.
    pub original_size: sk::ISize,
    /// Encoded EXIF orientation reported by `Codec::origin()`.
    pub origin: sk::EncodedOrigin,
}

pub(crate) fn checked_rgba8888_layout(width: i32, height: i32) -> Result<(usize, usize), ImageError> {
    if width <= 0 || height <= 0 {
        return Err(ImageError::InvalidDimensions(
            "image width and height must be > 0",
        ));
    }
    let w = usize::try_from(width)
        .map_err(|_| ImageError::InvalidDimensions("image width exceeds usize"))?;
    let h = usize::try_from(height)
        .map_err(|_| ImageError::InvalidDimensions("image height exceeds usize"))?;
    let row_bytes = w
        .checked_mul(4)
        .ok_or(ImageError::InvalidDimensions("row byte size overflow"))?;
    let total_bytes = row_bytes
        .checked_mul(h)
        .ok_or(ImageError::InvalidDimensions("pixel buffer byte size overflow"))?;
    Ok((row_bytes, total_bytes))
}

/// Materializes an immutable CPU raster `skia_safe::Image` from an `RGBA8888` byte buffer.
///
/// Validates dimensions, checked byte size calculation (`width * height * 4`), and exact buffer
/// length before copying into a Skia raster image.
pub fn image_from_rgba8888(
    width: u32,
    height: u32,
    premul: bool,
    pixels: &[u8],
) -> Result<sk::Image, ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions(
            "width and height must be > 0",
        ));
    }
    let w = i32::try_from(width)
        .map_err(|_| ImageError::InvalidDimensions("width exceeds i32::MAX"))?;
    let h = i32::try_from(height)
        .map_err(|_| ImageError::InvalidDimensions("height exceeds i32::MAX"))?;
    let (row_bytes, expected) = checked_rgba8888_layout(w, h)?;
    if pixels.len() != expected {
        return Err(ImageError::PixelBufferMismatch {
            expected,
            actual: pixels.len(),
        });
    }

    let alpha_type = if premul {
        sk::AlphaType::Premul
    } else {
        sk::AlphaType::Unpremul
    };
    let info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::RGBA8888,
        alpha_type,
        sk::ColorSpace::new_srgb(),
    );
    let data = sk::Data::new_copy(pixels);
    sk::images::raster_from_data(&info, data, row_bytes).ok_or_else(|| {
        ImageError::DecodeFailed("failed to construct raster SkImage from RGBA8888 buffer".into())
    })
}

/// Synchronously decodes encoded image bytes into a materialized CPU raster `skia_safe::Image`
/// via native `skia_safe::Codec`.
///
/// Guarantees:
/// - Rejects empty or unrecognized/corrupted data explicitly.
/// - Validates `frame_index < codec.get_frame_count()`.
/// - Validates `subset` bounds and native codec support via `codec.valid_subset(...)`.
/// - Validates `target_size` (`width > 0 && height > 0`) and performs overflow-checked pixel buffer
///   allocation (`width * height * 4`).
/// - Always materializes real raster pixels (never lazy deferred images).
pub fn decode(request: DecodeRequest) -> Result<DecodedImage, ImageError> {
    if request.data.is_empty() {
        return Err(ImageError::EmptyInput);
    }

    let mut codec = sk::Codec::from_data(request.data).ok_or_else(|| {
        ImageError::DecodeFailed("unrecognized or corrupted encoded image data".into())
    })?;

    let codec_info = codec.info();
    let original_size = codec.dimensions();
    if original_size.width <= 0 || original_size.height <= 0 {
        return Err(ImageError::InvalidDimensions(
            "decoded image header reported non-positive dimensions",
        ));
    }
    let origin = codec.origin();

    let frame_count = codec.get_frame_count();
    if request.frame_index >= frame_count {
        return Err(ImageError::DecodeFailed(format!(
            "frame_index {} out of range (frame_count: {frame_count})",
            request.frame_index
        )));
    }

    let full_bounds = sk::IRect::from_size(original_size);
    let validated_subset = if let Some(subset) = request.subset {
        if subset.is_empty()
            || subset.left < full_bounds.left
            || subset.top < full_bounds.top
            || subset.right > full_bounds.right
            || subset.bottom > full_bounds.bottom
        {
            return Err(ImageError::InvalidSubset(
                "subset must be non-empty and contained within image bounds",
            ));
        }
        let valid = codec.valid_subset(subset).ok_or(ImageError::InvalidSubset(
            "codec does not support subset decoding for this image",
        ))?;
        if valid != subset {
            return Err(ImageError::InvalidSubset(
                "requested subset is not natively aligned for this codec",
            ));
        }
        Some(valid)
    } else {
        None
    };

    if let Some(target) = request.target_size
        && (target.width <= 0 || target.height <= 0)
    {
        return Err(ImageError::InvalidDimensions(
            "target_size width and height must be > 0",
        ));
    }

    let alpha_type = match codec_info.alpha_type() {
        sk::AlphaType::Opaque => sk::AlphaType::Opaque,
        _ => sk::AlphaType::Premul,
    };
    let color_space = request
        .color_space
        .or_else(|| codec_info.color_space())
        .or_else(|| Some(sk::ColorSpace::new_srgb()));

    let base_size = validated_subset.map_or(original_size, |r| r.size());
    let desired_size = request.target_size.unwrap_or(base_size);

    let options = sk::codec::Options {
        zero_initialized: sk::codec::ZeroInitialized::Yes,
        subset: validated_subset,
        frame_index: request.frame_index,
        prior_frame: None,
        max_decode_memory: request.max_decode_memory,
    };

    let (row_bytes, total_bytes) = checked_rgba8888_layout(desired_size.width, desired_size.height)?;
    if let Some(limit) = request.max_decode_memory
        && total_bytes > limit
    {
        return Err(ImageError::MemoryLimitExceeded(
            "target decoded pixel buffer exceeds max_decode_memory",
        ));
    }
    let dst_info = sk::ImageInfo::new(
        desired_size,
        sk::ColorType::RGBA8888,
        alpha_type,
        color_space.clone(),
    );

    let mut pixels = vec![0u8; total_bytes];
    let res = codec.get_pixels_with_options(&dst_info, &mut pixels, row_bytes, Some(&options));

    let image = match res {
        sk::codec::Result::Success => {
            let data = sk::Data::new_copy(&pixels);
            sk::images::raster_from_data(&dst_info, data, row_bytes).ok_or_else(|| {
                ImageError::DecodeFailed("failed to wrap decoded pixels into raster SkImage".into())
            })?
        }
        sk::codec::Result::InvalidScale if request.target_size.is_some() => {
            // Codec cannot scale directly to target_size (e.g. PNG). Decode native pixels first,
            // then resample onto a CPU raster surface to materialize exact target_size pixels.
            let (base_row_bytes, base_total_bytes) =
                checked_rgba8888_layout(base_size.width, base_size.height)?;
            if let Some(limit) = request.max_decode_memory
                && base_total_bytes.saturating_add(total_bytes) > limit
            {
                return Err(ImageError::MemoryLimitExceeded(
                    "intermediate raster fallback buffer exceeds max_decode_memory",
                ));
            }
            let base_info = sk::ImageInfo::new(
                base_size,
                sk::ColorType::RGBA8888,
                alpha_type,
                color_space,
            );
            let mut base_pixels = vec![0u8; base_total_bytes];
            let base_res = codec.get_pixels_with_options(
                &base_info,
                &mut base_pixels,
                base_row_bytes,
                Some(&options),
            );
            if base_res != sk::codec::Result::Success {
                return Err(ImageError::DecodeFailed(
                    sk::codec::result_to_string(base_res).to_string(),
                ));
            }
            let base_data = sk::Data::new_copy(&base_pixels);
            let base_img = sk::images::raster_from_data(&base_info, base_data, base_row_bytes)
                .ok_or_else(|| {
                    ImageError::DecodeFailed(
                        "failed to materialize base raster image before scaling".into(),
                    )
                })?;

            let mut surface = sk::surfaces::raster(&dst_info, None, None).ok_or_else(|| {
                ImageError::DecodeFailed("failed to allocate raster surface for scaling".into())
            })?;
            let dst_rect = sk::Rect::from_wh(desired_size.width as f32, desired_size.height as f32);
            let sampling = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::Linear);
            let paint = sk::Paint::default();
            surface
                .canvas()
                .draw_image_rect_with_sampling_options(&base_img, None, dst_rect, sampling, &paint);
            surface.image_snapshot()
        }
        other => {
            return Err(ImageError::DecodeFailed(
                sk::codec::result_to_string(other).to_string(),
            ));
        }
    };

    Ok(DecodedImage {
        image,
        original_size,
        origin,
    })
}

/// Writes an `Option<skia_safe::Image>` into a caller-owned `lim-ui-core` slot.
///
/// Returns `Ok(true)` if the slot value changed (distinct image `unique_id`), or `Ok(false)` if
/// unchanged.
pub fn sync_slot(
    engine: &mut UiEngine,
    slot: Slot<Option<sk::Image>>,
    image: Option<sk::Image>,
) -> Result<bool, ImageError> {
    Ok(engine.set_slot(slot, image)?)
}
