//! Android GLES Route B external texture importer (`#[cfg(all(target_os = "android", feature = "gl"))]`).
//!
//! Imports an Android GLES texture (populated by `SurfaceTexture.updateTexImage()` on the owning
//! EGL thread) + its 4x4 `SurfaceTexture.getTransformMatrix()` via `borrow_texture_from`, GPU-blits
//! into a reusable Skia-owned `gpu::surfaces::render_target`, flushes, and takes
//! `staging.image_snapshot()` with a strictly distinct `unique_id()`.

#![cfg(all(target_os = "android", feature = "gl"))]

use lim_ui_core::skia_safe as sk;
use lim_codecs::CodecError;
use sk::gpu::{
    Budgeted, DirectContext, Mipmapped, Protected, SurfaceOrigin, SyncCpu, backend_textures, gl,
    images as gpu_images, surfaces as gpu_surfaces,
};

use crate::{ImportCapability, surface_texture_matrix_to_skia};

/// `GL_TEXTURE_2D` (`0x0DE1`).
pub const GL_TEXTURE_2D: gl::Enum = 0x0DE1;
/// `GL_TEXTURE_EXTERNAL_OES` (`0x8D65`) used by Android `SurfaceTexture`.
pub const GL_TEXTURE_EXTERNAL_OES: gl::Enum = 0x8D65;
/// `GL_RGBA8` (`0x8058`).
pub const GL_RGBA8: gl::Enum = 0x8058;

/// Verified Route B Android GLES external texture importer.
pub struct AndroidGlTextureImporter {
    staging_surface: Option<sk::Surface>,
    staging_key: Option<(i32, i32, bool)>,
    context_generation: u64,
}

impl Default for AndroidGlTextureImporter {
    fn default() -> Self {
        Self::new()
    }
}

impl AndroidGlTextureImporter {
    /// Creates a new [`AndroidGlTextureImporter`].
    pub fn new() -> Self {
        Self {
            staging_surface: None,
            staging_key: None,
            context_generation: 0,
        }
    }

    /// Reports honest Route B GLES capabilities (`zero_copy: false`, `gpu_blit_owned: true`).
    #[inline]
    pub const fn capability(&self) -> ImportCapability {
        ImportCapability::android_gles_route_b()
    }

    /// Discards the GPU staging surface when the Android EGL context is lost.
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
    ) -> Result<&mut sk::Surface, CodecError> {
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
                CodecError::DecodeFailed(format!(
                    "failed to allocate Android GL staging render_target ({width}x{height})"
                ))
            })?;
            self.staging_surface = Some(surface);
            self.staging_key = Some(wanted);
        }
        Ok(self.staging_surface.as_mut().expect("staging surface"))
    }

    /// Imports an Android GLES texture + 4x4 `SurfaceTexture.getTransformMatrix()` into a Skia-owned
    /// immutable GPU `sk::Image` with a strictly distinct `unique_id()`.
    ///
    /// **Caller GPU Synchronization Contract**: Must run on the EGL context thread that owns
    /// `texture_id` right after `SurfaceTexture.updateTexImage()`. After this returns, insert a
    /// `glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0)` (or wait via `glClientWaitSync`) before
    /// updating/recycling the same external texture again.
    #[allow(clippy::too_many_arguments)]
    pub fn import_gl_texture(
        &mut self,
        ctx: &mut DirectContext,
        texture_id: gl::Enum,
        target: gl::Enum,
        format: gl::Enum,
        width: i32,
        height: i32,
        transform_matrix: [f32; 16],
        color_space: Option<sk::ColorSpace>,
        is_protected: bool,
    ) -> Result<sk::Image, CodecError> {
        if width <= 0 || height <= 0 {
            return Err(CodecError::InvalidConfig(
                "Android GL external texture width and height must be > 0",
            ));
        }
        if texture_id == 0 {
            return Err(CodecError::InvalidConfig("Android GL texture_id must be != 0"));
        }

        let gl_info = gl::TextureInfo {
            target,
            id: texture_id,
            format,
            protected: if is_protected {
                Protected::Yes
            } else {
                Protected::No
            },
        };
        let backend_tex = unsafe {
            backend_textures::make_gl(
                (width, height),
                Mipmapped::No,
                gl_info,
                "lim_codecs_android_gl_ext",
            )
        };
        let borrowed = gpu_images::borrow_texture_from(
            ctx,
            &backend_tex,
            SurfaceOrigin::BottomLeft,
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            color_space.clone(),
        )
        .ok_or_else(|| {
            CodecError::DecodeFailed("skia borrow_texture_from failed for Android GL texture".into())
        })?;

        let mat = surface_texture_matrix_to_skia(&transform_matrix, width as f32, height as f32);
        let staging =
            self.ensure_staging_surface(ctx, width, height, color_space, is_protected)?;
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);

        let canvas = staging.canvas();
        canvas.save();
        canvas.concat(&mat);
        canvas.draw_image(&borrowed, (0.0, 0.0), Some(&paint));
        canvas.restore();

        ctx.flush_surface(staging).map_err(|err| {
            CodecError::DecodeFailed(format!(
                "Skia flush_surface failed on Android GL staging: {err:?}"
            ))
        })?;
        drop(borrowed);
        drop(backend_tex);

        let snapshot = staging.image_snapshot();
        if !ctx.submit(SyncCpu::No) {
            return Err(CodecError::DecodeFailed(
                "Skia DirectContext::submit(SyncCpu::No) failed on Android GL".into(),
            ));
        }
        Ok(snapshot)
    }
}
