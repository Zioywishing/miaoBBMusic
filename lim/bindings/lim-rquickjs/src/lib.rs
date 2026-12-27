//! Native direct-exposure QuickJS (`rquickjs 0.15`) binding for `@lim/ui-core`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-ui-core`, `skia-safe`, `taffy`, `slotmap`, and `rquickjs`.
//! - ZERO dependencies on any LIM plugin, NO `Plugin` trait, NO `PluginManager`.
//! - Installs global `__lim_core = { engine, taffy, skia }` via [`install_core`].
//! - Independent plugin adapters (`bindings/adapters/*`) statically share [`EngineHandle`] and
//!   extract real `NodeId` / typed `Slot<T>` handles via [`EngineHandle::extract_node_id`] and
//!   [`EngineHandle::extract_slot_scalar`] / `vec2` / `vec4` / `matrix` / `image`.

mod engine_api;
mod error;
mod handle;
mod runtime;
mod skia_api;
mod taffy_api;
mod visual;

pub use lim_ui_core;
pub use rquickjs;

pub use error::BindingError;
pub use handle::{
    EngineHandle, EngineIdentity, EnginePhase, EngineResourceStats, JsImageHandle, JsNodeHandle,
    JsPictureHandle, JsReactiveImageFilterHandle, JsReactivePaintHandle, JsReactivePictureHandle,
    JsRuntimeEffectHandle, JsSlotHandle, PhaseGuard, SlotKind, TypedSlot,
};
pub use runtime::{LimJsRuntime, LimJsRuntimeConfig};
pub use skia_api::RuntimeEffectKind;

use rquickjs::{Ctx, Object};

/// Installs the locked native global `__lim_core = { engine, taffy, skia }` into `ctx`.
///
/// Independent plugin adapters call their own `install(ctx, engine.clone(), ...)` after this
/// function to register plugin-specific globals without modifying `lim-rquickjs`.
pub fn install_core<'js>(ctx: &Ctx<'js>, engine: EngineHandle) -> rquickjs::Result<()> {
    let root = Object::new(ctx.clone())?;
    root.set("engine", engine_api::build_engine_namespace(ctx, engine.clone())?)?;
    root.set("taffy", taffy_api::build_taffy_namespace(ctx)?)?;
    root.set("skia", skia_api::build_skia_namespace(ctx, engine)?)?;
    ctx.globals().set("__lim_core", root)?;
    Ok(())
}
