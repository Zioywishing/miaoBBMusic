//! Shared `EngineHandle`, phase/reentrancy guards, opaque JS handles, and resource tables.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use lim_ui_core::{
    EngineError, ErasedSlot, NodeId, Reactive, Slot, UiEngine, ViewportId, skia_safe as sk,
};
use rquickjs::class::{JsClass, Readable, Trace, Tracer};
use rquickjs::function::This;
use rquickjs::object::Accessor;
use rquickjs::{Class, Ctx, JsLifetime, Object, Value};
use slotmap::{SlotMap, new_key_type};

use crate::error::BindingError;
use crate::skia_api::{ReactiveFilterSpec, ReactivePaintSpec, RuntimeEffectKind, StoredRuntimeEffect};

/// Factory producing a fresh pure-Rust `Reactive<skia_safe::Picture>` bound to `lim-ui-core`
/// dependencies (e.g. `Dependency::SelfSize` + revision slot).
pub(crate) type ReactivePictureFactory = Rc<dyn Fn() -> Reactive<sk::Picture>>;

/// Factory producing a fresh pure-Rust `Reactive<skia_safe::Paint>` for independent plugin adapters.
pub(crate) type ReactivePaintFactory = Rc<dyn Fn() -> Reactive<sk::Paint>>;

/// Factory producing a fresh pure-Rust `Reactive<skia_safe::ImageFilter>` for independent plugin adapters.
pub(crate) type ReactiveFilterFactory = Rc<dyn Fn() -> Reactive<sk::ImageFilter>>;

#[derive(Clone)]
pub(crate) enum StoredReactivePaint {
    Spec(ReactivePaintSpec),
    Factory(ReactivePaintFactory),
}

impl StoredReactivePaint {
    pub fn build_reactive(&self) -> Result<Reactive<sk::Paint>, BindingError> {
        match self {
            Self::Spec(spec) => spec.build_reactive(),
            Self::Factory(factory) => Ok(factory()),
        }
    }
}

#[derive(Clone)]
pub(crate) enum StoredReactiveFilter {
    Spec(ReactiveFilterSpec),
    Factory(ReactiveFilterFactory),
}

impl StoredReactiveFilter {
    pub fn build_reactive(&self) -> Result<Reactive<sk::ImageFilter>, BindingError> {
        match self {
            Self::Spec(spec) => spec.build_reactive(),
            Self::Factory(factory) => Ok(factory()),
        }
    }
}

new_key_type! {
    /// Generational key for a `TypedSlot` registered in `JsResourceTable`.
    pub(crate) struct JsSlotKey;
    /// Generational key for a compiled `sk::RuntimeEffect`.
    pub(crate) struct EffectKey;
    /// Generational key for a recorded `sk::Picture`.
    pub(crate) struct PictureKey;
    /// Generational key for a pure-Rust `Reactive<sk::Picture>` factory.
    pub(crate) struct ReactivePictureKey;
    /// Generational key for a pure-Rust reactive paint spec.
    pub(crate) struct ReactivePaintKey;
    /// Generational key for a pure-Rust reactive image filter spec.
    pub(crate) struct ReactiveFilterKey;
}

/// Execution phase of an `EngineHandle` used to enforce reentrancy and borrow-scope invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnginePhase {
    /// Idle outside JS execution or frame rendering.
    Idle,
    /// Executing normal JS script logic; mutations to `UiEngine` are permitted.
    Script,
    /// Inside `withSpatial`; `UiEngine` mutations are forbidden.
    SpatialQuery,
    /// Inside host `prepare_frame`; `UiEngine` mutations and JS re-entry are forbidden.
    Preparing,
    /// Inside host `replay_frame`; `UiEngine` mutations and JS re-entry are forbidden.
    Replaying,
    /// Shutting down; all engine access is forbidden.
    Disposing,
}

impl EnginePhase {
    /// Returns `true` when mutating `UiEngine` is legal in this phase.
    #[inline]
    pub const fn can_mutate(self) -> bool {
        matches!(self, Self::Idle | Self::Script)
    }

    /// Returns `true` when reading `UiEngine` is legal in this phase.
    #[inline]
    pub const fn can_read(self) -> bool {
        !matches!(self, Self::Disposing)
    }
}

/// Unique monotonic identity for each `EngineHandle` instance.
/// Used to reject cross-engine `NodeHandle`, `SlotHandle`, and resource handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EngineIdentity(u64);

impl EngineIdentity {
    fn next() -> Self {
        static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_IDENTITY
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |cur| cur.checked_add(1))
            .expect("EngineIdentity space exhausted");
        Self(id)
    }

    /// Returns the raw unique monotonic identifier.
    #[inline]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

