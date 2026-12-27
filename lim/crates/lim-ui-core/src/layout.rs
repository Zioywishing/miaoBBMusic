use std::cell::Cell;

use slotmap::{SecondaryMap, SlotMap, SparseSecondaryMap};
use taffy::{
    AvailableSpace, BlockContext, Cache, CacheTree, CalcHandle, DetailedGridInfo,
    DetailedLayoutInfo, Display, Layout, LayoutBlockContainer, LayoutContainingBlock,
    LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree,
    Position, RequestedAxis, RunMode, Size, SizingMode, Style, TraversePartialTree, TraverseTree,
    compute_block_layout, compute_cached_layout, compute_flexbox_layout, compute_grid_layout,
    compute_hidden_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout,
    round_layout,
};

use crate::error::EngineError;
use crate::node::LayoutNode;
use crate::types::{NodeDirtyFlags, NodeId};

/// Host-supplied resolver for CSS `calc()` values stored inside `taffy::Style`.
/// When a style references a `calc()` handle and no resolver is installed, layout explicitly
/// fails with `EngineError::MissingCalcResolver` instead of silently returning `0.0`.
pub trait CalcResolver {
    fn resolve(&self, handle: CalcHandle, basis: f32) -> f32;
}

/// Native-level leaf measurement callback receiving full `taffy::LayoutInput` and returning full
/// `taffy::LayoutOutput` (baselines, content size, overflow) without artificial `Send + Sync`.
pub type MeasureFn = Box<dyn FnMut(&Style, LayoutInput) -> LayoutOutput>;

/// General custom container / leaf layout extension (e.g. `SkParagraph` with inline UI children).
///
/// Contract:
/// - During `RunMode::ComputeSize`, implementations MUST NOT commit final visual/paint state that
///   would corrupt cached `PerformLayout` output.
/// - Only direct children of `ctx.node()` may be measured or positioned via `LayoutContext`.
pub trait CustomLayout {
    fn layout(
        &mut self,
        ctx: &mut LayoutContext<'_, '_>,
        input: LayoutInput,
    ) -> Result<LayoutOutput, EngineError>;
}

/// Simple adapter turning any native `MeasureFn` into a `CustomLayout`.
pub struct MeasureLayout(pub MeasureFn);

impl CustomLayout for MeasureLayout {
    fn layout(
        &mut self,
        ctx: &mut LayoutContext<'_, '_>,
        input: LayoutInput,
    ) -> Result<LayoutOutput, EngineError> {
        Ok((self.0)(ctx.style(), input))
    }
}

/// Controlled layout context handed to `CustomLayout::layout`.
/// Permits reading direct children and delegating child layout back through Taffy without exposing
/// `&mut UiEngine` or allowing arbitrary tree mutations mid-layout.
pub struct LayoutContext<'a, 'b> {
    node: NodeId,
    view: &'a mut LayoutView<'b>,
}

impl<'a, 'b> LayoutContext<'a, 'b> {
    #[inline]
    pub fn node(&self) -> NodeId {
        self.node
    }

    #[inline]
    pub fn style(&self) -> &Style {
        &self.view.styles[self.node]
    }

    #[inline]
    pub fn children(&self) -> &[NodeId] {
        &self.view.tree[self.node].children
    }

    /// Computes layout for a direct child of `self.node()` using Taffy's full pipeline.
    pub fn compute_child(
        &mut self,
        child: NodeId,
        input: LayoutInput,
    ) -> Result<LayoutOutput, EngineError> {
        if !self.view.tree[self.node].children.contains(&child) {
            return Err(EngineError::InvalidChildForCustomLayout {
                parent: self.node,
                child,
            });
        }
        Ok(self.view.compute_node_layout(child.to_taffy(), input, None))
    }

