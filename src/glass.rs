//! Small clipped backdrops. One compiled effect per scene, and a bounded pool
//! of uniform slots reused after the old nodes are detached on a remount.
#![forbid(unsafe_code)]

use crate::{scene::shape, ui::Ui};
use lim_liquid_glass::{
    GlassBackdropSlots, GlassBackdropSpec, GlassEffects, GlassMaterial, GlassTier, clamp_glass_dpr,
    glass_optics_vectors,
};
use lim_ui_core::{
    BoundsPolicy, DrawOp, HitMode, NodeShape, Prop, Reactive, Slot, UiEngine, VisualSpec,
};
use skia_safe::{self as sk, Color, Rect};
use std::cell::OnceCell;

#[derive(Default)]
pub(crate) struct Materials {
    performance: bool,
    effects: OnceCell<Option<GlassEffects>>,
    pool: Vec<GlassBackdropSlots>,
    used: usize,
}
type Filter = Reactive<sk::ImageFilter>;
fn optics(radius: f32) -> ([f32; 4], [f32; 4]) {
    let (mut a, b) = glass_optics_vectors(GlassMaterial::Clear, radius, GlassTier::Ultra, Some(0.));
    // Keep the bevel without splitting high-contrast glyphs into color fringes.
    a[2] = a[2].min(0.62);
    (a, b)
}