/// Strict core slot kind matching the 5 legal `lim-ui-core` slot payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotKind {
    /// `Slot<f32>`
    Scalar,
    /// `Slot<[f32; 2]>`
    Vec2,
    /// `Slot<[f32; 4]>`
    Vec4,
    /// `Slot<skia_safe::Matrix>`
    Matrix,
    /// `Slot<Option<skia_safe::Image>>`
    Image,
}

impl SlotKind {
    /// Parses one of the 5 strict JS slot kind names. Rejects all other kinds explicitly.
    pub fn parse(name: &str) -> Result<Self, BindingError> {
        match name {
            "scalar" => Ok(Self::Scalar),
            "vec2" => Ok(Self::Vec2),
            "vec4" => Ok(Self::Vec4),
            "matrix" => Ok(Self::Matrix),
            "image" => Ok(Self::Image),
            other => Err(BindingError::invalid_spec(format!(
                "unsupported slot kind '{other}'; legal core slot kinds are 'scalar', 'vec2', 'vec4', 'matrix', 'image'"
            ))),
        }
    }

    /// Returns the canonical JS kind string.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Vec2 => "vec2",
            Self::Vec4 => "vec4",
            Self::Matrix => "matrix",
            Self::Image => "image",
        }
    }
}

/// Strongly-typed enum over all 5 legal `lim-ui-core` `Slot<T>` handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypedSlot {
    /// `Slot<f32>`
    Scalar(Slot<f32>),
    /// `Slot<[f32; 2]>`
    Vec2(Slot<[f32; 2]>),
    /// `Slot<[f32; 4]>`
    Vec4(Slot<[f32; 4]>),
    /// `Slot<skia_safe::Matrix>`
    Matrix(Slot<sk::Matrix>),
    /// `Slot<Option<skia_safe::Image>>`
    Image(Slot<Option<sk::Image>>),
}

impl TypedSlot {
    /// Returns the strict `SlotKind` of this slot handle.
    #[inline]
    pub const fn kind(self) -> SlotKind {
        match self {
            Self::Scalar(_) => SlotKind::Scalar,
            Self::Vec2(_) => SlotKind::Vec2,
            Self::Vec4(_) => SlotKind::Vec4,
            Self::Matrix(_) => SlotKind::Matrix,
            Self::Image(_) => SlotKind::Image,
        }
    }

    /// Erases the slot type for dependency lists and lookup maps.
    #[inline]
    pub fn erase(self) -> ErasedSlot {
        match self {
            Self::Scalar(s) => s.erase(),
            Self::Vec2(s) => s.erase(),
            Self::Vec4(s) => s.erase(),
            Self::Matrix(s) => s.erase(),
            Self::Image(s) => s.erase(),
        }
    }
}

/// Per-engine retained JS resource table for runtime effects, pictures, reactive specs, and slots.
#[derive(Default)]
pub(crate) struct JsResourceTable {
    pub runtime_effects: SlotMap<EffectKey, StoredRuntimeEffect>,
    pub pictures: SlotMap<PictureKey, sk::Picture>,
    pub reactive_pictures: SlotMap<ReactivePictureKey, ReactivePictureFactory>,
    pub reactive_paints: SlotMap<ReactivePaintKey, StoredReactivePaint>,
    pub reactive_filters: SlotMap<ReactiveFilterKey, StoredReactiveFilter>,
    pub slots: SlotMap<JsSlotKey, TypedSlot>,
    pub slot_index: HashMap<ErasedSlot, JsSlotKey>,
}

/// Live native resource table counts exposed for deterministic leak verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EngineResourceStats {
    /// Live `lim-ui-core` `Slot<T>` entries.
    pub slots: usize,
    /// Registered JS slot handle entries in `JsResourceTable`.
    pub js_slots: usize,
    /// Live compiled `skia_safe::RuntimeEffect` entries.
    pub runtime_effects: usize,
    /// Live recorded static `skia_safe::Picture` entries.
    pub pictures: usize,
    /// Live pure-Rust `Reactive<skia_safe::Picture>` factory entries.
    pub reactive_pictures: usize,
    /// Live pure-Rust `Reactive<skia_safe::Paint>` specification entries.
    pub reactive_paints: usize,
    /// Live pure-Rust `Reactive<skia_safe::ImageFilter>` specification entries.
    pub reactive_filters: usize,
}

impl JsResourceTable {
    pub fn register_slot(&mut self, slot: TypedSlot) -> (JsSlotKey, bool) {
        let erased = slot.erase();
        if let Some(&existing) = self.slot_index.get(&erased)
            && self.slots.contains_key(existing)
        {
            return (existing, false);
        }
        let key = self.slots.insert(slot);
        self.slot_index.insert(erased, key);
        (key, true)
    }

