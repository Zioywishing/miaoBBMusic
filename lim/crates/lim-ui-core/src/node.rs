use skia_safe::{self as sk, Contains};
use smallvec::SmallVec;

use crate::error::{EngineError, ResolveError};
use crate::slots::{
    BindingEffects, Dependency, Prop, Reactive, ResolveCtx, ResolvedValue, Slot, SlotStore,
};
use crate::types::{BindingId, BoundsPolicy, Extent, NodeDirtyFlags, NodeId, ViewportId};

/// Compact hot structural tree entry (zero `Arc`, zero DOM sibling pointers, zero anchor bloat).
pub(crate) struct LayoutNode {
    pub viewport: ViewportId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub dirty: NodeDirtyFlags,
}

impl LayoutNode {
    pub fn new(viewport: ViewportId) -> Self {
        Self {
            viewport,
            parent: None,
            children: Vec::new(),
            dirty: NodeDirtyFlags::LAYOUT | NodeDirtyFlags::VISUAL_BOUNDS,
        }
    }
}

/// Native Skia node shape serving painting, clipping, backdrop, and hit testing from one source.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum NodeShape {
    /// Adapts automatically to the node's resolved Taffy layout border box `[0, 0, w, h]`.
    #[default]
    SelfBox,
    /// Rounded rectangle resolved against the node's own Taffy layout box `[0, 0, w, h]`,
    /// with optional uniform inward inset (e.g. `0.5` for crisp inner strokes).
    SelfRRect {
        /// Corner radii in Skia order: `[top_left, top_right, bottom_right, bottom_left]`.
        radii: [sk::Vector; 4],
        /// Non-negative uniform inset shrinking `[0, 0, w, h]` and corner radii inward.
        inset: f32,
    },
    Rect(sk::Rect),
    RRect(sk::RRect),
    Path(sk::Path),
}

/// Resolves a [`NodeShape::SelfRRect`] against a node's layout box `[0, 0, w, h]`.
///
/// This is the single source of truth shared by layout bounds, painting, clipping,
/// hit testing, and static clip analysis. Returns `None` when `self_size` has non-finite
/// or non-positive dimensions, `inset` is non-finite, or the inset collapses either axis
/// to `<= 0.0`.
pub fn resolve_self_rrect(
    self_size: sk::Size,
    radii: [sk::Vector; 4],
    inset: f32,
) -> Option<sk::RRect> {
    if !self_size.width.is_finite()
        || !self_size.height.is_finite()
        || self_size.width <= 0.0
        || self_size.height <= 0.0
        || !inset.is_finite()
    {
        return None;
    }
    let inset = inset.max(0.0);
    let inner_w = self_size.width - 2.0 * inset;
    let inner_h = self_size.height - 2.0 * inset;
    if !inner_w.is_finite() || !inner_h.is_finite() || inner_w <= 0.0 || inner_h <= 0.0 {
        return None;
    }
    let rect = sk::Rect::from_xywh(inset, inset, inner_w, inner_h);
    let max_r = inner_w.min(inner_h) * 0.5;
    let clamp_axis = |r: f32| -> f32 {
        if !r.is_finite() {
            0.0
        } else {
            (r.max(0.0) - inset).clamp(0.0, max_r)
        }
    };
    let corners = [
        sk::Vector::new(clamp_axis(radii[0].x), clamp_axis(radii[0].y)),
        sk::Vector::new(clamp_axis(radii[1].x), clamp_axis(radii[1].y)),
        sk::Vector::new(clamp_axis(radii[2].x), clamp_axis(radii[2].y)),
        sk::Vector::new(clamp_axis(radii[3].x), clamp_axis(radii[3].y)),
    ];
    Some(sk::RRect::new_rect_radii(rect, &corners))
}

impl NodeShape {
    /// Creates a [`NodeShape::SelfRRect`] with uniform corner radius `radius` and zero inset.
    pub fn self_rrect_uniform(radius: f32) -> Self {
        Self::self_rrect_inset([sk::Vector::new(radius, radius); 4], 0.0)
    }

