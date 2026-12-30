//! MiaoBili's native widgets. Geometry is logical, relative to the current LIM parent.
//! Each interaction is a real node in the engine's spatial index.
#![allow(clippy::too_many_arguments)]
use crate::{
    icons,
    image_view::{CustomImageGeometry, ImageFade, ImagePolicy, ImageRole, ImageSpec, ImageStage},
    model::*,
    scene::*,
    tiles,
};
use lim_text::{
    ParagraphLayout,
    textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};
use lim_ui_core::{
    BoundsPolicy, ClipScope, DrawOp, HitMode, ImageSource, NodeId, Reactive, UiEngine, VisualSpec,
};
use serde_json::Value;
use skia_safe::{self as sk, Color, Rect};
use std::rc::Rc;

// Linux Fontconfig expands the generic sans-serif alias into hundreds of
// faces per weight. Keep named families first and leave missing glyphs to
// SkParagraph's normal platform fallback. Android resolves aliases directly.
pub const FONT_FAMILIES: &[&str] = &[
    "PingFang SC",
    "HarmonyOS Sans SC",
    "Hiragino Sans GB",
    "Microsoft YaHei",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    #[cfg(target_os = "android")]
    "sans-serif",
    #[cfg(not(target_os = "android"))]
    "Noto Sans",
    #[cfg(not(target_os = "android"))]
    "DejaVu Sans",
];
pub const MONO_FAMILIES: &[&str] = &[
    "SFMono-Regular",
    "Menlo",
    "Monaco",
    "Consolas",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Noto Sans CJK SC",
    #[cfg(target_os = "android")]
    "monospace",
];
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub soft: Color,
    pub hover: Color,
    pub line: Color,
    pub strong: Color,
    pub ink: Color,
    pub secondary: Color,
    pub muted: Color,
    pub tertiary: Color,
    pub cta: Color,
    pub on_cta: Color,
    pub accent: Color,
    pub danger: Color,
    pub scrim: Color,
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        let c = |a, b| Color::from(if dark { b } else { a });
        Self {
            dark,
            bg: c(0xfff0f0e7, 0xff0e0f12),
            surface: c(0xffffffff, 0xff16171c),
            surface_elevated: c(0xffffffff, 0xff272932),
            soft: c(0xffe9e9e2, 0xff1f2128),
            hover: c(0xffe3e6ec, 0xff242630),
            line: c(0x120f172a, 0x12ffffff),
            strong: c(0x240f172a, 0x21ffffff),
            ink: c(0xff14161a, 0xffeeeeee),
            secondary: c(0xff424752, 0xffb4b8c2),
            muted: c(0xff5b606b, 0xff9a9a9a),
            tertiary: c(0xff676d79, 0xff878c99),
            cta: c(0xff181a1f, 0xffedeef0),
            on_cta: c(0xffffffff, 0xff0e0f12),
            accent: c(0xff181a1f, 0xffedeef0),
            danger: c(0xffc53932, 0xfff07a74),
            scrim: c(0x6b0f172a, 0xad07080a),
        }
    }
}
pub enum LaneLayout {
    Vertical,
    Horizontal,
    ImageGrid { row_height: f32 },
    IconStrip,
}

