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
use std::{collections::HashMap, time::Instant};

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
    pub anchor: CoverAnchor,
    pub scale: f32,
    pub image: Option<sk::Image>,
    pub card: Card,
    pub instance_key: Option<String>,
    pub asset_key: String,
}

pub struct Scene {
    pub viewport: ViewportId,
    pub reduced: bool,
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
    pub backdrop_capture_hide: Slot<sk::Matrix>,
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
            backdrop_capture_hide: engine.create_slot(sk::Matrix::new_identity()),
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

    /// Mounts the retained overlay nodes (composite cover and keyboard focus ring).
    pub fn mount_overlays(&mut self, engine: &mut UiEngine, mount: OverlayMount) {
        let OverlayMount {
            parent: overlay_parent,
            composite_parent,
            w,
            h,
            composite,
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

    pub fn update_overlays(
        &mut self,
        engine: &mut UiEngine,
        focus: Option<(Rect, Color)>,
    ) -> Result<()> {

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
        self.composite_node = None;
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
            self.backdrop_capture_hide,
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
        let capture_hide_slot = self.script.capture_hide_slot();
        let saved_nav = nav_shift_slot
            .map(|slot| engine.get_slot(slot).copied())
            .transpose()?;
        let saved_mini = mini_matrix_slot
            .map(|slot| engine.get_slot(slot).copied())
            .transpose()?;
        let saved_capture_hide = capture_hide_slot
            .map(|slot| engine.get_slot(slot).copied())
            .transpose()?;
        let saved_focus_rect = *engine.get_slot(self.focus_rect)?;
        let saved_focus_color = *engine.get_slot(self.focus_color)?;

        let _ = self.script.set_capture_clean(engine, true);
        if let Some(slot) = capture_hide_slot {
            engine.set_slot(slot, hidden_shift())?;
        }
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

        engine.set_slot(self.focus_color, saved_focus_color)?;
        engine.set_slot(self.focus_rect, saved_focus_rect)?;
        if let (Some(slot), Some(matrix)) = (mini_matrix_slot, saved_mini) {
            engine.set_slot(slot, matrix)?;
        }
        if let (Some(slot), Some(matrix)) = (nav_shift_slot, saved_nav) {
            engine.set_slot(slot, matrix)?;
        }
        if let (Some(slot), Some(matrix)) = (capture_hide_slot, saved_capture_hide) {
            engine.set_slot(slot, matrix)?;
        }
        let _ = self.script.set_capture_clean(engine, false);
        result
    }

    /// Captures the clean page into an offscreen raster `sk::Image` at device
    /// resolution without floating chrome or transient overlays (zero
    /// `PictureRecorder` allocation). When `hide_backdrop` is true, also hides
    /// nodes gated by `backdrop_capture_hide` so transparent-background content
    /// can be frozen cleanly without baking backdrop layers into the snapshot.
    pub fn capture_page_image_offscreen(
        &mut self,
        engine: &mut UiEngine,
        w: f32,
        h: f32,
        dpr: f32,
        bg: Color,
        hide_backdrop: bool,
    ) -> Result<Option<sk::Image>> {
        let pw = (w * dpr).round() as i32;
        let ph = (h * dpr).round() as i32;
        if pw <= 0 || ph <= 0 {
            return Ok(None);
        }
        let Some(mut surface) = sk::surfaces::raster_n32_premul((pw, ph)) else {
            return Ok(None);
        };
        let page_backdrop_slot = hide_backdrop
            .then(|| self.script.page_backdrop_hide_slot())
            .flatten();
        let saved_backdrop = if hide_backdrop {
            let prev = *engine.get_slot(self.backdrop_capture_hide)?;
            engine.set_slot(self.backdrop_capture_hide, hidden_shift())?;
            Some(prev)
        } else {
            None
        };
        let saved_page_backdrop = if let Some(slot) = page_backdrop_slot {
            let prev = *engine.get_slot(slot)?;
            engine.set_slot(slot, hidden_shift())?;
            Some(prev)
        } else {
            None
        };
        let capture = self.capture_page_offscreen(engine, surface.canvas(), bg);
        if let (Some(slot), Some(prev)) = (page_backdrop_slot, saved_page_backdrop) {
            let _ = engine.set_slot(slot, prev);
        }
        if let Some(prev) = saved_backdrop {
            let _ = engine.set_slot(self.backdrop_capture_hide, prev);
        }
        capture?;
        Ok(Some(surface.image_snapshot()))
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
