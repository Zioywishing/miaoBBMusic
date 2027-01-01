use std::collections::VecDeque;

use skia_safe::{self as sk, RoundOut};
use skia_safe::canvas::SaveLayerRec;
use slotmap::SecondaryMap;

use crate::compiler::{EffectKind, RenderPlan, RenderStep};
use crate::error::EngineError;
use crate::node::{
    BindingTarget, DrawOp, ImageSource, NodeBindings, NodeShape, OpStage, VisualSpec,
    resolve_self_rrect,
};
use crate::slots::SlotStore;
use crate::spatial::{
    SpatialState, layer_paint_affects_transparent_outside, map_extent_through_filter_world,
    resolved_image_filter, resolved_node_shape, resolved_op_shape, resolved_paint,
    resolved_picture, resolved_rect, reverse_clip_through_layer,
};
use crate::types::{
    Background, BoundsPolicy, ChainIndex, Damage, Extent, NodeId, RepaintRegion, ReplayRequest,
};

/// Zero-cost RAII guard ensuring `replay_plan` restores its own `canvas.save()` on early `?` error.
struct CanvasSaveGuard<'a> {
    canvas: &'a sk::Canvas,
    save_count: usize,
}

impl Drop for CanvasSaveGuard<'_> {
    fn drop(&mut self) {
        self.canvas.restore_to_count(self.save_count);
    }
}

/// Propagates an extent forward through visual layers' `SaveLayer` `ImageFilter`s.
/// When `include_self` is `true`, starts at `start_idx` itself (required for effects executing
/// inside `start_idx`'s own `SaveLayer`); otherwise starts at `visual_parent`.
/// Deliberately does NOT intersect historical extents with a live ancestor's `ClipScope`.
#[allow(clippy::too_many_arguments)]
fn propagate_forward_through_layers(
    start_idx: ChainIndex,
    include_self: bool,
    mut ext: Extent,
    dpr: f32,
    plan: &RenderPlan,
    state: &SpatialState,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
) -> Extent {
    if ext.is_empty() || ext.is_unbounded() {
        return ext;
    }
    let mut anc = if include_self {
        Some(start_idx)
    } else {
        plan.spatial.chain[start_idx as usize].visual_parent
    };
    while let Some(a_idx) = anc {
        let ai = a_idx as usize;
        let a_link = &plan.spatial.chain[ai];
        let a_vs = &visuals[a_link.node];
        let a_nb = node_bindings.get(a_link.node);
        let a_mat = &state.world_matrices[ai];

        if let Some(layer) = &a_vs.layer {
            match layer.bounds {
                BoundsPolicy::Unbounded => {
                    return Extent::Unbounded;
                }
                BoundsPolicy::Envelope(env) => {
                    let env_w = Extent::from_rect(env).map_matrix(a_mat);
                    ext = ext.union(env_w);
                }
                BoundsPolicy::Auto => {
                    if let Some(paint_spec) = &layer.paint {
                        if let Some(sk_paint) =
                            resolved_paint(paint_spec, BindingTarget::LayerPaint, a_nb, slots)
                        {
                            if layer_paint_affects_transparent_outside(sk_paint)
                                || sk_paint.mask_filter().is_some()
                                || sk_paint.path_effect().is_some()
                            {
                                return Extent::Unbounded;
                            }
                            if let Some(imf) = sk_paint.image_filter() {
                                let mapped = map_extent_through_filter_world(
                                    ext,
                                    &imf,
                                    a_mat,
                                    sk::image_filter::MapDirection::Forward,
                                    dpr,
                                );
                                ext = ext.union(mapped);
                            }
                        } else {
                            return Extent::Unbounded;
                        }
                    }
                }
            }
        }
        if ext.is_unbounded() {
            return Extent::Unbounded;
        }
        anc = a_link.visual_parent;
    }
    ext
}

