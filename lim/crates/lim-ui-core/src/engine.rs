use std::cell::Cell;
use std::collections::HashMap;

use skia_safe as sk;
use slotmap::{SecondaryMap, SlotMap, SparseSecondaryMap};

use crate::compiler::{CompileStats, CompilerOptions, RenderPlan, compile_render_plan};
use crate::error::EngineError;
use crate::layout::{
    CalcResolver, CustomLayout, LayoutChanges, LayoutView, MeasureFn, MeasureLayout,
    propagate_layout_changes,
};
use crate::node::{
    ComputedBounds, LayoutNode, NodeBindings, VisualSpec, register_visual_bindings,
};
use crate::renderer::{PaintStats, compute_logical_damage, replay_plan};
use crate::slots::{BindingEffects, Slot, SlotStore, SlotType};
use crate::spatial::{
    SpatialSnapshot, SpatialState, build_spatial_plan, evaluate_spatial_state,
};
use crate::types::{
    BindingId, ChainIndex, Damage, EngineDirtyFlags, Extent, NodeDirtyFlags, NodeId, ReplayRequest,
    ViewportId,
};

pub(crate) type VisualTable = SecondaryMap<NodeId, std::rc::Rc<VisualSpec>>;

/// A retained command stream for an atomic handoff. The display list shares
/// immutable native drawing objects. No raster capture or recording is involved.
struct PriorFrame {
    plan: RenderPlan,
    state: SpatialState,
    visuals: VisualTable,
    bindings: SecondaryMap<NodeId, NodeBindings>,
    slots: SlotStore,
    selected: bool,
}

/// Diagnostic metrics exposed read-only for a viewport.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ViewportStats {
    pub total_layout_passes: usize,
    pub total_plan_compiles: usize,
    pub compile_stats: CompileStats,
}

pub(crate) struct ViewportState {
    pub root: NodeId,
    pub size: sk::Size,
    pub dpr: f32,
    pub round_pixels: bool,
    pub dirty: EngineDirtyFlags,
    prior: Option<PriorFrame>,
    commits: u64,
    pub full_repaint_needed: bool,
    pub spatial_state_dirty: bool,
    pub spatial_version: u64,
    pub plan: RenderPlan,
    pub spatial_state: SpatialState,
    /// Uncommitted node-level dirty effects accumulated since the last `commit_frame`.
    pub pending_dirty_nodes: HashMap<NodeId, BindingEffects>,
    /// Dirty `Reactive::Dynamic` bindings awaiting evaluation for this viewport (O(dirty)!).
    pub pending_bindings: Vec<crate::types::BindingId>,
    /// Committed world output baseline from the last `commit_frame` (untouched on `abort_frame`).
    pub committed_world_output: Vec<Extent>,
    pub committed_subtree_output: Vec<Extent>,
    pub total_layout_passes: usize,
    pub total_plan_compiles: usize,
}

/// Minimal, high-performance retained UI engine kernel backed directly by `taffy 0.16` and
/// `skia-safe 0.158`.
pub struct UiEngine {
    // Hot structural table
    tree: SlotMap<NodeId, LayoutNode>,

    // Split layout tables (zero Arc/Rc; independent borrow paths during Taffy layout)
    styles: SecondaryMap<NodeId, Box<taffy::Style>>,
    layouts: SecondaryMap<NodeId, taffy::Layout>,
    unrounded_layouts: SecondaryMap<NodeId, taffy::Layout>,
    caches: SecondaryMap<NodeId, taffy::Cache>,
    grid_info: SparseSecondaryMap<NodeId, taffy::DetailedLayoutInfo>,
    hoisted: SparseSecondaryMap<NodeId, Vec<NodeId>>,
    custom_layout: SparseSecondaryMap<NodeId, Box<dyn CustomLayout>>,

    // Visual & bounds tables
    visuals: crate::engine::VisualTable,
    node_bindings: SecondaryMap<NodeId, NodeBindings>,
    bounds: SecondaryMap<NodeId, ComputedBounds>,

    // Typed reactive slots & persistent resolved object cache
    slots: SlotStore,
    slot_revision: (usize, u64),
    viewports: HashMap<ViewportId, ViewportState>,
    calc_resolver: Option<Box<dyn CalcResolver>>,
    gpu_generation: u64,
    compiler_options: CompilerOptions,
}

