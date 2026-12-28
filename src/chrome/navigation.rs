//! One owner for the floating rail, shared by every route. The LIM mount is
//! separate from the disposable page layers. No route owns a drag or a tween.
use super::{Dock, TABS, glyph, primary};
use crate::{
    glass,
    model::{Action, Route},
    scene::Scene,
    ui::Ui,
};
use anyhow::Result;
use lim_liquid_glass::GlassBackdropSlots;
use lim_ui_core::{
    BoundsPolicy, DrawOp, HitMode, NodeId, Prop, Reactive, Slot, UiEngine, VisualSpec,
};
use skia_safe::{self as sk, Color, Matrix, Rect};
use std::time::Instant;

const DURATION: f32 = 0.160;

#[derive(Clone, Copy)]
enum Curve {
    Ease,
    Spring,
    #[cfg(test)]
    Smooth,
}

#[derive(Default)]
struct Motion {
    value: f32,
    from: f32,
    target: f32,
    clock: super::FrameClock,
}
impl Motion {
    fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.clock = Default::default();
    }
    fn to(&mut self, target: f32) {
        if self.target != target {
            self.from = self.value;
            self.target = target;
            self.clock = Default::default();
        }
    }
    fn active(&self) -> bool {
        self.clock.running() || self.value != self.target
    }
    // Start on the first presented sample, not before a new page is built.
    // An interruption always starts from the last visible position.
    fn step(&mut self, now: Instant, duration: f32, curve: Curve, reduced: bool) -> f32 {
        if self.active() {
            let t = self.clock.advance(now, duration);
            if reduced || t >= 1. {
                self.snap(self.target);
            } else {
                let p = match curve {
                    Curve::Spring => {
                        // One small overshoot with zero velocity at rest.
                        let u = 1. - t;
                        1. - u * u * (1.78 * u - 0.78)
                    }
                    Curve::Ease => super::ease(t * 160.),
                    #[cfg(test)]
                    Curve::Smooth => super::smooth(t),
                };
                self.value = self.from + (self.target - self.from) * p;
            }
        }
        self.value
    }
}

#[derive(Clone, Copy)]
struct Grab {
    track: Rect,
    phone: bool,
    origin: sk::Point,
    pad: f32,
    index: usize,
    dragging: bool,
}

impl Grab {
    fn axis(self, x: f32, y: f32) -> f32 {
        if self.phone {
            x - self.track.left
        } else {
            y - self.track.top
        }
    }

    fn position(self, x: f32, y: f32) -> f32 {
        let length = if self.phone {
            self.track.width()
        } else {
            self.track.height()
        };
        let pad = self.pad;
        let step = ((length - 2. * pad) / 4.).max(1.);
        ((self.axis(x, y) - pad) / step - 0.5).clamp(0., 3.)
    }

