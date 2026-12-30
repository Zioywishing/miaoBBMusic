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
    motion::{Curve, MICRO, ScalarMotion},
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

mod cover_decor;
pub use cover_decor::{CoverBadge, CoverDecor, border};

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
    pub decor: Option<Rc<CoverDecor>>,
    pub live: Option<sk::Picture>,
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
            canvas.save();
            canvas.clip_rrect(
                sk::RRect::new_rect_xy(Rect::from_xywh(x, y, cw, ch), motion.radius, motion.radius),
                sk::ClipOp::Intersect,
                true,
            );
            // A "ready" notification can precede texture import. Keep the
            // poster opaque until a video picture is actually available.
            let alpha = if let Some(live) = &overlay.live {
                canvas.draw_picture(live, Some(&sk::Matrix::translate((x, y))), None);
                motion.alpha.clamp(0., 1.)
            } else {
                1.
            };
            let poster = Rect::from_xywh(ix, iy, iw, ih);
            if iw < cw || ih < ch {
                // Only fill the bars. The live video must remain visible under
                // the poster during the existing alpha handoff.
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
                // Apply press feedback only, never the poster's expansion.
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

pub struct Lane {
    pub node: NodeId,
    pub state: ScrollState,
    pub horizontal: bool,
    /// Every image in this vertical lane is a direct card cover.
    pub card_feed: bool,
    /// Image range and vertical preload margin for a grid or icon strip.
    pub image_window: Option<(std::ops::Range<usize>, f32)>,
    pub slot: Slot<[f32; 2]>,
    pub borrowed_slot: bool,
}

/// Static silhouette shared by the page mask and the GPU snapshot. Page
/// capture removes press feedback, so the flying poster applies it separately.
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
        // Match the static hole in pageLayer. An identical AA edge would
        // blend the original edge twice, leaving a thin ghost on the page.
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
}

pub struct ImageRef {
    pub decor: Option<Rc<CoverDecor>>,
    pub node: NodeId,
    pub url: String,
    pub role: ImageRole,
    pub slot: Slot<Option<sk::Image>>,
    pub alpha: Slot<f32>,
    pub fade: ImageFade,
    pub preview: Option<crate::thumbs::Binding>,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub tier: crate::image_view::ImageTier,
    pub stage: ImageStage,
    pub awaiting: bool,
    pub card: Option<Card>,
}

#[derive(Clone)]
pub struct Target {
    /// A generational LIM node is the binding id, valid only in this view.
    pub binding_id: NodeId,
    pub view_generation: u64,
    pub item_key: u64,
    pub rect: Rect,
    pub slider: Option<Slider>,
}

impl Target {
    /// Compare a newly hit binding against the contact start. Never resolve
    /// a retired node from this comparison.
    pub fn same_item(&self, other: &Target) -> bool {
        self.view_generation == other.view_generation && self.item_key == other.item_key
    }
}

