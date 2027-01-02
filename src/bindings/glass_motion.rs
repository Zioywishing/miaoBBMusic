//! Pure-Rust generic slot stepper (`__lim_glass_motion`) driving liquid-glass
//! lens springs and search-pill flight trajectories directly into TS-owned LIM
//! `Slot`s with zero per-frame JS re-entry, zero Skia drawing, zero video
//! sampling, and zero business copy.

#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::Result;
use lim_liquid_glass::{
    GlassBackdropSlots, GlassMaterial, GlassTier, clamp_glass_dpr, glass_optics_vectors,
};
use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{self, Ctx, Exception, Function, Object, Value as JsValue, function::Opt},
};
use lim_ui_core::{
    NodeId, Slot, UiEngine,
    skia_safe::{Matrix, Rect},
};

const PAUSE_DURATION: Duration = Duration::from_millis((crate::motion::SPATIAL * 1000.0) as u64);
const SEARCH_NAV_ICON_SIZE: f32 = 25.0;
const SEARCH_BAR_ICON_SIZE: f32 = 20.0;
const SEARCH_NAV_MAX_WIDTH: f32 = 60.5;

fn centered_scale_matrix(scale: f32, base_size: f32) -> Matrix {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    if (s - 1.0).abs() <= 1e-4 {
        return Matrix::new_identity();
    }
    let pivot = base_size * 0.5;
    let mut m = Matrix::new_identity();
    m.set_scale_translate((s, s), (pivot * (1.0 - s), pivot * (1.0 - s)));
    m
}

fn glass_space_transform(space_scale: f32, anchor: (f32, f32), field: (f32, f32)) -> Matrix {
    let s = if space_scale.is_finite() && space_scale > 0.0 {
        space_scale
    } else {
        1.0
    };
    if (s - 1.0).abs() <= 1e-4 {
        return Matrix::translate((field.0 - anchor.0, field.1 - anchor.1));
    }
    let mut m = Matrix::new_identity();
    m.set_scale_translate(
        (s.recip(), s.recip()),
        (
            (field.0 * s).round() / s - anchor.0,
            (field.1 * s).round() / s - anchor.1,
        ),
    );
    m
}

fn lens_scale(a: f32) -> f32 {
    crate::motion::back(a).max(0.01)
}

fn lens_alpha(a: f32) -> f32 {
    (a * 3.0).clamp(0.0, 1.0)
}

fn glass_optics(radius: f32, performance: bool) -> ([f32; 4], [f32; 4]) {
    let tier = if performance {
        GlassTier::Balanced
    } else {
        GlassTier::Ultra
    };
    let (mut oa, ob) = glass_optics_vectors(GlassMaterial::Clear, radius, tier, Some(0.0));
    oa[2] = oa[2].min(0.62);
    (oa, ob)
}

#[derive(Clone, Copy, Debug)]
struct LensSlots {
    translation: Slot<Matrix>,
    shape_rect: Slot<[f32; 4]>,
    opacity: Slot<f32>,
    icon_matrix: Slot<Matrix>,
    hit_matrix: Slot<Matrix>,
    glass: Option<GlassBackdropSlots>,
}

#[derive(Clone, Copy, Debug)]
struct LensSpec {
    anchor: Option<NodeId>,
    stage_width: f32,
    stage_height: f32,
    diameter: f32,
    mounted_diameter: Option<f32>,
    dpr: f32,
    space_scale: f32,
    performance: bool,
    shown: bool,
    reduced: bool,
    follow_stage_flight: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct LensSizeInterp {
    current: f32,
    target: f32,
    mounted: f32,
    progress: f32,
}

impl LensSizeInterp {
    fn mount(&mut self, target: f32, flying: bool) {
        self.target = target;
        if !flying || self.current <= 0.0 {
            self.current = target;
        }
        self.mounted = self.current.max(target);
        if !flying {
            self.progress = 1.0;
        }
    }

    fn sample(&mut self, progress: f32) -> f32 {
        let p = progress.clamp(0.0, 1.0);
        if p >= 1.0 {
            self.current = self.target;
        } else if p > self.progress {
            self.current +=
                (self.target - self.current) * (p - self.progress) / (1.0 - self.progress);
        }
        self.progress = p;
        self.current / self.mounted.max(f32::EPSILON)
    }
}

struct GlassLensBinding {
    slots: LensSlots,
    spec: LensSpec,
    shown: bool,
    start: Option<Instant>,
    size_interp: LensSizeInterp,
}

impl GlassLensBinding {
    fn new(slots: LensSlots, spec: LensSpec, now: Instant) -> Self {
        let mut size_interp = LensSizeInterp::default();
        size_interp.mount(spec.diameter, false);
        if let Some(md) = spec.mounted_diameter {
            size_interp.mounted = md.max(spec.diameter);
        }
        let start = if !spec.reduced && spec.shown {
            Some(now)
        } else {
            None
        };
        Self {
            slots,
            spec,
            shown: spec.shown,
            start,
            size_interp,
        }
    }

    fn update(&mut self, spec: LensSpec, now: Instant, flying: bool) {
        let flying = flying && !spec.reduced;
        if (self.spec.diameter - spec.diameter).abs() > 1e-3 {
            self.size_interp.mount(spec.diameter, flying);
            if flying {
                self.size_interp.progress = 0.0;
            }
        } else if spec.mounted_diameter.is_none()
            && self.size_interp.progress >= 1.0
            && (self.size_interp.mounted - spec.diameter).abs() > 1e-3
            && self.shown == spec.shown
            && (self.spec.stage_width - spec.stage_width).abs() <= 1e-3
            && (self.spec.stage_height - spec.stage_height).abs() <= 1e-3
            && (self.spec.dpr - spec.dpr).abs() <= 1e-4
            && self.spec.reduced == spec.reduced
        {
            self.size_interp.mount(spec.diameter, false);
        }
        if let Some(md) = spec.mounted_diameter {
            self.size_interp.mounted = md.max(spec.diameter).max(self.size_interp.current);
        }
        if spec.reduced {
            self.shown = spec.shown;
            self.start = None;
        } else if self.shown != spec.shown {
            self.start = Some(self.start.map_or(now, |s| {
                now - PAUSE_DURATION.saturating_sub(now.saturating_duration_since(s))
            }));
            self.shown = spec.shown;
        }
        self.spec = spec;
    }

    fn is_animating(&self) -> bool {
        self.start.is_some()
    }

