//! Typed mutable sources and their engine-local, plan-independent subscriptions.
use std::cell::Cell;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

use bitflags::bitflags;
use skia_safe as sk;
use slotmap::{SecondaryMap, SlotMap, SparseSecondaryMap};
use smallvec::SmallVec;

use crate::error::{EngineError, ResolveError};
use crate::node::{BindingTarget, NodeShape, VisualSpec};
use crate::types::{BindingId, NodeId, SlotId, ViewportId};

/// A generational handle. Copying one never clones its payload or extends its lifetime.
pub struct Slot<T> {
    engine_id: u64,
    id: SlotId,
    marker: PhantomData<fn() -> T>,
}

// Derive would require the payload (including f32 and Image) to implement these traits.
impl<T> Copy for Slot<T> {}
impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self { *self }
}
impl<T> fmt::Debug for Slot<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Slot").field("engine_id", &self.engine_id).field("id", &self.id).finish()
    }
}
impl<T> PartialEq for Slot<T> {
    fn eq(&self, other: &Self) -> bool {
        self.engine_id == other.engine_id && self.id == other.id
    }
}
impl<T> Eq for Slot<T> {}
impl<T> Hash for Slot<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.engine_id.hash(state);
        self.id.hash(state);
    }
}

impl<T: SlotType> Slot<T> {
    pub fn erase(self) -> ErasedSlot {
        ErasedSlot { engine_id: self.engine_id, id: self.id, kind: T::KIND }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ErasedSlot {
    engine_id: u64,
    id: SlotId,
    kind: SlotKind,
}

mod sealed {
    use skia_safe as sk;

    pub trait Sealed: Sized {
        const KIND: SlotKind;
        fn into_value(self) -> SlotValue;
        fn borrow_value(value: &SlotValue) -> Option<&Self>;
        fn same(&self, other: &Self) -> bool;
    }

    // Keep the erased tag, payload, and checked projection in lockstep.
    macro_rules! slot_types {
        ($($variant:ident($ty:ty) => $equal:expr),+ $(,)?) => {
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub enum SlotKind { $($variant),+ }
            #[derive(Clone)]
            pub enum SlotValue { $($variant($ty)),+ }
            impl SlotKind {
                pub fn name(self) -> &'static str {
                    match self { $(Self::$variant => stringify!($ty)),+ }
                }
            }
            impl SlotValue {
                pub fn kind(&self) -> SlotKind {
                    match self { $(Self::$variant(_) => SlotKind::$variant),+ }
                }
            }
            $(
                impl Sealed for $ty {
                    const KIND: SlotKind = SlotKind::$variant;
                    fn into_value(self) -> SlotValue { SlotValue::$variant(self) }
                    fn borrow_value(value: &SlotValue) -> Option<&Self> {
                        if let SlotValue::$variant(v) = value { Some(v) } else { None }
                    }
                    fn same(&self, other: &Self) -> bool { ($equal)(self, other) }
                }
            )+
        };
    }

    fn same_image(a: &Option<sk::Image>, b: &Option<sk::Image>) -> bool {
        a.as_ref().map(sk::Image::unique_id) == b.as_ref().map(sk::Image::unique_id)
    }

    slot_types! {
        Scalar(f32) => PartialEq::eq,
        Vec2([f32; 2]) => PartialEq::eq,
        Vec4([f32; 4]) => PartialEq::eq,
        Matrix(sk::Matrix) => PartialEq::eq,
        Image(Option<sk::Image>) => same_image,
    }
}
use sealed::{SlotKind, SlotValue};

/// Supported payloads are `f32`, `[f32; 2]`, `[f32; 4]`, `Matrix`, and `Option<Image>`.
pub trait SlotType: sealed::Sealed + 'static {}
impl<T: sealed::Sealed + 'static> SlotType for T {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Prop<T> {
    Static(T),
    Slot(Slot<T>),
}