    /// Creates a [`NodeShape::SelfRRect`] with explicit per-corner `radii` and zero inset.
    pub fn self_rrect_radii(radii: [sk::Vector; 4]) -> Self {
        Self::self_rrect_inset(radii, 0.0)
    }

    /// Creates a [`NodeShape::SelfRRect`] with explicit per-corner `radii` and inward `inset`.
    pub fn self_rrect_inset(radii: [sk::Vector; 4], inset: f32) -> Self {
        Self::SelfRRect { radii, inset }
    }

    /// Conservative local geometric bounds of this shape given `self_size`.
    /// Respects inverse-filled `skia_safe::Path` (returns `Extent::Unbounded`).
    pub(crate) fn local_extent(&self, self_size: sk::Size) -> Extent {
        match self {
            Self::SelfBox => Extent::from_rect(sk::Rect::from_wh(self_size.width, self_size.height)),
            Self::SelfRRect { radii, inset } => match resolve_self_rrect(self_size, *radii, *inset)
            {
                Some(rr) => Extent::from_rect(*rr.bounds()),
                None => Extent::Empty,
            },
            Self::Rect(r) => Extent::from_rect(*r),
            Self::RRect(rr) => Extent::from_rect(*rr.bounds()),
            Self::Path(p) => {
                if p.is_inverse_fill_type() {
                    Extent::Unbounded
                } else {
                    Extent::from_rect(*p.bounds())
                }
            }
        }
    }

    /// Tests whether `local_pt` falls inside this shape using native Skia geometry semantics.
    pub(crate) fn contains_point(&self, self_size: sk::Size, local_pt: sk::Point) -> bool {
        match self {
            Self::SelfBox => {
                let r = sk::Rect::from_wh(self_size.width, self_size.height);
                r.contains(local_pt)
            }
            Self::SelfRRect { radii, inset } => match resolve_self_rrect(self_size, *radii, *inset)
            {
                Some(rr) => rr.contains_point(local_pt),
                None => false,
            },
            Self::Rect(r) => r.contains(local_pt),
            Self::RRect(rr) => rr.contains_point(local_pt),
            Self::Path(p) => p.contains(local_pt),
        }
    }
}

/// Controls which layers of a node are clipped by `VisualSpec::shape`.
/// `overlay` ops always render outside clipping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClipScope {
    #[default]
    None,
    Content,
    Children,
    ContentAndChildren,
}

impl ClipScope {
    #[inline]
    pub fn clips_content(self) -> bool {
        matches!(self, Self::Content | Self::ContentAndChildren)
    }