    fn contains(self, x: f32, y: f32) -> bool {
        // A little cross-axis forgiveness, but never include the search button.
        let (dx, dy) = if self.phone { (4., 16.) } else { (16., 4.) };
        x >= self.track.left - dx
            && x <= self.track.right + dx
            && y >= self.track.top - dy
            && y <= self.track.bottom + dy
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    dock: Dock,
    parent: NodeId,
    dpr: f32,
    dark: bool,
    gpu: bool,
    mode: glass::Mode,
}

struct Mount {
    key: Key,
    root: NodeId,
    tabs: [NodeId; 4],
    track: NodeId,
    search: NodeId,
    lens: Option<GlassBackdropSlots>,
    button: Option<GlassBackdropSlots>,
}

pub(crate) struct NavigationBar {
    mount: Option<Mount>,
    materials: glass::Materials,
    // Transform and picture slots are allocated once for the lifetime of App.
    button_matrix: Slot<Matrix>,
    face: Slot<[f32; 4]>,
    tone: Slot<f32>,
    selected: usize,
    grab: Option<Grab>,
    last_track: Rect,
    position: Motion,
    press: Motion,
    contrast: Motion,
    visibility: Motion,
    enabled: bool,
    separate_search: bool,
    unread: bool,
    reduced: bool,
}

impl NavigationBar {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            mount: None,
            materials: Default::default(),
            button_matrix: engine.create_slot(Matrix::new_identity()),
            face: engine.create_slot([0.; 4]),
            tone: engine.create_slot(0.),
            selected: 0,
            grab: None,
            last_track: Rect::default(),
            position: Motion::default(),
            press: Motion::default(),
            contrast: Motion::default(),
            visibility: Motion::default(),
            enabled: false,
            separate_search: false,
            unread: false,
            reduced: false,
        }
    }

    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        if let Some(old) = self.mount.take() {
            let _ = engine.remove_node(old.root);
        }
        self.materials.teardown(engine)?;
        engine.destroy_slot(self.button_matrix)?;
        engine.destroy_slot(self.face)?;
        engine.destroy_slot(self.tone)?;
        Ok(())
    }

    pub fn active(&self) -> bool {
        self.position.active()
            || self.press.active()
            || self.contrast.active()
            || self.visibility.active()
    }

    pub fn dock(&self, w: f32, h: f32, safe: [f32; 4], primary: bool) -> Dock {
        Dock::at(w, h, safe, primary)
    }

    pub fn tracking(&self) -> bool {
        self.grab.is_some()
    }

    pub fn down(&mut self, node: NodeId, x: f32, y: f32) {
        let Some(m) = self.mount.as_ref().filter(|_| self.enabled) else {
            return;
        };
        let tab = m.tabs.iter().position(|t| *t == node);
        if node != m.track && tab.is_none() {
            return;
        }
        let mut grab = Grab {
            track: self.last_track,
            pad: 6.,
            phone: m.key.dock.phone,
            origin: sk::Point::new(x, y),
            index: 0,
            dragging: false,
        };
        grab.index = tab.unwrap_or_else(|| grab.position(x, y).round() as usize);
        self.grab = Some(grab);
        self.position.to(grab.index as f32);
        self.press.to(1.);
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let Some(g) = &mut self.grab else { return };
        if !g.contains(x, y) {
            self.position.to(self.selected as f32);
            self.press.to(0.);
            return;
        }
        self.press.to(1.);
        if (g.axis(x, y) - g.axis(g.origin.x, g.origin.y)).abs() > 6. {
            g.dragging = true;
        }
        if g.dragging {
            self.position.snap(g.position(x, y));
        } else {
            self.position.to(g.index as f32);
        }
    }

    pub fn cancel(&mut self) {
        if self.grab.take().is_some() {
            self.press.to(0.);
            self.position.to(self.selected as f32);
        }
    }

    pub fn release(&mut self, x: f32, y: f32, tap: bool, drag: bool) -> Option<Route> {
        let g = self.grab.take()?;
        self.press.to(0.);
        let index = if tap {
            g.index
        } else {
            g.position(x, y).round() as usize
        };
        if !self.enabled
            || !g.contains(x, y)
            || !(tap || drag && g.dragging && index != self.selected)
        {
            self.position.to(self.selected as f32);
            return None;
        }
        self.position.to(index as f32);
        Some(Route::root(TABS[index]))
    }
}

