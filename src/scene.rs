//! Retained LIM scene bridge for the mounted pure-TS Signals application.
//!
//! `Scene` NEVER owns a `UiEngine`; the single authoritative `UiEngine` is owned
//! exclusively by `lim_host::HostDriver<MiaoBiliHostApp>` and borrowed into `Scene`
//! methods on the UI owner thread.

#![forbid(unsafe_code)]

use crate::{
    model::{Action, Card},
    motion::{Curve, MICRO, ScalarMotion},
    script::Script,
};
use anyhow::Result;
use lim_ui_core::{
    taffy::{
        self,
        prelude::{Position, auto, length},
    },
    *,
};
use skia_safe::{self as sk, Color, Rect};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

mod cover_decor;
pub use cover_decor::{CoverDecor, CoverDecorSpec};

pub type Offsets = HashMap<&'static str, [f32; 2]>;

pub fn hidden_shift() -> sk::Matrix {
    sk::Matrix::translate((-32768., 0.))
}

pub fn color_to_vec4(c: Color) -> [f32; 4] {
    [
        c.r() as f32 / 255.,
        c.g() as f32 / 255.,
        c.b() as f32 / 255.,
        c.a() as f32 / 255.,
    ]
}

fn vec4_to_color([r, g, b, a]: [f32; 4]) -> Color {
    Color::from_argb(
        (a.clamp(0., 1.) * 255.).round() as u8,
        (r.clamp(0., 1.) * 255.).round() as u8,
        (g.clamp(0., 1.) * 255.).round() as u8,
        (b.clamp(0., 1.) * 255.).round() as u8,
    )
}

fn scale_alpha(c: Color, factor: f32) -> Color {
    c.with_a((c.a() as f32 * factor.clamp(0., 1.)).round() as u8)
}

/// Live video frame drawn directly into `PosterDraw` without allocating a `PictureRecorder`.
#[derive(Clone)]
pub struct LivePosterFrame {
    pub image: sk::Image,
    pub aspect: String,
    pub mirror: bool,
}

#[derive(Clone)]
pub struct PosterOverlay {
    pub decor: Option<Rc<CoverDecor>>,
    pub live: Option<LivePosterFrame>,
    pub image: sk::Image,
    pub motion: crate::script::Motion,
}

#[derive(Clone, Default)]
struct PosterDraw(Rc<RefCell<Option<PosterOverlay>>>);

fn fitted_video_rect(w: f32, h: f32, img: &sk::Image, aspect: &str) -> Rect {
    let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
    match aspect {
        "fill" => crop(w, h, img, false),
        "16:9" => {
            let target = 16.0_f32 / 9.0;
            let (dw, dh) = if w / h.max(1.) > target {
                (h * target, h)
            } else {
                (w, w / target)
            };
            Rect::from_xywh((w - dw) * 0.5, (h - dh) * 0.5, dw, dh)
        }
        "4:3" => {
            let target = 4.0_f32 / 3.0;
            let (dw, dh) = if w / h.max(1.) > target {
                (h * target, h)
            } else {
                (w, w / target)
            };
            Rect::from_xywh((w - dw) * 0.5, (h - dh) * 0.5, dw, dh)
        }
        _ => {
            let scale = (w / iw).min(h / ih);
            let (dw, dh) = (iw * scale, ih * scale);
            Rect::from_xywh((w - dw) * 0.5, (h - dh) * 0.5, dw, dh)
        }
    }
}

