//! Shared LIM controls. A row gets measured once on mount. Painting and hit
//! registration consume the same rectangles, including fractional safe insets.
use crate::{
    model::Action,
    motion::{Curve, MICRO, STANDARD, ScalarMotion},
    ui::Ui,
};
use anyhow::Result;
use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, Reactive, Slot, UiEngine, VisualSpec};
use skia_safe::{self as sk, Color, Rect, TileMode, gradient};
use std::collections::HashMap;
use taffy::prelude::{AvailableSpace, Size, Style, TaffyTree, length};

/// Fixed lengths and flexible tracks share the available row. Use unrounded
/// dp here. The root renderer converts to pixels once, at the display DPR.
pub(crate) fn row<const N: usize>(area: Rect, widths: [Option<f32>; N]) -> [Rect; N] {
    flex(area, widths, taffy::FlexDirection::Row)
}
pub(crate) fn column<const N: usize>(area: Rect, heights: [Option<f32>; N]) -> [Rect; N] {
    flex(area, heights, taffy::FlexDirection::Column)
}
fn flex<const N: usize>(
    area: Rect,
    tracks: [Option<f32>; N],
    direction: taffy::FlexDirection,
) -> [Rect; N] {
    let mut tree = TaffyTree::<()>::with_capacity(N + 1);
    tree.disable_rounding();
    let nodes = tracks.map(|w| {
        tree.new_leaf(Style {
            flex_basis: length(w.unwrap_or_default().max(0.)),
            flex_grow: if w.is_some() { 0. } else { 1. },
            flex_shrink: 0.,
            ..Default::default()
        })
        .expect("fresh flex leaf")
    });
    let root = tree
        .new_with_children(
            Style {
                flex_direction: direction,
                size: Size {
                    width: length(area.width().max(0.)),
                    height: length(area.height().max(0.)),
                },
                ..Default::default()
            },
            &nodes,
        )
        .expect("local row tree");
    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(area.width().max(0.)),
            height: AvailableSpace::Definite(area.height().max(0.)),
        },
    )
    .expect("valid row");
    nodes.map(|id| {
        let pos = tree.layout(id).expect("measured row");
        Rect::from_xywh(
            area.left + pos.location.x,
            area.top + pos.location.y,
            pos.size.width,
            pos.size.height,
        )
    })
}

/// An obstruction and the gesture inset overlap. Never add them twice.
pub(crate) fn available(view: Rect, bottom: f32, ime: f32) -> Rect {
    Rect::new(
        view.left,
        view.top,
        view.right,
        (view.bottom - bottom.max(ime)).max(view.top + 1.),
    )
}
pub(crate) fn window(ui: &Ui<'_>, avoid_ime: bool) -> Rect {
    let get = |key: &str| ui.settings[key].as_f64().unwrap_or_default().max(0.) as f32;
    let left = get("safeLeft");
    let top = get("safeAreaInsetTop");
    let bottom = get("safeAreaInsetBottom");
    available(
        Rect::new(left, top, (ui.w - get("safeRight")).max(left + 1.), ui.h),
        bottom,
        if avoid_ime { get("imeHeight") } else { 0. },
    )
}

/// Intersect the window's unsafe edges with the actual video pane once.
pub(crate) fn video_row(ui: &Ui<'_>, stage: [f32; 4]) -> Rect {
    video_row_in(window(ui, false), stage)
}

pub(crate) fn video_row_in(safe: Rect, [x, y, w, h]: [f32; 4]) -> Rect {
    let pad = if w <= 520. { 4. } else { 12. };
    let l = x.max(safe.left) + pad;
    let r = (x + w).min(safe.right) - pad;
    Rect::from_xywh(l, y.max(safe.top) + 4., (r - l).max(0.), 44f32.min(h))
}
pub(crate) struct TopBar {
    pub back: Rect,
    pub title: Rect,
    pub actions: Rect,
}
impl TopBar {
    pub fn layout(area: Rect, trailing: f32, gap: f32) -> Self {
        let back = 44f32.min(area.width() / 2.);
        let end = trailing.min((area.width() - back).max(0.));
        let gap = gap.min((area.width() - back - end).max(0.));
        let [back, _, title, actions] = row(area, [Some(back), Some(gap), None, Some(end)]);
        Self {
            back,
            title,
            actions,
        }
    }
    pub fn back(&self, ui: &mut Ui<'_>, ink: Color) {
        icon_button(ui, self.back, "back", 20., ink, Action::Back)
    }
}

