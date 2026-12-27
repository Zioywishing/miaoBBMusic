//! Retained LIM nodes, live image bindings and scroll channels shared by all views.
use crate::{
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
use std::{collections::HashMap, rc::Rc};

pub const VP: ViewportId = ViewportId(1);
pub type Offsets = HashMap<&'static str, [f32; 2]>;
pub type Slider = Rc<dyn Fn(f32) -> Action>;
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
    pub qr: bool,
    pub slot: Slot<Option<sk::Image>>,
    pub preview: Option<crate::thumbs::Binding>,
    pub w: f32,
    pub h: f32,
    pub bound: bool,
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
    pub tile_captions: lim_text::LayoutCache<(bool, Option<usize>, bool, Color, Color)>,
    pub tile_labels: lim_text::LayoutCache<sk::textlayout::TextStyle>,
    pub library_text: lim_text::LayoutCache<crate::library_ui::LibraryStyle>,
    pub settings_text: lim_text::LayoutCache<crate::settings_ui::SettingsStyle>,
    pub router: lim_input_router::TopologyRouter,
    #[cfg(target_os = "android")]
    pub field: Option<(NodeId, f32, Color, Color, &'static str)>,
    #[cfg(target_os = "android")]
    pub show_field: bool,
    pub engine: UiEngine,
    pub script: Script,
    pub root: NodeId,
    pub layers: Vec<NodeId>,
    pub actions: HashMap<NodeId, Action>,
    pub order: Vec<NodeId>,
    // Line / quality triggers, in window coordinates. Avoid forcing a spatial
    // snapshot between building the controls and attaching the popup.
    pub live_anchors: [Option<[f32; 4]>; 2],
    pub sliders: HashMap<NodeId, Slider>,
    pub windows: std::cell::RefCell<HashMap<&'static str, (f32, f32)>>,
    pub momentum: HashMap<&'static str, ScrollState>,
    pub lanes: HashMap<&'static str, Lane>,
    pub images: Vec<ImageRef>,
    pub cover_slots: Vec<(usize, Slot<sk::Matrix>)>,
    active_cover: Option<(Slot<sk::Matrix>, f32)>,
    previews: crate::thumbs::Cache,
    pub fonts: sk::textlayout::FontCollection,
    pub error: Option<anyhow::Error>,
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
impl Scene {
    pub fn new() -> Result<Self> {
        let mut engine = UiEngine::new();
        let root =
            engine.create_viewport(VP, sk::Size::new(1., 1.), 1., taffy::Style::default())?;
        engine.set_viewport_round_pixels(VP, false)?;
        let mut fonts = sk::textlayout::FontCollection::new();
        fonts.set_default_font_manager(sk::FontMgr::new(), None);
        Ok(Self {
            tab_line: crate::tabs::RouteLine::new(&mut engine),
            reduced: false,
            glass_notice: None,
            glass_warned: false,
            watch: crate::watch::Rail::new(&mut engine),
            clock: Default::default(),
            tile_captions: lim_text::LayoutCache::new(96, 512),
            tile_labels: lim_text::LayoutCache::new(144, 160),
            library_text: lim_text::LayoutCache::new(160, 512),
            settings_text: lim_text::LayoutCache::new(192, 512),
            occluded: engine.create_slot(0.),
            glass: Default::default(),
            bottom_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_plate: crate::glass::SearchPlate::new(&mut engine),
            search_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_icon_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_text_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_body_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_rect: None,
            mini_shift: engine.create_slot(sk::Matrix::new_identity()),
            router: Default::default(),
            #[cfg(target_os = "android")]
            field: None,
            #[cfg(target_os = "android")]
            show_field: false,
            engine,
            root,
            script: Script::new()?,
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
        })
    }
    pub fn add(&mut self, parent: NodeId, rect: Rect, visual: VisualSpec) -> NodeId {
        if self.error.is_some() {
            return parent;
        }
        let result = self
            .engine
            .create_node(
                VP,
                style(rect.left, rect.top, rect.width(), rect.height()),
                visual,
            )
            .and_then(|node| {
                self.engine.append_child(parent, node)?;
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
    pub fn layer(&mut self, parent: NodeId, w: f32, h: f32) -> NodeId {
        let node = self.add(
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
    pub fn clear(&mut self) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("Clear");
        self.clock.clear();
        self.tab_line.remount();
        self.watch.clear();
        self.glass.reset();
        self.search_rect = None;
        self.router.on_nodes_removed(&self.layers);
        #[cfg(target_os = "android")]
        {
            self.field = None;
        }
        for id in self.layers.drain(..) {
            self.engine.remove_node(id)?;
        }
        self.active_cover = None;
        for (_, slot) in self.cover_slots.drain(..) {
            self.engine.destroy_slot(slot)?;
        }
        for i in self.images.drain(..) {
            self.engine.destroy_slot(i.slot)?;
            if let Some(preview) = i.preview {
                preview.destroy(&mut self.engine)?;
            }
        }
        for (_, l) in self.lanes.drain() {
            self.engine.destroy_slot(l.slot)?;
        }
        self.windows.get_mut().clear();
        self.actions.clear();
        self.order.clear();
        self.live_anchors.fill(None);
        self.sliders.clear();
        Ok(())
    }
    // Only the cover scales. The original target and the route anchor stay fixed.
    pub fn feedback(&mut self, action: Option<&Action>, scale: f32) -> Result<()> {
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
            self.engine.set_slot(old, sk::Matrix::new_identity())?;
        }
        if let Some((slot, w, h)) = selected {
            let mut m = sk::Matrix::new_identity();
            m.set_scale_translate(
                (scale, scale),
                ((1. - scale) * w * 0.5, (1. - scale) * h * 0.5),
            );
            self.engine.set_slot(slot, m)?;
            self.active_cover = Some((slot, scale));
        }
        Ok(())
    }
    /// Floating controls must not be baked into either endpoint of a cover flight.
    pub fn render_page(&mut self, canvas: &sk::Canvas, bg: Color) -> Result<()> {
        let saved = *self.engine.get_slot(self.bottom_shift)?;
        let mini = *self.engine.get_slot(self.mini_shift)?;
        let hidden = sk::Matrix::translate((-32768., 0.));
        self.engine.set_slot(self.bottom_shift, hidden)?;
        self.engine.set_slot(self.mini_shift, hidden)?;
        self.feedback(None, 1.)?;
        let result = self.render(canvas, bg);
        self.engine.set_slot(self.bottom_shift, saved)?;
        self.engine.set_slot(self.mini_shift, mini)?;
        result
    }
    pub fn render(&mut self, canvas: &sk::Canvas, bg: Color) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("Scene");
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        // PictureRecorder captures and GPU surfaces always get full sources.
        self.previews.update(
            &mut self.engine,
            &mut self.images,
            self.lanes.get("page"),
            canvas,
            self.script.animating(),
        )?;
        let frame = self.engine.prepare_frame(VP)?;
        frame.replay_frame(
            canvas,
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(bg.into()),
            },
        )?;
        frame.commit_frame();
        Ok(())
    }
    pub fn route(
        &mut self,
        event: lim_input_router::PointerEvent,
    ) -> Option<lim_input_router::RoutedPointer> {
        let snapshot = match self.engine.spatial_snapshot(VP) {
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
    pub fn hit(&mut self, x: f32, y: f32) -> Option<Target> {
        let point = sk::Point::new(x, y);
        let hits = self.engine.spatial_snapshot(VP).ok()?.hit_test(point);
        let id = hits
            .iter()
            .find(|hit| self.actions.contains_key(&hit.node))?
            .node;
        self.target(id)
    }
    pub fn bounds(&mut self, id: NodeId) -> Option<Rect> {
        let size = self.engine.layout(id).ok()?.size;
        self.engine
            .spatial_snapshot(VP)
            .ok()?
            .map_rect(Some(id), None, Rect::from_wh(size.width, size.height))
            .ok()
    }
    pub fn target(&mut self, id: NodeId) -> Option<Target> {
        Some(Target {
            node: id,
            action: self.actions.get(&id)?.clone(),
            rect: self.bounds(id)?,
            slider: self.sliders.get(&id).cloned(),
        })
    }
    pub fn scroll(&mut self, id: &str, f: impl FnOnce(&mut ScrollState) -> Result<()>) -> bool {
        let Some(l) = self.lanes.get_mut(id) else {
            return false;
        };
        match f(&mut l.state).and_then(|_| Ok(l.state.sync_slot(&mut self.engine, l.slot)?)) {
            Ok(changed) => changed,
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }
    pub fn animate(&mut self, dt: f32) -> bool {
        let mut dirty = false;
        for l in self.lanes.values_mut() {
            if l.state.is_animating() {
                if let Err(e) = l
                    .state
                    .step(dt)
                    .and_then(|_| l.state.sync_slot(&mut self.engine, l.slot))
                {
                    self.error = Some(e.into())
                }
                dirty = true;
            }
        }
        dirty
    }
    /// Use one spatial snapshot for all culling, then update the prebound
    /// image slots. Each change invalidates only that slot's dependants.
    pub fn visible_images(&mut self, images: &mut Images, w: f32, h: f32) -> Result<bool> {
        let _scope = lim_ui_core::profile::scope("Images");
        if self.images.iter().all(|i| i.bound) {
            return Ok(false);
        }
        let viewport = Rect::from_wh(w, h);
        let preload = Rect::from_xywh(0., -h * 0.6, w, h * 2.2);
        let snapshot = self.engine.spatial_snapshot(VP)?;
        let mut ready = Vec::new();
        let mut next = Vec::new();
        for (idx, i) in self.images.iter().enumerate() {
            if i.bound || i.url.is_empty() {
                continue;
            }
            let Ok(rect) = snapshot.map_rect(Some(i.node), None, Rect::from_wh(i.w, i.h)) else {
                continue;
            };
            // Give onscreen covers the available fetches before offscreen
            // rows. Map each node once, retaining the same preload distance.
            if viewport.intersects(rect) {
                if let Some(img) = images.request(&i.url, i.qr) {
                    ready.push((idx, img));
                }
            } else if preload.intersects(rect) {
                next.push(idx);
            }
        }
        for idx in next {
            let i = &self.images[idx];
            if let Some(img) = images.request(&i.url, i.qr) {
                ready.push((idx, img));
            }
        }
        let changed = !ready.is_empty();
        for (idx, img) in ready {
            let i = &mut self.images[idx];
            self.engine.set_slot(i.slot, Some(img))?;
            i.bound = true;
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
    pub fn media(&mut self, key: &str) -> Option<(Rect, Option<sk::Image>, Card)> {
        self.visible_media(key, Rect::from_wh(100000., 100000.))
    }
    pub fn visible_media(
        &mut self,
        key: &str,
        viewport: Rect,
    ) -> Option<(Rect, Option<sk::Image>, Card)> {
        // A related item and the hero (or two feed pages) can share a BV.
        // Never animate to an off-screen duplicate merely because it came first.
        for index in 0..self.images.len() {
            if !self.images[index]
                .card
                .as_ref()
                .is_some_and(|c| media_key(c) == key)
            {
                continue;
            }
            if let Some(found) = self.media_at(index)
                && viewport.intersects(found.0)
            {
                return Some(found);
            }
        }
        None
    }
    fn media_at(&mut self, index: usize) -> Option<(Rect, Option<sk::Image>, Card)> {
        let image = &self.images[index];
        let node = image.node;
        let card = image.card.clone()?;
        let source = image
            .preview
            .as_ref()
            .and_then(|p| p.original())
            .cloned()
            .or_else(|| self.engine.get_slot(image.slot).ok()?.clone());

        // Query shared endpoints at exactly the same offset as freeze_page.
        // Restore the presented slot even when the node has no usable bounds.
        if image.preview.is_some()
            && let Some(lane) = self.lanes.get("page").filter(|lane| lane.card_feed)
        {
            let slot = lane.slot;
            let shown = *self.engine.get_slot(slot).ok()?;
            if self.engine.set_slot(slot, lane.state.offset()).ok()? {
                let bounds = self.bounds(node);
                self.engine.set_slot(slot, shown).ok()?;
                return Some((bounds?, source, card));
            }
        }
        Some((self.bounds(node)?, source, card))
    }
}
impl Drop for Scene {
    fn drop(&mut self) {
        self.router.on_viewport_destroyed(VP);
        if let Err(err) = self
            .clear()
            .and_then(|_| self.script.unmount(&mut self.engine))
        {
            eprintln!("LIM teardown: {err}")
        }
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
