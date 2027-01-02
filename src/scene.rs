//! Retained LIM scene bridge for the mounted pure-TS Signals application.
//!
//! `Scene` NEVER owns a `UiEngine`; the single authoritative `UiEngine` is owned
//! exclusively by `lim_host::HostDriver<MiaoBiliHostApp>` and borrowed into `Scene`
//! methods on the UI owner thread.

#![forbid(unsafe_code)]

use crate::{
    model::{Action, Card},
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
}

pub struct MediaHit {
    pub visibility: Option<Slot<f32>>,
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
    pub occluded: Slot<f32>,
    pub hidden_target: Option<(Slot<f32>, f32)>,
    pub backdrop_capture_hide: Slot<sk::Matrix>,
    pub search_rect: Option<Rect>,

    pub(crate) preferences: crate::bindings::view::Presentation,
    pub(crate) composition: crate::bindings::view::Projection<crate::bindings::view::Mounted>,

    pub(crate) composite_node: Option<NodeId>,
    pub router: lim_input_router::TopologyRouter,
    pub script: Script,
    pub root: NodeId,
    pub layers: HashMap<NodeId, Vec<NodeId>>,
    pub view_generation: u64,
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
        let script = Script::new_at(clock_origin)?;
        let preferences = script
            .program()
            .session(&serde_json::json!({"op":"display"}))?;
        Ok(Self {
            viewport,
            reduced: false,
            occluded: engine.create_slot(0.),
            hidden_target: None,
            backdrop_capture_hide: engine.create_slot(sk::Matrix::new_identity()),
            search_rect: None,

            preferences,
            composition: Default::default(),

            composite_node: None,
            router: Default::default(),
            root,
            script,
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
        let _ = overlay_parent;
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
        engine.destroy_slot(self.backdrop_capture_hide)?;
        engine.destroy_slot(self.occluded)?;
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
        let info = sk::ImageInfo::new(
            (pw, ph),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let Some(mut surface) = sk::surfaces::raster(&info, None, None) else {
            return Ok(None);
        };
        // Snapshot the body alone. In particular the complete header shadow
        // must be absent even outside the field's rounded clip.
        let exclusions = [
            self.script.search_header_hide_slot(),
            hide_backdrop.then_some(self.backdrop_capture_hide),
            self.script
                .page_backdrop_hide_slot()
                .filter(|_| hide_backdrop),
        ];
        let mut saved = Vec::with_capacity(exclusions.len());
        for slot in exclusions.into_iter().flatten() {
            saved.push((slot, *engine.get_slot(slot)?));
        }
        // The snapshot is the canonical body. Its live projection applies the
        // current opacity and translation exactly once, including on reversal.
        let body = self
            .script
            .presentation
            .map(|s| -> Result<_> {
                Ok((
                    s,
                    *engine.get_slot(s.search_body_shift)?,
                    *engine.get_slot(s.search_body_alpha)?,
                ))
            })
            .transpose()?;
        let capture = (|| -> Result<()> {
            if let Some((s, _, _)) = body {
                engine.set_slot(s.search_body_shift, sk::Matrix::new_identity())?;
                engine.set_slot(s.search_body_alpha, 1.)?;
            }
            for &(slot, _) in &saved {
                engine.set_slot(slot, hidden_shift())?;
            }
            self.capture_page_offscreen(engine, surface.canvas(), bg)
        })();
        if let Some((s, matrix, alpha)) = body {
            engine.set_slot(s.search_body_shift, matrix)?;
            engine.set_slot(s.search_body_alpha, alpha)?;
        }
        for (slot, previous) in saved {
            engine.set_slot(slot, previous)?;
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