pub fn icon_button(ui: &mut Ui<'_>, r: Rect, name: &str, size: f32, color: Color, action: Action) {
    icon_action(ui, r, size, action, |ui, x, y| {
        ui.icon(name, x, y, size, color)
    })
}
/// Lightweight translucent rounded pill for legacy M3/M5 floating buttons
/// until Search and Gallery migrate to pure TS `GlassSurface`.
pub(crate) fn glass_icon_button(
    ui: &mut Ui<'_>,
    r: Rect,
    name: &str,
    light: bool,
    alpha: Option<Slot<f32>>,
    action: Action,
) {
    let rad = r.width().min(r.height()) * 0.5;
    let tint = crate::glass::tint(crate::glass::Mode::Tint, light);
    let rim = Color::WHITE.with_a(if light { 202 } else { 110 });
    let ink = if light {
        Color::from_rgb(23, 25, 31)
    } else {
        Color::WHITE
    };
    crate::controls::layer(ui, None, alpha, action != Action::None, |ui| {
        ui.rect(r.left, r.top, r.width(), r.height(), rad, tint);
        if r.width() > 1. && r.height() > 1. {
            ui.border(
                r.left + 0.5,
                r.top + 0.5,
                r.width() - 1.,
                r.height() - 1.,
                (rad - 0.5).max(0.),
                rim,
            );
        }
        icon_button(ui, r, name, 20., ink, action);
    });
}

/// Legacy soft vertical fade scrim for unmigrated M5/M6 pinned headers and
/// video/discussion surfaces (replaced by TS `TopBar` for all standard pages).
pub(crate) fn fade_mask(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    solid_h: f32,
    fade_h: f32,
    color: Color,
) {
    let total = (solid_h + fade_h).max(0.);
    if w <= 0. || total <= 0. {
        return;
    }
    let solid = solid_h.clamp(0., total);
    let fade = (total - solid).max(0.);
    ui.paint(x, y, w, total, |c| {
        use skia_safe::gradient::{Colors, Gradient, Interpolation, shaders};
        let stop = |t: f32| (solid + fade * t) / total;
        let alpha = |a: f32| color.with_a((color.a() as f32 * a).round() as u8).into();
        let (colors, positions): (Vec<skia_safe::Color4f>, Vec<f32>) = if fade <= 0.01 {
            (vec![alpha(1.), alpha(1.)], vec![0., 1.])
        } else if solid <= 0.01 {
            (
                vec![alpha(1.), alpha(0.70), alpha(0.26), alpha(0.04), alpha(0.)],
                vec![0., 0.26, 0.58, 0.84, 1.],
            )
        } else {
            (
                vec![
                    alpha(1.),
                    alpha(1.),
                    alpha(0.70),
                    alpha(0.26),
                    alpha(0.04),
                    alpha(0.),
                ],
                vec![0., stop(0.), stop(0.26), stop(0.58), stop(0.84), 1.],
            )
        };
        let gradient = Gradient::new(
            Colors::new(&colors, Some(&positions), skia_safe::TileMode::Clamp, None),
            Interpolation::default(),
        );
        let mut paint = skia_safe::Paint::default();
        paint.set_shader(shaders::linear_gradient(
            ((0., 0.), (0., total)),
            &gradient,
            None,
        ));
        c.draw_rect(Rect::from_wh(w, total), &paint);
    });
}