impl NavigationBar {
    // The shell's chrome parent outlives scene.clear(). Only structural changes
    // (viewport, renderer, material or theme) need a new backing surface.
    pub fn sync(
        &mut self,
        ui: &mut Ui<'_>,
        parent: NodeId,
        from: Option<&Route>,
        unread: u64,
        full: bool,
    ) -> Result<()> {
        let current = primary(ui.route) && !full;
        let returning = current && from.is_some_and(|r| r.name == "search");
        let initial = self.mount.is_none();
        self.enabled = current;
        self.reduced = ui.settings["reducedMotion"] == true;
        self.unread = unread > 0;
        self.separate_search = returning || ui.route.name == "search";
        if !current {
            self.cancel();
        }
        if current {
            let index = TABS.iter().position(|t| *t == ui.route.name).unwrap();
            if self.selected != index {
                self.cancel();
                self.selected = index;
            }
            if self.grab.is_none() {
                self.position.to(index as f32);
            }
        }
        if initial || full {
            self.visibility.snap(if current { 1. } else { 0. });
            self.position.snap(self.selected as f32);
        } else {
            self.visibility.to(if current { 1. } else { 0. });
        }
        if !current && (initial || full || self.visibility.value == 0.) {
            return Ok(());
        }
        // The disappearing rail belongs to the pre-IME viewport. Do not
        // recenter it when Android shortens the page under the keyboard.
        if !current && ui.route.name == "search" {
            return Ok(());
        }
        let dock = Dock::new(ui.w, ui.h, ui.settings, true);
        let dpr = ui.settings["dpr"].as_f64().unwrap_or(1.) as f32;
        let gpu = ui.settings["gpu"] == true;
        let key = Key {
            parent,
            dock,
            dpr,
            dark: ui.p.dark,
            gpu,
            mode: glass::mode(
                ui.settings["glassMode"].as_str(),
                gpu,
                dock.track.width() * dock.track.height() * dpr * dpr,
            ),
        };
        // Short lists end above the reserved dock space. Keep dark ink on
        // that light background even on the two video tabs. Don't sample
        // individual covers or switch contrast mid-scroll.
        let plain = if current {
            self.selected >= 2
                || ui
                    .scene
                    .lanes
                    .get("page")
                    .is_none_or(|lane| lane.state.max_offset()[1] <= 0.)
        } else {
            self.contrast.target >= 0.5
        };
        let light = !key.dark && (!dock.phone || plain);
        if self.mount.as_ref().is_none_or(|m| m.key != key) {
            self.contrast.snap(light as u8 as f32);
            self.mount(ui, key, light)?;
        } else {
            self.contrast.to(light as u8 as f32);
        }
        let m = self.mount.as_ref().unwrap();
        if current {
            // Focus order and action lookup are frame-local. Re-register the
            // existing IDs without re-creating nodes, materials or the gesture.
            ui.scene.actions.insert(m.track, Action::None);
            for (node, tab) in m.tabs.into_iter().zip(TABS) {
                ui.scene.actions.insert(node, Action::Go(Route::root(tab)));
                ui.scene.order.push(node);
            }
            if returning {
                let button = dock.search;
                ui.scene.search_rect = Some(button);
                super::returning_search(ui, button, light);
            } else {
                ui.scene
                    .actions
                    .insert(m.search, Action::Go(Route::root("search")));
                ui.scene.order.push(m.search);
            }
        }
        Ok(())
    }

    fn mount(&mut self, ui: &mut Ui<'_>, key: Key, light: bool) -> Result<()> {
        if let Some(old) = self.mount.take() {
            ui.scene.router.on_nodes_removed(&[old.root]);
            ui.engine.remove_node(old.root)?;
        }
        self.materials.reset();
        let saved = ui.parent;
        let root = ui.scene.add(
            ui.engine,
            key.parent,
            Rect::from_wh(ui.w, ui.h),
            VisualSpec {
                hit: HitMode::PassThroughSelf,
                transform: Prop::Slot(ui.scene.bottom_shift),
                ..Default::default()
            },
        );
        let mut plate = |button: bool| {
            let r = if button {
                key.dock.search
            } else {
                key.dock.track
            };
            ui.parent = ui.scene.add(
                ui.engine,
                root,
                Rect::from_wh(ui.w, ui.h),
                VisualSpec {
                    hit: HitMode::PassThroughSelf,
                    transform: if button {
                        Prop::Slot(self.button_matrix)
                    } else {
                        Prop::Static(Matrix::new_identity())
                    },
                    ..Default::default()
                },
            );
            let (mode, slots) = glass::backdrop(ui, r, [0.; 4], light, Some(&mut self.materials));
            let face = self.face;
            let tone = self.tone;
            let picture = Reactive::dynamic([face.into(), tone.into()], move |ctx| {
                let [pos, press, unread, _] = *ctx.read(face)?;
                let contrast = *ctx.read(tone)?;
                let mut recorder = sk::PictureRecorder::new();
                let canvas = recorder.begin_recording(Rect::from_wh(r.width(), r.height()), false);
                draw_face(
                    canvas,
                    key.dock,
                    button,
                    mode,
                    contrast,
                    pos,
                    press,
                    unread > 0.,
                );
                recorder
                    .finish_recording_as_picture(None)
                    .ok_or(lim_ui_core::ResolveError::InvalidSkiaObject("navigation"))
            });
            let node = ui.scene.add(
                ui.engine,
                ui.parent,
                r,
                VisualSpec {
                    content: vec![DrawOp::Picture {
                        picture,
                        matrix: None,
                        paint: None,
                        bounds: BoundsPolicy::Envelope(Rect::from_wh(r.width(), r.height())),
                    }],
                    ..Default::default()
                },
            );
            (node, slots)
        };
        let (track, lens) = plate(false);
        let (search, button) = plate(true);
        let tabs = std::array::from_fn(|i| {
            let b = key
                .dock
                .button(i)
                .with_offset((-key.dock.track.left, -key.dock.track.top));
            ui.scene.add(ui.engine, track, b, VisualSpec::default())
        });
        ui.parent = saved;
        self.mount = Some(Mount {
            key,
            root,
            tabs,
            track,
            search,
            lens,
            button,
        });
        Ok(())
    }

