//! Android Vulkan Route B staging importer hook for `AHardwareBuffer` / `VkImage` frames
//! (`#[cfg(all(target_os = "android", feature = "vulkan"))]`).
//!
//! Imports an external Vulkan `VkImage` (backed by `AHardwareBuffer` external memory + optional
//! YCbCr conversion) via `sk::gpu::backend_textures::make_vk` + `borrow_texture_from`, GPU-blits
//! into a reusable Skia-owned Vulkan `render_target`, signals caller-provided `BackendSemaphore`s
//! via `FlushInfo::set_signal_semaphores`, and returns an immutable Skia-owned GPU `sk::Image`
//! with a strictly distinct `unique_id()`.

#![cfg(all(target_os = "android", feature = "vulkan"))]

use lim_ui_core::skia_safe as sk;
use lim_codecs::VideoError;
use sk::gpu::{
    BackendSemaphore, Budgeted, DirectContext, FlushInfo, Protected, SurfaceOrigin, SyncCpu,
    backend_textures, images as gpu_images, surfaces as gpu_surfaces, vk,
};

use crate::ImportCapability;

/// Capability-declared Android Vulkan Route B staging importer for `AHardwareBuffer` frames.
pub struct AndroidVulkanStagingImporter {
    staging_surface: Option<sk::Surface>,
    staging_key: Option<(i32, i32, bool)>,
    context_generation: u64,
}

impl Default for AndroidVulkanStagingImporter {
    fn default() -> Self {
        Self::new()
    }
}

impl AndroidVulkanStagingImporter {
    /// Creates a new [`AndroidVulkanStagingImporter`].
    pub fn new() -> Self {
        Self {
            staging_surface: None,
            staging_key: None,
            context_generation: 0,
        }
    }

    /// Reports honest Route B Vulkan capabilities (`zero_copy: false`, `gpu_blit_owned: true`).
    #[inline]
    pub const fn capability(&self) -> ImportCapability {
        ImportCapability::android_vulkan_route_b()
    }

    /// Discards the GPU staging surface when the Vulkan device/context is lost.
    pub fn on_gpu_context_lost(&mut self) {
        self.staging_surface = None;
        self.staging_key = None;
        self.context_generation = self.context_generation.saturating_add(1);
    }

    /// Monotonic context generation incremented on [`Self::on_gpu_context_lost`].
    #[inline]
    pub fn context_generation(&self) -> u64 {
        self.context_generation
    }

    fn ensure_staging_surface(
        &mut self,
        ctx: &mut DirectContext,
        width: i32,
        height: i32,
        color_space: Option<sk::ColorSpace>,
        is_protected: bool,
    ) -> Result<&mut sk::Surface, VideoError> {
        let wanted = (width, height, is_protected);
        if self.staging_key != Some(wanted) || self.staging_surface.is_none() {
            let info = sk::ImageInfo::new(
                (width, height),
                sk::ColorType::RGBA8888,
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
                is_protected,
            )
            .ok_or_else(|| {
                VideoError::DecodeFailed(format!(
                    "failed to allocate Android Vulkan staging render_target ({width}x{height})"
                ))
            })?;
            self.staging_surface = Some(surface);
            self.staging_key = Some(wanted);
        }
        Ok(self.staging_surface.as_mut().expect("staging surface"))
    }

    /// Imports an `AHardwareBuffer`-backed Vulkan `VkImage` into an immutable Skia-owned GPU
    /// `sk::Image` via Route B staging blit, signaling `signal_semaphores` upon GPU completion so
    /// the caller can safely return the `AImage` / `AHardwareBuffer` to `AImageReader`.
    #[allow(clippy::too_many_arguments)]
    pub fn import_vk_image(
        &mut self,
        ctx: &mut DirectContext,
        vk_image_info: &vk::ImageInfo,
        width: i32,
        height: i32,
        color_space: Option<sk::ColorSpace>,
        signal_semaphores: &mut [BackendSemaphore],
    ) -> Result<sk::Image, VideoError> {
        if width <= 0 || height <= 0 {
            return Err(VideoError::InvalidConfig(
                "Android Vulkan external image width and height must be > 0",
            ));
        }

        let is_protected = vk_image_info.protected == Protected::Yes;
        let backend_tex = unsafe {
            backend_textures::make_vk(
                (width, height),
                vk_image_info,
                "lim_codecs_android_vk_ahb",
            )
        };
        let borrowed = gpu_images::borrow_texture_from(
            ctx,
            &backend_tex,
            SurfaceOrigin::TopLeft,
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            color_space.clone(),
        )
        .ok_or_else(|| {
            VideoError::DecodeFailed(
                "skia borrow_texture_from failed for Android Vulkan AHardwareBuffer image".into(),
            )
        })?;

        let staging =
            self.ensure_staging_surface(ctx, width, height, color_space, is_protected)?;
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        staging.canvas().draw_image(&borrowed, (0.0, 0.0), Some(&paint));

        let mut flush_info = FlushInfo::default();
        if !signal_semaphores.is_empty() {
            // SAFETY: `signal_semaphores` remains mutably borrowed for the entire duration of the
            // flush call below.
            unsafe {
                flush_info.set_signal_semaphores(signal_semaphores);
            }
        }
        let submitted = ctx
            .flush_surface_with_texture_state(staging, &flush_info, None)
            .map_err(|err| {
                CodecError::DecodeFailed(format!(
                    "Skia Vulkan flush_surface_with_texture_state failed: {err:?}"
                ))
            })?;
        if !signal_semaphores.is_empty() && submitted != sk::gpu::SemaphoresSubmitted::Yes {
            return Err(CodecError::DecodeFailed(
                "Skia Vulkan flush did not submit required signal_semaphores".into(),
            ));
        }
        drop(borrowed);
        drop(backend_tex);

        let snapshot = staging.image_snapshot();
        if !ctx.submit(SyncCpu::No) {
            return Err(VideoError::DecodeFailed(
                "Skia DirectContext::submit(SyncCpu::No) failed on Android Vulkan".into(),
            ));
        }
        Ok(snapshot)
    }
}