    /// Commits a direct child's computed `taffy::Layout` (typically during `RunMode::PerformLayout`)
    /// and records layout geometry diffs so downstream bounds/plan invalidation stays exact.
    pub fn set_child_layout(&mut self, child: NodeId, layout: Layout) -> Result<(), EngineError> {
        if !self.view.tree[self.node].children.contains(&child) {
            return Err(EngineError::InvalidChildForCustomLayout {
                parent: self.node,
                child,
            });
        }
        self.view.write_layout(child, layout);
        Ok(())
    }

    /// Resolves a Taffy `calc()` handle via the engine's installed `CalcResolver`.
    pub fn resolve_calc_value(&self, val: CalcHandle, basis: f32) -> f32 {
        self.view.resolve_calc_inner(val, basis)
    }

    /// Helper exposing Taffy's native `compute_leaf_layout` wired to the engine's `CalcResolver`.
    pub fn compute_leaf(
        &self,
        input: LayoutInput,
        measure_function: impl FnOnce(Size<Option<f32>>, Size<AvailableSpace>) -> Size<f32>,
    ) -> LayoutOutput {
        let style: &Style = &self.view.styles[self.node];
        compute_leaf_layout(
            input,
            style,
            |val, basis| self.view.resolve_calc_inner(val, basis),
            measure_function,
        )
    }

    /// Helper exposing Taffy's native `compute_leaf_layout` for a direct child's style.
    pub fn child_style(&self, child: NodeId) -> Result<&Style, EngineError> {
        if !self.view.tree[self.node].children.contains(&child) {
            return Err(EngineError::InvalidChildForCustomLayout {
                parent: self.node,
                child,
            });
        }
        Ok(&self.view.styles[child])
    }

    /// Reads the current committed `taffy::Layout` of a direct child.
    pub fn child_layout(&self, child: NodeId) -> Result<&Layout, EngineError> {
        if !self.view.tree[self.node].children.contains(&child) {
            return Err(EngineError::InvalidChildForCustomLayout {
                parent: self.node,
                child,
            });
        }
        Ok(&self.view.layouts[child])
    }
}

/// Exact set of nodes whose computed `taffy::Layout` actually changed during a Taffy run.
/// Drives downstream `VISUAL_BOUNDS` and `SelfSize` invalidation (never relying solely on which
/// nodes had `set_style` called, because flex/grid/percentage children resize indirectly).
#[derive(Debug, Default)]
pub(crate) struct LayoutChanges {
    pub size_changed: Vec<NodeId>,
    pub position_changed: Vec<NodeId>,
    pub box_inset_changed: Vec<NodeId>,
    pub oof_changed: bool,
}

impl LayoutChanges {
    pub fn is_empty(&self) -> bool {
        self.size_changed.is_empty()
            && self.position_changed.is_empty()
            && self.box_inset_changed.is_empty()
            && !self.oof_changed
    }
}

pub(crate) struct ChildIter<'a>(std::slice::Iter<'a, NodeId>);

impl Iterator for ChildIter<'_> {
    type Item = taffy::NodeId;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|id| id.to_taffy())
    }
}

/// Zero-copy native `taffy 0.16` adapter (Scheme A: 100% native CSS positioning & containing
/// blocks, zero `GuardedStyle` semantic hijacking, full Grid detailed info, and native `calc()`).
pub(crate) struct LayoutView<'a> {
    pub tree: &'a SlotMap<NodeId, LayoutNode>,
    pub styles: &'a SecondaryMap<NodeId, Box<Style>>,
    pub layouts: &'a mut SecondaryMap<NodeId, Layout>,
    pub unrounded_layouts: &'a mut SecondaryMap<NodeId, Layout>,
    pub caches: &'a mut SecondaryMap<NodeId, Cache>,
    pub grid_info: &'a mut SparseSecondaryMap<NodeId, DetailedLayoutInfo>,
    pub hoisted: &'a mut SparseSecondaryMap<NodeId, Vec<NodeId>>,
    pub custom: &'a mut SparseSecondaryMap<NodeId, Box<dyn CustomLayout>>,
    pub changes: &'a mut LayoutChanges,
    pub calc: Option<&'a dyn CalcResolver>,
    pub calc_missing: Cell<bool>,
    pub custom_error: Option<EngineError>,
    pub touched_nodes: Vec<NodeId>,
    pub undo_layouts: Vec<(NodeId, Option<Layout>)>,
    pub undo_unrounded: Vec<(NodeId, Option<Layout>)>,
    pub round_pixels: bool,
    pub layout_runs: usize,
}

