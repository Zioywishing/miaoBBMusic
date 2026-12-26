//! Exact 3-phase `FramePump` and `FrameBudgetMonitor` (Blueprint §15.1–15.4).

#![forbid(unsafe_code)]

use std::collections::VecDeque;

use lim_ui_core::{
    Background, Damage, PaintStats, ReplayRequest, UiEngine, ViewportId, skia_safe as sk,
};

use crate::damage::DamageHistory;
use crate::types::{HostError, HostFrameStats};

/// Acquired per-frame render target borrowed from a [`RenderSurface`].
///
/// Implementors MUST obey Blueprint §15.4:
/// - Never pre-multiply DPR onto [`Self::canvas`] before handing it to `lim-ui-core`.
/// - Never call `canvas.reset_matrix()` on behalf of `lim-ui-core`.
pub trait SurfaceTarget {
    /// Buffer age of the acquired backing store per `EGL_EXT_buffer_age`:
    /// - `0`: virgin, unknown, resized, or previously invalidated (forces `RepaintRegion::Full`).
    /// - `1`: holds the exact content of the immediately preceding committed present.
    /// - `k >= 2`: holds the content from `k` presents ago.
    fn buffer_age(&self) -> u8;

    /// Returns the Skia canvas at device-pixel origin (host CTM preserved; DPR applied by core).
    fn canvas(&mut self) -> &sk::Canvas;

    /// Flushes recorded Skia commands and submits them to the underlying GPU queue (no-op on CPU).
    fn flush_and_submit(&mut self) -> Result<(), HostError>;

    /// Presents the rendered target to the display / swapchain.
    fn present(&mut self) -> Result<(), HostError>;
}

/// Platform or headless surface abstraction driven by [`FramePump`].
pub trait RenderSurface {
    /// Borrowed per-frame target handle returned by [`Self::acquire`].
    type Target<'a>: SurfaceTarget
    where
        Self: 'a;

    /// Returns `true` ONLY when the surface is valid and currently displays the last committed
    /// frame, allowing `Damage::Empty` to skip `acquire()`, `replay_frame()`, and `present()`
    /// without advancing swapchain age (Blueprint §15.2 #7–8).
    ///
    /// MUST return `false` when the surface is virgin, resized, or invalidated so that even an
    /// empty logical damage still triggers full surface reconstruction.
    fn can_skip_empty_damage(&self) -> bool;

    /// Acquires the next target buffer for rendering.
    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError>;

    /// Marks the most recently acquired target buffer as polluted/invalidated after a failed
    /// replay, flush, or present (Blueprint §15.2 #2–3).
    fn invalidate_current_target(&mut self);

    /// Notifies the surface that `commit_frame()` and `present()` succeeded for the acquired
    /// target, advancing swapchain ring state.
    fn on_present_committed(&mut self);
}

/// Exact 3-phase frame protocol driver (`Prepare -> Replay -> Commit / Abort`, Blueprint §15).
#[derive(Debug, Clone)]
pub struct FramePump {
    history: DamageHistory,
    budget: FrameBudgetMonitor,
    gpu_generation: u64,
}

impl Default for FramePump {
    fn default() -> Self {
        Self::new()
    }
}

impl FramePump {
    /// Creates a `FramePump` with default damage history capacity and a 60 Hz budget monitor.
    pub fn new() -> Self {
        Self {
            history: DamageHistory::new(),
            budget: FrameBudgetMonitor::new(1000.0 / 60.0),
            gpu_generation: 0,
        }
    }

    /// Creates a `FramePump` with explicit damage history depth and target frame budget (ms).
    pub fn with_config(history_capacity: usize, target_frame_ms: f32) -> Result<Self, HostError> {
        let history = DamageHistory::with_capacity(history_capacity)?;
        let budget = FrameBudgetMonitor::with_config(
            target_frame_ms,
            FrameBudgetMonitor::DEFAULT_WINDOW_SIZE,
            FrameBudgetMonitor::DEFAULT_OVER_BUDGET_FACTOR,
            FrameBudgetMonitor::DEFAULT_DOWNGRADE_STREAK,
        )?;
        Ok(Self {
            history,
            budget,
            gpu_generation: 0,
        })
    }

    /// Read-only access to the multi-buffer [`DamageHistory`].
    #[inline]
    pub fn history(&self) -> &DamageHistory {
        &self.history
    }

    /// Mutable access to the multi-buffer [`DamageHistory`].
    #[inline]
    pub fn history_mut(&mut self) -> &mut DamageHistory {
        &mut self.history
    }

    /// Read-only access to the [`FrameBudgetMonitor`].
    #[inline]
    pub fn budget(&self) -> &FrameBudgetMonitor {
        &self.budget
    }

    /// Mutable access to the [`FrameBudgetMonitor`].
    #[inline]
    pub fn budget_mut(&mut self) -> &mut FrameBudgetMonitor {
        &mut self.budget
    }

    /// Current host GPU context generation.
    #[inline]
    pub fn gpu_generation(&self) -> u64 {
        self.gpu_generation
    }