    #[inline]
    pub fn clips_children(self) -> bool {
        matches!(self, Self::Children | Self::ContentAndChildren)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HitMode {
    #[default]
    Auto,
    PassThroughSelf,
    IgnoreSubtree,
}

/// Explicit visual reparenting + optional live anchor coordinate tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Portal {
    pub target: NodeId,
    pub anchor: Option<NodeId>,
}

/// Static Skia image or reactive image slot (for video/camera/async external frames).
#[derive(Debug, Clone)]
pub enum ImageSource {
    Static(sk::Image),
    Slot(Slot<Option<sk::Image>>),
}

/// Escape hatch for direct native Skia Canvas drawing.
///
/// Contract (zero Release babysitting):
/// - Implementations MUST keep the Skia Canvas save count, clip stack, and transform matrix
///   balanced across `draw()` (verified with `debug_assert_eq!` in debug builds only).
/// - To opt into culling and localized damage, supply an explicit `BoundsPolicy::Envelope` on
///   `DrawOp::Custom::bounds`; `BoundsPolicy::Auto` conservatively treats custom draws as
///   `Unbounded`.
pub trait NativeDraw {
    fn draw(&self, canvas: &sk::Canvas);
}

/// Native Skia drawing primitives — zero second-tier material/filter DSL.
pub enum DrawOp {
    /// Draws a shape (`None` uses the node's own resolved `VisualSpec::shape`) with a native Skia `Paint`.
    Shape {
        geometry: Option<Reactive<NodeShape>>,
        paint: Reactive<sk::Paint>,
        bounds: BoundsPolicy,
    },
    /// Draws a native Skia `Image` (static or reactive `Slot<Option<Image>>`) with full native
    /// `src_rect`, `dst` (`None` = node `SelfBox`), `SamplingOptions`, and optional `Paint`.
    Image {
        image: ImageSource,
        src: Option<(sk::Rect, sk::canvas::SrcRectConstraint)>,
        dst: Option<Reactive<sk::Rect>>,
        sampling: sk::SamplingOptions,
        paint: Option<Reactive<sk::Paint>>,
        bounds: BoundsPolicy,
    },
    /// Replays a native `skia_safe::Picture` with optional local matrix and layer paint.
    /// `bounds` declares visual coverage for culling/damage without imposing an implicit clip.
    Picture {
        picture: Reactive<sk::Picture>,
        matrix: Option<Prop<sk::Matrix>>,
        paint: Option<Reactive<sk::Paint>>,
        bounds: BoundsPolicy,
    },
    /// Short-lived backdrop filter layer clipped to `VisualSpec::shape` without pulling child nodes
    /// into an offscreen FBO. Follow with a `DrawOp::Shape` if tinting is desired.
    Backdrop {
        filter: Reactive<sk::ImageFilter>,
        tile_mode: sk::TileMode,
        bounds: BoundsPolicy,
    },
    /// Direct native Skia Canvas draw hook (e.g. external `Paragraph` adapter).
    Custom {
        draw: Box<dyn NativeDraw>,
        bounds: BoundsPolicy,
    },
}

/// Owned descriptor mirroring native `skia_safe::canvas::SaveLayerRec` plus high-frequency
/// `opacity: Prop<f32>`.
///
/// Three concepts remain strictly separated:
/// - `bounds_hint`: native `SaveLayerRec::bounds` allocation hint (never forces an outer clip).
/// - `bounds`: optimization contract for culling/damage propagation.
/// - actual clipping: controlled strictly by `VisualSpec::clip` (`ClipScope`).
pub struct SaveLayerSpec {
    pub opacity: Prop<f32>,
    pub paint: Option<Reactive<sk::Paint>>,
    pub backdrop: Option<Reactive<sk::ImageFilter>>,
    pub backdrop_tile_mode: sk::TileMode,
    pub color_space: Option<sk::ColorSpace>,
    pub flags: sk::canvas::SaveLayerFlags,
    pub bounds_hint: Option<sk::Rect>,
    pub bounds: BoundsPolicy,
}

impl Default for SaveLayerSpec {
    fn default() -> Self {
        Self {
            opacity: Prop::Static(1.0),
            paint: None,
            backdrop: None,
            backdrop_tile_mode: sk::TileMode::Clamp,
            color_space: None,
            flags: sk::canvas::SaveLayerFlags::empty(),
            bounds_hint: None,
            bounds: BoundsPolicy::Auto,
        }
    }
}

impl SaveLayerSpec {
    pub fn alpha_only(opacity: Prop<f32>) -> Self {
        Self {
            opacity,
            ..Default::default()
        }
    }

    /// True when this layer only applies group alpha via `SrcOver` with no custom paint,
    /// backdrop, color space, or special save-layer flags.
    pub fn is_alpha_only(&self) -> bool {
        self.paint.is_none()
            && self.backdrop.is_none()
            && self.color_space.is_none()
            && self.flags.is_empty()
    }
}

/// Cold visual declaration table entry — pure native Skia primitives + reactive slots.
pub struct VisualSpec {
    pub shape: Reactive<NodeShape>,
    pub clip: ClipScope,
    pub hit: HitMode,
    pub transform: Prop<sk::Matrix>,
    pub transform_bounds: BoundsPolicy,
    pub scroll: Option<Slot<[f32; 2]>>,
    pub layer: Option<SaveLayerSpec>,
    pub z_index: i32,
    pub portal: Option<Portal>,
    pub underlay: Vec<DrawOp>,
    pub content: Vec<DrawOp>,
    pub overlay: Vec<DrawOp>,
}

impl Default for VisualSpec {
    fn default() -> Self {
        Self {
            shape: Reactive::Static(NodeShape::SelfBox),
            clip: ClipScope::None,
            hit: HitMode::Auto,
            transform: Prop::Static(sk::Matrix::new_identity()),
            transform_bounds: BoundsPolicy::Auto,
            scroll: None,
            layer: None,
            z_index: 0,
            portal: None,
            underlay: Vec::new(),
            content: Vec::new(),
            overlay: Vec::new(),
        }
    }
}

/// Draw op phase within a node's `VisualSpec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OpStage {
    Underlay,
    Content,
    Overlay,
}