impl Materials {
    pub fn reset(&mut self) {
        self.used = 0;
    }
    pub fn teardown(&mut self, e: &mut UiEngine) -> anyhow::Result<()> {
        for s in self.pool.drain(..) {
            e.destroy_slot(s.track_geom)?;
            e.destroy_slot(s.lens_geom)?;
            e.destroy_slot(s.viewport_meta)?;
            e.destroy_slot(s.pointer_light)?;
            e.destroy_slot(s.optics_a)?;
            e.destroy_slot(s.optics_b)?;
            e.destroy_slot(s.orb_geom)?;
            e.destroy_slot(s.lens_lift)?;
            e.destroy_slot(s.lens_state)?;
            e.destroy_slot(s.rim_color)?;
        }
        self.used = 0;
        Ok(())
    }
    #[cfg(test)]
    pub fn liquid_count(&self) -> usize {
        self.used
    }
    fn liquid(
        &mut self,
        e: &mut UiEngine,
        r: Rect,
        lens: [f32; 4],
        light: bool,
        dpr: f32,
        envelope: Rect,
    ) -> Option<Filter> {
        let fx = self
            .effects
            .get_or_init(|| GlassEffects::compile().ok())
            .as_ref()?;
        let (a, b) = (r.width() / 2., r.height() / 2.);
        let radius = a.min(b) - 0.45;
        let tier = if self.performance {
            GlassTier::Balanced
        } else {
            GlassTier::Ultra
        };
        let material = GlassMaterial::Clear;
        let (oa, ob) = optics(radius);
        if self.used == self.pool.len() {
            self.pool.push(GlassBackdropSlots {
                track_geom: e.create_slot([0.; 4]),
                lens_geom: e.create_slot([0.; 4]),
                viewport_meta: e.create_slot([0.; 4]),
                pointer_light: e.create_slot([0.; 4]),
                optics_a: e.create_slot([0.; 4]),
                optics_b: e.create_slot([0.; 4]),
                orb_geom: e.create_slot([0., 0., 0., 1.]),
                lens_lift: e.create_slot(0.),
                lens_state: e.create_slot([0.28, 0., 8., 0.]),
                rim_color: e.create_slot([0.98, 0.99, 1., 1.]),
            });
        }
        let slots = &self.pool[self.used];
        self.used += 1;
        for (slot, value) in [
            (
                slots.viewport_meta,
                [r.left, r.top, 0., if light { 1. } else { 0. }],
            ),
            (slots.track_geom, [a, b, a - 0.45, b - 0.45]),
            (slots.lens_geom, lens),
            (slots.optics_a, oa),
            (slots.optics_b, ob),
            (slots.pointer_light, [r.left + 24., r.top + 4., 0.36, 0.]),
        ] {
            e.set_slot(slot, value).ok()?;
        }
        let spec = GlassBackdropSpec {
            tier,
            material,
            dpr,
            sigma_override: None,
            envelope,
        };
        if self.performance {
            fx.build_backdrop(&spec, slots)
        } else {
            fx.build_device_backdrop(&spec, slots)
        }
        .ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Liquid,
    Performance,
    Blur,
    Tint,
}

pub(crate) fn mode(pref: Option<&str>, gpu: bool, pixels: f32) -> Mode {
    match pref {
        Some("liquid") => Mode::Liquid,
        Some("liquidPerformance") => Mode::Performance,
        Some("blur") => Mode::Blur,
        Some("tint") => Mode::Tint,
        _ if gpu => Mode::Liquid,
        _ if pixels <= 180_000. => Mode::Blur,
        _ => Mode::Tint,
    }
}

// Only the clipped glass draw uses device coordinates. Layout, gestures and
// the lens uniforms remain in dp. A fractional backdrop origin would resample
// the input and the output even with an otherwise 1:1 GPU layer.
#[derive(Clone, Copy)]
struct GlassSpace(f32);
impl GlassSpace {
    fn new(mode: Mode, dpr: f32) -> Self {
        Self(if mode == Mode::Liquid {
            clamp_glass_dpr(dpr)
        } else {
            1.
        })
    }
    fn transform(self, anchor: Rect, field: Rect) -> sk::Matrix {
        let s = self.0;
        if s == 1. {
            return sk::Matrix::translate((field.left - anchor.left, field.top - anchor.top));
        }
        let mut m = sk::Matrix::new_identity();
        m.set_scale_translate(
            (s.recip(), s.recip()),
            (
                (field.left * s).round() / s - anchor.left,
                (field.top * s).round() / s - anchor.top,
            ),
        );
        m
    }
    fn bounds(self, r: Rect) -> BoundsPolicy {
        BoundsPolicy::Envelope(Rect::new(
            r.left * self.0,
            r.top * self.0,
            r.right * self.0,
            r.bottom * self.0,
        ))
    }
}

struct Material {
    tier: Mode,
    filter: Option<Filter>,
    slots: Option<GlassBackdropSlots>,
    space: GlassSpace,
}

pub fn plate(ui: &mut Ui<'_>, r: Rect, lens: [f32; 4], light: bool, alpha: Option<Slot<f32>>) {
    let (x, y, w, h) = (r.left, r.top, r.width(), r.height());
    if w < 2. || h < 2. {
        return;
    }
    let rad = w.min(h) * 0.5;
    let Some(alpha) = alpha else {
        let (tier, _) = backdrop(ui, r, lens, light, None);
        ui.rect(x, y, w, h, rad, tint(tier, light));
        ui.border(
            x + 0.5,
            y + 0.5,
            w - 1.,
            h - 1.,
            rad - 0.5,
            Color::WHITE.with_a(if light { 202 } else { 110 }),
        );
        return;
    };
    let envelope = Rect::from_wh(w, h).with_outset((4., 4.));
    let Material {
        tier,
        filter,
        space,
        ..
    } = material(ui, r, lens, light, None, envelope);
    crate::controls::layer(ui, None, Some(alpha), false, |ui| {
        crate::controls::theme_shadow(ui, [x, y, w, h], rad, false);
    });
    let s = space.0;
    let mut rim = crate::scene::fill(Color::WHITE.with_a(if light { 202 } else { 110 }));
    rim.set_stroke(true).set_stroke_width(s);
    let rim_rect = sk::RRect::new_rect_xy(
        Rect::from_xywh(0.5 * s, 0.5 * s, (w - 1.).max(0.) * s, (h - 1.).max(0.) * s),
        (rad - 0.5).max(0.) * s,
        (rad - 0.5).max(0.) * s,
    );
    let clip_node = ui.scene.add(
        ui.engine,
        ui.parent,
        r,
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            transform: Prop::Static(space.transform(r, r)),
            shape: shape(w * s, h * s, rad * s),
            clip: lim_ui_core::ClipScope::Children,
            ..Default::default()
        },
    );
    ui.scene.add(
        ui.engine,
        clip_node,
        Rect::from_wh(w, h),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            shape: shape(w * s, h * s, rad * s),
            clip: lim_ui_core::ClipScope::Content,
            layer: Some(lim_ui_core::SaveLayerSpec {
                opacity: Prop::Slot(alpha),
                backdrop: filter,
                backdrop_tile_mode: sk::TileMode::Clamp,
                bounds: space.bounds(envelope),
                ..Default::default()
            }),
            content: vec![
                DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::Static(crate::scene::fill(tint(tier, light))),
                    bounds: BoundsPolicy::Auto,
                },
                DrawOp::Shape {
                    geometry: Some(Reactive::Static(NodeShape::RRect(rim_rect))),
                    paint: Reactive::Static(rim),
                    bounds: BoundsPolicy::Auto,
                },
            ],
            ..Default::default()
        },
    );
}

