//! Decoupled optional audio spectrum (32-band logarithmically spaced Hann-windowed radix-2 FFT)
//! and bounded 2D RGB parade density histogram analysis.
//!
//! Kept strictly opt-in and zero-allocation on the hot path via [`LogSpectrumAnalyzer`] so
//! standard playback pays zero analysis cost and never stalls on 4K GPU readbacks.

use std::f32::consts::PI;

use lim_ui_core::skia_safe as sk;

use crate::{CodecError, MediaTime, OwnedPcmBlock};

/// Default hard pixel ceiling for CPU RGB parade readback (`640 × 360 = 230,400` pixels).
///
/// Prevents accidentally reading back full 4K GPU surfaces every frame on the render thread.
pub const DEFAULT_MAX_PARADE_READBACK_PIXELS: usize = 640 * 360;

/// Borrowed block of interleaved 32-bit floating-point PCM audio samples.
#[derive(Debug, Clone, Copy)]
pub struct PcmBlock<'a> {
    /// Presentation timestamp of the first sample frame in this block.
    pub pts: MediaTime,
    /// Audio sample rate in Hz (`> 0`).
    pub sample_rate: u32,
    /// Interleaved channel count (`> 0`, e.g. `1` mono or `2` stereo).
    pub channels: u16,
    /// Interleaved PCM sample slice (`len` must be a non-zero multiple of `channels`).
    pub samples: &'a [f32],
}

impl<'a> From<&'a OwnedPcmBlock> for PcmBlock<'a> {
    fn from(block: &'a OwnedPcmBlock) -> Self {
        Self {
            pts: block.pts,
            sample_rate: block.sample_rate,
            channels: block.channels,
            samples: &block.samples,
        }
    }
}

/// Raw 2D RGB density histogram counts (`columns × bins × 3` channels).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbHistogram {
    /// Horizontal bin count across frame width (e.g. `64`).
    pub columns: u32,
    /// Vertical intensity bin count (e.g. `64` or `128`).
    pub bins: u32,
    /// Row-major `counts[(row * columns + col) * 3 + channel]`, where `row = 0` is brightest
    /// intensity (`255`) and `row = bins - 1` is darkest (`0`).
    pub counts: Vec<u32>,
}

/// Reusable scratch-buffer analyzer computing a 32-band logarithmically spaced Hann-windowed
/// radix-2 FFT magnitude spectrum with zero per-frame heap allocations after warmup.
#[derive(Debug, Default, Clone)]
pub struct LogSpectrumAnalyzer {
    re: Vec<f32>,
    im: Vec<f32>,
}

impl LogSpectrumAnalyzer {
    /// Creates an empty analyzer; scratch buffers grow once to at most 1024 floats.
    #[must_use]
    pub fn new() -> Self {
        Self {
            re: Vec::new(),
            im: Vec::new(),
        }
    }