pub fn icon_action(
    ui: &mut Ui<'_>,
    r: Rect,
    size: f32,
    action: Action,
    paint: impl FnOnce(&mut Ui<'_>, f32, f32),
) {
    paint(ui, r.center_x() - size / 2., r.center_y() - size / 2.);
    if action != Action::None {
        ui.hit(r.left, r.top, r.width(), r.height(), action);
    }
}
pub fn pill(ui: &mut Ui<'_>, r: Rect, bg: Color, border: Option<Color>) {
    let radius = r.height().min(r.width()) * 0.5;
    ui.rect(r.left, r.top, r.width(), r.height(), radius, bg);
    if let Some(color) = border {
        ui.border(r.left, r.top, r.width(), r.height(), radius, color);
    }
}

/// Shared horizontal edge fade for scrollable strips.
pub fn fade_edge(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, color: Color, left: bool) {
    if w <= 0. || h <= 0. {
        return;
    }
    ui.paint(x, y, w, h, |canvas| {
        let stops = [color.into(), color.with_a(0).into()];
        let colors = gradient::Colors::new_evenly_spaced(&stops, TileMode::Clamp, None);
        let grad = gradient::Gradient::new(colors, gradient::Interpolation::default());
        let points = if left {
            ((0., 0.), (w, 0.))
        } else {
            ((w, 0.), (0., 0.))
        };
        if let Some(shader) = gradient::shaders::linear_gradient(points, &grad, None) {
            let mut paint = sk::Paint::default();
            paint.set_shader(shader);
            canvas.draw_rect(Rect::from_wh(w, h), &paint);
        }
    });
}

/// Shared subtle elevation shadow, using the cached nine-patch on Android.
pub fn panel_shadow(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, r: f32, dropdown: bool) {
    let dark = ui.p.dark;
    let ink = if dark {
        Color::BLACK
    } else {
        Color::from_rgb(15, 23, 42)
    };
    let layers: &[(f32, f32, u8)] = match (dark, dropdown) {
        (false, false) => &[(1., 1.5, 10), (1., 0.5, 5)],
        (true, false) => &[(1., 1., 71)],
        (false, true) => &[(8., 12., 20), (2., 3., 10)],
        (true, true) => &[(8., 12., 112), (1., 1., 71)],
    };
    let outset = if dropdown { 44. } else { 6. };
    ui.paint(
        x - outset,
        y - outset,
        w + outset * 2.,
        h + outset * 2.,
        |canvas| {
            #[cfg(target_os = "android")]
            if !dropdown
                && crate::ui::panel_shadow(
                    canvas,
                    Rect::from_xywh(outset, outset + 1., w, h),
                    r,
                    dark,
                )
            {
                return;
            }
            let mut paint = sk::Paint::default();
            paint.set_anti_alias(true);
            for &(dy, sigma, alpha) in layers {
                paint
                    .set_color(ink.with_a(alpha))
                    .set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, sigma, true));
                canvas.draw_round_rect(Rect::from_xywh(outset, outset + dy, w, h), r, r, &paint);
            }
        },
    );
}

/// Shared continuous slider with a guaranteed >= 44 dp vertical hit area.
pub fn slider(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    value: f32,
    enabled: bool,
    on_change: impl Fn(f32) -> Action + 'static,
) {
    if w <= 0. {
        return;
    }
    let p = ui.p;
    let t = value.clamp(0., 1.);
    let cy = y + h * 0.5;
    let alpha = if enabled { 1. } else { 0.45 };
    let fade = |c: Color| c.with_a((c.a() as f32 * alpha).round() as u8);
    let track_h = 4.;
    let thumb_r = 7.5;
    let fill_w = (w * t).max(track_h);
    ui.rect(x, cy - track_h * 0.5, w, track_h, track_h * 0.5, fade(p.soft));
    if t > 0. {
        ui.rect(
            x,
            cy - track_h * 0.5,
            fill_w,
            track_h,
            track_h * 0.5,
            fade(p.cta),
        );
    }
    let cx = x + (w * t).clamp(thumb_r, (w - thumb_r).max(thumb_r));
    ui.paint(cx - 11., cy - 11., 22., 23., |c| {
        let mut s = crate::scene::fill(fade(Color::BLACK.with_a(56)));
        s.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, 1.5, true));
        c.draw_circle((11., 12.), thumb_r, &s);
    });
    ui.rect(
        cx - thumb_r,
        cy - thumb_r,
        thumb_r * 2.,
        thumb_r * 2.,
        thumb_r,
        fade(if p.dark { p.cta } else { Color::WHITE }),
    );
    ui.border(
        cx - thumb_r,
        cy - thumb_r,
        thumb_r * 2.,
        thumb_r * 2.,
        thumb_r,
        fade(p.strong),
    );
    if enabled {
        let hit_h = h.max(44.);
        ui.slider(x, cy - hit_h * 0.5, w, hit_h, on_change);
    }
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0., 1.);
    let lerp = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * t).round() as u8;
    Color::from_argb(
        lerp(a.a(), b.a()),
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
    )
}