fn item_key(action: &Action) -> u64 {
    // Private to this process. No route payload, URL or label crosses the
    // pointer boundary, even when the bound item is an entire nested menu.
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    action.hash(&mut hash);
    hash.finish()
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

fn scale_alpha(c: Color, factor: f32) -> Color {
    c.with_a((c.a() as f32 * factor.clamp(0., 1.)).round() as u8)
}

struct CoverTween {
    slot: Slot<sk::Matrix>,
    w: f32,
    h: f32,
    motion: ScalarMotion,
}

fn cover_matrix(scale: f32, w: f32, h: f32) -> sk::Matrix {
    if (scale - 1.).abs() <= 1e-5 {
        return sk::Matrix::new_identity();
    }
    let mut m = sk::Matrix::new_identity();
    m.set_scale_translate(
        (scale, scale),
        ((1. - scale) * w * 0.5, (1. - scale) * h * 0.5),
    );
    m
}

// A static widget owns text, shapes and hit bindings. Slot-backed images,
// scroll controllers and transient menus have their own resource lifetimes.
pub(crate) struct StaticWidget {
    pub painted: bool,
    pub inputs: serde_json::Value,
    pub roots: Vec<NodeId>,
    pub actions: HashMap<NodeId, Action>,
    pub order: Vec<NodeId>,
    pub height: f32,
}
pub struct Scene {
    pub viewport: ViewportId,
    pub tab_line: crate::tabs::RouteLine,
    pub reduced: bool,
    pub glass_notice: Option<&'static str>,
    pub glass_warned: bool,
    pub watch: crate::watch::Rail,
    pub(crate) chat_scroll: Option<crate::social_ui::ChatScroll>,
    pub viewer: crate::gallery::Viewer,
    pub clock: crate::controls::TransportClock,
    pub occluded: Slot<f32>,
    pub glass: crate::glass::Materials,
    pub bottom_shift: Slot<sk::Matrix>,
    pub search_plate: crate::glass::SearchPlate,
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
    pub(crate) discussion_plan: crate::bindings::view::Projection<crate::watch::Plan>,

    pub mini_shift: Slot<sk::Matrix>,
    pub switches: crate::components::SwitchBank,
    pub disclosures: crate::components::DisclosureBank,
    pub menu_anchor: Option<(f32, f32)>,
    pub notice_alpha: Slot<f32>,
    pub notice_shift: Slot<sk::Matrix>,
    notice_motion: ScalarMotion,
    pub session_alpha: Slot<f32>,
    pub session_shift: Slot<sk::Matrix>,
    session_motion: ScalarMotion,
    // Retained overlay slots replacing former post-replay naked Canvas draws.
    focus_rect: Slot<[f32; 4]>,
    focus_color: Slot<[f32; 4]>,
    focus_alpha: ScalarMotion,
    focus_rect_t: ScalarMotion,
    focus_from: [f32; 4],
    focus_to: [f32; 4],
    focus_rgb: Color,
    hover_more_shift: Slot<sk::Matrix>,
    hover_more_color: Slot<[f32; 4]>,
    hover_more_alpha: ScalarMotion,
    hover_more_pos: (f32, f32),
    hover_more_rgb: Color,
    pull_shift: Slot<sk::Matrix>,
    pull_bg_color: Slot<[f32; 4]>,
    pull_icon_color: Slot<[f32; 4]>,
    pull_state: Slot<[f32; 4]>,
    pull_vis: ScalarMotion,
    pull_arm: ScalarMotion,
    pull_pos: (f32, f32),
    pull_angle_deg: f32,
    pull_colors: (Color, Color, Color),
    poster_draw: Rc<RefCell<Option<PosterOverlay>>>,
    pub(crate) poster_node: Option<NodeId>,
    pub(crate) composite_node: Option<NodeId>,
    pub tile_captions: lim_text::LayoutCache<(bool, Option<usize>, bool, Color, Color)>,
    pub tile_labels: lim_text::LayoutCache<sk::textlayout::TextStyle>,
    pub library_text: lim_text::LayoutCache<crate::library_ui::LibraryStyle>,
    pub settings_text: lim_text::LayoutCache<crate::settings_ui::SettingsStyle>,
    pub router: lim_input_router::TopologyRouter,
    pub field: Option<(NodeId, f32, Color, Color, String)>,
    pub show_field: bool,
    pub(crate) card_menus: crate::library_ui::CardMenus,
    pub script: Script,
    pub root: NodeId,
    pub(crate) static_widgets: HashMap<NodeId, StaticWidget>,
    pub layers: HashMap<NodeId, Vec<NodeId>>,
    pub view_generation: u64,
    pub actions: HashMap<NodeId, Action>,
    pub context_actions: HashMap<NodeId, Action>,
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
    cover_tweens: Vec<CoverTween>,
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
        let search_body_shift = engine.create_slot(sk::Matrix::new_identity());
        let search_body_alpha = engine.create_slot(1.);
        let mut script = Script::new_at(clock_origin)?;
        script.bind_content_motion(search_body_shift, search_body_alpha);
        let session_alpha = engine.create_slot(0.);
        let session_shift = engine.create_slot(sk::Matrix::translate((0., -8.)));
        script.bind_banner_motion(session_shift, session_alpha);
        let preferences = script
            .program()
            .session(&serde_json::json!({"op":"display"}))?;
        Ok(Self {
            viewport,
            tab_line: crate::tabs::RouteLine::new(engine),
            reduced: false,
            glass_notice: None,
            glass_warned: false,
            watch: crate::watch::Rail::new(engine),
            chat_scroll: None,
            viewer: crate::gallery::Viewer::new(engine),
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
            search_body_shift,
            search_bg_alpha: engine.create_slot(1.),
            search_chrome_alpha: engine.create_slot(1.),
            search_chrome_shift: engine.create_slot(sk::Matrix::new_identity()),
            search_body_alpha,
            search_rect: None,

            preferences,
            composition: Default::default(),
            discussion_plan: Default::default(),

            mini_shift: engine.create_slot(sk::Matrix::new_identity()),
            switches: Default::default(),
            disclosures: Default::default(),
            menu_anchor: None,
            notice_alpha: engine.create_slot(0.),
            notice_shift: engine.create_slot(sk::Matrix::translate((0., 8.))),
            notice_motion: ScalarMotion::at(0.),
            session_alpha,
            session_shift,
            session_motion: ScalarMotion::at(0.),
            focus_rect: engine.create_slot([0.; 4]),
            focus_color: engine.create_slot([0.; 4]),
            focus_alpha: ScalarMotion::at(0.),
            focus_rect_t: ScalarMotion::at(1.),
            focus_from: [0.; 4],
            focus_to: [0.; 4],
            focus_rgb: Color::TRANSPARENT,
            hover_more_shift: engine.create_slot(hidden_shift()),
            hover_more_color: engine.create_slot([0.; 4]),
            hover_more_alpha: ScalarMotion::at(0.),
            hover_more_pos: (0., 0.),
            hover_more_rgb: Color::TRANSPARENT,
            pull_shift: engine.create_slot(hidden_shift()),
            pull_bg_color: engine.create_slot([0.; 4]),
            pull_icon_color: engine.create_slot([0.; 4]),
            pull_state: engine.create_slot([0.; 4]),
            pull_vis: ScalarMotion::at(0.),
            pull_arm: ScalarMotion::at(0.),
            pull_pos: (0., 0.),
            pull_angle_deg: 0.,
            pull_colors: (Color::TRANSPARENT, Color::TRANSPARENT, Color::TRANSPARENT),
            poster_draw: Rc::new(RefCell::new(None)),
            poster_node: None,
            composite_node: None,
            router: Default::default(),
            field: None,
            show_field: false,
            root,
            card_menus: Default::default(),
            script,
            fonts,
            static_widgets: HashMap::new(),
            layers: HashMap::new(),
            images: vec![],
            cover_slots: vec![],
            cover_tweens: vec![],
            order: vec![],
            live_anchors: [None; 2],
            view_generation: 0,
            actions: HashMap::new(),
            context_actions: HashMap::new(),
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
        self.layers.entry(parent).or_default().push(node);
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
        let pull_state = self.pull_state;
        let pull_pic = Reactive::dynamic(
            [pull_bg.into(), pull_icon.into(), pull_state.into()],
            move |ctx| {
                let bg = *ctx.read(pull_bg)?;
                let icon = *ctx.read(pull_icon)?;
                let [alpha, scale, angle_deg, _] = *ctx.read(pull_state)?;
                let mut recorder = sk::PictureRecorder::new();
                let canvas = recorder.begin_recording(Rect::from_wh(40., 40.), false);
                if alpha > 0.001 && bg[3] > 0. {
                    canvas.save();
                    canvas.translate((20., 20.));
                    canvas.scale((scale, scale));
                    canvas.translate((-20., -20.));
                    canvas.draw_circle(
                        (20., 20.),
                        18.,
                        &fill(scale_alpha(vec4_to_color(bg), alpha)),
                    );
                    canvas.save();
                    canvas.rotate(angle_deg, Some((20., 20.).into()));
                    icons::draw(
                        canvas,
                        "refresh",
                        11.,
                        11.,
                        18.,
                        scale_alpha(vec4_to_color(icon), alpha),
                    );
                    canvas.restore();
                    canvas.restore();
                }
                recorder
                    .finish_recording_as_picture(None)
                    .ok_or(ResolveError::InvalidSkiaObject("pull_indicator"))
            },
        );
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
        pull: Option<(f32, f32, f32, bool, Color, Color, Color)>,
    ) -> Result<()> {
        let poster_changed = match (self.poster_draw.borrow().as_ref(), poster.as_ref()) {
            (None, None) => false,
            (Some(_), None) | (None, Some(_)) => true,
            (Some(old), Some(new)) => {
                old.image.unique_id() != new.image.unique_id()
                    || (old.motion.decor_alpha - new.motion.decor_alpha).abs() > 1e-5
                    || (old.motion.decor_scale - new.motion.decor_scale).abs() > 1e-5
                    || old.live.is_some()
                    || new.live.is_some()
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

        // Smooth 120 ms focus ring fade & rect interpolation.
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

        // Smooth 120 ms hover "more" fade.
        match hover_more {
            Some((cx, cy, color)) => {
                self.hover_more_pos = (cx, cy);
                self.hover_more_rgb = color;
                self.hover_more_alpha.to(1., reduced);
            }
            None => {
                self.hover_more_alpha.to(0., reduced);
            }
        }
        let ha = self.hover_more_alpha.step(now, MICRO, Curve::Ease, reduced);
        if ha > 0.001 {
            engine.set_slot(
                self.hover_more_shift,
                sk::Matrix::translate((self.hover_more_pos.0 - 8., self.hover_more_pos.1 - 8.)),
            )?;
            engine.set_slot(
                self.hover_more_color,
                color_to_vec4(scale_alpha(self.hover_more_rgb, ha)),
            )?;
        } else {
            engine.set_slot(self.hover_more_shift, hidden_shift())?;
            engine.set_slot(self.hover_more_color, [0.; 4])?;
        }

        // Pull-to-refresh smooth enter, continuous icon rotation, arming color
        // blend, and 120 ms upward fade-out retract on release/cancel.
        match pull {
            Some((cx, cy, progress, armed, bg, muted, accent)) => {
                let p = progress.clamp(0., 1.);
                self.pull_pos = (cx, cy);
                self.pull_angle_deg = p * 300.;
                self.pull_colors = (bg, muted, accent);
                self.pull_vis.snap((p * 3.).clamp(0., 1.));
                self.pull_arm.to(if armed { 1. } else { 0. }, reduced);
            }
            None => {
                self.pull_vis.to(0., reduced);
                self.pull_arm.to(0., reduced);
            }
        }
        let pv = self.pull_vis.step(now, MICRO, Curve::Ease, reduced);
        let pa = self.pull_arm.step(now, MICRO, Curve::Ease, reduced);
        if pv > 0.001 {
            let retract_dy = if pull.is_none() { -18. * (1. - pv) } else { 0. };
            let scale = 0.72 + 0.28 * pv;
            let (bg, muted, accent) = self.pull_colors;
            let icon = mix_color(muted, accent, pa);
            engine.set_slot(
                self.pull_shift,
                sk::Matrix::translate((self.pull_pos.0 - 20., self.pull_pos.1 - 20. + retract_dy)),
            )?;
            engine.set_slot(self.pull_bg_color, color_to_vec4(bg))?;
            engine.set_slot(self.pull_icon_color, color_to_vec4(icon))?;
            engine.set_slot(self.pull_state, [pv, scale, self.pull_angle_deg, pa])?;
        } else {
            engine.set_slot(self.pull_shift, hidden_shift())?;
            engine.set_slot(self.pull_bg_color, [0.; 4])?;
            engine.set_slot(self.pull_icon_color, [0.; 4])?;
            engine.set_slot(self.pull_state, [0.; 4])?;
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

    pub fn clear_text(&mut self) {
        self.composition = Default::default();

        self.tile_labels.clear();
        self.tile_captions.clear();
        self.library_text.clear();
        self.settings_text.clear();
    }

    pub(crate) fn release_widget(&mut self, engine: &mut UiEngine, parent: NodeId) -> Result<()> {
        if let Some(widget) = self.static_widgets.remove(&parent) {
            self.router.on_nodes_removed(&widget.roots);
            for root in widget.roots {
                // LIM may already have removed this whole subtree together
                // with its owning Show or For. Node ids include a generation.
                if engine.contains_node(root) {
                    engine.remove_node(root)?;
                }
            }
            for id in widget.actions.keys() {
                self.actions.remove(id);
            }
        }
        Ok(())
    }
    pub(crate) fn finish_widgets(&mut self, engine: &mut UiEngine) -> Result<()> {
        let retired: Vec<_> = self
            .static_widgets
            .iter()
            .filter_map(|(&key, item)| (!item.painted).then_some(key))
            .collect();
        for key in retired {
            self.release_widget(engine, key)?;
        }
        Ok(())
    }
    pub(crate) fn release_widgets(&mut self, engine: &mut UiEngine) -> Result<()> {
        for node in self.static_widgets.keys().copied().collect::<Vec<_>>() {
            self.release_widget(engine, node)?;
        }
        Ok(())
    }
    pub fn clear(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.release_widgets(engine)?;
        self.begin_update(engine, self.view_generation)
    }
    pub(crate) fn begin_update(&mut self, engine: &mut UiEngine, generation: u64) -> Result<()> {
        if generation != self.view_generation {
            self.release_widgets(engine)?;
            self.view_generation = generation;
        }
        let _scope = lim_ui_core::profile::scope("Clear");
        self.clock.clear();
        self.tab_line.remount(engine)?;
        self.switches.remount(engine)?;
        self.disclosures.remount(engine)?;
        self.menu_anchor = None;
        self.watch.clear();
        self.glass.reset();
        self.search_rect = None;
        self.poster_node = None;
        self.composite_node = None;
        *self.poster_draw.borrow_mut() = None;
        self.field = None;
        // The Signals parent and all its siblings are owned by the VM.
        // Remove just the roots registered at each native attachment.
        for (_, children) in self.layers.drain() {
            self.router.on_nodes_removed(&children);
            for id in children.into_iter().rev() {
                engine.remove_node(id)?;
            }
        }
        self.cover_tweens.clear();
        for (_, slot) in self.cover_slots.drain(..) {
            engine.destroy_slot(slot)?;
        }
        for i in self.images.drain(..) {
            engine.destroy_slot(i.slot)?;
            engine.destroy_slot(i.alpha)?;
            if let Some(slot) = i.fade.underlay {
                engine.destroy_slot(slot)?;
            }
            if let Some(preview) = i.preview {
                preview.destroy(engine)?;
            }
        }
        for (_, l) in self.lanes.drain() {
            if !l.borrowed_slot {
                engine.destroy_slot(l.slot)?;
            }
        }
        self.windows.get_mut().clear();
        for widget in self.static_widgets.values_mut() {
            widget.painted = false;
        }
        // Rebind only the attachments actually revisited in this pass.
        // No scan of all widgets for every hit in a virtual window.
        self.actions.clear();
        self.context_actions.clear();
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
        self.switches.teardown(engine)?;
        self.disclosures.teardown(engine)?;
        self.watch.teardown(engine)?;
        self.viewer.teardown(engine)?;
        for slot in [
            self.bottom_shift,
            self.search_shift,
            self.search_icon_shift,
            self.search_text_shift,
            self.search_body_shift,
            self.search_chrome_shift,
            self.mini_shift,
            self.notice_shift,
            self.session_shift,
            self.hover_more_shift,
            self.pull_shift,
        ] {
            engine.destroy_slot(slot)?;
        }
        for slot in [
            self.occluded,
            self.search_bg_alpha,
            self.search_chrome_alpha,
            self.search_body_alpha,
            self.notice_alpha,
            self.session_alpha,
        ] {
            engine.destroy_slot(slot)?;
        }
        for slot in [
            self.focus_rect,
            self.focus_color,
            self.hover_more_color,
            self.pull_bg_color,
            self.pull_icon_color,
            self.pull_state,
        ] {
            engine.destroy_slot(slot)?;
        }
        Ok(())
    }

    pub fn sync_notice(&mut self, shown: bool) {
        self.notice_motion
            .to(if shown { 1. } else { 0. }, self.reduced);
    }

    pub fn notice_visible(&self) -> bool {
        self.notice_motion.value > 0.001 || self.notice_motion.target > 0.5
    }

    pub fn sync_session_banner(&mut self, shown: bool) {
        self.session_motion
            .to(if shown { 1. } else { 0. }, self.reduced);
    }

    pub fn session_banner_visible(&self) -> bool {
        self.session_motion.value > 0.001 || self.session_motion.target > 0.5
    }

    pub fn ui_motions_active(&self) -> bool {
        self.viewer.active()
            || self.tab_line.active()
            || self.switches.active()
            || self.disclosures.active()
            || self.cover_tweens.iter().any(|t| t.motion.active())
            || self.focus_alpha.active()
            || self.focus_rect_t.active()
            || self.hover_more_alpha.active()
            || self.pull_vis.active()
            || self.pull_arm.active()
            || self.notice_motion.active()
            || self.session_motion.active()
    }

    /// Returns `true` if a structural motion finished and requires a scene
    /// remount (tab line, switches, disclosures, or banner exit). Pure slot
    /// motions (cover feedback, focus ring, hover-more, pull retract) finish
    /// cleanly without triggering a scene rebuild.
    pub fn finish_ui_motions(&mut self) -> bool {
        let structural =
            self.tab_line.finish() | self.switches.finish() | self.disclosures.finish();
        let notice_done = self.notice_motion.finish() && self.notice_motion.target <= 0.001;
        let session_done = self.session_motion.finish() && self.session_motion.target <= 0.001;
        for tween in &mut self.cover_tweens {
            tween.motion.finish();
        }
        self.cover_tweens
            .retain(|t| t.motion.active() || (t.motion.value - 1.).abs() > 1e-4);
        self.focus_alpha.finish();
        self.focus_rect_t.finish();
        self.hover_more_alpha.finish();
        self.pull_vis.finish();
        self.pull_arm.finish();
        structural || notice_done || session_done
    }

    pub fn sample_ui_motions(&mut self, engine: &mut UiEngine, reduced: bool) -> Result<()> {
        self.viewer.sample(engine, reduced)?;
        self.tab_line.sample(engine, reduced)?;
        self.switches.sample(engine, reduced)?;
        self.disclosures.sample(engine, reduced)?;
        let now = crate::motion::now();
        let nv = self.notice_motion.step(now, MICRO, Curve::Ease, reduced);
        engine.set_slot(self.notice_alpha, nv)?;
        engine.set_slot(
            self.notice_shift,
            sk::Matrix::translate((0., 8. * (1. - nv))),
        )?;
        let sv = self.session_motion.step(now, MICRO, Curve::Ease, reduced);
        engine.set_slot(self.session_alpha, sv)?;
        engine.set_slot(
            self.session_shift,
            sk::Matrix::translate((0., -8. * (1. - sv))),
        )?;
        self.sample_cover_tweens(engine, reduced)?;
        Ok(())
    }

    pub fn sample_cover_tweens(&mut self, engine: &mut UiEngine, reduced: bool) -> Result<()> {
        let now = crate::motion::now();
        for tween in &mut self.cover_tweens {
            let s = tween.motion.step(now, MICRO, Curve::Ease, reduced);
            engine.set_slot(tween.slot, cover_matrix(s, tween.w, tween.h))?;
        }
        self.cover_tweens
            .retain(|t| t.motion.active() || (t.motion.value - 1.).abs() > 1e-4);
        Ok(())
    }

    // Only the cover scales, smoothly over 120 ms. The original target and the
    // route anchor stay fixed.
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
        let reduced = self.reduced;
        let mut found = false;
        for tween in &mut self.cover_tweens {
            if selected.is_some_and(|(slot, _, _)| slot == tween.slot) {
                tween.motion.to(scale, reduced);
                found = true;
            } else {
                tween.motion.to(1., reduced);
            }
        }
        if !found
            && let Some((slot, w, h)) = selected
            && (scale - 1.).abs() > 1e-4
        {
            let mut motion = ScalarMotion::at(1.);
            motion.to(scale, reduced);
            self.cover_tweens.push(CoverTween { slot, w, h, motion });
        }
        self.sample_cover_tweens(engine, reduced)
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
        let saved_notice_alpha = *engine.get_slot(self.notice_alpha)?;
        let saved_session_alpha = *engine.get_slot(self.session_alpha)?;
        let saved_focus_rect = *engine.get_slot(self.focus_rect)?;
        let saved_focus_color = *engine.get_slot(self.focus_color)?;
        let saved_hover_shift = *engine.get_slot(self.hover_more_shift)?;
        let saved_pull_shift = *engine.get_slot(self.pull_shift)?;
        let saved_pull_state = *engine.get_slot(self.pull_state)?;
        let saved_poster = self.poster_draw.borrow_mut().take();
        let saved_covers: Vec<(Slot<sk::Matrix>, sk::Matrix)> = self
            .cover_tweens
            .iter()
            .map(|t| Ok((t.slot, *engine.get_slot(t.slot)?)))
            .collect::<Result<_>>()?;

        engine.set_slot(self.bottom_shift, hidden_shift())?;
        engine.set_slot(self.mini_shift, hidden_shift())?;
        engine.set_slot(self.notice_alpha, 0.)?;
        engine.set_slot(self.session_alpha, 0.)?;
        engine.set_slot(self.focus_rect, [0.; 4])?;
        engine.set_slot(self.focus_color, [0.; 4])?;
        engine.set_slot(self.hover_more_shift, hidden_shift())?;
        engine.set_slot(self.pull_shift, hidden_shift())?;
        engine.set_slot(self.pull_state, [0.; 4])?;
        for &(slot, _) in &saved_covers {
            engine.set_slot(slot, sk::Matrix::new_identity())?;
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

        for (slot, matrix) in saved_covers {
            engine.set_slot(slot, matrix)?;
        }
        *self.poster_draw.borrow_mut() = saved_poster;
        engine.set_slot(self.pull_state, saved_pull_state)?;
        engine.set_slot(self.pull_shift, saved_pull_shift)?;
        engine.set_slot(self.hover_more_shift, saved_hover_shift)?;
        engine.set_slot(self.focus_color, saved_focus_color)?;
        engine.set_slot(self.focus_rect, saved_focus_rect)?;
        engine.set_slot(self.session_alpha, saved_session_alpha)?;
        engine.set_slot(self.notice_alpha, saved_notice_alpha)?;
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

    #[cfg(test)]
    pub fn action_at(&mut self, engine: &mut UiEngine, x: f32, y: f32) -> Option<Action> {
        let binding = self.hit(engine, x, y)?;
        self.bound(&binding).cloned()
    }

    pub fn bound(&self, target: &Target) -> Option<&Action> {
        if self.view_generation != target.view_generation {
            return None;
        }
        self.actions
            .get(&target.binding_id)
            .filter(|a| item_key(a) == target.item_key)
    }

    pub fn target(&mut self, engine: &mut UiEngine, id: NodeId) -> Option<Target> {
        Some(Target {
            binding_id: id,
            view_generation: self.view_generation,
            item_key: item_key(self.actions.get(&id)?),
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
        // A mapped image rect alone does not account for ancestor clipping.
        // Map each opted-in lane once, including its current transition transform.
        let mut windows = Vec::new();
        for lane in self.lanes.values() {
            let Some((indices, margin)) = &lane.image_window else {
                continue;
            };
            let [width, height] = lane.state.viewport_size();
            let mut clip = snapshot
                .map_rect(Some(lane.node), None, Rect::from_wh(width, height))
                .unwrap_or_else(|_| Rect::new_empty());
            let bounds = if clip.intersect(viewport) {
                (clip, clip.with_outset((0., *margin)), lane.horizontal)
            } else {
                (Rect::new_empty(), Rect::new_empty(), false)
            };
            windows.push((indices, bounds));
        }
        let mut controls = Vec::new();
        let mut onscreen = Vec::new();
        let mut next = Vec::new();
        for (idx, i) in self.images.iter().enumerate() {
            if i.stage.is_full() || i.url.is_empty() {
                continue;
            }
            let Ok(rect) = snapshot.map_rect(Some(i.node), None, Rect::from_wh(i.w, i.h)) else {
                continue;
            };
            let (clip, nearby, icon_strip) = windows
                .iter()
                .find(|(indices, _)| indices.contains(&idx))
                .map_or((viewport, preload, false), |(_, bounds)| *bounds);
            if clip.intersects(rect) {
                if icon_strip {
                    controls.push(idx);
                } else {
                    onscreen.push(idx);
                }
            } else if nearby.intersects(rect) {
                next.push(idx);
            }
        }
        let mut ready = Vec::new();
        let mut awaiting_indices = Vec::new();
        for idx in controls.into_iter().chain(onscreen).chain(next) {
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
            let upgrade =
                !from_empty && resolved.stage.is_full() && !reduced && i.fade.underlay.is_some();
            if upgrade && let Some(low) = i.fade.underlay {
                engine.set_slot(low, engine.get_slot(i.slot)?.clone())?;
            }
            engine.set_slot(i.slot, Some(resolved.image))?;
            i.tier = resolved.tier;
            i.stage = resolved.stage;
            i.fade.reveal(
                engine,
                i.alpha,
                from_empty || upgrade,
                cached && !upgrade,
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
    pub fn media(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
    ) -> Option<(Rect, Option<sk::Image>, Card)> {
        self.visible_media(engine, key, Rect::from_wh(100000., 100000.))
            .map(|hit| (hit.anchor.rect, hit.image, hit.card))
    }

    pub fn thumbnail_bounds(
        &mut self,
        engine: &mut UiEngine,
        url: &str,
        viewport: Rect,
        point: (f32, f32),
    ) -> Option<Rect> {
        // The viewer and its preloaded neighbours follow the backing page.
        // Ignore those nodes, including when navigating to a different slide.
        let ids: Vec<_> = self
            .images
            .iter()
            .take_while(|i| i.role != ImageRole::Viewer)
            .filter(|i| i.url == url && matches!(i.role, ImageRole::Photo | ImageRole::Thumbnail))
            .map(|i| i.node)
            .collect();
        ids.into_iter()
            .rev()
            .filter_map(|node| {
                let bounds = self.bounds(engine, node)?;
                if !viewport.intersects(bounds) {
                    return None;
                }
                let mut parent = engine.parent(node).ok().flatten();
                while let Some(id) = parent {
                    if self.lanes.values().any(|l| l.node == id)
                        && !self.bounds(engine, id)?.intersects(bounds)
                    {
                        return None;
                    }
                    parent = engine.parent(id).ok().flatten();
                }
                Some(bounds)
            })
            .min_by(|a, b| {
                let distance = |r: &Rect| (point.0 - r.center_x()).hypot(point.1 - r.center_y());
                distance(a).total_cmp(&distance(b))
            })
    }

    pub fn visible_media(
        &mut self,
        engine: &mut UiEngine,
        key: &str,
        viewport: Rect,
    ) -> Option<MediaHit> {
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
                && viewport.intersects(found.anchor.rect)
            {
                return Some(found);
            }
        }
        None
    }

    fn media_at(&mut self, engine: &mut UiEngine, index: usize) -> Option<MediaHit> {
        let image = &self.images[index];
        let node = image.node;
        let card = image.card.clone()?;
        let radius = image.radius;
        let decor = image.decor.clone();
        let scale = self
            .cover_slots
            .iter()
            .find(|(i, _)| *i == index)
            .and_then(|(_, slot)| engine.get_slot(*slot).ok())
            .map_or(1., |m| m.scale_x());
        let source = image
            .preview
            .as_ref()
            .and_then(|p| p.original())
            .cloned()
            .or_else(|| engine.get_slot(image.slot).ok()?.clone());

        // Query shared endpoints at exactly the same offset as freeze_page.
        // Restore the presented slot even when the node has no usable bounds.
        let bounds = if image.preview.is_some()
            && let Some(lane) = self.lanes.get("page").filter(|lane| lane.card_feed)
        {
            let slot = lane.slot;
            let shown = *engine.get_slot(slot).ok()?;
            let changed = engine.set_slot(slot, lane.state.offset()).ok()?;
            let bounds = self.bounds(engine, node);
            if changed {
                engine.set_slot(slot, shown).ok()?;
            }
            bounds?
        } else {
            self.bounds(engine, node)?
        };
        let mut rect = bounds;
        if scale != 1. {
            // Undo the centered cover_matrix just as capture_page_offscreen does.
            let inset = (1. - scale.recip()) * 0.5;
            rect.inset((bounds.width() * inset, bounds.height() * inset));
        }
        Some(MediaHit {
            decor,
            anchor: CoverAnchor { rect, radius },
            scale,
            image: source,
            card,
        })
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
