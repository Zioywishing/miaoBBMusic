use std::collections::{HashMap, VecDeque};

use skia_safe::{self as sk, Contains, RoundOut};
use slotmap::{SecondaryMap, SlotMap, SparseSecondaryMap};
use smallvec::SmallVec;

use crate::error::{EngineError, SpatialError};
use crate::node::{
    BindingTarget, ClipScope, ComputedBounds, DrawOp, HitMode, LayoutNode, NodeBindings, NodeShape,
    OpStage, VisualSpec, resolve_self_rrect,
};
use crate::slots::{Prop, Reactive, ResolvedValue, SlotStore};
use crate::types::{
    BoundsPolicy, ChainIndex, Extent, Hit, NodeId, ViewportId, rect_contains_rect,
};

/// Single node entry inside the compiled visual DFS array `SpatialPlan::chain`.
/// Serves rendering, damage propagation, bounds aggregation, hit testing, and coordinate mapping
/// from one unified source of truth.
#[derive(Debug, Clone)]
pub(crate) struct SpatialLink {
    pub node: NodeId,
    pub visual_parent: Option<ChainIndex>,
    /// Exclusive visual DFS end index: `chain[idx..subtree_end]` is this node's visual subtree.
    pub subtree_end: u32,
    pub paint_order: u32,
    pub self_size: sk::Size,
    /// Layout offset relative to `visual_parent` (or viewport origin if `visual_parent.is_none()`,
    /// or anchor-relative layout offset when `anchor.is_some()`).
    pub local_offset: sk::Point,
    /// Resolved chain index of `Portal::anchor`, if any.
    pub anchor: Option<ChainIndex>,
    pub clip_scope: ClipScope,
    pub hit_mode: HitMode,
    pub has_layer: bool,
    /// True if any visual child/descendant has dynamic escape potential preventing
    /// compile-time static clip omission on this container.
    pub children_have_dynamic_escape: bool,
    /// Static compile-time local visual extent (finite only when statically provable).
    pub static_local_output: Extent,
    /// Static compile-time children visual extent in this node's local space.
    pub static_children_output: Extent,
    /// Static compile-time visual subtree extent (finite only when statically provable).
    pub static_subtree_output: Extent,
}

/// Compact reverse-scannable hit-test stream synchronized with visual paint order.
#[derive(Debug, Clone)]
pub(crate) enum HitOp {
    Item {
        chain_idx: ChainIndex,
    },
    /// Emitted AFTER a container's visual descendants. During reverse scan, if `point` lies outside
    /// the live `subtree_world_hit[chain_idx]`, immediately jumps `idx = skip_prev_to` in O(1).
    GroupGuard {
        chain_idx: ChainIndex,
        skip_prev_to: u32,
    },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HitTestStats {
    pub visited_ops: usize,
    pub tested_items: usize,
    pub skipped_groups: usize,
}

/// Compiled visual & coordinate topology for one viewport.
#[derive(Debug, Default, Clone)]
pub(crate) struct SpatialPlan {
    pub chain: Vec<SpatialLink>,
    pub node_to_chain: HashMap<NodeId, ChainIndex>,
    /// Topological evaluation order over `visual_parent` + `portal_anchor` edges (guaranteed DAG).
    pub coordinate_order: Vec<ChainIndex>,
    /// Direct reverse anchor dependents: moving `c` (or any visual ancestor of `c`) affects
    /// every portal in `anchor_dependents[c]`.
    pub anchor_dependents: Vec<SmallVec<[ChainIndex; 2]>>,
    /// Compact reverse-scannable hit-test stream with O(1) `GroupGuard` skipping.
    pub hit_ops: Vec<HitOp>,
    pub hit_group_guards: usize,
}

/// Live evaluated matrices and world-space bounds for a compiled `SpatialPlan`.
#[derive(Debug, Default, Clone)]
pub(crate) struct SpatialState {
    pub world_matrices: Vec<sk::Matrix>,
    pub child_world_matrices: Vec<sk::Matrix>,
    pub local_output: Vec<Extent>,
    pub world_output: Vec<Extent>,
    pub subtree_world_output: Vec<Extent>,
    /// Unclipped by ancestor viewport/clips (still clipped by self `clip_scope`), used by
    /// `EnterNode` culling against `cull_stack` so children feeding an ancestor `SaveLayer` blur
    /// outside the outer viewport/damage rect are never falsely culled.
    pub unclipped_subtree_world_output: Vec<Extent>,
    pub subtree_world_hit: Vec<Extent>,
    /// Paint-effective world clip for children (never premixed with viewport; expands `Reverse`
    /// across `SaveLayer` image filters so offscreen inputs remain tracked for Damage).
    pub clip_world_extent: Vec<Extent>,
    /// Strictly geometric world clip for hit testing (clamped to viewport, never expanded by
    /// visual filters).
    pub hit_clip_world_extent: Vec<Extent>,
    /// Set if any anchored portal encountered a non-invertible parent matrix.
    pub matrix_error: Option<SpatialError>,
}

impl SpatialState {
    pub fn resize_for(&mut self, len: usize) {
        self.world_matrices.resize(len, sk::Matrix::new_identity());
        self.child_world_matrices
            .resize(len, sk::Matrix::new_identity());
        self.local_output.resize(len, Extent::Empty);
        self.world_output.resize(len, Extent::Empty);
        self.subtree_world_output.resize(len, Extent::Empty);
        self.unclipped_subtree_world_output
            .resize(len, Extent::Empty);
        self.subtree_world_hit.resize(len, Extent::Empty);
        self.clip_world_extent.resize(len, Extent::Unbounded);
        self.hit_clip_world_extent.resize(len, Extent::Unbounded);
        self.matrix_error = None;
    }
}

/// Resolves a node's live `NodeShape` from `VisualSpec` + `SlotStore::resolved_cache`.
pub(crate) fn resolved_node_shape<'a>(
    visual: &'a VisualSpec,
    bindings: Option<&NodeBindings>,
    slots: &'a SlotStore,
) -> &'a NodeShape {
    match &visual.shape {
        Reactive::Static(s) => s,
        Reactive::Dynamic { .. } => bindings
            .and_then(|b| b.find(BindingTarget::NodeShape))
            .and_then(|id| slots.resolved(id))
            .and_then(|v| match v {
                ResolvedValue::Shape(s) => Some(s),
                _ => None,
            })
            .unwrap_or(&NodeShape::SelfBox),
    }
}

pub(crate) fn resolved_op_shape<'a>(
    visual: &'a VisualSpec,
    geometry: &'a Option<Reactive<NodeShape>>,
    stage: OpStage,
    index: usize,
    bindings: Option<&NodeBindings>,
    slots: &'a SlotStore,
) -> &'a NodeShape {
    match geometry {
        None => resolved_node_shape(visual, bindings, slots),
        Some(Reactive::Static(s)) => s,
        Some(Reactive::Dynamic { .. }) => bindings
            .and_then(|b| b.find(BindingTarget::OpShapeGeometry { stage, index }))
            .and_then(|id| slots.resolved(id))
            .and_then(|v| match v {
                ResolvedValue::Shape(s) => Some(s),
                _ => None,
            })
            .unwrap_or(&NodeShape::SelfBox),
    }
}

pub(crate) fn resolved_paint<'a>(
    reactive: &'a Reactive<sk::Paint>,
    target: BindingTarget,
    bindings: Option<&NodeBindings>,
    slots: &'a SlotStore,
) -> Option<&'a sk::Paint> {
    match reactive {
        Reactive::Static(p) => Some(p),
        Reactive::Dynamic { .. } => bindings
            .and_then(|b| b.find(target))
            .and_then(|id| slots.resolved(id))
            .and_then(|v| match v {
                ResolvedValue::Paint(p) => Some(p),
                _ => None,
            }),
    }
}

