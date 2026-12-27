#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use lim_image::{
    AsyncImageDecoder, DecodeRequest, DecodedImageCache, ImageCacheKey, ImageError, decode,
    decode_thumbhash, decode_thumbhash_rgba, encode_thumbhash, image_from_rgba8888, sync_slot,
    thumbhash_aspect_ratio,
};
use lim_ui_core::UiEngine;
use skia_safe as sk;

fn make_gradient_rgba(width: u32, height: u32, alpha: u8) -> Vec<u8> {
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            pixels[idx] = ((x * 255) / width.max(1)) as u8;
            pixels[idx + 1] = ((y * 255) / height.max(1)) as u8;
            pixels[idx + 2] = 180;
            pixels[idx + 3] = alpha;
        }
    }
    pixels
}

fn encode_test_image(width: u32, height: u32, format: sk::EncodedImageFormat) -> sk::Data {
    let pixels = make_gradient_rgba(width, height, 255);
    let img = image_from_rgba8888(width, height, true, &pixels).expect("valid RGBA8888 image");
    img.encode(None, format, 95)
        .expect("Skia encoder must produce encoded test image")
}

#[test]
fn decode_png_and_jpeg_materialize_real_raster_pixels() {
    for format in [sk::EncodedImageFormat::PNG, sk::EncodedImageFormat::JPEG] {
        let encoded = encode_test_image(32, 24, format);
        let decoded = decode(DecodeRequest::new(encoded)).expect("decode should succeed");

        assert_eq!(decoded.original_size, sk::ISize::new(32, 24));
        assert_eq!(decoded.image.width(), 32);
        assert_eq!(decoded.image.height(), 24);
        assert_eq!(decoded.origin, sk::EncodedOrigin::TopLeft);
        assert!(
            !decoded.image.is_lazy_generated(),
            "decoded image must be eagerly materialized raster, never lazy deferred"
        );
        assert!(!decoded.image.is_texture_backed());

        // Read back a pixel to confirm real raster contents.
        let mut px = [0u8; 4];
        let info = sk::ImageInfo::new(
            (1, 1),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            sk::ColorSpace::new_srgb(),
        );
        assert!(decoded.image.read_pixels(
            &info,
            &mut px,
            4,
            (31, 23),
            sk::image::CachingHint::Disallow,
        ));
        assert!(px[0] > 180, "red gradient high at right edge: {px:?}");
        assert!(px[1] > 180, "green gradient high at bottom edge: {px:?}");
    }
}

#[test]
fn decode_target_size_scales_both_png_and_jpeg() {
    for format in [sk::EncodedImageFormat::PNG, sk::EncodedImageFormat::JPEG] {
        let encoded = encode_test_image(64, 48, format);
        let mut req = DecodeRequest::new(encoded);
        req.target_size = Some(sk::ISize::new(16, 12));

        let decoded = decode(req).expect("scaled decode should succeed");
        assert_eq!(decoded.original_size, sk::ISize::new(64, 48));
        assert_eq!(decoded.image.width(), 16);
        assert_eq!(decoded.image.height(), 12);
        assert!(!decoded.image.is_lazy_generated());
    }
}

#[test]
fn decode_subset_validates_bounds_and_codec_support() {
    let png = encode_test_image(32, 32, sk::EncodedImageFormat::PNG);

    // Empty subset must fail explicitly.
    let mut empty_sub = DecodeRequest::new(png.clone());
    empty_sub.subset = Some(sk::IRect::from_xywh(4, 4, 0, 8));
    assert!(matches!(decode(empty_sub), Err(ImageError::InvalidSubset(_))));

    // Out-of-bounds subset must fail explicitly.
    let mut oob_req = DecodeRequest::new(png.clone());
    oob_req.subset = Some(sk::IRect::from_xywh(20, 20, 20, 20));
    assert!(matches!(decode(oob_req), Err(ImageError::InvalidSubset(_))));

    // PNG does not natively support subset decoding via SkCodec; must fail explicitly.
    let mut png_sub = DecodeRequest::new(png);
    png_sub.subset = Some(sk::IRect::from_xywh(4, 4, 8, 8));
    assert!(matches!(decode(png_sub), Err(ImageError::InvalidSubset(_))));
}

#[test]
fn decode_rejects_empty_corrupted_invalid_frame_and_invalid_dimensions() {
    assert!(matches!(
        decode(DecodeRequest::new(sk::Data::new_empty())),
        Err(ImageError::EmptyInput)
    ));

    let corrupt = sk::Data::new_copy(b"definitely not a valid image stream");
    assert!(matches!(
        decode(DecodeRequest::new(corrupt)),
        Err(ImageError::DecodeFailed(_))
    ));

    let png = encode_test_image(16, 16, sk::EncodedImageFormat::PNG);
    let mut bad_frame = DecodeRequest::new(png.clone());
    bad_frame.frame_index = 1;
    assert!(matches!(decode(bad_frame), Err(ImageError::DecodeFailed(_))));

    let mut bad_target = DecodeRequest::new(png);
    bad_target.target_size = Some(sk::ISize::new(0, 10));
    assert!(matches!(
        decode(bad_target),
        Err(ImageError::InvalidDimensions(_))
    ));
}