impl Default for UiEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl UiEngine {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT_STORE: AtomicUsize = AtomicUsize::new(1);
        Self {
            tree: SlotMap::with_key(),
            styles: SecondaryMap::new(),
            layouts: SecondaryMap::new(),
            unrounded_layouts: SecondaryMap::new(),
            caches: SecondaryMap::new(),
            grid_info: SparseSecondaryMap::new(),
            hoisted: SparseSecondaryMap::new(),
            custom_layout: SparseSecondaryMap::new(),
            visuals: SecondaryMap::new(),
            node_bindings: SecondaryMap::new(),
            bounds: SecondaryMap::new(),
            slots: SlotStore::new(),
            slot_revision: (NEXT_STORE.fetch_add(1, Ordering::Relaxed), 0),
            viewports: HashMap::new(),
            calc_resolver: None,
            gpu_generation: 0,
            compiler_options: CompilerOptions::default(),
        }
    }

    pub fn compiler_options(&self) -> CompilerOptions {
        self.compiler_options
    }

    /// Updates compiler optimization switches (re-marks all viewports for plan recompile).
    pub fn set_compiler_options(&mut self, options: CompilerOptions) {
        if self.compiler_options == options {
            return;
        }
        self.compiler_options = options;
        for vp in self.viewports.values_mut() {
            vp.dirty
                .insert(EngineDirtyFlags::RENDER_PLAN | EngineDirtyFlags::PAINT);
            vp.full_repaint_needed = true;
            vp.spatial_state_dirty = true;
        }
    }

    /// Installs or clears the native Taffy `calc()` resolver.
    pub fn set_calc_resolver(&mut self, resolver: Option<Box<dyn CalcResolver>>) {
        self.calc_resolver = resolver;
        for vp in self.viewports.values_mut() {
            vp.dirty.insert(
                EngineDirtyFlags::LAYOUT | EngineDirtyFlags::RENDER_PLAN | EngineDirtyFlags::PAINT,
            );
            vp.full_repaint_needed = true;
            vp.spatial_state_dirty = true;
            vp.spatial_version = vp.spatial_version.wrapping_add(1);
        }
        for cache in self.caches.values_mut() {
            cache.clear();
        }
    }

    // ========================================================================
    // Viewport Lifecycle
    // ========================================================================

    /// Presentation serial. An aborted replay does not advance it.
    pub fn committed_frames(&self, id: ViewportId) -> Result<u64, EngineError> {
        Ok(self
            .viewports
            .get(&id)
            .ok_or(EngineError::InvalidViewport(id))?
            .commits)
    }

    /// Keep the current draw commands available while the node tree is replaced.
    /// Custom draw objects must remain immutable for the duration of the handoff.
    /// A second request before presentation keeps the original source.
    pub fn retain_frame(&mut self, id: ViewportId) -> Result<(), EngineError> {
        if self.viewports.get(&id).is_some_and(|v| v.prior.is_some()) {
            return Ok(());
        }
        self.sync_viewport(id)?;
        let vp = self
            .viewports
            .get_mut(&id)
            .ok_or(EngineError::InvalidViewport(id))?;
        let mut visuals = VisualTable::new();
        let mut bindings = SecondaryMap::new();
        for link in &vp.plan.spatial.chain {
            let n = link.node;
            visuals.insert(n, self.visuals[n].clone());
            if let Some(b) = self.node_bindings.get(n) {
                bindings.insert(n, NodeBindings { ids: b.ids.clone() });
            }
        }
        vp.prior = Some(PriorFrame {
            plan: vp.plan.clone(),
            state: vp.spatial_state.clone(),
            visuals,
            bindings,
            slots: self.slots.retain_values(),
            selected: false,
        });
        Ok(())
    }

    /// Select the retained command stream for one successful presentation,
    /// or discard it before replay. Spatial queries always see the new tree.
    pub fn select_retained_frame(
        &mut self,
        id: ViewportId,
        selected: bool,
    ) -> Result<(), EngineError> {
        let vp = self
            .viewports
            .get_mut(&id)
            .ok_or(EngineError::InvalidViewport(id))?;
        if selected {
            if let Some(prior) = &mut vp.prior {
                prior.selected = true;
                vp.full_repaint_needed = true;
                vp.dirty.insert(EngineDirtyFlags::PAINT);
            }
        } else {
            vp.prior = None;
        }
        Ok(())
    }

    pub fn create_viewport(
        &mut self,
        id: ViewportId,
        size: sk::Size,
        dpr: f32,
        root_style: taffy::Style,
    ) -> Result<NodeId, EngineError> {
        if self.viewports.contains_key(&id) {
            return Err(EngineError::ViewportAlreadyExists(id));
        }
        validate_viewport_metrics(size, dpr)?;

        let root = self.insert_node_unchecked(id, root_style, VisualSpec::default())?;
        self.viewports.insert(
            id,
            ViewportState {
                root,
                size,
                dpr,
                round_pixels: false,
                dirty: EngineDirtyFlags::LAYOUT
                    | EngineDirtyFlags::RENDER_PLAN
                    | EngineDirtyFlags::PAINT,
                prior: None,
                commits: 0,
                full_repaint_needed: true,
                spatial_state_dirty: true,
                spatial_version: 1,
                plan: RenderPlan::default(),
                spatial_state: SpatialState::default(),
                pending_dirty_nodes: HashMap::new(),
                pending_bindings: Vec::new(),
                committed_world_output: Vec::new(),
                committed_subtree_output: Vec::new(),
                total_layout_passes: 0,
                total_plan_compiles: 0,
            },
        );
        Ok(root)
    }

    /// Destroys a viewport, its root subtree, AND any detached nodes still owned by this viewport,
    /// returning all removed `NodeId`s (leaving zero orphaned nodes or stale queue ownership on
    /// future `ViewportId` reuse).
    pub fn destroy_viewport(&mut self, id: ViewportId) -> Result<Vec<NodeId>, EngineError> {
        let vp = self
            .viewports
            .remove(&id)
            .ok_or(EngineError::InvalidViewport(id))?;
        let detached_roots: Vec<NodeId> = self
            .tree
            .iter()
            .filter(|&(nid, ln)| nid != vp.root && ln.viewport == id && ln.parent.is_none())
            .map(|(nid, _)| nid)
            .collect();
        let mut removed = self.destroy_subtree_unchecked(vp.root);
        for orphan in detached_roots {
            removed.extend(self.destroy_subtree_unchecked(orphan));
        }
        Ok(removed)
    }

    pub fn viewport_root(&self, id: ViewportId) -> Result<NodeId, EngineError> {
        self.viewports
            .get(&id)
            .map(|vp| vp.root)
            .ok_or(EngineError::InvalidViewport(id))
    }

    /// Replaces the root node of `id`, safely detaching `new_root` (even if it was a descendant
    /// of the old root) before destroying the old root subtree. Forbids stealing another active
    /// viewport's root. Returns all destroyed `NodeId`s.
    pub fn set_viewport_root(
        &mut self,
        id: ViewportId,
        new_root: NodeId,
    ) -> Result<Vec<NodeId>, EngineError> {
        if !self.tree.contains_key(new_root) {
            return Err(EngineError::InvalidNode(new_root));
        }
        let old_root = self
            .viewports
            .get(&id)
            .map(|vp| vp.root)
            .ok_or(EngineError::InvalidViewport(id))?;
        if old_root == new_root {
            return Ok(Vec::new());
        }
        for (&other_vp, state) in &self.viewports {
            if other_vp != id && state.root == new_root {
                return Err(EngineError::CannotStealViewportRoot {
                    from: other_vp,
                    to: id,
                    node: new_root,
                });
            }
        }

        // Detach `new_root` BEFORE destroying `old_root` so promoting a descendant never destroys it.
        if self.tree[new_root].parent.is_some() {
            self.detach_node(new_root)?;
        }
        self.set_subtree_viewport(new_root, id);

        if let Some(vp) = self.viewports.get_mut(&id) {
            vp.root = new_root;
        }

        let removed = self.destroy_subtree_unchecked(old_root);
        self.clear_subtree_caches(new_root);
        self.enqueue_subtree_uncached_bindings(new_root, id);
        self.mark_layout_dirty_upward(new_root);
        self.mark_viewport_layout_dirty(id);
        Ok(removed)
    }

    pub fn set_viewport_size(
        &mut self,
        id: ViewportId,
        size: sk::Size,
        dpr: f32,
    ) -> Result<(), EngineError> {
        validate_viewport_metrics(size, dpr)?;
        let (root, size_changed, dpr_changed) = {
            let vp = self
                .viewports
                .get_mut(&id)
                .ok_or(EngineError::InvalidViewport(id))?;
            let sc = (vp.size.width - size.width).abs() > 1e-5
                || (vp.size.height - size.height).abs() > 1e-5;
            let dc = (vp.dpr - dpr).abs() > 1e-5;
            if !sc && !dc {
                return Ok(());
            }
            vp.prior = None;
            vp.size = size;
            vp.dpr = dpr;
            vp.full_repaint_needed = true;
            vp.spatial_state_dirty = true;
            vp.dirty.insert(EngineDirtyFlags::PAINT);
            if sc {
                vp.dirty
                    .insert(EngineDirtyFlags::LAYOUT | EngineDirtyFlags::RENDER_PLAN);
                vp.spatial_version = vp.spatial_version.wrapping_add(1);
            } else if dc {
                // DPR-only change does not invalidate logical Taffy layout!
                vp.dirty.insert(EngineDirtyFlags::RENDER_PLAN);
            }
            (vp.root, sc, dc)
        };
        let _ = dpr_changed;
        if size_changed {
            self.mark_layout_dirty_upward(root);
        }
        Ok(())
    }

    /// Toggles Taffy's native `round_layout` pass for `viewport` (default: `false`, unrounded f32).
    pub fn set_viewport_round_pixels(
        &mut self,
        id: ViewportId,
        round_pixels: bool,
    ) -> Result<(), EngineError> {
        let root = {
            let vp = self
                .viewports
                .get_mut(&id)
                .ok_or(EngineError::InvalidViewport(id))?;
            if vp.round_pixels == round_pixels {
                return Ok(());
            }
            vp.round_pixels = round_pixels;
            vp.root
        };
        // Clear caches for EVERY node owned by `id` (including detached subtrees so re-attaching
        // them later never reuses stale rounded/unrounded layouts!).
        for (nid, ln) in &self.tree {
            if ln.viewport == id
                && let Some(cache) = self.caches.get_mut(nid)
            {
                cache.clear();
            }
        }
        self.mark_layout_dirty_upward(root);
        self.mark_viewport_layout_dirty(id);
        Ok(())
    }

    pub fn viewport_stats(&self, id: ViewportId) -> Result<ViewportStats, EngineError> {
        let vp = self
            .viewports
            .get(&id)
            .ok_or(EngineError::InvalidViewport(id))?;
        Ok(ViewportStats {
            total_layout_passes: vp.total_layout_passes,
            total_plan_compiles: vp.total_plan_compiles,
            compile_stats: vp.plan.stats,
        })
    }

    pub fn spatial_version(&self, id: ViewportId) -> Result<u64, EngineError> {
        self.viewports
            .get(&id)
            .map(|vp| vp.spatial_version)
            .ok_or(EngineError::InvalidViewport(id))
    }

    // ========================================================================
    // Node Tree Lifecycle (Strict Invariants: Acyclic, Single Viewport, No Silent No-ops)
    // ========================================================================

    pub fn create_node(
        &mut self,
        viewport: ViewportId,
        style: taffy::Style,
        visual: VisualSpec,
    ) -> Result<NodeId, EngineError> {
        let _scope = crate::profile::scope("Node");
        if !self.viewports.contains_key(&viewport) {
            return Err(EngineError::InvalidViewport(viewport));
        }
        // Creating an unattached node does NOT trigger viewport layout until mounted.
        self.insert_node_unchecked(viewport, style, visual)
    }

    fn insert_node_unchecked(
        &mut self,
        viewport: ViewportId,
        style: taffy::Style,
        visual: VisualSpec,
    ) -> Result<NodeId, EngineError> {
        let id = self.tree.insert(LayoutNode::new(viewport));
        let bindings = match register_visual_bindings(id, &visual, &mut self.slots) {
            Ok(b) => b,
            Err(err) => {
                self.tree.remove(id);
                return Err(err);
            }
        };
        self.styles.insert(id, Box::new(style));
        self.layouts.insert(id, taffy::Layout::new());
        self.unrounded_layouts.insert(id, taffy::Layout::new());
        self.caches.insert(id, taffy::Cache::new());
        self.visuals.insert(id, std::rc::Rc::new(visual));
        self.node_bindings.insert(id, bindings);
        self.bounds.insert(id, ComputedBounds::default());
        Ok(id)
    }

    #[inline]
    pub fn contains_node(&self, node: NodeId) -> bool {
        self.tree.contains_key(node)
    }

    #[inline]
    pub fn node_viewport(&self, node: NodeId) -> Result<ViewportId, EngineError> {
        self.tree
            .get(node)
            .map(|ln| ln.viewport)
            .ok_or(EngineError::InvalidNode(node))
    }

    #[inline]
    pub fn parent(&self, node: NodeId) -> Result<Option<NodeId>, EngineError> {
        self.tree
            .get(node)
            .map(|ln| ln.parent)
            .ok_or(EngineError::InvalidNode(node))
    }

    #[inline]
    pub fn children(&self, node: NodeId) -> Result<&[NodeId], EngineError> {
        self.tree
            .get(node)
            .map(|ln| ln.children.as_slice())
            .ok_or(EngineError::InvalidNode(node))
    }

    #[inline]
    pub fn first_child(&self, node: NodeId) -> Result<Option<NodeId>, EngineError> {
        Ok(self.children(node)?.first().copied())
    }

    #[inline]
    pub fn last_child(&self, node: NodeId) -> Result<Option<NodeId>, EngineError> {
        Ok(self.children(node)?.last().copied())
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), EngineError> {
        self.validate_parenting(parent, child)?;
        if self.tree[child].parent.is_some() {
            self.detach_node(child)?;
        }
        self.tree[parent].children.push(child);
        self.tree[child].parent = Some(parent);
        let vp_id = self.tree[parent].viewport;
        self.enqueue_subtree_uncached_bindings(child, vp_id);
        self.mark_layout_dirty_upward(parent);
        Ok(())
    }

    pub fn insert_child(
        &mut self,
        parent: NodeId,
        index: usize,
        child: NodeId,
    ) -> Result<(), EngineError> {
        self.validate_parenting(parent, child)?;
        let already_child_of_parent = self.tree[child].parent == Some(parent);
        let max_len = if already_child_of_parent {
            self.tree[parent].children.len().saturating_sub(1)
        } else {
            self.tree[parent].children.len()
        };
        if index > max_len {
            return Err(EngineError::IndexOutOfBounds {
                parent,
                index,
                len: max_len,
            });
        }
        if self.tree[child].parent.is_some() {
            self.detach_node(child)?;
        }
        self.tree[parent].children.insert(index, child);
        self.tree[child].parent = Some(parent);
        let vp_id = self.tree[parent].viewport;
        self.enqueue_subtree_uncached_bindings(child, vp_id);
        self.mark_layout_dirty_upward(parent);
        Ok(())
    }

    pub fn insert_before(
        &mut self,
        parent: NodeId,
        child: NodeId,
        anchor: Option<NodeId>,
    ) -> Result<(), EngineError> {
        let Some(anchor_id) = anchor else {
            return self.append_child(parent, child);
        };
        self.validate_parenting(parent, child)?;
        if child == anchor_id {
            return Err(EngineError::StructuralCycle { parent, child });
        }
        if self.tree.get(anchor_id).and_then(|ln| ln.parent) != Some(parent) {
            return Err(EngineError::AnchorNotChild {
                parent,
                anchor: anchor_id,
            });
        }
        if self.tree[child].parent.is_some() {
            self.detach_node(child)?;
        }
        let idx = self.tree[parent]
            .children
            .iter()
            .position(|&c| c == anchor_id)
            .ok_or(EngineError::AnchorNotChild {
                parent,
                anchor: anchor_id,
            })?;
        self.tree[parent].children.insert(idx, child);
        self.tree[child].parent = Some(parent);
        let vp_id = self.tree[parent].viewport;
        self.enqueue_subtree_uncached_bindings(child, vp_id);
        self.mark_layout_dirty_upward(parent);
        Ok(())
    }

    pub fn detach_node(&mut self, node: NodeId) -> Result<(), EngineError> {
        let old_parent = self
            .tree
            .get(node)
            .ok_or(EngineError::InvalidNode(node))?
            .parent;
        if let Some(p) = old_parent {
            if let Some(pln) = self.tree.get_mut(p) {
                pln.children.retain(|&c| c != node);
            }
            self.tree[node].parent = None;
            self.mark_layout_dirty_upward(p);
        }
        Ok(())
    }

    /// Explicitly migrates a detached (non-root) subtree to `target_viewport`.
    pub fn move_subtree_to_viewport(
        &mut self,
        node: NodeId,
        target_viewport: ViewportId,
    ) -> Result<(), EngineError> {
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        if !self.viewports.contains_key(&target_viewport) {
            return Err(EngineError::InvalidViewport(target_viewport));
        }
        for (&vp_id, vp) in &self.viewports {
            if vp.root == node {
                return Err(EngineError::CannotStealViewportRoot {
                    from: vp_id,
                    to: target_viewport,
                    node,
                });
            }
        }
        let old_vp = self.tree[node].viewport;
        if self.tree[node].parent.is_some() {
            self.detach_node(node)?;
        }
        self.set_subtree_viewport(node, target_viewport);
        self.clear_subtree_caches(node);
        self.mark_viewport_layout_dirty(old_vp);
        self.mark_viewport_layout_dirty(target_viewport);
        Ok(())
    }

    /// Destroys `node` and its entire structural subtree, unregistering all slot bindings and
    /// returning the exact list of destroyed `NodeId`s for external routers/adapters.
    /// Rejects removing an active viewport's root (use `destroy_viewport` or `set_viewport_root`).
    pub fn remove_node(&mut self, node: NodeId) -> Result<Vec<NodeId>, EngineError> {
        let _scope = crate::profile::scope("Remove");
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        for (&vp_id, vp) in &self.viewports {
            if vp.root == node {
                return Err(EngineError::CannotRemoveViewportRoot {
                    viewport: vp_id,
                    root: node,
                });
            }
        }
        let vp_id = self.tree[node].viewport;
        if self.tree[node].parent.is_some() {
            self.detach_node(node)?;
        }
        let removed = self.destroy_subtree_unchecked(node);
        self.mark_viewport_layout_dirty(vp_id);
        Ok(removed)
    }

    fn validate_parenting(&self, parent: NodeId, child: NodeId) -> Result<(), EngineError> {
        let p_ln = self.tree.get(parent).ok_or(EngineError::InvalidNode(parent))?;
        let c_ln = self.tree.get(child).ok_or(EngineError::InvalidNode(child))?;
        if p_ln.viewport != c_ln.viewport {
            return Err(EngineError::CrossViewportParenting {
                parent,
                parent_viewport: p_ln.viewport,
                child,
                child_viewport: c_ln.viewport,
            });
        }
        if parent == child {
            return Err(EngineError::StructuralCycle { parent, child });
        }
        // Reject attaching any viewport's root as a child of another node.
        for (&vp_id, vp) in &self.viewports {
            if vp.root == child {
                return Err(EngineError::CannotStealViewportRoot {
                    from: vp_id,
                    to: p_ln.viewport,
                    node: child,
                });
            }
        }
        // Strict cycle check: `child` must NOT be an ancestor of `parent`.
        let mut cur = p_ln.parent;
        while let Some(anc) = cur {
            if anc == child {
                return Err(EngineError::StructuralCycle { parent, child });
            }
            cur = self.tree.get(anc).and_then(|ln| ln.parent);
        }
        Ok(())
    }

    fn set_subtree_viewport(&mut self, root: NodeId, viewport: ViewportId) {
        let mut stack = vec![root];
        let mut moved_bindings: Vec<BindingId> = Vec::new();
        while let Some(nid) = stack.pop() {
            if let Some(ln) = self.tree.get_mut(nid) {
                let old_vp = ln.viewport;
                if old_vp != viewport
                    && let Some(ovp) = self.viewports.get_mut(&old_vp)
                {
                    ovp.pending_dirty_nodes.remove(&nid);
                }
                ln.viewport = viewport;
                stack.extend_from_slice(&ln.children);
            }
            if let Some(nb) = self.node_bindings.get(nid) {
                for &(_, bid) in &nb.ids {
                    moved_bindings.push(bid);
                }
            }
        }
        for bid in moved_bindings {
            self.dequeue_pending_binding(bid);
            self.slots.mark_binding_dirty(bid);
        }
    }

    fn clear_subtree_caches(&mut self, root: NodeId) {
        let mut stack = vec![root];
        while let Some(nid) = stack.pop() {
            if let Some(cache) = self.caches.get_mut(nid) {
                cache.clear();
            }
            if let Some(ln) = self.tree.get(nid) {
                stack.extend_from_slice(&ln.children);
            }
        }
    }

    fn is_node_mounted_in_viewport(&self, node: NodeId, viewport: ViewportId) -> bool {
        let Some(vp) = self.viewports.get(&viewport) else {
            return false;
        };
        let vp_root = vp.root;
        let mut cur = Some(node);
        while let Some(id) = cur {
            if id == vp_root {
                return true;
            }
            let Some(ln) = self.tree.get(id) else {
                return false;
            };
            if ln.viewport != viewport {
                return false;
            }
            cur = ln.parent;
        }
        false
    }

    fn enqueue_pending_binding(&mut self, vp_id: ViewportId, bid: BindingId) {
        let Some(prev_vp) = self.slots.bindings.get(bid).map(|s| s.queued_viewport) else {
            return;
        };
        if prev_vp == Some(vp_id) {
            return;
        }
        if prev_vp.is_some() {
            self.dequeue_pending_binding(bid);
        }
        if let Some(vp) = self.viewports.get_mut(&vp_id) {
            let idx = vp.pending_bindings.len();
            vp.pending_bindings.push(bid);
            if let Some(st) = self.slots.bindings.get_mut(bid) {
                st.queued_viewport = Some(vp_id);
                st.queued_index = idx;
            }
        }
    }

    fn dequeue_pending_binding(&mut self, bid: BindingId) {
        let Some((vp_id, idx)) = self
            .slots
            .bindings
            .get_mut(bid)
            .and_then(|st| st.queued_viewport.take().map(|vp| (vp, st.queued_index)))
        else {
            return;
        };
        if let Some(vp) = self.viewports.get_mut(&vp_id)
            && idx < vp.pending_bindings.len()
            && vp.pending_bindings[idx] == bid
        {
            vp.pending_bindings.swap_remove(idx);
            if let Some(&moved) = vp.pending_bindings.get(idx)
                && let Some(mst) = self.slots.bindings.get_mut(moved)
            {
                mst.queued_index = idx;
            }
        }
    }

    fn enqueue_subtree_uncached_bindings(&mut self, root: NodeId, viewport: ViewportId) {
        let mut stack = vec![root];
        let mut to_enqueue: Vec<BindingId> = Vec::new();
        while let Some(nid) = stack.pop() {
            if let Some(ln) = self.tree.get(nid) {
                stack.extend_from_slice(&ln.children);
            }
            if let Some(nb) = self.node_bindings.get(nid) {
                for &(_, bid) in &nb.ids {
                    if let Some(state) = self.slots.bindings.get(bid)
                        && state.target.uses_cache()
                        && self.slots.resolved_cache.get(bid).is_none()
                        && state.queued_viewport != Some(viewport)
                    {
                        to_enqueue.push(bid);
                    }
                }
            }
        }
        for bid in to_enqueue {
            self.enqueue_pending_binding(viewport, bid);
        }
    }

    fn destroy_subtree_unchecked(&mut self, root: NodeId) -> Vec<NodeId> {
        let mut removed = Vec::new();
        let mut stack = vec![root];
        while let Some(nid) = stack.pop() {
            let Some(ln) = self.tree.remove(nid) else {
                continue;
            };
            removed.push(nid);
            stack.extend_from_slice(&ln.children);

            self.styles.remove(nid);
            self.layouts.remove(nid);
            self.unrounded_layouts.remove(nid);
            self.caches.remove(nid);
            self.grid_info.remove(nid);
            self.hoisted.remove(nid);
            self.custom_layout.remove(nid);
            self.visuals.remove(nid);
            if let Some(mut nb) = self.node_bindings.remove(nid) {
                for &(_, bid) in &nb.ids {
                    self.dequeue_pending_binding(bid);
                }
                nb.unregister_all(&mut self.slots);
            }
            self.bounds.remove(nid);
            if let Some(vp) = self.viewports.get_mut(&ln.viewport) {
                vp.pending_dirty_nodes.remove(&nid);
            }
        }
        removed
    }

    // ========================================================================
    // Typed Signal Slots (`PAINT` Fast Path — Zero Layout, Zero Recompile)
    // ========================================================================

    pub fn create_slot<T: SlotType>(&mut self, value: T) -> Slot<T> {
        self.slot_revision.1 = self.slot_revision.1.wrapping_add(1);
        self.slots.create_slot(value)
    }

    pub fn get_slot<T: SlotType>(&self, slot: Slot<T>) -> Result<&T, EngineError> {
        self.slots.get_slot(slot)
    }

    pub fn set_slot<T: SlotType>(&mut self, slot: Slot<T>, value: T) -> Result<bool, EngineError> {
        let mut affected: smallvec::SmallVec<[(NodeId, BindingEffects); 4]> =
            smallvec::SmallVec::new();
        let changed = self.slots.set_slot_with(slot, value, |node, effects| {
            affected.push((node, effects));
        })?;
        if changed {
            self.slot_revision.1 = self.slot_revision.1.wrapping_add(1);
            for (node, effects) in affected {
                self.record_node_slot_effect(node, effects);
            }
        }
        Ok(changed)
    }

    pub fn destroy_slot<T: SlotType>(&mut self, slot: Slot<T>) -> Result<(), EngineError> {
        self.slots.destroy_slot(slot)?;
        self.slot_revision.1 = self.slot_revision.1.wrapping_add(1);
        Ok(())
    }

    /// Store identity and change counter for retained numeric graphs. Compare
    /// for equality only. Allocation, removal and changed values invalidate it.
    #[must_use]
    pub fn slot_revision(&self) -> (usize, u64) {
        self.slot_revision
    }

    pub fn slot_count(&self) -> usize {
        self.slots.entry_count()
    }

    fn record_node_slot_effect(&mut self, node: NodeId, effects: BindingEffects) {
        let Some(vp_id) = self.tree.get(node).map(|ln| ln.viewport) else {
            return;
        };
        if let Some(vp) = self.viewports.get_mut(&vp_id) {
            vp.pending_dirty_nodes
                .entry(node)
                .and_modify(|e| *e |= effects)
                .or_insert(effects);
            vp.dirty.insert(EngineDirtyFlags::PAINT);
            if effects.intersects(
                BindingEffects::TRANSFORM
                    | BindingEffects::SCROLL
                    | BindingEffects::HIT_GEOMETRY
                    | BindingEffects::LOCAL_BOUNDS
                    | BindingEffects::FILTER
                    | BindingEffects::BACKDROP
                    | BindingEffects::COMPOSITING,
            ) {
                vp.spatial_state_dirty = true;
            }
            if effects.intersects(
                BindingEffects::TRANSFORM | BindingEffects::SCROLL | BindingEffects::HIT_GEOMETRY,
            ) {
                vp.spatial_version = vp.spatial_version.wrapping_add(1);
            }
        }
    }

    // ========================================================================
    // Layout & Visual Mutations
    // ========================================================================

    pub fn set_style(&mut self, node: NodeId, style: taffy::Style) -> Result<(), EngineError> {
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        if let Some(existing) = self.styles.get(node)
            && **existing == style {
                return Ok(());
            }
        if style.display != taffy::Display::Grid {
            self.grid_info.remove(node);
        }
        self.styles.insert(node, Box::new(style));
        self.mark_layout_dirty_upward(node);
        Ok(())
    }

    pub fn style(&self, node: NodeId) -> Result<&taffy::Style, EngineError> {
        self.styles
            .get(node)
            .map(|b| b.as_ref())
            .ok_or(EngineError::InvalidNode(node))
    }

    pub fn set_custom_layout(
        &mut self,
        node: NodeId,
        layout: Option<Box<dyn CustomLayout>>,
    ) -> Result<(), EngineError> {
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        match layout {
            Some(handler) => {
                self.custom_layout.insert(node, handler);
            }
            None => {
                self.custom_layout.remove(node);
            }
        }
        self.mark_layout_dirty_upward(node);
        Ok(())
    }

    pub fn set_measure_fn(
        &mut self,
        node: NodeId,
        measure: Option<MeasureFn>,
    ) -> Result<(), EngineError> {
        self.set_custom_layout(node, measure.map(|f| Box::new(MeasureLayout(f)) as Box<dyn CustomLayout>))
    }

    /// Explicitly marks `node` layout dirty (e.g., when an external `CustomLayout` adapter's
    /// internal text/data mutated).
    pub fn invalidate_node_layout(&mut self, node: NodeId) -> Result<(), EngineError> {
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        self.mark_layout_dirty_upward(node);
        Ok(())
    }

    /// Explicitly marks `node` visual paint dirty without running layout or plan recompile
    /// (e.g., when an external `NativeDraw` adapter changed its internal pixels).
    pub fn invalidate_node_visual(
        &mut self,
        node: NodeId,
        bounds_changed: bool,
    ) -> Result<(), EngineError> {
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        let effects = if bounds_changed {
            BindingEffects::MATERIAL | BindingEffects::LOCAL_BOUNDS
        } else {
            BindingEffects::MATERIAL
        };
        self.record_node_slot_effect(node, effects);
        Ok(())
    }

    pub fn layout(&self, node: NodeId) -> Result<&taffy::Layout, EngineError> {
        self.layouts
            .get(node)
            .ok_or(EngineError::InvalidNode(node))
    }

    /// Replaces `node`'s `VisualSpec` with strong exception safety: validates and registers all
    /// reactive bindings in `visual` before unregistering old bindings.
    /// Triggers `RENDER_PLAN | PAINT` (skips Taffy layout!).
    pub fn set_visual(&mut self, node: NodeId, visual: VisualSpec) -> Result<(), EngineError> {
        if !self.tree.contains_key(node) {
            return Err(EngineError::InvalidNode(node));
        }
        let new_bindings = register_visual_bindings(node, &visual, &mut self.slots)?;
        if let Some(mut old_bindings) = self.node_bindings.insert(node, new_bindings) {
            for &(_, bid) in &old_bindings.ids {
                self.dequeue_pending_binding(bid);
            }
            old_bindings.unregister_all(&mut self.slots);
        }
        self.visuals.insert(node, std::rc::Rc::new(visual));
        self.mark_visual_plan_dirty(node);
        Ok(())
    }

    pub fn visual(&self, node: NodeId) -> Result<&VisualSpec, EngineError> {
        self.visuals
            .get(node)
            .map(std::rc::Rc::as_ref)
            .ok_or(EngineError::InvalidNode(node))
    }

    /// Handles GPU context loss: increments `gpu_generation`, invalidates `GpuGeneration`-dependent
    /// reactive bindings, drops ONLY GPU texture-backed images (`Image::is_texture_backed()`) while
    /// preserving CPU raster images, and requests full repaint on all viewports.
    pub fn on_gpu_context_lost(&mut self) {
        self.gpu_generation = self.gpu_generation.wrapping_add(1);
        self.slots.invalidate_gpu_generation();
        for vp in self.viewports.values_mut() {
            vp.prior = None;
        }
        let affected_nodes = self.slots.invalidate_gpu_images();
        for node in affected_nodes {
            self.record_node_slot_effect(node, BindingEffects::MATERIAL);
        }
        for vp in self.viewports.values_mut() {
            vp.dirty.insert(EngineDirtyFlags::PAINT);
            vp.full_repaint_needed = true;
            vp.spatial_state_dirty = true;
            vp.spatial_version = vp.spatial_version.wrapping_add(1);
        }
    }

    // ========================================================================
    // Internal Dirty Propagation & Synchronization
    // ========================================================================

    fn mark_layout_dirty_upward(&mut self, start: NodeId) {
        let mut cur = Some(start);
        let mut vp_id = None;
        while let Some(id) = cur {
            let Some(ln) = self.tree.get_mut(id) else {
                break;
            };
            vp_id = Some(ln.viewport);
            ln.dirty
                .insert(NodeDirtyFlags::LAYOUT | NodeDirtyFlags::VISUAL_BOUNDS);
            if let Some(cache) = self.caches.get_mut(id) {
                cache.clear();
            }
            cur = ln.parent;
        }
        if let Some(vp) = vp_id {
            self.mark_viewport_layout_dirty(vp);
        }
    }

    fn mark_viewport_layout_dirty(&mut self, id: ViewportId) {
        if let Some(vp) = self.viewports.get_mut(&id) {
            vp.dirty.insert(
                EngineDirtyFlags::LAYOUT | EngineDirtyFlags::RENDER_PLAN | EngineDirtyFlags::PAINT,
            );
            vp.full_repaint_needed = true;
            vp.spatial_state_dirty = true;
            vp.spatial_version = vp.spatial_version.wrapping_add(1);
        }
    }

    fn mark_visual_plan_dirty(&mut self, node: NodeId) {
        let Some(vp_id) = self.tree.get(node).map(|ln| ln.viewport) else {
            return;
        };
        if let Some(vp) = self.viewports.get_mut(&vp_id) {
            vp.dirty
                .insert(EngineDirtyFlags::RENDER_PLAN | EngineDirtyFlags::PAINT);
            vp.full_repaint_needed = true;
            vp.spatial_state_dirty = true;
            vp.spatial_version = vp.spatial_version.wrapping_add(1);
        }
    }

    /// Absorbs all dirty bindings from `SlotStore` into per-viewport deduplicated pending queues,
    /// then evaluates ONLY dirty/uncached `Reactive::Dynamic` bindings that currently belong to
    /// AND are mounted inside `viewport` in O(dirty)!
    fn resolve_viewport_bindings(&mut self, viewport: ViewportId) -> Result<(), EngineError> {
        let _scope = crate::profile::scope("Bindings");
        let drained: Vec<_> = self.slots.drain_dirty_bindings().collect();
        for bid in drained {
            let Some((node, effects, uses_cache)) = self
                .slots
                .bindings
                .get(bid)
                .map(|s| (s.node, s.effects, s.target.uses_cache()))
            else {
                continue;
            };
            self.record_node_slot_effect(node, effects);
            if uses_cache
                && let Some(vp_id) = self.tree.get(node).map(|ln| ln.viewport)
            {
                self.enqueue_pending_binding(vp_id, bid);
            }
        }

        let pending = {
            let vp = self
                .viewports
                .get_mut(&viewport)
                .ok_or(EngineError::InvalidViewport(viewport))?;
            std::mem::take(&mut vp.pending_bindings)
        };
        // Immediately release queue ownership for every popped item so `queued_viewport` ALWAYS
        // reflects exact membership in `vp.pending_bindings`.
        for &bid in &pending {
            if let Some(st) = self.slots.bindings.get_mut(bid)
                && st.queued_viewport == Some(viewport)
            {
                st.queued_viewport = None;
                st.queued_index = 0;
            }
        }

        let gpu_gen = self.gpu_generation;
        for (idx, &bid) in pending.iter().enumerate() {
            let Some(node) = self.slots.bindings.get(bid).map(|s| s.node) else {
                continue;
            };
            let Some(cur_vp) = self.tree.get(node).map(|ln| ln.viewport) else {
                continue;
            };
            if cur_vp != viewport {
                // Node migrated out of `viewport`: hand off cleanly to its current viewport.
                self.enqueue_pending_binding(cur_vp, bid);
                continue;
            }

            // Detached/unmounted nodes have no valid Taffy layout yet — defer until mounted.
            if !self.is_node_mounted_in_viewport(node, viewport) {
                continue;
            }
            if self.slots.resolved(bid).is_some() {
                continue;
            }
            let layout = self.layouts.get(node).copied().unwrap_or_default();
            let size = sk::Size::new(layout.size.width, layout.size.height);
            if let Some(vs) = self.visuals.get(node)
                && let Err(err) = self.slots.resolve_binding(bid, vs, size, gpu_gen)
            {
                for &rem_bid in &pending[idx..] {
                    if let Some(rem_node) = self.slots.bindings.get(rem_bid).map(|s| s.node)
                        && let Some(target_vp) = self.tree.get(rem_node).map(|ln| ln.viewport)
                    {
                        self.enqueue_pending_binding(target_vp, rem_bid);
                    }
                }
                return Err(err);
            }
        }
        Ok(())
    }

    /// Synchronizes layout, reactive bindings, `RenderPlan`, and live `SpatialState` for `viewport`
    /// WITHOUT modifying `committed_world_output` or draining `pending_dirty_nodes`.
    fn sync_viewport(&mut self, viewport: ViewportId) -> Result<(), EngineError> {
        let _scope = crate::profile::scope("Sync");
        let (root, size, dpr, round_pixels, layout_dirty, plan_dirty) = {
            let vp = self
                .viewports
                .get(&viewport)
                .ok_or(EngineError::InvalidViewport(viewport))?;
            (
                vp.root,
                vp.size,
                vp.dpr,
                vp.round_pixels,
                vp.dirty.contains(EngineDirtyFlags::LAYOUT),
                vp.dirty.contains(EngineDirtyFlags::RENDER_PLAN),
            )
        };

        let mut layout_changes = LayoutChanges::default();
        if layout_dirty {
            let _scope = crate::profile::scope("Taffy");
            let mut view = LayoutView {
                tree: &self.tree,
                styles: &self.styles,
                layouts: &mut self.layouts,
                unrounded_layouts: &mut self.unrounded_layouts,
                caches: &mut self.caches,
                grid_info: &mut self.grid_info,
                hoisted: &mut self.hoisted,
                custom: &mut self.custom_layout,
                changes: &mut layout_changes,
                calc: self.calc_resolver.as_deref(),
                calc_missing: Cell::new(false),
                custom_error: None,
                touched_nodes: Vec::new(),
                undo_layouts: Vec::new(),
                undo_unrounded: Vec::new(),
                round_pixels,
                layout_runs: 0,
            };
            view.compute_viewport(root, size, round_pixels)?;
            propagate_layout_changes(&mut self.tree, &layout_changes);

            // Invalidate `SelfSize` reactive bindings for EVERY node whose Taffy size changed!
            for &node in &layout_changes.size_changed {
                self.slots.invalidate_self_size_bindings(node);
            }

            if let Some(vp) = self.viewports.get_mut(&viewport) {
                vp.dirty.remove(EngineDirtyFlags::LAYOUT);
                vp.total_layout_passes += 1;
                if !layout_changes.is_empty() {
                    vp.dirty
                        .insert(EngineDirtyFlags::RENDER_PLAN | EngineDirtyFlags::PAINT);
                    vp.full_repaint_needed = true;
                    vp.spatial_state_dirty = true;
                }
            }
        }

        // Resolve reactive bindings AFTER layout (so `SelfSize` has up-to-date dimensions) and
        // BEFORE plan compile & spatial evaluation!
        self.resolve_viewport_bindings(viewport)?;

        let needs_compile = {
            let vp = self
                .viewports
                .get(&viewport)
                .ok_or(EngineError::InvalidViewport(viewport))?;
            plan_dirty || vp.dirty.contains(EngineDirtyFlags::RENDER_PLAN)
        };

        if needs_compile {
            let _scope = crate::profile::scope("Compile");
            let spatial = build_spatial_plan(
                root,
                dpr,
                &self.tree,
                &self.styles,
                &self.layouts,
                &self.hoisted,
                &self.visuals,
                &self.node_bindings,
                &self.slots,
            )?;
            let plan = compile_render_plan(spatial, &self.visuals, self.compiler_options);
            if let Some(vp) = self.viewports.get_mut(&viewport) {
                vp.plan = plan;
                vp.dirty.remove(EngineDirtyFlags::RENDER_PLAN);
                vp.full_repaint_needed = true;
                vp.spatial_state_dirty = true;
                vp.total_plan_compiles += 1;
            }
        }

        let needs_spatial = self
            .viewports
            .get(&viewport)
            .map(|vp| vp.spatial_state_dirty)
            .unwrap_or(false);

        if needs_spatial {
            let _scope = crate::profile::scope("Spatial");
            let vp_rect = sk::Rect::from_wh(size.width, size.height);
            let vp = self
                .viewports
                .get_mut(&viewport)
                .ok_or(EngineError::InvalidViewport(viewport))?;
            evaluate_spatial_state(
                &vp.plan.spatial,
                vp_rect,
                dpr,
                &self.visuals,
                &self.node_bindings,
                &self.slots,
                &mut self.bounds,
                &mut vp.spatial_state,
            )?;
            vp.spatial_state_dirty = false;
        }

        Ok(())
    }

    // ========================================================================
    // Spatial Query Snapshot & 3-Phase Frame Protocol (Prepare -> Replay -> Commit/Abort)
    // ========================================================================

    /// Synchronizes `viewport` and returns a consistent, borrowed `SpatialSnapshot`.
    /// Never advances or consumes visual frame commit baselines.
    pub fn spatial_snapshot(
        &mut self,
        viewport: ViewportId,
    ) -> Result<SpatialSnapshot<'_>, EngineError> {
        self.sync_viewport(viewport)?;
        let vp = self
            .viewports
            .get(&viewport)
            .ok_or(EngineError::InvalidViewport(viewport))?;
        Ok(SpatialSnapshot {
            viewport,
            version: vp.spatial_version,
            viewport_rect: sk::Rect::from_wh(vp.size.width, vp.size.height),
            plan: &vp.plan.spatial,
            state: &vp.spatial_state,
            visuals: &self.visuals,
            node_bindings: &self.node_bindings,
            slots: &self.slots,
        })
    }

    /// Phase 1 (`Prepare`): runs layout/plan/reactive resolution if dirty, evaluates live spatial
    /// bounds, and derives `Damage` strictly against the last **committed** frame baseline.
    ///
    /// Does NOT consume dirty state or overwrite committed world bounds — call
    /// `PreparedFrame::commit_frame` after presentation succeeds, or drop/`abort_frame` to preserve
    /// all uncommitted changes for the next frame.
    pub fn prepare_frame(&mut self, viewport: ViewportId) -> Result<PreparedFrame<'_>, EngineError> {
        let _scope = crate::profile::scope("Prepare");
        self.sync_viewport(viewport)?;

        let logical_damage = {
            let vp = self
                .viewports
                .get(&viewport)
                .ok_or(EngineError::InvalidViewport(viewport))?;
            let vp_rect = sk::Rect::from_wh(vp.size.width, vp.size.height);
            let dirty_chain_nodes: Vec<(ChainIndex, bool)> = vp
                .pending_dirty_nodes
                .iter()
                .filter_map(|(&node, &effects)| {
                    let &c_idx = vp.plan.spatial.node_to_chain.get(&node)?;
                    let coords_or_bounds = effects.intersects(
                        BindingEffects::TRANSFORM
                            | BindingEffects::SCROLL
                            | BindingEffects::LOCAL_BOUNDS
                            | BindingEffects::FILTER
                            | BindingEffects::BACKDROP
                            | BindingEffects::COMPOSITING,
                    );
                    Some((c_idx, coords_or_bounds))
                })
                .collect();

            compute_logical_damage(
                vp.full_repaint_needed,
                &dirty_chain_nodes,
                vp_rect,
                vp.dpr,
                &vp.plan,
                &vp.spatial_state,
                &vp.committed_world_output,
                &vp.committed_subtree_output,
                &self.visuals,
                &self.node_bindings,
                &self.slots,
            )
        };

        Ok(PreparedFrame {
            engine: self,
            viewport,
            logical_damage,
            committed: false,
        })
    }
}