pub(crate) fn resolved_image_filter<'a>(
    reactive: &'a Reactive<sk::ImageFilter>,
    target: BindingTarget,
    bindings: Option<&NodeBindings>,
    slots: &'a SlotStore,
) -> Option<&'a sk::ImageFilter> {
    match reactive {
        Reactive::Static(f) => Some(f),
        Reactive::Dynamic { .. } => bindings
            .and_then(|b| b.find(target))
            .and_then(|id| slots.resolved(id))
            .and_then(|v| match v {
                ResolvedValue::ImageFilter(f) => Some(f),
                _ => None,
            }),
    }
}

pub(crate) fn resolved_rect<'a>(
    reactive: &'a Reactive<sk::Rect>,
    target: BindingTarget,
    bindings: Option<&NodeBindings>,
    slots: &'a SlotStore,
) -> Option<sk::Rect> {
    match reactive {
        Reactive::Static(r) => Some(*r),
        Reactive::Dynamic { .. } => bindings
            .and_then(|b| b.find(target))
            .and_then(|id| slots.resolved(id))
            .and_then(|v| match v {
                ResolvedValue::Rect(r) => Some(*r),
                _ => None,
            }),
    }
}

pub(crate) fn resolved_picture<'a>(
    reactive: &'a Reactive<sk::Picture>,
    target: BindingTarget,
    bindings: Option<&NodeBindings>,
    slots: &'a SlotStore,
) -> Option<&'a sk::Picture> {
    match reactive {
        Reactive::Static(p) => Some(p),
        Reactive::Dynamic { .. } => bindings
            .and_then(|b| b.find(target))
            .and_then(|id| slots.resolved(id))
            .and_then(|v| match v {
                ResolvedValue::Picture(p) => Some(p),
                _ => None,
            }),
    }
}

/// Computes conservative local output extent for a geometric rect/extent painted with `paint`.
/// Accounts for stroke width, miter joins, square caps, hairline strokes, AA fringe,
/// `ImageFilter::compute_fast_bounds`, and unbounded `MaskFilter` / `PathEffect`.
pub(crate) fn expand_extent_for_paint(base: Extent, paint: &sk::Paint, dpr: f32) -> Extent {
    if base.is_unbounded() {
        return Extent::Unbounded;
    }

    // Skia MaskFilter and PathEffect do not expose general tight bounds queries.
    if paint.mask_filter().is_some() || paint.path_effect().is_some() {
        return Extent::Unbounded;
    }

    // ColorFilters that affect transparent black can paint outside geometry when combined with layers;
    // for direct shape draws, geometry limits the fill/stroke region, EXCEPT ImageFilter can expand.
    let style = paint.style();
    let mut ext = base;

    if matches!(style, sk::PaintStyle::Stroke | sk::PaintStyle::StrokeAndFill) {
        let sw = paint.stroke_width();
        let pad = if sw <= 0.0 {
            // Hairline stroke draws 1 device pixel even for zero-area horizontal/vertical segments.
            (1.0 / dpr.max(0.1)).max(1.0)
        } else {
            let factor = match paint.stroke_join() {
                sk::PaintJoin::Miter => paint.stroke_miter().max(1.0).max(1.42),
                sk::PaintJoin::Round | sk::PaintJoin::Bevel => {
                    if paint.stroke_cap() == sk::PaintCap::Square {
                        1.42
                    } else {
                        1.0
                    }
                }
            };
            0.5 * sw * factor
        };
        ext = match ext {
            Extent::Finite(r) => Extent::from_rect_sorted_non_empty_after_outset(r, pad, pad),
            Extent::Empty => Extent::Empty,
            Extent::Unbounded => Extent::Unbounded,
        };
    }

    if paint.is_anti_alias() {
        let aa = (1.0 / dpr.max(0.1)).max(0.5);
        ext = ext.outset(aa, aa);
    }

    if let Some(imf) = paint.image_filter() {
        ext = expand_extent_for_image_filter_local(ext, &imf);
    }

    ext
}

/// Local-space conservative expansion for a `skia_safe::ImageFilter`.
pub(crate) fn expand_extent_for_image_filter_local(base: Extent, filter: &sk::ImageFilter) -> Extent {
    match base {
        Extent::Empty => {
            if filter.can_compute_fast_bounds() {
                Extent::from_rect(filter.compute_fast_bounds(sk::Rect::new_empty()))
            } else {
                Extent::Unbounded
            }
        }
        Extent::Unbounded => Extent::Unbounded,
        Extent::Finite(r) => {
            if filter.can_compute_fast_bounds() {
                Extent::from_rect(filter.compute_fast_bounds(r))
            } else {
                Extent::Unbounded
            }
        }
    }
}

/// Computes world-space conservative filter bounds using native `skia_safe::ImageFilter::filter_bounds`
/// with the live `ctm` and explicit `MapDirection` (`Forward` or `Reverse`).
pub(crate) fn map_extent_through_filter_world(
    world_ext: Extent,
    filter: &sk::ImageFilter,
    world_ctm: &sk::Matrix,
    direction: sk::image_filter::MapDirection,
    dpr: f32,
) -> Extent {
    let Extent::Finite(world_r) = world_ext else {
        return world_ext;
    };
    if !filter.can_compute_fast_bounds() && direction == sk::image_filter::MapDirection::Forward {
        return Extent::Unbounded;
    }
    let scale = dpr.max(0.1);
    let dev_ctm = sk::Matrix::concat(&sk::Matrix::scale((scale, scale)), world_ctm);
    let dev_rect = sk::Rect::from_ltrb(
        world_r.left * scale,
        world_r.top * scale,
        world_r.right * scale,
        world_r.bottom * scale,
    );
    let dev_i: sk::IRect = dev_rect.round_out();
    let mapped_i = filter.filter_bounds(dev_i, &dev_ctm, direction, None);
    if mapped_i.is_empty() {
        return Extent::Empty;
    }
    let inv = 1.0 / scale;
    Extent::from_rect(sk::Rect::from_ltrb(
        mapped_i.left as f32 * inv,
        mapped_i.top as f32 * inv,
        mapped_i.right as f32 * inv,
        mapped_i.bottom as f32 * inv,
    ))
}

fn shape_raw_rect_for_stroke(shape: &NodeShape, self_size: sk::Size) -> Extent {
    let from_finite = |r: sk::Rect| {
        if r.is_finite() {
            Extent::Finite(r)
        } else {
            Extent::Unbounded
        }
    };
    match shape {
        NodeShape::SelfBox => from_finite(sk::Rect::from_wh(self_size.width, self_size.height)),
        NodeShape::SelfRRect { radii, inset } => match resolve_self_rrect(self_size, *radii, *inset)
        {
            Some(rr) => from_finite(*rr.bounds()),
            None => Extent::Empty,
        },
        NodeShape::Rect(r) => from_finite(*r),
        NodeShape::RRect(rr) => from_finite(*rr.bounds()),
        NodeShape::Path(p) => {
            if p.is_inverse_fill_type() {
                Extent::Unbounded
            } else {
                from_finite(*p.bounds())
            }
        }
    }
}