static EMPTY_DETAILED_INFO: DetailedLayoutInfo = DetailedLayoutInfo::None;

impl<'a> LayoutView<'a> {
    pub fn compute_viewport(
        &mut self,
        root: NodeId,
        viewport_size: skia_safe::Size,
        round_pixels: bool,
    ) -> Result<(), EngineError> {
        self.calc_missing.set(false);
        self.custom_error = None;
        self.touched_nodes.clear();
        self.undo_layouts.clear();
        self.undo_unrounded.clear();
        self.round_pixels = round_pixels;
        let available = Size {
            width: AvailableSpace::Definite(viewport_size.width),
            height: AvailableSpace::Definite(viewport_size.height),
        };
        compute_root_layout(self, root.to_taffy(), available);
        if let Some(err) = self.custom_error.take() {
            self.rollback_failed_pass();
            return Err(err);
        }
        if self.calc_missing.get() {
            self.rollback_failed_pass();
            return Err(EngineError::MissingCalcResolver);
        }
        if round_pixels {
            round_layout(self, root.to_taffy());
        }
        Ok(())
    }

    fn rollback_failed_pass(&mut self) {
        for (node, prev) in self.undo_layouts.drain(..).rev() {
            match prev {
                Some(l) => {
                    self.layouts.insert(node, l);
                }
                None => {
                    self.layouts.remove(node);
                }
            }
            if let Some(cache) = self.caches.get_mut(node) {
                cache.clear();
            }
        }
        for (node, prev) in self.undo_unrounded.drain(..).rev() {
            match prev {
                Some(l) => {
                    self.unrounded_layouts.insert(node, l);
                }
                None => {
                    self.unrounded_layouts.remove(node);
                }
            }
            if let Some(cache) = self.caches.get_mut(node) {
                cache.clear();
            }
        }
        for &node in &self.touched_nodes {
            if let Some(cache) = self.caches.get_mut(node) {
                cache.clear();
            }
        }
        *self.changes = LayoutChanges::default();
    }

    #[inline]
    fn resolve_calc_inner(&self, val: CalcHandle, basis: f32) -> f32 {
        if let Some(resolver) = self.calc {
            resolver.resolve(val, basis)
        } else {
            self.calc_missing.set(true);
            0.0
        }
    }

    fn commit_final_layout(&mut self, node: NodeId, new_layout: Layout) {
        let prev = self.layouts.get(node).copied();
        self.undo_layouts.push((node, prev));
        let (size_diff, pos_diff, inset_diff) = match prev {
            None => (true, true, true),
            Some(old) => (
                old.size != new_layout.size
                    || old.scrollable_overflow_rect != new_layout.scrollable_overflow_rect,
                old.location != new_layout.location,
                old.padding != new_layout.padding || old.border != new_layout.border,
            ),
        };
        self.layouts.insert(node, new_layout);
        if size_diff {
            self.changes.size_changed.push(node);
        }
        if pos_diff {
            self.changes.position_changed.push(node);
        }
        if inset_diff {
            self.changes.box_inset_changed.push(node);
        }
    }

    fn write_layout(&mut self, node: NodeId, new_layout: Layout) {
        let prev_u = self.unrounded_layouts.get(node).copied();
        self.undo_unrounded.push((node, prev_u));
        self.unrounded_layouts.insert(node, new_layout);
        if !self.round_pixels {
            self.commit_final_layout(node, new_layout);
        }
    }

