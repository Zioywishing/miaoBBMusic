//! Independent QuickJS (`rquickjs 0.15`) adapter for `lim-timer`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary (`#![forbid(unsafe_code)]`,
//! depends ONLY on `lim-rquickjs` and `lim-timer`). Claims due timers one by one and releases
//! all Rust borrows BEFORE invoking `__lim_timer._onFire(id)` so callbacks may freely cancel
//! sibling due timers or schedule new timers reentrantly.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_rquickjs::rquickjs::{Ctx, Exception, Function, Object, Value};
use lim_timer::{TimerId, TimerQueue};

/// Retained monotonic timer store shared between the Rust host loop and QuickJS.
#[derive(Debug, Default)]
pub struct TimerAdapterStore {
    queue: TimerQueue,
}

impl TimerAdapterStore {
    /// Creates an empty [`TimerAdapterStore`] anchored at `initial_now_ns`.
    #[must_use]
    pub fn new(initial_now_ns: u64) -> Self {
        Self {
            queue: TimerQueue::new(initial_now_ns),
        }
    }

    /// Returns the earliest absolute monotonic deadline (ns) among active timers, for
    /// `HostScheduleHint::next_deadline_ns`.
    pub fn next_deadline_ns(&mut self) -> Option<u64> {
        self.queue.next_deadline_ns()
    }

    /// Returns the number of active scheduled timers.
    #[inline]
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.queue.active_count()
    }

    /// Clears all active timers cleanly on teardown.
    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Read-only access to the underlying [`TimerQueue`].
    #[inline]
    #[must_use]
    pub fn queue(&self) -> &TimerQueue {
        &self.queue
    }

    /// Mutable access to the underlying [`TimerQueue`].
    #[inline]
    pub fn queue_mut(&mut self) -> &mut TimerQueue {
        &mut self.queue
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn require_f64(val: &Value<'_>, field: &str) -> Result<f64, String> {
    if let Some(i) = val.as_int() {
        return Ok(f64::from(i));
    }
    if let Some(f) = val.as_float() {
        return Ok(f);
    }
    Err(format!(
        "TypeMismatch: expected number for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_u64(val: &Value<'_>, field: &str) -> Result<u64, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u64);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && (0.0..=9_007_199_254_740_991.0).contains(&f)
    {
        return Ok(f as u64);
    }
    Err(format!(
        "TypeMismatch: expected safe non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

/// Advances the timer clock to unclamped `now_ns` and dispatches up to `max_callbacks` due timers
/// to `__lim_timer._onFire(id)` one by one, releasing Rust borrows before every JS invocation.
pub fn step_and_dispatch_in_ctx<'js>(
    ctx: &Ctx<'js>,
    store: &Rc<RefCell<TimerAdapterStore>>,
    now_ns: u64,
    max_callbacks: usize,
) -> lim_rquickjs::rquickjs::Result<usize> {
    {
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: TimerAdapterStore"))?;
        guard.queue.advance_to(now_ns);
        if guard.queue.next_deadline_ns().is_none_or(|d| d > now_ns) {
            return Ok(0);
        }
    }

    let limit = max_callbacks.max(1);
    let mut fired = 0usize;
    while fired < limit {
        let next_id = {
            let mut guard = store
                .try_borrow_mut()
                .map_err(|_| throw_js(ctx, "ReentrantBorrow: TimerAdapterStore"))?;
            guard.queue.pop_next_due()
        };
        let Some(id) = next_id else {
            break;
        };
        fired += 1;
        let handler: Option<Function<'js>> = ctx
            .globals()
            .get::<_, Object<'js>>("__lim_timer")
            .ok()
            .and_then(|o| o.get("_onFire").ok());
        if let Some(func) = handler {
            let _: Value<'js> = func.call((id.0 as f64,))?;
        }
    }
    Ok(fired)
}

/// Installs the global `__lim_timer` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<TimerAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // after(delayMs) -> timerId
    {
        let st = Rc::clone(&store);
        ns.set(
            "after",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ms_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ms = require_f64(&ms_val, "delayMs").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TimerAdapterStore"))?;
                    let id = guard
                        .queue
                        .schedule_after_ms(ms)
                        .map_err(|e| throw_js(&ctx, format!("TimerError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // every(intervalMs) -> timerId
    {
        let st = Rc::clone(&store);
        ns.set(
            "every",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ms_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ms = require_f64(&ms_val, "intervalMs").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TimerAdapterStore"))?;
                    let id = guard
                        .queue
                        .schedule_every_ms(ms)
                        .map_err(|e| throw_js(&ctx, format!("TimerError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // cancel(id) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "cancel",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                    let id = parse_u64(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TimerAdapterStore"))?;
                    Ok(guard.queue.cancel(TimerId(id)))
                },
            )?,
        )?;
    }

    // nowMs() -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "nowMs",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TimerAdapterStore"))?;
                    Ok(guard.queue.now_ns() as f64 / 1_000_000.0)
                },
            )?,
        )?;
    }

    // nextDeadlineMs() -> number | null
    {
        let st = Rc::clone(&store);
        ns.set(
            "nextDeadlineMs",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Option<f64>> {
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TimerAdapterStore"))?;
                    Ok(guard
                        .queue
                        .next_deadline_ns()
                        .map(|ns| ns as f64 / 1_000_000.0))
                },
            )?,
        )?;
    }

    // activeCount() -> number
    {
        let st = store;
        ns.set(
            "activeCount",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<u32> {
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TimerAdapterStore"))?;
                    Ok(guard.queue.active_count() as u32)
                },
            )?,
        )?;
    }

    // setHandler(fn | null)
    {
        ns.set(
            "setHandler",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, handler: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let ns_obj: Object<'js> = ctx.globals().get("__lim_timer")?;
                    if handler.is_undefined() || handler.is_null() {
                        ns_obj.remove("_onFire")?;
                    } else if handler.is_function() {
                        ns_obj.set("_onFire", handler)?;
                    } else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected function or null for setHandler",
                        ));
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_timer", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_rquickjs::lim_ui_core::UiEngine;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};

    use super::*;

    #[test]
    fn timer_rquickjs_reentrant_cancel_and_deadline_reporting() {
        let handle = EngineHandle::new(UiEngine::new());
        let rt = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(TimerAdapterStore::new(0)));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            rt.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .expect("install");
            let _: () = rt
                .eval(
                    r#"
                    globalThis.__log = [];
                    let idA = 0, idB = 0;
                    __lim_timer.setHandler((id) => {
                        globalThis.__log.push(id);
                        if (id === idA) {
                            __lim_timer.cancel(idB);
                        }
                    });
                    idA = __lim_timer.after(100);
                    idB = __lim_timer.after(100);
                    "#,
                )
                .expect("eval");
        }

        assert_eq!(store.borrow_mut().next_deadline_ns(), Some(100_000_000));
        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            let fired = rt
                .with_ctx(|ctx| step_and_dispatch_in_ctx(&ctx, &store, 100_000_000, 16))
                .expect("dispatch");
            assert_eq!(fired, 1);
            let log: String = rt.eval("globalThis.__log.join(',')").expect("log");
            assert_eq!(log, "1");
        }
        assert_eq!(store.borrow().active_count(), 0);
    }
}