/// Evaluates the conservative local visual output extent of a single `DrawOp` using live resolved
/// Skia objects (honoring `BoundsPolicy`: `Auto`, `Envelope`, `Unbounded`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_op_local_extent(
    visual: &VisualSpec,
    op: &DrawOp,
    stage: OpStage,
    index: usize,
    self_size: sk::Size,
    bindings: Option<&NodeBindings>,
    slots: &SlotStore,
    dpr: f32,
) -> Extent {
    match op {
        DrawOp::Shape {
            geometry,
            paint,
            bounds,
        } => match *bounds {
            BoundsPolicy::Unbounded => Extent::Unbounded,
            BoundsPolicy::Envelope(r) => Extent::from_rect(r),
            BoundsPolicy::Auto => {
                let shape = resolved_op_shape(visual, geometry, stage, index, bindings, slots);
                let Some(sk_paint) =
                    resolved_paint(paint, BindingTarget::OpShapePaint { stage, index }, bindings, slots)
                else {
                    return Extent::Unbounded;
                };
                // Preserve zero-area line bounds before stroke expansion!
                let base = if matches!(
                    sk_paint.style(),
                    sk::PaintStyle::Stroke | sk::PaintStyle::StrokeAndFill
                ) {
                    shape_raw_rect_for_stroke(shape, self_size)
                } else {
                    shape.local_extent(self_size)
                };
                expand_extent_for_paint(base, sk_paint, dpr)
            }
        },

        DrawOp::Image {
            dst,
            paint,
            bounds,
            ..
        } => match *bounds {
            BoundsPolicy::Unbounded => Extent::Unbounded,
            BoundsPolicy::Envelope(r) => Extent::from_rect(r),
            BoundsPolicy::Auto => {
                let dst_rect = match dst {
                    None => sk::Rect::from_wh(self_size.width, self_size.height),
                    Some(r) => match resolved_rect(
                        r,
                        BindingTarget::OpImageDst { stage, index },
                        bindings,
                        slots,
                    ) {
                        Some(rect) => rect,
                        None => return Extent::Unbounded,
                    },
                };
                let base = Extent::from_rect(dst_rect);
                if let Some(p) = paint {
                    match resolved_paint(
                        p,
                        BindingTarget::OpImagePaint { stage, index },
                        bindings,
                        slots,
                    ) {
                        Some(sk_paint) => expand_extent_for_paint(base, sk_paint, dpr),
                        None => Extent::Unbounded,
                    }
                } else {
                    base
                }
            }
        },

        DrawOp::Picture {
            picture,
            matrix,
            paint,
            bounds,
        } => match *bounds {
            BoundsPolicy::Unbounded => Extent::Unbounded,
            BoundsPolicy::Envelope(r) => Extent::from_rect(r),
            BoundsPolicy::Auto => {
                let Some(pic) = resolved_picture(
                    picture,
                    BindingTarget::OpPicture { stage, index },
                    bindings,
                    slots,
                ) else {
                    return Extent::Unbounded;
                };
                let mut ext = Extent::from_rect(pic.cull_rect());
                if let Some(p) = paint {
                    match resolved_paint(
                        p,
                        BindingTarget::OpPicturePaint { stage, index },
                        bindings,
                        slots,
                    ) {
                        Some(sk_paint) => {
                            if let Some(imf) = sk_paint.image_filter() {
                                ext = expand_extent_for_image_filter_local(ext, &imf);
                            }
                            if sk_paint.mask_filter().is_some() || sk_paint.path_effect().is_some()
                            {
                                ext = Extent::Unbounded;
                            }
                        }
                        None => return Extent::Unbounded,
                    }
                }
                if let Some(m_prop) = matrix {
                    if let Ok(m) = m_prop.get(slots) {
                        ext = ext.map_matrix(m);
                    } else {
                        return Extent::Unbounded;
                    }
                }
                ext
            }
        },

        DrawOp::Backdrop { bounds, .. } => match *bounds {
            BoundsPolicy::Unbounded => Extent::Unbounded,
            BoundsPolicy::Envelope(r) => Extent::from_rect(r),
            BoundsPolicy::Auto => {
                let shape = resolved_node_shape(visual, bindings, slots);
                shape.local_extent(self_size)
            }
        },

        DrawOp::Custom { bounds, .. } => match *bounds {
            BoundsPolicy::Envelope(r) => Extent::from_rect(r),
            BoundsPolicy::Auto | BoundsPolicy::Unbounded => Extent::Unbounded,
        },
    }
}

/// Computes a node's own local visual output (underlay + optionally clipped content + overlay).
pub(crate) fn compute_node_local_output(
    visual: &VisualSpec,
    self_size: sk::Size,
    bindings: Option<&NodeBindings>,
    slots: &SlotStore,
    dpr: f32,
) -> Extent {
    let mut underlay_ext = Extent::Empty;
    for (i, op) in visual.underlay.iter().enumerate() {
        underlay_ext = underlay_ext.union(compute_op_local_extent(
            visual,
            op,
            OpStage::Underlay,
            i,
            self_size,
            bindings,
            slots,
            dpr,
        ));
    }

    let mut content_ext = Extent::Empty;
    for (i, op) in visual.content.iter().enumerate() {
        content_ext = content_ext.union(compute_op_local_extent(
            visual,
            op,
            OpStage::Content,
            i,
            self_size,
            bindings,
            slots,
            dpr,
        ));
    }
    if visual.clip.clips_content() {
        let clip_ext = resolved_node_shape(visual, bindings, slots).local_extent(self_size);
        content_ext = content_ext.intersect(clip_ext);
    }

    let mut overlay_ext = Extent::Empty;
    for (i, op) in visual.overlay.iter().enumerate() {
        overlay_ext = overlay_ext.union(compute_op_local_extent(
            visual,
            op,
            OpStage::Overlay,
            i,
            self_size,
            bindings,
            slots,
            dpr,
        ));
    }

    underlay_ext.union(content_ext).union(overlay_ext)
}