    fn compute_node_layout(
        &mut self,
        taffy_id: taffy::NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            self.clear_hoisted_children(taffy_id);
            return compute_hidden_layout(self, taffy_id);
        }

        compute_cached_layout(self, taffy_id, inputs, |tree, taffy_id, inputs| {
            tree.layout_runs += 1;
            let node = NodeId::from_taffy(taffy_id);
            tree.touched_nodes.push(node);
            let display_mode = tree.styles[node].display;
            let has_children = !tree.tree[node].children.is_empty();
            let has_custom = tree.custom.contains_key(node);

            if inputs.run_mode == RunMode::PerformLayout {
                // Clear stale hoisted OOF list on cache-miss PerformLayout (preserving cached
                // hoisted children on cache hits, and preventing stale OOF entries when switching
                // to Display::None, Leaf, or a CustomLayout with no OOF area).
                tree.clear_hoisted_children(taffy_id);
                if display_mode != Display::Grid {
                    tree.grid_info.remove(node);
                }
            }

            let mut output = if display_mode == Display::None {
                compute_hidden_layout(tree, taffy_id)
            } else if has_custom {
                // Temporarily take the custom layout handler to allow recursive child measurement
                // without aliasing `&mut LayoutView`, then unconditionally restore it.
                let mut handler = tree.custom.remove(node).expect("checked contains_key");
                let res = {
                    let mut ctx = LayoutContext { node, view: tree };
                    handler.layout(&mut ctx, inputs)
                };
                tree.custom.insert(node, handler);
                match res {
                    Ok(out) => out,
                    Err(err) => {
                        if tree.custom_error.is_none() {
                            tree.custom_error = Some(err);
                        }
                        LayoutOutput::HIDDEN
                    }
                }
            } else {
                match (display_mode, has_children) {
                    (Display::Block, true) => {
                        compute_block_layout(tree, taffy_id, inputs, block_ctx)
                    }
                    (Display::FlowRoot, true) => compute_block_layout(tree, taffy_id, inputs, None),
                    (Display::Flex, true) => compute_flexbox_layout(tree, taffy_id, inputs),
                    (Display::Grid, true) => compute_grid_layout(tree, taffy_id, inputs),
                    (_, false) => {
                        let style: &Style = &tree.styles[node];
                        compute_leaf_layout(
                            inputs,
                            style,
                            |val, basis| tree.resolve_calc_inner(val, basis),
                            |known, _| known.unwrap_or(Size::ZERO),
                        )
                    }
                    (Display::None, _) => unreachable!(),
                }
            };

            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(tree, taffy_id, &mut output);
            }
            output
        })
    }
}

impl TraversePartialTree for LayoutView<'_> {
    type ChildIter<'a>
        = ChildIter<'a>
    where
        Self: 'a;

    #[inline]
    fn child_ids(&self, parent_node_id: taffy::NodeId) -> Self::ChildIter<'_> {
        let node = NodeId::from_taffy(parent_node_id);
        ChildIter(self.tree[node].children.iter())
    }

    #[inline]
    fn child_count(&self, parent_node_id: taffy::NodeId) -> usize {
        let node = NodeId::from_taffy(parent_node_id);
        self.tree[node].children.len()
    }

    #[inline]
    fn get_child_id(&self, parent_node_id: taffy::NodeId, child_index: usize) -> taffy::NodeId {
        let node = NodeId::from_taffy(parent_node_id);
        self.tree[node].children[child_index].to_taffy()
    }
}

impl TraverseTree for LayoutView<'_> {}

impl CacheTree for LayoutView<'_> {
    #[inline]
    fn cache_get(&self, node_id: taffy::NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.caches[NodeId::from_taffy(node_id)].get(input)
    }

    #[inline]
    fn cache_store(
        &mut self,
        node_id: taffy::NodeId,
        input: &LayoutInput,
        layout_output: LayoutOutput,
    ) {
        if self.calc_missing.get() || self.custom_error.is_some() {
            return;
        }
        self.caches[NodeId::from_taffy(node_id)].store(input, layout_output);
    }

    #[inline]
    fn cache_clear(&mut self, node_id: taffy::NodeId) {
        self.caches[NodeId::from_taffy(node_id)].clear();
    }
}