    /// Computes a 32-band logarithmically spaced magnitude spectrum normalized to `[0.0, 1.0]`
    /// from an interleaved PCM audio block using a Hann-windowed radix-2 FFT.
    pub fn compute_32(
        &mut self,
        input: PcmBlock<'_>,
        output: &mut [f32; 32],
    ) -> Result<(), CodecError> {
        input.pts.validate()?;
        if input.sample_rate == 0 {
            return Err(CodecError::InvalidConfig("PCM sample_rate must be > 0"));
        }
        if input.channels == 0 {
            return Err(CodecError::InvalidConfig("PCM channels must be > 0"));
        }
        let ch = usize::from(input.channels);
        if input.samples.is_empty() || !input.samples.len().is_multiple_of(ch) {
            return Err(CodecError::InvalidConfig(
                "PCM samples must be non-empty and a multiple of channel count",
            ));
        }

        let frame_count = input.samples.len() / ch;
        let fft_len = frame_count.clamp(64, 1024).next_power_of_two();
        let usable_frames = frame_count.min(fft_len);

        self.re.clear();
        self.re.resize(fft_len, 0.0);
        self.im.clear();
        self.im.resize(fft_len, 0.0);

        let inv_ch = 1.0 / ch as f32;
        let denom = usable_frames.saturating_sub(1).max(1) as f32;

        for (i, out_re) in self.re.iter_mut().enumerate().take(usable_frames) {
            let mut mono = 0.0f32;
            for c in 0..ch {
                let s = input.samples[i * ch + c];
                if s.is_finite() {
                    mono += s;
                }
            }
            mono *= inv_ch;
            let hann = 0.5 * (1.0 - (2.0 * PI * i as f32 / denom).cos());
            *out_re = mono * hann;
        }

        fft_radix2(&mut self.re, &mut self.im);

        let half_bins = fft_len / 2;
        let nyquist = input.sample_rate as f32 * 0.5;
        let f_min = 40.0f32.min(nyquist * 0.25).max(1.0);
        let f_max = nyquist.max(f_min + 1.0);
        let log_ratio = (f_max / f_min).ln();
        let bin_hz = input.sample_rate as f32 / fft_len as f32;
        let norm = 2.0 / usable_frames as f32;

        for (band, slot) in output.iter_mut().enumerate() {
            let t0 = band as f32 / 32.0;
            let t1 = (band + 1) as f32 / 32.0;
            let lo_hz = f_min * (t0 * log_ratio).exp();
            let hi_hz = f_min * (t1 * log_ratio).exp();

            let b0 = ((lo_hz / bin_hz).floor() as usize).clamp(1, half_bins - 1);
            let b1 = ((hi_hz / bin_hz).ceil() as usize).clamp(b0 + 1, half_bins);

            let mut energy_sum = 0.0f32;
            for k in b0..b1 {
                let mag = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm;
                energy_sum += mag * mag;
            }
            let rms = (energy_sum / (b1 - b0) as f32).sqrt();
            let compressed = (1.0 + 9.0 * rms).ln() / 10.0f32.ln();
            *slot = if compressed.is_finite() {
                compressed.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }

        Ok(())
    }
}

/// In-place iterative radix-2 Cooley-Tukey FFT (`re.len() == im.len()`, power of 2).
fn fft_radix2(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && re.len() == im.len());

    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / len as f32;
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                let next_w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
                w_im = next_w_im;
            }
            i += len;
        }
        len <<= 1;
    }
}

/// Stateless convenience wrapper around [`LogSpectrumAnalyzer::compute_32`] computing a 32-band
/// logarithmically spaced Hann-windowed radix-2 FFT magnitude spectrum normalized to `[0.0, 1.0]`.
pub fn spectrum_32(input: PcmBlock<'_>, output: &mut [f32; 32]) -> Result<(), CodecError> {
    let mut analyzer = LogSpectrumAnalyzer::new();
    analyzer.compute_32(input, output)
}

/// Packs a 32-band audio spectrum into 8 `vec4` uniform arrays matching `[Slot<[f32; 4]>; 8]`.
pub fn pack_spectrum_vec4(bands: &[f32; 32]) -> [[f32; 4]; 8] {
    let mut packed = [[0.0f32; 4]; 8];
    for (i, vec4) in packed.iter_mut().enumerate() {
        let base = i * 4;
        *vec4 = [
            bands[base],
            bands[base + 1],
            bands[base + 2],
            bands[base + 3],
        ];
    }
    packed
}

/// Computes raw 2D RGB parade histogram counts (`columns × bins × 3`) from a readable `sk::Image`,
/// rejecting images exceeding `max_readback_pixels` to prevent unintended 4K GPU readback stalls.
pub fn compute_rgb_parade_counts_bounded(
    image: &sk::Image,
    columns: u32,
    bins: u32,
    max_readback_pixels: usize,
) -> Result<RgbHistogram, CodecError> {
    if columns == 0 || bins == 0 {
        return Err(CodecError::InvalidConfig(
            "RGB parade columns and bins must be > 0",
        ));
    }
    let w = image.width();
    let h = image.height();
    if w <= 0 || h <= 0 {
        return Err(CodecError::InvalidConfig(
            "source image dimensions must be > 0",
        ));
    }

    let w_usize = usize::try_from(w)
        .map_err(|_| CodecError::InvalidConfig("source image width overflow"))?;
    let h_usize = usize::try_from(h)
        .map_err(|_| CodecError::InvalidConfig("source image height overflow"))?;
    let total_pixels = w_usize
        .checked_mul(h_usize)
        .ok_or(CodecError::InvalidConfig("source pixel count overflow"))?;
    if total_pixels > max_readback_pixels {
        return Err(CodecError::Unsupported(
            "RGB parade CPU readback exceeds max_readback_pixels budget; downsample on GPU first",
        ));
    }

    let row_bytes = w_usize
        .checked_mul(4)
        .ok_or(CodecError::InvalidConfig("source row byte overflow"))?;
    let total_bytes = row_bytes
        .checked_mul(h_usize)
        .ok_or(CodecError::InvalidConfig("source pixel byte overflow"))?;

    let read_info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Unpremul,
        sk::ColorSpace::new_srgb(),
    );
    let mut src_pixels = vec![0u8; total_bytes];
    if !image.read_pixels(
        &read_info,
        &mut src_pixels,
        row_bytes,
        (0, 0),
        sk::image::CachingHint::Disallow,
    ) {
        return Err(CodecError::Unsupported(
            "unable to read CPU pixels from image (e.g. protected or GPU-only texture)",
        ));
    }

    let cols_usize = usize::try_from(columns)
        .map_err(|_| CodecError::InvalidConfig("columns overflow"))?;
    let bins_usize =
        usize::try_from(bins).map_err(|_| CodecError::InvalidConfig("bins overflow"))?;
    let count_len = cols_usize
        .checked_mul(bins_usize)
        .and_then(|v| v.checked_mul(3))
        .ok_or(CodecError::InvalidConfig("histogram buffer overflow"))?;
    let mut counts = vec![0u32; count_len];

    for y in 0..h_usize {
        let row_offset = y * row_bytes;
        for x in 0..w_usize {
            let col = (x * cols_usize) / w_usize;
            let px_offset = row_offset + x * 4;
            for c in 0..3 {
                let v = usize::from(src_pixels[px_offset + c]);
                let bin = ((v * bins_usize) / 256).min(bins_usize - 1);
                let row = bins_usize - 1 - bin;
                counts[(row * cols_usize + col) * 3 + c] += 1;
            }
        }
    }

    Ok(RgbHistogram {
        columns,
        bins,
        counts,
    })
}

