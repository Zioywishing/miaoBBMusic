//! Real Apple Metal Route B external texture importer (`#[cfg(all(target_os = "macos", feature = "metal"))]`).
//!
//! Imports external `MTLTexture` frames (e.g. produced by `CVMetalTextureCacheCreateTextureFromImage`
//! from `CVPixelBuffer`) via:
//! 1. `sk::gpu::mtl::TextureInfo` + `sk::gpu::backend_textures::make_mtl` + `borrow_texture_from`
//! 2. GPU-to-GPU blit (`BlendMode::Src`) into a reusable Skia-owned `gpu::surfaces::render_target`
//! 3. `ctx.flush_surface` + `staging.image_snapshot()` (immutable Skia-owned GPU `sk::Image` with a
//!    strictly distinct `unique_id()`)
//! 4. `ctx.submit(SyncCpu::No)` + lightweight FIFO fence `MTLCommandBuffer` with an async
//!    `block2::RcBlock` completion handler releasing the external `CVMetalTexture` / `CVPixelBuffer`
//!    without blocking the UI thread!

#![cfg(all(target_os = "macos", feature = "metal"))]

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use block2::RcBlock;
use lim_ui_core::skia_safe as sk;
use lim_codecs::CodecError;
use metal::foreign_types::ForeignTypeRef;
use objc2::msg_send;
use objc2::runtime::AnyObject;
use sk::gpu::{
    Budgeted, DirectContext, Mipmapped, SurfaceOrigin, SyncCpu, backend_textures,
    images as gpu_images, mtl, surfaces as gpu_surfaces,
};

use crate::ImportCapability;
use crate::native_apple::{CvMetalTextureCacheBridge, OwnedCvPixelBuffer};

/// Receipt returned by [`MetalExternalTextureImporter`] holding the lightweight FIFO fence
/// `MTLCommandBuffer` committed after Skia's GPU blit.
///
/// Dropping the receipt does **not** block; the attached `block2::RcBlock` completion handler still
/// fires asynchronously on Metal's completion thread. Call [`Self::wait_until_completed`] only in
/// deterministic tests or explicit shutdown barriers.
pub struct MetalImportReceipt {
    fence_cb: metal::CommandBuffer,
}

impl MetalImportReceipt {
    /// Blocks until the FIFO fence `MTLCommandBuffer` completes and its release callback has fired.
    pub fn wait_until_completed(&self) {
        self.fence_cb.wait_until_completed();
    }
}

/// Verified Route B Apple Metal external texture importer.
///
/// Owns a reusable Skia Metal `render_target` staging surface and tracks active GPU-in-flight
/// external texture release handlers.
pub struct MetalExternalTextureImporter {
    staging_surface: Option<sk::Surface>,
    staging_key: Option<(i32, i32, sk::ColorType, Option<u32>)>,
    context_generation: u64,
    in_flight_releases: Arc<AtomicUsize>,
}

impl Default for MetalExternalTextureImporter {
    fn default() -> Self {
        Self::new()
    }
}