    /// Notifies the pump that the surface was recreated, resized, or changed DPR.
    ///
    /// Increments `surface_generation` and clears damage history so the next acquire forces a full
    /// repaint.
    pub fn on_surface_reset(&mut self) {
        self.history.on_surface_reset();
    }

    /// Executes the Blueprint §16.4 GPU context-loss invalidation sequence on `UiEngine` and
    /// host history, returning the new `gpu_generation`.
    pub fn on_gpu_context_lost(&mut self, engine: &mut UiEngine) -> u64 {
        engine.on_gpu_context_lost();
        self.gpu_generation = self.gpu_generation.saturating_add(1);
        self.history.on_surface_reset();
        self.gpu_generation
    }

    /// Runs one complete 3-phase frame (`Prepare -> Replay -> Commit / Abort`) using
    /// `Background::Clear(background)` (Blueprint §15.2 & §15.4).
    pub fn draw_frame<S: RenderSurface>(
        &mut self,
        engine: &mut UiEngine,
        viewport: ViewportId,
        surface: &mut S,
        background: sk::Color4f,
    ) -> Result<HostFrameStats, HostError> {
        self.draw_frame_with_background(engine, viewport, surface, Background::Clear(background))
    }

    /// Runs one complete 3-phase frame with an explicit `lim-ui-core` [`Background`] strategy.
    pub fn draw_frame_with_background<'bg, S: RenderSurface>(
        &mut self,
        engine: &mut UiEngine,
        viewport: ViewportId,
        surface: &mut S,
        background: Background<'bg>,
    ) -> Result<HostFrameStats, HostError> {
        // Phase 1: Prepare (exclusively borrows `&mut UiEngine`)
        let prepared = engine.prepare_frame(viewport)?;
        let logical_damage = prepared.logical_damage();
        let viewport_size = prepared.viewport_size();
        let dpr = prepared.dpr();

        // Blueprint §15.2 #7 & #8:
        // Skip acquire/replay/present when logical damage is Empty AND the surface is already valid.
        // Still commits engine baseline without advancing swapchain age or damage history!
        if logical_damage == Damage::Empty && surface.can_skip_empty_damage() {
            prepared.commit_frame();
            return Ok(HostFrameStats {
                logical_damage,
                repaint_full: false,
                skipped_empty: true,
                repaint_area_px: 0,
                surface_generation: self.history.surface_generation(),
                present_serial: self.history.present_serial(),
                paint_stats: None,
            });
        }

        // Acquire target surface buffer
        let mut target = match surface.acquire() {
            Ok(target) => target,
            Err(err) => {
                prepared.abort_frame();
                self.history.on_abort();
                return Err(err);
            }
        };

        let buffer_age = target.buffer_age();
        let repaint = self
            .history
            .repair_region(logical_damage, buffer_age, viewport_size, dpr);

        // If the acquired buffer already matches current content (`Rects([])`), skip replay &
        // present, commit the engine baseline, and do NOT advance swapchain age or history!
        if repaint.is_empty() {
            drop(target);
            prepared.commit_frame();
            return Ok(HostFrameStats {
                logical_damage,
                repaint_full: false,
                skipped_empty: true,
                repaint_area_px: 0,
                surface_generation: self.history.surface_generation(),
                present_serial: self.history.present_serial(),
                paint_stats: None,
            });
        }

        let repaint_full = repaint.is_full();
        let repaint_area_px = repaint.area_px(viewport_size, dpr);

        // Phase 2: Replay + GPU flush/submit + Present
        // Never pre-scale DPR or call reset_matrix() on target.canvas() (Blueprint §15.4).
        let render_result: Result<PaintStats, HostError> = (|| {
            let paint_stats = prepared.replay_frame(
                target.canvas(),
                ReplayRequest {
                    repaint: repaint.as_region(),
                    background,
                },
            )?;
            target.flush_and_submit()?;
            target.present()?;
            Ok(paint_stats)
        })();

        // Release target borrow before mutating surface state on commit/abort.
        drop(target);

        // Phase 3: Commit or Abort
        match render_result {
            Ok(paint_stats) => {
                prepared.commit_frame();
                self.history.record_present(logical_damage);
                surface.on_present_committed();
                Ok(HostFrameStats {
                    logical_damage,
                    repaint_full,
                    skipped_empty: false,
                    repaint_area_px,
                    surface_generation: self.history.surface_generation(),
                    present_serial: self.history.present_serial(),
                    paint_stats: Some(paint_stats),
                })
            }
            Err(err) => {
                surface.invalidate_current_target();
                prepared.abort_frame();
                self.history.on_abort();
                Err(err)
            }
        }
    }
}

/// Rolling frame-time monitor and over-budget streak detector (default: 12 consecutive frames
/// exceeding `target_ms * 1.15` triggers an automatic quality-downgrade signal).
#[derive(Debug, Clone)]
pub struct FrameBudgetMonitor {
    target_ms: f32,
    over_budget_factor: f32,
    downgrade_streak: u32,
    window_size: usize,
    samples: VecDeque<f32>,
    rolling_sum_ms: f64,
    consecutive_over_budget: u32,
}