    fn sample(
        &mut self,
        engine: &mut UiEngine,
        now: Instant,
        anchor: Option<Rect>,
        flight: Option<crate::script::FullscreenFrame>,
    ) -> std::result::Result<(), lim_ui_core::EngineError> {
        let dpr = clamp_glass_dpr(self.spec.dpr);
        let s = if self.spec.space_scale.is_finite() && self.spec.space_scale > 0.0 {
            self.spec.space_scale
        } else {
            1.0
        };
        let mounted_d = self.size_interp.mounted.max(1.0);
        let edge = (mounted_d * 1.08 * dpr).ceil() + 8.0;
        let side = edge / dpr;
        let half = side * 0.5;

        let t = self.start.map_or(1.0, |start| {
            (now.saturating_duration_since(start).as_secs_f32() / PAUSE_DURATION.as_secs_f32())
                .clamp(0.0, 1.0)
        });
        let a = if self.shown { t } else { 1.0 - t };

        // The untransformed Taffy cell defines the common pivot. An initial
        // sample may precede node attachment, in which case only local values matter.
        let cell = anchor.unwrap_or_else(|| Rect::from_wh(side, side));
        let (rest_cx, rest_cy) = (cell.center_x(), cell.center_y());
        let (cx, cy, size_ratio) = if self.spec.follow_stage_flight
            && let Some(frame) = flight
        {
            let [x, y, w, h] = frame.rect;
            (
                x + w * 0.5,
                y + h * 0.5,
                self.size_interp.sample(frame.progress),
            )
        } else {
            (rest_cx, rest_cy, self.size_interp.sample(1.0))
        };
        let total_scale = (size_ratio * lens_scale(a)).max(0.01);
        let alpha = lens_alpha(a);
        let align = |origin: f32| if s > 1.0 { (origin * s).round() / s } else { origin };
        let field_win = (align(cx - half), align(cy - half));
        let translation = glass_space_transform(s, (cell.left, cell.top), field_win);
        // Compensate sample-grid snapping inside the field. The drawn circle,
        // refractive geometry and foreground still share the exact logical pivot.
        let local = (cx - field_win.0, cy - field_win.1);
        let rad = mounted_d * 0.5 * total_scale;
        let shape_rect = [
            (local.0 - rad) * s,
            (local.1 - rad) * s,
            2.0 * rad * s,
            2.0 * rad * s,
        ];

        let dx = cx - rest_cx;
        let dy = cy - rest_cy;
        let d_half = mounted_d * 0.5;
        let mut icon_matrix = Matrix::new_identity();
        icon_matrix.set_scale_translate(
            (total_scale, total_scale),
            (
                d_half * (1.0 - total_scale) + dx,
                d_half * (1.0 - total_scale) + dy,
            ),
        );
        let mut hit_matrix = Matrix::new_identity();
        hit_matrix.set_scale_translate(
            (size_ratio, size_ratio),
            (
                d_half * (1.0 - size_ratio) + dx,
                d_half * (1.0 - size_ratio) + dy,
            ),
        );

        engine.set_slot(self.slots.translation, translation)?;
        engine.set_slot(self.slots.shape_rect, shape_rect)?;
        engine.set_slot(self.slots.opacity, alpha)?;
        engine.set_slot(self.slots.icon_matrix, icon_matrix)?;
        engine.set_slot(self.slots.hit_matrix, hit_matrix)?;

        if let Some(gs) = self.slots.glass {
            let r = (rad - 0.45).max(0.5);
            let (oa, ob) = glass_optics(r, self.spec.performance);
            engine.set_slot(gs.viewport_meta, [field_win.0, field_win.1, 0.0, 0.0])?;
            engine.set_slot(
                gs.pointer_light,
                [field_win.0 + 24.0, field_win.1 + 4.0, 0.36, 0.0],
            )?;
            engine.set_slot(gs.track_geom, [local.0, local.1, r, r])?;
            engine.set_slot(gs.optics_a, oa)?;
            engine.set_slot(gs.optics_b, ob)?;
        }

        if t >= 1.0 {
            self.start = None;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchFlightRole {
    Active,
    Returning,
}

#[derive(Clone, Copy, Debug)]
struct SearchFlightSlots {
    search_shift: Option<Slot<Matrix>>,
    search_icon_shift: Option<Slot<Matrix>>,
    search_text_shift: Option<Slot<Matrix>>,
    search_body_shift: Option<Slot<Matrix>>,
    search_body_alpha: Option<Slot<f32>>,
    search_bg_alpha: Option<Slot<f32>>,
    search_chrome_shift: Option<Slot<Matrix>>,
    search_chrome_alpha: Option<Slot<f32>>,
    pill_translation: Option<Slot<Matrix>>,
    pill_shape_rect: Option<Slot<[f32; 4]>>,
    icon_scale: Option<Slot<Matrix>>,
    tone_alpha: Option<Slot<f32>>,
    overlay_hide: Option<Slot<Matrix>>,
    nav_search_hide: Option<Slot<Matrix>>,
    glass: Option<GlassBackdropSlots>,
}

#[derive(Clone, Copy, Debug)]
struct SearchVisualCarry {
    tone_alpha: f32,
    icon_visual_size: f32,
    #[allow(dead_code)]
    body_alpha: f32,
    in_flight: bool,
}

#[derive(Clone, Copy, Debug)]
struct SearchFlightSpec {
    role: SearchFlightRole,
    dest_rect: [f32; 4],
    #[allow(dead_code)]
    dpr: f32,
    space_scale: f32,
    nav_light: bool,
    search_light: bool,
    icon_base_size: f32,
    performance: bool,
}

struct SearchFlightBinding {
    slots: SearchFlightSlots,
    spec: SearchFlightSpec,
    was_in_flight: bool,
    flight_start_width: Option<f32>,
    start_tone_alpha: Option<f32>,
    start_icon_size: Option<f32>,
}

/// Sampled frame state of the active or returning search pill flight passed
/// from `App::sync_slots` into `GlassMotionStore::sync_search_flight`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SearchFlightSample {
    pub active: bool,
    pub returning: bool,
    pub finished: bool,
    pub field: Rect,
    pub dest: Rect,
    pub field_motion: Matrix,
    pub icon_motion: Matrix,
    pub text_motion: Matrix,
    pub body_motion: Matrix,
    pub search_body_alpha: f32,
    pub search_bg_alpha: f32,
    pub search_chrome_shift: Matrix,
    pub search_chrome_alpha: f32,
}

impl SearchFlightBinding {
    fn apply(
        &mut self,
        engine: &mut UiEngine,
        sample: &SearchFlightSample,
        carry: Option<SearchVisualCarry>,
    ) -> Result<Option<SearchVisualCarry>> {
        let s = if self.spec.space_scale.is_finite() && self.spec.space_scale > 0.0 {
            self.spec.space_scale
        } else {
            1.0
        };
        let [dx, dy, dw, dh] = self.spec.dest_rect;
        let spec_dest = Rect::from_xywh(dx, dy, dw.max(1.0), dh.max(1.0));
        let in_flight = match self.spec.role {
            SearchFlightRole::Active => sample.active && !sample.finished,
            SearchFlightRole::Returning => sample.returning && !sample.finished,
        };

        let (field, anchor) = if in_flight {
            let a = if sample.dest.width() > 0.5 && sample.dest.height() > 0.5 {
                sample.dest
            } else {
                spec_dest
            };
            let f = if sample.field.width() > 0.5 && sample.field.height() > 0.5 {
                sample.field
            } else {
                a
            };
            (f, a)
        } else {
            (spec_dest, spec_dest)
        };

        if in_flight {
            if !self.was_in_flight {
                self.flight_start_width =
                    (sample.field.width() > 0.5).then_some(sample.field.width());
                if let Some(prev) = carry.filter(|c| c.in_flight) {
                    self.start_tone_alpha = Some(prev.tone_alpha.clamp(0.0, 1.0));
                    self.start_icon_size = Some(prev.icon_visual_size.max(1.0));
                } else {
                    match self.spec.role {
                        SearchFlightRole::Active => {
                            if let Some(start_w) = self.flight_start_width
                                && start_w <= SEARCH_NAV_MAX_WIDTH
                                && anchor.width() > SEARCH_NAV_MAX_WIDTH
                            {
                                self.start_tone_alpha = Some(0.0);
                                self.start_icon_size = Some(SEARCH_NAV_ICON_SIZE);
                            } else {
                                self.start_tone_alpha = None;
                                self.start_icon_size = None;
                            }
                        }
                        SearchFlightRole::Returning => {
                            self.start_tone_alpha = Some(1.0);
                            self.start_icon_size = Some(SEARCH_BAR_ICON_SIZE);
                        }
                    }
                }
            }
        } else {
            self.flight_start_width = None;
            self.start_tone_alpha = None;
            self.start_icon_size = None;
        }
        self.was_in_flight = in_flight;

        let set_mat = |engine: &mut UiEngine, slot: Option<Slot<Matrix>>, m: Matrix| -> Result<()> {
            if let Some(slot) = slot {
                engine.set_slot(slot, m)?;
            }
            Ok(())
        };
        let set_f32 = |engine: &mut UiEngine, slot: Option<Slot<f32>>, v: f32| -> Result<()> {
            if let Some(slot) = slot {
                engine.set_slot(slot, v)?;
            }
            Ok(())
        };

        if in_flight {
            set_mat(engine, self.slots.search_shift, sample.field_motion)?;
            set_mat(engine, self.slots.search_icon_shift, sample.icon_motion)?;
            set_mat(engine, self.slots.search_text_shift, sample.text_motion)?;
            set_mat(engine, self.slots.search_body_shift, sample.body_motion)?;
            set_f32(engine, self.slots.search_body_alpha, sample.search_body_alpha)?;
            set_f32(engine, self.slots.search_bg_alpha, sample.search_bg_alpha)?;
            set_mat(engine, self.slots.search_chrome_shift, sample.search_chrome_shift)?;
            set_f32(engine, self.slots.search_chrome_alpha, sample.search_chrome_alpha)?;
        } else {
            let id = Matrix::new_identity();
            set_mat(engine, self.slots.search_shift, id)?;
            set_mat(engine, self.slots.search_icon_shift, id)?;
            set_mat(engine, self.slots.search_text_shift, id)?;
            set_mat(engine, self.slots.search_body_shift, id)?;
            set_f32(engine, self.slots.search_body_alpha, 1.0)?;
            set_f32(engine, self.slots.search_bg_alpha, 1.0)?;
            set_mat(engine, self.slots.search_chrome_shift, id)?;
            set_f32(engine, self.slots.search_chrome_alpha, 1.0)?;
        }

        let (tone_alpha, visual_size, icon_scale) = match self.spec.role {
            SearchFlightRole::Active => {
                if in_flight
                    && let (Some(start_tone), Some(start_size)) =
                        (self.start_tone_alpha, self.start_icon_size)
                {
                    let p = if let Some(start_w) = self.flight_start_width
                        && (anchor.width() - start_w).abs() > 1.0
                    {
                        ((field.width() - start_w) / (anchor.width() - start_w)).clamp(0.0, 1.0)
                    } else {
                        sample.search_body_alpha.clamp(0.0, 1.0)
                    };
                    let tone = (start_tone + (1.0 - start_tone) * p).clamp(0.0, 1.0);
                    let size = start_size + (SEARCH_BAR_ICON_SIZE - start_size) * p;
                    (
                        tone,
                        size,
                        centered_scale_matrix(
                            size / self.spec.icon_base_size,
                            self.spec.icon_base_size,
                        ),
                    )
                } else {
                    (1.0, SEARCH_BAR_ICON_SIZE, Matrix::new_identity())
                }
            }
            SearchFlightRole::Returning => {
                if in_flight {
                    let start_tone = self.start_tone_alpha.unwrap_or(1.0);
                    let start_size = self.start_icon_size.unwrap_or(SEARCH_BAR_ICON_SIZE);
                    let body_ty = sample.body_motion.translate_y();
                    let p = if body_ty > 1e-4 {
                        (body_ty / 16.0).clamp(0.0, 1.0)
                    } else if let Some(start_w) = self.flight_start_width
                        && (start_w - anchor.width()).abs() > 1.0
                    {
                        ((start_w - field.width()) / (start_w - anchor.width())).clamp(0.0, 1.0)
                    } else if (1.0 - sample.search_body_alpha).abs() <= 1e-4
                        && (1.0 - sample.search_chrome_alpha).abs() <= 1e-4
                    {
                        0.0
                    } else {
                        (1.0 - sample.search_body_alpha).clamp(0.0, 1.0)
                    };
                    let tone = (start_tone * (1.0 - p)).clamp(0.0, 1.0);
                    let size = start_size + (SEARCH_NAV_ICON_SIZE - start_size) * p;
                    (
                        tone,
                        size,
                        centered_scale_matrix(
                            size / self.spec.icon_base_size,
                            self.spec.icon_base_size,
                        ),
                    )
                } else {
                    (0.0, SEARCH_NAV_ICON_SIZE, Matrix::new_identity())
                }
            }
        };
        set_f32(engine, self.slots.tone_alpha, tone_alpha)?;
        set_mat(engine, self.slots.icon_scale, icon_scale)?;

        let pill_translation =
            glass_space_transform(s, (anchor.left, anchor.top), (field.left, field.top));
        set_mat(engine, self.slots.pill_translation, pill_translation)?;

        if let Some(slot) = self.slots.pill_shape_rect {
            engine.set_slot(slot, [0.0, 0.0, field.width() * s, field.height() * s])?;
        }

        if let Some(gs) = self.slots.glass {
            let a = (field.width() * 0.5).max(0.5);
            let b = (field.height() * 0.5).max(0.5);
            let r = (a.min(b) - 0.45).max(0.5);
            let (oa, ob) = glass_optics(r, self.spec.performance);
            let nav_tone = if self.spec.nav_light { 1.0_f32 } else { 0.0_f32 };
            let search_tone = if self.spec.search_light { 1.0_f32 } else { 0.0_f32 };
            let glass_tone = nav_tone + (search_tone - nav_tone) * tone_alpha;
            engine.set_slot(
                gs.track_geom,
                [a, b, (a - 0.45).max(0.5), (b - 0.45).max(0.5)],
            )?;
            engine.set_slot(gs.optics_a, oa)?;
            engine.set_slot(gs.optics_b, ob)?;
            engine.set_slot(
                gs.viewport_meta,
                [field.left, field.top, 0.0, glass_tone],
            )?;
            engine.set_slot(
                gs.pointer_light,
                [field.left + 24.0, field.top + 4.0, 0.36, 0.0],
            )?;
        }

        if self.spec.role == SearchFlightRole::Returning {
            if sample.returning && !sample.finished {
                set_mat(engine, self.slots.overlay_hide, Matrix::new_identity())?;
                set_mat(engine, self.slots.nav_search_hide, crate::scene::hidden_shift())?;
            } else {
                // Atomic single-frame handoff on completion: hide overlay and reveal nav search.
                set_mat(engine, self.slots.overlay_hide, crate::scene::hidden_shift())?;
                set_mat(engine, self.slots.nav_search_hide, Matrix::new_identity())?;
            }
        }
        Ok(in_flight.then_some(SearchVisualCarry {
            tone_alpha,
            icon_visual_size: visual_size,
            body_alpha: sample.search_body_alpha,
            in_flight: true,
        }))
    }
}

/// Owner-thread store of pure-Rust glass lens springs and search-flight slot bindings.
#[derive(Default)]
pub(crate) struct GlassMotionStore {
    lenses: HashMap<u32, GlassLensBinding>,
    search_flights: HashMap<u32, SearchFlightBinding>,
    last_search_visual: Option<SearchVisualCarry>,
    next_id: u32,
}

impl GlassMotionStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn clear_bindings(&mut self) {
        self.lenses.clear();
        self.search_flights.clear();
        self.last_search_visual = None;
    }

    #[must_use]
    pub(crate) fn has_active_animations(&self) -> bool {
        self.lenses.values().any(GlassLensBinding::is_animating)
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn lens_len(&self) -> usize {
        self.lenses.len()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn search_flight_len(&self) -> usize {
        self.search_flights.len()
    }

    /// Steps all bound `GlassLensBinding` springs into their TS-owned LIM slots.
    pub(crate) fn sync_lenses(
        &mut self,
        engine: &mut UiEngine,
        now: Instant,
        flight: Option<crate::script::FullscreenFrame>,
    ) -> Result<()> {
        if self.lenses.is_empty() {
            return Ok(());
        }
        for binding in self.lenses.values_mut() {
            let anchor = if let Some(node) = binding.spec.anchor {
                if !engine.contains_node(node) {
                    continue;
                }
                let vp = engine.node_viewport(node)?;
                let size = engine.layout(node)?.size;
                Some(engine.spatial_snapshot(vp)?.map_rect(
                    Some(node),
                    None,
                    Rect::from_wh(size.width, size.height),
                )?)
            } else {
                None
            };
            binding.sample(engine, now, anchor, flight)?;
        }
        Ok(())
    }

    /// Drives all bound `SearchFlightBinding` slots from the sampled `RectFlight`.
    pub(crate) fn sync_search_flight(
        &mut self,
        engine: &mut UiEngine,
        sample: &SearchFlightSample,
    ) -> Result<()> {
        if self.search_flights.is_empty() {
            return Ok(());
        }
        let carry = self.last_search_visual;
        let mut next_carry: Option<SearchVisualCarry> = None;
        for binding in self.search_flights.values_mut() {
            if let Some(updated) = binding.apply(engine, sample, carry)? {
                next_carry = Some(updated);
            }
        }
        if let Some(updated) = next_carry {
            self.last_search_visual = Some(updated);
        } else if sample.finished || (!sample.active && !sample.returning) {
            self.last_search_visual = None;
        }
        Ok(())
    }

    fn alloc_id(&mut self) -> u32 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        while self.lenses.contains_key(&self.next_id)
            || self.search_flights.contains_key(&self.next_id)
        {
            self.next_id = self.next_id.wrapping_add(1).max(1);
        }
        self.next_id
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(ctx: &Ctx<'js>, res: Result<T, BindingError>) -> rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn parse_f32(val: &JsValue<'_>, field: &str) -> std::result::Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        i as f64
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!("TypeMismatch: expected number for '{field}'"));
    };
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    Ok(raw as f32)
}

fn parse_opt_f32(obj: &Object<'_>, field: &str, default: f32) -> std::result::Result<f32, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    parse_f32(&val, field)
}

fn parse_opt_bool(obj: &Object<'_>, field: &str, default: bool) -> std::result::Result<bool, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    val.as_bool()
        .ok_or_else(|| format!("TypeMismatch: expected boolean for '{field}'"))
}

fn parse_u32(val: &JsValue<'_>, field: &str) -> std::result::Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}'"
    ))
}

