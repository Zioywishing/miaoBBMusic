//! Multi-buffer `buffer_age` logical damage ring & repair region calculator (Blueprint §15.3).

#![forbid(unsafe_code)]

use std::collections::VecDeque;

use lim_ui_core::{Damage, RepaintRegion, skia_safe as sk};

use crate::types::HostError;

/// Owned device-pixel repaint region computed by [`DamageHistory::repair_region`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepaintRegionOwned {
    /// Full viewport repaint required (e.g. `buffer_age == 0`, history overflow, or `Damage::Full`).
    Full,
    /// Tight list of outward-rounded device-pixel rectangles to repair.
    ///
    /// An empty `Vec` means no pixels need repainting on the acquired target.
    Rects(Vec<sk::IRect>),
}

impl RepaintRegionOwned {
    /// Borrows this owned region as a `lim-ui-core` [`RepaintRegion`].
    #[inline]
    pub fn as_region(&self) -> RepaintRegion<'_> {
        match self {
            Self::Full => RepaintRegion::Full,
            Self::Rects(rects) => RepaintRegion::Rects(rects.as_slice()),
        }
    }

    /// Returns `true` when this region requests a full viewport repaint.
    #[inline]
    pub fn is_full(&self) -> bool {
        matches!(self, Self::Full)
    }

    /// Returns `true` when this region has zero device rectangles to repaint.
    #[inline]
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Rects(rects) if rects.is_empty())
    }

    /// Computes exact non-overlapping device-pixel area covered by this repair region.
    pub fn area_px(&self, viewport_size: sk::Size, dpr: f32) -> u64 {
        match self {
            Self::Full => {
                let Some(vp) = Damage::Full.to_device_irect(viewport_size, dpr) else {
                    return 0;
                };
                irect_area_px(vp)
            }
            Self::Rects(rects) => {
                if rects.is_empty() {
                    return 0;
                }
                if rects.len() == 1 {
                    return irect_area_px(rects[0]);
                }
                let mut region = sk::Region::new();
                for &r in rects {
                    if !r.is_empty() {
                        region.op_rect(r, sk::region::RegionOp::Union);
                    }
                }
                let mut total = 0u64;
                let mut it = sk::region::Iterator::new(&region);
                while !it.is_done() {
                    total = total.saturating_add(irect_area_px(*it.rect()));
                    it.next();
                }
                total
            }
        }
    }
}

#[inline]
fn irect_area_px(r: sk::IRect) -> u64 {
    if r.is_empty() {
        return 0;
    }
    let w = (r.right as i64 - r.left as i64).max(0) as u64;
    let h = (r.bottom as i64 - r.top as i64).max(0) as u64;
    w.saturating_mul(h)
}

/// Bounded ring of committed logical frame damages `D_n` for multi-buffer swapchains
/// (Blueprint §15.3).
///
/// Strictly separates:
/// - `D_n`: logical content delta relative to the immediately preceding committed frame.
/// - `R_n`: repair region for a swapchain buffer of age `a >= 1`, computed as
///   `D_n ∪ D_{n-1} ∪ ... ∪ D_{n-(a-1)}`.
///
/// Invariants:
/// - Only committed logical `D_n` is pushed on [`Self::record_present`]; multi-buffer repair
///   regions `R_n` are NEVER pushed back into history.
/// - Aborted frames ([`Self::on_abort`]) and skipped `Damage::Empty` frames never advance history
///   or `present_serial`.
/// - Surface recreation, resize, DPR change, or GPU context loss ([`Self::on_surface_reset`])
///   increments `surface_generation` and clears all history entries.
#[derive(Debug, Clone)]
pub struct DamageHistory {
    surface_generation: u64,
    present_serial: u64,
    max_entries: usize,
    entries: VecDeque<Damage>,
}

impl Default for DamageHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl DamageHistory {
    /// Default bounded history depth (supports up to 9-buffer swapchains without overflow).
    pub const DEFAULT_MAX_ENTRIES: usize = 8;