impl NativeDraw for PosterDraw {
    fn draw(&self, canvas: &sk::Canvas) {
        let _scope = lim_ui_core::profile::scope("Cover");
        let guard = self.0.borrow();
        let Some(overlay) = guard.as_ref() else {
            return;
        };
        let motion = &overlay.motion;
        if let Some([x, y, cw, ch]) = motion.rect
            && let Some([ix, iy, iw, ih]) = motion.image
        {
            canvas.save();
            if let Some([a, b, l, t]) = motion.clip {
                canvas.clip_rect(Rect::from_xywh(a, b, l, t), sk::ClipOp::Intersect, false);
            }
            canvas.save();
            canvas.clip_rrect(
                sk::RRect::new_rect_xy(Rect::from_xywh(x, y, cw, ch), motion.radius, motion.radius),
                sk::ClipOp::Intersect,
                true,
            );
            let alpha = if let Some(live) = &overlay.live {
                canvas.draw_rect(Rect::from_xywh(x, y, cw, ch), &fill(Color::BLACK));
                let dest = fitted_video_rect(cw, ch, &live.image, &live.aspect).with_offset((x, y));
                canvas.save();
                if live.mirror {
                    canvas.translate((x + cw, 0.));
                    canvas.scale((-1., 1.));
                    canvas.translate((-x, 0.));
                }
                canvas.draw_image_rect_with_sampling_options(
                    &live.image,
                    None,
                    dest,
                    sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
                    &fill(Color::WHITE),
                );
                canvas.restore();
                motion.alpha.clamp(0., 1.)
            } else {
                1.
            };
            let poster = Rect::from_xywh(ix, iy, iw, ih);
            if iw < cw || ih < ch {
                canvas.save();
                canvas.clip_rect(poster, sk::ClipOp::Difference, false);
                canvas.draw_paint(fill(Color::BLACK).set_alpha_f(alpha));
                canvas.restore();
            }
            let mut paint = fill(Color::WHITE);
            paint.set_alpha_f(alpha);
            canvas.draw_image_rect_with_sampling_options(
                &overlay.image,
                None,
                poster,
                sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
                &paint,
            );
            canvas.restore();
            if let Some(decor) = &overlay.decor
                && motion.decor_alpha > 0.
            {
                let s = motion.decor_scale;
                canvas.translate((x, y));
                canvas.scale((s, s));
                decor.draw(
                    canvas,
                    cw / s,
                    ch / s,
                    motion.radius / s,
                    motion.decor_alpha,
                );
            }
            canvas.restore();
        }
    }
}

/// Static silhouette shared by the page mask and the GPU snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverAnchor {
    pub rect: Rect,
    pub radius: f32,
}

impl CoverAnchor {
    pub fn stage([x, y, w, h]: [f32; 4]) -> Self {
        Self {
            rect: Rect::from_xywh(x, y, w, h),
            radius: 0.,
        }
    }

    pub fn erase(self, canvas: &sk::Canvas, bg: Color, dpr: f32) {
        let bleed = if self.radius > 0. { 1. / dpr } else { 0. };
        let rect = self.rect.with_outset((bleed, bleed));
        let radius = self.radius + bleed;
        canvas.draw_rrect(sk::RRect::new_rect_xy(rect, radius, radius), &fill(bg));
    }
}

pub struct MediaHit {
    pub decor: Option<Rc<CoverDecor>>,
    pub anchor: CoverAnchor,
    pub scale: f32,
    pub image: Option<sk::Image>,
    pub card: Card,
    pub instance_key: Option<String>,
}

pub struct Scene {
    pub viewport: ViewportId,
    pub reduced: bool,
    pub glass_notice: Option<&'static str>,
    pub glass_warned: bool,
    pub viewer: crate::gallery::Viewer,
    pub occluded: Slot<f32>,
    pub search_shift: Slot<sk::Matrix>,
    pub search_icon_shift: Slot<sk::Matrix>,
    pub search_text_shift: Slot<sk::Matrix>,
    pub search_body_shift: Slot<sk::Matrix>,
    pub search_bg_alpha: Slot<f32>,
    pub search_chrome_alpha: Slot<f32>,
    pub search_chrome_shift: Slot<sk::Matrix>,
    pub search_body_alpha: Slot<f32>,
    pub search_rect: Option<Rect>,

    pub(crate) preferences: crate::bindings::view::Presentation,
    pub(crate) composition: crate::bindings::view::Projection<crate::bindings::view::Mounted>,

    focus_rect: Slot<[f32; 4]>,
    focus_color: Slot<[f32; 4]>,
    focus_alpha: ScalarMotion,
    focus_rect_t: ScalarMotion,
    focus_from: [f32; 4],
    focus_to: [f32; 4],
    focus_rgb: Color,
    poster_draw: Rc<RefCell<Option<PosterOverlay>>>,
    pub(crate) poster_node: Option<NodeId>,
    pub(crate) composite_node: Option<NodeId>,
    pub router: lim_input_router::TopologyRouter,
    pub script: Script,
    pub root: NodeId,
    pub layers: HashMap<NodeId, Vec<NodeId>>,
    pub view_generation: u64,
    pub fonts: sk::textlayout::FontCollection,
    pub error: Option<anyhow::Error>,
    torn_down: bool,
}

