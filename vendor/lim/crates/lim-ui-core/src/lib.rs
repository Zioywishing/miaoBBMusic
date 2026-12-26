//! LIM (`@lim/ui-core`) — minimal, high-performance retained UI engine kernel backed directly by
//! `taffy 0.16` and `skia-safe 0.158`.

#![forbid(unsafe_code)]

mod compiler;
pub mod engine;
pub mod error;
pub mod layout;
pub mod node;
mod renderer;
pub mod profile;
pub mod slots;
pub mod spatial;
pub mod types;

pub use skia_safe;
pub use taffy;

pub use compiler::{CompileStats, CompilerOptions};
pub use engine::{PreparedFrame, UiEngine, ViewportStats};
pub use error::{EngineError, ResolveError, SpatialError};
pub use layout::{
    CalcResolver, CustomLayout, LayoutContext, MeasureFn, MeasureLayout, intrinsic_child_input,
};
pub use node::{
    ClipScope, DrawOp, HitMode, ImageSource, NativeDraw, NodeShape, Portal, SaveLayerSpec,
    VisualSpec,
};
pub use renderer::PaintStats;
pub use slots::{Dependency, ErasedSlot, Prop, Reactive, ResolveCtx, Slot, SlotType};
pub use spatial::{HitTestStats, SpatialSnapshot};
pub use types::{
    Background, BoundsPolicy, Damage, Hit, NodeId, RepaintRegion, ReplayRequest, ViewportId,
};