#[test]
fn image_from_rgba8888_validates_dimensions_and_length() {
    assert!(matches!(
        image_from_rgba8888(0, 4, true, &[]),
        Err(ImageError::InvalidDimensions(_))
    ));
    assert!(matches!(
        image_from_rgba8888(4, 4, true, &[0u8; 10]),
        Err(ImageError::PixelBufferMismatch {
            expected: 64,
            actual: 10
        })
    ));

    let pixels = make_gradient_rgba(8, 6, 200);
    let img = image_from_rgba8888(8, 6, false, &pixels).expect("valid RGBA8888");
    assert_eq!(img.width(), 8);
    assert_eq!(img.height(), 6);
    assert!(!img.is_lazy_generated());
}

#[test]
fn async_decoder_publishes_revisions_and_never_publishes_cancelled_ids() {
    let mut decoder = AsyncImageDecoder::new();
    let png_a = encode_test_image(24, 24, sk::EncodedImageFormat::PNG);
    let png_b = encode_test_image(32, 16, sk::EncodedImageFormat::PNG);
    let png_c = encode_test_image(20, 20, sk::EncodedImageFormat::PNG);

    let id_a = decoder
        .submit(DecodeRequest::new(png_a), 10)
        .expect("submit A");
    let id_b = decoder
        .submit(DecodeRequest::new(png_b), 11)
        .expect("submit B");
    let id_c = decoder
        .submit(DecodeRequest::new(png_c), 12)
        .expect("submit C");

    decoder.cancel(id_b).expect("cancel B");
    assert_eq!(decoder.cancel(id_b), Err(ImageError::UnknownDecode(id_b)));
    assert_eq!(decoder.in_flight_count(), 2);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut results = Vec::new();
    while results.len() < 2 && Instant::now() < deadline {
        results.extend(decoder.poll_completed());
        std::thread::sleep(Duration::from_millis(2));
    }

    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|c| c.id != id_b));
    assert!(
        results
            .iter()
            .any(|c| c.id == id_a && c.revision == 10 && c.result.is_ok())
    );
    assert!(
        results
            .iter()
            .any(|c| c.id == id_c && c.revision == 12 && c.result.is_ok())
    );
    assert_eq!(decoder.in_flight_count(), 0);
}

#[test]
fn decoded_image_cache_enforces_lru_byte_budget_and_preserves_cpu_on_gpu_evict() {
    assert!(matches!(
        DecodedImageCache::new(0),
        Err(ImageError::InvalidCapacity(_))
    ));

    // Each 10x10 RGBA8888 image is 400 bytes; budget 800 bytes holds at most 2.
    let mut cache = DecodedImageCache::new(800).expect("valid capacity");
    let img1 = image_from_rgba8888(10, 10, true, &make_gradient_rgba(10, 10, 255)).unwrap();
    let img2 = image_from_rgba8888(10, 10, true, &make_gradient_rgba(10, 10, 255)).unwrap();
    let img3 = image_from_rgba8888(10, 10, true, &make_gradient_rgba(10, 10, 255)).unwrap();

    let key = |id: u64| ImageCacheKey {
        source_id: id,
        revision: 1,
        target_size: Some([10, 10]),
        subset: None,
        frame_index: 0,
        color_variant: 0,
    };

    assert!(cache.insert(key(1), img1));
    assert!(cache.insert(key(2), img2));
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.current_bytes(), 800);
    assert_eq!(cache.max_bytes(), 800);

    // Promote key(1) to MRU so key(2) becomes LRU.
    assert!(cache.get(&key(1)).is_some());
    assert!(cache.insert(key(3), img3));
    assert_eq!(cache.len(), 2);
    assert!(cache.peek(&key(1)).is_some());
    assert!(cache.peek(&key(2)).is_none(), "key(2) must be evicted as LRU");
    assert!(cache.peek(&key(3)).is_some());

    // Oversized image must not evict existing entries.
    let huge = image_from_rgba8888(32, 32, true, &make_gradient_rgba(32, 32, 255)).unwrap();
    assert!(!cache.insert(key(99), huge));
    assert_eq!(cache.len(), 2);

    // CPU raster images must survive GPU context loss eviction.
    assert_eq!(cache.evict_gpu_backed(), 0);
    assert_eq!(cache.len(), 2);

    assert!(cache.remove(&key(1)).is_some());
    assert_eq!(cache.current_bytes(), 400);
    cache.clear();
    assert_eq!(cache.len(), 0);
    assert_eq!(cache.current_bytes(), 0);
}