impl FrameBudgetMonitor {
    /// Default rolling average window size (frames).
    pub const DEFAULT_WINDOW_SIZE: usize = 30;
    /// Default over-budget threshold multiplier (`target_ms * 1.15`).
    pub const DEFAULT_OVER_BUDGET_FACTOR: f32 = 1.15;
    /// Default consecutive over-budget frame count before requesting downgrade.
    pub const DEFAULT_DOWNGRADE_STREAK: u32 = 12;

    /// Creates a monitor with default rolling window (`30`), threshold factor (`1.15`), and
    /// downgrade streak (`12`) for `target_ms` (clamped to a positive fallback if non-finite).
    pub fn new(target_ms: f32) -> Self {
        let safe_target = if target_ms.is_finite() && target_ms > 0.0 {
            target_ms
        } else {
            1000.0 / 60.0
        };
        Self {
            target_ms: safe_target,
            over_budget_factor: Self::DEFAULT_OVER_BUDGET_FACTOR,
            downgrade_streak: Self::DEFAULT_DOWNGRADE_STREAK,
            window_size: Self::DEFAULT_WINDOW_SIZE,
            samples: VecDeque::with_capacity(Self::DEFAULT_WINDOW_SIZE),
            rolling_sum_ms: 0.0,
            consecutive_over_budget: 0,
        }
    }

    /// Creates a strictly validated `FrameBudgetMonitor` with custom parameters.
    pub fn with_config(
        target_ms: f32,
        window_size: usize,
        over_budget_factor: f32,
        downgrade_streak: u32,
    ) -> Result<Self, HostError> {
        if !target_ms.is_finite() || target_ms <= 0.0 {
            return Err(HostError::InvalidConfig(
                "FrameBudgetMonitor::target_ms must be finite and > 0.0",
            ));
        }
        if window_size == 0 {
            return Err(HostError::InvalidConfig(
                "FrameBudgetMonitor::window_size must be >= 1",
            ));
        }
        if !over_budget_factor.is_finite() || over_budget_factor < 1.0 {
            return Err(HostError::InvalidConfig(
                "FrameBudgetMonitor::over_budget_factor must be finite and >= 1.0",
            ));
        }
        if downgrade_streak == 0 {
            return Err(HostError::InvalidConfig(
                "FrameBudgetMonitor::downgrade_streak must be >= 1",
            ));
        }
        Ok(Self {
            target_ms,
            over_budget_factor,
            downgrade_streak,
            window_size,
            samples: VecDeque::with_capacity(window_size),
            rolling_sum_ms: 0.0,
            consecutive_over_budget: 0,
        })
    }

    /// Records a single measured frame duration in milliseconds.
    ///
    /// Non-finite or negative durations are ignored rather than corrupting rolling statistics.
    pub fn record_frame_ms(&mut self, duration_ms: f32) {
        if !duration_ms.is_finite() || duration_ms < 0.0 {
            return;
        }
        if self.samples.len() == self.window_size
            && let Some(oldest) = self.samples.pop_front()
        {
            self.rolling_sum_ms -= f64::from(oldest);
        }
        self.samples.push_back(duration_ms);
        self.rolling_sum_ms += f64::from(duration_ms);

        if duration_ms > self.threshold_ms() {
            self.consecutive_over_budget = self.consecutive_over_budget.saturating_add(1);
        } else {
            self.consecutive_over_budget = 0;
        }
    }

    /// Target frame budget in milliseconds.
    #[inline]
    pub fn target_ms(&self) -> f32 {
        self.target_ms
    }

    /// Over-budget threshold in milliseconds (`target_ms * over_budget_factor`).
    #[inline]
    pub fn threshold_ms(&self) -> f32 {
        self.target_ms * self.over_budget_factor
    }

    /// Rolling average frame duration in milliseconds (`0.0` if no samples recorded yet).
    #[inline]
    pub fn rolling_average_ms(&self) -> f32 {
        if self.samples.is_empty() {
            0.0
        } else {
            (self.rolling_sum_ms / self.samples.len() as f64).max(0.0) as f32
        }
    }

    /// Number of consecutive recent frames that exceeded [`Self::threshold_ms`].
    #[inline]
    pub fn consecutive_over_budget(&self) -> u32 {
        self.consecutive_over_budget
    }

    /// Returns `true` when `consecutive_over_budget() >= downgrade_streak` (default `12`).
    #[inline]
    pub fn should_downgrade(&self) -> bool {
        self.consecutive_over_budget >= self.downgrade_streak
    }

    /// Number of samples currently in the rolling window.
    #[inline]
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Resets rolling samples and over-budget streak.
    pub fn reset(&mut self) {
        self.samples.clear();
        self.rolling_sum_ms = 0.0;
        self.consecutive_over_budget = 0;
    }
}