impl LayoutPartialTree for LayoutView<'_> {
    type CoreContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type CustomIdent = <Style as taffy::CoreStyle>::CustomIdent;

    #[inline]
    fn get_core_container_style(&self, node_id: taffy::NodeId) -> Self::CoreContainerStyle<'_> {
        &self.styles[NodeId::from_taffy(node_id)]
    }

    #[inline]
    fn set_unrounded_layout(&mut self, node_id: taffy::NodeId, layout: &Layout) {
        self.write_layout(NodeId::from_taffy(node_id), *layout);
    }

    #[inline]
    fn resolve_calc_value(&self, val: CalcHandle, basis: f32) -> f32 {
        self.resolve_calc_inner(val, basis)
    }

    #[inline]
    fn compute_child_layout(
        &mut self,
        node_id: taffy::NodeId,
        inputs: LayoutInput,
    ) -> LayoutOutput {
        self.compute_node_layout(node_id, inputs, None)
    }
}

impl taffy::RoundTree for LayoutView<'_> {
    #[inline]
    fn get_unrounded_layout(&self, node_id: taffy::NodeId) -> Layout {
        self.unrounded_layouts
            .get(NodeId::from_taffy(node_id))
            .copied()
            .unwrap_or_default()
    }

    #[inline]
    fn set_final_layout(&mut self, node_id: taffy::NodeId, layout: &Layout) {
        self.commit_final_layout(NodeId::from_taffy(node_id), *layout);
    }

    #[inline]
    fn is_out_of_flow(&self, node_id: taffy::NodeId) -> bool {
        let style = &self.styles[NodeId::from_taffy(node_id)];
        style.display != Display::None
            && matches!(style.position, Position::Absolute | Position::Fixed)
    }

    #[inline]
    fn hoisted_child_count(&self, node_id: taffy::NodeId) -> usize {
        self.hoisted
            .get(NodeId::from_taffy(node_id))
            .map_or(0, Vec::len)
    }

    #[inline]
    fn get_hoisted_child_id(&self, node_id: taffy::NodeId, index: usize) -> taffy::NodeId {
        self.hoisted[NodeId::from_taffy(node_id)][index].to_taffy()
    }
}

impl LayoutContainingBlock for LayoutView<'_> {
    type OofItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    #[inline]
    fn get_oof_item_style(&self, node_id: taffy::NodeId) -> Self::OofItemStyle<'_> {
        &self.styles[NodeId::from_taffy(node_id)]
    }

    #[inline]
    fn clear_hoisted_children(&mut self, node_id: taffy::NodeId) {
        let node = NodeId::from_taffy(node_id);
        if let Some(list) = self.hoisted.get_mut(node)
            && !list.is_empty() {
                list.clear();
                self.changes.oof_changed = true;
            }
    }

    #[inline]
    fn add_hoisted_children(&mut self, node_id: taffy::NodeId, hoisted: &[taffy::NodeId]) {
        if hoisted.is_empty() {
            return;
        }
        let node = NodeId::from_taffy(node_id);
        if !self.hoisted.contains_key(node) {
            self.hoisted.insert(node, Vec::with_capacity(hoisted.len()));
        }
        let list = &mut self.hoisted[node];
        list.extend(hoisted.iter().map(|&id| NodeId::from_taffy(id)));
        self.changes.oof_changed = true;
    }

    #[inline]
    fn get_detailed_layout_info(&self, node_id: taffy::NodeId) -> &DetailedLayoutInfo<Self::CustomIdent> {
        let node = NodeId::from_taffy(node_id);
        if self.styles[node].display != Display::Grid {
            return &EMPTY_DETAILED_INFO;
        }
        self.grid_info.get(node).unwrap_or(&EMPTY_DETAILED_INFO)
    }
}

