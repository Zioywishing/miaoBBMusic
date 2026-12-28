//! Retained LIM nodes, live image bindings, retained scene overlays, and scroll
//! channels shared by all views.
//!
//! `Scene` NEVER owns a `UiEngine`; the single authoritative `UiEngine` is owned
//! exclusively by `lim_host::HostDriver<MiaoBiliHostApp>` and borrowed into `Scene`
//! methods on the UI owner thread.

#![forbid(unsafe_code)]

use crate::{
    icons,
    image_view::{ImageFade, ImageRole, ImageStage},
    images::Images,
    model::{Action, Card},
    script::Script,
};
use anyhow::Result;
use lim_scroll::{ScrollAxes, ScrollConfig, ScrollPhysics, ScrollState};
use lim_ui_core::{
    taffy::{
        self,
        prelude::{Position, auto, length},
    },
    *,
};
use skia_safe::{self as sk, Color, Rect};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

pub type Offsets = HashMap<&'static str, [f32; 2]>;
pub type Slider = Rc<dyn Fn(f32) -> Action>;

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

#[derive(Clone)]
pub struct PosterOverlay {
    pub image: sk::Image,
    pub motion: crate::script::Motion,
}

#[derive(Clone, Default)]
struct PosterDraw(Rc<RefCell<Option<PosterOverlay>>>);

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
            canvas.clip_rrect(
                sk::RRect::new_rect_xy(Rect::from_xywh(x, y, cw, ch), motion.radius, motion.radius),
                sk::ClipOp::Intersect,
                true,
            );
            let poster = Rect::from_xywh(ix, iy, iw, ih);
            if iw < cw || ih < ch {
                // Only fill the bars. The live video must remain visible under
                // the poster during the existing alpha handoff.
                canvas.save();
                canvas.clip_rect(poster, sk::ClipOp::Difference, false);
                canvas.draw_paint(fill(Color::BLACK).set_alpha_f(motion.alpha));
                canvas.restore();
            }
            let mut paint = fill(Color::WHITE);
            paint.set_alpha_f(motion.alpha.clamp(0., 1.));
            canvas.draw_image_rect_with_sampling_options(
                &overlay.image,
                None,
                poster,
                sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
                &paint,
            );
            canvas.restore();
        }
    }
}

pub struct Lane {
    pub node: NodeId,
    pub state: ScrollState,
    pub horizontal: bool,
    /// Every image in this vertical lane is a direct card cover.
    pub card_feed: bool,
    pub slot: Slot<[f32; 2]>,
}

pub struct ImageRef {
    pub node: NodeId,
    pub url: String,
    pub role: ImageRole,
    pub slot: Slot<Option<sk::Image>>,
    pub alpha: Slot<f32>,
    pub fade: ImageFade,
    pub preview: Option<crate::thumbs::Binding>,
    pub w: f32,
    pub h: f32,
    pub stage: ImageStage,
    pub awaiting: bool,
    pub card: Option<Card>,
}

#[derive(Clone)]
pub struct Target {
    pub node: NodeId,
    pub action: Action,
    pub rect: Rect,
    pub slider: Option<Slider>,
}