/// Computes `(e_world, sample_input)` for a backdrop/InitWithPrevious effect.
/// `BoundsPolicy::Envelope` caps the effect's OUTPUT `e_world`, NEVER its reverse-mapped `sample_input`.
#[allow(clippy::too_many_arguments)]
fn backdrop_effect_extents(
    eff: &crate::compiler::EffectRecord,
    dpr: f32,
    plan: &RenderPlan,
    state: &SpatialState,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
) -> (Extent, Extent) {
    let ei = eff.owner as usize;
    let e_link = &plan.spatial.chain[ei];
    let e_vs = &visuals[eff.node];
    let e_nb = node_bindings.get(eff.node);
    let e_mat = &state.world_matrices[ei];

    let parent_clip = match e_link.visual_parent {
        None => Extent::Unbounded,
        Some(p) => state.clip_world_extent[p as usize],
    };
    // `SaveLayerSpec::bounds = Envelope(env)` bounds the layer's FINAL OUTPUT outside the layer;
    // apply it in output space BEFORE reverse-mapping through the layer's Paint ImageFilter so
    // inside-layer inputs (`BackdropOp`, `LayerBackdrop`, `InitWithPrevious`) are never truncated
    // by output-space coordinates!
    let outer_layer_clip = match e_vs.layer.as_ref().map(|l| l.bounds) {
        Some(BoundsPolicy::Envelope(env)) => {
            parent_clip.intersect(Extent::from_rect(env).map_matrix(e_mat))
        }
        _ => parent_clip,
    };
    let layer_clip =
        reverse_clip_through_layer(outer_layer_clip, e_vs.layer.as_ref(), e_mat, e_nb, slots, dpr);

    let e_world = match eff.kind {
        EffectKind::BackdropOp { stage, op_index } => {
            let base = match e_vs.ops(stage).get(op_index) {
                Some(DrawOp::Backdrop {
                    bounds: BoundsPolicy::Envelope(env),
                    ..
                }) => Extent::from_rect(*env).map_matrix(e_mat),
                Some(DrawOp::Backdrop {
                    bounds: BoundsPolicy::Unbounded,
                    ..
                }) => Extent::Unbounded,
                _ => {
                    let e_shape = resolved_node_shape(e_vs, e_nb, slots);
                    e_shape.local_extent(e_link.self_size).map_matrix(e_mat)
                }
            };
            base.intersect(layer_clip)
        }
        EffectKind::LayerBackdrop | EffectKind::InitWithPrevious => layer_clip,
        EffectKind::LayerFilter => unreachable!(),
    };

    if e_world.is_empty() {
        return (Extent::Empty, Extent::Empty);
    }

    // Always reverse-map the real filter from `e_world` to obtain `sample_input` (NEVER confuse
    // an output `BoundsPolicy::Envelope` with the filter's sampled input region!).
    let sample_input = match eff.kind {
        EffectKind::BackdropOp { stage, op_index } => match e_vs.ops(stage).get(op_index) {
            Some(DrawOp::Backdrop {
                bounds: BoundsPolicy::Unbounded,
                ..
            }) => Extent::Unbounded,
            Some(DrawOp::Backdrop { filter, .. }) => match resolved_image_filter(
                filter,
                BindingTarget::OpBackdropFilter {
                    stage,
                    index: op_index,
                },
                e_nb,
                slots,
            ) {
                Some(imf) => map_extent_through_filter_world(
                    e_world,
                    imf,
                    e_mat,
                    sk::image_filter::MapDirection::Reverse,
                    dpr,
                )
                .union(e_world),
                None => Extent::Unbounded,
            },
            _ => e_world,
        },
        EffectKind::LayerBackdrop => match e_vs.layer.as_ref() {
            Some(layer) if layer.bounds == BoundsPolicy::Unbounded => Extent::Unbounded,
            Some(layer) => match layer.backdrop.as_ref() {
                Some(bd) => match resolved_image_filter(bd, BindingTarget::LayerBackdrop, e_nb, slots) {
                    Some(imf) => map_extent_through_filter_world(
                        e_world,
                        imf,
                        e_mat,
                        sk::image_filter::MapDirection::Reverse,
                        dpr,
                    )
                    .union(e_world),
                    None => Extent::Unbounded,
                },
                None => e_world,
            },
            None => e_world,
        },
        EffectKind::InitWithPrevious => e_world,
        EffectKind::LayerFilter => unreachable!(),
    };

    (e_world, sample_input)
}

/// Fixpoint expansion across Backdrop / LayerBackdrop / InitWithPrevious effects AND ancestor
/// `SaveLayer` forward filters. Escalates to `Extent::Unbounded` if the convergence budget is
/// exceeded — never silently accepts an unconverged partial region.
#[allow(clippy::too_many_arguments)]
fn expand_backdrop_fixpoint(
    mut region: Extent,
    dirty_mask: Option<&[u8]>,
    mut earliest_dirty_order: u32,
    dpr: f32,
    plan: &RenderPlan,
    state: &SpatialState,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
) -> Extent {
    if region.is_empty() || region.is_unbounded() {
        return region;
    }
    let has_backdrops = plan
        .effects
        .iter()
        .any(|e| !matches!(e.kind, EffectKind::LayerFilter));
    if !has_backdrops {
        return region;
    }

    let max_iters = (plan.effects.len() + 1).min(64);
    let mut converged = false;

    for _ in 0..max_iters {
        let before = region;
        for eff in &plan.effects {
            if matches!(eff.kind, EffectKind::LayerFilter) {
                continue;
            }
            let ei = eff.owner as usize;
            let (e_world, sample_input) =
                backdrop_effect_extents(eff, dpr, plan, state, visuals, node_bindings, slots);
            if e_world.is_empty() {
                continue;
            }

            // Both `DrawOp::Backdrop` (inside `eff.owner`'s layer) and `LayerBackdrop` /
            // `InitWithPrevious` (composited out through `eff.owner`'s layer paint filter) pass
            // through `eff.owner`'s OWN `SaveLayer` filter (`include_self = true`)!
            let e_screen_out = propagate_forward_through_layers(
                eff.owner,
                true,
                e_world,
                dpr,
                plan,
                state,
                visuals,
                node_bindings,
                slots,
            );

            let triggered = match dirty_mask {
                Some(mask) => {
                    let self_dirty = mask[ei] != 0;
                    let earlier_feeds =
                        earliest_dirty_order <= eff.order && region.intersects(sample_input);
                    self_dirty || region.intersects(e_screen_out) || earlier_feeds
                }
                // Replay mode: expand whenever the requested replay region actually intersects
                // this backdrop's screen output so its `sample_input` is cleanly restored first.
                None => region.intersects(e_screen_out),
            };

            if triggered {
                let affected = propagate_forward_through_layers(
                    eff.owner,
                    true,
                    e_world.union(sample_input),
                    dpr,
                    plan,
                    state,
                    visuals,
                    node_bindings,
                    slots,
                );
                region = region.union(affected);
                earliest_dirty_order = earliest_dirty_order.min(eff.order);
                if region.is_unbounded() {
                    return Extent::Unbounded;
                }
            }
        }

        if region == before {
            converged = true;
            break;
        }
    }

    if !converged {
        return Extent::Unbounded;
    }
    region
}

/// Diagnostic counters recorded during a single `replay_frame` execution.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PaintStats {
    pub executed_steps: usize,
    pub culled_subtrees: usize,
    pub zero_alpha_skips: usize,
    pub save_layer_calls: usize,
    pub backdrop_layer_calls: usize,
    pub picture_layer_calls: usize,
    pub clip_rect_calls: usize,
    pub clip_rrect_calls: usize,
    pub clip_path_calls: usize,
    pub draw_calls: usize,
}

