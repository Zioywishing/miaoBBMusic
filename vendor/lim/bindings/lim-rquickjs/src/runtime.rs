//! Convenience wrapper owning `rquickjs::Runtime`, `rquickjs::Context`, and `EngineHandle`.

use rquickjs::{Context, Ctx, FromJs, Runtime};

use crate::error::{BindingError, format_js_error};
use crate::handle::{EngineHandle, EnginePhase};
use crate::install_core;

/// Configuration limits for [`LimJsRuntime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimJsRuntimeConfig {
    /// QuickJS memory limit in bytes (default: 64 MiB).
    pub memory_limit: usize,
    /// QuickJS maximum stack size in bytes (default: 1 MiB).
    pub max_stack_size: usize,
}

impl Default for LimJsRuntimeConfig {
    fn default() -> Self {
        Self {
            memory_limit: 64 * 1024 * 1024,
            max_stack_size: 1024 * 1024,
        }
    }
}

/// Thin single-owner runtime pairing a QuickJS `Runtime` + `Context` with an [`EngineHandle`]
/// and pre-installed global `__lim_core`.
pub struct LimJsRuntime {
    runtime: Runtime,
    context: Context,
    engine: EngineHandle,
}

impl LimJsRuntime {
    /// Creates a new QuickJS runtime with default memory/stack limits and installs `__lim_core`.
    pub fn new(engine: EngineHandle) -> rquickjs::Result<Self> {
        Self::with_config(engine, LimJsRuntimeConfig::default())
    }

    /// Creates a new QuickJS runtime with custom memory/stack limits and installs `__lim_core`.
    pub fn with_config(
        engine: EngineHandle,
        config: LimJsRuntimeConfig,
    ) -> rquickjs::Result<Self> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(config.memory_limit);
        runtime.set_max_stack_size(config.max_stack_size);

        let context = Context::full(&runtime)?;
        context.with(|ctx| install_core(&ctx, engine.clone()))?;

        Ok(Self {
            runtime,
            context,
            engine,
        })
    }

    /// Returns a reference to the shared [`EngineHandle`].
    #[inline]
    pub fn engine(&self) -> &EngineHandle {
        &self.engine
    }

    /// Returns a reference to the underlying `rquickjs::Runtime`.
    #[inline]
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// Returns a reference to the underlying `rquickjs::Context`.
    #[inline]
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// Executes `f` inside the owned QuickJS `Context`.
    pub fn with_ctx<F, R>(&self, f: F) -> R
    where
        F: FnOnce(Ctx<'_>) -> R,
    {
        self.context.with(f)
    }

    /// Evaluates JavaScript source in `EnginePhase::Script`, decoding any JS exception cleanly.
    pub fn eval<V>(&self, source: &str) -> Result<V, BindingError>
    where
        V: for<'js> FromJs<'js>,
    {
        let _phase = self.engine.enter_phase(EnginePhase::Script)?;
        self.context
            .with(|ctx| ctx.eval::<V, _>(source).map_err(|e| format_js_error(&ctx, e)))
    }

    /// Drains pending QuickJS Promise microtask jobs in `EnginePhase::Script`.
    pub fn drain_jobs(&self) -> Result<(), BindingError> {
        let _phase = self.engine.enter_phase(EnginePhase::Script)?;
        self.context.with(|ctx| {
            ctx.drain_jobs().map_err(|job_err| {
                BindingError::Js(format!("Promise job error: {job_err:?}"))
            })
        })
    }

    /// Returns `true` if QuickJS has pending microtask jobs waiting to be drained.
    #[inline]
    pub fn is_job_pending(&self) -> bool {
        self.runtime.is_job_pending()
    }
}