pub struct Scene {
    pub viewport: ViewportId,
    pub tab_line: crate::tabs::RouteLine,
    pub reduced: bool,
    pub glass_notice: Option<&'static str>,
    pub glass_warned: bool,
    pub watch: crate::watch::Rail,
    pub clock: crate::controls::TransportClock,
    pub occluded: Slot<f32>,
    pub glass: crate::glass::Materials,
    pub bottom_shift: Slot<sk::Matrix>,
    pub search_plate: crate::glass::SearchPlate,
    pub search_shift: Slot<sk::Matrix>,
    pub search_icon_shift: Slot<sk::Matrix>,
    pub search_text_shift: Slot<sk::Matrix>,
    pub search_body_shift: Slot<sk::Matrix>,
    pub search_rect: Option<Rect>,
    pub mini_shift: Slot<sk::Matrix>,
    // Retained overlay slots replacing former post-replay naked Canvas draws.
    focus_rect: Slot<[f32; 4]>,
    focus_color: Slot<[f32; 4]>,
    hover_more_shift: Slot<sk::Matrix>,
    hover_more_color: Slot<[f32; 4]>,
    pull_shift: Slot<sk::Matrix>,
    pull_bg_color: Slot<[f32; 4]>,
    pull_icon_color: Slot<[f32; 4]>,
    poster_draw: Rc<RefCell<Option<PosterOverlay>>>,
    pub(crate) poster_node: Option<NodeId>,
    pub(crate) composite_node: Option<NodeId>,
    pub tile_captions: lim_text::LayoutCache<(bool, Option<usize>, bool, Color, Color)>,
    pub tile_labels: lim_text::LayoutCache<sk::textlayout::TextStyle>,
    pub library_text: lim_text::LayoutCache<crate::library_ui::LibraryStyle>,
    pub settings_text: lim_text::LayoutCache<crate::settings_ui::SettingsStyle>,
    pub router: lim_input_router::TopologyRouter,
    pub field: Option<(NodeId, f32, Color, Color, &'static str)>,
    pub show_field: bool,
    pub script: Script,
    pub root: NodeId,
    pub layers: Vec<NodeId>,
    pub actions: HashMap<NodeId, Action>,
    pub order: Vec<NodeId>,
    // Line / quality triggers, in window coordinates. Avoid forcing a spatial
    // snapshot between building the controls and attaching the popup.
    pub live_anchors: [Option<[f32; 4]>; 2],
    pub sliders: HashMap<NodeId, Slider>,
    pub windows: RefCell<HashMap<&'static str, (f32, f32)>>,
    pub momentum: HashMap<&'static str, ScrollState>,
    pub lanes: HashMap<&'static str, Lane>,
    pub images: Vec<ImageRef>,
    pub cover_slots: Vec<(usize, Slot<sk::Matrix>)>,
    active_cover: Option<(Slot<sk::Matrix>, f32)>,
    previews: crate::thumbs::Cache,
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

pub fn shape(w: f32, h: f32, r: f32) -> Reactive<NodeShape> {
    if r > 0. {
        Reactive::Static(NodeShape::RRect(sk::RRect::new_rect_xy(
            Rect::from_wh(w, h),
            r,
            r,
        )))
    } else {
        Reactive::Static(NodeShape::SelfBox)
    }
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

/// Parameters for mounting the 6 retained overlay nodes inside `UiEngine`.
pub struct OverlayMount {
    pub parent: NodeId,
    pub w: f32,
    pub h: f32,
    pub composite: Option<Box<dyn NativeDraw>>,
    pub has_poster: bool,
    pub rail: Option<sk::Picture>,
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
            Err(_) => {
                engine.create_viewport(viewport, sk::Size::new(1., 1.), 1., taffy::Style::default())?
            }
        };
        engine.set_viewport_round_pixels(viewport, false)?;
        let mut fonts = sk::textlayout::FontCollection::new();
        fonts.set_default_font_manager(sk::FontMgr::new(), None);
        Ok(Self {
            viewport,
            tab_line: crate::tabs::RouteLine::new(engine),
            reduced: false,
            glass_notice: None,
            glass_warned: false,
            watch: crate::watch::Rail::new(engine),
            clock: Default::default(),
            tile_captions: lim_text::LayoutCache::new(96, 512),
            tile_labels: lim_text::LayoutCache::new(144, 160),
            library_text: lim_text::LayoutCache::new(160, 512),
            settings_text: lim_text::LayoutCache::new(192, 512),
            occluded: engine.create_slot(0.),
            glass: Default::default(),
            bottom_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_plate: crate::glass::SearchPlate::new(engine),
            search_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_icon_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_text_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_body_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_rect: None,
            mini_shift: engine.create_slot(sk::Matrix::new_identity()),
            focus_rect: engine.create_slot([0.; 4]),
            focus_color: engine.create_slot([0.; 4]),
            hover_more_shift: engine.create_slot(hidden_shift()),
            hover_more_color: engine.create_slot([0.; 4]),
            pull_shift: engine.create_slot(hidden_shift()),
            pull_bg_color: engine.create_slot([0.; 4]),
            pull_icon_color: engine.create_slot([0.; 4]),
            poster_draw: Rc::new(RefCell::new(None)),
            poster_node: None,
            composite_node: None,
            router: Default::default(),
            field: None,
            show_field: false,
            root,
            script: Script::new_at(clock_origin)?,
            fonts,
            layers: vec![],
            images: vec![],
            cover_slots: vec![],
            active_cover: None,
            order: vec![],
            live_anchors: [None; 2],
            actions: HashMap::new(),
            lanes: HashMap::new(),
            windows: Default::default(),
            momentum: HashMap::new(),
            sliders: HashMap::new(),
            error: None,
            previews: Default::default(),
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
        self.layers.push(node);
        node
    }

    /// Mounts the 6 retained overlay nodes (composite, poster, rail, keyboard
    /// focus ring, hover "more" icon, pull-to-refresh indicator) into `overlay`
    /// so 100% of pixels are rendered via `PreparedFrame::replay_frame`.
    pub fn mount_overlays(&mut self, engine: &mut UiEngine, mount: OverlayMount) {
        let OverlayMount {
            parent: overlay_parent,
            w,
            h,
            composite,
            has_poster,
            rail,
        } = mount;
        let root = self.layer(engine, overlay_parent, w, h);
        self.composite_node = composite.map(|draw| {
            self.add(
                engine,
                root,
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
        if let Some(picture) = rail {
            self.add(
                engine,
                root,
                Rect::from_wh(w, h),
                VisualSpec {
                    hit: HitMode::IgnoreSubtree,
                    transform: Prop::Slot(self.bottom_shift),
                    content: vec![DrawOp::Picture {
                        picture: Reactive::Static(picture),
                        matrix: None,
                        paint: None,
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            );
        }

        // Keyboard focus ring (exact partial-repaint bounds via BoundsPolicy::Auto).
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

        // Desktop hover "more" button icon (16x16 logical box moved by slot).
        let hover_more_color = self.hover_more_color;
        let hover_more_pic = Reactive::dynamic([hover_more_color.into()], move |ctx| {
            let rgba = *ctx.read(hover_more_color)?;
            let mut recorder = sk::PictureRecorder::new();
            let canvas = recorder.begin_recording(Rect::from_wh(16., 16.), false);
            if rgba[3] > 0. {
                icons::draw(canvas, "more", 0., 0., 16., vec4_to_color(rgba));
            }
            recorder
                .finish_recording_as_picture(None)
                .ok_or(ResolveError::InvalidSkiaObject("hover_more"))
        });
        self.add(
            engine,
            root,
            Rect::from_wh(16., 16.),
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                transform: Prop::Slot(self.hover_more_shift),
                content: vec![DrawOp::Picture {
                    picture: hover_more_pic,
                    matrix: None,
                    paint: None,
                    bounds: BoundsPolicy::Envelope(Rect::from_wh(16., 16.)),
                }],
                ..Default::default()
            },
        );

        // Pull-to-refresh circular indicator (40x40 logical box moved by slot).
        let pull_bg = self.pull_bg_color;
        let pull_icon = self.pull_icon_color;
        let pull_pic = Reactive::dynamic([pull_bg.into(), pull_icon.into()], move |ctx| {
            let bg = *ctx.read(pull_bg)?;
            let icon = *ctx.read(pull_icon)?;
            let mut recorder = sk::PictureRecorder::new();
            let canvas = recorder.begin_recording(Rect::from_wh(40., 40.), false);
            if bg[3] > 0. {
                canvas.draw_circle((20., 20.), 18., &fill(vec4_to_color(bg)));
                icons::draw(canvas, "refresh", 11., 11., 18., vec4_to_color(icon));
            }
            recorder
                .finish_recording_as_picture(None)
                .ok_or(ResolveError::InvalidSkiaObject("pull_indicator"))
        });
        self.add(
            engine,
            root,
            Rect::from_wh(40., 40.),
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                transform: Prop::Slot(self.pull_shift),
                content: vec![DrawOp::Picture {
                    picture: pull_pic,
                    matrix: None,
                    paint: None,
                    bounds: BoundsPolicy::Envelope(Rect::from_wh(40., 40.)),
                }],
                ..Default::default()
            },
        );
    }

    pub fn update_overlays(
        &mut self,
        engine: &mut UiEngine,
        poster: Option<PosterOverlay>,
        focus: Option<(Rect, Color)>,
        hover_more: Option<(f32, f32, Color)>,
        pull: Option<(f32, f32, Color, Color)>,
    ) -> Result<()> {
        let poster_changed = match (self.poster_draw.borrow().as_ref(), poster.as_ref()) {
            (None, None) => false,
            (Some(_), None) | (None, Some(_)) => true,
            (Some(old), Some(new)) => {
                old.image.unique_id() != new.image.unique_id()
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
        match focus {
            Some((r, color)) => {
                engine.set_slot(self.focus_rect, [r.left, r.top, r.width(), r.height()])?;
                engine.set_slot(self.focus_color, color_to_vec4(color))?;
            }
            None => {
                engine.set_slot(self.focus_rect, [0.; 4])?;
                engine.set_slot(self.focus_color, [0.; 4])?;
            }
        }
        match hover_more {
            Some((cx, cy, color)) => {
                engine.set_slot(
                    self.hover_more_shift,
                    sk::Matrix::translate((cx - 8., cy - 8.)),
                )?;
                engine.set_slot(self.hover_more_color, color_to_vec4(color))?;
            }
            None => {
                engine.set_slot(self.hover_more_shift, hidden_shift())?;
                engine.set_slot(self.hover_more_color, [0.; 4])?;
            }
        }
        match pull {
            Some((cx, cy, bg, icon)) => {
                engine.set_slot(self.pull_shift, sk::Matrix::translate((cx - 20., cy - 20.)))?;
                engine.set_slot(self.pull_bg_color, color_to_vec4(bg))?;
                engine.set_slot(self.pull_icon_color, color_to_vec4(icon))?;
            }
            None => {
                engine.set_slot(self.pull_shift, hidden_shift())?;
                engine.set_slot(self.pull_bg_color, [0.; 4])?;
                engine.set_slot(self.pull_icon_color, [0.; 4])?;
            }
        }
        Ok(())
    }

    pub fn offsets(&self) -> Offsets {
        let mut out = self
            .lanes
            .iter()
            .map(|(&k, l)| (k, l.state.offset()))
            .collect();
        self.watch.save(&mut out);
        out
    }

    pub fn clear_text(&self) {
        self.tile_labels.clear();
        self.tile_captions.clear();
        self.library_text.clear();
        self.settings_text.clear();
    }

    pub fn clear(&mut self, engine: &mut UiEngine) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("Clear");
        self.clock.clear();
        self.tab_line.remount();
        self.watch.clear();
        self.glass.reset();
        self.search_rect = None;
        self.poster_node = None;
        self.composite_node = None;
        *self.poster_draw.borrow_mut() = None;
        self.router.on_nodes_removed(&self.layers);
        self.field = None;
        for id in self.layers.drain(..) {
            engine.remove_node(id)?;
        }
        self.active_cover = None;
        for (_, slot) in self.cover_slots.drain(..) {
            engine.destroy_slot(slot)?;
        }
        for i in self.images.drain(..) {
            engine.destroy_slot(i.slot)?;
            engine.destroy_slot(i.alpha)?;
            if let Some(preview) = i.preview {
                preview.destroy(engine)?;
            }
        }
        for (_, l) in self.lanes.drain() {
            engine.destroy_slot(l.slot)?;
        }
        self.windows.get_mut().clear();
        self.actions.clear();
        self.order.clear();
        self.live_anchors.fill(None);
        self.sliders.clear();
        Ok(())
    }

    /// Cleanly destroys all retained nodes, persistent slots, and the Signals
    /// script tree against the borrowed `UiEngine` during view teardown.
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        if self.torn_down {
            return Ok(());
        }
        self.torn_down = true;
        self.router.on_viewport_destroyed(self.viewport);
        self.clear(engine)?;
        self.script.unmount(engine)?;
        self.glass.teardown(engine)?;
        self.search_plate.teardown(engine)?;
        self.tab_line.teardown(engine)?;
        self.watch.teardown(engine)?;
        for slot in [
            self.bottom_shift,
            self.search_shift,
            self.search_icon_shift,
            self.search_text_shift,
            self.search_body_shift,
            self.mini_shift,
            self.hover_more_shift,
            self.pull_shift,
        ] {
            engine.destroy_slot(slot)?;
        }
        engine.destroy_slot(self.occluded)?;
        for slot in [
            self.focus_rect,
            self.focus_color,
            self.hover_more_color,
            self.pull_bg_color,
            self.pull_icon_color,
        ] {
            engine.destroy_slot(slot)?;
        }
        Ok(())
    }

    // Only the cover scales. The original target and the route anchor stay fixed.
    pub fn feedback(
        &mut self,
        engine: &mut UiEngine,
        action: Option<&Action>,
        scale: f32,
    ) -> Result<()> {
        let selected = action.and_then(|action| {
            self.cover_slots.iter().find_map(|&(i, slot)| {
                let v = &self.images[i];
                (v.card.as_ref().is_some_and(|c| &c.action == action)).then_some((slot, v.w, v.h))
            })
        });
        if let Some((old, s)) = self.active_cover.take() {
            if selected.is_some_and(|(slot, _, _)| slot == old) && s == scale {
                self.active_cover = Some((old, s));
                return Ok(());
            }
            engine.set_slot(old, sk::Matrix::new_identity())?;
        }
        if let Some((slot, w, h)) = selected {
            let mut m = sk::Matrix::new_identity();
            m.set_scale_translate(
                (scale, scale),
                ((1. - scale) * w * 0.5, (1. - scale) * h * 0.5),
            );
            engine.set_slot(slot, m)?;
            self.active_cover = Some((slot, scale));
        }
        Ok(())
    }

    /// Updates 1:1 physical-aligned CPU cover previews right before `FramePump`
    /// runs `prepare_frame`. Never allocates a `PreparedFrame` or peeks a Canvas.
    pub fn update_previews(
        &mut self,
        engine: &mut UiEngine,
        logical_size: [f32; 2],
        dpr: f32,
        raster_format: Option<sk::ColorType>,
    ) -> Result<()> {
        self.previews.update(
            engine,
            crate::thumbs::PreviewViewport {
                viewport: self.viewport,
                logical_size,
                dpr,
                raster_format,
                animating_shell: self.script.animating(),
            },
            &mut self.images,
            self.lanes.get("page"),
        )
    }

    /// Captures the clean page into an offscreen Skia canvas without floating
    /// chrome, feedback scale, or transient overlays.
    ///
    /// Strictly follows the 3-phase `abort_frame()` protocol so the host's
    /// `FramePump` / `DamageHistory` committed baseline is NEVER consumed!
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
        self.previews
            .clear_active(engine, &mut self.images, self.lanes.get("page"))?;

        let saved_bottom = *engine.get_slot(self.bottom_shift)?;
        let saved_mini = *engine.get_slot(self.mini_shift)?;
        let saved_focus_rect = *engine.get_slot(self.focus_rect)?;
        let saved_focus_color = *engine.get_slot(self.focus_color)?;
        let saved_hover_shift = *engine.get_slot(self.hover_more_shift)?;
        let saved_pull_shift = *engine.get_slot(self.pull_shift)?;
        let saved_poster = self.poster_draw.borrow_mut().take();
        let saved_cover = if let Some((slot, scale)) = self.active_cover {
            Some((slot, scale, *engine.get_slot(slot)?))
        } else {
            None
        };

        engine.set_slot(self.bottom_shift, hidden_shift())?;
        engine.set_slot(self.mini_shift, hidden_shift())?;
        engine.set_slot(self.focus_rect, [0.; 4])?;
        engine.set_slot(self.focus_color, [0.; 4])?;
        engine.set_slot(self.hover_more_shift, hidden_shift())?;
        engine.set_slot(self.pull_shift, hidden_shift())?;
        if saved_cover.is_some() {
            self.feedback(engine, None, 1.)?;
        }

        let result = (|| -> Result<()> {
            let frame = engine.prepare_frame(self.viewport)?;
            let replay = frame.replay_frame(
                canvas,
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(bg.into()),
                },
            );
            // CRITICAL: abort_frame() preserves committed_world_output and
            // pending_dirty_nodes for the primary FramePump surface!
            frame.abort_frame();
            replay?;
            Ok(())
        })();

        if let Some((slot, scale, matrix)) = saved_cover {
            engine.set_slot(slot, matrix)?;
            self.active_cover = Some((slot, scale));
        }
        *self.poster_draw.borrow_mut() = saved_poster;
        engine.set_slot(self.pull_shift, saved_pull_shift)?;
        engine.set_slot(self.hover_more_shift, saved_hover_shift)?;
        engine.set_slot(self.focus_color, saved_focus_color)?;
        engine.set_slot(self.focus_rect, saved_focus_rect)?;
        engine.set_slot(self.mini_shift, saved_mini)?;
        engine.set_slot(self.bottom_shift, saved_bottom)?;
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
                None
            }
        }
    }

    pub fn hit(&mut self, engine: &mut UiEngine, x: f32, y: f32) -> Option<Target> {
        let point = sk::Point::new(x, y);
        let hits = engine.spatial_snapshot(self.viewport).ok()?.hit_test(point);
        let id = hits
            .iter()
            .find(|hit| self.actions.contains_key(&hit.node))?
            .node;
        self.target(engine, id)
    }

    pub fn bounds(&mut self, engine: &mut UiEngine, id: NodeId) -> Option<Rect> {
        let size = engine.layout(id).ok()?.size;
        engine
            .spatial_snapshot(self.viewport)
            .ok()?
            .map_rect(Some(id), None, Rect::from_wh(size.width, size.height))
            .ok()
    }

    pub fn target(&mut self, engine: &mut UiEngine, id: NodeId) -> Option<Target> {
        Some(Target {
            node: id,
            action: self.actions.get(&id)?.clone(),
            rect: self.bounds(engine, id)?,
            slider: self.sliders.get(&id).cloned(),
        })
    }

    pub fn scroll(
        &mut self,
        engine: &mut UiEngine,
        id: &str,
        f: impl FnOnce(&mut ScrollState) -> Result<()>,
    ) -> bool {
        let Some(l) = self.lanes.get_mut(id) else {
            return false;
        };
        match f(&mut l.state).and_then(|_| Ok(l.state.sync_slot(engine, l.slot)?)) {
            Ok(changed) => changed,
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    pub fn animate(&mut self, engine: &mut UiEngine, dt: f32) -> bool {
        let mut dirty = false;
        for l in self.lanes.values_mut() {
            if l.state.is_animating() {
                if let Err(e) = l
                    .state
                    .step(dt)
                    .and_then(|_| l.state.sync_slot(engine, l.slot))
                {
                    self.error = Some(e.into())
                }
                dirty = true;
            }
        }
        dirty
    }

    pub fn images_animating(&self) -> bool {
        self.images.iter().any(|i| i.fade.active())
    }

    pub fn animate_images(&mut self, engine: &mut UiEngine, now: Instant) -> bool {
        let mut dirty = false;
        let reduced = self.reduced;
        for image in &mut self.images {
            if image.fade.active() {
                match image.fade.tick(engine, image.alpha, now, reduced) {
                    Ok(changed) => dirty |= changed,
                    Err(e) => self.error = Some(e),
                }
            }
        }
        dirty
    }

    /// Use one spatial snapshot for all culling, then update the prebound
    /// image slots progressively. Each change invalidates only that slot's dependants.
    pub fn visible_images(
        &mut self,
        engine: &mut UiEngine,
        images: &mut Images,
        w: f32,
        h: f32,
        dpr: f32,
    ) -> Result<bool> {
        let _scope = lim_ui_core::profile::scope("Images");
        if self.images.iter().all(|i| i.stage.is_full()) {
            return Ok(false);
        }
        let viewport = Rect::from_wh(w, h);
        let preload = Rect::from_xywh(0., -h * 0.6, w, h * 2.2);
        let snapshot = engine.spatial_snapshot(self.viewport)?;
        let mut onscreen = Vec::new();
        let mut next = Vec::new();
        for (idx, i) in self.images.iter().enumerate() {
            if i.stage.is_full() || i.url.is_empty() {
                continue;
            }
            let Ok(rect) = snapshot.map_rect(Some(i.node), None, Rect::from_wh(i.w, i.h)) else {
                continue;
            };
            // Give onscreen images the available fetches before offscreen
            // rows. Map each node once, retaining the same preload distance.
            if viewport.intersects(rect) {
                onscreen.push(idx);
            } else if preload.intersects(rect) {
                next.push(idx);
            }
        }
        let mut ready = Vec::new();
        let mut awaiting_indices = Vec::new();
        for idx in onscreen.into_iter().chain(next) {
            let i = &self.images[idx];
            let tier = i.role.target_tier(i.w, i.h, dpr);
            if let Some(resolved) = images.request_progressive(&i.url, i.role, tier, i.stage) {
                ready.push((idx, resolved));
            } else if !i.stage.has_visual() {
                awaiting_indices.push(idx);
            }
        }
        for idx in awaiting_indices {
            self.images[idx].awaiting = true;
        }
        let changed = !ready.is_empty();
        let reduced = self.reduced;
        for (idx, resolved) in ready {
            let i = &mut self.images[idx];
            let from_empty = !i.stage.has_visual();
            // Synchronous cache/remount hits on first visibility pass reveal at alpha=1.0
            // with zero flash; images arriving after an async wait fade in over 160 ms.
            let cached = !i.awaiting;
            engine.set_slot(i.slot, Some(resolved.image))?;
            i.stage = resolved.stage;
            i.fade.reveal(
                engine,
                i.alpha,
                from_empty,
                cached,
                i.role.policy().fade_in,
                reduced,
            )?;
            if i.stage.is_full() {
                i.awaiting = false;
            }
        }
        Ok(changed)
    }

    pub fn needs_window(&self) -> bool {
        self.windows.borrow().iter().any(|(id, (top, height))| {
            self.lanes
                .get(id)
                .is_some_and(|l| (top - l.state.offset()[1]).abs() >= height * 0.5)
        })
    }

    #[cfg(test)]
    pub fn media(&mut self, engine: &mut UiEngine, key: &str) -> Option<(Rect, Option<sk::Image>, Card)> {
        self.visible_media(engine, key, Rect::from_wh(100000., 100000.))
    }

    pub fn visible_media(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
        viewport: Rect,
    ) -> Option<(Rect, Option<sk::Image>, Card)> {
        // A related item and the hero (or two feed pages) can share a BV.
        // Never animate to an off-screen duplicate merely because it came first.
        for index in 0..self.images.len() {
            if self.images[index]
                .card
                .as_ref()
                .is_none_or(|c| media_key(c) != key)
            {
                continue;
            }
            if let Some(found) = self.media_at(engine, index)
                && viewport.intersects(found.0)
            {
                return Some(found);
            }
        }
        None
    }

    fn media_at(
        &mut self,
        engine: &mut UiEngine,
        index: usize,
    ) -> Option<(Rect, Option<sk::Image>, Card)> {
        let image = &self.images[index];
        let node = image.node;
        let card = image.card.clone()?;
        let source = image
            .preview
            .as_ref()
            .and_then(|p| p.original())
            .cloned()
            .or_else(|| engine.get_slot(image.slot).ok()?.clone());

        // Query shared endpoints at exactly the same offset as freeze_page.
        // Restore the presented slot even when the node has no usable bounds.
        if image.preview.is_some()
            && let Some(lane) = self.lanes.get("page").filter(|lane| lane.card_feed)
        {
            let slot = lane.slot;
            let shown = *engine.get_slot(slot).ok()?;
            if engine.set_slot(slot, lane.state.offset()).ok()? {
                let bounds = self.bounds(engine, node);
                engine.set_slot(slot, shown).ok()?;
                return Some((bounds?, source, card));
            }
        }
        Some((self.bounds(engine, node)?, source, card))
    }
}

pub fn media_key(card: &Card) -> &str {
    match &card.action {
        Action::Go(r) | Action::Replace(r) => r.params["videoId"].as_str().unwrap_or(""),
        Action::Play { video_id, .. } => video_id,
        _ => "",
    }
}

pub fn new_scroll(horizontal: bool) -> ScrollState {
    ScrollState::new(ScrollConfig {
        axes: if horizontal {
            ScrollAxes::Horizontal
        } else {
            ScrollAxes::Vertical
        },
        physics: ScrollPhysics::Inertia {
            deceleration: 5.0,
            min_velocity: 10.,
        },
        ..Default::default()
    })
    .expect("static LIM scroll configuration")
}