    /// Creates a new `DamageHistory` with [`Self::DEFAULT_MAX_ENTRIES`].
    pub fn new() -> Self {
        Self {
            surface_generation: 0,
            present_serial: 0,
            max_entries: Self::DEFAULT_MAX_ENTRIES,
            entries: VecDeque::with_capacity(Self::DEFAULT_MAX_ENTRIES),
        }
    }

    /// Creates a new `DamageHistory` with an explicit bounded capacity `max_entries >= 1`.
    pub fn with_capacity(max_entries: usize) -> Result<Self, HostError> {
        if max_entries == 0 {
            return Err(HostError::InvalidConfig(
                "DamageHistory::max_entries must be >= 1",
            ));
        }
        Ok(Self {
            surface_generation: 0,
            present_serial: 0,
            max_entries,
            entries: VecDeque::with_capacity(max_entries),
        })
    }

    /// Current surface generation (incremented on every [`Self::on_surface_reset`]).
    #[inline]
    pub fn surface_generation(&self) -> u64 {
        self.surface_generation
    }

    /// Monotonic counter of successful presents recorded via [`Self::record_present`].
    #[inline]
    pub fn present_serial(&self) -> u64 {
        self.present_serial
    }

    /// Number of committed historical logical damages currently retained.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no committed damages are retained (e.g. fresh or post-reset).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Maximum number of historical logical damages retained.
    #[inline]
    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Computes the device-pixel repair region `R_n` for a target buffer reporting `buffer_age`
    /// (per `EGL_EXT_buffer_age` / Blueprint §15.3):
    ///
    /// - `buffer_age == 0` or `(buffer_age as usize) - 1 > self.entries.len()` -> `Full`
    /// - `current_damage == Damage::Full` or any required historical entry is `Damage::Full` -> `Full`
    /// - Otherwise, collects `damage.to_device_irect(viewport_size, dpr)` across `current_damage`
    ///   and the last `buffer_age - 1` committed entries. If all are `Damage::Empty` (or map to
    ///   zero device pixels), returns `RepaintRegionOwned::Rects(Vec::new())`.
    pub fn repair_region(
        &self,
        current_damage: Damage,
        buffer_age: u8,
        viewport_size: sk::Size,
        dpr: f32,
    ) -> RepaintRegionOwned {
        if buffer_age == 0 {
            return RepaintRegionOwned::Full;
        }
        let history_needed = (buffer_age as usize) - 1;
        if history_needed > self.entries.len() {
            return RepaintRegionOwned::Full;
        }
        if matches!(current_damage, Damage::Full) {
            return RepaintRegionOwned::Full;
        }

        let mut rects = Vec::with_capacity(history_needed + 1);

        if let Some(r) = current_damage.to_device_irect(viewport_size, dpr)
            && !r.is_empty()
        {
            rects.push(r);
        }

        for &past in self.entries.iter().rev().take(history_needed) {
            match past {
                Damage::Full => return RepaintRegionOwned::Full,
                Damage::Empty => {}
                Damage::Rect(_) => {
                    if let Some(r) = past.to_device_irect(viewport_size, dpr)
                        && !r.is_empty()
                    {
                        rects.push(r);
                    }
                }
            }
        }

        RepaintRegionOwned::Rects(rects)
    }

    /// Records a successfully presented frame's logical content delta `D_n` and increments
    /// `present_serial`.
    ///
    /// Callers MUST pass the engine's logical `PreparedFrame::logical_damage()` (`D_n`), NEVER the
    /// multi-buffer repair region `R_n`.
    pub fn record_present(&mut self, logical_damage: Damage) {
        if self.entries.len() == self.max_entries {
            self.entries.pop_front();
        }
        self.entries.push_back(logical_damage);
        self.present_serial = self.present_serial.saturating_add(1);
    }

    /// Records an aborted frame.
    ///
    /// Per Blueprint §15.3, an aborted frame MUST NOT advance history or `present_serial`.
    #[inline]
    pub fn on_abort(&mut self) {
        // Deliberate no-op: uncommitted/failed frames never advance committed content history.
    }

    /// Resets history after surface recreation, resize, DPR change, or GPU context loss,
    /// advancing `surface_generation`.
    pub fn on_surface_reset(&mut self) {
        self.surface_generation = self.surface_generation.saturating_add(1);
        self.entries.clear();
    }
}
