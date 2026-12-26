//! Multi-buffer CPU raster `HeadlessHost` with exact swapchain `buffer_age` and failure injection.

#![forbid(unsafe_code)]

use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk};

use crate::pump::{FramePump, RenderSurface, SurfaceTarget};
use crate::types::{HostError, HostFrameStats, ViewMetrics, ViewToken};

struct HeadlessBuffer {
    surface: sk::Surface,
    /// `Some(serial)` of the last clean committed present in this buffer, or `None` if virgin /
    /// invalidated (which reports `buffer_age == 0`).
    last_present_serial: Option<u64>,
}

/// Swapchain-accurate multi-buffer CPU raster surface backing [`HeadlessHost`].
struct HeadlessSurfaceRing {
    buffers: Vec<HeadlessBuffer>,
    physical_size: [u32; 2],
    next_index: usize,
    acquired_index: Option<usize>,
    last_presented_index: Option<usize>,
    last_acquired_age: Option<u8>,
    present_counter: u64,
    surface_valid: bool,
    fail_next_present: bool,
    fail_next_flush: bool,
}

impl HeadlessSurfaceRing {
    fn new(physical_size: [u32; 2], buffer_count: usize) -> Result<Self, HostError> {
        let buffers = allocate_buffers(physical_size, buffer_count)?;
        Ok(Self {
            buffers,
            physical_size,
            next_index: 0,
            acquired_index: None,
            last_presented_index: None,
            last_acquired_age: None,
            present_counter: 0,
            surface_valid: false,
            fail_next_present: false,
            fail_next_flush: false,
        })
    }

    fn recreate(&mut self, physical_size: [u32; 2]) -> Result<(), HostError> {
        let count = self.buffers.len();
        self.buffers = allocate_buffers(physical_size, count)?;
        self.physical_size = physical_size;
        self.next_index = 0;
        self.acquired_index = None;
        self.last_presented_index = None;
        self.last_acquired_age = None;
        self.surface_valid = false;
        Ok(())
    }

    fn invalidate_all(&mut self) {
        for buf in &mut self.buffers {
            buf.last_present_serial = None;
        }
        self.acquired_index = None;
        self.last_presented_index = None;
        self.surface_valid = false;
    }

    fn read_presented_rgba(&mut self) -> Result<Vec<u8>, HostError> {
        let idx = self.last_presented_index.ok_or_else(|| {
            HostError::SurfaceCreation("no presented headless buffer available to read".into())
        })?;
        read_surface_rgba(&mut self.buffers[idx].surface, self.physical_size)
    }
}

fn allocate_buffers(
    physical_size: [u32; 2],
    buffer_count: usize,
) -> Result<Vec<HeadlessBuffer>, HostError> {
    if !(1..=4).contains(&buffer_count) {
        return Err(HostError::InvalidConfig(
            "HeadlessHost buffer_count must be in 1..=4",
        ));
    }
    let w = i32::try_from(physical_size[0])
        .map_err(|_| HostError::InvalidConfig("physical width exceeds i32::MAX"))?;
    let h = i32::try_from(physical_size[1])
        .map_err(|_| HostError::InvalidConfig("physical height exceeds i32::MAX"))?;
    if w <= 0 || h <= 0 {
        return Err(HostError::InvalidConfig(
            "physical dimensions must be > 0",
        ));
    }
    let info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    let mut buffers = Vec::with_capacity(buffer_count);
    for _ in 0..buffer_count {
        let surface = sk::surfaces::raster(&info, None, None).ok_or_else(|| {
            HostError::SurfaceCreation(format!(
                "failed to allocate {w}x{h} RGBA8888 headless raster surface"
            ))
        })?;
        buffers.push(HeadlessBuffer {
            surface,
            last_present_serial: None,
        });
    }
    Ok(buffers)
}

