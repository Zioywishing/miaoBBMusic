use skia_safe as sk;
use slotmap::SecondaryMap;

use crate::node::{ClipScope, DrawOp, NodeShape, OpStage, VisualSpec, resolve_self_rrect};
use crate::slots::{Prop, Reactive, Slot};
use crate::spatial::{SpatialPlan, can_omit_static_clip};
use crate::types::{ChainIndex, LayerIndex, NodeId};

/// Controls optional compiler optimizations (all enabled by default; disabling lets differential
/// tests verify bit-for-bit pixel equivalence between optimized and unoptimized execution).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompilerOptions {
    pub enable_opacity_peephole: bool,
    pub enable_zero_alpha_skip: bool,
    pub enable_clip_downgrade: bool,
    pub enable_viewport_culling: bool,
}

impl Default for CompilerOptions {
    fn default() -> Self {
        Self {
            enable_opacity_peephole: true,
            enable_zero_alpha_skip: true,
            enable_clip_downgrade: true,
            enable_viewport_culling: true,
        }
    }
}

/// Diagnostic compilation counters (read-only).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CompileStats {
    pub folded_save_layers: usize,
    pub emitted_save_layers: usize,
    pub static_zero_alpha_skips: usize,
    pub omitted_clips: usize,
    pub rect_clips: usize,
    pub rrect_or_path_clips: usize,
    pub dynamic_clips: usize,
    pub cullable_nodes: usize,
    pub hit_group_guards: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectKind {
    /// Node `SaveLayer` with an `ImageFilter` (or dynamic layer paint).
    LayerFilter,
    /// `DrawOp::Backdrop` at `(stage, op_index)` clipped to the node's shape.
    BackdropOp { stage: OpStage, op_index: usize },
    /// `SaveLayerSpec::backdrop` attached to the node's group layer.
    LayerBackdrop,
    /// `SaveLayerFlags::INIT_WITH_PREVIOUS` reading prior canvas pixels into the layer.
    InitWithPrevious,
}

/// Paint-ordered record of non-local compositing effects for Prepare/Replay dependency analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EffectRecord {
    pub owner: ChainIndex,
    pub node: NodeId,
    pub scope: LayerIndex,
    pub order: u32,
    pub kind: EffectKind,
}