    pub fn sample(
        &mut self,
        engine: &mut UiEngine,
        scene: &mut Scene,
        w: f32,
        safe: [f32; 4],
    ) -> Result<()> {
        let now = crate::motion::now();
        let pos = self
            .position
            .step(now, DURATION * 1.5, Curve::Spring, self.reduced);
        let lift = self
            .press
            .step(now, DURATION * 0.8, Curve::Ease, self.reduced);
        let tone = self.contrast.step(now, DURATION, Curve::Ease, self.reduced);
        let shown = self
            .visibility
            .step(now, DURATION * 1.5, Curve::Ease, self.reduced);
        let Some(m) = &self.mount else {
            engine.set_slot(scene.mini_shift, Matrix::new_identity())?;
            return Ok(());
        };
        let base = m.key.dock;
        let e = engine;
        // Continuously slide the phone mini-player in lockstep with the bottom
        // navigation bar visibility (0..1) so it never teleports 72 dp on swap.
        let mini_shift = if base.phone {
            let lift = base.track.height() + 12.;
            let dy = if self.enabled {
                lift * (1. - shown)
            } else {
                -lift * shown
            };
            if dy.abs() > 1e-4 {
                Matrix::translate((0., dy))
            } else {
                Matrix::new_identity()
            }
        } else {
            Matrix::new_identity()
        };
        e.set_slot(scene.mini_shift, mini_shift)?;
        let hidden = Matrix::translate((-32768., 0.));
        if shown <= 0. {
            e.set_slot(scene.bottom_shift, hidden)?;
            return Ok(());
        }
        let transform = super::shift(w, safe, shown);
        self.last_track = transform.map_rect(base.track).0;
        e.set_slot(scene.bottom_shift, transform)?;
        e.set_slot(
            self.button_matrix,
            if self.separate_search {
                hidden
            } else {
                Matrix::new_identity()
            },
        )?;
        e.set_slot(self.face, [pos, lift, self.unread as u8 as f32, 0.])?;
        e.set_slot(self.tone, tone)?;
        if let Some(s) = m.lens {
            let [x, y, rx, ry] = lens_geometry(base, pos, lift);
            // LIM applies the extra lift in the shader. Use the same center
            // and final radii as the translucent fallback and the ink rim.
            let factor = 1. + 0.14 * (0.28 + 0.72 * lift);
            e.set_slot(s.lens_geom, [x, y, rx / factor, ry / factor])?;
            e.set_slot(s.lens_lift, 0.28 + 0.72 * lift)?;
            e.set_slot(s.lens_state, [0.28, lift * 0.65, 8., 0.])?;
            e.set_slot(s.viewport_meta, [base.track.left, base.track.top, 0., tone])?;
            e.set_slot(
                s.pointer_light,
                [
                    base.track.left + 24. + (x - 24.) * lift,
                    base.track.top + 4. + (y - 12.) * lift,
                    0.36 + lift * 0.48,
                    0.,
                ],
            )?;
        }
        if let Some(s) = m.button {
            e.set_slot(
                s.viewport_meta,
                [base.search.left, base.search.top, 0., tone],
            )?;
        }
        Ok(())
    }