pub struct Ui<'a> {
    pub window: Option<(&'static str, f32, f32)>,
    pub images: &'a crate::images::Images,
    pub mouse: Option<(f32, f32)>,
    pub engine: &'a mut UiEngine,
    pub scene: &'a mut Scene,
    pub parent: NodeId,
    pub offsets: &'a mut Offsets,
    pub fonts: FontCollection,
    pub p: Palette,
    pub w: f32,
    pub h: f32,
    pub route: &'a Route,
    pub settings: &'a Value,
    pub auth: &'a Value,
    pub following: Option<&'a crate::app::Following>,
    pub discussion: Option<&'a crate::app::Discussion>,
    pub loading: bool,
    pub pending: bool,
    pub appending: bool,
    pub draft: &'a str,
    pub position_ms: u64,
    pub editing: bool,
    pub preedit: &'a str,
    pub select_all: bool,
    pub cursor: usize,
}
pub fn paragraph(
    fonts: &FontCollection,
    text: &str,
    size: f32,
    bold: bool,
    color: Color,
    lines: usize,
    center: bool,
) -> ParagraphLayout {
    let mut style = TextStyle::new();
    style
        .set_font_families(crate::ui::FONT_FAMILIES)
        .set_font_size(size)
        .set_color(color)
        .set_font_style(if bold {
            sk::FontStyle::bold()
        } else {
            sk::FontStyle::normal()
        })
        .set_height(1.45)
        .set_height_override(true)
        .set_half_leading(true);
    let mut p = ParagraphStyle::new();
    p.set_text_style(&style);
    if lines > 0 {
        p.set_max_lines(lines).set_ellipsis("…");
    }
    if center {
        p.set_text_align(TextAlign::Center);
    }
    let mut b = ParagraphBuilder::new(&p, fonts.clone());
    b.add_text(text);
    ParagraphLayout::new(b.build())
}
pub(crate) fn image_visual(
    slot: lim_ui_core::Slot<Option<sk::Image>>,
    alpha: lim_ui_core::Slot<f32>,
    w: f32,
    h: f32,
    radius: f32,
    policy: ImagePolicy,
    contain: bool,
    custom: Option<CustomImageGeometry>,
) -> VisualSpec {
    let bounds = Rect::from_wh(w, h);
    let is_custom = custom.is_some();
    let (visual_shape, dst, bounds_policy) = match custom {
        Some(geometry) => (
            geometry.shape,
            geometry.dst,
            if geometry.auto_bounds {
                BoundsPolicy::Auto
            } else {
                BoundsPolicy::Envelope(bounds)
            },
        ),
        None => (
            shape(w, h, radius),
            Reactive::dynamic([slot.into()], move |ctx| {
                Ok(ctx
                    .read(slot)?
                    .as_ref()
                    .map_or(bounds, |img| crop(w, h, img, contain)))
            }),
            BoundsPolicy::Envelope(bounds),
        ),
    };
    let filter = if policy.nearest_sampling {
        sk::FilterMode::Nearest
    } else {
        sk::FilterMode::Linear
    };
    let paint = policy.fade_in.then(|| {
        Reactive::dynamic([alpha.into()], move |ctx| {
            let a = (*ctx.read(alpha)?).clamp(0.0, 1.0);
            let mut p = sk::Paint::default();
            p.set_alpha_f(a);
            Ok(p)
        })
    });
    VisualSpec {
        shape: visual_shape,
        clip: ClipScope::Content,
        hit: if is_custom {
            HitMode::default()
        } else {
            HitMode::IgnoreSubtree
        },
        content: vec![DrawOp::Image {
            image: ImageSource::Slot(slot),
            src: None,
            dst: Some(dst),
            sampling: sk::SamplingOptions::new(filter, sk::MipmapMode::None),
            paint,
            bounds: bounds_policy,
        }],
        ..Default::default()
    }
}

/// Mounts a fullscreen/zoomable viewer image directly onto a parent node using
/// the single unified image slot/fade pipeline.
pub(crate) fn mount_viewer_image(
    engine: &mut UiEngine,
    scene: &mut Scene,
    parent: NodeId,
    url: &str,
    w: f32,
    h: f32,
    role: ImageRole,
    geometry: impl Fn(lim_ui_core::Slot<Option<sk::Image>>) -> CustomImageGeometry,
) -> Option<NodeId> {
    if w <= 0. || h <= 0. || url.is_empty() {
        return None;
    }
    let policy = role.policy();
    let slot = engine.create_slot(None::<sk::Image>);
    let alpha = engine.create_slot(1.0_f32);
    let mut visual = image_visual(slot, alpha, w, h, 0., policy, true, Some(geometry(slot)));
    let mut fade = ImageFade::default();
    if role == ImageRole::Viewer {
        // Both layers use the same destination, even mid-pinch. Drop the
        // preview at the end of the existing image fade.
        let low = engine.create_slot(None::<sk::Image>);
        let opaque = ImagePolicy {
            fade_in: false,
            ..policy
        };
        let preview = image_visual(low, alpha, w, h, 0., opaque, true, Some(geometry(slot)));
        visual.content.splice(0..0, preview.content);
        fade.underlay = Some(low);
    }
    let node = scene.add(engine, parent, Rect::from_wh(w, h), visual);
    scene.images.push(ImageRef {
        decor: None,
        node,
        slot,
        alpha,
        fade,
        url: url.into(),
        role,
        card: None,
        w,
        h,
        radius: 0.,
        tier: crate::image_view::ImageTier::Lqip,
        stage: ImageStage::Empty,
        awaiting: false,
        preview: None,
    });
    Some(node)
}