// Persistent backdrops own a separate uniform pool. A page remount must
// never hand the navigation lens slots to a search field or pause control.
pub(crate) fn backdrop(
    ui: &mut Ui<'_>,
    r: Rect,
    lens: [f32; 4],
    light: bool,
    persistent: Option<&mut Materials>,
) -> (Mode, Option<GlassBackdropSlots>) {
    let (x, y, w, h) = (r.left, r.top, r.width(), r.height());
    let rad = w.min(h) * 0.5;
    let envelope = Rect::from_wh(w, h).with_outset((4., 4.));
    let Material {
        tier,
        filter,
        slots,
        space,
    } = material(ui, r, lens, light, persistent, envelope);
    crate::controls::theme_shadow(ui, [x, y, w, h], rad, false);
    if let Some(filter) = filter {
        ui.scene.add(
            ui.engine,
            ui.parent,
            r,
            VisualSpec {
                transform: Prop::Static(space.transform(r, r)),
                shape: shape(w * space.0, h * space.0, rad * space.0),
                hit: HitMode::IgnoreSubtree,
                underlay: vec![DrawOp::Backdrop {
                    filter,
                    tile_mode: sk::TileMode::Clamp,
                    bounds: space.bounds(envelope),
                }],
                ..Default::default()
            },
        );
    }
    (tier, slots)
}

fn material(
    ui: &mut Ui<'_>,
    r: Rect,
    lens: [f32; 4],
    light: bool,
    persistent: Option<&mut Materials>,
    envelope: Rect,
) -> Material {
    let (w, h) = (r.width(), r.height());
    let dpr = ui.settings["dpr"].as_f64().unwrap_or(1.) as f32;
    let mut tier = mode(
        ui.settings["glassMode"].as_str(),
        ui.settings["gpu"] == true,
        w * h * dpr * dpr,
    );
    let requested = tier;
    let materials = persistent.unwrap_or(&mut ui.scene.glass);
    let mut filter = None;
    let mut slots = None;
    if matches!(tier, Mode::Liquid | Mode::Performance) {
        materials.performance = tier == Mode::Performance;
        filter = materials.liquid(ui.engine, r, lens, light, dpr, envelope);
        if filter.is_some() {
            slots = Some(materials.pool[materials.used - 1]);
        } else {
            tier = Mode::Blur
        }
    }
    if tier == Mode::Blur {
        filter = sk::image_filters::blur((9., 9.), sk::TileMode::Clamp, None, None)
            .map(Reactive::Static);
        if filter.is_none() {
            tier = Mode::Tint
        }
    }
    if !ui.scene.glass_warned {
        if matches!(requested, Mode::Liquid | Mode::Performance) && tier == Mode::Blur {
            ui.scene.glass_notice = Some("当前渲染器不支持液态玻璃，暂用高斯模糊");
        } else if tier == Mode::Tint && requested != tier {
            ui.scene.glass_notice = Some("当前渲染器不支持背景滤镜，暂用半透明底色");
        }
    }
    Material {
        tier,
        filter,
        slots,
        space: GlassSpace::new(tier, dpr),
    }
}