    // A flattened cover flight doesn't replay the live LIM tree. Record
    // the same face once and let the persistent visibility slot move it.
    // The two cached pages cannot supply a live backdrop during that pass.
    pub fn snapshot(&self) -> Option<sk::Picture> {
        let d = self.mount.as_ref()?.key.dock;
        let mut recorder = sk::PictureRecorder::new();
        let bounds = Rect::new(d.track.left, d.track.top, d.search.right, d.search.bottom);
        let c = recorder.begin_recording(bounds.with_outset((18., 18.)), false);
        for (button, r) in [(false, d.track), (true, d.search)] {
            let _guard = sk::AutoCanvasRestore::guard(c, true);
            let mut shadow = super::brush(0x210d131e);
            shadow.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, 6., true));
            let radius = r.width().min(r.height()) * 0.5;
            c.draw_round_rect(r.with_offset((0., 3.)), radius, radius, &shadow);
            c.translate((r.left, r.top));
            draw_face(
                c,
                d,
                button,
                glass::Mode::Tint,
                self.contrast.value,
                self.position.value,
                self.press.value,
                self.unread,
            );
        }
        recorder.finish_recording_as_picture(None)
    }

    #[cfg(any(test, all(target_os = "android", feature = "fixtures")))]
    pub fn inspect(&self) -> serde_json::Value {
        serde_json::json!({
            "node": self.mount.as_ref().map(|m|format!("{:?}",m.root)),
            "tracking": self.tracking(), "selection":self.selected,
            "position":self.position.value,"lift":self.press.value,
            "shown":self.visibility.value
        })
    }

    #[cfg(test)]
    pub fn liquid_count(&self) -> usize {
        self.materials.liquid_count()
    }

    #[cfg(test)]
    pub fn visibility_value(&self) -> f32 {
        self.visibility.value
    }
}