/// Frozen frame handle produced by `UiEngine::prepare_frame`.
/// - Exclusively borrows `&mut UiEngine`, guaranteeing no mutations between `Prepare` and `Replay`.
/// - `replay_frame` is pure `&self` and may be called 0, 1, or many times (e.g. multi-surface).
/// - `commit_frame` advances the committed visual baseline and clears pending dirty state.
/// - `abort_frame` (or `Drop` without commit) leaves the committed baseline untouched so uncommitted
///   changes accumulate cleanly into the next frame.
pub struct PreparedFrame<'a> {
    engine: &'a mut UiEngine,
    viewport: ViewportId,
    logical_damage: Damage,
    committed: bool,
}

impl<'a> PreparedFrame<'a> {
    #[inline]
    pub fn viewport(&self) -> ViewportId {
        self.viewport
    }

    #[inline]
    pub fn logical_damage(&self) -> Damage {
        self.logical_damage
    }

    pub fn viewport_size(&self) -> sk::Size {
        self.engine.viewports[&self.viewport].size
    }

    pub fn dpr(&self) -> f32 {
        self.engine.viewports[&self.viewport].dpr
    }

    /// Borrowed spatial query snapshot frozen at this prepared frame.
    pub fn spatial(&self) -> SpatialSnapshot<'_> {
        let vp = &self.engine.viewports[&self.viewport];
        SpatialSnapshot {
            viewport: self.viewport,
            version: vp.spatial_version,
            viewport_rect: sk::Rect::from_wh(vp.size.width, vp.size.height),
            plan: &vp.plan.spatial,
            state: &vp.spatial_state,
            visuals: &self.engine.visuals,
            node_bindings: &self.engine.node_bindings,
            slots: &self.engine.slots,
        }
    }

    /// Phase 2 (`Replay`): executes the frozen `RenderPlan` onto `canvas` over `request.repaint`
    /// with explicit `request.background` restoration. Purely read-only; safe to call repeatedly.
    ///
    /// Host contracts (zero hidden babysitting):
    /// - `canvas` starts at the viewport's device-pixel origin (host CTM is preserved).
    /// - `NativeDraw` callbacks must keep `canvas` save/transform/clip state balanced.
    pub fn replay_frame(
        &self,
        canvas: &sk::Canvas,
        request: ReplayRequest<'_>,
    ) -> Result<PaintStats, EngineError> {
        let _scope = crate::profile::scope("Replay");
        let vp = &self.engine.viewports[&self.viewport];
        if let Some(prior) = vp.prior.as_ref().filter(|p| p.selected) {
            return replay_plan(
                vp.size,
                vp.dpr,
                &prior.plan,
                &prior.state,
                &prior.visuals,
                &prior.bindings,
                &prior.slots,
                canvas,
                request,
            );
        }
        replay_plan(
            vp.size,
            vp.dpr,
            &vp.plan,
            &vp.spatial_state,
            &self.engine.visuals,
            &self.engine.node_bindings,
            &self.engine.slots,
            canvas,
            request,
        )
    }

    /// Phase 3 (`Commit`): commits the prepared world bounds as the new baseline and clears
    /// pending dirty state for this viewport.
    pub fn commit_frame(mut self) {
        let _scope = crate::profile::scope("Commit");
        let vp = self
            .engine
            .viewports
            .get_mut(&self.viewport)
            .expect("viewport alive while PreparedFrame borrows engine");
        vp.commits = vp.commits.wrapping_add(1);
        if let Some(prior) = vp.prior.as_mut().filter(|p| p.selected) {
            // A reversal before the next replay must keep the displayed commands.
            prior.selected = false;
            vp.full_repaint_needed = true;
            self.committed = true;
            return;
        }
        vp.prior = None;
        vp.committed_world_output
            .clone_from(&vp.spatial_state.world_output);
        vp.committed_subtree_output
            .clone_from(&vp.spatial_state.subtree_world_output);
        for (i, link) in vp.plan.spatial.chain.iter().enumerate() {
            if let Some(cb) = self.engine.bounds.get_mut(link.node) {
                cb.committed_world = vp.spatial_state.subtree_world_output[i];
            }
        }
        vp.pending_dirty_nodes.clear();
        vp.full_repaint_needed = false;
        vp.dirty.remove(EngineDirtyFlags::PAINT);
        self.committed = true;
    }

    /// Phase 3 (`Abort`): explicitly drops this frame without advancing the committed baseline.
    /// Equivalent to dropping `PreparedFrame` without calling `commit_frame`.
    ///
    /// Host contract: if the host already wrote pixels into a retained surface via `replay_frame`
    /// and subsequently calls `abort_frame`, that retained surface's contents are invalidated; the
    /// host must issue `RepaintRegion::Full` the next time it reuses that surface.
    pub fn abort_frame(self) {
        let _ = self;
    }
}