fn paint_switch(
    c: &sk::Canvas,
    p: crate::ui::Palette,
    t: f32,
    opacity: f32,
    shadow: bool,
) {
    let op = opacity.clamp(0., 1.);
    let fade = |col: Color| col.with_a((col.a() as f32 * op).round() as u8);
    let track = fade(mix_color(p.soft, p.cta, t));
    c.draw_round_rect(
        Rect::from_xywh(4., 4., 40., 22.),
        11.,
        11.,
        &crate::scene::fill(track),
    );
    if t < 0.99 {
        let border = fade(p.strong.with_a(((p.strong.a() as f32) * (1. - t)).round() as u8));
        let mut stroke = crate::scene::fill(border);
        stroke.set_stroke(true).set_stroke_width(1.);
        c.draw_round_rect(Rect::from_xywh(4.5, 4.5, 39., 21.), 10.5, 10.5, &stroke);
    }
    let cx = 4. + 11. + 18. * t;
    let cy = 15.;
    if shadow {
        let mut s = crate::scene::fill(fade(Color::BLACK.with_a(61)));
        s.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, 1., true));
        c.draw_circle((cx, cy + 1.), 8., &s);
    }
    let thumb = fade(mix_color(p.muted, p.on_cta, t));
    c.draw_circle((cx, cy), 8., &crate::scene::fill(thumb));
}

struct SwitchEntry {
    slot: Slot<f32>,
    motion: ScalarMotion,
    mounted: bool,
}

/// Retains 120 ms slot-driven animations for all keyed `components::switch_keyed`
/// controls across scene rebuilds.
#[derive(Default)]
pub(crate) struct SwitchBank {
    entries: HashMap<String, SwitchEntry>,
}

impl SwitchBank {
    pub fn bind(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
        on: bool,
        reduced: bool,
    ) -> Option<Slot<f32>> {
        let target = if on { 1. } else { 0. };
        if let Some(entry) = self.entries.get_mut(key) {
            entry.motion.to(target, reduced);
            entry.mounted = true;
            entry.motion.active().then_some(entry.slot)
        } else {
            let slot = engine.create_slot(target);
            self.entries.insert(
                key.to_owned(),
                SwitchEntry {
                    slot,
                    motion: ScalarMotion::at(target),
                    mounted: true,
                },
            );
            None
        }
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
        let now = crate::motion::now();
        for entry in self.entries.values_mut() {
            if entry.motion.active() {
                let v = entry.motion.step(now, MICRO, Curve::Ease, reduced);
                engine.set_slot(entry.slot, v)?;
            }
        }
        Ok(())
    }
    pub fn remount(&mut self, engine: &mut UiEngine) -> Result<()> {
        let stale: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| !e.mounted)
            .map(|(k, _)| k.clone())
            .collect();
        for key in stale {
            if let Some(entry) = self.entries.remove(&key) {
                engine.destroy_slot(entry.slot)?;
            }
        }
        for entry in self.entries.values_mut() {
            entry.mounted = false;
        }
        Ok(())
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        for (_, entry) in self.entries.drain() {
            engine.destroy_slot(entry.slot)?;
        }
        Ok(())
    }
}

/// Animated 120 ms switch bound by a stable string key.
pub fn switch_keyed(
    ui: &mut Ui<'_>,
    key: &str,
    x: f32,
    cy: f32,
    on: bool,
    opacity: f32,
    shadow: bool,
) {
    let slot = ui
        .scene
        .switches
        .bind(ui.engine, key, on, ui.scene.reduced);
    let Some(slot) = slot else {
        switch(ui, x, cy, on, opacity, shadow);
        return;
    };
    let p = ui.p;
    let picture = Reactive::dynamic([slot.into()], move |ctx| {
        let t = *ctx.read(slot)?;
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(Rect::from_wh(48., 30.), false);
        paint_switch(canvas, p, t, opacity, shadow);
        recorder
            .finish_recording_as_picture(None)
            .ok_or(lim_ui_core::ResolveError::InvalidSkiaObject("switch"))
    });
    ui.scene.add(
        ui.engine,
        ui.parent,
        Rect::from_xywh(x - 4., cy - 15., 48., 30.),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            content: vec![DrawOp::Picture {
                picture,
                matrix: None,
                paint: None,
                bounds: BoundsPolicy::Envelope(Rect::from_wh(48., 30.)),
            }],
            ..Default::default()
        },
    );
}