impl<T: SlotType> Prop<T> {
    pub(crate) fn get<'a>(&'a self, store: &'a SlotStore) -> Result<&'a T, EngineError> {
        match self {
            Self::Static(v) => Ok(v),
            Self::Slot(s) => store.get_slot(*s),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dependency {
    Slot(ErasedSlot),
    SelfSize,
    GpuGeneration,
}

impl<T: SlotType> From<Slot<T>> for Dependency {
    fn from(slot: Slot<T>) -> Self { Self::Slot(slot.erase()) }
}

/// Valid for a single prepare-time evaluation. All inputs must be declared in `deps`.
pub struct ResolveCtx<'a> {
    store: &'a SlotStore,
    subscriptions: &'a [Subscription],
    size: sk::Size,
    gpu_generation: u64,
    // The size and generation accessors are infallible. Check their use before caching.
    undeclared: Cell<Option<&'static str>>,
}

impl ResolveCtx<'_> {
    fn declared(&self, dep: Dependency) -> bool {
        self.subscriptions.iter().any(|s| s.dep == dep)
    }

    pub fn read<T: SlotType>(&self, slot: Slot<T>) -> Result<&T, ResolveError> {
        let value = self.store.get_slot(slot).map_err(|e| match e {
            EngineError::InvalidSlot => ResolveError::SlotUnavailable,
            _ => ResolveError::message(e.to_string()),
        })?;
        if !self.declared(slot.into()) {
            return Err(ResolveError::message(EngineError::UndeclaredSlotDependency.to_string()));
        }
        Ok(value)
    }

    pub fn self_size(&self) -> sk::Size {
        if !self.declared(Dependency::SelfSize) {
            self.undeclared.set(Some("undeclared SelfSize dependency"));
        }
        self.size
    }

    pub fn gpu_generation(&self) -> u64 {
        if !self.declared(Dependency::GpuGeneration) {
            self.undeclared.set(Some("undeclared GpuGeneration dependency"));
        }
        self.gpu_generation
    }
}

type Resolver<T> = dyn Fn(&ResolveCtx<'_>) -> Result<T, ResolveError>;

pub enum Reactive<T> {
    Static(T),
    Dynamic {
        deps: SmallVec<[Dependency; 4]>,
        resolve: Box<Resolver<T>>,
    },
}

impl<T> Reactive<T> {
    pub fn static_val(value: T) -> Self { Self::Static(value) }

    pub fn dynamic(
        deps: impl IntoIterator<Item = Dependency>,
        resolve: impl Fn(&ResolveCtx<'_>) -> Result<T, ResolveError> + 'static,
    ) -> Self {
        Self::Dynamic { deps: deps.into_iter().collect(), resolve: Box::new(resolve) }
    }
}

impl<T> From<T> for Reactive<T> {
    fn from(value: T) -> Self { Self::Static(value) }
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct BindingEffects: u8 {
        const MATERIAL     = 1 << 0;
        const LOCAL_BOUNDS = 1 << 1;
        const TRANSFORM    = 1 << 2;
        const SCROLL       = 1 << 3;
        const HIT_GEOMETRY = 1 << 4;
        const FILTER       = 1 << 5;
        const BACKDROP     = 1 << 6;
        const COMPOSITING  = 1 << 7;
    }
}

type Subscribers = SmallVec<[BindingId; 2]>;

#[derive(Clone)]
struct SlotEntry {
    value: SlotValue,
    subscribers: Subscribers,
}

/// The reverse index avoids scanning a shared slot's entire fan-out on every detach.
struct Subscription {
    dep: Dependency,
    position: usize,
}

pub(crate) struct BindingState {
    pub node: NodeId,
    pub target: BindingTarget,
    pub effects: BindingEffects,
    subscriptions: SmallVec<[Subscription; 1]>,
    dirty_epoch: u64,
    dirty_index: usize,
    pub queued_viewport: Option<ViewportId>,
    pub queued_index: usize,
}

#[derive(Clone)]
pub(crate) enum ResolvedValue {
    Paint(sk::Paint),
    ImageFilter(sk::ImageFilter),
    Shape(NodeShape),
    Rect(sk::Rect),
    Picture(sk::Picture),
}

pub(crate) type ResolvedCache = SecondaryMap<BindingId, ResolvedValue>;

/// Binding identities belong to the installed visual declaration, independent of RenderPlan.
pub(crate) struct SlotStore {
    engine_id: u64,
    entries: SlotMap<SlotId, SlotEntry>,
    pub bindings: SlotMap<BindingId, BindingState>,
    pub resolved_cache: ResolvedCache,
    dirty_bindings: Vec<BindingId>,
    epoch: u64,
    size_subscribers: SparseSecondaryMap<NodeId, Subscribers>,
    gpu_subscribers: Subscribers,
}

impl Default for SlotStore {
    fn default() -> Self { Self::new() }
}

impl SlotStore {
    pub fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let engine_id = NEXT_ID.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("engine id space exhausted");
        Self {
            engine_id,
            entries: SlotMap::with_key(),
            bindings: SlotMap::with_key(),
            resolved_cache: SecondaryMap::new(),
            dirty_bindings: Vec::new(),
            epoch: 1,
            size_subscribers: SparseSecondaryMap::new(),
            gpu_subscribers: Subscribers::new(),
        }
    }

    pub(crate) fn retain_values(&self) -> Self {
        Self {
            engine_id: self.engine_id,
            entries: self.entries.clone(),
            bindings: SlotMap::with_key(),
            resolved_cache: self.resolved_cache.clone(),
            dirty_bindings: Vec::new(),
            epoch: self.epoch,
            size_subscribers: SparseSecondaryMap::new(),
            gpu_subscribers: Subscribers::new(),
        }
    }

    pub fn create_slot<T: SlotType>(&mut self, value: T) -> Slot<T> {
        let id = self.entries.insert(SlotEntry {
            value: value.into_value(),
            subscribers: Subscribers::new(),
        });
        Slot { engine_id: self.engine_id, id, marker: PhantomData }
    }

    fn entry(&self, slot: ErasedSlot) -> Result<&SlotEntry, EngineError> {
        if slot.engine_id != self.engine_id {
            return Err(EngineError::ForeignSlot);
        }
        self.entries.get(slot.id).ok_or(EngineError::InvalidSlot)
    }

    pub fn validate_erased_slot(&self, slot: ErasedSlot) -> Result<(), EngineError> {
        let actual = self.entry(slot)?.value.kind();
        if slot.kind != actual {
            return Err(EngineError::SlotTypeMismatch { expected: slot.kind.name(), actual: actual.name() });
        }
        Ok(())
    }

    pub fn validate_slot<T: SlotType>(&self, slot: Slot<T>) -> Result<(), EngineError> {
        self.validate_erased_slot(slot.erase())
    }

    pub fn get_slot<T: SlotType>(&self, slot: Slot<T>) -> Result<&T, EngineError> {
        let value = &self.entry(slot.erase())?.value;
        T::borrow_value(value).ok_or_else(|| EngineError::SlotTypeMismatch {
            expected: T::KIND.name(),
            actual: value.kind().name(),
        })
    }

    fn mark_dirty_inner(
        bindings: &mut SlotMap<BindingId, BindingState>,
        resolved_cache: &mut ResolvedCache,
        dirty_bindings: &mut Vec<BindingId>,
        epoch: u64,
        id: BindingId,
    ) {
        let binding = &mut bindings[id];
        resolved_cache.remove(id);
        if binding.dirty_epoch != epoch {
            binding.dirty_epoch = epoch;
            binding.dirty_index = dirty_bindings.len();
            dirty_bindings.push(id);
        }
    }

    pub fn set_slot_with<T: SlotType>(
        &mut self,
        slot: Slot<T>,
        value: T,
        mut on_dirty: impl FnMut(NodeId, BindingEffects),
    ) -> Result<bool, EngineError> {
        if self.get_slot(slot)?.same(&value) {
            return Ok(false);
        }
        let entry = &mut self.entries[slot.id];
        entry.value = value.into_value();
        for &id in &entry.subscribers {
            let state = &self.bindings[id];
            on_dirty(state.node, state.effects);
            Self::mark_dirty_inner(
                &mut self.bindings,
                &mut self.resolved_cache,
                &mut self.dirty_bindings,
                self.epoch,
                id,
            );
        }
        Ok(true)
    }

    pub fn destroy_slot<T: SlotType>(&mut self, slot: Slot<T>) -> Result<(), EngineError> {
        self.validate_slot(slot)?;
        if !self.entries[slot.id].subscribers.is_empty() {
            return Err(EngineError::SlotInUse);
        }
        self.entries.remove(slot.id);
        Ok(())
    }

    fn subscribers(&mut self, node: NodeId, dep: Dependency) -> &mut Subscribers {
        match dep {
            Dependency::Slot(s) => &mut self.entries[s.id].subscribers,
            Dependency::SelfSize => self.size_subscribers.entry(node).expect("live node").or_default(),
            Dependency::GpuGeneration => &mut self.gpu_subscribers,
        }
    }

    pub fn register_binding(
        &mut self,
        node: NodeId,
        target: BindingTarget,
        effects: BindingEffects,
        deps: &[Dependency],
    ) -> Result<BindingId, EngineError> {
        let mut subscriptions = SmallVec::<[Subscription; 1]>::new();
        for &dep in deps {
            if let Dependency::Slot(s) = dep {
                self.validate_erased_slot(s)?;
            }
            if !subscriptions.iter().any(|s| s.dep == dep) {
                subscriptions.push(Subscription { dep, position: 0 });
            }
        }
        let id = self.bindings.insert(BindingState {
            node,
            target,
            effects,
            subscriptions: SmallVec::new(),
            dirty_epoch: 0,
            dirty_index: 0,
            queued_viewport: None,
            queued_index: 0,
        });
        for sub in &mut subscriptions {
            let list = self.subscribers(node, sub.dep);
            sub.position = list.len();
            list.push(id);
        }
        self.bindings[id].subscriptions = subscriptions;
        self.mark_binding_dirty(id);
        Ok(id)
    }

    pub fn unregister_binding(&mut self, id: BindingId) {
        let Some(binding) = self.bindings.remove(id) else { return };
        self.resolved_cache.remove(id);
        if binding.dirty_epoch == self.epoch {
            self.dirty_bindings.swap_remove(binding.dirty_index);
            if let Some(&moved) = self.dirty_bindings.get(binding.dirty_index) {
                self.bindings[moved].dirty_index = binding.dirty_index;
            }
        }
        for sub in binding.subscriptions {
            let list = self.subscribers(binding.node, sub.dep);
            list.swap_remove(sub.position);
            if let Some(&moved) = list.get(sub.position) {
                let reverse = self.bindings[moved].subscriptions.iter_mut()
                    .find(|s| s.dep == sub.dep).expect("subscription backlink");
                reverse.position = sub.position;
            } else if list.is_empty() && sub.dep == Dependency::SelfSize {
                self.size_subscribers.remove(binding.node);
            }
        }
    }

    pub fn mark_binding_dirty(&mut self, id: BindingId) {
        Self::mark_dirty_inner(
            &mut self.bindings,
            &mut self.resolved_cache,
            &mut self.dirty_bindings,
            self.epoch,
            id,
        );
    }

    pub fn invalidate_gpu_generation(&mut self) {
        for &id in &self.gpu_subscribers {
            Self::mark_dirty_inner(
                &mut self.bindings,
                &mut self.resolved_cache,
                &mut self.dirty_bindings,
                self.epoch,
                id,
            );
        }
    }

    pub fn invalidate_self_size_bindings(&mut self, node: NodeId) {
        if let Some(list) = self.size_subscribers.get(node) {
            for &id in list {
                Self::mark_dirty_inner(
                    &mut self.bindings,
                    &mut self.resolved_cache,
                    &mut self.dirty_bindings,
                    self.epoch,
                    id,
                );
            }
        }
    }

    /// Drain into the engine's per-viewport pending work before preparing any one viewport.
    pub fn drain_dirty_bindings(&mut self) -> std::vec::Drain<'_, BindingId> {
        self.epoch = self.epoch.checked_add(1).unwrap_or_else(|| {
            for state in self.bindings.values_mut() {
                state.dirty_epoch = 0;
            }
            1
        });
        self.dirty_bindings.drain(..)
    }

    /// Drop lost GPU images while preserving every CPU raster source.
    pub fn invalidate_gpu_images(&mut self) -> Vec<NodeId> {
        let mut affected = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for entry in self.entries.values_mut() {
            if matches!(&entry.value, SlotValue::Image(Some(img)) if img.is_texture_backed()) {
                entry.value = SlotValue::Image(None);
                for &id in &entry.subscribers {
                    let node = self.bindings[id].node;
                    if seen.insert(node) {
                        affected.push(node);
                    }
                    Self::mark_dirty_inner(
                        &mut self.bindings,
                        &mut self.resolved_cache,
                        &mut self.dirty_bindings,
                        self.epoch,
                        id,
                    );
                }
            }
        }
        affected
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn resolved(&self, id: BindingId) -> Option<&ResolvedValue> {
        self.resolved_cache.get(id)
    }

    /// Only successful evaluations populate the cache. Direct properties borrow the slot itself.
    pub fn resolve_binding(
        &mut self,
        id: BindingId,
        visual: &VisualSpec,
        size: sk::Size,
        gpu_generation: u64,
    ) -> Result<(), EngineError> {
        let state = self.bindings.get(id).ok_or(EngineError::InvalidParameter("stale binding"))?;
        if self.resolved_cache.contains_key(id) {
            return Ok(());
        }
        let ctx = ResolveCtx {
            store: self,
            subscriptions: &state.subscriptions,
            size,
            gpu_generation,
            undeclared: Cell::new(None),
        };
        let value = state.target.resolve(visual, &ctx)?;
        if let Some(msg) = ctx.undeclared.get() {
            return Err(ResolveError::message(msg).into());
        }
        if let Some(value) = value {
            self.resolved_cache.insert(id, value);
        }
        Ok(())
    }
}
