//! Pure-Rust ThumbHash encoder, decoder, and aspect-ratio extractor for instant T0 progressive
//! image placeholders (zero external dependencies, `#![forbid(unsafe_code)]`).

use std::f32::consts::PI;

use skia_safe as sk;

use crate::{ImageError, image_from_rgba8888};

fn ac_count(nx: usize, ny: usize) -> usize {
    let mut count = 0usize;
    for cy in 0..ny {
        let mut cx = usize::from(cy == 0);
        while cx * ny < nx * (ny - cy) {
            count += 1;
            cx += 1;
        }
    }
    count
}

fn encode_channel(channel: &[f32], w: usize, h: usize, nx: usize, ny: usize) -> (f32, Vec<f32>, f32) {
    let mut dc = 0.0f32;
    let mut ac = Vec::new();
    let mut scale = 0.0f32;
    let mut fx = vec![0.0f32; w];
    let inv_wh = 1.0 / (w * h) as f32;

    for cy in 0..ny {
        let mut cx = 0usize;
        while cx * ny < nx * (ny - cy) {
            let mut f = 0.0f32;
            for (x, slot) in fx.iter_mut().enumerate() {
                *slot = (PI / w as f32 * cx as f32 * (x as f32 + 0.5)).cos();
            }
            for y in 0..h {
                let fy = (PI / h as f32 * cy as f32 * (y as f32 + 0.5)).cos();
                let row = &channel[y * w..(y + 1) * w];
                for x in 0..w {
                    f += row[x] * fx[x] * fy;
                }
            }
            let factor = if cx > 0 || cy > 0 { 2.0 } else { 1.0 };
            f *= factor * inv_wh;
            if cx > 0 || cy > 0 {
                ac.push(f);
                scale = scale.max(f.abs());
            } else {
                dc = f;
            }
            cx += 1;
        }
    }
    if scale > 0.0 {
        for v in &mut ac {
            *v = 0.5 + 0.5 / scale * *v;
        }
    }
    (dc, ac, scale)
}