    pub fn remove_slot(&mut self, key: JsSlotKey) {
        if let Some(slot) = self.slots.remove(key) {
            self.slot_index.remove(&slot.erase());
        }
    }
}

pub(crate) struct EngineCell {
    pub engine: RefCell<UiEngine>,
    pub phase: Cell<EnginePhase>,
    pub identity: EngineIdentity,
    pub resources: RefCell<JsResourceTable>,
}

/// RAII guard restoring the previous `EnginePhase` on drop (even on unwind or JS exception).
pub struct PhaseGuard {
    cell: Rc<EngineCell>,
    previous: EnginePhase,
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        self.cell.phase.set(self.previous);
    }
}

/// Shared single-threaded engine access handle for `lim-rquickjs` and independent plugin adapters.
///
/// Cloning `EngineHandle` only increments an `Rc` count; it preserves the exact same
/// `EngineIdentity`, `UiEngine`, phase state, and `JsResourceTable`.
#[derive(Clone)]
pub struct EngineHandle {
    pub(crate) inner: Rc<EngineCell>,
}

impl EngineHandle {
    /// Wraps an owned `UiEngine` with a fresh unique `EngineIdentity`.
    pub fn new(engine: UiEngine) -> Self {
        Self {
            inner: Rc::new(EngineCell {
                engine: RefCell::new(engine),
                phase: Cell::new(EnginePhase::Idle),
                identity: EngineIdentity::next(),
                resources: RefCell::new(JsResourceTable::default()),
            }),
        }
    }

    /// Returns this handle's unique monotonic `EngineIdentity`.
    #[inline]
    pub fn identity(&self) -> EngineIdentity {
        self.inner.identity
    }

    /// Returns the current `EnginePhase`.
    #[inline]
    pub fn phase(&self) -> EnginePhase {
        self.inner.phase.get()
    }

    /// Transitions into `phase`, returning an RAII [`PhaseGuard`] that restores the previous phase.
    pub fn enter_phase(&self, target: EnginePhase) -> Result<PhaseGuard, BindingError> {
        let current = self.inner.phase.get();
        if current == EnginePhase::Disposing {
            return Err(BindingError::invalid_phase(
                "non-Disposing",
                current,
                "cannot enter new phase while disposing",
            ));
        }
        match target {
            EnginePhase::SpatialQuery | EnginePhase::Preparing | EnginePhase::Replaying => {
                if !current.can_mutate() {
                    return Err(BindingError::invalid_phase(
                        "Idle or Script",
                        current,
                        "cannot nest scoped query or frame phase",
                    ));
                }
            }
            EnginePhase::Script => {
                if matches!(
                    current,
                    EnginePhase::SpatialQuery | EnginePhase::Preparing | EnginePhase::Replaying
                ) {
                    return Err(BindingError::invalid_phase(
                        "Idle or Script",
                        current,
                        "cannot re-enter Script phase during SpatialQuery/Preparing/Replaying",
                    ));
                }
            }
            EnginePhase::Idle | EnginePhase::Disposing => {}
        }
        self.inner.phase.set(target);
        Ok(PhaseGuard {
            cell: Rc::clone(&self.inner),
            previous: current,
        })
    }