pub fn switch(ui: &mut Ui<'_>, x: f32, cy: f32, on: bool, opacity: f32, shadow: bool) {
    let p = ui.p;
    let fade = |c: Color| c.with_a((c.a() as f32 * opacity.clamp(0., 1.)).round() as u8);
    pill(
        ui,
        Rect::from_xywh(x, cy - 11., 40., 22.),
        fade(if on { p.cta } else { p.soft }),
        (!on).then(|| fade(p.strong)),
    );
    let cx = x + if on { 29. } else { 11. };
    if shadow {
        ui.paint(cx - 11., cy - 11., 22., 23., |c| {
            let mut paint = crate::scene::fill(fade(Color::BLACK.with_a(61)));
            paint.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, 1., true));
            c.draw_circle((11., 12.), 8., &paint);
        });
    }
    ui.rect(
        cx - 8.,
        cy - 8.,
        16.,
        16.,
        8.,
        fade(if on { p.on_cta } else { p.muted }),
    );
}

struct DisclosureEntry {
    opacity: Slot<f32>,
    translate: Slot<sk::Matrix>,
    motion: ScalarMotion,
    was_open: bool,
    mounted: bool,
}

/// Retains 160 ms lightweight fade + `-6 -> 0 dp` disclosure motion for
/// expandable panels (descriptions, filter bars, accordions, summaries).
#[derive(Default)]
pub(crate) struct DisclosureBank {
    entries: HashMap<&'static str, DisclosureEntry>,
}

impl DisclosureBank {
    pub fn bind(
        &mut self,
        engine: &mut UiEngine,
        key: &'static str,
        open: bool,
        reduced: bool,
    ) -> Option<(Slot<sk::Matrix>, Slot<f32>)> {
        let entry = self.entries.entry(key).or_insert_with(|| DisclosureEntry {
            opacity: engine.create_slot(1.),
            translate: engine.create_slot(sk::Matrix::new_identity()),
            motion: ScalarMotion::at(if open { 1. } else { 0. }),
            was_open: open,
            mounted: true,
        });
        entry.mounted = true;
        if open && !entry.was_open {
            if reduced {
                entry.motion.snap(1.);
            } else {
                entry.motion.snap(0.);
                entry.motion.to(1., false);
            }
        } else if !open {
            entry.motion.snap(0.);
        }
        entry.was_open = open;
        (open && entry.motion.active()).then_some((entry.translate, entry.opacity))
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
        let now = crate::motion::now();
        for entry in self.entries.values_mut() {
            if entry.motion.active() {
                let t = entry.motion.step(now, STANDARD, Curve::Ease, reduced);
                engine.set_slot(entry.opacity, t)?;
                engine.set_slot(entry.translate, sk::Matrix::translate((0., -6. * (1. - t))))?;
            }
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
            if let Some(entry) = self.entries.remove(key) {
                engine.destroy_slot(entry.opacity)?;
                engine.destroy_slot(entry.translate)?;
            }
        }
        for entry in self.entries.values_mut() {
            entry.mounted = false;
        }
        Ok(())
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        for (_, entry) in self.entries.drain() {
            engine.destroy_slot(entry.opacity)?;
            engine.destroy_slot(entry.translate)?;
        }
        Ok(())
    }
}