/// Computes raw 2D RGB parade histogram counts using [`DEFAULT_MAX_PARADE_READBACK_PIXELS`].
pub fn compute_rgb_parade_counts(
    image: &sk::Image,
    columns: u32,
    bins: u32,
) -> Result<RgbHistogram, CodecError> {
    compute_rgb_parade_counts_bounded(image, columns, bins, DEFAULT_MAX_PARADE_READBACK_PIXELS)
}

/// Computes a 2D RGB parade density texture (e.g. `64×64` RGBA8888 `skia_safe::Image`), where
/// R/G/B channels independently carry per-column vertical luminance density distributions.
pub fn compute_rgb_parade_histogram(
    image: &sk::Image,
    columns: u32,
    bins: u32,
) -> Result<sk::Image, CodecError> {
    let hist = compute_rgb_parade_counts(image, columns, bins)?;
    let cols_usize = hist.columns as usize;
    let bins_usize = hist.bins as usize;

    let mut col_peaks = vec![[1u32; 3]; cols_usize];
    for row in 0..bins_usize {
        for (col, peaks) in col_peaks.iter_mut().enumerate() {
            let base = (row * cols_usize + col) * 3;
            for (c, peak) in peaks.iter_mut().enumerate() {
                *peak = (*peak).max(hist.counts[base + c]);
            }
        }
    }

    let out_row_bytes = cols_usize
        .checked_mul(4)
        .ok_or(CodecError::InvalidConfig("output row byte overflow"))?;
    let out_total = out_row_bytes
        .checked_mul(bins_usize)
        .ok_or(CodecError::InvalidConfig("output pixel byte overflow"))?;
    let mut rgba = vec![0u8; out_total];

    for row in 0..bins_usize {
        for (col, peaks) in col_peaks.iter().enumerate() {
            let src_base = (row * cols_usize + col) * 3;
            let dst_base = (row * cols_usize + col) * 4;
            for (c, &peak) in peaks.iter().enumerate() {
                let count = hist.counts[src_base + c];
                if count > 0 {
                    let norm = (count as f32 / peak as f32).sqrt();
                    rgba[dst_base + c] = (norm.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            rgba[dst_base + 3] = 255;
        }
    }

    let w_i32 = i32::try_from(hist.columns)
        .map_err(|_| CodecError::InvalidConfig("columns exceed i32::MAX"))?;
    let h_i32 =
        i32::try_from(hist.bins).map_err(|_| CodecError::InvalidConfig("bins exceed i32::MAX"))?;
    let out_info = sk::ImageInfo::new(
        (w_i32, h_i32),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Opaque,
        sk::ColorSpace::new_srgb(),
    );
    sk::images::raster_from_data(&out_info, sk::Data::new_copy(&rgba), out_row_bytes).ok_or_else(
        || CodecError::DecodeFailed("failed to construct RGB parade histogram SkImage".into()),
    )
}
