use std::fmt;

use crate::types::{NodeId, ViewportId};

/// Explicit failure returned by `UiEngine` operations (never silently downgraded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    InvalidNode(NodeId),
    InvalidViewport(ViewportId),
    ViewportAlreadyExists(ViewportId),
    CannotRemoveViewportRoot {
        viewport: ViewportId,
        root: NodeId,
    },
    CannotStealViewportRoot {
        from: ViewportId,
        to: ViewportId,
        node: NodeId,
    },
    CrossViewportParenting {
        parent: NodeId,
        parent_viewport: ViewportId,
        child: NodeId,
        child_viewport: ViewportId,
    },
    StructuralCycle {
        parent: NodeId,
        child: NodeId,
    },
    IndexOutOfBounds {
        parent: NodeId,
        index: usize,
        len: usize,
    },
    AnchorNotChild {
        parent: NodeId,
        anchor: NodeId,
    },
    InvalidChildForCustomLayout {
        parent: NodeId,
        child: NodeId,
    },
    InvalidSlot,
    ForeignSlot,
    SlotTypeMismatch {
        expected: &'static str,
        actual: &'static str,
    },
    SlotInUse,
    UndeclaredSlotDependency,
    VisualCycle {
        node: NodeId,
    },
    CoordinateDependencyCycle {
        node: NodeId,
    },
    InvalidPortalTarget {
        node: NodeId,
        target: NodeId,
    },
    InvalidPortalAnchor {
        node: NodeId,
        anchor: NodeId,
    },
    MissingCalcResolver,
    ResolveFailed(ResolveError),
    Spatial(SpatialError),
    InvalidParameter(&'static str),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNode(id) => write!(f, "invalid or destroyed node {id:?}"),
            Self::InvalidViewport(vp) => write!(f, "invalid or unknown viewport {vp:?}"),
            Self::ViewportAlreadyExists(vp) => write!(f, "viewport {vp:?} already exists"),
            Self::CannotRemoveViewportRoot { viewport, root } => {
                write!(f, "cannot remove root node {root:?} of active viewport {viewport:?}")
            }
            Self::CannotStealViewportRoot { from, to, node } => {
                write!(f, "cannot assign root {node:?} of viewport {from:?} to viewport {to:?}")
            }
            Self::CrossViewportParenting {
                parent,
                parent_viewport,
                child,
                child_viewport,
            } => write!(
                f,
                "cannot parent child {child:?} ({child_viewport:?}) under {parent:?} ({parent_viewport:?})"
            ),
            Self::StructuralCycle { parent, child } => {
                write!(f, "attaching {child:?} under {parent:?} creates a structural cycle")
            }
            Self::IndexOutOfBounds { parent, index, len } => {
                write!(f, "child index {index} out of bounds for {parent:?} (len {len})")
            }
            Self::AnchorNotChild { parent, anchor } => {
                write!(f, "anchor {anchor:?} is not a direct child of {parent:?}")
            }
            Self::InvalidChildForCustomLayout { parent, child } => {
                write!(f, "node {child:?} is not a direct child of custom layout node {parent:?}")
            }
            Self::InvalidSlot => write!(f, "invalid or destroyed slot"),
            Self::ForeignSlot => write!(f, "slot belongs to a different UiEngine instance"),
            Self::SlotTypeMismatch { expected, actual } => {
                write!(f, "slot type mismatch: expected {expected}, got {actual}")
            }
            Self::SlotInUse => write!(f, "cannot destroy slot while bindings still subscribe to it"),
            Self::UndeclaredSlotDependency => {
                write!(f, "reactive resolver accessed a slot not declared in its dependency list")
            }
            Self::VisualCycle { node } => {
                write!(f, "visual parent / portal topology contains a cycle at {node:?}")
            }
            Self::CoordinateDependencyCycle { node } => {
                write!(f, "visual parent + portal anchor matrix graph contains a cycle at {node:?}")
            }
            Self::InvalidPortalTarget { node, target } => {
                write!(f, "portal on {node:?} references invalid or unreachable target {target:?}")
            }
            Self::InvalidPortalAnchor { node, anchor } => {
                write!(f, "portal on {node:?} references invalid or unreachable anchor {anchor:?}")
            }
            Self::MissingCalcResolver => {
                write!(f, "taffy style contains calc() value but no CalcResolver is configured")
            }
            Self::ResolveFailed(err) => write!(f, "reactive resolve failed: {err}"),
            Self::Spatial(err) => write!(f, "spatial query failed: {err}"),
            Self::InvalidParameter(msg) => write!(f, "invalid parameter: {msg}"),
        }
    }
}

impl std::error::Error for EngineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ResolveFailed(e) => Some(e),
            Self::Spatial(e) => Some(e),
            _ => None,
        }
    }
}

impl From<ResolveError> for EngineError {
    fn from(value: ResolveError) -> Self {
        Self::ResolveFailed(value)
    }
}

impl From<SpatialError> for EngineError {
    fn from(value: SpatialError) -> Self {
        Self::Spatial(value)
    }
}

/// Failure returned by a `Reactive<T>` resolver closure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    Message(String),
    SlotUnavailable,
    InvalidSkiaObject(&'static str),
}

impl ResolveError {
    pub fn message(msg: impl Into<String>) -> Self {
        Self::Message(msg.into())
    }
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(msg) => f.write_str(msg),
            Self::SlotUnavailable => write!(f, "referenced slot is unavailable"),
            Self::InvalidSkiaObject(kind) => write!(f, "failed to construct Skia {kind}"),
        }
    }
}

impl std::error::Error for ResolveError {}

/// Failure returned by `SpatialSnapshot` queries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpatialError {
    InvalidNode(NodeId),
    NotInVisualPlan(NodeId),
    NonInvertibleMatrix,
    InvalidViewport(ViewportId),
    UnmappedPerspective,
}

impl fmt::Display for SpatialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNode(id) => write!(f, "invalid node {id:?}"),
            Self::NotInVisualPlan(id) => write!(f, "node {id:?} is not present in visual plan"),
            Self::NonInvertibleMatrix => write!(f, "transform matrix is non-invertible"),
            Self::InvalidViewport(vp) => write!(f, "invalid viewport {vp:?}"),
            Self::UnmappedPerspective => {
                write!(f, "perspective transform crosses projective singularity")
            }
        }
    }
}

impl std::error::Error for SpatialError {}