fn read_surface_rgba(
    surface: &mut sk::Surface,
    physical_size: [u32; 2],
) -> Result<Vec<u8>, HostError> {
    let w = physical_size[0] as usize;
    let h = physical_size[1] as usize;
    let row_bytes = w
        .checked_mul(4)
        .ok_or(HostError::InvalidConfig("surface row_bytes overflow"))?;
    let total_bytes = row_bytes
        .checked_mul(h)
        .ok_or(HostError::InvalidConfig("surface byte size overflow"))?;
    let info = sk::ImageInfo::new(
        (w as i32, h as i32),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    let mut pixels = vec![0u8; total_bytes];
    if !surface.read_pixels(&info, &mut pixels, row_bytes, (0, 0)) {
        return Err(HostError::SurfaceCreation(
            "failed to read RGBA8888 pixels from headless surface".into(),
        ));
    }
    Ok(pixels)
}

/// Borrowed target for one frame on [`HeadlessSurfaceRing`].
struct HeadlessTarget<'a> {
    surface: &'a mut sk::Surface,
    age: u8,
    fail_flush: bool,
    fail_present: bool,
}

impl SurfaceTarget for HeadlessTarget<'_> {
    #[inline]
    fn buffer_age(&self) -> u8 {
        self.age
    }

    #[inline]
    fn canvas(&mut self) -> &sk::Canvas {
        self.surface.canvas()
    }

    fn flush_and_submit(&mut self) -> Result<(), HostError> {
        if self.fail_flush {
            return Err(HostError::PresentFailed(
                "injected headless flush failure".into(),
            ));
        }
        Ok(())
    }

    fn present(&mut self) -> Result<(), HostError> {
        if self.fail_present {
            return Err(HostError::PresentFailed(
                "injected headless present failure".into(),
            ));
        }
        Ok(())
    }
}

impl RenderSurface for HeadlessSurfaceRing {
    type Target<'a> = HeadlessTarget<'a>;

    fn can_skip_empty_damage(&self) -> bool {
        self.surface_valid && self.last_presented_index.is_some()
    }

    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError> {
        let idx = self.next_index;
        self.acquired_index = Some(idx);

        let age = match self.buffers[idx].last_present_serial {
            None => 0,
            Some(serial) => {
                let diff = self.present_counter.saturating_sub(serial).saturating_add(1);
                u8::try_from(diff).unwrap_or(0)
            }
        };
        self.last_acquired_age = Some(age);

        let fail_flush = std::mem::take(&mut self.fail_next_flush);
        let fail_present = std::mem::take(&mut self.fail_next_present);

        Ok(HeadlessTarget {
            surface: &mut self.buffers[idx].surface,
            age,
            fail_flush,
            fail_present,
        })
    }

    fn invalidate_current_target(&mut self) {
        if let Some(idx) = self.acquired_index.take() {
            // Polluted buffer loses its content history -> next acquire reports `buffer_age = 0`.
            self.buffers[idx].last_present_serial = None;
            // Advance ring pointer so multi-buffer tests exercise both untouched neighbors and
            // eventual re-acquisition of the invalidated buffer.
            self.next_index = (idx + 1) % self.buffers.len();
        }
    }

    fn on_present_committed(&mut self) {
        if let Some(idx) = self.acquired_index.take() {
            self.present_counter = self.present_counter.saturating_add(1);
            self.buffers[idx].last_present_serial = Some(self.present_counter);
            self.last_presented_index = Some(idx);
            self.next_index = (idx + 1) % self.buffers.len();
            self.surface_valid = true;
        }
    }
}

/// Deterministic CPU multi-buffer host (`1..=4` persistent swapchain buffers) for headless
/// rendering, pixel-exact parity verification, and failure-recovery testing.
pub struct HeadlessHost {
    token: ViewToken,
    metrics: ViewMetrics,
    ring: HeadlessSurfaceRing,
    pump: FramePump,
}

impl HeadlessHost {
    /// Creates a new `HeadlessHost` with `buffer_count` in `1..=4`.
    pub fn new(
        viewport: ViewportId,
        metrics: ViewMetrics,
        buffer_count: usize,
    ) -> Result<Self, HostError> {
        metrics.validate()?;
        let ring = HeadlessSurfaceRing::new(metrics.physical_size, buffer_count)?;
        Ok(Self {
            token: ViewToken::new(viewport, 1),
            metrics,
            ring,
            pump: FramePump::new(),
        })
    }

    /// Active generational [`ViewToken`] for this headless view.
    #[inline]
    pub fn view_token(&self) -> ViewToken {
        self.token
    }

    /// Current validated [`ViewMetrics`].
    #[inline]
    pub fn metrics(&self) -> ViewMetrics {
        self.metrics
    }

