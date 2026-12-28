//! Unified animated switchers (text tabs, segmented controls, and scrollable
//! pill strips). Every surface shares one 160 ms clock, retargetable indicator
//! motion, and synchronized content fade.
use crate::{
    motion::{Curve, FrameClock, STANDARD},
    ui::Ui,
};
use anyhow::Result;
use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, NodeShape, Reactive, Slot, UiEngine, VisualSpec};
use skia_safe::{Color, Rect};
use std::collections::HashMap;

pub(crate) struct Motion {
    pub indicator: Slot<[f32; 2]>,
    pub opacity: Slot<f32>,
    translate: Slot<skia_safe::Matrix>,
    shift: [f32; 2],
    motion: Option<(FrameClock, [f32; 2], [f32; 2])>,
}
impl Motion {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            indicator: engine.create_slot([4., 24.]),
            opacity: engine.create_slot(1.),
            translate: engine.create_slot(skia_safe::Matrix::new_identity()),
            shift: [0.; 2],
            motion: None,
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        engine.destroy_slot(self.indicator)?;
        engine.destroy_slot(self.opacity)?;
        engine.destroy_slot(self.translate)?;
        self.motion = None;
        Ok(())
    }
    pub fn start(&mut self, engine: &UiEngine, reduced: bool, from: [f32; 2], to: [f32; 2]) {
        if reduced {
            self.stop();
            return;
        }
        let start = if self.active() && self.shift == [0.; 2] {
            engine.get_slot(self.indicator).copied().unwrap_or(from)
        } else {
            from
        };
        self.shift = [0.; 2];
        self.motion = Some((FrameClock::default(), start, to));
    }
    pub fn slide(&mut self, reduced: bool, offset: [f32; 2]) {
        self.shift = offset;
        self.motion = (!reduced).then(|| (FrameClock::default(), [0.; 2], [0.; 2]));
    }
    pub fn active(&self) -> bool {
        self.motion.is_some()
    }
    pub fn stop(&mut self) {
        self.motion = None;
    }

    pub fn finish(&mut self) -> bool {
        if self
            .motion
            .as_ref()
            .is_some_and(|(clock, _, _)| clock.finished())
        {
            self.stop();
            return true;
        }
        false
    }

    pub fn sample(&mut self, engine: &mut UiEngine, reduced: bool) -> Result<()> {
        let Some((clock, from, to)) = &mut self.motion else {
            return Ok(());
        };
        let t = if reduced {
            1.
        } else {
            Curve::Smooth.eval(clock.advance(crate::motion::now(), STANDARD))
        };
        engine.set_slot(
            self.indicator,
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t),
        )?;
        let [x, y] = self.shift;
        engine.set_slot(
            self.translate,
            skia_safe::Matrix::translate((x * (1. - t), y * (1. - t))),
        )?;
        engine.set_slot(
            self.opacity,
            if self.shift == [0.; 2] {
                0.45 + 0.55 * t
            } else {
                0.15 + 0.85 * t
            },
        )?;
        if reduced {
            self.stop();
        }
        Ok(())
    }
}

pub(crate) fn underline(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    width: f32,
    at: [f32; 2],
    state: Option<&Motion>,
) {
    let slot = state
        .filter(|v| v.active() && v.shift == [0.; 2])
        .map(|v| v.indicator);
    line(ui, x, y, width, at, slot);
}

fn line(ui: &mut Ui<'_>, x: f32, y: f32, width: f32, at: [f32; 2], slot: Option<Slot<[f32; 2]>>) {
    let Some(slot) = slot else {
        ui.rect(x + at[0], y, at[1], 3., 1.5, ui.p.ink);
        return;
    };
    let shape = Reactive::dynamic([slot.into()], move |ctx| {
        let [left, width] = *ctx.read(slot)?;
        Ok(NodeShape::RRect(skia_safe::RRect::new_rect_xy(
            Rect::from_xywh(left, 0., width, 3.),
            1.5,
            1.5,
        )))
    });
    ui.scene.add(
        ui.engine,
        ui.parent,
        Rect::from_xywh(x, y, width, 3.),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            shape,
            content: vec![DrawOp::Shape {
                geometry: None,
                paint: Reactive::Static(crate::scene::fill(ui.p.ink)),
                bounds: BoundsPolicy::Auto,
            }],
            ..Default::default()
        },
    );
}