fn lens_geometry(d: Dock, pos: f32, lift: f32) -> [f32; 4] {
    let first = d.button(0);
    let other = d.button(1);
    let t = pos.clamp(-0.055, 3.055);
    let x = first.center_x() - d.track.left + (other.center_x() - first.center_x()) * t;
    let y = first.center_y() - d.track.top + (other.center_y() - first.center_y()) * t;
    let radius = (first.width().min(first.height()) * 0.5 - 4.).clamp(1., 24.);
    let stretch = (t - t.round()).abs() * 2.;
    let along = radius * (1. + 0.10 * lift + 0.15 * stretch);
    let across = radius * (1. + 0.10 * lift - 0.04 * stretch);
    if d.phone {
        [x, y, along, across]
    } else {
        [x, y, across, along]
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let lerp = |v: u8, w: u8| (v as f32 + (w as f32 - v as f32) * t).round() as u8;
    Color::from_argb(
        lerp(a.a(), b.a()),
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
    )
}

fn draw_face(
    c: &sk::Canvas,
    d: Dock,
    button: bool,
    mode: glass::Mode,
    tone: f32,
    pos: f32,
    lift: f32,
    unread: bool,
) {
    let rect = if button { d.search } else { d.track };
    let r = Rect::from_wh(rect.width(), rect.height());
    let radius = r.width().min(r.height()) / 2.;
    let tint = mix(glass::tint(mode, false), glass::tint(mode, true), tone);
    c.draw_round_rect(r, radius, radius, &crate::scene::fill(tint));
    let outline = Color::WHITE.with_a((110. + 92. * tone) as u8);
    c.draw_round_rect(
        r.with_inset((0.5, 0.5)),
        radius - 0.5,
        radius - 0.5,
        super::stroke(0xffffffff, 1.).set_color(outline),
    );
    let light = tone >= 0.5;
    let ink = if light { 0xff17191f } else { 0xffffffff };
    if button {
        glyph(c, 4, r.center_x(), r.center_y(), 25., ink, !light, 0.);
        return;
    }
    let [x, y, rx, ry] = lens_geometry(d, pos, lift);
    let lens = Rect::from_xywh(x - rx, y - ry, 2. * rx, 2. * ry);
    let shade = mix(Color::from(0x2bffffff), Color::from(0x12101319), tone);
    c.draw_oval(lens, &crate::scene::fill(shade));
    let mut edge = super::stroke(0xffffffff, 1.);
    if lift > 0. {
        // A small directional highlight keeps the lens visible over a plain
        // background. No additional backdrop pass, even in the tint tier.
        use sk::gradient::{Colors, Gradient, Interpolation, shaders};
        let shine = |alpha: [u8; 4]| {
            let colors = alpha.map(|a| Color::WHITE.with_a(a).into());
            let stops = [0., 0.32, 0.72, 1.];
            let gradient = Gradient::new(
                Colors::new(&colors, Some(&stops), sk::TileMode::Clamp, None),
                Interpolation::default(),
            );
            shaders::linear_gradient(
                (
                    (x - rx * 0.48, y - ry * 0.87),
                    (x + rx * 0.48, y + ry * 0.87),
                ),
                &gradient,
                None,
            )
        };
        c.draw_oval(
            lens,
            super::brush(0xffffffff)
                .set_shader(shine([100, 8, 0, 32]))
                .set_alpha_f(lift),
        );
        edge.set_shader(shine([255, 110, 54, 224]));
    }
    c.draw_oval(lens, edge.set_alpha((70. + 172. * lift) as u8));
    for i in 0..4 {
        let b = d.button(i);
        let (x, y) = (b.center_x() - d.track.left, b.center_y() - d.track.top);
        let weight = (1. - (pos - i as f32).abs()).clamp(0., 1.);
        let selected = super::smooth(((weight - 0.18) / 0.64).clamp(0., 1.));
        let size = 23. - weight * 1.5;
        glyph(
            c,
            i,
            x,
            y,
            size * (1. + 0.10 * lift * weight),
            ink,
            !light,
            selected,
        );
        if i == 2 && unread {
            c.draw_circle((x + 10.5, y - 9.5), 3.5, &super::brush(0xfff45460));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cold_paint_reversal_and_reduced_motion_preserve_continuity() {
        let mut motion = Motion::default();
        let start = Instant::now();
        motion.to(1.);
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(motion.step(at(100), 0.24, Curve::Smooth, false), 0.);
        let shown = motion.step(at(230), 0.24, Curve::Smooth, false);
        assert!(shown > 0. && shown < 0.1);
        motion.to(0.);
        assert_eq!(motion.step(at(240), 0.24, Curve::Smooth, false), shown);
        assert!(motion.step(at(260), 0.24, Curve::Smooth, false) < shown);
        assert_eq!(motion.step(at(270), 0.24, Curve::Smooth, true), 0.);
        assert!(!motion.active());
    }

    #[test]
    fn lens_interpolates_along_the_correct_axis_and_stays_inside_the_glass() {
        for (width, height) in [(390., 844.), (1138., 711.)] {
            let dock = Dock::at(width, height, [0.; 4], true);
            for n in 0..=60 {
                let position = n as f32 / 20.;
                let [x, y, rx, ry] = lens_geometry(dock, position, 1.);
                assert!(x >= rx && x + rx <= dock.track.width());
                assert!(y >= ry && y + ry <= dock.track.height());
                let expected = 34. + position * 56.;
                let center = if dock.phone { (x, y) } else { (y, x) };
                assert!((center.0 - expected).abs() < 0.001);
                assert_eq!(center.1, 30.);
            }
        }
    }
}