/// Computes `Damage` in viewport logical pixels strictly against the last **committed** world
/// bounds (`committed_world_output` / `committed_subtree_output`), leaving committed state
/// completely untouched until `PreparedFrame::commit_frame` succeeds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_logical_damage(
    full_repaint_needed: bool,
    dirty_chain_nodes: &[(ChainIndex, bool)],
    viewport_rect: sk::Rect,
    dpr: f32,
    plan: &RenderPlan,
    state: &SpatialState,
    committed_world_output: &[Extent],
    committed_subtree_output: &[Extent],
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
) -> Damage {
    if full_repaint_needed {
        return Damage::Full;
    }
    let n = plan.spatial.chain.len();
    if n == 0 || dirty_chain_nodes.is_empty() {
        return Damage::Empty;
    }
    if committed_world_output.len() != n || committed_subtree_output.len() != n {
        return Damage::Full;
    }

    // 1. Transitive BFS expansion across `anchor_dependents`, upgrading material-only (1) to
    //    coords/bounds-changed (2) cleanly across arbitrary multi-hop anchor chains.
    const DIRTY_MATERIAL: u8 = 1;
    const DIRTY_COORDS: u8 = 2;

    let mut dirty_mask = vec![0u8; n];
    let mut queue: VecDeque<ChainIndex> = VecDeque::new();

    for &(c_idx, coords_changed) in dirty_chain_nodes {
        let i = c_idx as usize;
        if i >= n {
            continue;
        }
        let flag = if coords_changed {
            DIRTY_COORDS
        } else {
            DIRTY_MATERIAL
        };
        if (dirty_mask[i] & flag) != flag {
            dirty_mask[i] |= flag;
            if coords_changed {
                queue.push_back(c_idx);
            }
        }
    }

    while let Some(c_idx) = queue.pop_front() {
        for &dep_portal in &plan.spatial.anchor_dependents[c_idx as usize] {
            let di = dep_portal as usize;
            if (dirty_mask[di] & DIRTY_COORDS) == 0 {
                dirty_mask[di] |= DIRTY_COORDS;
                queue.push_back(dep_portal);
            }
        }
    }

    // 2. Union old+new world output per dirty node and propagate forward through every visual
    //    ancestor's `SaveLayer` ImageFilter (with live CTM + DPR).
    let mut dmg = Extent::Empty;
    let mut earliest_dirty_order = u32::MAX;

    for i in 0..n {
        let mask = dirty_mask[i];
        if mask == 0 {
            continue;
        }
        let link = &plan.spatial.chain[i];
        earliest_dirty_order = earliest_dirty_order.min(link.paint_order);

        let coords = (mask & DIRTY_COORDS) != 0;
        let old_ext = if coords {
            committed_subtree_output[i]
        } else {
            committed_world_output[i]
        };
        let new_ext = if coords {
            state.subtree_world_output[i]
        } else {
            state.world_output[i]
        };

        let mut node_dmg = old_ext.union(new_ext);

        // If this node itself has a SaveLayer (e.g. its opacity/filter changed), its full
        // subtree output changed!
        if link.has_layer {
            node_dmg = node_dmg
                .union(committed_subtree_output[i])
                .union(state.subtree_world_output[i]);
        }

        node_dmg = propagate_forward_through_layers(
            i as ChainIndex,
            false,
            node_dmg,
            dpr,
            plan,
            state,
            visuals,
            node_bindings,
            slots,
        );
        dmg = dmg.union(node_dmg);
    }

    if dmg.is_empty() {
        return Damage::Empty;
    }

    // 3 & 4. Unified fixpoint closure over Backdrop effects, ancestor/self SaveLayer filters,
    //        AA padding, AND exact outward device-pixel integer rounding (matching
    //        `Damage::to_device_irect`) so even `Background::Restored` hosts strictly following
    //        `logical_damage()` never clip into an unexpanded adjacent Backdrop.
    let aa_pad = (1.0 / dpr.max(0.1)).max(0.5);
    let safe_dpr = dpr.max(1e-4);
    let has_backdrops = plan
        .effects
        .iter()
        .any(|e| !matches!(e.kind, EffectKind::LayerFilter));
    if has_backdrops {
        let max_rounds = (plan.effects.len() + 1).min(32);
        let mut converged = false;
        let mut prev_dev: Option<sk::IRect> = None;
        for _ in 0..max_rounds {
            let expanded = expand_backdrop_fixpoint(
                dmg,
                Some(&dirty_mask),
                earliest_dirty_order,
                dpr,
                plan,
                state,
                visuals,
                node_bindings,
                slots,
            );
            let Extent::Finite(exp_r) = expanded else {
                dmg = expanded;
                converged = true;
                break;
            };
            let target_dev: sk::IRect = match prev_dev {
                None => sk::Rect::from_ltrb(
                    (exp_r.left - aa_pad) * safe_dpr,
                    (exp_r.top - aa_pad) * safe_dpr,
                    (exp_r.right + aa_pad) * safe_dpr,
                    (exp_r.bottom + aa_pad) * safe_dpr,
                )
                .round_out(),
                Some(prev) if expanded == dmg => prev,
                Some(prev) => {
                    let padded: sk::IRect = sk::Rect::from_ltrb(
                        (exp_r.left - aa_pad) * safe_dpr,
                        (exp_r.top - aa_pad) * safe_dpr,
                        (exp_r.right + aa_pad) * safe_dpr,
                        (exp_r.bottom + aa_pad) * safe_dpr,
                    )
                    .round_out();
                    sk::IRect::from_ltrb(
                        prev.left.min(padded.left),
                        prev.top.min(padded.top),
                        prev.right.max(padded.right),
                        prev.bottom.max(padded.bottom),
                    )
                }
            };

            let logical_from_dev = sk::Rect::from_ltrb(
                target_dev.left as f32 / safe_dpr,
                target_dev.top as f32 / safe_dpr,
                target_dev.right as f32 / safe_dpr,
                target_dev.bottom as f32 / safe_dpr,
            );
            // Verify exact round-trip through `to_device_irect`'s scaling formula so float
            // rounding at non-power-of-two DPR (e.g. 1.5) can never step past the closed set!
            let roundtrip_dev: sk::IRect = sk::Rect::from_ltrb(
                logical_from_dev.left * safe_dpr,
                logical_from_dev.top * safe_dpr,
                logical_from_dev.right * safe_dpr,
                logical_from_dev.bottom * safe_dpr,
            )
            .round_out();

            let final_dev = sk::IRect::from_ltrb(
                target_dev.left.min(roundtrip_dev.left),
                target_dev.top.min(roundtrip_dev.top),
                target_dev.right.max(roundtrip_dev.right),
                target_dev.bottom.max(roundtrip_dev.bottom),
            );

            if prev_dev == Some(final_dev) {
                dmg = Extent::from_rect(logical_from_dev);
                converged = true;
                break;
            }
            prev_dev = Some(final_dev);
            dmg = Extent::from_rect(sk::Rect::from_ltrb(
                final_dev.left as f32 / safe_dpr,
                final_dev.top as f32 / safe_dpr,
                final_dev.right as f32 / safe_dpr,
                final_dev.bottom as f32 / safe_dpr,
            ));
        }
        if !converged {
            dmg = Extent::Unbounded;
        }
    } else {
        dmg = dmg.outset(aa_pad, aa_pad);
    }
    Damage::from_extent(dmg, viewport_rect)
}