fn capsule(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    track_w: f32,
    h: f32,
    at: [f32; 2],
    bg: Color,
    border: Option<Color>,
    elevated_shadow: bool,
    slot: Option<Slot<[f32; 2]>>,
) {
    let rad = h * 0.5;
    let Some(slot) = slot else {
        if elevated_shadow {
            crate::components::panel_shadow(ui, x + at[0], y, at[1], h, rad, false);
        }
        crate::components::pill(ui, Rect::from_xywh(x + at[0], y, at[1], h), bg, border);
        return;
    };
    let shape = Reactive::dynamic([slot.into()], move |ctx| {
        let [left, width] = *ctx.read(slot)?;
        let r = h.min(width) * 0.5;
        Ok(NodeShape::RRect(skia_safe::RRect::new_rect_xy(
            Rect::from_xywh(left, 0., width.max(1.), h),
            r,
            r,
        )))
    });
    let mut content = vec![DrawOp::Shape {
        geometry: None,
        paint: Reactive::Static(crate::scene::fill(bg)),
        bounds: BoundsPolicy::Auto,
    }];
    if let Some(color) = border {
        let mut stroke = crate::scene::fill(color);
        stroke.set_stroke(true).set_stroke_width(1.);
        content.push(DrawOp::Shape {
            geometry: None,
            paint: Reactive::Static(stroke),
            bounds: BoundsPolicy::Auto,
        });
    }
    ui.scene.add(
        ui.engine,
        ui.parent,
        Rect::from_xywh(x, y, track_w, h),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            shape,
            content,
            ..Default::default()
        },
    );
}

pub(crate) fn body(ui: &mut Ui<'_>, motion: Option<&Motion>, draw: impl FnOnce(&mut Ui<'_>)) {
    let opacity = motion.filter(|m| m.active()).map(|m| m.opacity);
    let shift = motion
        .filter(|m| m.active() && m.shift != [0.; 2])
        .map(|m| m.translate);
    crate::controls::layer(ui, shift, opacity, true, draw)
}

/// All tab styles share a single activation rule. The caller can supply a
/// wider hit box than the text or capsule, but never a second guessed origin.
#[derive(Clone, Copy)]
pub(crate) struct TabItem {
    rect: Rect,
    selected: bool,
}
impl TabItem {
    pub fn new(rect: Rect, selected: bool) -> Self {
        Self { rect, selected }
    }
    pub fn hit(self, ui: &mut Ui<'_>, action: impl FnOnce() -> crate::model::Action) {
        let r = self.rect;
        if !self.selected && r.width() > 0. && r.height() > 0. {
            ui.hit(r.left, r.top, r.width(), r.height(), action());
        }
    }
    pub fn label(self, ui: &mut Ui<'_>, text: &str, font: f32, top: f32, margin: f32) {
        let r = self.rect;
        ui.text(
            text,
            r.left,
            r.top + top,
            r.width() - margin,
            font,
            self.selected,
            if self.selected { ui.p.ink } else { ui.p.muted },
            1,
        );
    }
}

struct RouteEntry {
    motion: Motion,
    last: Option<(f32, [f32; 2])>,
    mounted: bool,
}

/// Keyed retained indicator motions for route-level and nested switchers.
/// Supports multiple concurrent tab/segmented/pill strips on one page without
/// leaking across unrelated screens, resizes, or unmounted frames.
pub(crate) struct RouteLine {
    entries: HashMap<&'static str, RouteEntry>,
}

