//! Independent QuickJS adapter for `lim-router` (static registration at app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-router`.
//! - Installs global `__lim_router` via [`install`].
//! - Directly exposes `lim-router`'s [`TabNavigation`] and interruptible interactive pop
//!   transactions (`beginInteractivePop` -> `updateInteractivePop` -> `commit` / `cancel`).

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_router::{TabNavigation, TransitionId};
use lim_rquickjs::EngineHandle;
use lim_rquickjs::rquickjs::{Array, Ctx, Exception, Function, Object, Value};

/// Retained tab navigation router store shared between Rust host code and QuickJS.
#[derive(Debug, Default)]
pub struct RouterAdapterStore {
    routers: HashMap<u32, TabNavigation<String, String>>,
    next_id: u32,
}

impl RouterAdapterStore {
    /// Creates an empty [`RouterAdapterStore`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            routers: HashMap::new(),
            next_id: 1,
        }
    }

    /// Returns a shared reference to the [`TabNavigation`] registered under `id`.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&TabNavigation<String, String>> {
        self.routers.get(&id)
    }

    /// Returns a mutable reference to the [`TabNavigation`] registered under `id`.
    #[must_use]
    pub fn get_mut(&mut self, id: u32) -> Option<&mut TabNavigation<String, String>> {
        self.routers.get_mut(&id)
    }

    /// Returns the number of registered routers.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.routers.len()
    }

    /// Returns `true` if no routers are registered.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.routers.is_empty()
    }

    fn allocate_id(&mut self) -> Result<u32, String> {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| "router id space exhausted".to_string())?;
        Ok(id)
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn require_string(val: &Value<'_>, field: &str) -> Result<String, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for '{field}', got {:?}",
            val.type_of()
        ));
    };
    s.to_string().map_err(|e| format!("JsError: {e}"))
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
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
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn require_f32_raw(val: &Value<'_>, field: &str) -> Result<f32, String> {
    if let Some(i) = val.as_int() {
        return Ok(i as f32);
    }
    if let Some(f) = val.as_float() {
        return Ok(f as f32);
    }
    Err(format!(
        "TypeMismatch: expected number for '{field}', got {:?}",
        val.type_of()
    ))
}

/// Installs the global `__lim_router` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    _engine: EngineHandle,
    store: Rc<RefCell<RouterAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // createTabNav(tabs: string[], initialTab: string) -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "createTabNav",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      tabs_val: Value<'js>,
                      initial_tab_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let Some(arr) = tabs_val.as_array() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected string[] for 'tabs'",
                        ));
                    };
                    if arr.is_empty() {
                        return Err(throw_js(&ctx, "RouteError: tabs list cannot be empty"));
                    }
                    let mut tabs = Vec::with_capacity(arr.len());
                    for i in 0..arr.len() {
                        let item: Value<'_> = arr.get(i)?;
                        tabs.push(
                            require_string(&item, "tabs[]").map_err(|m| throw_js(&ctx, m))?,
                        );
                    }
                    let initial_tab = require_string(&initial_tab_val, "initialTab")
                        .map_err(|m| throw_js(&ctx, m))?;

                    let first = tabs[0].clone();
                    let mut nav = TabNavigation::new(first.clone(), first);
                    for tab in tabs.into_iter().skip(1) {
                        nav.add_tab(tab.clone(), tab)
                            .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))?;
                    }
                    nav.select_tab(&initial_tab)
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.routers.insert(id, nav);
                    Ok(id)
                },
            )?,
        )?;
    }

    // selectTab(id, tab)
    {
        let st = Rc::clone(&store);
        ns.set(
            "selectTab",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, tab_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let tab = require_string(&tab_val, "tab").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                    })?;
                    nav.select_tab(&tab)
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
                },
            )?,
        )?;
    }

    // push(id, route)
    {
        let st = Rc::clone(&store);
        ns.set(
            "push",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, route_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let route =
                        require_string(&route_val, "route").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                    })?;
                    nav.active_stack_mut()
                        .push(route)
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
                },
            )?,
        )?;
    }

    // pop(id) -> string
    {
        let st = Rc::clone(&store);
        ns.set(
            "pop",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| {
                let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                    throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                })?;
                nav.active_stack_mut()
                    .pop()
                    .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
            })?,
        )?;
    }

    // replace(id, route)
    {
        let st = Rc::clone(&store);
        ns.set(
            "replace",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, route_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let route =
                        require_string(&route_val, "route").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                    })?;
                    nav.active_stack_mut()
                        .replace(route)
                        .map(|_| ())
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
                },
            )?,
        )?;
    }

    // beginInteractivePop(id) -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "beginInteractivePop",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                    throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                })?;
                let tid = nav
                    .begin_interactive_pop()
                    .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))?;
                Ok(tid.0 as f64)
            })?,
        )?;
    }

    // updateInteractivePop(id, tid, progress)
    {
        let st = Rc::clone(&store);
        ns.set(
            "updateInteractivePop",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      tid_val: Value<'js>,
                      progress_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let tid = parse_u64(&tid_val, "tid").map_err(|m| throw_js(&ctx, m))?;
                    let progress = require_f32_raw(&progress_val, "progress")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                    })?;
                    nav.update_interactive_pop(TransitionId(tid), progress)
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
                },
            )?,
        )?;
    }

    // commit(id, tid) -> string
    {
        let st = Rc::clone(&store);
        ns.set(
            "commit",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, tid_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let tid = parse_u64(&tid_val, "tid").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                    })?;
                    nav.commit(TransitionId(tid))
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
                },
            )?,
        )?;
    }

    // cancel(id, tid)
    {
        let st = Rc::clone(&store);
        ns.set(
            "cancel",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, tid_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let tid = parse_u64(&tid_val, "tid").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                    let nav = guard.routers.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                    })?;
                    nav.cancel(TransitionId(tid))
                        .map_err(|e| throw_js(&ctx, format!("RouteError: {e}")))
                },
            )?,
        )?;
    }

    // state(id) -> { activeTab, stack, depth }
    {
        let st = Rc::clone(&store);
        ns.set(
            "state",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                let guard = st
                    .try_borrow()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                let nav = guard.routers.get(&id).ok_or_else(|| {
                    throw_js(&ctx, format!("InvalidHandle: unknown router id {id}"))
                })?;

                let active_stack = nav.active_stack();
                let stack_arr = Array::new(ctx.clone())?;
                for (i, entry) in active_stack.entries().iter().enumerate() {
                    stack_arr.set(i, entry.as_str())?;
                }

                let out = Object::new(ctx.clone())?;
                out.set("activeTab", nav.active_tab().as_str())?;
                out.set("stack", stack_arr)?;
                out.set("depth", active_stack.depth() as u32)?;
                Ok(out)
            })?,
        )?;
    }

    // destroy(id)
    {
        let st = store;
        ns.set(
            "destroy",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: RouterAdapterStore"))?;
                if guard.routers.remove(&id).is_none() {
                    return Err(throw_js(
                        &ctx,
                        format!("InvalidHandle: unknown router id {id}"),
                    ));
                }
                Ok(())
            })?,
        )?;
    }

    ctx.globals().set("__lim_router", ns)?;
    Ok(())
}
