//! WebGL2 Route B external texture importer (`#[cfg(all(target_os = "emscripten", feature = "gl"))]`).
//!
//! Imports a WebGL2 `GL_TEXTURE_2D` (populated in `shells/web/` via
//! `gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, videoOrVideoFrame)`) via
//! `borrow_texture_from`, GPU-blits into a reusable Skia-owned `gpu::surfaces::render_target`,
//! flushes + submits (`glFlush`), captures `staging.image_snapshot()` with a strictly distinct
//! `unique_id()`, and unconditionally fires `on_frame_released` so JavaScript always calls
//! `videoFrame.close()`.

#![cfg(all(target_os = "emscripten", feature = "gl"))]

use lim_ui_core::skia_safe as sk;
use lim_codecs::CodecError;
use sk::gpu::{
    Budgeted, DirectContext, Mipmapped, Protected, SurfaceOrigin, SyncCpu, backend_textures, gl,
    images as gpu_images, surfaces as gpu_surfaces,
};

use crate::{CORS_TAINTED_REASON, ImportCapability};

/// `GL_TEXTURE_2D` (`0x0DE1`).
pub const GL_TEXTURE_2D: gl::Enum = 0x0DE1;
/// `GL_RGBA8` (`0x8058`).
pub const GL_RGBA8: gl::Enum = 0x8058;

struct ReleaseOnDrop<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Drop for ReleaseOnDrop<F> {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

/// Verified Route B WebGL2 external texture importer.
pub struct WebGlTextureImporter {
    staging_surface: Option<sk::Surface>,
    staging_key: Option<(i32, i32)>,
    context_generation: u64,
}

impl Default for WebGlTextureImporter {
    fn default() -> Self {
        Self::new()
    }
}

impl WebGlTextureImporter {
    /// Creates a new [`WebGlTextureImporter`].
    pub fn new() -> Self {
        Self {
            staging_surface: None,
            staging_key: None,
            context_generation: 0,
        }
    }

    /// Reports honest Route B WebGL2 capabilities (`zero_copy: false`, `gpu_blit_owned: true`).
    #[inline]
    pub const fn capability(&self) -> ImportCapability {
        ImportCapability::web_webgl2_route_b()
    }

    /// Discards the GPU staging surface upon `webglcontextlost`.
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
    ) -> Result<&mut sk::Surface, CodecError> {
        let wanted = (width, height);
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
                false,
            )
            .ok_or_else(|| {
                CodecError::DecodeFailed(format!(
                    "failed to allocate WebGL2 staging render_target ({width}x{height})"
                ))
            })?;
            self.staging_surface = Some(surface);
            self.staging_key = Some(wanted);
        }
        Ok(self.staging_surface.as_mut().expect("staging surface"))
    }

    /// Imports a WebGL2 `GL_TEXTURE_2D` (populated via `texImage2D` from `HTMLVideoElement` or
    /// `WebCodecs VideoFrame`) into an immutable Skia-owned GPU `sk::Image` with a strictly
    /// distinct `unique_id()`.
    ///
    /// Guarantees `on_frame_released` executes on BOTH success (after `flush_surface` +
    /// `submit(SyncCpu::No)`) and error paths so `shells/web/` always calls `videoFrame.close()`.
    #[allow(clippy::too_many_arguments)]
    pub fn import_webgl_texture<F>(
        &mut self,
        ctx: &mut DirectContext,
        texture_id: gl::Enum,
        format: gl::Enum,
        width: i32,
        height: i32,
        cors_tainted: bool,
        color_space: Option<sk::ColorSpace>,
        on_frame_released: F,
    ) -> Result<sk::Image, CodecError>
    where
        F: FnOnce(),
    {
        let _release_guard = ReleaseOnDrop(Some(on_frame_released));

        if cors_tainted {
            return Err(CodecError::Unsupported(CORS_TAINTED_REASON));
        }
        if width <= 0 || height <= 0 {
            return Err(CodecError::InvalidConfig(
                "WebGL2 external texture width and height must be > 0",
            ));
        }
        if texture_id == 0 {
            return Err(CodecError::InvalidConfig("WebGL2 texture_id must be != 0"));
        }

        let gl_info = gl::TextureInfo {
            target: GL_TEXTURE_2D,
            id: texture_id,
            format,
            protected: Protected::No,
        };
        let backend_tex = unsafe {
            backend_textures::make_gl(
                (width, height),
                Mipmapped::No,
                gl_info,
                "lim_codecs_web_gl2_ext",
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
            CodecError::DecodeFailed("skia borrow_texture_from failed for WebGL2 texture".into())
        })?;

        let staging = self.ensure_staging_surface(ctx, width, height, color_space)?;
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        staging.canvas().draw_image(&borrowed, (0.0, 0.0), Some(&paint));

        ctx.flush_surface(staging).map_err(|err| {
            CodecError::DecodeFailed(format!(
                "Skia flush_surface failed on WebGL2 staging: {err:?}"
            ))
        })?;
        drop(borrowed);
        drop(backend_tex);

        let snapshot = staging.image_snapshot();
        if !ctx.submit(SyncCpu::No) {
            return Err(CodecError::DecodeFailed(
                "Skia DirectContext::submit(SyncCpu::No) failed on WebGL2".into(),
            ));
        }
        // `_release_guard` drops here, invoking `on_frame_released` so JS executes `VideoFrame.close()`.
        Ok(snapshot)
    }
}