impl RouteLine {
    pub fn new(_engine: &mut UiEngine) -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        for (_, mut entry) in self.entries.drain() {
            entry.motion.teardown(engine)?;
        }
        Ok(())
    }
    pub fn active(&self) -> bool {
        self.entries.values().any(|e| e.motion.active())
    }
    pub fn finish(&mut self) -> bool {
        let mut any = false;
        for entry in self.entries.values_mut() {
            any |= entry.motion.finish();
        }
        any
    }
    pub fn sample(&mut self, engine: &mut UiEngine, reduced: bool) -> Result<()> {
        for entry in self.entries.values_mut() {
            entry.motion.sample(engine, reduced)?;
        }
        Ok(())
    }
    pub fn remount(&mut self, engine: &mut UiEngine) -> Result<()> {
        let stale: Vec<&'static str> = self
            .entries
            .iter()
            .filter(|(_, e)| !e.mounted)
            .map(|(&k, _)| k)
            .collect();
        for key in stale {
            if let Some(mut entry) = self.entries.remove(key) {
                entry.motion.teardown(engine)?;
            }
        }
        for entry in self.entries.values_mut() {
            entry.mounted = false;
        }
        Ok(())
    }
    pub fn get(&self, key: &'static str) -> Option<&Motion> {
        self.entries.get(key).map(|e| &e.motion)
    }
    pub fn select(
        &mut self,
        engine: &mut UiEngine,
        key: &'static str,
        width: f32,
        target: [f32; 2],
        reduced: bool,
    ) -> Option<Slot<[f32; 2]>> {
        let entry = self.entries.entry(key).or_insert_with(|| RouteEntry {
            motion: Motion::new(engine),
            last: None,
            mounted: false,
        });
        match entry.last {
            Some((w, old)) if (w - width).abs() < 0.5 && !reduced => {
                if (old[0] - target[0]).abs() > 0.25 || (old[1] - target[1]).abs() > 0.25 {
                    entry.motion.start(engine, false, old, target);
                }
            }
            _ => entry.motion.stop(),
        }
        entry.mounted = true;
        entry.last = Some((width, target));
        entry.motion.active().then_some(entry.motion.indicator)
    }
}

pub(crate) fn route_line(
    ui: &mut Ui<'_>,
    key: &'static str,
    x: f32,
    y: f32,
    width: f32,
    at: [f32; 2],
) {
    let slot = ui
        .scene
        .tab_line
        .select(ui.engine, key, width, at, ui.scene.reduced);
    line(ui, x, y, width, at, slot);
}

/// Synchronize a switched body region with the matching keyed `RouteLine`.
pub(crate) fn route_body(ui: &mut Ui<'_>, key: &'static str, draw: impl FnOnce(&mut Ui<'_>)) {
    let opacity = ui
        .scene
        .tab_line
        .get(key)
        .filter(|m| m.active())
        .map(|m| m.opacity);
    let shift = ui
        .scene
        .tab_line
        .get(key)
        .filter(|m| m.active() && m.shift != [0.; 2])
        .map(|m| m.translate);
    crate::controls::layer(ui, shift, opacity, true, draw)
}

/// One tab/segment/pill option for shared switcher components.
pub(crate) struct Entry<'a> {
    pub label: &'a str,
    pub active: bool,
    pub action: crate::model::Action,
    pub badge_dot: bool,
}

impl<'a> Entry<'a> {
    pub fn new(label: &'a str, active: bool, action: crate::model::Action) -> Self {
        Self {
            label,
            active,
            action,
            badge_dot: false,
        }
    }
    pub fn with_dot(mut self, dot: bool) -> Self {
        self.badge_dot = dot;
        self
    }
}