pub fn style(x: f32, y: f32, w: f32, h: f32) -> taffy::Style {
    taffy::Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(w.max(0.)),
            height: length(h.max(0.)),
        },
        ..Default::default()
    }
}

pub fn fill(color: Color) -> sk::Paint {
    let mut p = sk::Paint::default();
    p.set_color(color).set_anti_alias(true);
    p
}

pub fn crop(w: f32, h: f32, img: &sk::Image, contain: bool) -> Rect {
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let scale = if contain {
        (w / iw).min(h / ih)
    } else {
        (w / iw).max(h / ih)
    };
    Rect::from_xywh(
        (w - iw * scale) / 2.,
        (h - ih * scale) / 2.,
        iw * scale,
        ih * scale,
    )
}

/// Parameters for mounting retained transition overlays inside `UiEngine`.
pub struct OverlayMount {
    pub parent: NodeId,
    pub composite_parent: NodeId,
    pub w: f32,
    pub h: f32,
    pub composite: Option<Box<dyn NativeDraw>>,
    pub has_poster: bool,
}

impl Scene {
    #[cfg(test)]
    pub fn new(engine: &mut UiEngine, viewport: ViewportId) -> Result<Self> {
        Self::new_at(engine, viewport, Instant::now())
    }

    pub fn new_at(
        engine: &mut UiEngine,
        viewport: ViewportId,
        clock_origin: Instant,
    ) -> Result<Self> {
        let root = match engine.viewport_root(viewport) {
            Ok(root) => root,
            Err(_) => engine.create_viewport(
                viewport,
                sk::Size::new(1., 1.),
                1.,
                taffy::Style::default(),
            )?,
        };
        engine.set_viewport_round_pixels(viewport, false)?;
        let mut fonts = sk::textlayout::FontCollection::new();
        fonts.set_default_font_manager(sk::FontMgr::new(), None);
        crate::script::install_linux_sans_serif_alias_on(&mut fonts);
        let search_body_shift = engine.create_slot(sk::Matrix::new_identity());
        let search_body_alpha = engine.create_slot(1.);
        let script = Script::new_at(clock_origin)?;
        let preferences = script
            .program()
            .session(&serde_json::json!({"op":"display"}))?;
        Ok(Self {
            viewport,
            reduced: false,
            glass_notice: None,
            glass_warned: false,
            viewer: crate::gallery::Viewer::new(engine),
            occluded: engine.create_slot(0.),
            search_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_icon_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_text_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_body_shift,
            search_bg_alpha: engine.create_slot(1.),
            search_chrome_alpha: engine.create_slot(1.),
            search_chrome_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_body_alpha,
            search_rect: None,

            preferences,
            composition: Default::default(),

            focus_rect: engine.create_slot([0.; 4]),
            focus_color: engine.create_slot([0.; 4]),
            focus_alpha: ScalarMotion::at(0.),
            focus_rect_t: ScalarMotion::at(1.),
            focus_from: [0.; 4],
            focus_to: [0.; 4],
            focus_rgb: Color::TRANSPARENT,
            poster_draw: Rc::new(RefCell::new(None)),
            poster_node: None,
            composite_node: None,
            router: Default::default(),
            root,
            script,
            fonts,
            layers: HashMap::new(),
            view_generation: 0,
            error: None,
            torn_down: false,
        })
    }

    pub fn add(
        &mut self,
        engine: &mut UiEngine,
        parent: NodeId,
        rect: Rect,
        visual: VisualSpec,
    ) -> NodeId {
        if self.error.is_some() {
            return parent;
        }
        let result = engine
            .create_node(
                self.viewport,
                style(rect.left, rect.top, rect.width(), rect.height()),
                visual,
            )
            .and_then(|node| {
                engine.append_child(parent, node)?;
                Ok(node)
            });
        match result {
            Ok(node) => node,
            Err(e) => {
                self.error = Some(e.into());
                parent
            }
        }
    }

