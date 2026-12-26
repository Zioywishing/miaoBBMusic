//! Explicit error types and JS exception bridge for `lim-rquickjs`.

use std::fmt;

use lim_ui_core::EngineError;
use rquickjs::{Ctx, Exception, Value};

use crate::handle::EnginePhase;

/// Explicit failure returned by `lim-rquickjs` Rust helpers and JS binding entry points.
#[derive(Debug, Clone)]
pub enum BindingError {
    /// Error propagated directly from `lim-ui-core`.
    Engine(EngineError),
    /// Operation attempted in an illegal `EnginePhase` (e.g. mutating `UiEngine` inside `withSpatial`).
    InvalidPhase {
        expected: &'static str,
        actual: EnginePhase,
        context: &'static str,
    },
    /// Attempted reentrant mutable/shared borrow of `UiEngine` or `JsResourceTable`.
    ReentrantBorrow(&'static str),
    /// Handle belongs to a different `EngineHandle` instance.
    ForeignHandle(&'static str),
    /// Handle is missing, wrong type, or already destroyed.
    InvalidHandle(&'static str),
    /// JavaScript value did not match the expected native type or schema.
    TypeMismatch {
        expected: &'static str,
        actual: String,
    },
    /// Attempted to use a scoped borrow object (e.g. `SpatialSnapshot`) after its scope ended.
    ExpiredScope(&'static str),
    /// Invalid Taffy value (including forbidden CSS string shorthands such as `"100%"` or `"flex"`).
    InvalidTaffyValue(String),
    /// Skia SkSL compiler failure with exact diagnostic output.
    SkslCompile(String),
    /// Invalid shader/filter/visual specification or uniform mismatch.
    InvalidSpec(String),
    /// Uncaught JavaScript exception or QuickJS runtime error.
    Js(String),
}

impl BindingError {
    /// Creates an `InvalidPhase` error.
    pub fn invalid_phase(
        expected: &'static str,
        actual: EnginePhase,
        context: &'static str,
    ) -> Self {
        Self::InvalidPhase {
            expected,
            actual,
            context,
        }
    }

    /// Creates a `TypeMismatch` error.
    pub fn type_mismatch(expected: &'static str, actual: impl Into<String>) -> Self {
        Self::TypeMismatch {
            expected,
            actual: actual.into(),
        }
    }

    /// Creates an `InvalidSpec` error.
    pub fn invalid_spec(msg: impl Into<String>) -> Self {
        Self::InvalidSpec(msg.into())
    }
}

impl fmt::Display for BindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine(EngineError::SlotInUse) => {
                write!(f, "SlotInUse: {}", EngineError::SlotInUse)
            }
            Self::Engine(EngineError::ForeignSlot) => {
                write!(f, "ForeignHandle: {}", EngineError::ForeignSlot)
            }
            Self::Engine(err) => write!(f, "EngineError: {err}"),
            Self::InvalidPhase {
                expected,
                actual,
                context,
            } => write!(
                f,
                "InvalidPhase: {context} (expected {expected}, actual {actual:?})"
            ),
            Self::ReentrantBorrow(what) => {
                write!(f, "ReentrantBorrow: reentrant borrow of {what} is forbidden")
            }
            Self::ForeignHandle(kind) => {
                write!(
                    f,
                    "ForeignHandle: {kind} belongs to a different EngineHandle instance"
                )
            }
            Self::InvalidHandle(msg) => write!(f, "InvalidHandle: {msg}"),
            Self::TypeMismatch { expected, actual } => {
                write!(f, "TypeMismatch: expected {expected}, got {actual}")
            }
            Self::ExpiredScope(msg) => write!(f, "ExpiredScope: {msg}"),
            Self::InvalidTaffyValue(msg) => write!(f, "InvalidTaffyValue: {msg}"),
            Self::SkslCompile(msg) => write!(f, "SkslCompileError: {msg}"),
            Self::InvalidSpec(msg) => write!(f, "InvalidSpec: {msg}"),
            Self::Js(msg) => write!(f, "JsError: {msg}"),
        }
    }
}

impl std::error::Error for BindingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Engine(err) => Some(err),
            _ => None,
        }
    }
}

impl From<EngineError> for BindingError {
    fn from(value: EngineError) -> Self {
        Self::Engine(value)
    }
}

/// Throws `err` as a QuickJS `Error` exception with deterministic diagnostic message.
pub(crate) fn throw_binding_error<'js>(ctx: &Ctx<'js>, err: BindingError) -> rquickjs::Error {
    Exception::throw_message(ctx, &err.to_string())
}

/// Converts a `Result<T, BindingError>` into an `rquickjs::Result<T>`, throwing into `ctx` on `Err`.
#[inline]
pub(crate) fn to_js_result<'js, T>(
    ctx: &Ctx<'js>,
    res: Result<T, BindingError>,
) -> rquickjs::Result<T> {
    res.map_err(|err| throw_binding_error(ctx, err))
}

/// Extracts a human-readable message from an `rquickjs::Error` inside an active `Ctx`.
pub(crate) fn format_js_error<'js>(ctx: &Ctx<'js>, err: rquickjs::Error) -> BindingError {
    if matches!(err, rquickjs::Error::Exception) {
        let caught: Value<'js> = ctx.catch();
        if let Some(exc) = caught.as_exception() {
            let msg = exc.message().unwrap_or_else(|| "JS Exception".to_string());
            return BindingError::Js(msg);
        }
        if let Some(s) = caught.as_string().and_then(|s| s.to_string().ok()) {
            return BindingError::Js(s);
        }
        return BindingError::Js(format!("{caught:?}"));
    }
    BindingError::Js(err.to_string())
}