impl VisualSpec {
    #[inline]
    pub(crate) fn ops(&self, stage: OpStage) -> &[DrawOp] {
        match stage {
            OpStage::Underlay => &self.underlay,
            OpStage::Content => &self.content,
            OpStage::Overlay => &self.overlay,
        }
    }
}

/// Identifies the exact field inside a node's `VisualSpec` associated with a `BindingId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BindingTarget {
    NodeShape,
    Transform,
    Scroll,
    LayerOpacity,
    LayerPaint,
    LayerBackdrop,
    OpShapeGeometry { stage: OpStage, index: usize },
    OpShapePaint { stage: OpStage, index: usize },
    OpImageSource { stage: OpStage, index: usize },
    OpImageDst { stage: OpStage, index: usize },
    OpImagePaint { stage: OpStage, index: usize },
    OpPicture { stage: OpStage, index: usize },
    OpPictureMatrix { stage: OpStage, index: usize },
    OpPicturePaint { stage: OpStage, index: usize },
    OpBackdropFilter { stage: OpStage, index: usize },
}

impl BindingTarget {
    /// Returns `true` for `Reactive::Dynamic` targets whose resolved Skia object is stored in
    /// `SlotStore::resolved_cache`, and `false` for direct `Prop::Slot` / `ImageSource::Slot`
    /// targets that read straight from `SlotStore::entries`.
    #[inline]
    pub(crate) fn uses_cache(self) -> bool {
        !matches!(
            self,
            Self::Transform
                | Self::Scroll
                | Self::LayerOpacity
                | Self::OpImageSource { .. }
                | Self::OpPictureMatrix { .. }
        )
    }

    /// Evaluates a `Reactive::Dynamic` field in `visual` using `ctx`.
    /// Returns `Ok(None)` for direct `Prop::Slot` / `ImageSource::Slot` targets whose live value
    /// lives directly inside `SlotStore` rather than `ResolvedCache`.
    pub(crate) fn resolve(
        self,
        visual: &VisualSpec,
        ctx: &ResolveCtx<'_>,
    ) -> Result<Option<ResolvedValue>, ResolveError> {
        match self {
            Self::NodeShape => match &visual.shape {
                Reactive::Dynamic { resolve, .. } => Ok(Some(ResolvedValue::Shape(resolve(ctx)?))),
                Reactive::Static(_) => Ok(None),
            },
            Self::Transform
            | Self::Scroll
            | Self::LayerOpacity
            | Self::OpImageSource { .. }
            | Self::OpPictureMatrix { .. } => Ok(None),
            Self::LayerPaint => match visual.layer.as_ref().and_then(|l| l.paint.as_ref()) {
                Some(Reactive::Dynamic { resolve, .. }) => {
                    Ok(Some(ResolvedValue::Paint(resolve(ctx)?)))
                }
                _ => Ok(None),
            },
            Self::LayerBackdrop => match visual.layer.as_ref().and_then(|l| l.backdrop.as_ref()) {
                Some(Reactive::Dynamic { resolve, .. }) => {
                    Ok(Some(ResolvedValue::ImageFilter(resolve(ctx)?)))
                }
                _ => Ok(None),
            },
            Self::OpShapeGeometry { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Shape {
                    geometry: Some(Reactive::Dynamic { resolve, .. }),
                    ..
                }) => Ok(Some(ResolvedValue::Shape(resolve(ctx)?))),
                _ => Ok(None),
            },
            Self::OpShapePaint { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Shape {
                    paint: Reactive::Dynamic { resolve, .. },
                    ..
                }) => Ok(Some(ResolvedValue::Paint(resolve(ctx)?))),
                _ => Ok(None),
            },
            Self::OpImageDst { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Image {
                    dst: Some(Reactive::Dynamic { resolve, .. }),
                    ..
                }) => Ok(Some(ResolvedValue::Rect(resolve(ctx)?))),
                _ => Ok(None),
            },
            Self::OpImagePaint { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Image {
                    paint: Some(Reactive::Dynamic { resolve, .. }),
                    ..
                }) => Ok(Some(ResolvedValue::Paint(resolve(ctx)?))),
                _ => Ok(None),
            },
            Self::OpPicture { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Picture {
                    picture: Reactive::Dynamic { resolve, .. },
                    ..
                }) => Ok(Some(ResolvedValue::Picture(resolve(ctx)?))),
                _ => Ok(None),
            },
            Self::OpPicturePaint { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Picture {
                    paint: Some(Reactive::Dynamic { resolve, .. }),
                    ..
                }) => Ok(Some(ResolvedValue::Paint(resolve(ctx)?))),
                _ => Ok(None),
            },
            Self::OpBackdropFilter { stage, index } => match visual.ops(stage).get(index) {
                Some(DrawOp::Backdrop {
                    filter: Reactive::Dynamic { resolve, .. },
                    ..
                }) => Ok(Some(ResolvedValue::ImageFilter(resolve(ctx)?))),
                _ => Ok(None),
            },
        }
    }
}