    /// Executes a mutable operation on `UiEngine`, enforcing phase checks and non-reentrant borrows.
    pub fn with_engine<R>(
        &self,
        f: impl FnOnce(&mut UiEngine) -> Result<R, EngineError>,
    ) -> Result<R, BindingError> {
        let current = self.inner.phase.get();
        if !current.can_mutate() {
            return Err(BindingError::invalid_phase(
                "Idle or Script",
                current,
                "cannot mutate UiEngine during active scoped/frame phase",
            ));
        }
        let mut guard = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| BindingError::ReentrantBorrow("UiEngine"))?;
        let _phase = PhaseGuard {
            cell: Rc::clone(&self.inner),
            previous: current,
        };
        f(&mut guard).map_err(BindingError::from)
    }

    /// Executes a read-only operation on `UiEngine`, enforcing non-reentrant borrows.
    pub fn with_engine_ref<R>(
        &self,
        f: impl FnOnce(&UiEngine) -> Result<R, EngineError>,
    ) -> Result<R, BindingError> {
        let current = self.inner.phase.get();
        if !current.can_read() {
            return Err(BindingError::invalid_phase(
                "non-Disposing",
                current,
                "cannot read UiEngine while disposing",
            ));
        }
        let guard = self
            .inner
            .engine
            .try_borrow()
            .map_err(|_| BindingError::ReentrantBorrow("UiEngine"))?;
        f(&guard).map_err(BindingError::from)
    }

    /// Executes a host frame preparation callback in `EnginePhase::Preparing`, ensuring JS cannot
    /// mutate `UiEngine` while preparing or replaying a frame.
    pub fn with_prepare_frame<R>(
        &self,
        f: impl FnOnce(&mut UiEngine) -> Result<R, EngineError>,
    ) -> Result<R, BindingError> {
        let _phase = self.enter_phase(EnginePhase::Preparing)?;
        let mut guard = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| BindingError::ReentrantBorrow("UiEngine"))?;
        f(&mut guard).map_err(BindingError::from)
    }

    /// Returns live native resource counts across `UiEngine` and `JsResourceTable`.
    pub fn resource_stats(&self) -> Result<EngineResourceStats, BindingError> {
        let slots = self.with_engine_ref(|e| Ok(e.slot_count()))?;
        self.with_resources_ref(|res| {
            Ok(EngineResourceStats {
                slots,
                js_slots: res.slots.len(),
                runtime_effects: res.runtime_effects.len(),
                pictures: res.pictures.len(),
                reactive_pictures: res.reactive_pictures.len(),
                reactive_paints: res.reactive_paints.len(),
                reactive_filters: res.reactive_filters.len(),
            })
        })
    }

    /// Borrows the internal resource table read-only.
    pub(crate) fn with_resources_ref<R>(
        &self,
        f: impl FnOnce(&JsResourceTable) -> Result<R, BindingError>,
    ) -> Result<R, BindingError> {
        let guard = self
            .inner
            .resources
            .try_borrow()
            .map_err(|_| BindingError::ReentrantBorrow("JsResourceTable"))?;
        f(&guard)
    }

    /// Borrows the internal resource table mutably.
    pub(crate) fn with_resources_mut<R>(
        &self,
        f: impl FnOnce(&mut JsResourceTable) -> Result<R, BindingError>,
    ) -> Result<R, BindingError> {
        let mut guard = self
            .inner
            .resources
            .try_borrow_mut()
            .map_err(|_| BindingError::ReentrantBorrow("JsResourceTable"))?;
        f(&mut guard)
    }

    /// Extracts and validates an opaque `NodeHandle` belonging to this `EngineHandle`.
    pub fn extract_node_id(&self, val: &Value<'_>) -> Result<NodeId, BindingError> {
        let cls = Class::<JsNodeHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("NodeHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("NodeHandle"));
        }
        Ok(borrowed.node)
    }

    /// Extracts and validates an opaque `SlotHandle` belonging to this `EngineHandle`.
    pub fn extract_slot(&self, val: &Value<'_>) -> Result<TypedSlot, BindingError> {
        let (key, slot) = self.extract_slot_with_key(val)?;
        self.with_resources_ref(|res| {
            let stored = res
                .slots
                .get(key)
                .ok_or(BindingError::InvalidHandle("destroyed SlotHandle"))?;
            if *stored != slot {
                return Err(BindingError::InvalidHandle("stale SlotHandle"));
            }
            Ok(slot)
        })
    }

    pub(crate) fn extract_slot_with_key(
        &self,
        val: &Value<'_>,
    ) -> Result<(JsSlotKey, TypedSlot), BindingError> {
        let cls = Class::<JsSlotHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("SlotHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("SlotHandle"));
        }
        Ok((borrowed.key, borrowed.slot))
    }

    /// Extracts a validated `Slot<f32>` (`"scalar"`) from a JS `SlotHandle`.
    pub fn extract_slot_scalar(&self, val: &Value<'_>) -> Result<Slot<f32>, BindingError> {
        match self.extract_slot(val)? {
            TypedSlot::Scalar(s) => Ok(s),
            other => Err(BindingError::type_mismatch(
                "SlotHandle<'scalar'>",
                format!("SlotHandle<'{}'>", other.kind().as_str()),
            )),
        }
    }

    /// Extracts a validated `Slot<[f32; 2]>` (`"vec2"`) from a JS `SlotHandle`.
    pub fn extract_slot_vec2(&self, val: &Value<'_>) -> Result<Slot<[f32; 2]>, BindingError> {
        match self.extract_slot(val)? {
            TypedSlot::Vec2(s) => Ok(s),
            other => Err(BindingError::type_mismatch(
                "SlotHandle<'vec2'>",
                format!("SlotHandle<'{}'>", other.kind().as_str()),
            )),
        }
    }

    /// Extracts a validated `Slot<[f32; 4]>` (`"vec4"`) from a JS `SlotHandle`.
    pub fn extract_slot_vec4(&self, val: &Value<'_>) -> Result<Slot<[f32; 4]>, BindingError> {
        match self.extract_slot(val)? {
            TypedSlot::Vec4(s) => Ok(s),
            other => Err(BindingError::type_mismatch(
                "SlotHandle<'vec4'>",
                format!("SlotHandle<'{}'>", other.kind().as_str()),
            )),
        }
    }

    /// Extracts a validated `Slot<skia_safe::Matrix>` (`"matrix"`) from a JS `SlotHandle`.
    pub fn extract_slot_matrix(&self, val: &Value<'_>) -> Result<Slot<sk::Matrix>, BindingError> {
        match self.extract_slot(val)? {
            TypedSlot::Matrix(s) => Ok(s),
            other => Err(BindingError::type_mismatch(
                "SlotHandle<'matrix'>",
                format!("SlotHandle<'{}'>", other.kind().as_str()),
            )),
        }
    }

    /// Extracts a validated `Slot<Option<skia_safe::Image>>` (`"image"`) from a JS `SlotHandle`.
    pub fn extract_slot_image(
        &self,
        val: &Value<'_>,
    ) -> Result<Slot<Option<sk::Image>>, BindingError> {
        match self.extract_slot(val)? {
            TypedSlot::Image(s) => Ok(s),
            other => Err(BindingError::type_mismatch(
                "SlotHandle<'image'>",
                format!("SlotHandle<'{}'>", other.kind().as_str()),
            )),
        }
    }

    /// Wraps a `NodeId` into an opaque, unforgeable JS `NodeHandle` branded with this engine's identity.
    pub fn wrap_node_id<'js>(&self, ctx: &Ctx<'js>, id: NodeId) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(
            ctx.clone(),
            JsNodeHandle {
                engine: self.identity(),
                node: id,
            },
        )?;
        Ok(cls.into_value())
    }

    /// Wraps a `TypedSlot` into an opaque, unforgeable JS `SlotHandle` branded with this engine's identity.
    pub fn wrap_slot<'js>(&self, ctx: &Ctx<'js>, slot: TypedSlot) -> rquickjs::Result<Value<'js>> {
        let (key, inserted_new) = self
            .with_resources_mut(|res| Ok(res.register_slot(slot)))
            .map_err(|err| crate::error::throw_binding_error(ctx, err))?;
        match Class::instance(
            ctx.clone(),
            JsSlotHandle {
                engine: self.identity(),
                key,
                slot,
            },
        ) {
            Ok(cls) => Ok(cls.into_value()),
            Err(err) => {
                if inserted_new {
                    let _ = self.with_resources_mut(|res| {
                        res.remove_slot(key);
                        Ok(())
                    });
                }
                Err(err)
            }
        }
    }

    /// Wraps a native `skia_safe::Image` into an opaque JS `ImageHandle` (for image/video adapters).
    pub fn wrap_image<'js>(&self, ctx: &Ctx<'js>, image: sk::Image) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(ctx.clone(), JsImageHandle { image })?;
        Ok(cls.into_value())
    }

    /// Registers a native `skia_safe::Picture` in this engine's resource table and returns an
    /// opaque JS `PictureHandle` usable in `VisualSpec` `DrawOp::Picture` (for text/vector adapters).
    pub fn register_picture<'js>(
        &self,
        ctx: &Ctx<'js>,
        picture: sk::Picture,
    ) -> rquickjs::Result<Value<'js>> {
        let key = self
            .with_resources_mut(|res| Ok(res.pictures.insert(picture)))
            .map_err(|err| crate::error::throw_binding_error(ctx, err))?;
        match self.wrap_picture_key(ctx, key) {
            Ok(val) => Ok(val),
            Err(err) => {
                let _ = self.with_resources_mut(|res| {
                    res.pictures.remove(key);
                    Ok(())
                });
                Err(err)
            }
        }
    }

    /// Registers a pure-Rust `Reactive<skia_safe::Picture>` factory in this engine's resource table
    /// and returns an opaque JS `ReactivePictureHandle` usable in `VisualSpec` `DrawOp::Picture`.
    ///
    /// Keeps `lim-rquickjs` completely decoupled from specific plugins (e.g. `lim-text`) while
    /// enabling `Dependency::SelfSize` / revision-slot reactive pictures with zero JS re-entry.
    pub fn register_reactive_picture<'js, F>(
        &self,
        ctx: &Ctx<'js>,
        factory: F,
    ) -> rquickjs::Result<Value<'js>>
    where
        F: Fn() -> Reactive<sk::Picture> + 'static,
    {
        let key = self
            .with_resources_mut(|res| Ok(res.reactive_pictures.insert(Rc::new(factory))))
            .map_err(|err| crate::error::throw_binding_error(ctx, err))?;
        match self.wrap_reactive_picture_key(ctx, key) {
            Ok(val) => Ok(val),
            Err(err) => {
                let _ = self.with_resources_mut(|res| {
                    res.reactive_pictures.remove(key);
                    Ok(())
                });
                Err(err)
            }
        }
    }

    /// Removes a previously registered `ReactivePictureHandle` entry from this engine's
    /// resource table (used by plugin adapters to roll back partial bind/update failures).
    pub fn unregister_reactive_picture(&self, val: &Value<'_>) -> Result<(), BindingError> {
        let key = self.extract_reactive_picture_key(val)?;
        self.with_resources_mut(|res| {
            res.reactive_pictures
                .remove(key)
                .ok_or(BindingError::InvalidHandle(
                    "ReactivePictureHandle already destroyed",
                ))?;
            Ok(())
        })
    }

    /// Registers a pure-Rust `Reactive<skia_safe::Paint>` factory in this engine's resource table
    /// and returns an opaque JS `ReactivePaintHandle` usable in `VisualSpec` `DrawOp::Shape` and
    /// disposable via `__lim_core.skia.destroyReactive(handle)`.
    ///
    /// Keeps `lim-rquickjs` completely decoupled from concrete material/shader plugins.
    pub fn register_reactive_paint<'js, F>(
        &self,
        ctx: &Ctx<'js>,
        factory: F,
    ) -> rquickjs::Result<Value<'js>>
    where
        F: Fn() -> Reactive<sk::Paint> + 'static,
    {
        let key = self
            .with_resources_mut(|res| {
                Ok(res
                    .reactive_paints
                    .insert(StoredReactivePaint::Factory(Rc::new(factory))))
            })
            .map_err(|err| crate::error::throw_binding_error(ctx, err))?;
        match self.wrap_reactive_paint_key(ctx, key) {
            Ok(val) => Ok(val),
            Err(err) => {
                let _ = self.with_resources_mut(|res| {
                    res.reactive_paints.remove(key);
                    Ok(())
                });
                Err(err)
            }
        }
    }

    /// Removes a previously registered `ReactivePaintHandle` entry from this engine's resource table.
    pub fn unregister_reactive_paint(&self, val: &Value<'_>) -> Result<(), BindingError> {
        let key = self.extract_reactive_paint_key(val)?;
        self.with_resources_mut(|res| {
            res.reactive_paints
                .remove(key)
                .ok_or(BindingError::InvalidHandle(
                    "ReactivePaintHandle already destroyed",
                ))?;
            Ok(())
        })
    }

    /// Registers a pure-Rust `Reactive<skia_safe::ImageFilter>` factory in this engine's resource
    /// table and returns an opaque JS `ReactiveImageFilterHandle` usable in `VisualSpec`
    /// `DrawOp::Backdrop` / `SaveLayerSpec.backdrop` and disposable via
    /// `__lim_core.skia.destroyReactive(handle)`.
    ///
    /// Keeps `lim-rquickjs` completely decoupled from concrete material/filter plugins.
    pub fn register_reactive_filter<'js, F>(
        &self,
        ctx: &Ctx<'js>,
        factory: F,
    ) -> rquickjs::Result<Value<'js>>
    where
        F: Fn() -> Reactive<sk::ImageFilter> + 'static,
    {
        let key = self
            .with_resources_mut(|res| {
                Ok(res
                    .reactive_filters
                    .insert(StoredReactiveFilter::Factory(Rc::new(factory))))
            })
            .map_err(|err| crate::error::throw_binding_error(ctx, err))?;
        match self.wrap_reactive_filter_key(ctx, key) {
            Ok(val) => Ok(val),
            Err(err) => {
                let _ = self.with_resources_mut(|res| {
                    res.reactive_filters.remove(key);
                    Ok(())
                });
                Err(err)
            }
        }
    }

    /// Removes a previously registered `ReactiveImageFilterHandle` entry from this engine's
    /// resource table.
    pub fn unregister_reactive_filter(&self, val: &Value<'_>) -> Result<(), BindingError> {
        let key = self.extract_reactive_filter_key(val)?;
        self.with_resources_mut(|res| {
            res.reactive_filters
                .remove(key)
                .ok_or(BindingError::InvalidHandle(
                    "ReactiveImageFilterHandle already destroyed",
                ))?;
            Ok(())
        })
    }

    /// Extracts a native `skia_safe::Image` from an opaque JS `ImageHandle`.
    pub fn extract_image(&self, val: &Value<'_>) -> Result<sk::Image, BindingError> {
        let cls = Class::<JsImageHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("ImageHandle", format!("{:?}", val.type_of()))
        })?;
        Ok(cls.borrow().image.clone())
    }

    /// Extracts a `RuntimeEffect` handle key and kind validated against this `EngineHandle`.
    pub(crate) fn extract_effect_key(
        &self,
        val: &Value<'_>,
        expected_kind: Option<RuntimeEffectKind>,
    ) -> Result<(EffectKey, RuntimeEffectKind), BindingError> {
        let cls = Class::<JsRuntimeEffectHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("RuntimeEffectHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("RuntimeEffectHandle"));
        }
        if let Some(expected) = expected_kind
            && borrowed.kind != expected
        {
            return Err(BindingError::type_mismatch(
                expected.as_str(),
                borrowed.kind.as_str(),
            ));
        }
        Ok((borrowed.key, borrowed.kind))
    }

    pub(crate) fn wrap_effect_key<'js>(
        &self,
        ctx: &Ctx<'js>,
        key: EffectKey,
        kind: RuntimeEffectKind,
    ) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(
            ctx.clone(),
            JsRuntimeEffectHandle {
                engine: self.identity(),
                key,
                kind,
            },
        )?;
        Ok(cls.into_value())
    }

    pub(crate) fn extract_picture_key(&self, val: &Value<'_>) -> Result<PictureKey, BindingError> {
        let cls = Class::<JsPictureHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("PictureHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("PictureHandle"));
        }
        Ok(borrowed.key)
    }

    pub(crate) fn wrap_picture_key<'js>(
        &self,
        ctx: &Ctx<'js>,
        key: PictureKey,
    ) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(
            ctx.clone(),
            JsPictureHandle {
                engine: self.identity(),
                key,
            },
        )?;
        Ok(cls.into_value())
    }

    pub(crate) fn extract_reactive_picture_key(
        &self,
        val: &Value<'_>,
    ) -> Result<ReactivePictureKey, BindingError> {
        let cls = Class::<JsReactivePictureHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("ReactivePictureHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("ReactivePictureHandle"));
        }
        Ok(borrowed.key)
    }

    pub(crate) fn wrap_reactive_picture_key<'js>(
        &self,
        ctx: &Ctx<'js>,
        key: ReactivePictureKey,
    ) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(
            ctx.clone(),
            JsReactivePictureHandle {
                engine: self.identity(),
                key,
            },
        )?;
        Ok(cls.into_value())
    }

    pub(crate) fn extract_reactive_paint_key(
        &self,
        val: &Value<'_>,
    ) -> Result<ReactivePaintKey, BindingError> {
        let cls = Class::<JsReactivePaintHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("ReactivePaintHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("ReactivePaintHandle"));
        }
        Ok(borrowed.key)
    }

    pub(crate) fn wrap_reactive_paint_key<'js>(
        &self,
        ctx: &Ctx<'js>,
        key: ReactivePaintKey,
    ) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(
            ctx.clone(),
            JsReactivePaintHandle {
                engine: self.identity(),
                key,
            },
        )?;
        Ok(cls.into_value())
    }

    pub(crate) fn extract_reactive_filter_key(
        &self,
        val: &Value<'_>,
    ) -> Result<ReactiveFilterKey, BindingError> {
        let cls = Class::<JsReactiveImageFilterHandle>::from_value(val).map_err(|_| {
            BindingError::type_mismatch("ReactiveImageFilterHandle", format!("{:?}", val.type_of()))
        })?;
        let borrowed = cls.borrow();
        if borrowed.engine != self.identity() {
            return Err(BindingError::ForeignHandle("ReactiveImageFilterHandle"));
        }
        Ok(borrowed.key)
    }

    pub(crate) fn wrap_reactive_filter_key<'js>(
        &self,
        ctx: &Ctx<'js>,
        key: ReactiveFilterKey,
    ) -> rquickjs::Result<Value<'js>> {
        let cls = Class::instance(
            ctx.clone(),
            JsReactiveImageFilterHandle {
                engine: self.identity(),
                key,
            },
        )?;
        Ok(cls.into_value())
    }

    /// Synchronizes `viewport` during `SpatialQuery` without holding a borrow across JS callbacks.
    pub(crate) fn sync_viewport_for_spatial(
        &self,
        viewport: ViewportId,
    ) -> Result<(), BindingError> {
        let mut guard = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| BindingError::ReentrantBorrow("UiEngine"))?;
        let _ = guard.spatial_snapshot(viewport)?;
        Ok(())
    }

    /// Executes a short-lived read query on an already-synchronized `SpatialSnapshot`.
    pub(crate) fn with_active_spatial<R>(
        &self,
        f: impl FnOnce(&mut UiEngine) -> Result<R, BindingError>,
    ) -> Result<R, BindingError> {
        let current = self.inner.phase.get();
        if current != EnginePhase::SpatialQuery {
            return Err(BindingError::invalid_phase(
                "SpatialQuery",
                current,
                "SpatialSnapshot queried outside active withSpatial scope",
            ));
        }
        let mut guard = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| BindingError::ReentrantBorrow("UiEngine"))?;
        f(&mut guard)
    }
}