/// Compact flat bytecode step referencing `VisualSpec` & `SpatialState` by index (zero cloning).
#[derive(Debug, Clone)]
pub(crate) enum RenderStep {
    EnterNode {
        node: NodeId,
        chain_idx: ChainIndex,
        cullable: bool,
        /// Optional alpha-only `Prop::Slot(f32)` enabling O(1) runtime skip when `alpha <= 0.0`.
        zero_alpha_slot: Option<Slot<f32>>,
        skip_to: u32,
    },
    PushGroupLayer {
        node: NodeId,
        chain_idx: ChainIndex,
    },
    RunStage {
        node: NodeId,
        chain_idx: ChainIndex,
        stage: OpStage,
        folded_opacity: Option<Prop<f32>>,
    },
    PushClipRect {
        chain_idx: ChainIndex,
        rect: sk::Rect,
    },
    PushClipRRect {
        chain_idx: ChainIndex,
        rrect: sk::RRect,
    },
    PushClipDynamic {
        node: NodeId,
        chain_idx: ChainIndex,
    },
    ApplyScroll {
        scroll_slot: Slot<[f32; 2]>,
    },
    PopClipAndScroll {
        pop_clip: bool,
        pop_scroll: bool,
    },
    PopGroupLayer,
    LeaveNode,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct RenderPlan {
    pub steps: Vec<RenderStep>,
    pub spatial: SpatialPlan,
    pub effects: Vec<EffectRecord>,
    pub stats: CompileStats,
}

/// Compiles a validated `SpatialPlan` into a flat `RenderPlan` bytecode stream.
pub(crate) fn compile_render_plan(
    spatial: SpatialPlan,
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    options: CompilerOptions,
) -> RenderPlan {
    let n = spatial.chain.len();
    let mut plan = RenderPlan {
        steps: Vec::with_capacity(n * 4),
        spatial,
        effects: Vec::new(),
        stats: CompileStats::default(),
    };
    plan.stats.hit_group_guards = plan.spatial.hit_group_guards;

    if n == 0 {
        return plan;
    }

    // Build direct visual children ranges using the pre-order DFS structure of `spatial.chain`.
    let mut direct_children: Vec<Vec<ChainIndex>> = vec![Vec::new(); n];
    let mut roots: Vec<ChainIndex> = Vec::new();
    for (i, link) in plan.spatial.chain.iter().enumerate() {
        match link.visual_parent {
            None => roots.push(i as ChainIndex),
            Some(p) => direct_children[p as usize].push(i as ChainIndex),
        }
    }

    let mut next_layer_id: LayerIndex = 1;
    let mut paint_order_counter: u32 = 0;

    for root_idx in roots {
        emit_chain_node(
            root_idx,
            0,
            &direct_children,
            visuals,
            options,
            &mut next_layer_id,
            &mut paint_order_counter,
            &mut plan,
        );
    }

    plan
}

#[allow(clippy::too_many_arguments)]
fn emit_chain_node(
    chain_idx: ChainIndex,
    current_scope: LayerIndex,
    direct_children: &[Vec<ChainIndex>],
    visuals: &SecondaryMap<NodeId, VisualSpec>,
    options: CompilerOptions,
    next_layer_id: &mut LayerIndex,
    paint_order_counter: &mut u32,
    plan: &mut RenderPlan,
) {
    let link = plan.spatial.chain[chain_idx as usize].clone();
    let node = link.node;
    let vs = &visuals[node];
    let children = &direct_children[chain_idx as usize];
    let has_visible_children = !children.is_empty();

    // Synchronize `SpatialLink::paint_order` with `EffectRecord::order` in the exact same
    // monotonic paint-order timeline so Backdrop dependency comparisons are exact.
    plan.spatial.chain[chain_idx as usize].paint_order = *paint_order_counter;

    // Pass 2 (compile-time): Static alpha == 0.0 subtree skip (strictly for alpha-only layers!).
    if options.enable_zero_alpha_skip
        && let Some(layer) = &vs.layer
            && layer.is_alpha_only()
                && let Prop::Static(a) = layer.opacity
                    && a <= 0.0 {
                        plan.stats.static_zero_alpha_skips += 1;
                        return;
                    }

    // Pass 1: Opacity Peephole analysis (only folds when proven semantically equivalent).
    let (emit_group_layer, folded_opacity) = if options.enable_opacity_peephole {
        analyze_opacity_peephole(vs, has_visible_children)
    } else {
        (vs.layer.is_some(), None)
    };

    let zero_alpha_slot = if options.enable_zero_alpha_skip {
        vs.layer.as_ref().and_then(|layer| {
            if layer.is_alpha_only() {
                match layer.opacity {
                    Prop::Slot(s) => Some(s),
                    Prop::Static(_) => None,
                }
            } else {
                None
            }
        })
    } else {
        None
    };

    let enter_step_idx = plan.steps.len();
    let cullable = options.enable_viewport_culling;
    if cullable {
        plan.stats.cullable_nodes += 1;
    }
    plan.steps.push(RenderStep::EnterNode {
        node,
        chain_idx,
        cullable,
        zero_alpha_slot,
        skip_to: 0,
    });

    let child_scope = if emit_group_layer {
        let my_scope = *next_layer_id;
        *next_layer_id += 1;
        plan.stats.emitted_save_layers += 1;
        plan.steps.push(RenderStep::PushGroupLayer { node, chain_idx });

        if let Some(layer) = &vs.layer {
            if layer.backdrop.is_some() {
                let order = *paint_order_counter;
                *paint_order_counter += 1;
                plan.effects.push(EffectRecord {
                    owner: chain_idx,
                    node,
                    scope: current_scope,
                    order,
                    kind: EffectKind::LayerBackdrop,
                });
            }
            if layer.flags.contains(sk::canvas::SaveLayerFlags::INIT_WITH_PREVIOUS) {
                let order = *paint_order_counter;
                *paint_order_counter += 1;
                plan.effects.push(EffectRecord {
                    owner: chain_idx,
                    node,
                    scope: current_scope,
                    order,
                    kind: EffectKind::InitWithPrevious,
                });
            }
        }
        my_scope
    } else {
        if folded_opacity.is_some() {
            plan.stats.folded_save_layers += 1;
        }
        current_scope
    };

    // 1. Underlay ops
    if !vs.underlay.is_empty() {
        record_stage_effects(
            chain_idx,
            node,
            child_scope,
            OpStage::Underlay,
            &vs.underlay,
            paint_order_counter,
            plan,
        );
        plan.steps.push(RenderStep::RunStage {
            node,
            chain_idx,
            stage: OpStage::Underlay,
            folded_opacity: if vs.content.is_empty() && vs.overlay.is_empty() {
                folded_opacity
            } else {
                None
            },
        });
    }

    // 2. Content clip (when `ClipScope::Content` or `ContentAndChildren`)
    let mut active_clip_pushed = false;
    let should_push_content_clip = match vs.clip {
        ClipScope::Content => !vs.content.is_empty(),
        ClipScope::ContentAndChildren => !vs.content.is_empty() || has_visible_children,
        ClipScope::None | ClipScope::Children => false,
    };
    if should_push_content_clip {
        let decision = if !vs.content.is_empty() {
            decide_direct_clip_level(vs, link.self_size, node, chain_idx)
        } else {
            decide_children_clip_level(
                vs,
                &link,
                options.enable_clip_downgrade,
                node,
                chain_idx,
            )
        };
        active_clip_pushed = emit_clip_decision(decision, plan);
    }

    // 3. Content ops
    if !vs.content.is_empty() {
        record_stage_effects(
            chain_idx,
            node,
            child_scope,
            OpStage::Content,
            &vs.content,
            paint_order_counter,
            plan,
        );
        plan.steps.push(RenderStep::RunStage {
            node,
            chain_idx,
            stage: OpStage::Content,
            folded_opacity: if vs.underlay.is_empty() && vs.overlay.is_empty() {
                folded_opacity
            } else {
                None
            },
        });
    }

    // Pop ContentOnly clip before entering children.
    if vs.clip == ClipScope::Content && active_clip_pushed {
        plan.steps.push(RenderStep::PopClipAndScroll {
            pop_clip: true,
            pop_scroll: false,
        });
        active_clip_pushed = false;
    }

    // 4. Children clip (when `ClipScope::Children`)
    if vs.clip == ClipScope::Children && has_visible_children {
        let decision = decide_children_clip_level(
            vs,
            &link,
            options.enable_clip_downgrade,
            node,
            chain_idx,
        );
        active_clip_pushed = emit_clip_decision(decision, plan);
    }

    // 5. Scroll transform for children
    let mut pushed_scroll = false;
    if let Some(scroll_slot) = vs.scroll {
        plan.steps.push(RenderStep::ApplyScroll { scroll_slot });
        pushed_scroll = true;
    }

    // 6. Visual children (already unified & sorted by `(z_index, structural_preorder)`!)
    for &child_idx in children {
        emit_chain_node(
            child_idx,
            child_scope,
            direct_children,
            visuals,
            options,
            next_layer_id,
            paint_order_counter,
            plan,
        );
    }

    // 7. Pop children clip & scroll
    if active_clip_pushed || pushed_scroll {
        plan.steps.push(RenderStep::PopClipAndScroll {
            pop_clip: active_clip_pushed,
            pop_scroll: pushed_scroll,
        });
    }

    // 8. Overlay ops (ALWAYS outside clipping & scroll)
    if !vs.overlay.is_empty() {
        record_stage_effects(
            chain_idx,
            node,
            child_scope,
            OpStage::Overlay,
            &vs.overlay,
            paint_order_counter,
            plan,
        );
        plan.steps.push(RenderStep::RunStage {
            node,
            chain_idx,
            stage: OpStage::Overlay,
            folded_opacity: if vs.underlay.is_empty() && vs.content.is_empty() {
                folded_opacity
            } else {
                None
            },
        });
    }

    // 9. Pop group layer & record layer filter effect in post-order (resolves onto `current_scope`)
    if emit_group_layer {
        plan.steps.push(RenderStep::PopGroupLayer);
        if let Some(layer) = &vs.layer {
            let has_filter = match &layer.paint {
                Some(Reactive::Static(p)) => p.image_filter().is_some(),
                Some(Reactive::Dynamic { .. }) => true,
                None => false,
            };
            if has_filter {
                let order = *paint_order_counter;
                *paint_order_counter += 1;
                plan.effects.push(EffectRecord {
                    owner: chain_idx,
                    node,
                    scope: current_scope,
                    order,
                    kind: EffectKind::LayerFilter,
                });
            }
        }
    }

    plan.steps.push(RenderStep::LeaveNode);

    let skip_target = plan.steps.len() as u32;
    if let RenderStep::EnterNode { skip_to, .. } = &mut plan.steps[enter_step_idx] {
        *skip_to = skip_target;
    }
}

fn record_stage_effects(
    chain_idx: ChainIndex,
    node: NodeId,
    scope: LayerIndex,
    stage: OpStage,
    ops: &[DrawOp],
    paint_order_counter: &mut u32,
    plan: &mut RenderPlan,
) {
    for (op_index, op) in ops.iter().enumerate() {
        let order = *paint_order_counter;
        *paint_order_counter += 1;
        if matches!(op, DrawOp::Backdrop { .. }) {
            plan.effects.push(EffectRecord {
                owner: chain_idx,
                node,
                scope,
                order,
                kind: EffectKind::BackdropOp { stage, op_index },
            });
        }
    }
}

/// Checks whether multiplying group alpha directly into `paint` is guaranteed equivalent to an
/// offscreen `SrcOver` alpha-only `SaveLayer`.
fn can_fold_alpha_into_paint(paint: &sk::Paint) -> bool {
    paint.as_blend_mode() == Some(sk::BlendMode::SrcOver)
        && paint.color_filter().is_none()
        && paint.image_filter().is_none()
        && paint.mask_filter().is_none()
}

/// Pass 1: Opacity Peephole optimization.
/// Returns `(emit_group_layer, folded_opacity)`.
fn analyze_opacity_peephole(
    vs: &VisualSpec,
    has_visible_children: bool,
) -> (bool, Option<Prop<f32>>) {
    let Some(layer) = &vs.layer else {
        return (false, None);
    };
    if !layer.is_alpha_only() || layer.bounds_hint.is_some() || has_visible_children {
        return (true, None);
    }

    let total_ops = vs.underlay.len() + vs.content.len() + vs.overlay.len();
    if total_ops == 0 {
        return (false, None);
    }

    if total_ops == 1 {
        let single_op = vs
            .underlay
            .first()
            .or_else(|| vs.content.first())
            .or_else(|| vs.overlay.first())
            .expect("total_ops == 1");
        let foldable = match single_op {
            DrawOp::Shape {
                paint: Reactive::Static(p),
                ..
            } => can_fold_alpha_into_paint(p),
            DrawOp::Image { paint: None, .. } => true,
            DrawOp::Image {
                paint: Some(Reactive::Static(p)),
                ..
            } => can_fold_alpha_into_paint(p),
            _ => false,
        };
        if foldable {
            return (false, Some(layer.opacity));
        }
    }

    (true, None)
}

enum ClipDecision {
    Omit,
    Rect { chain_idx: ChainIndex, rect: sk::Rect },
    RRect { chain_idx: ChainIndex, rrect: sk::RRect },
    Dynamic { node: NodeId, chain_idx: ChainIndex },
}

fn decide_direct_clip_level(
    vs: &VisualSpec,
    self_size: sk::Size,
    node: NodeId,
    chain_idx: ChainIndex,
) -> ClipDecision {
    match &vs.shape {
        Reactive::Dynamic { .. } => ClipDecision::Dynamic { node, chain_idx },
        Reactive::Static(shape) => match shape {
            NodeShape::SelfBox => ClipDecision::Rect {
                chain_idx,
                rect: sk::Rect::from_wh(self_size.width, self_size.height),
            },
            NodeShape::SelfRRect { radii, inset } => {
                match resolve_self_rrect(self_size, *radii, *inset) {
                    Some(rr) => {
                        if rr.is_rect() {
                            ClipDecision::Rect {
                                chain_idx,
                                rect: *rr.rect(),
                            }
                        } else {
                            ClipDecision::RRect {
                                chain_idx,
                                rrect: rr,
                            }
                        }
                    }
                    None => ClipDecision::Rect {
                        chain_idx,
                        rect: sk::Rect::new_empty(),
                    },
                }
            }
            NodeShape::Rect(r) => ClipDecision::Rect { chain_idx, rect: *r },
            NodeShape::RRect(rr) => {
                if rr.is_rect() {
                    ClipDecision::Rect {
                        chain_idx,
                        rect: *rr.rect(),
                    }
                } else {
                    ClipDecision::RRect {
                        chain_idx,
                        rrect: *rr,
                    }
                }
            }
            NodeShape::Path(_) => ClipDecision::Dynamic { node, chain_idx },
        },
    }
}

fn decide_children_clip_level(
    vs: &VisualSpec,
    link: &crate::spatial::SpatialLink,
    enable_downgrade: bool,
    node: NodeId,
    chain_idx: ChainIndex,
) -> ClipDecision {
    if enable_downgrade && vs.scroll.is_none()
        && let Reactive::Static(shape) = &vs.shape
            && can_omit_static_clip(
                shape,
                link.self_size,
                link.static_children_output,
                link.children_have_dynamic_escape,
            ) {
                return ClipDecision::Omit;
            }
    decide_direct_clip_level(vs, link.self_size, node, chain_idx)
}

fn emit_clip_decision(decision: ClipDecision, plan: &mut RenderPlan) -> bool {
    match decision {
        ClipDecision::Omit => {
            plan.stats.omitted_clips += 1;
            false
        }
        ClipDecision::Rect { chain_idx, rect } => {
            plan.stats.rect_clips += 1;
            plan.steps.push(RenderStep::PushClipRect { chain_idx, rect });
            true
        }
        ClipDecision::RRect { chain_idx, rrect } => {
            plan.stats.rrect_or_path_clips += 1;
            plan.steps.push(RenderStep::PushClipRRect { chain_idx, rrect });
            true
        }
        ClipDecision::Dynamic { node, chain_idx } => {
            plan.stats.dynamic_clips += 1;
            plan.steps.push(RenderStep::PushClipDynamic { node, chain_idx });
            true
        }
    }
}