impl LayoutFlexboxContainer for LayoutView<'_> {
    type FlexboxContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    #[inline]
    fn get_flexbox_container_style(
        &self,
        node_id: taffy::NodeId,
    ) -> Self::FlexboxContainerStyle<'_> {
        &self.styles[NodeId::from_taffy(node_id)]
    }

    #[inline]
    fn get_flexbox_child_style(&self, child_node_id: taffy::NodeId) -> Self::FlexboxItemStyle<'_> {
        &self.styles[NodeId::from_taffy(child_node_id)]
    }
}

impl LayoutGridContainer for LayoutView<'_> {
    type GridContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    #[inline]
    fn get_grid_container_style(&self, node_id: taffy::NodeId) -> Self::GridContainerStyle<'_> {
        &self.styles[NodeId::from_taffy(node_id)]
    }

    #[inline]
    fn get_grid_child_style(&self, child_node_id: taffy::NodeId) -> Self::GridItemStyle<'_> {
        &self.styles[NodeId::from_taffy(child_node_id)]
    }

    #[inline]
    fn set_detailed_grid_info(
        &mut self,
        node_id: taffy::NodeId,
        detailed_grid_info: DetailedGridInfo<Self::CustomIdent>,
    ) {
        self.grid_info.insert(
            NodeId::from_taffy(node_id),
            DetailedLayoutInfo::Grid(Box::new(detailed_grid_info)),
        );
    }
}

impl LayoutBlockContainer for LayoutView<'_> {
    type BlockContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    #[inline]
    fn get_block_container_style(&self, node_id: taffy::NodeId) -> Self::BlockContainerStyle<'_> {
        &self.styles[NodeId::from_taffy(node_id)]
    }

    #[inline]
    fn get_block_child_style(&self, child_node_id: taffy::NodeId) -> Self::BlockItemStyle<'_> {
        &self.styles[NodeId::from_taffy(child_node_id)]
    }

    #[inline]
    fn compute_block_child_layout(
        &mut self,
        node_id: taffy::NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.compute_node_layout(node_id, inputs, block_ctx)
    }
}

/// Marks `VISUAL_BOUNDS` dirty on every node whose layout geometry actually changed, plus all its
/// structural ancestors.
pub(crate) fn propagate_layout_changes(
    tree: &mut SlotMap<NodeId, LayoutNode>,
    changes: &LayoutChanges,
) {
    let mut mark_upward = |start: NodeId| {
        let mut curr = Some(start);
        while let Some(id) = curr {
            let Some(ln) = tree.get_mut(id) else { break };
            if ln.dirty.contains(NodeDirtyFlags::VISUAL_BOUNDS) {
                break;
            }
            ln.dirty.insert(NodeDirtyFlags::VISUAL_BOUNDS);
            curr = ln.parent;
        }
    };
    for &id in &changes.size_changed {
        mark_upward(id);
    }
    for &id in &changes.position_changed {
        mark_upward(id);
    }
    for &id in &changes.box_inset_changed {
        mark_upward(id);
    }
}

/// Helper to compute intrinsic child layout input (e.g. for inline children inside a custom layout).
#[inline]
pub fn intrinsic_child_input(run_mode: RunMode, parent_size: Size<Option<f32>>) -> LayoutInput {
    LayoutInput {
        known_dimensions: Size::NONE,
        known_dimensions_are_definite: Size {
            width: true,
            height: true,
        },
        parent_size,
        available_space: Size {
            width: AvailableSpace::MaxContent,
            height: AvailableSpace::MaxContent,
        },
        sizing_mode: SizingMode::InherentSize,
        axis: RequestedAxis::Both,
        run_mode,
        vertical_margins_are_collapsible: taffy::Line::FALSE,
    }
}