impl Ui<'_> {
    /// Virtualize in lane coordinates, retaining one viewport of overscan.
    /// The host rewindows only after a half viewport of accumulated travel.
    pub fn visible_band(&self, y: f32, h: f32) -> bool {
        let Some((id, top, height)) = self.window else {
            return true;
        };
        self.scene.windows.borrow_mut().insert(id, (top, height));
        y + h >= top - height && y <= top + height * 2.
    }
    pub fn hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.mouse
            .is_some_and(|(mx, my)| mx >= x && my >= y && mx < x + w && my < y + h)
    }
    pub fn image_failed(&self, url: &str) -> bool {
        self.images.failed(url)
    }
    fn visual(&mut self, x: f32, y: f32, w: f32, h: f32, v: VisualSpec) -> NodeId {
        self.scene.add(
            self.engine,
            self.parent,
            Rect::from_xywh(x, y, w.max(0.), h.max(0.)),
            v,
        )
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        if w <= 0. || h <= 0. {
            return;
        }
        self.visual(
            x,
            y,
            w,
            h,
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                shape: shape(w, h, r),
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::Static(fill(color)),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        );
    }
    pub fn border(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        self.paint(x, y, w, h, |c| border(c, w, h, r, color));
    }
    pub fn icon(&mut self, name: &str, x: f32, y: f32, size: f32, color: Color) {
        self.paint(x, y, size, size, |c| {
            icons::draw(c, name, 0., 0., size, color)
        })
    }
    fn picture(&mut self, x: f32, y: f32, w: f32, h: f32, picture: sk::Picture) {
        self.visual(
            x,
            y,
            w,
            h,
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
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
    pub fn paint(&mut self, x: f32, y: f32, w: f32, h: f32, draw: impl FnOnce(&sk::Canvas)) {
        let _scope = lim_ui_core::profile::scope("Picture");
        if w <= 0. || h <= 0. {
            return;
        }
        let mut recorder = sk::PictureRecorder::new();
        draw(recorder.begin_recording(Rect::from_wh(w, h), false));
        if let Some(img) = recorder.finish_recording_as_picture(None) {
            self.picture(x, y, w, h, img)
        }
    }
    pub fn measure(&self, text: &str, size: f32, bold: bool) -> f32 {
        let _scope = lim_ui_core::profile::scope("Measure");
        if text.is_empty() {
            return 0.;
        }
        paragraph(&self.fonts, text, size, bold, self.p.ink, 1, false)
            .measure(1e6)
            .map_or(0., |m| m.width.ceil())
    }
    pub fn text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        bold: bool,
        color: Color,
        lines: usize,
    ) -> f32 {
        self.label(text, x, y, w, 0., size, bold, color, lines, false)
    }
    pub fn center(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        bold: bool,
        color: Color,
    ) {
        self.label(text, x, y, w, h, size, bold, color, 1, true);
    }
    fn label(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        bold: bool,
        color: Color,
        lines: usize,
        center: bool,
    ) -> f32 {
        let _scope = lim_ui_core::profile::scope("Label");
        if text.is_empty() || w <= 0. {
            return 0.;
        }
        let mut p = paragraph(&self.fonts, text, size, bold, color, lines, center);
        let Ok(pic) = p.layout_and_record(w.ceil()) else {
            return 0.;
        };
        let height = p.paragraph().height();
        self.picture(
            x,
            if center { y + (h - height) * 0.5 } else { y },
            w,
            height,
            pic,
        );
        height
    }
    /// Single internal constructor for every retained `ImageRef` node in the app.
    fn mount_image_node(
        &mut self,
        url: &str,
        role: ImageRole,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        contain: bool,
        card: Option<Card>,
        custom: Option<
            Box<dyn FnOnce(lim_ui_core::Slot<Option<sk::Image>>) -> CustomImageGeometry>,
        >,
    ) -> Option<NodeId> {
        if w <= 0. || h <= 0. || (url.is_empty() && card.is_none()) {
            return None;
        }
        let policy = role.policy();
        let slot = self.engine.create_slot(None::<sk::Image>);
        let alpha = self.engine.create_slot(1.0_f32);
        let geometry = custom.map(|build| build(slot));
        let mut visual = image_visual(slot, alpha, w, h, radius, policy, contain, geometry);
        let preview = (policy.allow_thumb_preview
            && matches!(self.window, Some(("page", _, _)))
            && matches!(self.route.name, "home" | "ranking")
            && card.is_some()
            && radius > 0.
            && (80.0..=360.0).contains(&w))
        .then(|| crate::thumbs::Binding::attach(self.engine, &mut visual, w, h, radius));
        let node = self.visual(x, y, w, h, visual);
        self.scene.images.push(ImageRef {
            decor: None,
            node,
            slot,
            alpha,
            fade: ImageFade::default(),
            url: url.into(),
            role,
            card,
            w,
            h,
            radius,
            tier: crate::image_view::ImageTier::Lqip,
            stage: ImageStage::Empty,
            awaiting: false,
            preview,
        });
        Some(node)
    }

    /// Single unified UI entrypoint for all image surfaces across the app.
    ///
    /// Handles backdrop placeholders, press-scale wrappers, progressive image
    /// slot creation, 160 ms fade-in wiring, and feed CPU-scroll preview binding.
    pub fn image_view(&mut self, spec: ImageSpec<'_>) -> Option<NodeId> {
        let ImageSpec {
            url,
            role,
            x,
            y,
            w,
            h,
            radius,
            backdrop,
            contain,
            card,
            press_scale,
            custom_geometry,
        } = spec;
        if w <= 0. || h <= 0. {
            return None;
        }
        let policy = role.policy();
        let stage = card.is_some()
            && radius == 0.
            && matches!(self.route.name, "detail" | "live" | "player");
        let fit_contain = contain.unwrap_or(policy.contain || stage);
        let draw_backdrop = backdrop.or_else(|| {
            if custom_geometry.is_some() {
                return None;
            }
            if policy.is_qr {
                Some(Color::WHITE)
            } else if stage {
                Some(Color::BLACK)
            } else if matches!(role, ImageRole::Cover | ImageRole::Photo)
                && (card.is_some() || radius * 2. < w.min(h))
            {
                Some(self.p.soft)
            } else {
                None
            }
        });

        let saved_parent = if press_scale {
            let slot = self.engine.create_slot(sk::Matrix::new_identity());
            self.scene.cover_slots.push((self.scene.images.len(), slot));
            let old = self.parent;
            self.parent = self.visual(
                x,
                y,
                w,
                h,
                VisualSpec {
                    transform: lim_ui_core::Prop::Slot(slot),
                    hit: HitMode::IgnoreSubtree,
                    ..Default::default()
                },
            );
            Some(old)
        } else {
            None
        };

        let (lx, ly) = if saved_parent.is_some() {
            (0., 0.)
        } else {
            (x, y)
        };

        if let Some(bg) = draw_backdrop {
            self.rect(lx, ly, w, h, radius, bg);
        }

        let node = self.mount_image_node(
            url,
            role,
            lx,
            ly,
            w,
            h,
            radius,
            fit_contain,
            card,
            custom_geometry.map(|g| {
                Box::new(move |_| g)
                    as Box<dyn FnOnce(lim_ui_core::Slot<Option<sk::Image>>) -> CustomImageGeometry>
            }),
        );

        if let Some(old) = saved_parent {
            self.parent = old;
        }
        node
    }

    /// Mounts a fullscreen/zoomable image viewer through the single unified
    /// image pipeline while letting the viewer supply aspect-fitted geometry.
    pub fn viewer_image(
        &mut self,
        url: &str,
        w: f32,
        h: f32,
        role: ImageRole,
        geometry: impl Fn(lim_ui_core::Slot<Option<sk::Image>>) -> CustomImageGeometry,
    ) -> Option<NodeId> {
        mount_viewer_image(
            self.engine,
            self.scene,
            self.parent,
            url,
            w,
            h,
            role,
            geometry,
        )
    }

    /// Role-specific image without an automatic backdrop rectangle.
    pub fn image_layer_with_role(
        &mut self,
        url: &str,
        role: ImageRole,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) {
        self.mount_image_node(url, role, x, y, w, h, r, role.policy().contain, None, None);
    }

    pub fn image_layer(&mut self, url: &str, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let role = if url.starts_with("emote:") {
            ImageRole::Emote
        } else {
            ImageRole::Cover
        };
        self.image_layer_with_role(url, role, x, y, w, h, r);
    }

    pub fn image(&mut self, url: &str, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let role = if url.starts_with("emote:") {
            ImageRole::Emote
        } else {
            ImageRole::Photo
        };
        let mut spec = ImageSpec::new(url, role, x, y, w, h, r);
        if role == ImageRole::Photo && r * 2. < w.min(h) {
            spec.backdrop = Some(self.p.soft);
        }
        self.image_view(spec);
    }

    pub fn avatar_image(&mut self, url: &str, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.image_layer_with_role(url, ImageRole::Avatar, x, y, w, h, r);
    }

    pub fn emote_image(&mut self, url: &str, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.image_layer_with_role(url, ImageRole::Emote, x, y, w, h, r);
    }

    pub fn scrub_image(&mut self, url: &str, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.image_view(
            ImageSpec::new(url, ImageRole::Scrub, x, y, w, h, r).with_backdrop(self.p.soft),
        );
    }

    pub fn decorated_cover(&mut self, card: &Card, rect: Rect, radius: f32, decor: CoverDecor) {
        let (x, y, w, h) = (rect.left, rect.top, rect.width(), rect.height());
        let index = self.scene.images.len();
        self.cover(card, x, y, w, h, radius);
        let Some(image) = self.scene.images.get_mut(index) else {
            return;
        };
        let decor = Rc::new(decor);
        image.decor = Some(decor.clone());
        // The same press parent owns both the image and all its decorations.
        let original = self.parent;
        let (x, y) = if let Ok(Some(parent)) = self.engine.parent(image.node)
            && parent != original
        {
            self.parent = parent;
            (0., 0.)
        } else {
            (x, y)
        };
        self.paint(x, y, w, h, |c| decor.draw(c, w, h, radius, 1.));
        self.parent = original;
    }
    pub fn cover(&mut self, card: &Card, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let press_scale = matches!(card.action, Action::Go(_) | Action::Replace(_));
        self.image_view(
            ImageSpec::new(&card.cover, ImageRole::Cover, x, y, w, h, r)
                .with_card(card.clone())
                .with_press_scale(press_scale),
        );
    }
    pub fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, action: Action) {
        if w <= 0. || h <= 0. {
            return;
        }
        self.context_hit(Rect::from_xywh(x, y, w, h), action, None)
    }
    pub fn context_hit(&mut self, rect: Rect, action: Action, menu: Option<Action>) {
        let node = self.visual(
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            VisualSpec::default(),
        );
        if let Some(menu) = menu {
            self.scene.context_actions.insert(node, menu);
        }
        if action != Action::None {
            self.scene.order.push(node)
        }
        self.scene.actions.insert(node, action);
    }
    pub fn slider(&mut self, x: f32, y: f32, w: f32, h: f32, f: impl Fn(f32) -> Action + 'static) {
        if w <= 0. || h <= 0. {
            return;
        }
        let id = self.visual(x, y, w, h, VisualSpec::default());
        self.scene.actions.insert(id, Action::None);
        self.scene.sliders.insert(id, Rc::new(f));
    }
    pub fn rail_offset(&mut self, id: &'static str, desired: f32, total: f32, view: f32) -> f32 {
        let value = self.offsets.entry(id).or_insert([desired, 0.]);
        value[0] = value[0].clamp(0., (total - view).max(0.));
        value[0]
    }
    pub fn hscroll(
        &mut self,
        id: &'static str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        build: impl FnOnce(&mut Self) -> f32,
    ) {
        self.lane(id, x, y, w, h, LaneLayout::Horizontal, build)
    }
    pub fn scroll(
        &mut self,
        id: &'static str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        build: impl FnOnce(&mut Self) -> f32,
    ) {
        self.lane(id, x, y, w, h, LaneLayout::Vertical, build)
    }
    pub fn lane(
        &mut self,
        id: &'static str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        layout: LaneLayout,
        build: impl FnOnce(&mut Self) -> f32,
    ) {
        self.build_lane(id, x, y, w, h, layout, None, build)
    }
    /// An attachment may opt into retention when its complete paint and
    /// binding inputs are explicit and it owns no time-varying resources.
    pub(crate) fn static_widget(
        &mut self,
        parent: NodeId,
        inputs: Value,
        draw: impl FnOnce(&mut Self) -> f32,
    ) -> f32 {
        if let Some(old) = self.scene.static_widgets.get_mut(&parent)
            && old.inputs == inputs
        {
            old.painted = true;
            self.scene.order.extend_from_slice(&old.order);
            return old.height;
        }
        if let Err(e) = self.scene.release_widget(self.engine, parent) {
            self.scene.error = Some(e);
            return 0.;
        }
        let previous = self.parent;
        self.parent = self.scene.layer(self.engine, parent, self.w, self.h);
        let bindings = std::mem::take(&mut self.scene.actions);
        let order = self.scene.order.len();
        let height = draw(self);
        let actions = std::mem::replace(&mut self.scene.actions, bindings);
        self.scene.actions.extend(actions.clone());
        let roots = self.scene.layers.remove(&parent).unwrap_or_default();
        self.scene.static_widgets.insert(
            parent,
            crate::scene::StaticWidget {
                painted: true,
                roots,
                actions,
                order: self.scene.order[order..].to_vec(),
                inputs,
                height,
            },
        );
        self.parent = previous;
        height
    }
    pub(crate) fn mounted_lane(
        &mut self,
        view: &crate::bindings::view::Mounted,
        height: f32,
        build: impl FnOnce(&mut Self) -> f32,
    ) {
        self.build_lane(
            "page",
            0.,
            0.,
            self.w,
            height,
            LaneLayout::Vertical,
            Some(view),
            build,
        )
    }
    pub(crate) fn reading_lane(
        &mut self,
        id: &'static str,
        view: &crate::bindings::view::Mounted,
        [x, y, w, h]: [f32; 4],
        draw: impl FnOnce(&mut Self) -> f32,
    ) {
        self.build_lane(id, x, y, w, h, LaneLayout::Vertical, Some(view), draw)
    }
    fn build_lane(
        &mut self,
        id: &'static str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        layout: LaneLayout,
        mounted: Option<&crate::bindings::view::Mounted>,
        build: impl FnOnce(&mut Self) -> f32,
    ) {
        if w <= 0. || h <= 0. {
            return;
        }
        let (horizontal, image_margin) = match layout {
            LaneLayout::Vertical => (false, None),
            LaneLayout::Horizontal => (true, None),
            LaneLayout::ImageGrid { row_height } => (false, Some(row_height)),
            LaneLayout::IconStrip => (true, Some(0.)),
        };
        let old = self.parent;
        let (node, slot) = if let Some(v) = mounted {
            let Some(node) = (if id == "page" {
                Some(v.viewport)
            } else {
                v.outlets.get("readingViewport").copied()
            }) else {
                self.scene.error = Some(anyhow::anyhow!("missing mounted scroll area"));
                return;
            };
            (node, v.offset)
        } else {
            let slot = self.engine.create_slot([0f32; 2]);
            let node = self.visual(
                x,
                y,
                w,
                h,
                VisualSpec {
                    scroll: Some(slot),
                    clip: ClipScope::Children,
                    ..Default::default()
                },
            );
            (node, slot)
        };
        self.parent = node;
        let mouse = self.mouse;
        let [dx, dy] = self.offsets.get(id).copied().unwrap_or_default();
        self.mouse = mouse
            .filter(|&(a, b)| a >= x && a < x + w && b >= y && b < y + h)
            .map(|(a, b)| (a - x + dx, b - y + dy));
        let window = self.window;
        self.window = if horizontal {
            window.map(|(id, top, vh)| (id, top - y, vh))
        } else {
            Some((id, dy, h))
        };
        let first_image = self.scene.images.len();
        let len = build(self).max(0.);
        // A nested horizontal rail uses local coordinates for culling, but
        // remount decisions must compare the vertical lane's own offset.
        if !horizontal && let Some(origin) = self.scene.windows.get_mut().get_mut(id) {
            // A measured sticky header may restore the destination's own
            // offset while the list is being built.
            *origin = (self.offsets.get(id).map_or(dy, |pos| pos[1]), h);
        }
        // Only the main vertical card list can snap. Exclude mixed content,
        // horizontal strips, editor rows and every other scroll surface.
        let images = &self.scene.images[first_image..];
        let card_feed = !horizontal
            && id == "page"
            && !images.is_empty()
            && images.iter().all(|i| {
                i.preview.is_some()
                    && self
                        .engine
                        .parent(i.node)
                        .ok()
                        .flatten()
                        .is_some_and(|parent| {
                            parent == node
                                || mounted.is_some_and(|v| {
                                    self.engine
                                        .parent(parent)
                                        .ok()
                                        .flatten()
                                        .is_some_and(|p| v.children.contains(&p))
                                })
                        })
            });
        self.window = window;
        self.mouse = mouse;
        self.parent = old;
        let mut state = self
            .scene
            .momentum
            .remove(id)
            .unwrap_or_else(|| new_scroll(horizontal));
        let bound = if horizontal { [len, h] } else { [w, len] };
        let pos = self.offsets.get(id).copied().unwrap_or_default();
        if let Err(e) = state
            .set_bounds([w, h], bound)
            .and_then(|_| {
                if state.offset() != pos {
                    state.jump_to(pos)
                } else {
                    Ok(())
                }
            })
            .and_then(|_| state.sync_slot(self.engine, slot))
        {
            self.scene.error = Some(e.into())
        }
        self.scene.lanes.insert(
            id,
            Lane {
                node,
                state,
                slot,
                horizontal,
                card_feed,
                borrowed_slot: mounted.is_some(),
                image_window: image_margin
                    .map(|margin| (first_image..self.scene.images.len(), margin)),
            },
        );
    }
    pub fn buttons(&mut self, buttons: &[Button], x: f32, y: f32, w: f32) -> f32 {
        let (mut dx, mut dy) = (0., 0.);
        let h = if self.w <= 600. { 44. } else { 36. };
        for b in buttons {
            let bw = (self.measure(&b.label, 13., b.active) + 30.).ceil().min(w);
            if dx > 0. && dx + bw > w {
                dx = 0.;
                dy += h + 8.;
            }
            self.rect(
                x + dx,
                y + dy,
                bw,
                h,
                h / 2.,
                if b.active { self.p.cta } else { self.p.surface },
            );
            if !b.active {
                self.border(x + dx, y + dy, bw, h, h / 2., self.p.line)
            }
            self.center(
                &b.label,
                x + dx + 6.,
                y + dy,
                bw - 12.,
                h,
                13.,
                b.active,
                if b.active { self.p.on_cta } else { self.p.ink },
            );
            self.hit(x + dx, y + dy, bw, h, b.action.clone());
            dx += bw + 8.;
        }
        if buttons.is_empty() { 0. } else { dy + h }
    }
    pub fn block(&mut self, b: &Block, x: f32, y: f32, w: f32) -> f32 {
        let p = self.p;
        match b {
            Block::Grid(cards) => tiles::grid(self, cards, x, y, w),
            Block::Section(s) => self.text(s, x, y + 6., w, 16., true, p.ink, 2) + 18.,
            Block::Text(s) => self.text(s, x, y, w, 14., false, p.secondary, 0) + 14.,
            Block::Buttons(btns) => self.buttons(btns, x, y, w) + 14.,
            Block::Qr(url) => {
                let d = w.min(168.);
                self.image_view(ImageSpec::new(
                    url,
                    ImageRole::Qr,
                    x + (w - d) / 2.,
                    y,
                    d,
                    d,
                    0.,
                ));
                d
            }
            Block::Empty(s) => {
                self.center(s, x, y, w, 108., 14., false, p.muted);
                116.
            }
            Block::Row {
                title,
                meta,
                image,
                action,
                buttons,
            } => {
                let iw = if image.is_empty() { 0. } else { 74. };
                if iw > 0. {
                    self.image(image, x, y + 9., 62., 52., 8.);
                }
                let tw = w - iw;
                let mut dh = self.text(title, x + iw, y + 8., tw, 14., true, p.ink, 3) + 8.;
                if !meta.is_empty() {
                    dh += self.text(meta, x + iw, y + dh + 4., tw, 13., false, p.muted, 3) + 4.
                }
                dh = (dh + 8.).max(if iw > 0. { 70. } else { 44. });
                if *action != Action::None {
                    self.hit(x, y, w, dh, action.clone())
                }
                if !buttons.is_empty() {
                    dh += self.buttons(buttons, x + iw, y + dh, tw) + 10.;
                }
                self.rect(x, y + dh, w, 1., 0., p.line);
                dh + 8.
            }
            Block::Hero(card) => {
                let h = (w * 9. / 16.).min(self.h * 0.65);
                self.cover(card, x, y, w, h, 12.);
                self.hit(x, y, w, h, card.action.clone());
                h + self.text(&card.title, x, y + h + 12., w, 18., true, p.ink, 3) + 26.
            }
        }
    }
    pub fn field(&mut self, x: f32, y: f32, w: f32, h: f32, placeholder: &str, size: f32) {
        // Place the native Android editable at the actual transformed LIM node.
        // The native view owns shaping, caret, selection handles, scrolling and composition.
        if self.scene.show_field {
            let node = self.visual(
                x,
                y,
                w,
                h,
                VisualSpec {
                    hit: HitMode::IgnoreSubtree,
                    ..Default::default()
                },
            );
            self.scene.field = Some((
                node,
                size,
                self.p.ink,
                self.p.tertiary,
                placeholder.to_owned(),
            ));
            return;
        }
        let t = self.draft;
        let mut cursor = self.cursor.min(t.len());
        while !t.is_char_boundary(cursor) {
            cursor -= 1
        }
        let prefix = &t[..cursor];
        let input = format!("{prefix}{}{}", self.preedit, &t[cursor..]);
        let advance = self.measure(prefix, size, false) + self.measure(self.preedit, size, false);
        let dx = (advance - w + 4.).max(0.);
        let fonts = self.fonts.clone();
        let p = self.p;
        let on = self.editing;
        let all = self.select_all;
        self.paint(x, y, w, h, |c| {
            c.clip_rect(Rect::from_wh(w, h), sk::ClipOp::Intersect, false);
            if all && on {
                c.draw_rect(Rect::from_xywh(0., h / 2. - 12., w, 24.), &fill(p.strong));
            }
            let mut line = paragraph(
                &fonts,
                if input.is_empty() {
                    placeholder
                } else {
                    &input
                },
                size,
                false,
                if input.is_empty() { p.tertiary } else { p.ink },
                1,
                false,
            );
            if let Ok(pic) = line.layout_and_record(100000.) {
                c.draw_picture(
                    pic,
                    Some(&sk::Matrix::translate((
                        -dx,
                        (h - line.paragraph().height()) / 2.,
                    ))),
                    None,
                );
            }
            if on {
                c.draw_rect(
                    Rect::from_xywh(advance - dx, h / 2. - 10., 1.4, 20.),
                    &fill(p.ink),
                );
            }
        });
    }
    pub fn search_input(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let p = self.p;
        crate::glass::search_plate(self, Rect::from_xywh(x, y, w, h), !p.dark);
        crate::controls::layer(self, Some(self.scene.search_shift), None, true, |ui| {
            ui.hit(x, y, w, h, Action::Run("ui.focus", Value::Null));
        });
        crate::controls::layer(
            self,
            Some(self.scene.search_icon_shift),
            None,
            false,
            |ui| {
                ui.icon("search", x + 16., y + (h - 20.) / 2., 20., p.ink);
            },
        );
        let clear = !self.draft.is_empty();
        let submit = clear && self.editing;
        let trailing = crate::search_ui::trailing(clear, self.editing);
        crate::controls::layer(
            self,
            Some(self.scene.search_text_shift),
            Some(self.scene.search_chrome_alpha),
            true,
            |ui| {
                ui.field(
                    x + 44.,
                    y,
                    (w - 44. - trailing).max(1.),
                    h,
                    "搜索视频、UP 主或粘贴链接",
                    16.,
                );
            },
        );
        if clear || submit {
            crate::controls::layer(
                self,
                Some(self.scene.search_shift),
                Some(self.scene.search_chrome_alpha),
                true,
                |ui| {
                    if clear {
                        ui.icon(
                            "close",
                            x + w - trailing + 14.,
                            y + h / 2. - 8.,
                            16.,
                            p.muted,
                        );
                        ui.hit(
                            x + w - trailing,
                            y,
                            44.,
                            h,
                            Action::Run("ui.clear", Value::Null),
                        );
                    }
                    if submit {
                        ui.icon("arrow-right", x + w - 34., y + h / 2. - 10., 20., p.ink);
                        ui.hit(
                            x + w - 44.,
                            y,
                            44.,
                            h,
                            Action::Run("ui.submit", Value::Null),
                        );
                    }
                },
            );
        }
    }
}
/// The small CSS shadow appears around many different panel sizes. Retain
/// only a tiny, premultiplied nine-patch for each corner radius. Blurring
/// each full-resolution panel at GPU submission can stall a cold transition.
/// The center is covered by an opaque panel. Very small pills use Skia's
/// ordinary blur so opposing corners never overlap in the stretched region.
#[cfg(any(target_os = "android", test))]
pub fn panel_shadow(c: &sk::Canvas, bounds: Rect, radius: f32, dark: bool) -> bool {
    const SCALE: f32 = 2.;
    const PAD: f32 = 5.;
    if !(0.0..=24.).contains(&radius) || bounds.width().min(bounds.height()) < radius * 2. + 10. {
        return false;
    }
    let edge = ((radius + PAD * 2.) * SCALE).ceil() as i32;
    let side = edge * 2 + 4;
    thread_local! {
        static TILES: std::cell::RefCell<Vec<(f32,bool,sk::Image)>> = const {std::cell::RefCell::new(Vec::new())};
    }
    let image = TILES.with_borrow_mut(|tiles| {
        if let Some((_, _, image)) = tiles.iter().find(|(r, d, _)| *r == radius && *d == dark) {
            return Some(image.clone());
        }
        let mut surface = sk::surfaces::raster_n32_premul((side, side))?;
        let canvas = surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        canvas.scale((SCALE, SCALE));
        let panel = Rect::from_wh(side as f32 / SCALE, side as f32 / SCALE).with_inset((PAD, PAD));
        let layer = |sigma, color| {
            let mut paint = fill(color);
            paint.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, sigma, true));
            canvas.draw_round_rect(panel, radius, radius, &paint);
        };
        if dark {
            layer(1., Color::BLACK.with_a(71));
        } else {
            layer(1.5, Color::from_argb(10, 15, 23, 42));
            layer(0.5, Color::from_argb(5, 15, 23, 42));
        }
        let image = surface.image_snapshot();
        if tiles.len() == 12 {
            tiles.remove(0);
        }
        tiles.push((radius, dark, image.clone()));
        Some(image)
    });
    let Some(image) = image else { return false };
    let center = sk::IRect::new(edge, edge, edge + 4, edge + 4);
    let outer = bounds.with_outset((PAD, PAD));
    let destination = Rect::from_xywh(0., 0., outer.width() * SCALE, outer.height() * SCALE);
    c.save();
    c.translate((outer.left, outer.top));
    c.scale((1. / SCALE, 1. / SCALE));
    c.draw_image_nine(&image, center, destination, sk::FilterMode::Linear, None);
    c.restore();
    true
}