    pub fn layer(&mut self, engine: &mut UiEngine, parent: NodeId, w: f32, h: f32) -> NodeId {
        let node = self.add(
            engine,
            parent,
            Rect::from_wh(w, h),
            VisualSpec {
                hit: HitMode::PassThroughSelf,
                ..Default::default()
            },
        );
        self.layers.entry(parent).or_default().push(node);
        node
    }

    /// Mounts the retained overlay nodes (composite cover, flying poster, and keyboard focus ring).
    pub fn mount_overlays(&mut self, engine: &mut UiEngine, mount: OverlayMount) {
        let OverlayMount {
            parent: overlay_parent,
            composite_parent,
            w,
            h,
            composite,
            has_poster,
        } = mount;
        let root = self.layer(engine, overlay_parent, w, h);
        self.composite_node = composite.map(|draw| {
            let comp_layer = self.layer(engine, composite_parent, w, h);
            self.add(
                engine,
                comp_layer,
                Rect::from_wh(w, h),
                VisualSpec {
                    hit: HitMode::IgnoreSubtree,
                    content: vec![DrawOp::Custom {
                        draw,
                        bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
                    }],
                    ..Default::default()
                },
            )
        });
        self.poster_node = has_poster.then(|| {
            self.add(
                engine,
                root,
                Rect::from_wh(w, h),
                VisualSpec {
                    hit: HitMode::IgnoreSubtree,
                    content: vec![DrawOp::Custom {
                        draw: Box::new(PosterDraw(Rc::clone(&self.poster_draw))),
                        bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
                    }],
                    ..Default::default()
                },
            )
        });

        let focus_rect = self.focus_rect;
        let focus_color = self.focus_color;
        let focus_shape = Reactive::dynamic([focus_rect.into()], move |ctx| {
            let [x, y, rw, rh] = *ctx.read(focus_rect)?;
            if rw <= 0. || rh <= 0. {
                Ok(NodeShape::Rect(Rect::new_empty()))
            } else {
                Ok(NodeShape::RRect(sk::RRect::new_rect_xy(
                    Rect::from_xywh(x - 3., y - 3., rw + 6., rh + 6.),
                    16.,
                    16.,
                )))
            }
        });
        let focus_paint = Reactive::dynamic([focus_color.into()], move |ctx| {
            let rgba = *ctx.read(focus_color)?;
            let mut paint = fill(vec4_to_color(rgba));
            paint.set_stroke(true).set_stroke_width(2.);
            Ok(paint)
        });
        self.add(
            engine,
            root,
            Rect::from_wh(w, h),
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                shape: focus_shape,
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: focus_paint,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        );
    }

    pub fn update_poster(
        &mut self,
        engine: &mut UiEngine,
        poster: Option<PosterOverlay>,
    ) -> Result<()> {
        let poster_changed = match (self.poster_draw.borrow().as_ref(), poster.as_ref()) {
            (None, None) => false,
            (Some(_), None) | (None, Some(_)) => true,
            (Some(old), Some(new)) => {
                old.image.unique_id() != new.image.unique_id()
                    || (old.motion.decor_alpha - new.motion.decor_alpha).abs() > 1e-5
                    || (old.motion.decor_scale - new.motion.decor_scale).abs() > 1e-5
                    || old.live.as_ref().map(|f| f.image.unique_id())
                        != new.live.as_ref().map(|f| f.image.unique_id())
                    || old.motion.rect != new.motion.rect
                    || old.motion.image != new.motion.image
                    || old.motion.clip != new.motion.clip
                    || (old.motion.radius - new.motion.radius).abs() > 1e-4
                    || (old.motion.alpha - new.motion.alpha).abs() > 1e-4
            }
        };
        if poster_changed {
            *self.poster_draw.borrow_mut() = poster;
            if let Some(node) = self.poster_node {
                engine.invalidate_node_visual(node, false)?;
            }
        }
        Ok(())
    }