/// Lightweight `160 ms` fade + `-6 -> 0 dp` enter transition for local
/// expandable content, without per-frame layout height reflows.
pub(crate) fn disclosure(
    ui: &mut Ui<'_>,
    key: &'static str,
    open: bool,
    draw: impl FnOnce(&mut Ui<'_>),
) {
    let slots = ui
        .scene
        .disclosures
        .bind(ui.engine, key, open, ui.scene.reduced);
    if !open {
        return;
    }
    if let Some((shift, opacity)) = slots {
        crate::controls::layer(ui, Some(shift), Some(opacity), true, draw);
    } else {
        draw(ui);
    }
}

pub enum Avatar<'a> {
    Profile(Color),
    Initial(&'a str, f32),
    Creator(&'a str, f32),
}
pub fn avatar(ui: &mut Ui<'_>, x: f32, y: f32, d: f32, url: &str, style: Avatar<'_>) {
    let p = ui.p;
    let r = d * 0.5;
    let profile = matches!(style, Avatar::Profile(_));
    let bg = if let Avatar::Profile(color) = style {
        color
    } else {
        p.soft
    };
    ui.rect(x, y, d, d, r, bg);
    let mut icon_size = d * 0.5;
    let text = match style {
        Avatar::Profile(_) => None,
        Avatar::Creator("", _) => {
            icon_size = 17.6;
            None
        }
        Avatar::Creator(n, f) | Avatar::Initial(n, f) => Some((n, f)),
    };
    if let Some((name, font)) = text {
        let initial = name
            .trim()
            .chars()
            .next()
            .unwrap_or('U')
            .to_uppercase()
            .to_string();
        ui.center(&initial, x, y, d, d, font, true, p.muted);
    } else {
        ui.icon(
            "login",
            x + r - icon_size / 2.,
            y + r - icon_size / 2.,
            icon_size,
            p.muted,
        );
    }
    if !url.is_empty() {
        let pad = if profile { 0. } else { 1. };
        ui.avatar_image(url, x + pad, y + pad, d - pad * 2., d - pad * 2., r - pad);
    }
    if !profile {
        let color = if matches!(style, Avatar::Initial(..)) {
            p.line.with_a(20)
        } else {
            p.line
        };
        ui.border(x, y, d, d, r, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn asymmetric_cutouts_and_long_tools_do_not_overlap_title() {
        for (width, left, right) in [
            (320., 0., 0.),
            (844., 49., 0.),
            (931., 0., 56.),
            (711., 24.5, 24.),
        ] {
            for tools in [44., 92., 235., 467.] {
                let area = Rect::new(left + 4., 20., width - right - 4., 64.);
                let bar = TopBar::layout(area, tools, 8.);
                assert_eq!(bar.back.left, area.left);
                assert_eq!(bar.back.height(), 44.);
                assert!(
                    bar.back.right <= bar.title.left && bar.title.right <= bar.actions.left + 0.001
                );
                assert!((area.right - bar.actions.right).abs() < 0.001);
            }
        }
    }

    #[test]
    fn switch_and_disclosure_banks_animate_and_prune_slots() -> Result<()> {
        let mut engine = UiEngine::new();
        let start = std::time::Instant::now();
        let _frame = crate::motion::Frame::at(start);

        let mut switches = SwitchBank::default();
        assert!(switches.bind(&mut engine, "setting.a", false, false).is_none());
        let slot = switches.bind(&mut engine, "setting.a", true, false).unwrap();
        assert!(switches.active());
        switches.sample(&mut engine, false)?;
        {
            let _f2 = crate::motion::Frame::at(start + Duration::from_millis(30));
            switches.sample(&mut engine, false)?;
        }
        let v = *engine.get_slot(slot)?;
        assert!(v > 0. && v < 1.);
        switches.remount(&mut engine)?;
        switches.remount(&mut engine)?;
        assert!(!switches.active());
        switches.teardown(&mut engine)?;

        let mut disclosures = DisclosureBank::default();
        assert!(disclosures.bind(&mut engine, "desc", false, false).is_none());
        let (_, alpha) = disclosures.bind(&mut engine, "desc", true, false).unwrap();
        assert!(disclosures.active());
        disclosures.sample(&mut engine, false)?;
        {
            let _f2 = crate::motion::Frame::at(start + Duration::from_millis(40));
            disclosures.sample(&mut engine, false)?;
        }
        let a = *engine.get_slot(alpha)?;
        assert!(a > 0. && a < 1.);
        disclosures.teardown(&mut engine)?;
        Ok(())
    }
}