// Change the actual rounded rect, not the aspect ratio of a recorded circle.
// One transform moves the plate, while the original hit box follows search_shift.
pub(crate) struct SearchPlate {
    pub origin: Option<Rect>,
    translation: Slot<sk::Matrix>,
    space: GlassSpace,
    size: Slot<[f32; 2]>,
    lens: Option<GlassBackdropSlots>,
    light: bool,
}

impl SearchPlate {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            origin: None,
            translation: engine.create_slot(sk::Matrix::new_identity()),
            space: GlassSpace(1.),
            size: engine.create_slot([1., 1.]),
            lens: None,
            light: true,
        }
    }

    pub fn teardown(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        engine.destroy_slot(self.translation)?;
        engine.destroy_slot(self.size)?;
        self.lens = None;
        Ok(())
    }

    pub fn sample(&self, engine: &mut UiEngine, dest: Rect, field: Rect) -> anyhow::Result<()> {
        let (w, h) = (field.width(), field.height());
        engine.set_slot(self.translation, self.space.transform(dest, field))?;
        engine.set_slot(self.size, [w * self.space.0, h * self.space.0])?;
        if let Some(slots) = self.lens {
            let (a, b) = (w * 0.5, h * 0.5);
            let (oa, ob) = optics(a.min(b) - 0.45);
            engine.set_slot(slots.optics_a, oa)?;
            engine.set_slot(slots.optics_b, ob)?;
            engine.set_slot(slots.track_geom, [a, b, a - 0.45, b - 0.45])?;
            engine.set_slot(
                slots.viewport_meta,
                [field.left, field.top, 0., self.light as u8 as f32],
            )?;
            engine.set_slot(
                slots.pointer_light,
                [field.left + 24., field.top + 4., 0.36, 0.],
            )?;
        }
        Ok(())
    }
}

pub fn search_plate(ui: &mut Ui<'_>, r: Rect, light: bool) {
    // LIM bakes the filter crop at mount. The shape and optical uniforms
    // change every frame, including when contracting into the small button.
    let from = ui.scene.search_plate.origin.unwrap_or(r);
    let envelope = Rect::from_wh(r.width().max(from.width()), r.height().max(from.height()))
        .with_outset((4., 4.));
    let Material {
        tier,
        filter,
        slots,
        space,
    } = material(ui, r, [0.; 4], light, None, envelope);
    let plate = &mut ui.scene.search_plate;
    plate.lens = slots;
    plate.space = space;
    plate.light = light;
    let size = plate.size;
    let shift = plate.translation;
    let dark = ui.p.dark;
    let shape = Reactive::dynamic([size.into()], move |ctx| {
        let [w, h] = *ctx.read(size)?;
        let radius = w.min(h) * 0.5;
        Ok(NodeShape::RRect(sk::RRect::new_rect_xy(
            Rect::from_wh(w, h),
            radius,
            radius,
        )))
    });
    let paint = |brush| DrawOp::Shape {
        geometry: None,
        paint: Reactive::Static(brush),
        bounds: BoundsPolicy::Auto,
    };
    // Match `controls::theme_shadow(..., false)` (used by NavigationBar) so
    // returning from search to the dock search button has zero shadow pop.
    let s = space.0;
    let shadow_pic = Reactive::dynamic([size.into()], move |ctx| {
        let [w, h] = *ctx.read(size)?;
        let radius = w.min(h) * 0.5;
        let tint = if dark {
            Color::BLACK
        } else {
            Color::new(0xff0f172a)
        };
        let layers: [(f32, f32, f32); 2] = if dark {
            [(8., 24., 0.44), (1., 2., 0.28)]
        } else {
            [(8., 24., 0.08), (2., 6., 0.04)]
        };
        let pad = 44. * s;
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(
            Rect::from_xywh(-pad, -pad, w + 2. * pad, h + 2. * pad),
            false,
        );
        canvas.save();
        let base = Rect::from_wh(w, h);
        canvas.clip_rrect(
            sk::RRect::new_rect_xy(base, radius, radius),
            sk::ClipOp::Difference,
            true,
        );
        let mut brush = sk::Paint::default();
        brush.set_anti_alias(true);
        for &(dy, blur, alpha) in layers.iter().rev() {
            let color = tint.with_a((tint.a() as f32 * alpha).round() as u8);
            brush.set_color(color).set_mask_filter(sk::MaskFilter::blur(
                sk::BlurStyle::Normal,
                blur * 0.5 * s,
                true,
            ));
            canvas.draw_round_rect(Rect::from_xywh(0., dy * s, w, h), radius, radius, &brush);
        }
        canvas.restore();
        recorder.finish_recording_as_picture(None).ok_or(
            lim_ui_core::ResolveError::InvalidSkiaObject("search_shadow"),
        )
    });
    let mut edge = crate::scene::fill(Color::WHITE.with_a(if light { 202 } else { 110 }));
    edge.set_stroke(true).set_stroke_width(space.0);
    let mut underlay = vec![DrawOp::Picture {
        picture: shadow_pic,
        matrix: None,
        paint: None,
        bounds: space.bounds(envelope.with_outset((44., 44.))),
    }];
    if let Some(filter) = filter {
        underlay.push(DrawOp::Backdrop {
            filter,
            tile_mode: sk::TileMode::Clamp,
            bounds: space.bounds(envelope),
        });
    }
    ui.scene.add(
        ui.engine,
        ui.parent,
        r,
        VisualSpec {
            transform: Prop::Slot(shift),
            shape,
            hit: HitMode::IgnoreSubtree,
            underlay,
            content: vec![paint(crate::scene::fill(tint(tier, light))), paint(edge)],
            ..Default::default()
        },
    );
}