impl MetalExternalTextureImporter {
    /// Creates a new [`MetalExternalTextureImporter`].
    pub fn new() -> Self {
        Self {
            staging_surface: None,
            staging_key: None,
            context_generation: 0,
            in_flight_releases: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Reports honest Route B capability flags (`zero_copy: false`, `gpu_blit_owned: true`).
    #[inline]
    pub const fn capability(&self) -> ImportCapability {
        ImportCapability::apple_route_b()
    }

    /// Number of external textures currently awaiting asynchronous Metal GPU completion before
    /// release.
    #[inline]
    pub fn in_flight_release_count(&self) -> usize {
        self.in_flight_releases.load(Ordering::Acquire)
    }

    /// Monotonic GPU context generation incremented by [`Self::on_gpu_context_lost`].
    #[inline]
    pub fn context_generation(&self) -> u64 {
        self.context_generation
    }

    /// Discards the GPU staging surface after a GPU context loss so the next import recreates it
    /// cleanly on the new `DirectContext`.
    pub fn on_gpu_context_lost(&mut self) {
        self.staging_surface = None;
        self.staging_key = None;
        self.context_generation = self.context_generation.saturating_add(1);
    }

    fn ensure_staging_surface(
        &mut self,
        ctx: &mut DirectContext,
        width: i32,
        height: i32,
        color_type: sk::ColorType,
        color_space: Option<sk::ColorSpace>,
    ) -> Result<&mut sk::Surface, CodecError> {
        let cs_tag = color_space.as_ref().map(|cs| {
            let mut h = 0x811c_9dc5u32;
            for b in cs.serialize().as_bytes() {
                h ^= u32::from(*b);
                h = h.wrapping_mul(0x0100_0193);
            }
            h
        });
        let wanted = (width, height, color_type, cs_tag);
        if self.staging_key != Some(wanted) || self.staging_surface.is_none() {
            let info = sk::ImageInfo::new(
                (width, height),
                color_type,
                sk::AlphaType::Premul,
                color_space,
            );
            let surface = gpu_surfaces::render_target(
                ctx,
                Budgeted::Yes,
                &info,
                None,
                SurfaceOrigin::TopLeft,
                None,
                false,
                false,
            )
            .ok_or_else(|| {
                CodecError::DecodeFailed(format!(
                    "failed to allocate Metal staging render_target ({width}x{height})"
                ))
            })?;
            self.staging_surface = Some(surface);
            self.staging_key = Some(wanted);
        }
        Ok(self.staging_surface.as_mut().expect("staging surface"))
    }

    /// Imports an external `MTLTexture` into an immutable, Skia-owned GPU `sk::Image` via verified
    /// Route B (zero CPU readback, distinct `unique_id()`, async `block2::RcBlock` release).
    ///
    /// `queue` **MUST** be the exact same `MTLCommandQueue` passed to
    /// `skia_safe::gpu::mtl::BackendContext::new` so the FIFO fence `MTLCommandBuffer` executes
    /// strictly after Skia's GPU-to-GPU blit completes.
    #[allow(clippy::too_many_arguments)]
    pub fn import_mtl_texture<F>(
        &mut self,
        ctx: &mut DirectContext,
        queue: &metal::CommandQueueRef,
        external_tex: &metal::TextureRef,
        width: i32,
        height: i32,
        color_type: sk::ColorType,
        color_space: Option<sk::ColorSpace>,
        on_gpu_release: F,
    ) -> Result<(sk::Image, MetalImportReceipt), CodecError>
    where
        F: FnOnce() + Send + 'static,
    {
        if width <= 0 || height <= 0 {
            return Err(CodecError::InvalidConfig(
                "external Metal texture width and height must be > 0",
            ));
        }

        // 1. Temporarily borrow the external MTLTexture into Skia.
        let mtl_info = unsafe { mtl::TextureInfo::new(external_tex.as_ptr() as *const c_void) };
        let backend_tex = unsafe {
            backend_textures::make_mtl(
                (width, height),
                Mipmapped::No,
                &mtl_info,
                "lim_codecs_apple_external",
            )
        };
        let borrowed = gpu_images::borrow_texture_from(
            ctx,
            &backend_tex,
            SurfaceOrigin::TopLeft,
            color_type,
            sk::AlphaType::Premul,
            color_space.clone(),
        )
        .ok_or_else(|| {
            CodecError::DecodeFailed("skia borrow_texture_from failed for Metal texture".into())
        })?;

        // 2. GPU-to-GPU blit into our reusable Skia-owned staging surface.
        let staging =
            self.ensure_staging_surface(ctx, width, height, color_type, color_space)?;
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        staging.canvas().draw_image(&borrowed, (0.0, 0.0), Some(&paint));

        // 3. Flush staging surface NOW so Skia encodes the Metal blit referencing `borrowed`.
        ctx.flush_surface(staging).map_err(|err| {
            CodecError::DecodeFailed(format!("Skia flush_surface failed on Metal staging: {err:?}"))
        })?;

        // 4. Drop temporary borrowed handle before taking immutable Skia-owned GPU snapshot.
        drop(borrowed);
        drop(backend_tex);
        let snapshot = staging.image_snapshot();

        // 5. Submit Skia's Metal command buffer asynchronously (ZERO SyncCpu::Yes stall!).
        if !ctx.submit(SyncCpu::No) {
            return Err(CodecError::DecodeFailed(
                "Skia DirectContext::submit(SyncCpu::No) failed".into(),
            ));
        }

        // 6. Enqueue a lightweight FIFO fence MTLCommandBuffer on the SAME MTLCommandQueue and
        //    attach a `block2::RcBlock` completion handler to release external resources safely.
        let fence_cb_ref = queue.new_command_buffer();
        let fence_cb = fence_cb_ref.to_owned();

        let in_flight = Arc::clone(&self.in_flight_releases);
        in_flight.fetch_add(1, Ordering::AcqRel);
        let callback = Mutex::new(Some(on_gpu_release));
        let block = RcBlock::new(move |_cb: *mut c_void| {
            if let Ok(mut guard) = callback.lock()
                && let Some(release_fn) = guard.take()
            {
                release_fn();
            }
            in_flight.fetch_sub(1, Ordering::AcqRel);
        });

        unsafe {
            let cb_obj = &*(fence_cb.as_ptr() as *const AnyObject);
            let _: () = msg_send![cb_obj, addCompletedHandler: &*block];
        }
        fence_cb.commit();

        Ok((snapshot, MetalImportReceipt { fence_cb }))
    }

    /// Convenience end-to-end Route B helper mapping a CoreVideo [`OwnedCvPixelBuffer`] through
    /// [`CvMetalTextureCacheBridge`] into a Skia-owned GPU `sk::Image` and releasing the
    /// `CVMetalTexture` + `CVPixelBuffer` automatically inside the async Metal completion block.
    pub fn import_cv_pixel_buffer(
        &mut self,
        ctx: &mut DirectContext,
        queue: &metal::CommandQueueRef,
        cache: &CvMetalTextureCacheBridge,
        pixel_buffer: &OwnedCvPixelBuffer,
        color_space: Option<sk::ColorSpace>,
    ) -> Result<(sk::Image, MetalImportReceipt), CodecError> {
        let width = i32::try_from(pixel_buffer.width())
            .map_err(|_| CodecError::InvalidConfig("CVPixelBuffer width exceeds i32::MAX"))?;
        let height = i32::try_from(pixel_buffer.height())
            .map_err(|_| CodecError::InvalidConfig("CVPixelBuffer height exceeds i32::MAX"))?;

        let cv_mtl_tex = cache.create_bgra_texture(pixel_buffer)?;
        let mtl_tex_owned = cv_mtl_tex.mtl_texture_ref()?.to_owned();
        let mtl_tex_for_release = mtl_tex_owned.clone();

        self.import_mtl_texture(
            ctx,
            queue,
            &mtl_tex_owned,
            width,
            height,
            sk::ColorType::BGRA8888,
            color_space,
            move || {
                // Keep both `OwnedCvMetalTexture` (which retains `OwnedCvPixelBuffer`) and
                // `mtl_tex_for_release` alive until Metal finishes executing Skia's blit, then drop!
                drop(mtl_tex_for_release);
                drop(cv_mtl_tex);
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    use lim_ui_core::{
        Background, BoundsPolicy, DrawOp, ImageSource, RepaintRegion, ReplayRequest, UiEngine,
        ViewportId, VisualSpec,
        taffy::prelude::{Position, Size, Style, length},
    };
    use lim_codecs::{
        FrameInfo, MediaCommand, MediaTime, PlaybackController, VideoColorInfo, VideoOutput,
        publish_frame_to_slot,
    };
    use metal::{
        Device, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize, MTLStorageMode, MTLTextureUsage,
        TextureDescriptor,
    };
    use metal::foreign_types::ForeignType;
    use sk::gpu::direct_contexts;

    use crate::{AppleVideoFrame, AppleVideoOutput};

    fn make_metal_context() -> (Device, metal::CommandQueue, DirectContext) {
        let device = Device::system_default().expect("macOS Metal system default device");
        let queue = device.new_command_queue();
        let backend_ctx = unsafe {
            mtl::BackendContext::new(
                device.as_ptr() as *const c_void,
                queue.as_ptr() as *const c_void,
            )
        };
        let direct_ctx =
            direct_contexts::make_metal(&backend_ctx, None).expect("make_metal DirectContext");
        (device, queue, direct_ctx)
    }

    fn make_solid_bgra(width: usize, height: usize, r: u8, g: u8, b: u8) -> Vec<u8> {
        let mut out = vec![0u8; width * height * 4];
        for px in out.chunks_exact_mut(4) {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = 255;
        }
        out
    }

    fn create_mtl_texture(
        device: &Device,
        width: u64,
        height: u64,
        bgra: &[u8],
    ) -> metal::Texture {
        let desc = TextureDescriptor::new();
        desc.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
        desc.set_width(width);
        desc.set_height(height);
        desc.set_storage_mode(MTLStorageMode::Shared);
        desc.set_usage(MTLTextureUsage::ShaderRead);

        let tex = device.new_texture(&desc);
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width,
                height,
                depth: 1,
            },
        };
        tex.replace_region(region, 0, bgra.as_ptr() as *const c_void, width * 4);
        tex
    }

    fn read_surface_rgba(ctx: &mut DirectContext, surface: &mut sk::Surface) -> Vec<u8> {
        ctx.flush_and_submit_surface(surface, SyncCpu::Yes)
            .expect("flush_and_submit_surface");
        let info = sk::ImageInfo::new(
            (surface.width(), surface.height()),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let row_bytes = (surface.width() as usize) * 4;
        let mut pixels = vec![0u8; row_bytes * (surface.height() as usize)];
        assert!(surface.read_pixels(&info, &mut pixels, row_bytes, (0, 0)));
        pixels
    }

    #[test]
    fn metal_route_b_import_survives_source_overwrite_and_renders_via_ui_engine_slot() {
        let (device, queue, mut ctx) = make_metal_context();
        let mut importer = MetalExternalTextureImporter::new();
        assert!(!importer.capability().zero_copy);
        assert!(importer.capability().gpu_blit_owned);

        let w = 64i32;
        let h = 64i32;

        // Frame 1 external MTLTexture: solid warm amber (R=220, G=140, B=40).
        let frame1_bgra = make_solid_bgra(w as usize, h as usize, 220, 140, 40);
        let ext_tex = create_mtl_texture(&device, w as u64, h as u64, &frame1_bgra);

        let released_1 = Arc::new(AtomicBool::new(false));
        let released_1_flag = Arc::clone(&released_1);
        let (img1, receipt1) = importer
            .import_mtl_texture(
                &mut ctx,
                &queue,
                &ext_tex,
                w,
                h,
                sk::ColorType::BGRA8888,
                None,
                move || {
                    released_1_flag.store(true, Ordering::Release);
                },
            )
            .expect("import frame 1 via Metal Route B");
        assert!(img1.is_texture_backed(), "imported frame 1 must be GPU-backed");
        receipt1.wait_until_completed();
        assert!(
            released_1.load(Ordering::Acquire),
            "block2::RcBlock completion handler must fire after GPU blit"
        );
        assert_eq!(importer.in_flight_release_count(), 0);

        // Overwrite the SAME external MTLTexture in-place (simulating CVPixelBuffer pool reuse)
        // with Frame 2 cyan (R=30, G=190, B=240), then import Frame 2 and DROP `ext_tex`!
        let frame2_bgra = make_solid_bgra(w as usize, h as usize, 30, 190, 240);
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width: w as u64,
                height: h as u64,
                depth: 1,
            },
        };
        ext_tex.replace_region(
            region,
            0,
            frame2_bgra.as_ptr() as *const c_void,
            (w * 4) as u64,
        );

        let released_2 = Arc::new(AtomicBool::new(false));
        let released_2_flag = Arc::clone(&released_2);
        let (img2, receipt2) = importer
            .import_mtl_texture(
                &mut ctx,
                &queue,
                &ext_tex,
                w,
                h,
                sk::ColorType::BGRA8888,
                None,
                move || {
                    released_2_flag.store(true, Ordering::Release);
                },
            )
            .expect("import frame 2 via Metal Route B");
        receipt2.wait_until_completed();
        assert!(released_2.load(Ordering::Acquire));
        assert_eq!(importer.in_flight_release_count(), 0);

        // Completely drop the external MTLTexture: img1 & img2 MUST stay intact!
        drop(ext_tex);
        assert_ne!(
            img1.unique_id(),
            img2.unique_id(),
            "Route B snapshots MUST have strictly distinct unique_id()s for Slot<Option<sk::Image>>"
        );

        // Feed both frames through AppleVideoOutput -> lim-ui-core Slot<Option<sk::Image>> ->
        // Metal GPU render target and verify exact pixels!
        let mut output = AppleVideoOutput::new();
        let tex_id = output.primary_texture_id();
        output.on_command(MediaCommand::Play).unwrap();
        let epoch = output.controller().stream_epoch();

        let f1_info = FrameInfo {
            stream_epoch: epoch,
            serial: 1,
            pts: MediaTime::new(0, 24).unwrap(),
            duration: Some(MediaTime::new(1, 24).unwrap()),
            coded_size: [w as u32, h as u32],
            display_size: [w as u32, h as u32],
            color: VideoColorInfo::srgb_full(),
        };
        let f2_info = FrameInfo {
            serial: 2,
            pts: MediaTime::new(1, 24).unwrap(),
            ..f1_info
        };

        output
            .submit_imported_frame(
                tex_id,
                AppleVideoFrame {
                    info: f1_info,
                    image: img1,
                    is_gpu_backed: true,
                },
            )
            .unwrap();
        output
            .submit_imported_frame(
                tex_id,
                AppleVideoFrame {
                    info: f2_info,
                    image: img2,
                    is_gpu_backed: true,
                },
            )
            .unwrap();

        let mut engine = UiEngine::new();
        let vp = ViewportId(1);
        let root = engine
            .create_viewport(
                vp,
                sk::Size::new(w as f32, h as f32),
                1.0,
                Style {
                    size: Size {
                        width: length(w as f32),
                        height: length(h as f32),
                    },
                    ..Default::default()
                },
            )
            .unwrap();
        let video_slot = engine.create_slot::<Option<sk::Image>>(None);
        let video_node = engine
            .create_node(
                vp,
                Style {
                    position: Position::Absolute,
                    size: Size {
                        width: length(w as f32),
                        height: length(h as f32),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    content: vec![DrawOp::Image {
                        image: ImageSource::Slot(video_slot),
                        src: None,
                        dst: None,
                        sampling: sk::SamplingOptions::default(),
                        paint: None,
                        bounds: BoundsPolicy::Envelope(sk::Rect::from_wh(w as f32, h as f32)),
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        engine.append_child(root, video_node).unwrap();

        let rt_info = sk::ImageInfo::new((w, h), sk::ColorType::BGRA8888, sk::AlphaType::Premul, None);
        let mut target_surface = gpu_surfaces::render_target(
            &mut ctx,
            Budgeted::No,
            &rt_info,
            None,
            SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
        .expect("Metal target surface");

        let mut pub_ctrl = PlaybackController::new();
        pub_ctrl.apply_command(MediaCommand::Play).unwrap();

        // Render Frame 1 via lim-ui-core Slot.
        let acq1 = output
            .acquire_frame(MediaTime::new(0, 24).unwrap())
            .unwrap()
            .expect("acquired frame 1");
        assert!(publish_frame_to_slot(&mut pub_ctrl, &mut engine, video_slot, &acq1.info, acq1.image).unwrap());
        let prepared1 = engine.prepare_frame(vp).unwrap();
        prepared1
            .replay_frame(
                target_surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color::BLACK.into()),
                },
            )
            .unwrap();
        prepared1.commit_frame();
        let px1 = read_surface_rgba(&mut ctx, &mut target_surface);
        assert_eq!(
            &px1[0..4],
            &[220, 140, 40, 255],
            "Frame 1 must retain intact amber pixels even after external MTLTexture overwrite & drop"
        );

        // Render Frame 2 via lim-ui-core Slot.
        let acq2 = output
            .acquire_frame(MediaTime::new(1, 24).unwrap())
            .unwrap()
            .expect("acquired frame 2");
        assert!(publish_frame_to_slot(&mut pub_ctrl, &mut engine, video_slot, &acq2.info, acq2.image).unwrap());
        let prepared2 = engine.prepare_frame(vp).unwrap();
        prepared2
            .replay_frame(
                target_surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color::BLACK.into()),
                },
            )
            .unwrap();
        prepared2.commit_frame();
        let px2 = read_surface_rgba(&mut ctx, &mut target_surface);
        assert_eq!(
            &px2[0..4],
            &[30, 190, 240, 255],
            "Frame 2 must render crisp cyan pixels through lim-ui-core unified Slot"
        );
    }

    #[test]
    fn cv_pixel_buffer_through_cv_metal_texture_cache_and_route_b() {
        let (device, queue, mut ctx) = make_metal_context();
        let cache = CvMetalTextureCacheBridge::from_metal_device(&device)
            .expect("create real CVMetalTextureCache");
        let mut importer = MetalExternalTextureImporter::new();

        let mut pb = OwnedCvPixelBuffer::new_metal_compatible_bgra(32, 32)
            .expect("create Metal-compatible CVPixelBuffer");
        let bgra = make_solid_bgra(32, 32, 180, 60, 210);
        pb.write_bgra_pixels(&bgra).unwrap();

        let (img, receipt) = importer
            .import_cv_pixel_buffer(&mut ctx, &queue, &cache, &pb, None)
            .expect("import CVPixelBuffer via CVMetalTextureCache + Metal Route B");
        receipt.wait_until_completed();
        drop(pb);
        cache.flush();

        assert!(img.is_texture_backed());
        assert_eq!(importer.in_flight_release_count(), 0);

        let rt_info = sk::ImageInfo::new((32, 32), sk::ColorType::BGRA8888, sk::AlphaType::Premul, None);
        let mut surface = gpu_surfaces::render_target(
            &mut ctx,
            Budgeted::No,
            &rt_info,
            None,
            SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
        .unwrap();
        surface.canvas().draw_image(&img, (0.0, 0.0), None);
        let rgba = read_surface_rgba(&mut ctx, &mut surface);
        assert_eq!(&rgba[0..4], &[180, 60, 210, 255]);
    }
}