#[test]
fn thumbhash_roundtrip_aspect_ratio_and_alpha() {
    // Solid warm color with landscape 2:1 aspect ratio.
    let w = 32usize;
    let h = 16usize;
    let mut rgba = vec![0u8; w * h * 4];
    for chunk in rgba.chunks_exact_mut(4) {
        chunk[0] = 220;
        chunk[1] = 100;
        chunk[2] = 40;
        chunk[3] = 255;
    }

    let hash = encode_thumbhash(w, h, &rgba).expect("encode opaque ThumbHash");
    let ratio = thumbhash_aspect_ratio(&hash).expect("aspect ratio");
    assert!(
        (ratio - (7.0 / 4.0)).abs() < 0.05 || (ratio - 2.0).abs() < 0.35,
        "landscape aspect ratio should approximate 2.0, got {ratio}"
    );

    let (dw, dh, decoded_rgba) = decode_thumbhash_rgba(&hash).expect("decode RGBA");
    assert!(dw > dh);
    assert_eq!(decoded_rgba.len(), (dw * dh * 4) as usize);
    let center = ((dh / 2) * dw + (dw / 2)) as usize * 4;
    assert!((i16::from(decoded_rgba[center]) - 220).abs() < 20);
    assert!((i16::from(decoded_rgba[center + 1]) - 100).abs() < 20);
    assert!((i16::from(decoded_rgba[center + 2]) - 40).abs() < 20);
    assert_eq!(decoded_rgba[center + 3], 255);

    let sk_img = decode_thumbhash(&hash).expect("decode to SkImage");
    assert_eq!(sk_img.width() as u32, dw);
    assert_eq!(sk_img.height() as u32, dh);
    assert!(!sk_img.is_lazy_generated());

    // Semi-transparent portrait image.
    let mut alpha_rgba = vec![0u8; 16 * 32 * 4];
    for chunk in alpha_rgba.chunks_exact_mut(4) {
        chunk[0] = 60;
        chunk[1] = 180;
        chunk[2] = 240;
        chunk[3] = 128;
    }
    let alpha_hash = encode_thumbhash(16, 32, &alpha_rgba).expect("encode alpha ThumbHash");
    let (aw, ah, a_out) = decode_thumbhash_rgba(&alpha_hash).expect("decode alpha");
    assert!(ah > aw);
    let c = ((ah / 2) * aw + (aw / 2)) as usize * 4;
    assert!((i16::from(a_out[c + 3]) - 128).abs() < 25);

    // Invalid/truncated ThumbHash must fail explicitly.
    assert!(matches!(
        decode_thumbhash(&[1, 2, 3]),
        Err(ImageError::InvalidThumbHash(_))
    ));
    assert!(matches!(
        decode_thumbhash(&hash[..5]),
        Err(ImageError::InvalidThumbHash(_))
    ));
}

#[test]
fn sync_slot_publishes_decoded_image_to_engine() {
    let mut engine = UiEngine::new();
    let slot = engine.create_slot::<Option<sk::Image>>(None);
    let img = image_from_rgba8888(8, 8, true, &make_gradient_rgba(8, 8, 255)).unwrap();

    assert!(sync_slot(&mut engine, slot, Some(img.clone())).unwrap());
    // Writing the exact same immutable Image identity is a no-op.
    assert!(!sync_slot(&mut engine, slot, Some(img)).unwrap());
    assert!(sync_slot(&mut engine, slot, None).unwrap());
}

#[test]
fn repeated_cancellations_never_leak_and_enforce_queue_bounds() {
    use lim_image::AsyncDecoderConfig;
    let mut decoder = AsyncImageDecoder::try_new(AsyncDecoderConfig {
        max_in_flight_jobs: 4,
        max_in_flight_encoded_bytes: 1024 * 1024,
        max_pending_completions: 8,
        max_decode_memory_bytes: Some(1024 * 1024),
    })
    .expect("decoder");
    let png = encode_test_image(24, 24, sk::EncodedImageFormat::PNG);

    for i in 0..200u64 {
        let id = decoder.submit(DecodeRequest::new(png.clone()), i).expect("submit");
        let _ = decoder.cancel(id);
        let _ = decoder.poll_completed();
    }
    assert_eq!(decoder.in_flight_count(), 0);
    assert_eq!(decoder.in_flight_encoded_bytes(), 0);
}