// ============================================================================
// Opaque Unforgeable JS Handle Classes (Zero raw forgeable numbers!)
// ============================================================================

macro_rules! impl_static_js_class {
    ($ty:ty, $name:literal) => {
        impl<'js> Trace<'js> for $ty {
            fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
        }

        // SAFETY: `$ty` contains no `'js` references (`'static`), which `rquickjs::JsLifetime`
        // documents as unconditionally sound.
        unsafe impl<'js> JsLifetime<'js> for $ty {
            type Changed<'to> = $ty;
        }

        impl<'js> JsClass<'js> for $ty {
            const NAME: &'static str = $name;
            type Mutable = Readable;

            fn constructor(_ctx: &Ctx<'js>) -> rquickjs::Result<Option<rquickjs::Constructor<'js>>> {
                Ok(None)
            }
        }
    };
}

/// Opaque JS handle wrapping a generational `NodeId` bound to a specific `EngineIdentity`.
#[derive(Debug, Clone, Copy)]
pub struct JsNodeHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) node: NodeId,
}
impl_static_js_class!(JsNodeHandle, "LimNodeHandle");

/// Opaque JS handle wrapping a typed `Slot<T>` bound to a specific `EngineIdentity`.
#[derive(Debug, Clone, Copy)]
pub struct JsSlotHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) key: JsSlotKey,
    pub(crate) slot: TypedSlot,
}