fn parse_rect4(obj: &Object<'_>, field: &str) -> std::result::Result<[f32; 4], String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let Some(arr) = val.as_array() else {
        return Err(format!("TypeMismatch: expected 4-tuple for '{field}'"));
    };
    if arr.len() != 4 {
        return Err(format!("InvalidSpec: '{field}' must have length 4"));
    }
    let mut out = [0.0f32; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        let item: JsValue<'_> = arr.get(i).map_err(|e| format!("JsError: {e}"))?;
        *slot = parse_f32(&item, field)?;
    }
    out[2] = out[2].max(0.0);
    out[3] = out[3].max(0.0);
    Ok(out)
}

fn parse_glass_slots_val<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    val: &JsValue<'js>,
) -> rquickjs::Result<Option<GlassBackdropSlots>> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(obj) = val.as_object() else {
        return Err(throw_js(ctx, "TypeMismatch: expected glassSlots object"));
    };
    let get_v4 = |name: &str| -> rquickjs::Result<Slot<[f32; 4]>> {
        let v: JsValue<'_> = obj.get(name)?;
        to_js_binding(ctx, eng.extract_slot_vec4(&v))
    };
    let lift_val: JsValue<'_> = obj.get("lensLift")?;
    let lens_lift = to_js_binding(ctx, eng.extract_slot_scalar(&lift_val))?;
    Ok(Some(GlassBackdropSlots {
        viewport_meta: get_v4("viewportMeta")?,
        track_geom: get_v4("trackGeom")?,
        lens_geom: get_v4("lensGeom")?,
        lens_state: get_v4("lensState")?,
        lens_lift,
        orb_geom: get_v4("orbGeom")?,
        optics_a: get_v4("opticsA")?,
        optics_b: get_v4("opticsB")?,
        pointer_light: get_v4("pointerLight")?,
        rim_color: get_v4("rimColor")?,
    }))
}