/// Shared text tab bar with 160 ms sliding underline (`24 × 3 dp`).
/// Auto-sizes tabs to prevent horizontal overflow on narrow viewports.
pub(crate) fn text_tabs(
    ui: &mut Ui<'_>,
    key: &'static str,
    x: f32,
    y: f32,
    w: f32,
    entries: &[Entry<'_>],
    font: f32,
) -> f32 {
    if entries.is_empty() || w <= 0. {
        return 44.;
    }
    let gap = if w < 360. { 14. } else { 22. };
    let text_widths: Vec<f32> = entries
        .iter()
        .map(|e| ui.measure(e.label, font, true))
        .collect();
    let natural: f32 =
        text_widths.iter().sum::<f32>() + gap * (entries.len().saturating_sub(1)) as f32;
    let compact = natural > w;
    let mut cursor = x;
    let cell_w = w / entries.len() as f32;
    let top_pad = ((44. - font * 1.45) * 0.5).max(6.);
    let mut active_indicator = None;

    for (entry, &tw) in entries.iter().zip(&text_widths) {
        let (slot_x, slot_w, text_x, text_w) = if compact {
            let sx = cursor;
            cursor += cell_w;
            (sx, cell_w, sx, cell_w)
        } else {
            let sw = tw.max(44.);
            let sx = cursor;
            let tx = sx + (sw - tw) * 0.5;
            cursor += sw + gap;
            (sx, sw, tx, tw)
        };
        let rect = Rect::from_xywh(slot_x, y, slot_w, 44.);
        let item = TabItem::new(rect, entry.active);
        if compact {
            ui.center(
                entry.label,
                text_x,
                y,
                text_w,
                40.,
                font,
                entry.active,
                if entry.active { ui.p.ink } else { ui.p.muted },
            );
        } else {
            ui.text(
                entry.label,
                text_x,
                y + top_pad,
                text_w + 2.,
                font,
                entry.active,
                if entry.active { ui.p.ink } else { ui.p.muted },
                1,
            );
        }
        if entry.badge_dot {
            let dot_x = if compact {
                (slot_x + (slot_w + tw.min(slot_w)) * 0.5 + 3.).min(slot_x + slot_w - 6.)
            } else {
                text_x + tw + 3.
            };
            ui.rect(dot_x, y + top_pad + 1., 6., 6., 3., ui.p.danger);
        }
        if entry.active {
            let ind_w = 24f32.min(tw.max(16.));
            let ind_left = if compact {
                slot_x + (slot_w - ind_w) * 0.5 - x
            } else {
                text_x + (tw - ind_w) * 0.5 - x
            };
            active_indicator = Some([ind_left.max(0.), ind_w]);
        } else {
            item.hit(ui, || entry.action.clone());
        }
    }
    if let Some(at) = active_indicator {
        route_line(ui, key, x, y + 38., w, at);
    }
    44.
}

/// Shared segmented capsule switcher with a 160 ms sliding active pill.
pub(crate) fn segmented(
    ui: &mut Ui<'_>,
    key: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    entries: &[Entry<'_>],
    font: f32,
) -> f32 {
    if entries.is_empty() || w <= 0. || h <= 0. {
        return h;
    }
    let p = ui.p;
    crate::components::pill(ui, Rect::from_xywh(x, y, w, h), p.soft, Some(p.line));
    let pad = 3.;
    let inner_x = x + pad;
    let inner_y = y + pad;
    let inner_w = (w - pad * 2.).max(1.);
    let inner_h = (h - pad * 2.).max(1.);
    let cell_w = inner_w / entries.len() as f32;
    let hit_h = h.max(44.);
    let hit_y = y - (hit_h - h) * 0.5;

    if let Some(active_idx) = entries.iter().position(|e| e.active) {
        let at = [active_idx as f32 * cell_w, cell_w];
        let slot = ui
            .scene
            .tab_line
            .select(ui.engine, key, inner_w, at, ui.scene.reduced);
        capsule(
            ui,
            inner_x,
            inner_y,
            inner_w,
            inner_h,
            at,
            p.surface_elevated,
            p.dark.then_some(p.line),
            !p.dark,
            slot,
        );
    }

    for (i, entry) in entries.iter().enumerate() {
        let sx = inner_x + i as f32 * cell_w;
        ui.center(
            entry.label,
            sx,
            y,
            cell_w,
            h,
            font,
            entry.active,
            if entry.active { p.ink } else { p.muted },
        );
        let item = TabItem::new(Rect::from_xywh(sx, hit_y, cell_w, hit_h), entry.active);
        item.hit(ui, || entry.action.clone());
    }
    h
}

/// Shared horizontal scrollable pill strip with a 160 ms sliding active pill
/// and subtle edge fades when overflowing.
pub(crate) fn pill_strip(
    ui: &mut Ui<'_>,
    key: &'static str,
    rail_id: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    entries: &[Entry<'_>],
    font: f32,
) -> f32 {
    if entries.is_empty() || w <= 0. || h <= 0. {
        return h;
    }
    let gap = 6.;
    let pad_x = 14.;
    let mut widths = Vec::with_capacity(entries.len());
    let mut offsets = Vec::with_capacity(entries.len());
    let mut total = 0f32;
    let mut active_bounds = None;
    for (i, entry) in entries.iter().enumerate() {
        let pw = (ui.measure(entry.label, font, entry.active) + pad_x * 2.).max(44.);
        offsets.push(total);
        widths.push(pw);
        if entry.active {
            active_bounds = Some((i, total, pw));
        }
        total += pw + gap;
    }
    total = (total - gap).max(0.);

    let p = ui.p;
    let draw = |ui: &mut Ui<'_>, ox: f32, oy: f32| {
        if let Some((_, left, pw)) = active_bounds {
            let slot =
                ui.scene
                    .tab_line
                    .select(ui.engine, key, total, [left, pw], ui.scene.reduced);
            capsule(
                ui,
                ox,
                oy,
                total,
                h,
                [left, pw],
                if p.dark {
                    p.surface_elevated
                } else {
                    p.surface
                },
                Some(p.line),
                !p.dark,
                slot,
            );
        }
        for (i, entry) in entries.iter().enumerate() {
            let px = ox + offsets[i];
            let pw = widths[i];
            if !entry.active && ui.hovered(px, oy, pw, h) {
                crate::components::pill(ui, Rect::from_xywh(px, oy, pw, h), p.hover, None);
            }
            ui.center(
                entry.label,
                px,
                oy,
                pw,
                h,
                font,
                entry.active,
                if entry.active { p.ink } else { p.muted },
            );
            let item = TabItem::new(Rect::from_xywh(px, oy, pw, h), entry.active);
            item.hit(ui, || entry.action.clone());
        }
        total
    };

    if total <= w {
        draw(ui, x, y);
        return h;
    }
    let desired = active_bounds.map_or(0., |(_, left, pw)| {
        let centered = left - (w - pw) * 0.5;
        centered.clamp(0., (total - w).max(0.)).round()
    });
    let scroll = ui.rail_offset(rail_id, desired, total, w);
    ui.hscroll(rail_id, x, y, w, h, |ui| draw(ui, 0., 0.));
    let fade_left = scroll > 1.;
    let fade_right = scroll + w < total - 1.;
    let fw = w.min(24.);
    if fade_left {
        crate::components::fade_edge(ui, x, y, fw, h, p.bg, true);
    }
    if fade_right {
        crate::components::fade_edge(ui, x + w - fw, y, fw, h, p.bg, false);
    }
    h
}

#[cfg(test)]
mod tests {
    #[test]
    fn route_selection_retargets_and_supports_independent_concurrent_keys() {
        let mut engine = lim_ui_core::UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
        let line = &mut scene.tab_line;

        assert!(
            line.select(&mut engine, "search", 300., [4., 22.], false)
                .is_none()
        );
        assert!(
            line.select(&mut engine, "space.order", 240., [0., 60.], false)
                .is_none()
        );
        assert!(!line.active());

        line.remount(&mut engine).unwrap();
        assert!(
            line.select(&mut engine, "search", 300., [56., 22.], false)
                .is_some()
        );
        assert!(
            line.select(&mut engine, "space.order", 240., [66., 60.], false)
                .is_some()
        );
        line.sample(&mut engine, false).unwrap();
        assert!(line.active());

        let mid = [21., 22.];
        let slot = line.get("search").unwrap().indicator;
        engine.set_slot(slot, mid).unwrap();
        line.select(&mut engine, "search", 300., [104., 22.], false);
        line.sample(&mut engine, false).unwrap();
        assert_eq!(*engine.get_slot(slot).unwrap(), mid);

        // Unmounted key gets pruned cleanly after two remounts.
        line.remount(&mut engine).unwrap();
        line.select(&mut engine, "messages", 300., [4., 24.], false);
        line.remount(&mut engine).unwrap();
        assert!(line.get("search").is_none());
        assert!(line.get("space.order").is_none());
        assert!(line.get("messages").is_some());

        // Reduced motion snaps immediately.
        line.select(&mut engine, "messages", 300., [66., 24.], true);
        assert!(!line.active());

        scene.teardown(&mut engine).unwrap();
    }
}