impl<'js> Trace<'js> for JsSlotHandle {
    fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}

// SAFETY: `JsSlotHandle` contains no `'js` references (`'static`).
unsafe impl<'js> JsLifetime<'js> for JsSlotHandle {
    type Changed<'to> = JsSlotHandle;
}

impl<'js> JsClass<'js> for JsSlotHandle {
    const NAME: &'static str = "LimSlotHandle";
    type Mutable = Readable;

    fn prototype(ctx: &Ctx<'js>) -> rquickjs::Result<Option<Object<'js>>> {
        let proto = Object::new(ctx.clone())?;
        proto.prop(
            "kind",
            Accessor::new_get(|this: This<Class<'js, JsSlotHandle>>| {
                this.0.borrow().slot.kind().as_str()
            })
            .configurable(),
        )?;
        Ok(Some(proto))
    }

    fn constructor(_ctx: &Ctx<'js>) -> rquickjs::Result<Option<rquickjs::Constructor<'js>>> {
        Ok(None)
    }
}

/// Opaque JS handle wrapping a compiled `skia_safe::RuntimeEffect`.
#[derive(Debug, Clone, Copy)]
pub struct JsRuntimeEffectHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) key: EffectKey,
    pub(crate) kind: RuntimeEffectKind,
}
impl_static_js_class!(JsRuntimeEffectHandle, "LimRuntimeEffectHandle");