/// Pure read-only replay of a frozen `RenderPlan` + `SpatialState` onto a native `skia_safe::Canvas`.
///
/// Contracts (enforced by caller, zero hidden babysitting):
/// - `canvas` is positioned at the viewport's device-pixel origin (caller-owned CTM is preserved,
///   never forcibly reset, so sub-atlas offsets work).
/// - `NativeDraw` callbacks must keep Canvas save/transform/clip state balanced.
/// - With `Background::Restored`, caller asserts that `request.repaint` (including any required
///   backdrop input margins reported by `logical_damage()`) is already restored.
/// - With `Background::Clear` / `Background::Restore`, `replay_plan` automatically expands the
///   replay region to cover any Backdrop `sample_input` dependencies and uses Skia's native
///   `Region` for a single disjoint pass (eliminating overlapping-rect double blending).
#[allow(clippy::too_many_arguments)]
pub(crate) fn replay_plan(
    viewport_size: sk::Size,
    dpr: f32,
    plan: &RenderPlan,
    state: &SpatialState,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
    canvas: &sk::Canvas,
    request: ReplayRequest<'_>,
) -> Result<PaintStats, EngineError> {
    let vp_dev_rect = sk::Rect::from_wh(viewport_size.width * dpr, viewport_size.height * dpr);
    let vp_dev_i: sk::IRect = vp_dev_rect.round_out();
    if vp_dev_i.is_empty() {
        return Ok(PaintStats::default());
    }

    let mut device_rects: Vec<sk::IRect> = Vec::new();
    match request.repaint {
        RepaintRegion::Full => device_rects.push(vp_dev_i),
        RepaintRegion::Rect(r) => {
            if let Some(clamped) = sk::IRect::intersect(&r, &vp_dev_i)
                && !clamped.is_empty()
            {
                device_rects.push(clamped);
            }
        }
        RepaintRegion::Rects(slice) => {
            for &r in slice {
                if let Some(clamped) = sk::IRect::intersect(&r, &vp_dev_i)
                    && !clamped.is_empty()
                {
                    device_rects.push(clamped);
                }
            }
        }
    }

    let mut region = sk::Region::new();
    region.set_rects(&device_rects);
    if region.is_empty() {
        return Ok(PaintStats::default());
    }

    let inv_dpr = 1.0 / dpr.max(1e-4);

    // If the host requested a partial repaint AND provided a background restoration strategy,
    // close Backdrop input dependencies over the ACTUAL device-pixel Region (including AA padding
    // and outward integer rounding) until the device Region stops growing!
    let is_full_vp = region.is_rect() && *region.bounds() == vp_dev_i;
    let can_expand_restore = !matches!(request.background, Background::Restored);
    let has_backdrops = plan
        .effects
        .iter()
        .any(|e| !matches!(e.kind, EffectKind::LayerFilter));
    if has_backdrops && !is_full_vp && can_expand_restore {
        let aa_pad = (1.0 / dpr.max(0.1)).max(0.5);
        let max_rounds = (plan.effects.len() + 1).min(32);
        let mut converged = false;
        for _ in 0..max_rounds {
            let mut grew = false;
            let current_rects: Vec<sk::IRect> = sk::region::Iterator::new(&region).collect();
            for r in current_rects {
                let req_logical = Extent::from_rect(sk::Rect::from_ltrb(
                    r.left as f32 * inv_dpr,
                    r.top as f32 * inv_dpr,
                    r.right as f32 * inv_dpr,
                    r.bottom as f32 * inv_dpr,
                ));
                let expanded = expand_backdrop_fixpoint(
                    req_logical,
                    None,
                    0,
                    dpr,
                    plan,
                    state,
                    visuals,
                    node_bindings,
                    slots,
                );
                if expanded == req_logical {
                    continue;
                }
                match expanded {
                    Extent::Unbounded => {
                        region.set_rect(vp_dev_i);
                        converged = true;
                        grew = false;
                        break;
                    }
                    Extent::Finite(exp_r) => {
                        let exp_dev = sk::Rect::from_ltrb(
                            (exp_r.left - aa_pad) * dpr,
                            (exp_r.top - aa_pad) * dpr,
                            (exp_r.right + aa_pad) * dpr,
                            (exp_r.bottom + aa_pad) * dpr,
                        )
                        .round_out();
                        if let Some(clamped) = sk::IRect::intersect(&exp_dev, &vp_dev_i)
                            && !clamped.is_empty()
                        {
                            let before = region.clone();
                            region.op_rect(clamped, sk::region::RegionOp::Union);
                            if region != before {
                                grew = true;
                            }
                        }
                    }
                    Extent::Empty => {}
                }
            }
            if !grew || (region.is_rect() && *region.bounds() == vp_dev_i) {
                converged = true;
                break;
            }
        }
        if !converged {
            region.set_rect(vp_dev_i);
        }
    }

    let mut stats = PaintStats::default();
    let _root_guard = CanvasSaveGuard {
        canvas,
        save_count: canvas.save(),
    };

    // Single-pass clip over the disjoint Skia Region (preserves caller CTM & eliminates
    // double-blending on overlapping `RepaintRegion::Rects`).
    let region_bounds = *region.bounds();
    if region.is_rect() {
        canvas.clip_irect(region_bounds, sk::ClipOp::Intersect);
        stats.clip_rect_calls += 1;
    } else {
        let mut pb = sk::PathBuilder::new();
        for disjoint_r in sk::region::Iterator::new(&region) {
            pb.add_rect(sk::Rect::from(disjoint_r), None, None);
        }
        let clip_path = pb.detach();
        canvas.clip_path(&clip_path, sk::ClipOp::Intersect, false);
        stats.clip_path_calls += 1;
    }

    // Explicit host-controlled background restoration over pairwise-disjoint device rects.
    match request.background {
        Background::Clear(color) => {
            let mut clear_paint = sk::Paint::new(color, None);
            clear_paint.set_blend_mode(sk::BlendMode::Src);
            canvas.draw_irect(region_bounds, &clear_paint);
        }
        Background::Restored => {}
        Background::Restore(cb) => {
            if region.is_rect() {
                cb(canvas, region_bounds);
            } else {
                for disjoint_r in sk::region::Iterator::new(&region) {
                    let _per_rect_guard = CanvasSaveGuard {
                        canvas,
                        save_count: canvas.save(),
                    };
                    canvas.clip_irect(disjoint_r, sk::ClipOp::Intersect);
                    cb(canvas, disjoint_r);
                }
            }
        }
    }

    if (dpr - 1.0).abs() > 1e-6 {
        canvas.scale((dpr, dpr));
    }

    let logical_cull = sk::Rect::from_ltrb(
        region_bounds.left as f32 * inv_dpr,
        region_bounds.top as f32 * inv_dpr,
        region_bounds.right as f32 * inv_dpr,
        region_bounds.bottom as f32 * inv_dpr,
    )
    .with_outset((inv_dpr, inv_dpr));

    let mut cull_stack: Vec<Extent> = Vec::with_capacity(16);
    cull_stack.push(Extent::from_rect(logical_cull));

    replay_steps_into_canvas(
        dpr,
        plan,
        state,
        visuals,
        node_bindings,
        slots,
        canvas,
        &mut cull_stack,
        &mut stats,
    )?;

    Ok(stats)
}