    pub fn update_overlays(
        &mut self,
        engine: &mut UiEngine,
        poster: Option<PosterOverlay>,
        focus: Option<(Rect, Color)>,
    ) -> Result<()> {
        self.update_poster(engine, poster)?;

        let now = crate::motion::now();
        let reduced = self.reduced;
        match focus {
            Some((r, color)) => {
                let target = [r.left, r.top, r.width(), r.height()];
                let was_hidden =
                    self.focus_alpha.value <= 0.001 && self.focus_alpha.target <= 0.001;
                if was_hidden {
                    self.focus_from = target;
                    self.focus_to = target;
                    self.focus_rect_t.snap(1.);
                    if !reduced {
                        self.focus_alpha.snap(0.12);
                    }
                } else if self.focus_to != target {
                    let t = self.focus_rect_t.value;
                    let cur = std::array::from_fn(|i| {
                        self.focus_from[i] + (self.focus_to[i] - self.focus_from[i]) * t
                    });
                    self.focus_from = cur;
                    self.focus_to = target;
                    if reduced {
                        self.focus_from = target;
                        self.focus_rect_t.snap(1.);
                    } else {
                        self.focus_rect_t.snap(0.);
                        self.focus_rect_t.to(1., false);
                    }
                }
                self.focus_rgb = color;
                self.focus_alpha.to(1., reduced);
            }
            None => {
                self.focus_alpha.to(0., reduced);
            }
        }
        let fa = self.focus_alpha.step(now, MICRO, Curve::Ease, reduced);
        let ft = self.focus_rect_t.step(now, MICRO, Curve::Ease, reduced);
        if fa > 0.001 {
            let rect = std::array::from_fn(|i| {
                self.focus_from[i] + (self.focus_to[i] - self.focus_from[i]) * ft
            });
            engine.set_slot(self.focus_rect, rect)?;
            engine.set_slot(
                self.focus_color,
                color_to_vec4(scale_alpha(self.focus_rgb, fa)),
            )?;
        } else {
            engine.set_slot(self.focus_rect, [0.; 4])?;
            engine.set_slot(self.focus_color, [0.; 4])?;
        }
        Ok(())
    }

    pub fn offsets(&self) -> Offsets {
        HashMap::new()
    }

    pub fn clear_text(&mut self) {
        self.composition = Default::default();
    }

    pub fn clear(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.begin_update(engine, self.view_generation)
    }