#[test]
fn oversize_insert_preserves_existing_key_and_set_max_bytes_evicts() {
    let small = image_from_rgba8888(4, 4, true, &make_gradient_rgba(4, 4, 255)).unwrap(); // 64 bytes
    let huge = image_from_rgba8888(32, 32, true, &make_gradient_rgba(32, 32, 255)).unwrap(); // 4096 bytes
    let key = ImageCacheKey {
        source_id: 1,
        revision: 1,
        target_size: None,
        subset: None,
        frame_index: 0,
        color_variant: 0,
    };
    let mut cache = DecodedImageCache::new(512).unwrap();
    assert!(cache.insert(key, small.clone()));
    assert!(!cache.insert(key, huge));
    // Existing entry at `key` MUST be preserved untouched when oversize insert returns false!
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.peek(&key).map(|i| i.dimensions()), Some(small.dimensions()));

    // Lowering max_bytes below current_bytes immediately evicts entries.
    let evicted = cache.set_max_bytes(32).unwrap();
    assert_eq!(evicted, 1);
    assert!(cache.is_empty());
}

fn adaptive_key(source_id: u64) -> ImageCacheKey {
    ImageCacheKey {
        source_id,
        revision: 0,
        target_size: None,
        subset: None,
        frame_index: 0,
        color_variant: 0,
    }
}

#[test]
fn adaptive_cache_grows_on_demand_before_evicting_the_lru() {
    assert!(DecodedImageCache::with_growth(0, 128).is_err());
    assert!(DecodedImageCache::with_growth(128, 127).is_err());
    let mut cache = DecodedImageCache::with_growth(128, 256).unwrap();
    let tile = image_from_rgba8888(4, 4, true, &[255; 64]).unwrap();
    assert_eq!(cache.current_bytes(), 0);
    assert!(cache.insert(adaptive_key(1), tile.clone()));
    assert!(cache.insert(adaptive_key(2), tile.clone()));
    assert!(cache.insert(adaptive_key(1), tile.clone()));
    assert_eq!(
        cache.max_bytes(),
        128,
        "replacing the same size cannot grow"
    );
    assert_eq!(cache.least_recent_key(), Some(adaptive_key(2)));
    let oversized = image_from_rgba8888(9, 8, true, &[0; 288]).unwrap();
    assert!(!cache.insert(adaptive_key(2), oversized));
    assert_eq!(cache.least_recent_key(), Some(adaptive_key(2)));
    assert_eq!(cache.max_bytes(), 128);
    assert!(cache.insert(adaptive_key(3), tile.clone()));
    assert_eq!(cache.max_bytes(), 192);
    assert!(cache.insert(adaptive_key(4), tile.clone()));
    assert_eq!(cache.max_bytes(), 256);
    assert!(cache.get(&adaptive_key(2)).is_some());
    assert!(cache.insert(adaptive_key(5), tile));
    assert_eq!(cache.current_bytes(), cache.growth_limit());
    assert!(cache.peek(&adaptive_key(1)).is_none());
    assert_eq!(cache.len(), 4);
}

#[test]
fn pressure_evicts_cold_entries_and_blocks_growth_until_recovery() {
    use lim_image::ImageCachePressure::*;
    let mut cache = DecodedImageCache::with_growth(256, 512).unwrap();
    let tile = image_from_rgba8888(4, 4, true, &[255; 64]).unwrap();
    for id in 1..=8 {
        assert!(cache.insert(adaptive_key(id), tile.clone()));
    }
    assert_eq!(cache.set_pressure(Normal), 0);
    assert_eq!(cache.max_bytes(), 512);
    assert_eq!(cache.set_pressure(Reduced), 6);
    assert_eq!(cache.set_pressure(Background), 1);
    assert_eq!(cache.max_bytes(), 64);
    let active = cache.get(&adaptive_key(8)).unwrap();
    assert!(cache.insert(adaptive_key(9), tile.clone()));
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.set_pressure(Critical), 1);
    assert_eq!(cache.set_pressure(Background), 0);
    assert_eq!(cache.max_bytes(), 16);
    assert!(!cache.insert(adaptive_key(10), tile.clone()));
    assert_eq!(active.dimensions(), sk::ISize::new(4, 4));
    assert_eq!(cache.set_pressure(Normal), 0);
    assert_eq!((cache.max_bytes(), cache.current_bytes()), (256, 0));
    for id in 0..5 {
        assert!(cache.insert(adaptive_key(id), tile.clone()));
    }
    assert_eq!(cache.max_bytes(), 384);
    assert!(cache.set_max_bytes(0).is_err());
    assert_eq!(cache.set_max_bytes(64).unwrap(), 4);
    assert!(cache.insert(adaptive_key(5), tile));
    assert_eq!((cache.max_bytes(), cache.growth_limit()), (64, 64));
}