fn parse_optional_glass_slots<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    parent: &Object<'js>,
) -> rquickjs::Result<Option<GlassBackdropSlots>> {
    let val: JsValue<'js> = parent.get("glassSlots")?;
    parse_glass_slots_val(ctx, eng, &val)
}

fn parse_lens_spec(eng: &EngineHandle, val: &JsValue<'_>) -> std::result::Result<LensSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected lens spec object".to_owned());
    };
    let md_val: JsValue<'_> = obj
        .get("mountedDiameter")
        .map_err(|e| format!("JsError: {e}"))?;
    let mounted_diameter = if md_val.is_undefined() || md_val.is_null() {
        None
    } else {
        Some(parse_f32(&md_val, "mountedDiameter")?.max(1.0))
    };
    let node: Option<JsValue<'_>> = obj.get("anchorNode").map_err(|e| e.to_string())?;
    let anchor = node
        .filter(|v| !v.is_null() && !v.is_undefined())
        .map(|v| eng.extract_node_id(&v).map_err(|e| e.to_string()))
        .transpose()?;
    Ok(LensSpec {
        anchor,
        stage_width: parse_opt_f32(&obj, "stageWidth", 0.0)?.max(0.0),
        stage_height: parse_opt_f32(&obj, "stageHeight", 0.0)?.max(0.0),
        diameter: parse_opt_f32(&obj, "diameter", 64.0)?.max(1.0),
        mounted_diameter,
        dpr: clamp_glass_dpr(parse_opt_f32(&obj, "dpr", 1.0)?),
        space_scale: parse_opt_f32(&obj, "spaceScale", 1.0)?.max(0.01),
        performance: parse_opt_bool(&obj, "performance", false)?,
        shown: parse_opt_bool(&obj, "shown", false)?,
        reduced: parse_opt_bool(&obj, "reduced", false)?,
        follow_stage_flight: parse_opt_bool(&obj, "followStageFlight", false)?,
    })
}

fn parse_search_flight_spec(val: &JsValue<'_>) -> std::result::Result<SearchFlightSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected search flight spec object".to_owned());
    };
    let role_val: JsValue<'_> = obj.get("role").map_err(|e| format!("JsError: {e}"))?;
    let Some(role_str) = role_val.as_string().and_then(|s| s.to_string().ok()) else {
        return Err("TypeMismatch: expected string for 'role'".to_owned());
    };
    let role = match role_str.as_str() {
        "active" => SearchFlightRole::Active,
        "returning" => SearchFlightRole::Returning,
        other => {
            return Err(format!(
                "InvalidSpec: unsupported search flight role '{other}'"
            ));
        }
    };
    let light = parse_opt_bool(&obj, "light", true)?;
    let nav_light = parse_opt_bool(&obj, "navLight", light)?;
    let search_light = parse_opt_bool(&obj, "searchLight", light)?;
    let default_icon_base = match role {
        SearchFlightRole::Active => SEARCH_BAR_ICON_SIZE,
        SearchFlightRole::Returning => SEARCH_NAV_ICON_SIZE,
    };
    let icon_base_size = parse_opt_f32(&obj, "iconBaseSize", default_icon_base)?.max(1.0);
    Ok(SearchFlightSpec {
        role,
        dest_rect: parse_rect4(&obj, "destRect")?,
        dpr: clamp_glass_dpr(parse_opt_f32(&obj, "dpr", 1.0)?),
        space_scale: parse_opt_f32(&obj, "spaceScale", 1.0)?.max(0.01),
        nav_light,
        search_light,
        icon_base_size,
        performance: parse_opt_bool(&obj, "performance", false)?,
    })
}

fn opt_slot_matrix<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    obj: &Object<'js>,
    name: &str,
) -> rquickjs::Result<Option<Slot<Matrix>>> {
    let v: JsValue<'_> = obj.get(name)?;
    if v.is_undefined() || v.is_null() {
        return Ok(None);
    }
    Ok(Some(to_js_binding(ctx, eng.extract_slot_matrix(&v))?))
}

fn opt_slot_scalar<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    obj: &Object<'js>,
    name: &str,
) -> rquickjs::Result<Option<Slot<f32>>> {
    let v: JsValue<'_> = obj.get(name)?;
    if v.is_undefined() || v.is_null() {
        return Ok(None);
    }
    Ok(Some(to_js_binding(ctx, eng.extract_slot_scalar(&v))?))
}

fn opt_slot_vec4<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    obj: &Object<'js>,
    name: &str,
) -> rquickjs::Result<Option<Slot<[f32; 4]>>> {
    let v: JsValue<'_> = obj.get(name)?;
    if v.is_undefined() || v.is_null() {
        return Ok(None);
    }
    Ok(Some(to_js_binding(ctx, eng.extract_slot_vec4(&v))?))
}

