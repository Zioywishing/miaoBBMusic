//! Narrowly scoped, lifetime-bound host GPU renderer access for external texture importers
//! (e.g. hardware video decode Route B blits) with zero dependency from `lim-host` on media
//! plugins and zero possibility of escaping the host callback scope.

#![forbid(unsafe_code)]

use std::marker::PhantomData;

use lim_ui_core::skia_safe as sk;

/// Scoped borrow of the active host renderer backend passed into [`crate::HostApp::on_gpu_import`]
/// immediately before `UiEngine::prepare_frame`.
///
/// Lifetime `'a` guarantees that neither application code nor script bindings can retain the
/// underlying Skia `DirectContext` or native GPU command queue past the host callback.
pub enum GpuImportContext<'a> {
    /// Headless / software raster host with no hardware GPU context.
    Raster {
        /// Current host GPU generation (`0` for pure raster).
        gpu_generation: u64,
        /// Ties `Raster` to the callback scope lifetime `'a` on feature sets without GPU variants.
        _scope: PhantomData<&'a mut ()>,
    },
    /// macOS Metal GPU context borrowed strictly on the UI owner thread.
    #[cfg(all(target_os = "macos", feature = "macos-metal"))]
    Metal {
        /// Active Skia Metal `DirectContext` owned by `MetalSurfaceDriver`.
        direct_context: &'a mut sk::gpu::DirectContext,
        /// Exact `metal::CommandQueue` used to construct `direct_context` (required for GPU-to-GPU
        /// Route B blit completion synchronization without `SyncCpu::Yes`).
        command_queue: &'a metal::CommandQueue,
        /// Current host GPU generation.
        gpu_generation: u64,
    },
    /// Android GLES3 GPU context current on the calling GL owner thread.
    #[cfg(all(target_os = "android", feature = "android-gl"))]
    AndroidGl {
        /// Active Skia Ganesh GL `DirectContext`.
        direct_context: &'a mut sk::gpu::DirectContext,
        /// Current host GPU generation.
        gpu_generation: u64,
    },
    /// Android Vulkan GPU context owned by the Vulkan host.
    #[cfg(all(target_os = "android", feature = "android-vulkan"))]
    AndroidVulkan {
        /// Active Skia Ganesh Vulkan `DirectContext`.
        direct_context: &'a mut sk::gpu::DirectContext,
        /// Current host GPU generation.
        gpu_generation: u64,
    },
    /// Web Emscripten WebGL2 GPU context current on the calling browser thread.
    #[cfg(all(target_os = "emscripten", feature = "web-gl"))]
    WebGl {
        /// Active Skia Ganesh GL `DirectContext`.
        direct_context: &'a mut sk::gpu::DirectContext,
        /// Current host GPU generation.
        gpu_generation: u64,
    },
}

impl<'a> GpuImportContext<'a> {
    /// Constructs a scoped raster (CPU-only) [`GpuImportContext`].
    #[inline]
    #[must_use]
    pub const fn raster(gpu_generation: u64) -> Self {
        Self::Raster {
            gpu_generation,
            _scope: PhantomData,
        }
    }

    /// Returns the active host GPU context generation.
    #[inline]
    #[must_use]
    pub fn gpu_generation(&self) -> u64 {
        match self {
            Self::Raster { gpu_generation, .. } => *gpu_generation,
            #[cfg(all(target_os = "macos", feature = "macos-metal"))]
            Self::Metal { gpu_generation, .. } => *gpu_generation,
            #[cfg(all(target_os = "android", feature = "android-gl"))]
            Self::AndroidGl { gpu_generation, .. } => *gpu_generation,
            #[cfg(all(target_os = "android", feature = "android-vulkan"))]
            Self::AndroidVulkan { gpu_generation, .. } => *gpu_generation,
            #[cfg(all(target_os = "emscripten", feature = "web-gl"))]
            Self::WebGl { gpu_generation, .. } => *gpu_generation,
        }
    }

    /// Returns `true` when backed by a real hardware GPU `DirectContext`.
    #[inline]
    #[must_use]
    pub fn is_hardware(&self) -> bool {
        !matches!(self, Self::Raster { .. })
    }

    /// Borrows the active Skia `DirectContext` when backed by a hardware GPU.
    #[inline]
    #[must_use]
    pub fn direct_context_mut(&mut self) -> Option<&mut sk::gpu::DirectContext> {
        match self {
            Self::Raster { .. } => None,
            #[cfg(all(target_os = "macos", feature = "macos-metal"))]
            Self::Metal { direct_context, .. } => Some(direct_context),
            #[cfg(all(target_os = "android", feature = "android-gl"))]
            Self::AndroidGl { direct_context, .. } => Some(direct_context),
            #[cfg(all(target_os = "android", feature = "android-vulkan"))]
            Self::AndroidVulkan { direct_context, .. } => Some(direct_context),
            #[cfg(all(target_os = "emscripten", feature = "web-gl"))]
            Self::WebGl { direct_context, .. } => Some(direct_context),
        }
    }
}