/// Opaque JS handle wrapping a pure-Rust `Reactive<skia_safe::Paint>` specification.
#[derive(Debug, Clone, Copy)]
pub struct JsReactivePaintHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) key: ReactivePaintKey,
}
impl_static_js_class!(JsReactivePaintHandle, "LimReactivePaintHandle");

/// Opaque JS handle wrapping a pure-Rust `Reactive<skia_safe::ImageFilter>` specification.
#[derive(Debug, Clone, Copy)]
pub struct JsReactiveImageFilterHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) key: ReactiveFilterKey,
}
impl_static_js_class!(JsReactiveImageFilterHandle, "LimReactiveImageFilterHandle");

/// Opaque JS handle wrapping a recorded `skia_safe::Picture`.
#[derive(Debug, Clone, Copy)]
pub struct JsPictureHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) key: PictureKey,
}
impl_static_js_class!(JsPictureHandle, "LimPictureHandle");

/// Opaque JS handle wrapping a pure-Rust `Reactive<skia_safe::Picture>` factory.
#[derive(Debug, Clone, Copy)]
pub struct JsReactivePictureHandle {
    pub(crate) engine: EngineIdentity,
    pub(crate) key: ReactivePictureKey,
}
impl_static_js_class!(JsReactivePictureHandle, "LimReactivePictureHandle");

/// Opaque JS handle wrapping an immutable `skia_safe::Image`.
#[derive(Clone)]
pub struct JsImageHandle {
    pub(crate) image: sk::Image,
}
impl_static_js_class!(JsImageHandle, "LimImageHandle");