    /// Number of persistent swapchain buffers (`1..=4`).
    #[inline]
    pub fn buffer_count(&self) -> usize {
        self.ring.buffers.len()
    }

    /// Buffer age reported by the most recent `acquire()` call, if any.
    #[inline]
    pub fn last_buffer_age(&self) -> Option<u8> {
        self.ring.last_acquired_age
    }

    /// Read-only access to the underlying [`FramePump`].
    #[inline]
    pub fn pump(&self) -> &FramePump {
        &self.pump
    }

    /// Mutable access to the underlying [`FramePump`].
    #[inline]
    pub fn pump_mut(&mut self) -> &mut FramePump {
        &mut self.pump
    }

    /// Current surface generation from [`FramePump::history`].
    #[inline]
    pub fn surface_generation(&self) -> u64 {
        self.pump.history().surface_generation()
    }

    /// Current successful present serial from [`FramePump::history`].
    #[inline]
    pub fn present_serial(&self) -> u64 {
        self.pump.history().present_serial()
    }

    /// Injects a present failure on the next non-skipped frame to verify `abort_frame` +
    /// per-buffer surface invalidation recovery (Blueprint §15.2 & §24).
    pub fn fail_next_present(&mut self) {
        self.ring.fail_next_present = true;
    }

    /// Injects a flush/submit failure on the next non-skipped frame.
    pub fn fail_next_flush(&mut self) {
        self.ring.fail_next_flush = true;
    }

    /// Resizes or changes DPR for the active view, recreating all swapchain buffers, resetting
    /// [`crate::DamageHistory`], and updating `engine.set_viewport_size(...)`.
    pub fn update_metrics(
        &mut self,
        engine: &mut UiEngine,
        token: ViewToken,
        metrics: ViewMetrics,
    ) -> Result<(), HostError> {
        token.validate(self.token)?;
        metrics.validate()?;
        let size_or_dpr_changed = self.metrics.physical_size != metrics.physical_size
            || (self.metrics.device_pixel_ratio - metrics.device_pixel_ratio).abs() > 1e-5;
        self.metrics = metrics;
        engine.set_viewport_size(
            self.token.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
        )?;
        if size_or_dpr_changed {
            self.ring.recreate(metrics.physical_size)?;
            self.pump.on_surface_reset();
        }
        Ok(())
    }

    /// Simulates a GPU context loss (Blueprint §16.4): invalidates all swapchain buffers, calls
    /// `engine.on_gpu_context_lost()`, resets damage history, and returns the new `gpu_generation`.
    pub fn on_gpu_context_lost(&mut self, engine: &mut UiEngine) -> u64 {
        self.ring.invalidate_all();
        self.pump.on_gpu_context_lost(engine)
    }

    /// Simulates destroying and recreating the view surface, bumping [`ViewToken::generation`] so
    /// stale tokens are rejected with [`HostError::StaleView`].
    pub fn recreate_view(&mut self, metrics: ViewMetrics) -> Result<ViewToken, HostError> {
        metrics.validate()?;
        self.metrics = metrics;
        self.ring.recreate(metrics.physical_size)?;
        self.pump.on_surface_reset();
        self.token = ViewToken::new(self.token.viewport, self.token.generation.saturating_add(1));
        Ok(self.token)
    }

    /// Drives one 3-phase frame onto the multi-buffer raster ring.
    pub fn draw_frame(
        &mut self,
        engine: &mut UiEngine,
        background: sk::Color4f,
    ) -> Result<HostFrameStats, HostError> {
        self.pump
            .draw_frame(engine, self.token.viewport, &mut self.ring, background)
    }

    /// Validates `token` against the active view before driving one 3-phase frame.
    pub fn draw_frame_for_token(
        &mut self,
        engine: &mut UiEngine,
        token: ViewToken,
        background: sk::Color4f,
    ) -> Result<HostFrameStats, HostError> {
        token.validate(self.token)?;
        self.draw_frame(engine, background)
    }

    /// Reads tightly-packed RGBA8888 premultiplied pixels from the most recently presented buffer.
    pub fn read_presented_rgba(&mut self) -> Result<Vec<u8>, HostError> {
        self.ring.read_presented_rgba()
    }
}