#[allow(clippy::too_many_arguments)]
fn replay_steps_into_canvas(
    dpr: f32,
    plan: &RenderPlan,
    state: &SpatialState,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    node_bindings: &SecondaryMap<NodeId, NodeBindings>,
    slots: &SlotStore,
    canvas: &sk::Canvas,
    cull_stack: &mut Vec<Extent>,
    stats: &mut PaintStats,
) -> Result<(), EngineError> {
    let mut pc: usize = 0;
    let mut group_layer_pushed: Vec<bool> = Vec::with_capacity(8);

    while pc < plan.steps.len() {
        stats.executed_steps += 1;
        match &plan.steps[pc] {
            RenderStep::EnterNode {
                node,
                chain_idx,
                cullable,
                zero_alpha_slot,
                skip_to,
            } => {
                let ci = *chain_idx as usize;

                if let Some(slot) = *zero_alpha_slot {
                    let alpha = *slots.get_slot(slot)?;
                    if alpha <= 0.0 {
                        stats.zero_alpha_skips += 1;
                        pc = *skip_to as usize;
                        continue;
                    }
                }

                if *cullable {
                    let cur_cull = *cull_stack.last().unwrap();
                    if !state.unclipped_subtree_world_output[ci].intersects(cur_cull) {
                        stats.culled_subtrees += 1;
                        pc = *skip_to as usize;
                        continue;
                    }
                }

                let link = &plan.spatial.chain[ci];
                let vs = &visuals[*node];
                let parent_mat = match link.visual_parent {
                    None => sk::Matrix::new_identity(),
                    Some(p) => state.child_world_matrices[p as usize],
                };
                let anchor_off = if let Some(anc) = link.anchor {
                    let anc_origin = state.world_matrices[anc as usize].map_point((0.0, 0.0));
                    let inv_p = parent_mat
                        .invert()
                        .ok_or(EngineError::Spatial(crate::error::SpatialError::NonInvertibleMatrix))?;
                    inv_p.map_point(anc_origin)
                } else {
                    sk::Point::new(0.0, 0.0)
                };
                let total_off = sk::Point::new(
                    link.local_offset.x + anchor_off.x,
                    link.local_offset.y + anchor_off.y,
                );

                canvas.save();
                if total_off.x != 0.0 || total_off.y != 0.0 {
                    canvas.translate(total_off);
                }
                let xform = vs.transform.get(slots)?;
                if !xform.is_identity() {
                    canvas.concat(xform);
                }
                pc += 1;
            }

            RenderStep::PushGroupLayer { node, chain_idx } => {
                let ci = *chain_idx as usize;
                let vs = &visuals[*node];
                let nb = node_bindings.get(*node);
                let layer = vs
                    .layer
                    .as_ref()
                    .expect("PushGroupLayer emitted only when layer is Some");

                let opacity = layer.opacity.get(slots)?.clamp(0.0, 1.0);
                if layer.is_alpha_only() && opacity >= 1.0 - 1e-6 {
                    cull_stack.push(*cull_stack.last().unwrap());
                    group_layer_pushed.push(false);
                    pc += 1;
                    continue;
                }
                let mut paint = match &layer.paint {
                    Some(p_spec) => resolved_paint(p_spec, BindingTarget::LayerPaint, nb, slots)
                        .cloned()
                        .ok_or(EngineError::ResolveFailed(
                            crate::error::ResolveError::InvalidSkiaObject("layer Paint"),
                        ))?,
                    None => sk::Paint::default(),
                };
                if (opacity - 1.0).abs() > 1e-6 {
                    paint.set_alpha_f((paint.alpha_f() * opacity).clamp(0.0, 1.0));
                }

                let backdrop_filter = match &layer.backdrop {
                    Some(b_spec) => Some(
                        resolved_image_filter(b_spec, BindingTarget::LayerBackdrop, nb, slots)
                            .ok_or(EngineError::ResolveFailed(
                                crate::error::ResolveError::InvalidSkiaObject("layer backdrop"),
                            ))?,
                    ),
                    None => None,
                };

                // Expand inner culling extent via native reverse `ImageFilter::filter_bounds`
                // so children outside the outer damage rect that feed a layer blur are NOT culled!
                let cur_cull = *cull_stack.last().unwrap();
                let inner_cull = if let Some(imf) = paint.image_filter() {
                    map_extent_through_filter_world(
                        cur_cull,
                        &imf,
                        &state.world_matrices[ci],
                        sk::image_filter::MapDirection::Reverse,
                        dpr,
                    )
                    .union(cur_cull)
                } else {
                    cur_cull
                };
                cull_stack.push(inner_cull);

                // Strictly native SaveLayerRec — NO implicit forced `canvas.clip_rect` babysit!
                let mut rec = SaveLayerRec::default().paint(&paint);
                if let Some(hint) = &layer.bounds_hint {
                    rec = rec.bounds(hint);
                }
                if let Some(bd) = backdrop_filter {
                    rec = rec.backdrop(bd).backdrop_tile_mode(layer.backdrop_tile_mode);
                }
                if let Some(cs) = &layer.color_space {
                    rec = rec.color_space(cs);
                }
                if !layer.flags.is_empty() {
                    rec = rec.flags(layer.flags);
                }
                canvas.save_layer(&rec);
                stats.save_layer_calls += 1;
                group_layer_pushed.push(true);
                pc += 1;
            }

            RenderStep::PopGroupLayer => {
                if group_layer_pushed.pop() == Some(true) {
                    canvas.restore();
                }
                cull_stack.pop();
                pc += 1;
            }

            RenderStep::RunStage {
                node,
                chain_idx,
                stage,
                folded_opacity,
            } => {
                let ci = *chain_idx as usize;
                let link = &plan.spatial.chain[ci];
                let vs = &visuals[*node];
                let nb = node_bindings.get(*node);
                let folded_alpha = match folded_opacity {
                    Some(p) => p.get(slots)?.clamp(0.0, 1.0),
                    None => 1.0,
                };

                for (op_index, op) in vs.ops(*stage).iter().enumerate() {
                    execute_draw_op(
                        vs,
                        op,
                        *stage,
                        op_index,
                        link.self_size,
                        folded_alpha,
                        nb,
                        slots,
                        stats,
                        canvas,
                    )?;
                }
                pc += 1;
            }

            RenderStep::PushClipRect { chain_idx, rect } => {
                let ci = *chain_idx as usize;
                canvas.save();
                canvas.clip_rect(*rect, sk::ClipOp::Intersect, false);
                stats.clip_rect_calls += 1;
                let world_clip = Extent::from_rect(*rect).map_matrix(&state.world_matrices[ci]);
                let cur = *cull_stack.last().unwrap();
                cull_stack.push(cur.intersect(world_clip));
                pc += 1;
            }

            RenderStep::PushClipRRect { chain_idx, rrect } => {
                let ci = *chain_idx as usize;
                canvas.save();
                canvas.clip_rrect(*rrect, sk::ClipOp::Intersect, true);
                stats.clip_rrect_calls += 1;
                let world_clip =
                    Extent::from_rect(*rrect.bounds()).map_matrix(&state.world_matrices[ci]);
                let cur = *cull_stack.last().unwrap();
                cull_stack.push(cur.intersect(world_clip));
                pc += 1;
            }

            RenderStep::PushClipDynamic { node, chain_idx } => {
                let ci = *chain_idx as usize;
                let link = &plan.spatial.chain[ci];
                let vs = &visuals[*node];
                let shape = resolved_node_shape(vs, node_bindings.get(*node), slots);
                canvas.save();
                clip_native_shape(canvas, shape, link.self_size, stats);
                let world_clip = shape
                    .local_extent(link.self_size)
                    .map_matrix(&state.world_matrices[ci]);
                let cur = *cull_stack.last().unwrap();
                cull_stack.push(cur.intersect(world_clip));
                pc += 1;
            }

            RenderStep::ApplyScroll { scroll_slot } => {
                let sc = *slots.get_slot(*scroll_slot)?;
                canvas.save();
                if sc[0] != 0.0 || sc[1] != 0.0 {
                    canvas.translate((-sc[0], -sc[1]));
                }
                pc += 1;
            }

            RenderStep::PopClipAndScroll {
                pop_clip,
                pop_scroll,
            } => {
                if *pop_scroll {
                    canvas.restore();
                }
                if *pop_clip {
                    canvas.restore();
                    cull_stack.pop();
                }
                pc += 1;
            }

            RenderStep::LeaveNode => {
                canvas.restore();
                pc += 1;
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn execute_draw_op(
    visual: &VisualSpec,
    op: &DrawOp,
    stage: OpStage,
    index: usize,
    self_size: sk::Size,
    folded_alpha: f32,
    bindings: Option<&NodeBindings>,
    slots: &SlotStore,
    stats: &mut PaintStats,
    canvas: &sk::Canvas,
) -> Result<(), EngineError> {
    match op {
        DrawOp::Shape {
            geometry, paint, ..
        } => {
            let shape = resolved_op_shape(visual, geometry, stage, index, bindings, slots);
            let base_paint = resolved_paint(
                paint,
                BindingTarget::OpShapePaint { stage, index },
                bindings,
                slots,
            )
            .ok_or(EngineError::ResolveFailed(
                crate::error::ResolveError::InvalidSkiaObject("Shape Paint"),
            ))?;
            if (folded_alpha - 1.0).abs() > 1e-6 {
                let mut p = base_paint.clone();
                p.set_alpha_f((p.alpha_f() * folded_alpha).clamp(0.0, 1.0));
                draw_native_shape(canvas, shape, self_size, &p);
            } else {
                draw_native_shape(canvas, shape, self_size, base_paint);
            }
            stats.draw_calls += 1;
        }

        DrawOp::Image {
            image,
            src,
            dst,
            sampling,
            paint,
            ..
        } => {
            let sk_img: Option<&sk::Image> = match image {
                ImageSource::Static(img) => Some(img),
                ImageSource::Slot(slot) => slots.get_slot(*slot)?.as_ref(),
            };
            let Some(img) = sk_img else {
                return Ok(());
            };
            let dst_rect = match dst {
                None => sk::Rect::from_wh(self_size.width, self_size.height),
                Some(r) => resolved_rect(
                    r,
                    BindingTarget::OpImageDst { stage, index },
                    bindings,
                    slots,
                )
                .ok_or(EngineError::ResolveFailed(
                    crate::error::ResolveError::InvalidSkiaObject("Image dst Rect"),
                ))?,
            };
            let base_paint = match paint {
                Some(p) => Some(
                    resolved_paint(
                        p,
                        BindingTarget::OpImagePaint { stage, index },
                        bindings,
                        slots,
                    )
                    .ok_or(EngineError::ResolveFailed(
                        crate::error::ResolveError::InvalidSkiaObject("Image Paint"),
                    ))?,
                ),
                None => None,
            };
            let src_ref = src.as_ref().map(|(r, c)| (r, *c));
            if (folded_alpha - 1.0).abs() > 1e-6 {
                let mut p = base_paint.cloned().unwrap_or_default();
                p.set_alpha_f((p.alpha_f() * folded_alpha).clamp(0.0, 1.0));
                canvas.draw_image_rect_with_sampling_options(img, src_ref, dst_rect, *sampling, &p);
            } else if let Some(p) = base_paint {
                canvas.draw_image_rect_with_sampling_options(img, src_ref, dst_rect, *sampling, p);
            } else {
                let default_paint = sk::Paint::default();
                canvas.draw_image_rect_with_sampling_options(
                    img,
                    src_ref,
                    dst_rect,
                    *sampling,
                    &default_paint,
                );
            }
            stats.draw_calls += 1;
        }

        DrawOp::Picture {
            picture,
            matrix,
            paint,
            ..
        } => {
            let pic = resolved_picture(
                picture,
                BindingTarget::OpPicture { stage, index },
                bindings,
                slots,
            )
            .ok_or(EngineError::ResolveFailed(
                crate::error::ResolveError::InvalidSkiaObject("Picture"),
            ))?;
            let mat = match matrix {
                Some(m) => Some(m.get(slots)?),
                None => None,
            };
            let sk_paint = match paint {
                Some(p) => Some(
                    resolved_paint(
                        p,
                        BindingTarget::OpPicturePaint { stage, index },
                        bindings,
                        slots,
                    )
                    .ok_or(EngineError::ResolveFailed(
                        crate::error::ResolveError::InvalidSkiaObject("Picture Paint"),
                    ))?,
                ),
                None => None,
            };
            // Pure native Skia draw_picture — NO implicit forced `clip_rect`!
            if sk_paint.is_some() {
                stats.picture_layer_calls += 1;
            }
            canvas.draw_picture(pic, mat, sk_paint);
            stats.draw_calls += 1;
        }

        DrawOp::Backdrop {
            filter, tile_mode, ..
        } => {
            let imf = resolved_image_filter(
                filter,
                BindingTarget::OpBackdropFilter { stage, index },
                bindings,
                slots,
            )
            .ok_or(EngineError::ResolveFailed(
                crate::error::ResolveError::InvalidSkiaObject("Backdrop ImageFilter"),
            ))?;
            let shape = resolved_node_shape(visual, bindings, slots);
            let saved = canvas.save();
            clip_native_shape(canvas, shape, self_size, stats);
            let rec = SaveLayerRec::default()
                .backdrop(imf)
                .backdrop_tile_mode(*tile_mode);
            canvas.save_layer(&rec);
            stats.backdrop_layer_calls += 1;
            canvas.restore();
            canvas.restore_to_count(saved);
        }

        DrawOp::Custom { draw, .. } => {
            #[cfg(debug_assertions)]
            let (pre_saves, pre_mat) = (canvas.save_count(), canvas.local_to_device());
            draw.draw(canvas);
            #[cfg(debug_assertions)]
            {
                debug_assert_eq!(
                    canvas.save_count(),
                    pre_saves,
                    "NativeDraw::draw must keep Skia Canvas save count balanced"
                );
                debug_assert_eq!(
                    canvas.local_to_device(),
                    pre_mat,
                    "NativeDraw::draw must keep Skia Canvas transform matrix balanced"
                );
            }
            stats.draw_calls += 1;
        }
    }

    Ok(())
}

fn draw_native_shape(canvas: &sk::Canvas, shape: &NodeShape, self_size: sk::Size, paint: &sk::Paint) {
    match shape {
        NodeShape::SelfBox => {
            canvas.draw_rect(sk::Rect::from_wh(self_size.width, self_size.height), paint);
        }
        NodeShape::SelfRRect { radii, inset } => {
            if let Some(rr) = resolve_self_rrect(self_size, *radii, *inset) {
                if rr.is_rect() {
                    canvas.draw_rect(*rr.rect(), paint);
                } else {
                    canvas.draw_rrect(rr, paint);
                }
            }
        }
        NodeShape::Rect(r) => {
            canvas.draw_rect(*r, paint);
        }
        NodeShape::RRect(rr) => {
            if rr.is_rect() {
                canvas.draw_rect(*rr.rect(), paint);
            } else {
                canvas.draw_rrect(*rr, paint);
            }
        }
        NodeShape::Path(p) => {
            canvas.draw_path(p, paint);
        }
    }
}

// A page with a rectangular cutout is otherwise sent through Skia's general
// path clip. On GLES that can allocate a fresh alpha mask for every child.
// Recognize only two nested, closed, clockwise, axis-aligned rectangles.
#[cfg(any(feature = "ganesh", test))]
fn rectangular_frame(path: &sk::Path) -> Option<(sk::Rect, sk::Rect)> {
    use sk::PathVerb as V;
    if path.fill_type() != sk::PathFillType::EvenOdd
        || path.verbs()
            != [
                V::Move,
                V::Line,
                V::Line,
                V::Line,
                V::Close,
                V::Move,
                V::Line,
                V::Line,
                V::Line,
                V::Close,
            ]
    {
        return None;
    }
    fn rect(v: &[sk::Point]) -> Option<sk::Rect> {
        let [a, b, c, d] = v else { return None };
        if !(a.x < c.x && a.y < c.y && a.y == b.y && c.x == b.x && c.y == d.y && a.x == d.x) {
            return None;
        }
        let r = sk::Rect::new(a.x, a.y, c.x, c.y);
        r.is_finite().then_some(r)
    }
    let pts = path.points();
    if pts.len() != 8 {
        return None;
    }
    let r = rect(&pts[..4])?;
    let hole = rect(&pts[4..])?;
    if !(hole.left > r.left && hole.top > r.top && hole.right < r.right && hole.bottom < r.bottom) {
        return None;
    }
    Some((r, hole))
}

fn clip_native_shape(
    canvas: &sk::Canvas,
    shape: &NodeShape,
    self_size: sk::Size,
    stats: &mut PaintStats,
) {
    match shape {
        NodeShape::SelfBox => {
            canvas.clip_rect(
                sk::Rect::from_wh(self_size.width, self_size.height),
                sk::ClipOp::Intersect,
                false,
            );
            stats.clip_rect_calls += 1;
        }
        NodeShape::SelfRRect { radii, inset } => {
            if let Some(rr) = resolve_self_rrect(self_size, *radii, *inset) {
                if rr.is_rect() {
                    canvas.clip_rect(*rr.rect(), sk::ClipOp::Intersect, false);
                    stats.clip_rect_calls += 1;
                } else {
                    canvas.clip_rrect(rr, sk::ClipOp::Intersect, true);
                    stats.clip_rrect_calls += 1;
                }
            } else {
                canvas.clip_rect(sk::Rect::new_empty(), sk::ClipOp::Intersect, false);
                stats.clip_rect_calls += 1;
            }
        }
        NodeShape::Rect(r) => {
            canvas.clip_rect(*r, sk::ClipOp::Intersect, false);
            stats.clip_rect_calls += 1;
        }
        NodeShape::RRect(rr) => {
            if rr.is_rect() {
                canvas.clip_rect(*rr.rect(), sk::ClipOp::Intersect, false);
                stats.clip_rect_calls += 1;
            } else {
                canvas.clip_rrect(*rr, sk::ClipOp::Intersect, true);
                stats.clip_rrect_calls += 1;
            }
        }
        NodeShape::Path(p) => {
            // Keep hit geometry, CPU rendering and all other paths unchanged.
            #[cfg(feature = "ganesh")]
            if canvas.local_to_device_as_3x3().is_scale_translate()
                && let Some((outer, inner)) = rectangular_frame(p)
                && canvas.recording_context().is_some()
            {
                canvas.clip_rect(outer, sk::ClipOp::Intersect, true);
                canvas.clip_rect(inner, sk::ClipOp::Difference, true);
                stats.clip_rect_calls += 2;
                return;
            }
            canvas.clip_path(p, sk::ClipOp::Intersect, true);
            stats.clip_path_calls += 1;
        }
    }
}

#[cfg(test)]
mod rectangular_frame_tests {
    use super::*;
    #[test]
    fn recognizes_only_strictly_nested_even_odd_pairs() {
        use sk::{PathBuilder, PathFillType as F, Rect};
        let page = Rect::from_wh(1138., 711.);
        let hole = Rect::from_xywh(32., 118.59375, 674., 379.125);
        let pair = |kind, b| {
            let mut p = PathBuilder::new_with_fill_type(kind);
            p.add_rect(page, None, None)
                .add_rect(b, None, None)
                .detach()
        };
        assert_eq!(
            rectangular_frame(&pair(F::EvenOdd, hole)),
            Some((page, hole))
        );
        for r in [
            page,
            Rect::from_xywh(0., 1., 10., 10.),
            Rect::from_xywh(-4., 1., 80., 90.),
            Rect::from_xywh(5., 600., 440., 380.),
        ] {
            assert_eq!(rectangular_frame(&pair(F::EvenOdd, r)), None);
        }
        for k in [F::Winding, F::InverseWinding, F::InverseEvenOdd] {
            assert_eq!(rectangular_frame(&pair(k, hole)), None);
        }
        let mut p = PathBuilder::new_with_fill_type(F::EvenOdd);
        p.add_rect(page, None, None)
            .move_to((1., 2.))
            .line_to((4., 3.))
            .line_to((3., 4.))
            .line_to((2., 4.))
            .close();
        assert_eq!(rectangular_frame(&p.detach()), None);
    }
}