/// Installs global `__lim_glass_motion` into the QuickJS context.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<GlassMotionStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bindLens(slots, spec) -> { id }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slots_val: JsValue<'js>,
                      spec_val: JsValue<'js>|
                      -> rquickjs::Result<Object<'js>> {
                    let Some(sobj) = slots_val.as_object() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected lens slots object"));
                    };
                    let slots = LensSlots {
                        translation: to_js_binding(
                            &ctx,
                            eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("translationSlot")?),
                        )?,
                        shape_rect: to_js_binding(
                            &ctx,
                            eng.extract_slot_vec4(&sobj.get::<_, JsValue<'_>>("shapeRectSlot")?),
                        )?,
                        opacity: to_js_binding(
                            &ctx,
                            eng.extract_slot_scalar(&sobj.get::<_, JsValue<'_>>("opacitySlot")?),
                        )?,
                        icon_matrix: to_js_binding(
                            &ctx,
                            eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("iconMatrixSlot")?),
                        )?,
                        hit_matrix: to_js_binding(
                            &ctx,
                            eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("hitMatrixSlot")?),
                        )?,
                        glass: parse_optional_glass_slots(&ctx, &eng, &sobj)?,
                    };
                    let spec = parse_lens_spec(&eng, &spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let now = crate::motion::now();
                    let mut binding = GlassLensBinding::new(slots, spec, now);

                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| binding.sample(engine, now, None, None)),
                    )?;

                    let mut guard = st.borrow_mut();
                    let id = guard.alloc_id();
                    guard.lenses.insert(id, binding);
                    let res = Object::new(ctx.clone())?;
                    res.set("id", id)?;
                    Ok(res)
                },
            )?,
        )?;
    }

    // updateLens(id, spec, glassSlots?) -> bool
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "updateLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: JsValue<'js>,
                      spec_val: JsValue<'js>,
                      glass_slots_val: Opt<JsValue<'js>>|
                      -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    let spec = parse_lens_spec(&eng, &spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let next_glass = match glass_slots_val.0 {
                        Some(val) if !val.is_undefined() => {
                            Some(parse_glass_slots_val(&ctx, &eng, &val)?)
                        }
                        _ => None,
                    };
                    let now = crate::motion::now();
                    let mut guard = st.borrow_mut();
                    let Some(binding) = guard.lenses.get_mut(&id) else {
                        return Ok(false);
                    };
                    if let Some(glass) = next_glass {
                        binding.slots.glass = glass;
                    }
                    binding.update(spec, now, spec.follow_stage_flight);
                    Ok(true)
                },
            )?,
        )?;
    }

    // unbindLens(id) -> bool
    {
        let st = Rc::clone(&store);
        ns.set(
            "unbindLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: JsValue<'js>| -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    Ok(st.borrow_mut().lenses.remove(&id).is_some())
                },
            )?,
        )?;
    }

    // bindSearchFlight(slots, spec) -> { id }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindSearchFlight",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slots_val: JsValue<'js>,
                      spec_val: JsValue<'js>|
                      -> rquickjs::Result<Object<'js>> {
                    let Some(sobj) = slots_val.as_object() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected search flight slots object",
                        ));
                    };
                    let slots = SearchFlightSlots {
                        search_shift: opt_slot_matrix(&ctx, &eng, &sobj, "searchShift")?,
                        search_icon_shift: opt_slot_matrix(&ctx, &eng, &sobj, "searchIconShift")?,
                        search_text_shift: opt_slot_matrix(&ctx, &eng, &sobj, "searchTextShift")?,
                        search_body_shift: opt_slot_matrix(&ctx, &eng, &sobj, "searchBodyShift")?,
                        search_body_alpha: opt_slot_scalar(&ctx, &eng, &sobj, "searchBodyAlpha")?,
                        search_bg_alpha: opt_slot_scalar(&ctx, &eng, &sobj, "searchBgAlpha")?,
                        search_chrome_shift: opt_slot_matrix(
                            &ctx,
                            &eng,
                            &sobj,
                            "searchChromeShift",
                        )?,
                        search_chrome_alpha: opt_slot_scalar(
                            &ctx,
                            &eng,
                            &sobj,
                            "searchChromeAlpha",
                        )?,
                        pill_translation: opt_slot_matrix(&ctx, &eng, &sobj, "pillTranslation")?,
                        pill_shape_rect: opt_slot_vec4(&ctx, &eng, &sobj, "pillShapeRect")?,
                        icon_scale: opt_slot_matrix(&ctx, &eng, &sobj, "iconScale")?,
                        tone_alpha: opt_slot_scalar(&ctx, &eng, &sobj, "toneAlpha")?,
                        overlay_hide: opt_slot_matrix(&ctx, &eng, &sobj, "overlayHide")?,
                        nav_search_hide: opt_slot_matrix(&ctx, &eng, &sobj, "navSearchHide")?,
                        glass: parse_optional_glass_slots(&ctx, &eng, &sobj)?,
                    };
                    let spec = parse_search_flight_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let mut guard = st.borrow_mut();
                    let id = guard.alloc_id();
                    guard.search_flights.insert(
                        id,
                        SearchFlightBinding {
                            slots,
                            spec,
                            was_in_flight: false,
                            flight_start_width: None,
                            start_tone_alpha: None,
                            start_icon_size: None,
                        },
                    );
                    let res = Object::new(ctx.clone())?;
                    res.set("id", id)?;
                    Ok(res)
                },
            )?,
        )?;
    }

    // updateSearchFlight(id, spec, glassSlots?) -> bool
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "updateSearchFlight",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: JsValue<'js>,
                      spec_val: JsValue<'js>,
                      glass_slots_val: Opt<JsValue<'js>>|
                      -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    let spec = parse_search_flight_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let next_glass = match glass_slots_val.0 {
                        Some(val) if !val.is_undefined() => {
                            Some(parse_glass_slots_val(&ctx, &eng, &val)?)
                        }
                        _ => None,
                    };
                    let mut guard = st.borrow_mut();
                    let Some(binding) = guard.search_flights.get_mut(&id) else {
                        return Ok(false);
                    };
                    if let Some(glass) = next_glass {
                        binding.slots.glass = glass;
                    }
                    binding.spec = spec;
                    Ok(true)
                },
            )?,
        )?;
    }

    // unbindSearchFlight(id) -> bool
    {
        let st = store;
        ns.set(
            "unbindSearchFlight",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: JsValue<'js>| -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    Ok(st.borrow_mut().search_flights.remove(&id).is_some())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_glass_motion", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lens_spring_reverses_smoothly_and_settles_idle() -> Result<()> {
        let mut engine = UiEngine::new();
        let slots = LensSlots {
            translation: engine.create_slot(Matrix::new_identity()),
            shape_rect: engine.create_slot([0.0; 4]),
            opacity: engine.create_slot(0.0_f32),
            icon_matrix: engine.create_slot(Matrix::new_identity()),
            hit_matrix: engine.create_slot(Matrix::new_identity()),
            glass: None,
        };
        let t0 = Instant::now();
        let spec = LensSpec {
            anchor: None,
            stage_width: 640.0,
            stage_height: 360.0,
            diameter: 64.0,
            mounted_diameter: None,
            dpr: 2.0,
            space_scale: 2.0,
            performance: false,
            shown: true,
            reduced: false,
            follow_stage_flight: true,
        };
        let mut store = GlassMotionStore::new();
        let id = store.alloc_id();
        store
            .lenses
            .insert(id, GlassLensBinding::new(slots, spec, t0));
        assert!(store.has_active_animations());

        // Mid-flight at 160ms: alpha saturated, scale approaching 1, still animating.
        store.sync_lenses(&mut engine, t0 + Duration::from_millis(160), None)?;
        assert!(store.has_active_animations());
        assert!((*engine.get_slot(slots.opacity)? - 1.0).abs() < 1e-4);

        // Reverse mid-flight -> smoothly retracts and settles at 0 after remaining 160ms.
        let mut hide = spec;
        hide.shown = false;
        store
            .lenses
            .get_mut(&id)
            .unwrap()
            .update(hide, t0 + Duration::from_millis(160), false);
        store.sync_lenses(&mut engine, t0 + Duration::from_millis(320), None)?;
        assert!(!store.has_active_animations());
        assert!(*engine.get_slot(slots.opacity)? <= 1e-4);
        assert_eq!(store.lens_len(), 1);
        Ok(())
    }

    #[test]
    fn returning_search_flight_performs_atomic_single_frame_handoff() -> Result<()> {
        let mut engine = UiEngine::new();
        let overlay_hide = engine.create_slot(Matrix::new_identity());
        let nav_search_hide = engine.create_slot(Matrix::new_identity());
        let pill_translation = engine.create_slot(Matrix::new_identity());
        let pill_shape_rect = engine.create_slot([0.0; 4]);
        let icon_scale = engine.create_slot(Matrix::new_identity());
        let tone_alpha = engine.create_slot(1.0_f32);
        let search_bg_alpha = engine.create_slot(1.0_f32);
        let slots = SearchFlightSlots {
            search_shift: None,
            search_icon_shift: None,
            search_text_shift: None,
            search_body_shift: None,
            search_body_alpha: None,
            search_bg_alpha: Some(search_bg_alpha),
            search_chrome_shift: None,
            search_chrome_alpha: None,
            pill_translation: Some(pill_translation),
            pill_shape_rect: Some(pill_shape_rect),
            icon_scale: Some(icon_scale),
            tone_alpha: Some(tone_alpha),
            overlay_hide: Some(overlay_hide),
            nav_search_hide: Some(nav_search_hide),
            glass: None,
        };
        let mut store = GlassMotionStore::new();
        let id = store.alloc_id();
        store.search_flights.insert(
            id,
            SearchFlightBinding {
                slots,
                spec: SearchFlightSpec {
                    role: SearchFlightRole::Returning,
                    dest_rect: [314.0, 756.0, 60.0, 60.0],
                    dpr: 2.0,
                    space_scale: 2.0,
                    nav_light: false,
                    search_light: true,
                    icon_base_size: SEARCH_NAV_ICON_SIZE,
                    performance: false,
                },
                was_in_flight: false,
                flight_start_width: None,
                start_tone_alpha: None,
                start_icon_size: None,
            },
        );
        // Frame 0 (p = 0): matches leaving search bar (20dp icon -> scale 0.8 around 12.5, toneAlpha = 1.0).
        let start_sample = SearchFlightSample {
            active: false,
            returning: true,
            finished: false,
            field: Rect::from_xywh(16.0, 200.0, 294.0, 52.0),
            dest: Rect::from_xywh(314.0, 756.0, 60.0, 60.0),
            field_motion: Matrix::new_identity(),
            icon_motion: Matrix::new_identity(),
            text_motion: Matrix::new_identity(),
            body_motion: Matrix::new_identity(),
            search_body_alpha: 1.0,
            search_bg_alpha: 1.0,
            search_chrome_shift: Matrix::new_identity(),
            search_chrome_alpha: 1.0,
        };
        store.sync_search_flight(&mut engine, &start_sample)?;
        assert!((*engine.get_slot(tone_alpha)? - 1.0).abs() < 1e-4);
        assert!((*engine.get_slot(search_bg_alpha)? - 1.0).abs() < 1e-4);
        assert!((engine.get_slot(icon_scale)?.scale_x() - 0.8).abs() < 1e-4);
        assert!((engine.get_slot(icon_scale)?.translate_x() - 2.5).abs() < 1e-4);

        // Mid-flight (p = 0.5, body_ty = 8.0): toneAlpha = 0.5, bgAlpha = 0.42, icon size = 22.5dp (scale 0.9).
        let mid_sample = SearchFlightSample {
            field: Rect::from_xywh(100.0, 400.0, 200.0, 56.0),
            body_motion: Matrix::translate((0.0, 8.0)),
            search_body_alpha: 0.5,
            search_bg_alpha: 0.42,
            search_chrome_alpha: 0.5,
            ..start_sample
        };
        store.sync_search_flight(&mut engine, &mid_sample)?;
        assert_eq!(*engine.get_slot(overlay_hide)?, Matrix::new_identity());
        assert_eq!(*engine.get_slot(nav_search_hide)?, crate::scene::hidden_shift());
        assert_eq!(*engine.get_slot(pill_shape_rect)?, [0.0, 0.0, 400.0, 112.0]);
        assert!((engine.get_slot(pill_translation)?.scale_x() - 0.5).abs() < 1e-5);
        assert!((*engine.get_slot(tone_alpha)? - 0.5).abs() < 1e-4);
        assert!((*engine.get_slot(search_bg_alpha)? - 0.42).abs() < 1e-4);
        assert!((engine.get_slot(icon_scale)?.scale_x() - 0.9).abs() < 1e-4);

        // Completion (p = 1, finished): toneAlpha = 0.0, searchBgAlpha resets to 1.0, iconScale = 1.0 (25dp), atomic handoff.
        let end_sample = SearchFlightSample {
            finished: true,
            ..mid_sample
        };
        store.sync_search_flight(&mut engine, &end_sample)?;
        assert_eq!(*engine.get_slot(overlay_hide)?, crate::scene::hidden_shift());
        assert_eq!(*engine.get_slot(nav_search_hide)?, Matrix::new_identity());
        assert!(engine.get_slot(tone_alpha)?.abs() < 1e-4);
        assert!((*engine.get_slot(search_bg_alpha)? - 1.0).abs() < 1e-4);
        assert_eq!(*engine.get_slot(icon_scale)?, Matrix::new_identity());
        assert_eq!(store.search_flight_len(), 1);
        Ok(())
    }

    #[test]
    fn active_search_flight_interpolates_icon_scale_and_tone_only_from_nav_button() -> Result<()> {
        let mut engine = UiEngine::new();
        let icon_scale = engine.create_slot(Matrix::new_identity());
        let tone_alpha = engine.create_slot(1.0_f32);
        let viewport_meta = engine.create_slot([0.0; 4]);
        let track_geom = engine.create_slot([0.0; 4]);
        let lens_geom = engine.create_slot([0.0; 4]);
        let lens_state = engine.create_slot([0.0; 4]);
        let lens_lift = engine.create_slot(0.0_f32);
        let orb_geom = engine.create_slot([0.0; 4]);
        let optics_a = engine.create_slot([0.0; 4]);
        let optics_b = engine.create_slot([0.0; 4]);
        let pointer_light = engine.create_slot([0.0; 4]);
        let rim_color = engine.create_slot([0.0; 4]);
        let slots = SearchFlightSlots {
            search_shift: None,
            search_icon_shift: None,
            search_text_shift: None,
            search_body_shift: None,
            search_body_alpha: None,
            search_bg_alpha: None,
            search_chrome_shift: None,
            search_chrome_alpha: None,
            pill_translation: None,
            pill_shape_rect: None,
            icon_scale: Some(icon_scale),
            tone_alpha: Some(tone_alpha),
            overlay_hide: None,
            nav_search_hide: None,
            glass: Some(GlassBackdropSlots {
                viewport_meta,
                track_geom,
                lens_geom,
                lens_state,
                lens_lift,
                orb_geom,
                optics_a,
                optics_b,
                pointer_light,
                rim_color,
            }),
        };
        let mut store = GlassMotionStore::new();
        let id = store.alloc_id();
        store.search_flights.insert(
            id,
            SearchFlightBinding {
                slots,
                spec: SearchFlightSpec {
                    role: SearchFlightRole::Active,
                    dest_rect: [16.0, 200.0, 300.0, 52.0],
                    dpr: 2.0,
                    space_scale: 2.0,
                    nav_light: false,
                    search_light: true,
                    icon_base_size: SEARCH_BAR_ICON_SIZE,
                    performance: false,
                },
                was_in_flight: false,
                flight_start_width: None,
                start_tone_alpha: None,
                start_icon_size: None,
            },
        );

        let dest = Rect::from_xywh(16.0, 200.0, 300.0, 52.0);
        // Opening from 60x60 nav search button at p = 0: tone = 0 (dark nav), icon = 25dp (1.25x around 10).
        let open_start = SearchFlightSample {
            active: true,
            returning: false,
            finished: false,
            field: Rect::from_xywh(314.0, 756.0, 60.0, 60.0),
            dest,
            field_motion: Matrix::new_identity(),
            icon_motion: Matrix::new_identity(),
            text_motion: Matrix::new_identity(),
            body_motion: Matrix::new_identity(),
            search_body_alpha: 0.0,
            search_bg_alpha: 0.0,
            search_chrome_shift: Matrix::new_identity(),
            search_chrome_alpha: 0.0,
        };
        store.sync_search_flight(&mut engine, &open_start)?;
        assert!(engine.get_slot(tone_alpha)?.abs() < 1e-4);
        assert!(engine.get_slot(viewport_meta)?[3].abs() < 1e-4);
        assert!((engine.get_slot(icon_scale)?.scale_x() - 1.25).abs() < 1e-4);
        assert!((engine.get_slot(icon_scale)?.translate_x() + 2.5).abs() < 1e-4);

        // Mid-flight (width = 180 = 60 + 0.5 * 240 -> p = 0.5): tone = 0.5, icon = 22.5dp (1.125x).
        let open_mid = SearchFlightSample {
            field: Rect::from_xywh(165.0, 478.0, 180.0, 56.0),
            ..open_start
        };
        store.sync_search_flight(&mut engine, &open_mid)?;
        assert!((*engine.get_slot(tone_alpha)? - 0.5).abs() < 1e-4);
        assert!((engine.get_slot(viewport_meta)?[3] - 0.5).abs() < 1e-4);
        assert!((engine.get_slot(icon_scale)?.scale_x() - 1.125).abs() < 1e-4);

        // Settled at search bar: tone = 1.0 (light search bar), icon = 20dp (identity).
        let open_end = SearchFlightSample {
            finished: true,
            ..open_mid
        };
        store.sync_search_flight(&mut engine, &open_end)?;
        assert!((*engine.get_slot(tone_alpha)? - 1.0).abs() < 1e-4);
        assert!((engine.get_slot(viewport_meta)?[3] - 1.0).abs() < 1e-4);
        assert_eq!(*engine.get_slot(icon_scale)?, Matrix::new_identity());

        // Subsequent Idle -> Results morph (start width 300 > 60.5): tone stays 1.0, icon stays identity.
        let idle_to_results = SearchFlightSample {
            active: true,
            returning: false,
            finished: false,
            field: Rect::from_xywh(16.0, 200.0, 300.0, 52.0),
            dest: Rect::from_xywh(60.0, 24.0, 320.0, 48.0),
            ..open_start
        };
        store.sync_search_flight(&mut engine, &idle_to_results)?;
        assert!((*engine.get_slot(tone_alpha)? - 1.0).abs() < 1e-4);
        assert_eq!(*engine.get_slot(icon_scale)?, Matrix::new_identity());
        Ok(())
    }

    #[test]
    fn c2_12_active_flight_interrupted_by_returning_preserves_continuous_tone_and_icon_scale()
    -> Result<()> {
        let mut engine = UiEngine::new();
        let active_icon_scale = engine.create_slot(Matrix::new_identity());
        let active_tone_alpha = engine.create_slot(0.0_f32);
        let ret_icon_scale = engine.create_slot(Matrix::new_identity());
        let ret_tone_alpha = engine.create_slot(1.0_f32);

        let mut store = GlassMotionStore::new();
        let active_id = store.alloc_id();
        store.search_flights.insert(
            active_id,
            SearchFlightBinding {
                slots: SearchFlightSlots {
                    search_shift: None,
                    search_icon_shift: None,
                    search_text_shift: None,
                    search_body_shift: None,
                    search_body_alpha: None,
                    search_bg_alpha: None,
                    search_chrome_shift: None,
                    search_chrome_alpha: None,
                    pill_translation: None,
                    pill_shape_rect: None,
                    icon_scale: Some(active_icon_scale),
                    tone_alpha: Some(active_tone_alpha),
                    overlay_hide: None,
                    nav_search_hide: None,
                    glass: None,
                },
                spec: SearchFlightSpec {
                    role: SearchFlightRole::Active,
                    dest_rect: [16.0, 200.0, 300.0, 52.0],
                    dpr: 2.0,
                    space_scale: 2.0,
                    nav_light: false,
                    search_light: true,
                    icon_base_size: SEARCH_BAR_ICON_SIZE,
                    performance: false,
                },
                was_in_flight: false,
                flight_start_width: None,
                start_tone_alpha: None,
                start_icon_size: None,
            },
        );

        let active_dest = Rect::from_xywh(16.0, 200.0, 300.0, 52.0);
        let open_start = SearchFlightSample {
            active: true,
            returning: false,
            finished: false,
            field: Rect::from_xywh(314.0, 756.0, 60.0, 60.0),
            dest: active_dest,
            field_motion: Matrix::new_identity(),
            icon_motion: Matrix::new_identity(),
            text_motion: Matrix::new_identity(),
            body_motion: Matrix::new_identity(),
            search_body_alpha: 0.0,
            search_bg_alpha: 0.0,
            search_chrome_shift: Matrix::new_identity(),
            search_chrome_alpha: 0.0,
        };
        store.sync_search_flight(&mut engine, &open_start)?;

        // Advance Active flight to p = 0.4 (width = 60 + 0.4 * 240 = 156): tone = 0.4, icon = 23.0dp (1.15x).
        let open_p40 = SearchFlightSample {
            field: Rect::from_xywh(194.8, 533.6, 156.0, 56.8),
            search_body_alpha: 0.4,
            search_bg_alpha: 0.4,
            ..open_start
        };
        store.sync_search_flight(&mut engine, &open_p40)?;
        assert!((*engine.get_slot(active_tone_alpha)? - 0.4).abs() < 1e-4);
        assert!((engine.get_slot(active_icon_scale)?.scale_x() - 1.15).abs() < 1e-4);

        // Interrupt immediately: Active unmounts and Returning mounts starting from width = 156.0.
        store.search_flights.remove(&active_id);
        let ret_id = store.alloc_id();
        store.search_flights.insert(
            ret_id,
            SearchFlightBinding {
                slots: SearchFlightSlots {
                    search_shift: None,
                    search_icon_shift: None,
                    search_text_shift: None,
                    search_body_shift: None,
                    search_body_alpha: None,
                    search_bg_alpha: None,
                    search_chrome_shift: None,
                    search_chrome_alpha: None,
                    pill_translation: None,
                    pill_shape_rect: None,
                    icon_scale: Some(ret_icon_scale),
                    tone_alpha: Some(ret_tone_alpha),
                    overlay_hide: None,
                    nav_search_hide: None,
                    glass: None,
                },
                spec: SearchFlightSpec {
                    role: SearchFlightRole::Returning,
                    dest_rect: [314.0, 756.0, 60.0, 60.0],
                    dpr: 2.0,
                    space_scale: 2.0,
                    nav_light: false,
                    search_light: true,
                    icon_base_size: SEARCH_NAV_ICON_SIZE,
                    performance: false,
                },
                was_in_flight: false,
                flight_start_width: None,
                start_tone_alpha: None,
                start_icon_size: None,
            },
        );

        // Returning frame 0 (p = 0): MUST continue from tone = 0.4 and visual size = 23.0dp (23/25 = 0.92x), zero jump!
        let ret_start = SearchFlightSample {
            active: false,
            returning: true,
            finished: false,
            field: Rect::from_xywh(194.8, 533.6, 156.0, 56.8),
            dest: Rect::from_xywh(314.0, 756.0, 60.0, 60.0),
            field_motion: Matrix::new_identity(),
            icon_motion: Matrix::new_identity(),
            text_motion: Matrix::new_identity(),
            body_motion: Matrix::new_identity(),
            search_body_alpha: 1.0,
            search_bg_alpha: 1.0,
            search_chrome_shift: Matrix::new_identity(),
            search_chrome_alpha: 1.0,
        };
        store.sync_search_flight(&mut engine, &ret_start)?;
        assert!((*engine.get_slot(ret_tone_alpha)? - 0.4).abs() < 1e-4);
        assert!((engine.get_slot(ret_icon_scale)?.scale_x() - 0.92).abs() < 1e-4);

        // Returning mid-flight (p = 0.5, body_ty = 8.0): tone = 0.2, icon = 24.0dp (24/25 = 0.96x).
        let ret_mid = SearchFlightSample {
            field: Rect::from_xywh(254.4, 644.8, 108.0, 58.4),
            body_motion: Matrix::translate((0.0, 8.0)),
            search_body_alpha: 0.5,
            search_bg_alpha: 0.5,
            search_chrome_alpha: 0.5,
            ..ret_start
        };
        store.sync_search_flight(&mut engine, &ret_mid)?;
        assert!((*engine.get_slot(ret_tone_alpha)? - 0.2).abs() < 1e-4);
        assert!((engine.get_slot(ret_icon_scale)?.scale_x() - 0.96).abs() < 1e-4);

        // Settled: tone = 0.0, icon = 25dp (identity), carry cleared.
        let ret_end = SearchFlightSample {
            finished: true,
            ..ret_mid
        };
        store.sync_search_flight(&mut engine, &ret_end)?;
        assert!(engine.get_slot(ret_tone_alpha)?.abs() < 1e-4);
        assert_eq!(*engine.get_slot(ret_icon_scale)?, Matrix::new_identity());
        assert!(store.last_search_visual.is_none());
        Ok(())
    }

    #[test]
    fn c2_12_returning_flight_interrupted_by_active_preserves_continuous_tone_and_icon_scale()
    -> Result<()> {
        let mut engine = UiEngine::new();
        let ret_icon_scale = engine.create_slot(Matrix::new_identity());
        let ret_tone_alpha = engine.create_slot(1.0_f32);
        let active_icon_scale = engine.create_slot(Matrix::new_identity());
        let active_tone_alpha = engine.create_slot(0.0_f32);

        let mut store = GlassMotionStore::new();
        let ret_id = store.alloc_id();
        store.search_flights.insert(
            ret_id,
            SearchFlightBinding {
                slots: SearchFlightSlots {
                    search_shift: None,
                    search_icon_shift: None,
                    search_text_shift: None,
                    search_body_shift: None,
                    search_body_alpha: None,
                    search_bg_alpha: None,
                    search_chrome_shift: None,
                    search_chrome_alpha: None,
                    pill_translation: None,
                    pill_shape_rect: None,
                    icon_scale: Some(ret_icon_scale),
                    tone_alpha: Some(ret_tone_alpha),
                    overlay_hide: None,
                    nav_search_hide: None,
                    glass: None,
                },
                spec: SearchFlightSpec {
                    role: SearchFlightRole::Returning,
                    dest_rect: [314.0, 756.0, 60.0, 60.0],
                    dpr: 2.0,
                    space_scale: 2.0,
                    nav_light: false,
                    search_light: true,
                    icon_base_size: SEARCH_NAV_ICON_SIZE,
                    performance: false,
                },
                was_in_flight: false,
                flight_start_width: None,
                start_tone_alpha: None,
                start_icon_size: None,
            },
        );

        let ret_start = SearchFlightSample {
            active: false,
            returning: true,
            finished: false,
            field: Rect::from_xywh(16.0, 200.0, 300.0, 52.0),
            dest: Rect::from_xywh(314.0, 756.0, 60.0, 60.0),
            field_motion: Matrix::new_identity(),
            icon_motion: Matrix::new_identity(),
            text_motion: Matrix::new_identity(),
            body_motion: Matrix::new_identity(),
            search_body_alpha: 1.0,
            search_bg_alpha: 1.0,
            search_chrome_shift: Matrix::new_identity(),
            search_chrome_alpha: 1.0,
        };
        store.sync_search_flight(&mut engine, &ret_start)?;

        // Advance Returning to p = 0.4 (body_ty = 6.4, width = 204.0): tone = 0.6, icon = 22.0dp (22/25 = 0.88x).
        let ret_p40 = SearchFlightSample {
            field: Rect::from_xywh(135.2, 422.4, 204.0, 55.2),
            body_motion: Matrix::translate((0.0, 6.4)),
            search_body_alpha: 0.6,
            search_bg_alpha: 0.6,
            search_chrome_alpha: 0.6,
            ..ret_start
        };
        store.sync_search_flight(&mut engine, &ret_p40)?;
        assert!((*engine.get_slot(ret_tone_alpha)? - 0.6).abs() < 1e-4);
        assert!((engine.get_slot(ret_icon_scale)?.scale_x() - 0.88).abs() < 1e-4);

        // Interrupt mid-return: Returning unmounts and Active mounts from mid-flight width 204.0 (> 60.5!).
        store.search_flights.remove(&ret_id);
        let active_id = store.alloc_id();
        store.search_flights.insert(
            active_id,
            SearchFlightBinding {
                slots: SearchFlightSlots {
                    search_shift: None,
                    search_icon_shift: None,
                    search_text_shift: None,
                    search_body_shift: None,
                    search_body_alpha: None,
                    search_bg_alpha: None,
                    search_chrome_shift: None,
                    search_chrome_alpha: None,
                    pill_translation: None,
                    pill_shape_rect: None,
                    icon_scale: Some(active_icon_scale),
                    tone_alpha: Some(active_tone_alpha),
                    overlay_hide: None,
                    nav_search_hide: None,
                    glass: None,
                },
                spec: SearchFlightSpec {
                    role: SearchFlightRole::Active,
                    dest_rect: [16.0, 200.0, 300.0, 52.0],
                    dpr: 2.0,
                    space_scale: 2.0,
                    nav_light: false,
                    search_light: true,
                    icon_base_size: SEARCH_BAR_ICON_SIZE,
                    performance: false,
                },
                was_in_flight: false,
                flight_start_width: None,
                start_tone_alpha: None,
                start_icon_size: None,
            },
        );

        // Active frame 0 (width = 204.0): MUST continue from tone = 0.6 and icon = 22.0dp (22/20 = 1.1x), zero jump!
        let active_start = SearchFlightSample {
            active: true,
            returning: false,
            finished: false,
            field: Rect::from_xywh(135.2, 422.4, 204.0, 55.2),
            dest: Rect::from_xywh(16.0, 200.0, 300.0, 52.0),
            field_motion: Matrix::new_identity(),
            icon_motion: Matrix::new_identity(),
            text_motion: Matrix::new_identity(),
            body_motion: Matrix::new_identity(),
            search_body_alpha: 0.0,
            search_bg_alpha: 0.0,
            search_chrome_shift: Matrix::new_identity(),
            search_chrome_alpha: 0.0,
        };
        store.sync_search_flight(&mut engine, &active_start)?;
        assert!((*engine.get_slot(active_tone_alpha)? - 0.6).abs() < 1e-4);
        assert!((engine.get_slot(active_icon_scale)?.scale_x() - 1.1).abs() < 1e-4);

        // Active mid-flight (p = 0.5, width = 252.0): tone = 0.8, icon = 21.0dp (21/20 = 1.05x).
        let active_mid = SearchFlightSample {
            field: Rect::from_xywh(75.6, 311.2, 252.0, 53.6),
            search_body_alpha: 0.5,
            search_bg_alpha: 0.5,
            ..active_start
        };
        store.sync_search_flight(&mut engine, &active_mid)?;
        assert!((*engine.get_slot(active_tone_alpha)? - 0.8).abs() < 1e-4);
        assert!((engine.get_slot(active_icon_scale)?.scale_x() - 1.05).abs() < 1e-4);

        // Settled: tone = 1.0, icon = 20dp (identity), carry cleared.
        let active_end = SearchFlightSample {
            finished: true,
            ..active_mid
        };
        store.sync_search_flight(&mut engine, &active_end)?;
        assert!((*engine.get_slot(active_tone_alpha)? - 1.0).abs() < 1e-4);
        assert_eq!(*engine.get_slot(active_icon_scale)?, Matrix::new_identity());
        assert!(store.last_search_visual.is_none());
        Ok(())
    }
}