/// Encodes an `RGBA8888` image (dimensions in `1..=100`) into a compact ThumbHash byte vector.
pub fn encode_thumbhash(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, ImageError> {
    if width == 0 || height == 0 || width > 100 || height > 100 {
        return Err(ImageError::InvalidDimensions(
            "ThumbHash input dimensions must be in 1..=100",
        ));
    }
    let pixel_count = width
        .checked_mul(height)
        .ok_or(ImageError::InvalidDimensions("ThumbHash pixel count overflow"))?;
    let expected = pixel_count
        .checked_mul(4)
        .ok_or(ImageError::InvalidDimensions("ThumbHash byte count overflow"))?;
    if rgba.len() != expected {
        return Err(ImageError::PixelBufferMismatch {
            expected,
            actual: rgba.len(),
        });
    }

    let mut avg_r = 0.0f32;
    let mut avg_g = 0.0f32;
    let mut avg_b = 0.0f32;
    let mut avg_a = 0.0f32;
    let mut has_alpha = false;

    for chunk in rgba.chunks_exact(4) {
        let a = f32::from(chunk[3]) / 255.0;
        if chunk[3] < 255 {
            has_alpha = true;
        }
        avg_r += a / 255.0 * f32::from(chunk[0]);
        avg_g += a / 255.0 * f32::from(chunk[1]);
        avg_b += a / 255.0 * f32::from(chunk[2]);
        avg_a += a;
    }
    if avg_a > 0.0 {
        avg_r /= avg_a;
        avg_g /= avg_a;
        avg_b /= avg_a;
    }

    let l_limit = if has_alpha { 5 } else { 7 };
    let max_dim = width.max(height) as f32;
    let lx = (((l_limit * width) as f32 / max_dim).round().max(1.0) as usize).min(l_limit);
    let ly = (((l_limit * height) as f32 / max_dim).round().max(1.0) as usize).min(l_limit);

    let mut l = vec![0.0f32; pixel_count];
    let mut p = vec![0.0f32; pixel_count];
    let mut q = vec![0.0f32; pixel_count];
    let mut a = vec![0.0f32; pixel_count];

    for (idx, chunk) in rgba.chunks_exact(4).enumerate() {
        let alpha = f32::from(chunk[3]) / 255.0;
        let r = avg_r * (1.0 - alpha) + alpha / 255.0 * f32::from(chunk[0]);
        let g = avg_g * (1.0 - alpha) + alpha / 255.0 * f32::from(chunk[1]);
        let b = avg_b * (1.0 - alpha) + alpha / 255.0 * f32::from(chunk[2]);
        l[idx] = (r + g + b) / 3.0;
        p[idx] = (r + g) * 0.5 - b;
        q[idx] = r - g;
        a[idx] = alpha;
    }

    let (l_dc, l_ac, l_scale) = encode_channel(&l, width, height, lx, ly);
    let (p_dc, p_ac, p_scale) = encode_channel(&p, width, height, 3, 3);
    let (q_dc, q_ac, q_scale) = encode_channel(&q, width, height, 3, 3);
    let (a_dc, a_ac, a_scale) = if has_alpha {
        encode_channel(&a, width, height, 5, 5)
    } else {
        (1.0, Vec::new(), 1.0)
    };

    let is_landscape = width > height;
    let l_dc_q = (63.0 * l_dc).round().clamp(0.0, 63.0) as u32;
    let p_dc_q = (31.5 + 31.5 * p_dc).round().clamp(0.0, 63.0) as u32;
    let q_dc_q = (31.5 + 31.5 * q_dc).round().clamp(0.0, 63.0) as u32;
    let l_scale_q = (31.0 * l_scale).round().clamp(0.0, 31.0) as u32;
    let header24 = l_dc_q
        | (p_dc_q << 6)
        | (q_dc_q << 12)
        | (l_scale_q << 18)
        | (u32::from(has_alpha) << 23);

    let dim_bits = (if is_landscape { ly } else { lx } as u16) & 7;
    let p_scale_q = (63.0 * (p_scale / 1.25)).round().clamp(0.0, 63.0) as u16;
    let q_scale_q = (63.0 * (q_scale / 1.25)).round().clamp(0.0, 63.0) as u16;
    let header16 = dim_bits | (p_scale_q << 3) | (q_scale_q << 9) | (u16::from(is_landscape) << 15);

    let mut hash = Vec::with_capacity(28);
    hash.push((header24 & 0xff) as u8);
    hash.push(((header24 >> 8) & 0xff) as u8);
    hash.push(((header24 >> 16) & 0xff) as u8);
    hash.push((header16 & 0xff) as u8);
    hash.push(((header16 >> 8) & 0xff) as u8);

    if has_alpha {
        let a_dc_q = (15.0 * a_dc).round().clamp(0.0, 15.0) as u8;
        let a_scale_q = (15.0 * a_scale).round().clamp(0.0, 15.0) as u8;
        hash.push(a_dc_q | (a_scale_q << 4));
    }

    let mut is_odd = false;
    let mut write_ac = |values: &[f32]| {
        for &v in values {
            let nibble = (15.0 * v).round().clamp(0.0, 15.0) as u8;
            if is_odd {
                if let Some(last) = hash.last_mut() {
                    *last |= nibble << 4;
                }
            } else {
                hash.push(nibble);
            }
            is_odd = !is_odd;
        }
    };

    write_ac(&l_ac);
    write_ac(&p_ac);
    write_ac(&q_ac);
    if has_alpha {
        write_ac(&a_ac);
    }

    Ok(hash)
}

/// Extracts the approximate `width / height` aspect ratio encoded inside a ThumbHash.
pub fn thumbhash_aspect_ratio(hash: &[u8]) -> Result<f32, ImageError> {
    if hash.len() < 5 {
        return Err(ImageError::InvalidThumbHash(
            "ThumbHash must be at least 5 bytes",
        ));
    }
    let header24 = u32::from(hash[0]) | (u32::from(hash[1]) << 8) | (u32::from(hash[2]) << 16);
    let header16 = u16::from(hash[3]) | (u16::from(hash[4]) << 8);
    let has_alpha = (header24 >> 23) != 0;
    let is_landscape = (header16 >> 15) != 0;
    let max_dim = if has_alpha { 5usize } else { 7usize };
    let minor = usize::from(header16 & 7);
    if minor == 0 || minor > max_dim {
        return Err(ImageError::InvalidThumbHash(
            "ThumbHash header contains out-of-range frequency count",
        ));
    }
    let (lx, ly) = if is_landscape {
        (max_dim, minor)
    } else {
        (minor, max_dim)
    };
    Ok(lx as f32 / ly as f32)
}

/// Decodes a ThumbHash byte slice into `(width, height, rgba8888_unpremul)`.
pub fn decode_thumbhash_rgba(hash: &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError> {
    if hash.len() < 5 {
        return Err(ImageError::InvalidThumbHash(
            "ThumbHash must be at least 5 bytes",
        ));
    }
    let header24 = u32::from(hash[0]) | (u32::from(hash[1]) << 8) | (u32::from(hash[2]) << 16);
    let header16 = u16::from(hash[3]) | (u16::from(hash[4]) << 8);

    let l_dc = (header24 & 63) as f32 / 63.0;
    let p_dc = ((header24 >> 6) & 63) as f32 / 31.5 - 1.0;
    let q_dc = ((header24 >> 12) & 63) as f32 / 31.5 - 1.0;
    let l_scale = ((header24 >> 18) & 31) as f32 / 31.0;
    let has_alpha = (header24 >> 23) != 0;

    let p_scale = ((header16 >> 3) & 63) as f32 / 63.0 * 1.25;
    let q_scale = ((header16 >> 9) & 63) as f32 / 63.0 * 1.25;
    let is_landscape = (header16 >> 15) != 0;

    let max_dim = if has_alpha { 5usize } else { 7usize };
    let minor = usize::from(header16 & 7);
    if minor == 0 || minor > max_dim {
        return Err(ImageError::InvalidThumbHash(
            "ThumbHash header contains out-of-range frequency count",
        ));
    }
    let (lx, ly) = if is_landscape {
        (max_dim, minor)
    } else {
        (minor, max_dim)
    };

    let (a_dc, a_scale, ac_start) = if has_alpha {
        if hash.len() < 6 {
            return Err(ImageError::InvalidThumbHash(
                "ThumbHash with alpha requires at least 6 header bytes",
            ));
        }
        (
            f32::from(hash[5] & 15) / 15.0,
            f32::from(hash[5] >> 4) / 15.0,
            6usize,
        )
    } else {
        (1.0, 1.0, 5usize)
    };

    let total_nibbles = ac_count(lx, ly)
        + ac_count(3, 3)
        + ac_count(3, 3)
        + if has_alpha { ac_count(5, 5) } else { 0 };
    let needed_bytes = ac_start + total_nibbles.div_ceil(2);
    if hash.len() < needed_bytes {
        return Err(ImageError::InvalidThumbHash(
            "ThumbHash payload is truncated before all AC coefficients",
        ));
    }

    let mut ac_index = 0usize;
    let mut decode_channel = |nx: usize, ny: usize, scale: f32| -> Vec<f32> {
        let mut ac = Vec::new();
        for cy in 0..ny {
            let mut cx = usize::from(cy == 0);
            while cx * ny < nx * (ny - cy) {
                let byte = hash[ac_start + (ac_index >> 1)];
                let nibble = (byte >> ((ac_index & 1) << 2)) & 15;
                ac.push((f32::from(nibble) / 7.5 - 1.0) * scale);
                ac_index += 1;
                cx += 1;
            }
        }
        ac
    };

    let l_ac = decode_channel(lx, ly, l_scale);
    let p_ac = decode_channel(3, 3, p_scale);
    let q_ac = decode_channel(3, 3, q_scale);
    let a_ac = if has_alpha {
        decode_channel(5, 5, a_scale)
    } else {
        Vec::new()
    };

    let ratio = lx as f32 / ly as f32;
    let w = (if ratio > 1.0 { 32.0 } else { 32.0 * ratio })
        .round()
        .max(1.0) as usize;
    let h = (if ratio > 1.0 { 32.0 / ratio } else { 32.0 })
        .round()
        .max(1.0) as usize;

    let mut rgba = vec![0u8; w * h * 4];
    let mut fx = [0.0f32; 7];
    let mut fy = [0.0f32; 7];
    let max_n = lx.max(ly).max(5);

    for y in 0..h {
        for x in 0..w {
            let mut l = l_dc;
            let mut p = p_dc;
            let mut q = q_dc;
            let mut a = a_dc;

            for i in 0..max_n {
                fx[i] = (PI / w as f32 * (x as f32 + 0.5) * i as f32).cos();
                fy[i] = (PI / h as f32 * (y as f32 + 0.5) * i as f32).cos();
            }

            let mut j = 0usize;
            for (cy, &fy2) in fy.iter().enumerate().take(ly) {
                let mut cx = usize::from(cy == 0);
                while cx * ly < lx * (ly - cy) {
                    l += l_ac[j] * fx[cx] * fy2;
                    j += 1;
                    cx += 1;
                }
            }

            let mut j = 0usize;
            for (cy, &fy2) in fy.iter().enumerate().take(3) {
                let mut cx = usize::from(cy == 0);
                while cx < 3 - cy {
                    let f = fx[cx] * fy2;
                    p += p_ac[j] * f;
                    q += q_ac[j] * f;
                    j += 1;
                    cx += 1;
                }
            }

            if has_alpha {
                let mut j = 0usize;
                for (cy, &fy2) in fy.iter().enumerate().take(5) {
                    let mut cx = usize::from(cy == 0);
                    while cx < 5 - cy {
                        a += a_ac[j] * fx[cx] * fy2;
                        j += 1;
                        cx += 1;
                    }
                }
            }

            let b = l - (2.0 / 3.0) * p;
            let r = (3.0 * l - b + q) * 0.5;
            let g = r - q;

            let offset = (y * w + x) * 4;
            rgba[offset] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[offset + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[offset + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[offset + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    Ok((w as u32, h as u32, rgba))
}

/// Decodes a ThumbHash directly into a materialized CPU raster `skia_safe::Image`.
pub fn decode_thumbhash(hash: &[u8]) -> Result<sk::Image, ImageError> {
    let (w, h, rgba) = decode_thumbhash_rgba(hash)?;
    image_from_rgba8888(w, h, false, &rgba)
}