/// An animated lens and its source occupy different coordinate systems.
/// Keep a fixed, full-resolution sampling square through the entire spring.
///
/// Both desktop libmpv and Android Route B present video frames directly as
/// Skia `sk::Image`s, so `DrawOp::Backdrop` samples the live video surface in
/// physical pixel coordinates uniformly on all platforms without PixelCopy.
pub(crate) struct PausePlate {
    origin: Rect,
    translation: Slot<sk::Matrix>,
    space: GlassSpace,
    radius: Slot<f32>,
    alpha: Slot<f32>,
    size: f32,
    half: f32,
    lens: Option<GlassBackdropSlots>,
}
impl PausePlate {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            origin: Rect::default(),
            translation: engine.create_slot(sk::Matrix::new_identity()),
            space: GlassSpace(1.),
            radius: engine.create_slot(1.),
            alpha: engine.create_slot(1.),
            size: 0.,
            half: 0.,
            lens: None,
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        engine.destroy_slot(self.translation)?;
        engine.destroy_slot(self.radius)?;
        engine.destroy_slot(self.alpha)?;
        self.lens = None;
        self.size = 0.;
        Ok(())
    }
    pub fn clear(&mut self) {
        self.size = 0.;
        self.lens = None;
    }
    pub fn mount(&mut self, ui: &mut Ui<'_>, stage: [f32; 4], diameter: f32) {
        let [x, y, w, h] = stage;
        let dpr = ui.settings["dpr"].as_f64().unwrap_or(1.) as f32;
        // 1.07 is the peak of the existing spring. Include an AA/blur margin.
        let edge = (diameter * 1.08 * dpr).ceil() + 8.;
        let side = edge / dpr;
        self.size = diameter;
        self.half = side * 0.5;
        let r = Rect::from_xywh(x + (w - side) * 0.5, y + (h - side) * 0.5, side, side);
        let env = Rect::from_wh(side, side).with_outset((4., 4.));
        let Material {
            tier,
            filter,
            slots,
            space,
        } = material(ui, r, [0.; 4], false, None, env);
        self.origin = r;
        self.space = space;
        self.lens = slots;
        let radius = self.radius;
        let alpha = self.alpha;
        let c = self.half * space.0;
        let make_shape = || {
            Reactive::dynamic([radius.into()], move |ctx| {
                let rad = *ctx.read(radius)? * space.0;
                Ok(NodeShape::RRect(sk::RRect::new_rect_xy(
                    Rect::new(c - rad, c - rad, c + rad, c + rad),
                    rad,
                    rad,
                )))
            })
        };
        let mut content = Vec::new();
        let mut edge = crate::scene::fill(Color::WHITE.with_a(110));
        edge.set_stroke(true).set_stroke_width(2. * space.0);
        for paint in [crate::scene::fill(tint(tier, false)), edge] {
            content.push(DrawOp::Shape {
                geometry: None,
                paint: Reactive::Static(paint),
                bounds: BoundsPolicy::Auto,
            });
        }
        // Clip on the outer device-space wrapper first so the inner SaveLayer's
        // backdrop samples live video pixels inside the animated circle, then
        // composites backdrop + tint + rim back with smooth opacity modulation.
        let clip_node = ui.scene.add(
            ui.engine,
            ui.parent,
            r,
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                transform: Prop::Slot(self.translation),
                shape: make_shape(),
                clip: lim_ui_core::ClipScope::Children,
                ..Default::default()
            },
        );
        ui.scene.add(
            ui.engine,
            clip_node,
            Rect::from_wh(r.width(), r.height()),
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                shape: make_shape(),
                clip: lim_ui_core::ClipScope::Content,
                layer: Some(lim_ui_core::SaveLayerSpec {
                    opacity: Prop::Slot(alpha),
                    backdrop: filter,
                    backdrop_tile_mode: sk::TileMode::Clamp,
                    bounds: space.bounds(env),
                    ..Default::default()
                }),
                content,
                ..Default::default()
            },
        );
    }
    pub fn sample(
        &self,
        engine: &mut UiEngine,
        (cx, cy): (f32, f32),
        scale: f32,
        alpha: f32,
    ) -> anyhow::Result<()> {
        if self.size <= 0. {
            return Ok(());
        }
        // Snap the moving sample origin in device pixels. The lens changes
        // radius while the backdrop stays at native resolution.
        let field = Rect::from_xywh(
            cx - self.half,
            cy - self.half,
            self.half * 2.,
            self.half * 2.,
        );
        engine.set_slot(self.translation, self.space.transform(self.origin, field))?;
        let rad = self.size * 0.5 * scale;
        engine.set_slot(self.radius, rad)?;
        engine.set_slot(self.alpha, alpha.clamp(0., 1.))?;
        if let Some(lens) = self.lens {
            let r = (rad - 0.45).max(0.5);
            let (a, b) = optics(r);
            engine.set_slot(lens.viewport_meta, [field.left, field.top, 0., 0.])?;
            engine.set_slot(
                lens.pointer_light,
                [field.left + 24., field.top + 4., 0.36, 0.],
            )?;
            engine.set_slot(lens.track_geom, [self.half, self.half, r, r])?;
            engine.set_slot(lens.optics_a, a)?;
            engine.set_slot(lens.optics_b, b)?;
        }
        Ok(())
    }
}