    pub(crate) fn begin_update(&mut self, engine: &mut UiEngine, generation: u64) -> Result<()> {
        if generation != self.view_generation {
            self.view_generation = generation;
        }
        let _scope = lim_ui_core::profile::scope("Clear");
        self.search_rect = None;
        self.poster_node = None;
        self.composite_node = None;
        *self.poster_draw.borrow_mut() = None;
        for (_, children) in self.layers.drain() {
            self.router.on_nodes_removed(&children);
            for id in children.into_iter().rev() {
                engine.remove_node(id)?;
            }
        }
        Ok(())
    }

    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        if self.torn_down {
            return Ok(());
        }
        self.torn_down = true;
        self.router.on_viewport_destroyed(self.viewport);
        self.clear(engine)?;
        self.script.unmount(engine)?;
        self.viewer.teardown(engine)?;
        for slot in [
            self.search_shift,
            self.search_icon_shift,
            self.search_text_shift,
            self.search_body_shift,
            self.search_chrome_shift,
        ] {
            engine.destroy_slot(slot)?;
        }
        for slot in [
            self.occluded,
            self.search_bg_alpha,
            self.search_chrome_alpha,
            self.search_body_alpha,
        ] {
            engine.destroy_slot(slot)?;
        }
        for slot in [self.focus_rect, self.focus_color] {
            engine.destroy_slot(slot)?;
        }
        Ok(())
    }

    pub fn ui_motions_active(&self) -> bool {
        self.viewer.active()
            || self.focus_alpha.active()
            || self.focus_rect_t.active()
            || self.script.glass_motion().borrow().has_active_animations()
    }

    pub fn finish_ui_motions(&mut self) -> bool {
        self.focus_alpha.finish();
        self.focus_rect_t.finish();
        false
    }

    pub fn sample_ui_motions(&mut self, engine: &mut UiEngine, reduced: bool) -> Result<()> {
        self.viewer.sample(engine, reduced)?;
        Ok(())
    }

    /// Captures the clean page into an offscreen Skia canvas without floating
    /// chrome or transient overlays, using `abort_frame()` so the host's
    /// `FramePump` / `DamageHistory` committed baseline is never consumed.
    pub fn capture_page_offscreen(
        &mut self,
        engine: &mut UiEngine,
        canvas: &sk::Canvas,
        bg: Color,
    ) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("OffscreenCapture");
        if let Some(e) = self.error.take() {
            return Err(e);
        }

        let nav_shift_slot = self.script.nav_shift_slot();
        let mini_matrix_slot = self.script.mini_matrix_slot();
        let saved_nav = nav_shift_slot
            .map(|slot| engine.get_slot(slot).copied())
            .transpose()?;
        let saved_mini = mini_matrix_slot
            .map(|slot| engine.get_slot(slot).copied())
            .transpose()?;
        let saved_focus_rect = *engine.get_slot(self.focus_rect)?;
        let saved_focus_color = *engine.get_slot(self.focus_color)?;
        let saved_poster = self.poster_draw.borrow_mut().take();

        if let Some(slot) = nav_shift_slot {
            engine.set_slot(slot, hidden_shift())?;
        }
        if let Some(slot) = mini_matrix_slot {
            engine.set_slot(slot, hidden_shift())?;
        }
        engine.set_slot(self.focus_rect, [0.; 4])?;
        engine.set_slot(self.focus_color, [0.; 4])?;

        let result = (|| -> Result<()> {
            let frame = engine.prepare_frame(self.viewport)?;
            let replay = frame.replay_frame(
                canvas,
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(bg.into()),
                },
            );
            frame.abort_frame();
            replay?;
            Ok(())
        })();

        *self.poster_draw.borrow_mut() = saved_poster;
        engine.set_slot(self.focus_color, saved_focus_color)?;
        engine.set_slot(self.focus_rect, saved_focus_rect)?;
        if let (Some(slot), Some(matrix)) = (mini_matrix_slot, saved_mini) {
            engine.set_slot(slot, matrix)?;
        }
        if let (Some(slot), Some(matrix)) = (nav_shift_slot, saved_nav) {
            engine.set_slot(slot, matrix)?;
        }
        result
    }

    pub fn route(
        &mut self,
        engine: &mut UiEngine,
        event: lim_input_router::PointerEvent,
    ) -> Option<lim_input_router::RoutedPointer> {
        let snapshot = match engine.spatial_snapshot(self.viewport) {
            Ok(snapshot) => snapshot,
            Err(e) => {
                self.error = Some(e.into());
                return None;
            }
        };
        match self.router.route_pointer(event, &snapshot) {
            Ok(result) => Some(result),
            Err(e) => {
                self.error = Some(e.into());
                return None;
            }
        }
    }

    pub fn bounds(&self, engine: &mut UiEngine, id: NodeId) -> Option<Rect> {
        let size = engine.layout(id).ok()?.size;
        engine
            .spatial_snapshot(self.viewport)
            .ok()?
            .map_rect(Some(id), None, Rect::from_wh(size.width, size.height))
            .ok()
    }

    pub fn thumbnail_bounds(
        &mut self,
        engine: &mut UiEngine,
        url: &str,
        viewport: Rect,
        point: (f32, f32),
    ) -> Option<Rect> {
        self.script
            .media_images()
            .borrow()
            .thumbnail_bounds(engine, self.viewport, url, viewport, point)
    }

    pub fn visible_media(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
        viewport: Rect,
    ) -> Option<MediaHit> {
        self.visible_media_with_preference(engine, key, viewport, None)
    }

    pub fn visible_media_with_preference(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
        viewport: Rect,
        preferred_node: Option<NodeId>,
    ) -> Option<MediaHit> {
        self.visible_media_with_instance(engine, key, viewport, preferred_node, None)
    }

    pub fn visible_media_with_instance(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
        viewport: Rect,
        preferred_node: Option<NodeId>,
        preferred_instance: Option<&str>,
    ) -> Option<MediaHit> {
        self.script
            .media_images()
            .borrow()
            .visible_media_with_instance_preference(
                engine,
                self.viewport,
                key,
                viewport,
                preferred_node,
                preferred_instance,
            )
    }
}

pub fn media_key(card: &Card) -> &str {
    match &card.action {
        Action::Go(r) | Action::Replace(r) => r.params["videoId"].as_str().unwrap_or(""),
        Action::Play { video_id, .. } => video_id,
        _ => "",
    }
}