/// True if a `VisualSpec` has any dynamic property whose local bounds are not bounded by an
/// explicit `BoundsPolicy::Envelope`.
fn node_has_unbounded_dynamic_self(visual: &VisualSpec) -> bool {
    if matches!(visual.shape, Reactive::Dynamic { .. }) {
        return true;
    }
    if matches!(visual.transform, Prop::Slot(_))
        && !matches!(visual.transform_bounds, BoundsPolicy::Envelope(_))
    {
        return true;
    }
    if visual.scroll.is_some() && !visual.clip.clips_children() {
        return true;
    }
    if let Some(layer) = &visual.layer
        && (matches!(layer.paint, Some(Reactive::Dynamic { .. }))
            || matches!(layer.backdrop, Some(Reactive::Dynamic { .. })))
            && !matches!(layer.bounds, BoundsPolicy::Envelope(_))
        {
            return true;
        }
    for op in visual
        .underlay
        .iter()
        .chain(visual.content.iter())
        .chain(visual.overlay.iter())
    {
        match op {
            DrawOp::Shape {
                geometry,
                paint,
                bounds,
            } => {
                let is_dyn = matches!(geometry, Some(Reactive::Dynamic { .. }))
                    || matches!(paint, Reactive::Dynamic { .. });
                if is_dyn && !matches!(bounds, BoundsPolicy::Envelope(_)) {
                    return true;
                }
            }
            DrawOp::Image { dst, paint, bounds, .. } => {
                let is_dyn = matches!(dst, Some(Reactive::Dynamic { .. }))
                    || matches!(paint, Some(Reactive::Dynamic { .. }));
                if is_dyn && !matches!(bounds, BoundsPolicy::Envelope(_)) {
                    return true;
                }
            }
            DrawOp::Picture {
                picture,
                matrix,
                paint,
                bounds,
            } => {
                let is_dyn = matches!(picture, Reactive::Dynamic { .. })
                    || matches!(matrix, Some(Prop::Slot(_)))
                    || matches!(paint, Some(Reactive::Dynamic { .. }));
                if is_dyn && !matches!(bounds, BoundsPolicy::Envelope(_)) {
                    return true;
                }
            }
            DrawOp::Backdrop { filter, bounds, .. } => {
                if matches!(filter, Reactive::Dynamic { .. })
                    && !matches!(bounds, BoundsPolicy::Envelope(_))
                {
                    return true;
                }
            }
            DrawOp::Custom { bounds, .. } => {
                if !matches!(bounds, BoundsPolicy::Envelope(_)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Builds the complete `SpatialPlan` for `viewport` under Scheme A (native Taffy OOF + Portal).
/// Validates structural visibility, visual-tree acyclicity, and combined visual+anchor DAG!
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_spatial_plan(
    root: NodeId,
    dpr: f32,
    tree: &SlotMap<NodeId, LayoutNode>,
    styles: &SecondaryMap<NodeId, Box<taffy::Style>>,
    layouts: &SecondaryMap<NodeId, taffy::Layout>,
    hoisted: &SparseSecondaryMap<NodeId, Vec<NodeId>>,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
) -> Result<SpatialPlan, EngineError> {
    if !tree.contains_key(root) {
        return Err(EngineError::InvalidNode(root));
    }

    // 1. Collect all visible (non Display::None) nodes in structural DFS pre-order.
    let mut visible_nodes: Vec<NodeId> = Vec::new();
    let mut preorder: HashMap<NodeId, u32> = HashMap::new();
    {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            let Some(style) = styles.get(node) else {
                continue;
            };
            if style.display == taffy::Display::None {
                continue;
            }
            if preorder.contains_key(&node) {
                return Err(EngineError::VisualCycle { node });
            }
            let order = visible_nodes.len() as u32;
            preorder.insert(node, order);
            visible_nodes.push(node);

            if let Some(ln) = tree.get(node) {
                for &child in ln.children.iter().rev() {
                    stack.push(child);
                }
            }
        }
    }

    if visible_nodes.is_empty() {
        return Ok(SpatialPlan::default());
    }

    // 2. Build reverse map of Taffy native OOF containing blocks from `hoisted_children`.
    let mut oof_owner: HashMap<NodeId, NodeId> = HashMap::new();
    for &cb in &visible_nodes {
        if let Some(list) = hoisted.get(cb) {
            for &oof_child in list {
                if preorder.contains_key(&oof_child) {
                    oof_owner.insert(oof_child, cb);
                }
            }
        }
    }

    // 3. Compute exact untransformed layout world origin L(n) for every visible node:
    //    L(root) = layout(root).location
    //    L(n)    = L(layout_owner(n)) + layout(n).location
    //    (Taffy 0.16 root OOF pass already compensates `-root.location`, so root-claimed Fixed/Abs
    //     boxes evaluate cleanly to viewport-relative coordinates without double-offset!)
    let mut layout_world_origin: HashMap<NodeId, sk::Point> =
        HashMap::with_capacity(visible_nodes.len());

    fn compute_layout_origin(
        node: NodeId,
        root: NodeId,
        tree: &SlotMap<NodeId, LayoutNode>,
        layouts: &SecondaryMap<NodeId, taffy::Layout>,
        oof_owner: &HashMap<NodeId, NodeId>,
        out_origin: &mut HashMap<NodeId, sk::Point>,
        visiting: &mut Vec<NodeId>,
    ) -> Result<sk::Point, EngineError> {
        if let Some(&pt) = out_origin.get(&node) {
            return Ok(pt);
        }
        if visiting.contains(&node) {
            return Err(EngineError::StructuralCycle {
                parent: node,
                child: node,
            });
        }
        visiting.push(node);

        let loc = layouts
            .get(node)
            .map(|l| sk::Point::new(l.location.x, l.location.y))
            .unwrap_or(sk::Point::new(0.0, 0.0));

        let origin = if node == root {
            loc
        } else if let Some(&cb) = oof_owner.get(&node) {
            let cb_origin = compute_layout_origin(
                cb,
                root,
                tree,
                layouts,
                oof_owner,
                out_origin,
                visiting,
            )?;
            sk::Point::new(cb_origin.x + loc.x, cb_origin.y + loc.y)
        } else if let Some(parent) = tree[node].parent {
            let p_origin = compute_layout_origin(
                parent,
                root,
                tree,
                layouts,
                oof_owner,
                out_origin,
                visiting,
            )?;
            sk::Point::new(p_origin.x + loc.x, p_origin.y + loc.y)
        } else {
            loc
        };

        visiting.pop();
        out_origin.insert(node, origin);
        Ok(origin)
    }

    let mut visiting_buf = Vec::new();
    for &node in &visible_nodes {
        compute_layout_origin(
            node,
            root,
            tree,
            layouts,
            &oof_owner,
            &mut layout_world_origin,
            &mut visiting_buf,
        )?;
    }

    // 4. Resolve visual parent (Scheme A + Portal) and merge ALL visual siblings before sorting!
    let mut visual_children: HashMap<Option<NodeId>, Vec<NodeId>> = HashMap::new();
    let mut portal_anchor_node: HashMap<NodeId, NodeId> = HashMap::new();

    for &node in &visible_nodes {
        let vs = &visuals[node];
        let vparent = if node == root {
            if let Some(p) = vs.portal {
                return Err(EngineError::InvalidPortalTarget {
                    node,
                    target: p.target,
                });
            }
            None
        } else if let Some(portal) = vs.portal {
            if !preorder.contains_key(&portal.target) {
                return Err(EngineError::InvalidPortalTarget {
                    node,
                    target: portal.target,
                });
            }
            if let Some(anchor) = portal.anchor {
                if !preorder.contains_key(&anchor) {
                    return Err(EngineError::InvalidPortalAnchor { node, anchor });
                }
                portal_anchor_node.insert(node, anchor);
            }
            Some(portal.target)
        } else if styles[node].position == taffy::Position::Fixed {
            None
        } else {
            tree[node].parent
        };

        visual_children.entry(vparent).or_default().push(node);
    }

    // Stable unified sibling sort: `(z_index, structural_preorder)` AFTER merging normal, Fixed, and Portal!
    for list in visual_children.values_mut() {
        list.sort_by_key(|&n| (visuals[n].z_index, preorder[&n]));
    }

    // 5. Emit `SpatialPlan::chain` in visual DFS pre-order and verify acyclicity & full reachability.
    let mut plan = SpatialPlan {
        chain: Vec::with_capacity(visible_nodes.len()),
        node_to_chain: HashMap::with_capacity(visible_nodes.len()),
        coordinate_order: Vec::with_capacity(visible_nodes.len()),
        anchor_dependents: vec![SmallVec::new(); visible_nodes.len()],
        hit_ops: Vec::with_capacity(visible_nodes.len() * 2),
        hit_group_guards: 0,
    };

    #[allow(clippy::too_many_arguments)]
    fn emit_visual_dfs(
        node: NodeId,
        visual_parent: Option<ChainIndex>,
        visual_parent_node: Option<NodeId>,
        ignore_hit_subtree: bool,
        root: NodeId,
        dpr: f32,
        styles: &SecondaryMap<NodeId, Box<taffy::Style>>,
        layouts: &SecondaryMap<NodeId, taffy::Layout>,
        visuals: &SecondaryMap<NodeId, VisualSpec>,
        node_bindings: &SecondaryMap<NodeId, NodeBindings>,
        slots: &SlotStore,
        layout_world_origin: &HashMap<NodeId, sk::Point>,
        visual_children: &HashMap<Option<NodeId>, Vec<NodeId>>,
        plan: &mut SpatialPlan,
    ) -> Result<(), EngineError> {
        if plan.node_to_chain.contains_key(&node) {
            return Err(EngineError::VisualCycle { node });
        }

        let vs = &visuals[node];
        let layout = layouts.get(node).copied().unwrap_or_default();
        let self_size = sk::Size::new(layout.size.width, layout.size.height);

        let local_offset = if node == root {
            layout_world_origin[&node]
        } else if vs.portal.is_some() {
            sk::Point::new(layout.location.x, layout.location.y)
        } else if styles[node].position == taffy::Position::Fixed {
            layout_world_origin[&node]
        } else if let Some(vp_node) = visual_parent_node {
            let l_self = layout_world_origin[&node];
            let l_vp = layout_world_origin[&vp_node];
            sk::Point::new(l_self.x - l_vp.x, l_self.y - l_vp.y)
        } else {
            layout_world_origin[&node]
        };

        let self_idx = plan.chain.len() as ChainIndex;
        plan.node_to_chain.insert(node, self_idx);

        let static_local_output =
            compute_node_local_output(vs, self_size, node_bindings.get(node), slots, dpr);

        plan.chain.push(SpatialLink {
            node,
            visual_parent,
            subtree_end: 0,
            paint_order: self_idx,
            self_size,
            local_offset,
            anchor: None,
            clip_scope: vs.clip,
            hit_mode: vs.hit,
            has_layer: vs.layer.is_some(),
            children_have_dynamic_escape: false,
            static_local_output,
            static_children_output: Extent::Empty,
            static_subtree_output: Extent::Empty,
        });

        let this_ignore_hit = ignore_hit_subtree || vs.hit == HitMode::IgnoreSubtree;
        let hit_guard_start = plan.hit_ops.len() as u32;
        if !this_ignore_hit && vs.hit == HitMode::Auto {
            plan.hit_ops.push(HitOp::Item {
                chain_idx: self_idx,
            });
        }

        if let Some(children) = visual_children.get(&Some(node)) {
            for &child in children {
                emit_visual_dfs(
                    child,
                    Some(self_idx),
                    Some(node),
                    this_ignore_hit,
                    root,
                    dpr,
                    styles,
                    layouts,
                    visuals,
                    node_bindings,
                    slots,
                    layout_world_origin,
                    visual_children,
                    plan,
                )?;
            }
        }

        plan.chain[self_idx as usize].subtree_end = plan.chain.len() as u32;

        // Emit O(1) reverse-skip `HitOp::GroupGuard` whenever this container emitted >1 hit ops
        // (checked against live `subtree_world_hit[self_idx]`, which accurately includes portals,
        // dynamic transforms, and scrolls!).
        if !this_ignore_hit && (plan.hit_ops.len() as u32) > hit_guard_start + 1 {
            plan.hit_group_guards += 1;
            plan.hit_ops.push(HitOp::GroupGuard {
                chain_idx: self_idx,
                skip_prev_to: hit_guard_start,
            });
        }

        Ok(())
    }

    if let Some(top_level) = visual_children.get(&None) {
        for &top in top_level {
            emit_visual_dfs(
                top,
                None,
                None,
                false,
                root,
                dpr,
                styles,
                layouts,
                visuals,
                node_bindings,
                slots,
                &layout_world_origin,
                &visual_children,
                &mut plan,
            )?;
        }
    }

    if plan.chain.len() != visible_nodes.len() {
        let missing = visible_nodes
            .iter()
            .copied()
            .find(|n| !plan.node_to_chain.contains_key(n))
            .unwrap_or(root);
        return Err(EngineError::VisualCycle { node: missing });
    }

    // 6. Wire `portal_anchor` chain indices and build reverse anchor dependents.
    for idx in 0..plan.chain.len() {
        let node = plan.chain[idx].node;
        if let Some(&anchor_node) = portal_anchor_node.get(&node) {
            let anchor_idx = plan.node_to_chain[&anchor_node];
            plan.chain[idx].anchor = Some(anchor_idx);

            // Register on anchor and all its visual ancestors so moving/scrolling any ancestor
            // notifies this portal cleanly.
            let mut cur = Some(anchor_idx);
            while let Some(anc) = cur {
                let deps = &mut plan.anchor_dependents[anc as usize];
                if !deps.contains(&(idx as ChainIndex)) {
                    deps.push(idx as ChainIndex);
                }
                cur = plan.chain[anc as usize].visual_parent;
            }
        }
    }

    // 7. Topological sort of combined `(visual_parent, anchor)` coordinate dependency graph (Kahn).
    let n = plan.chain.len();
    let mut in_deg = vec![0u32; n];
    let mut adj: Vec<SmallVec<[ChainIndex; 4]>> = vec![SmallVec::new(); n];

    for (idx, link) in plan.chain.iter().enumerate() {
        let c = idx as ChainIndex;
        if let Some(vp) = link.visual_parent {
            adj[vp as usize].push(c);
            in_deg[idx] += 1;
        }
        if let Some(anc) = link.anchor
            && link.visual_parent != Some(anc) {
                adj[anc as usize].push(c);
                in_deg[idx] += 1;
            }
    }

    let mut queue: VecDeque<ChainIndex> = VecDeque::new();
    for (idx, &deg) in in_deg.iter().enumerate() {
        if deg == 0 {
            queue.push_back(idx as ChainIndex);
        }
    }
    while let Some(u) = queue.pop_front() {
        plan.coordinate_order.push(u);
        for &v in &adj[u as usize] {
            in_deg[v as usize] -= 1;
            if in_deg[v as usize] == 0 {
                queue.push_back(v);
            }
        }
    }
    if plan.coordinate_order.len() != n {
        let cycle_idx = in_deg.iter().position(|&d| d > 0).unwrap_or(0);
        return Err(EngineError::CoordinateDependencyCycle {
            node: plan.chain[cycle_idx].node,
        });
    }

    // 8. Bottom-up static compile-time escape & subtree bounds analysis (single O(V) pass!).
    //    Used strictly to decide safe compile-time static clip omission.
    let mut child_accum_escape = vec![false; n];
    let mut child_accum_bounds = vec![Extent::Empty; n];

    for idx in (0..n).rev() {
        let link = &plan.chain[idx];
        let vs = &visuals[link.node];

        let self_escape = node_has_unbounded_dynamic_self(vs) || link.anchor.is_some();

        // Children contribution clipped by parent if parent clips children to a static finite shape.
        // CRITICAL (P0-03): When descendants have dynamic escape OR this node has dynamic scroll,
        // a finite static clip proves descendants stay inside the ENTIRE clip box — NEVER within
        // their momentary compile-time intersection!
        let children_ext = child_accum_bounds[idx];
        let children_escape = child_accum_escape[idx];
        let has_dynamic_scroll = vs.scroll.is_some();
        let effective_children_escape = children_escape || has_dynamic_scroll;
        let effective_children_ext = if has_dynamic_scroll {
            Extent::Unbounded
        } else {
            children_ext
        };

        let (clipped_children_ext, clipped_children_escape) = if vs.clip.clips_children() {
            match &vs.shape {
                Reactive::Static(shape) => {
                    let clip_ext = shape.local_extent(link.self_size);
                    if clip_ext.as_finite().is_some() {
                        if effective_children_escape {
                            (clip_ext, false)
                        } else {
                            (children_ext.intersect(clip_ext), false)
                        }
                    } else {
                        (effective_children_ext, effective_children_escape)
                    }
                }
                Reactive::Dynamic { .. } => (Extent::Unbounded, true),
            }
        } else {
            (effective_children_ext, effective_children_escape)
        };

        let mut total_ext = link.static_local_output.union(clipped_children_ext);
        let mut total_escape = self_escape || clipped_children_escape;

        if let Some(layer) = &vs.layer {
            match layer.bounds {
                BoundsPolicy::Unbounded => {
                    total_ext = Extent::Unbounded;
                    total_escape = true;
                }
                BoundsPolicy::Envelope(env) => {
                    total_ext = Extent::from_rect(env);
                }
                BoundsPolicy::Auto => {
                    if layer_reads_canvas(layer) {
                        // A backdrop / INIT_WITH_PREVIOUS layer produces visible pixels across
                        // the active clip even with zero DrawOps and zero children. Never treat
                        // `bounds_hint` (an allocation hint) as an output bound proof!
                        total_ext = Extent::Unbounded;
                        total_escape = true;
                    } else if let Some(Reactive::Static(p)) = &layer.paint {
                        if layer_paint_affects_transparent_outside(p) {
                            total_ext = Extent::Unbounded;
                            total_escape = true;
                        } else if let Some(imf) = p.image_filter() {
                            total_ext = expand_extent_for_image_filter_local(total_ext, &imf);
                        }
                    } else if matches!(layer.paint, Some(Reactive::Dynamic { .. })) {
                        total_ext = Extent::Unbounded;
                        total_escape = true;
                    }
                }
            }
        }

        // Apply transform bounds when contributing upward into parent!
        let parent_contrib_ext = match vs.transform {
            Prop::Static(m) => total_ext.map_matrix(&m),
            Prop::Slot(_) => match vs.transform_bounds {
                BoundsPolicy::Envelope(env) => Extent::from_rect(env),
                BoundsPolicy::Auto | BoundsPolicy::Unbounded => {
                    total_escape = true;
                    Extent::Unbounded
                }
            },
        };

        let vp_opt = link.visual_parent;
        let has_anchor = link.anchor.is_some();
        let off = link.local_offset;

        plan.chain[idx].children_have_dynamic_escape = effective_children_escape;
        plan.chain[idx].static_children_output = children_ext;
        plan.chain[idx].static_subtree_output = total_ext;

        if let Some(vp) = vp_opt {
            let vp_i = vp as usize;
            if has_anchor {
                child_accum_escape[vp_i] = true;
                child_accum_bounds[vp_i] = Extent::Unbounded;
            } else {
                child_accum_escape[vp_i] |= total_escape;
                child_accum_bounds[vp_i] =
                    child_accum_bounds[vp_i].union(parent_contrib_ext.offset(off.x, off.y));
            }
        }
    }

    Ok(plan)
}

/// Evaluates live world matrices (topological order) and live world-space output & hit bounds
/// (reverse visual DFS order) in O(V) with zero recursion and zero per-node ancestor walks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_spatial_state(
    plan: &SpatialPlan,
    viewport_rect: sk::Rect,
    dpr: f32,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
    bounds: &mut SecondaryMap<NodeId, ComputedBounds>,
    state: &mut SpatialState,
) -> Result<(), EngineError> {
    let n = plan.chain.len();
    state.resize_for(n);
    if n == 0 {
        return Ok(());
    }

    // 1. Forward topological pass: live `world_matrices` and `child_world_matrices`.
    for &idx in &plan.coordinate_order {
        let i = idx as usize;
        let link = &plan.chain[i];
        let vs = &visuals[link.node];

        let parent_mat = match link.visual_parent {
            None => sk::Matrix::new_identity(),
            Some(p) => state.child_world_matrices[p as usize],
        };

        let anchor_off = if let Some(anc) = link.anchor {
            let anc_origin_world =
                match checked_map_point(&state.world_matrices[anc as usize], sk::Point::new(0.0, 0.0))
                {
                    Ok(pt) => pt,
                    Err(err) => {
                        state.matrix_error = Some(err.clone());
                        return Err(EngineError::Spatial(err));
                    }
                };
            let Some(inv_parent) = parent_mat.invert() else {
                state.matrix_error = Some(SpatialError::NonInvertibleMatrix);
                return Err(EngineError::Spatial(SpatialError::NonInvertibleMatrix));
            };
            match checked_map_point(&inv_parent, anc_origin_world) {
                Ok(pt) => pt,
                Err(err) => {
                    state.matrix_error = Some(err.clone());
                    return Err(EngineError::Spatial(err));
                }
            }
        } else {
            sk::Point::new(0.0, 0.0)
        };

        let total_off = sk::Point::new(
            link.local_offset.x + anchor_off.x,
            link.local_offset.y + anchor_off.y,
        );

        let mut self_mat = parent_mat;
        if total_off.x != 0.0 || total_off.y != 0.0 {
            self_mat = sk::Matrix::concat(&self_mat, &sk::Matrix::translate(total_off));
        }
        let node_xform = vs.transform.get(slots)?;
        if !node_xform.is_identity() {
            self_mat = sk::Matrix::concat(&self_mat, node_xform);
        }
        state.world_matrices[i] = self_mat;

        let mut child_mat = self_mat;
        if let Some(scroll_slot) = vs.scroll {
            let sc = *slots.get_slot(scroll_slot)?;
            if sc[0] != 0.0 || sc[1] != 0.0 {
                child_mat = sk::Matrix::concat(&child_mat, &sk::Matrix::translate((-sc[0], -sc[1])));
            }
        }
        state.child_world_matrices[i] = child_mat;
    }

    // 2. Top-down pass: separate paint-effective world clip (starts Unbounded at root and expands
    //    `Reverse` across `SaveLayer` image filters, so offscreen nodes feeding ancestor filters or
    //    non-local backdrops are never prematurely clipped away before Damage propagation) from the
    //    strictly geometric hit-test clip (clamped to viewport, never expanded by visual filters).
    let vp_ext = Extent::from_rect(viewport_rect);
    for i in 0..n {
        let link = &plan.chain[i];
        let vs = &visuals[link.node];
        let nb = node_bindings.get(link.node);
        let self_mat = &state.world_matrices[i];

        let parent_paint_clip = match link.visual_parent {
            None => Extent::Unbounded,
            Some(p) => state.clip_world_extent[p as usize],
        };
        let parent_hit_clip = match link.visual_parent {
            None => vp_ext,
            Some(p) => state.hit_clip_world_extent[p as usize],
        };

        // `PushGroupLayer` executes BEFORE `link`'s own `ClipScope`: invert its filter via
        // `MapDirection::Reverse` so offscreen inner inputs that shift/blur into `parent_paint_clip`
        // survive clipping. Supports arbitrarily nested SaveLayer filters.
        let mut paint_clip = reverse_clip_through_layer(
            parent_paint_clip,
            vs.layer.as_ref(),
            self_mat,
            nb,
            slots,
            dpr,
        );

        // `ClipScope::Children` / `ContentAndChildren` executes INSIDE `SaveLayer`.
        let mut hit_clip = parent_hit_clip;
        if link.clip_scope.clips_children() {
            let shape = resolved_node_shape(vs, nb, slots);
            let wc = shape.local_extent(link.self_size).map_matrix(self_mat);
            paint_clip = paint_clip.intersect(wc);
            hit_clip = hit_clip.intersect_closed(wc);
        }

        state.clip_world_extent[i] = paint_clip;
        state.hit_clip_world_extent[i] = hit_clip;
    }

    // 3. Bottom-up reverse visual DFS pass: exact live `world_output`, `subtree_world_output`,
    //    and `subtree_world_hit` (incorporating portals, transforms, scrolls, and SaveLayer filters!).
    let mut children_out = vec![Extent::Empty; n];
    let mut children_hit = vec![Extent::Empty; n];

    for i in (0..n).rev() {
        let link = &plan.chain[i];
        let vs = &visuals[link.node];
        let nb = node_bindings.get(link.node);
        let self_mat = &state.world_matrices[i];
        let parent_paint_clip = match link.visual_parent {
            None => Extent::Unbounded,
            Some(p) => state.clip_world_extent[p as usize],
        };
        let parent_hit_clip = match link.visual_parent {
            None => vp_ext,
            Some(p) => state.hit_clip_world_extent[p as usize],
        };

        let local_out = compute_node_local_output(vs, link.self_size, nb, slots, dpr);
        state.local_output[i] = local_out;

        let world_self_out = local_out.map_matrix(self_mat);

        // Children clipped by this node's child clip (if any).
        let mut c_out = children_out[i];
        let mut c_hit = children_hit[i];
        if link.clip_scope.clips_children() {
            let shape = resolved_node_shape(vs, nb, slots);
            let world_clip = shape.local_extent(link.self_size).map_matrix(self_mat);
            c_out = c_out.intersect(world_clip);
            c_hit = c_hit.intersect_closed(world_clip);
        }

        let mut sub_out = world_self_out.union(c_out);

        // Apply SaveLayer backdrop / ImageFilter expansion in true world space with live CTM!
        if let Some(layer) = &vs.layer {
            match layer.bounds {
                BoundsPolicy::Unbounded => {
                    sub_out = Extent::Unbounded;
                }
                BoundsPolicy::Envelope(env) => {
                    sub_out = Extent::from_rect(env).map_matrix(self_mat);
                }
                BoundsPolicy::Auto => {
                    if layer_reads_canvas(layer) {
                        // A backdrop / INIT_WITH_PREVIOUS layer produces visible pixels across
                        // its active clip even with empty draw ops and zero children.
                        sub_out = Extent::Unbounded;
                    } else if let Some(paint_spec) = &layer.paint {
                        match resolved_paint(paint_spec, BindingTarget::LayerPaint, nb, slots) {
                            Some(sk_paint) => {
                                if layer_paint_affects_transparent_outside(sk_paint) {
                                    sub_out = Extent::Unbounded;
                                } else if let Some(imf) = sk_paint.image_filter() {
                                    let expanded = map_extent_through_filter_world(
                                        sub_out,
                                        &imf,
                                        self_mat,
                                        sk::image_filter::MapDirection::Forward,
                                        dpr,
                                    );
                                    sub_out = sub_out.union(expanded);
                                }
                                if sk_paint.mask_filter().is_some()
                                    || sk_paint.path_effect().is_some()
                                {
                                    sub_out = Extent::Unbounded;
                                }
                            }
                            None => {
                                sub_out = Extent::Unbounded;
                            }
                        }
                    }
                }
            }
        }

        // Clip node's own visible world output against ancestor paint clip (viewport clamp happens
        // only at the end of `compute_logical_damage` after forward filter & backdrop propagation).
        let clipped_world_self = world_self_out.intersect(parent_paint_clip);
        let clipped_sub_out = sub_out.intersect(parent_paint_clip);

        // Hit extent excludes pure visual filters/shadows and respects HitMode + geometric hit clip.
        let self_hit = if link.hit_mode == HitMode::Auto {
            let shape = resolved_node_shape(vs, nb, slots);
            shape.local_extent(link.self_size).map_matrix(self_mat)
        } else {
            Extent::Empty
        };
        let sub_hit = if link.hit_mode == HitMode::IgnoreSubtree {
            Extent::Empty
        } else {
            self_hit.union(c_hit).intersect_closed(parent_hit_clip)
        };

        state.world_output[i] = clipped_world_self;
        state.subtree_world_output[i] = clipped_sub_out;
        state.unclipped_subtree_world_output[i] = sub_out;
        state.subtree_world_hit[i] = sub_hit;

        if let Some(cb) = bounds.get_mut(link.node) {
            cb.local_output = local_out;
            cb.subtree_output = clipped_sub_out;
            cb.subtree_hit = sub_hit;
            cb.current_world = clipped_sub_out;
        }

        if let Some(vp) = link.visual_parent {
            let vp_i = vp as usize;
            children_out[vp_i] = children_out[vp_i].union(sub_out);
            children_hit[vp_i] = children_hit[vp_i].union(sub_hit);
        }
    }

    Ok(())
}

/// Checks if `world_pt` passes all visual ancestor clips of `chain_idx`, and tests `chain_idx`'s
/// own native Skia shape (`Rect`, `RRect::contains_point`, `Path::contains`).
#[allow(clippy::too_many_arguments)]
fn test_chain_hit(
    plan: &SpatialPlan,
    state: &SpatialState,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
    chain_idx: ChainIndex,
    world_pt: sk::Point,
    viewport_rect: sk::Rect,
) -> Option<Hit> {
    if !viewport_rect.contains(world_pt) {
        return None;
    }

    let link = &plan.chain[chain_idx as usize];
    if link.hit_mode != HitMode::Auto {
        return None;
    }

    // Verify all visual ancestors' child clips in local space.
    let mut anc = link.visual_parent;
    while let Some(a_idx) = anc {
        let a_link = &plan.chain[a_idx as usize];
        if a_link.clip_scope.clips_children() {
            let inv = state.world_matrices[a_idx as usize].invert()?;
            let local_a = checked_map_point(&inv, world_pt).ok()?;
            let a_shape =
                resolved_node_shape(&visuals[a_link.node], node_bindings.get(a_link.node), slots);
            if !a_shape.contains_point(a_link.self_size, local_a) {
                return None;
            }
        }
        anc = a_link.visual_parent;
    }

    let inv_self = state.world_matrices[chain_idx as usize].invert()?;
    let local_pt = checked_map_point(&inv_self, world_pt).ok()?;
    let self_shape = resolved_node_shape(&visuals[link.node], node_bindings.get(link.node), slots);
    if self_shape.contains_point(link.self_size, local_pt) {
        Some(Hit {
            node: link.node,
            local_position: local_pt,
        })
    } else {
        None
    }
}

/// Borrowed consistent spatial query view over a synchronized viewport.
/// Rust's borrow checker guarantees no structural tree mutations can occur while a snapshot is live.
pub struct SpatialSnapshot<'a> {
    pub(crate) viewport: ViewportId,
    pub(crate) version: u64,
    pub(crate) viewport_rect: sk::Rect,
    pub(crate) plan: &'a SpatialPlan,
    pub(crate) state: &'a SpatialState,
    pub(crate) visuals: &'a SecondaryMap<NodeId, VisualSpec>,
    pub(crate) node_bindings: &'a SecondaryMap<NodeId, NodeBindings>,
    pub(crate) slots: &'a SlotStore,
}

impl<'a> SpatialSnapshot<'a> {
    #[inline]
    pub fn viewport(&self) -> ViewportId {
        self.viewport
    }

    #[inline]
    pub fn version(&self) -> u64 {
        self.version
    }

    #[inline]
    pub fn contains(&self, node: NodeId) -> bool {
        self.plan.node_to_chain.contains_key(&node)
    }

    /// Returns the visual ancestor chain from root down to `node` (recovered on demand, zero
    /// per-`HitItem` compile-time storage).
    pub fn visual_path(&self, node: NodeId) -> Result<SmallVec<[NodeId; 8]>, SpatialError> {
        let &c_idx = self
            .plan
            .node_to_chain
            .get(&node)
            .ok_or(SpatialError::NotInVisualPlan(node))?;
        let mut path: SmallVec<[NodeId; 8]> = SmallVec::new();
        let mut cur = Some(c_idx);
        while let Some(idx) = cur {
            let link = &self.plan.chain[idx as usize];
            path.push(link.node);
            cur = link.visual_parent;
        }
        path.reverse();
        Ok(path)
    }

    /// Returns the direct visual parent of `node` (or `None` if at viewport root).
    pub fn visual_parent(&self, node: NodeId) -> Result<Option<NodeId>, SpatialError> {
        let &c_idx = self
            .plan
            .node_to_chain
            .get(&node)
            .ok_or(SpatialError::NotInVisualPlan(node))?;
        Ok(self.plan.chain[c_idx as usize]
            .visual_parent
            .map(|p| self.plan.chain[p as usize].node))
    }

    pub fn world_matrix(&self, node: NodeId) -> Result<sk::Matrix, SpatialError> {
        let &c_idx = self
            .plan
            .node_to_chain
            .get(&node)
            .ok_or(SpatialError::NotInVisualPlan(node))?;
        Ok(self.state.world_matrices[c_idx as usize])
    }

    /// Maps `point` between `from` node's local space (`None` = viewport space) and `to` node's
    /// local space (`None` = viewport space). Returns explicit `Err` on missing node or non-invertible
    /// matrix — never fabricates a fallback coordinate.
    pub fn map_point(
        &self,
        from: Option<NodeId>,
        to: Option<NodeId>,
        point: sk::Point,
    ) -> Result<sk::Point, SpatialError> {
        let world_pt = match from {
            None => point,
            Some(node) => {
                let m = self.world_matrix(node)?;
                checked_map_point(&m, point)?
            }
        };

        match to {
            None => Ok(world_pt),
            Some(node) => {
                let m = self.world_matrix(node)?;
                let inv = m.invert().ok_or(SpatialError::NonInvertibleMatrix)?;
                checked_map_point(&inv, world_pt)
            }
        }
    }

    /// Maps a local rectangle between `from` and `to` (`None` = viewport space).
    pub fn map_rect(
        &self,
        from: Option<NodeId>,
        to: Option<NodeId>,
        rect: sk::Rect,
    ) -> Result<sk::Rect, SpatialError> {
        let mut mat = match from {
            None => sk::Matrix::new_identity(),
            Some(node) => self.world_matrix(node)?,
        };
        if let Some(node) = to {
            let dst = self.world_matrix(node)?;
            let inv = dst.invert().ok_or(SpatialError::NonInvertibleMatrix)?;
            mat = sk::Matrix::concat(&inv, &mat);
        }
        match Extent::from_rect(rect).map_matrix(&mat) {
            Extent::Empty => Ok(sk::Rect::new_empty()),
            Extent::Finite(r) => Ok(r),
            Extent::Unbounded => Err(SpatialError::UnmappedPerspective),
        }
    }

    /// Topmost spatial hit test accelerated by O(1) `GroupGuard` skipping.
    pub fn hit_test_top(&self, point: sk::Point) -> Option<Hit> {
        self.hit_test_with_stats(point, true, true)
            .0
            .into_iter()
            .next()
    }

    /// Full top-to-bottom hit stack accelerated by O(1) `GroupGuard` skipping.
    pub fn hit_test(&self, point: sk::Point) -> SmallVec<[Hit; 8]> {
        self.hit_test_with_stats(point, false, true).0
    }

    /// Hit test returning diagnostic statistics; `use_guards = false` runs a brute-force scan
    /// over all `HitOp::Item` entries for differential hit-test verification.
    pub fn hit_test_with_stats(
        &self,
        point: sk::Point,
        stop_after_first: bool,
        use_guards: bool,
    ) -> (SmallVec<[Hit; 8]>, HitTestStats) {
        let mut results = SmallVec::new();
        let mut stats = HitTestStats::default();

        if !self.viewport_rect.contains(point) {
            return (results, stats);
        }

        let mut idx = self.plan.hit_ops.len();
        while idx > 0 {
            idx -= 1;
            stats.visited_ops += 1;

            match self.plan.hit_ops[idx] {
                HitOp::GroupGuard {
                    chain_idx,
                    skip_prev_to,
                } => {
                    if use_guards {
                        // Conservative closed-interval AABB test (zero magic epsilon; safe under
                        // mirrored transforms where a local left boundary maps to world right).
                        let outside = match self.state.subtree_world_hit[chain_idx as usize] {
                            Extent::Empty => true,
                            Extent::Unbounded => false,
                            Extent::Finite(r) => {
                                !(point.x >= r.left
                                    && point.x <= r.right
                                    && point.y >= r.top
                                    && point.y <= r.bottom)
                            }
                        };
                        if outside {
                            stats.skipped_groups += 1;
                            idx = skip_prev_to as usize;
                            continue;
                        }
                    }
                }
                HitOp::Item { chain_idx } => {
                    stats.tested_items += 1;
                    if let Some(hit) = test_chain_hit(
                        self.plan,
                        self.state,
                        self.visuals,
                        self.node_bindings,
                        self.slots,
                        chain_idx,
                        point,
                        self.viewport_rect,
                    ) {
                        results.push(hit);
                        if stop_after_first {
                            break;
                        }
                    }
                }
            }
        }

        (results, stats)
    }
}

/// Checked point transform that rejects projective singularities (`w ≈ 0`) and non-finite outputs.
#[inline]
pub(crate) fn checked_map_point(
    mat: &sk::Matrix,
    point: sk::Point,
) -> Result<sk::Point, SpatialError> {
    if mat.has_perspective() {
        let h = mat.map_point_to_homogeneous(point);
        if !h.x.is_finite() || !h.y.is_finite() || !h.z.is_finite() || h.z.abs() <= 1e-6 {
            return Err(SpatialError::UnmappedPerspective);
        }
    }
    let out = mat.map_point(point);
    if !out.x.is_finite() || !out.y.is_finite() {
        return Err(SpatialError::UnmappedPerspective);
    }
    Ok(out)
}

/// Expands `outer_clip` via `MapDirection::Reverse` across `layer`'s `SaveLayer` filter so
/// content/backdrops executing inside `layer` are clipped against the true inside-layer clip.
pub(crate) fn reverse_clip_through_layer(
    outer_clip: Extent,
    layer: Option<&crate::node::SaveLayerSpec>,
    self_mat: &sk::Matrix,
    nb: Option<&NodeBindings>,
    slots: &SlotStore,
    dpr: f32,
) -> Extent {
    let Some(layer) = layer else {
        return outer_clip;
    };
    if outer_clip.is_empty() || outer_clip.is_unbounded() {
        return outer_clip;
    }
    if layer.bounds == BoundsPolicy::Unbounded {
        return Extent::Unbounded;
    }
    if let Some(paint_spec) = &layer.paint {
        match resolved_paint(paint_spec, BindingTarget::LayerPaint, nb, slots) {
            Some(sk_paint) => {
                if layer_paint_affects_transparent_outside(sk_paint)
                    || sk_paint.mask_filter().is_some()
                    || sk_paint.path_effect().is_some()
                {
                    return Extent::Unbounded;
                }
                if let Some(imf) = sk_paint.image_filter() {
                    let rev = map_extent_through_filter_world(
                        outer_clip,
                        &imf,
                        self_mat,
                        sk::image_filter::MapDirection::Reverse,
                        dpr,
                    );
                    return outer_clip.union(rev);
                }
            }
            None => return Extent::Unbounded,
        }
    }
    outer_clip
}

/// Returns `true` if a `SaveLayerSpec` reads pre-existing canvas pixels (producing visible output
/// across its clip region even with zero draw ops and zero children).
#[inline]
pub(crate) fn layer_reads_canvas(layer: &crate::node::SaveLayerSpec) -> bool {
    layer.backdrop.is_some()
        || layer
            .flags
            .contains(sk::canvas::SaveLayerFlags::INIT_WITH_PREVIOUS)
}

/// Returns `true` if a `SaveLayer` paint can alter transparent background pixels outside
/// the layer's child geometry (e.g. non-alpha-preserving `ColorFilter`, `Clear`/`Src`/`SrcIn`/
/// `DstIn`/`SrcOut`/`DstATop`/`Modulate`, or custom `Blender`).
pub(crate) fn layer_paint_affects_transparent_outside(paint: &sk::Paint) -> bool {
    if let Some(cf) = paint.color_filter()
        && !cf.is_alpha_unchanged() {
            return true;
        }
    match paint.as_blend_mode() {
        None => true, // Custom SkSL Blender
        Some(mode) => matches!(
            mode,
            sk::BlendMode::Clear
                | sk::BlendMode::Src
                | sk::BlendMode::SrcIn
                | sk::BlendMode::DstIn
                | sk::BlendMode::SrcOut
                | sk::BlendMode::DstATop
                | sk::BlendMode::Modulate
        ),
    }
}

/// Checks whether a static `children` visual union fits strictly inside `clip_shape` for safe
/// compile-time static clip omission.
pub(crate) fn can_omit_static_clip(
    clip_shape: &NodeShape,
    self_size: sk::Size,
    children_static_bounds: Extent,
    children_have_dynamic_escape: bool,
) -> bool {
    if children_have_dynamic_escape {
        return false;
    }
    let Extent::Finite(child_r) = children_static_bounds else {
        return children_static_bounds.is_empty();
    };
    match clip_shape {
        NodeShape::SelfBox => {
            rect_contains_rect(sk::Rect::from_wh(self_size.width, self_size.height), child_r)
        }
        NodeShape::SelfRRect { radii, inset } => resolve_self_rrect(self_size, *radii, *inset)
            .and_then(|rr| crate::types::rrect_safe_inner_rect(&rr))
            .is_some_and(|safe| rect_contains_rect(safe, child_r)),
        NodeShape::Rect(r) => rect_contains_rect(*r, child_r),
        NodeShape::RRect(rr) => {
            if let Some(safe) = crate::types::rrect_safe_inner_rect(rr) {
                rect_contains_rect(safe, child_r)
            } else {
                false
            }
        }
        NodeShape::Path(_) => false,
    }
}