pub(crate) fn tint(tier: Mode, light: bool) -> Color {
    let alpha = match (tier, light) {
        (Mode::Liquid | Mode::Performance, true) => 120,
        (Mode::Blur, true) => 148,
        (Mode::Tint, true) => 212,
        (Mode::Liquid | Mode::Performance, false) => 8,
        (Mode::Blur, false) => 81,
        (Mode::Tint, false) => 171,
    };
    let tint = if light {
        Color::WHITE
    } else {
        Color::from(0xff17191f)
    };
    tint.with_a(alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_material_avoids_large_software_backdrops() {
        assert_eq!(mode(None, true, 250000.), Mode::Liquid);
        assert_eq!(mode(Some("auto"), false, 100000.), Mode::Blur);
        assert_eq!(mode(Some("auto"), false, 250000.), Mode::Tint);
        assert_eq!(mode(Some("liquid"), false, 250000.), Mode::Liquid);
        assert_eq!(mode(Some("tint"), true, 200.), Mode::Tint);
        assert_eq!(
            mode(Some("liquidPerformance"), true, 90000.),
            Mode::Performance
        );
        for light in [true, false] {
            assert_eq!(tint(Mode::Liquid, light), tint(Mode::Performance, light));
        }
    }

    #[test]
    fn glass_coordinates_follow_physical_pixels_without_changing_layout() {
        let from = Rect::from_xywh(45., 34., 236., 60.);
        let field = Rect::from_xywh(27.33, 83.47, 261., 52.);
        for density in [1.5, 2.25, 2.625, 3., 3.5, 4.] {
            let space = GlassSpace::new(Mode::Liquid, density);
            for r in [from, field] {
                let m = space.transform(from, r);
                let p = m.map_point((0., 0.));
                let q = m.map_point((1., 1.));
                assert!(((from.left + p.x) * density - (r.left * density).round()).abs() < 1e-4);
                assert!(((from.top + p.y) * density - (r.top * density).round()).abs() < 1e-4);
                assert!(((q.x - p.x) * density - 1.).abs() < 1e-4);
                assert!(((q.y - p.y) * density - 1.).abs() < 1e-4);
            }
            for mode in [Mode::Performance, Mode::Blur, Mode::Tint] {
                assert_eq!(
                    GlassSpace::new(mode, density).transform(from, field),
                    sk::Matrix::translate((field.left - from.left, field.top - from.top))
                );
            }
        }
    }

    // A 1px grating remains separable through the flat part of clear glass.
    // Rendering an entire filter chain in logical pixels loses these lines,
    // even when the end result is upscaled to the correct display dimensions.
    #[test]
    fn clear_glass_preserves_device_pixel_detail() -> anyhow::Result<()> {
        use crate::scene::style;
        use lim_ui_core::{Background, RepaintRegion, ReplayRequest, ViewportId};
        const VP: ViewportId = ViewportId(0);
        for density in [1., 2.25, 3.] {
            let mut engine = UiEngine::new();
            let root =
                engine.create_viewport(VP, (128., 128.).into(), density, Default::default())?;
            let size = (128. * density) as i32;
            let mut lines = sk::PictureRecorder::new();
            let canvas = lines.begin_recording(Rect::from_wh(128., 128.), false);
            let mut paint = sk::Paint::default();
            paint.set_color(Color::WHITE);
            for x in (0..size).step_by(2) {
                canvas.draw_rect(
                    Rect::from_xywh(x as f32 / density, 0., 1. / density, 128.),
                    &paint,
                );
            }
            let bg = engine.create_node(
                VP,
                style(0., 0., 128., 128.),
                VisualSpec {
                    content: vec![DrawOp::Picture {
                        picture: Reactive::Static(lines.finish_recording_as_picture(None).unwrap()),
                        matrix: None,
                        paint: None,
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            )?;
            engine.append_child(root, bg)?;
            let envelope = Rect::from_wh(96., 96.);
            let rect = Rect::from_xywh(17., 15., 96., 96.);
            let space = GlassSpace::new(Mode::Liquid, density);
            let mut materials = Materials::default();
            let filter = materials
                .liquid(&mut engine, rect, [0.; 4], false, density, envelope)
                .unwrap();
            let plate = engine.create_node(
                VP,
                style(rect.left, rect.top, rect.width(), rect.height()),
                VisualSpec {
                    transform: Prop::Static(space.transform(rect, rect)),
                    shape: shape(96. * density, 96. * density, 48. * density),
                    underlay: vec![DrawOp::Backdrop {
                        filter,
                        tile_mode: sk::TileMode::Clamp,
                        bounds: space.bounds(envelope),
                    }],
                    ..Default::default()
                },
            )?;
            engine.append_child(root, plate)?;
            let mut surface = sk::surfaces::raster_n32_premul((size, size)).unwrap();
            let frame = engine.prepare_frame(VP)?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color::BLACK.into()),
                },
            )?;
            frame.commit_frame();
            let mut pixels = [0u8; 16 * 4];
            assert!(surface.read_pixels(
                &sk::ImageInfo::new_n32_premul((16, 1), None),
                &mut pixels,
                64,
                (size / 2 - 8, size / 2)
            ));
            let contrasts: Vec<_> = pixels
                .chunks_exact(8)
                .map(|p| p[0].abs_diff(p[4]))
                .collect();
            assert!(
                contrasts.iter().all(|&c| c > 120),
                "{density}x {contrasts:?}"
            );
        }
        Ok(())
    }
}