fn validate_viewport_metrics(size: sk::Size, dpr: f32) -> Result<(), EngineError> {
    if !size.width.is_finite() || !size.height.is_finite() || size.width < 0.0 || size.height < 0.0
    {
        return Err(EngineError::InvalidParameter("viewport size must be finite and non-negative"));
    }
    if !dpr.is_finite() || dpr <= 0.0 {
        return Err(EngineError::InvalidParameter("viewport dpr must be finite and > 0"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::{DrawOp, VisualSpec};
    use crate::slots::{Dependency, Reactive};
    use crate::types::BoundsPolicy;

    #[test]
    fn test_p1_04_sleeping_viewport_pending_bindings_are_deduplicated() {
        let mut engine = UiEngine::new();
        let vp_a = ViewportId(1);
        let vp_b = ViewportId(2);
        let root_a = engine
            .create_viewport(vp_a, sk::Size::new(50.0, 50.0), 1.0, taffy::Style::default())
            .unwrap();
        let root_b = engine
            .create_viewport(vp_b, sk::Size::new(50.0, 50.0), 1.0, taffy::Style::default())
            .unwrap();

        let shared = engine.create_slot(0.0_f32);
        for (vp, root) in [(vp_a, root_a), (vp_b, root_b)] {
            let n = engine
                .create_node(
                    vp,
                    taffy::Style::default(),
                    VisualSpec {
                        content: vec![DrawOp::Shape {
                            geometry: None,
                            paint: Reactive::dynamic([Dependency::from(shared)], move |ctx| {
                                let v = *ctx.read(shared)?;
                                Ok(sk::Paint::new(sk::Color4f::new(v, 0.0, 0.0, 1.0), None))
                            }),
                            bounds: BoundsPolicy::Auto,
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
            engine.append_child(root, n).unwrap();
        }

        // Continuously mutate `shared` and prepare ONLY `vp_a` while `vp_b` sleeps!
        for step in 1..=200 {
            engine.set_slot(shared, step as f32 * 0.005).unwrap();
            engine.prepare_frame(vp_a).unwrap().commit_frame();
        }

        assert_eq!(
            engine.viewports[&vp_b].pending_bindings.len(),
            1,
            "sleeping viewport pending_bindings must stay deduplicated at 1"
        );
    }

    #[test]
    fn test_p1_round2_sleeping_viewport_create_mount_remove_churn_is_bounded() {
        let mut engine = UiEngine::new();
        let vp_a = ViewportId(1);
        let vp_b = ViewportId(2);
        let _root_a = engine
            .create_viewport(vp_a, sk::Size::new(50.0, 50.0), 1.0, taffy::Style::default())
            .unwrap();
        let root_b = engine
            .create_viewport(vp_b, sk::Size::new(50.0, 50.0), 1.0, taffy::Style::default())
            .unwrap();
        let shared = engine.create_slot(1.0_f32);

        for i in 0..200 {
            let n = engine
                .create_node(
                    vp_b,
                    taffy::Style::default(),
                    VisualSpec {
                        content: vec![DrawOp::Shape {
                            geometry: None,
                            paint: Reactive::dynamic([Dependency::from(shared)], move |ctx| {
                                let v = *ctx.read(shared)?;
                                Ok(sk::Paint::new(sk::Color4f::new(v, 0.0, 0.0, 1.0), None))
                            }),
                            bounds: BoundsPolicy::Auto,
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
            engine.append_child(root_b, n).unwrap();
            engine.set_slot(shared, i as f32).unwrap();
            // Drain via `vp_a` while `vp_b` sleeps, then delete `n`!
            engine.prepare_frame(vp_a).unwrap().commit_frame();
            engine.remove_node(n).unwrap();
        }

        assert!(
            engine.viewports[&vp_b].pending_bindings.is_empty(),
            "destroyed bindings must be O(1) swap-removed from sleeping viewport queue"
        );
    }

    #[test]
    fn test_p1_round3_migrate_from_sleeping_viewport_clears_pending_dirty_nodes() {
        let mut engine = UiEngine::new();
        let vp_a = ViewportId(1);
        let vp_b = ViewportId(2);
        let root_a = engine
            .create_viewport(vp_a, sk::Size::new(50.0, 50.0), 1.0, taffy::Style::default())
            .unwrap();
        let _root_b = engine
            .create_viewport(vp_b, sk::Size::new(50.0, 50.0), 1.0, taffy::Style::default())
            .unwrap();
        let shared = engine.create_slot(0.0_f32);

        for i in 1..=100 {
            let n = engine
                .create_node(
                    vp_b,
                    taffy::Style::default(),
                    VisualSpec {
                        content: vec![DrawOp::Shape {
                            geometry: None,
                            paint: Reactive::dynamic([Dependency::from(shared)], move |ctx| {
                                let v = *ctx.read(shared)?;
                                Ok(sk::Paint::new(sk::Color4f::new(v, 0.0, 0.0, 1.0), None))
                            }),
                            bounds: BoundsPolicy::Auto,
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
            engine.set_slot(shared, i as f32).unwrap();
            engine.move_subtree_to_viewport(n, vp_a).unwrap();
            engine.append_child(root_a, n).unwrap();
            engine.remove_node(n).unwrap();
        }

        assert!(
            engine.viewports[&vp_b].pending_dirty_nodes.is_empty(),
            "migrating nodes out of sleeping viewport must remove them from old pending_dirty_nodes"
        );
    }
}