/// Per-node index of registered `BindingId`s owned by the kernel (never exposed on `VisualSpec`).
#[derive(Debug, Default)]
pub(crate) struct NodeBindings {
    pub ids: SmallVec<[(BindingTarget, BindingId); 4]>,
}

impl NodeBindings {
    pub fn find(&self, target: BindingTarget) -> Option<BindingId> {
        self.ids
            .iter()
            .find_map(|&(t, id)| (t == target).then_some(id))
    }

    pub fn unregister_all(&mut self, store: &mut SlotStore) {
        for (_, id) in self.ids.drain(..) {
            store.unregister_binding(id);
        }
    }
}

/// Atomically registers every dynamic slot / `Reactive::Dynamic` dependency in `visual` into `store`.
/// Rolls back all newly created bindings if any dependency validation fails.
pub(crate) fn register_visual_bindings(
    node: NodeId,
    visual: &VisualSpec,
    store: &mut SlotStore,
) -> Result<NodeBindings, EngineError> {
    let mut out = NodeBindings::default();

    let mut reg = |target: BindingTarget,
                   effects: BindingEffects,
                   deps: &[Dependency]|
     -> Result<(), EngineError> {
        match store.register_binding(node, target, effects, deps) {
            Ok(id) => {
                out.ids.push((target, id));
                Ok(())
            }
            Err(err) => {
                out.unregister_all(store);
                Err(err)
            }
        }
    };

    if let Reactive::Dynamic { deps, .. } = &visual.shape {
        reg(
            BindingTarget::NodeShape,
            BindingEffects::LOCAL_BOUNDS
                | BindingEffects::HIT_GEOMETRY
                | BindingEffects::MATERIAL
                | BindingEffects::BACKDROP,
            deps,
        )?;
    }
    if let Prop::Slot(s) = visual.transform {
        reg(
            BindingTarget::Transform,
            BindingEffects::TRANSFORM | BindingEffects::HIT_GEOMETRY,
            &[s.into()],
        )?;
    }
    if let Some(s) = visual.scroll {
        reg(
            BindingTarget::Scroll,
            BindingEffects::SCROLL | BindingEffects::HIT_GEOMETRY,
            &[s.into()],
        )?;
    }
    if let Some(layer) = &visual.layer {
        if let Prop::Slot(s) = layer.opacity {
            reg(
                BindingTarget::LayerOpacity,
                BindingEffects::COMPOSITING | BindingEffects::MATERIAL,
                &[s.into()],
            )?;
        }
        if let Some(Reactive::Dynamic { deps, .. }) = &layer.paint {
            reg(
                BindingTarget::LayerPaint,
                BindingEffects::COMPOSITING | BindingEffects::FILTER | BindingEffects::LOCAL_BOUNDS,
                deps,
            )?;
        }
        if let Some(Reactive::Dynamic { deps, .. }) = &layer.backdrop {
            reg(
                BindingTarget::LayerBackdrop,
                BindingEffects::BACKDROP | BindingEffects::FILTER | BindingEffects::LOCAL_BOUNDS,
                deps,
            )?;
        }
    }

    for (stage, ops) in [
        (OpStage::Underlay, visual.underlay.as_slice()),
        (OpStage::Content, visual.content.as_slice()),
        (OpStage::Overlay, visual.overlay.as_slice()),
    ] {
        for (index, op) in ops.iter().enumerate() {
            match op {
                DrawOp::Shape {
                    geometry, paint, ..
                } => {
                    if let Some(Reactive::Dynamic { deps, .. }) = geometry {
                        reg(
                            BindingTarget::OpShapeGeometry { stage, index },
                            BindingEffects::LOCAL_BOUNDS | BindingEffects::MATERIAL,
                            deps,
                        )?;
                    }
                    if let Reactive::Dynamic { deps, .. } = paint {
                        reg(
                            BindingTarget::OpShapePaint { stage, index },
                            BindingEffects::MATERIAL
                                | BindingEffects::LOCAL_BOUNDS
                                | BindingEffects::COMPOSITING,
                            deps,
                        )?;
                    }
                }
                DrawOp::Image {
                    image, dst, paint, ..
                } => {
                    if let ImageSource::Slot(s) = image {
                        reg(
                            BindingTarget::OpImageSource { stage, index },
                            BindingEffects::MATERIAL,
                            &[(*s).into()],
                        )?;
                    }
                    if let Some(Reactive::Dynamic { deps, .. }) = dst {
                        reg(
                            BindingTarget::OpImageDst { stage, index },
                            BindingEffects::LOCAL_BOUNDS | BindingEffects::MATERIAL,
                            deps,
                        )?;
                    }
                    if let Some(Reactive::Dynamic { deps, .. }) = paint {
                        reg(
                            BindingTarget::OpImagePaint { stage, index },
                            BindingEffects::MATERIAL
                                | BindingEffects::LOCAL_BOUNDS
                                | BindingEffects::COMPOSITING,
                            deps,
                        )?;
                    }
                }
                DrawOp::Picture {
                    picture,
                    matrix,
                    paint,
                    ..
                } => {
                    if let Reactive::Dynamic { deps, .. } = picture {
                        reg(
                            BindingTarget::OpPicture { stage, index },
                            BindingEffects::LOCAL_BOUNDS | BindingEffects::MATERIAL,
                            deps,
                        )?;
                    }
                    if let Some(Prop::Slot(s)) = matrix {
                        reg(
                            BindingTarget::OpPictureMatrix { stage, index },
                            BindingEffects::LOCAL_BOUNDS | BindingEffects::MATERIAL,
                            &[(*s).into()],
                        )?;
                    }
                    if let Some(Reactive::Dynamic { deps, .. }) = paint {
                        reg(
                            BindingTarget::OpPicturePaint { stage, index },
                            BindingEffects::MATERIAL
                                | BindingEffects::LOCAL_BOUNDS
                                | BindingEffects::COMPOSITING,
                            deps,
                        )?;
                    }
                }
                DrawOp::Backdrop { filter, .. } => {
                    if let Reactive::Dynamic { deps, .. } = filter {
                        reg(
                            BindingTarget::OpBackdropFilter { stage, index },
                            BindingEffects::BACKDROP
                                | BindingEffects::FILTER
                                | BindingEffects::LOCAL_BOUNDS,
                            deps,
                        )?;
                    }
                }
                DrawOp::Custom { .. } => {}
            }
        }
    }

    Ok(out)
}

/// Separate visual output bounds vs hit-test bounds vs committed/current world bounds.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ComputedBounds {
    pub local_output: Extent,
    pub subtree_output: Extent,
    pub subtree_hit: Extent,
    pub committed_world: Extent,
    pub current_world: Extent,
}
