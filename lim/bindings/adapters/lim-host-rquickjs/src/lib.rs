//! Independent QuickJS adapter for `lim-host` (`HostIo` IME, cursor, native text menu, and
//! `UiEngine` swap helper for `HostApp` integration).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs`, `lim-host`, and `lim-input` (zero dependency on clipboard,
//!   haptics, interaction coordinators, or any concrete app).
//! - Statically installed at the app entrypoint via [`install`] or [`install_into`].

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_host::{
    HostCursor, HostError, HostIo, Insets, OrientationLock, TextMenuActions, TextMenuToken,
};
use lim_input::{
    IDENTITY_TRANSFORM_4X4, ImeAction, ImeCloseReason, ImeConfig, ImeGeometry, ImeKind,
    ImeSelection, ImeState, InputRect, TextAffinity, Utf16Range, clamp_utf16_floor, utf16_len,
};
use lim_rquickjs::lim_ui_core::UiEngine;
use lim_rquickjs::rquickjs::function::Rest;
use lim_rquickjs::rquickjs::{Ctx, Function, Object, Value};
use lim_rquickjs::{BindingError, EngineHandle};

/// Optional lifecycle hooks invoked when JS mutates IME state through [`install`] /
/// [`install_into`].
///
/// Allows an app entrypoint to notify `lim-app-interaction` (e.g. resetting the caret blink clock
/// or clearing edge auto-scroll) without coupling `lim-host-rquickjs` to `lim-app-interaction`.
#[derive(Default, Clone)]
pub struct HostIoHooks {
    /// Invoked after `openIme` successfully opens an IME connection.
    pub on_ime_open: Option<Rc<dyn Fn()>>,
    /// Invoked after `syncIme` mutates the authoritative IME state mirror.
    pub on_ime_sync: Option<Rc<dyn Fn()>>,
    /// Invoked after `closeIme` closes the active IME session.
    pub on_ime_close: Option<Rc<dyn Fn()>>,
}

/// Returns an existing global JS object at `globalThis[name]`, or creates and attaches an empty
/// object if absent.
pub fn get_or_create_global_object<'js>(
    ctx: &Ctx<'js>,
    name: &str,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let globals = ctx.globals();
    if let Ok(obj) = globals.get::<_, Object<'js>>(name) {
        return Ok(obj);
    }
    let obj = Object::new(ctx.clone())?;
    globals.set(name, obj.clone())?;
    Ok(obj)
}

/// Decodes a QuickJS exception into a human-readable [`BindingError`].
#[must_use]
pub fn decode_js_error<'js>(ctx: &Ctx<'js>, err: lim_rquickjs::rquickjs::Error) -> BindingError {
    if matches!(err, lim_rquickjs::rquickjs::Error::Exception) {
        let caught = ctx.catch();
        if let Some(exc) = caught.as_exception() {
            let msg = exc.message().unwrap_or_default();
            let stack = exc.stack().unwrap_or_default();
            if stack.is_empty() {
                return BindingError::Js(msg);
            }
            return BindingError::Js(format!("{msg}\n{stack}"));
        }
        return BindingError::Js(format!("JS exception: {caught:?}"));
    }
    BindingError::Js(err.to_string())
}

/// Temporarily swaps `external` (owned by a `lim-host` platform runner / `HostDriver`) into
/// `handle` for the duration of `f` and unconditionally swaps it back before returning.
///
/// Eliminates duplicated `swap_engine` boilerplate across JS-hosted [`lim_host::HostApp`]
/// implementations while guaranteeing zero `UiEngine` duplication.
pub fn with_swapped_engine<R, E: std::fmt::Display>(
    handle: &EngineHandle,
    external: &mut UiEngine,
    f: impl FnOnce() -> Result<R, E>,
) -> Result<R, HostError> {
    handle
        .with_engine(|inner| {
            std::mem::swap(inner, external);
            Ok(())
        })
        .map_err(|e| HostError::Window(format!("engine swap-in failed: {e}")))?;

    let res = f();

    let swap_back = handle
        .with_engine(|inner| {
            std::mem::swap(inner, external);
            Ok(())
        })
        .map_err(|e| HostError::Window(format!("engine swap-out failed: {e}")));

    swap_back?;
    res.map_err(|e| HostError::Window(e.to_string()))
}

/// Installs host IME, cursor, and native text context menu functions onto
/// `globalThis.__lim_host_io` (creating the object if it does not already exist).
pub fn install<'js>(
    ctx: &Ctx<'js>,
    host_io: Rc<RefCell<HostIo>>,
    hooks: HostIoHooks,
) -> lim_rquickjs::rquickjs::Result<()> {
    let target = get_or_create_global_object(ctx, "__lim_host_io")?;
    install_into(ctx, &target, host_io, hooks)
}

/// Installs host IME, cursor, and native text context menu functions directly onto `target`:
/// - `openIme(text, base, extent, compStart, compEnd, config?) -> number`
/// - `syncIme(text, base, extent, compStart?, compEnd?, affinity?) -> void`
/// - `closeIme() -> void`
/// - `setImeCaretRect(x, y, w, h, transform4x4?) -> void`
/// - `setCursor(kind) -> void`
/// - `showTextMenu(spec) -> number`
/// - `updateTextMenuAnchor(token, x, y, width, height) -> void`
/// - `hideTextMenu(token?) -> void`
pub fn install_into<'js>(
    ctx: &Ctx<'js>,
    target: &Object<'js>,
    host_io: Rc<RefCell<HostIo>>,
    hooks: HostIoHooks,
) -> lim_rquickjs::rquickjs::Result<()> {
    // openIme(text, base, extent, compStart, compEnd, config?) -> number
    {
        let io = Rc::clone(&host_io);
        let hook = hooks.on_ime_open.clone();
        target.set(
            "openIme",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| -> f64 {
                let state = parse_ime_state_from_args(&args.0[..args.0.len().min(5)]);
                let config = parse_ime_config_from_js(args.0.get(5));
                match io.borrow_mut().open_ime(config, state, None) {
                    Ok(conn) => {
                        if let Some(cb) = &hook {
                            cb();
                        }
                        conn.0 as f64
                    }
                    Err(_) => 0.0,
                }
            })?,
        )?;
    }

    // syncIme(text, base, extent, compStart?, compEnd?, affinity?) -> void
    {
        let io = Rc::clone(&host_io);
        let hook = hooks.on_ime_sync.clone();
        target.set(
            "syncIme",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| {
                let next_state = parse_ime_state_from_args(&args.0);
                if let Ok(true) = io.borrow_mut().sync_ime_state(next_state)
                    && let Some(cb) = &hook
                {
                    cb();
                }
            })?,
        )?;
    }

    // closeIme() -> void
    {
        let io = Rc::clone(&host_io);
        let hook = hooks.on_ime_close;
        target.set(
            "closeIme",
            Function::new(ctx.clone(), move || {
                let _ = io.borrow_mut().close_ime(ImeCloseReason::AppClosed);
                if let Some(cb) = &hook {
                    cb();
                }
            })?,
        )?;
    }

    // setImeCaretRect(x, y, w, h, transform4x4?) -> void
    {
        let io = Rc::clone(&host_io);
        target.set(
            "setImeCaretRect",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| {
                let (Some(x), Some(y), Some(w), Some(h)) = (
                    args.0.first().and_then(js_value_to_opt_f64),
                    args.0.get(1).and_then(js_value_to_opt_f64),
                    args.0.get(2).and_then(js_value_to_opt_f64),
                    args.0.get(3).and_then(js_value_to_opt_f64),
                ) else {
                    return;
                };
                let rect = InputRect::new(x as f32, y as f32, w as f32, h as f32);
                if !rect.is_valid() {
                    return;
                }
                let geom = match parse_transform_4x4(args.0.get(4)) {
                    Some(mat) => ImeGeometry::with_transform(rect, None, mat),
                    None => ImeGeometry::new(rect),
                };
                let _ = io.borrow_mut().set_ime_geometry(geom);
            })?,
        )?;
    }

    // setCursor(kind: string) -> void
    {
        let io = Rc::clone(&host_io);
        target.set(
            "setCursor",
            Function::new(ctx.clone(), move |kind: String| {
                let cursor = match kind.as_str() {
                    "ibeam" => HostCursor::IBeam,
                    "pointer" => HostCursor::Pointer,
                    _ => HostCursor::Default,
                };
                io.borrow_mut().set_cursor(cursor);
            })?,
        )?;
    }

    // showTextMenu(spec: object) -> number
    {
        let io = Rc::clone(&host_io);
        target.set(
            "showTextMenu",
            Function::new(ctx.clone(), move |spec_val: Value<'js>| -> f64 {
                let Some(obj) = spec_val.as_object() else {
                    return 0.0;
                };
                let Some(x) = obj
                    .get::<_, Value<'_>>("x")
                    .ok()
                    .and_then(|v| js_value_to_opt_f64(&v))
                else {
                    return 0.0;
                };
                let Some(y) = obj
                    .get::<_, Value<'_>>("y")
                    .ok()
                    .and_then(|v| js_value_to_opt_f64(&v))
                else {
                    return 0.0;
                };
                let width = obj
                    .get::<_, Value<'_>>("width")
                    .ok()
                    .and_then(|v| js_value_to_opt_f64(&v))
                    .unwrap_or(0.0)
                    .max(0.0);
                let height = obj
                    .get::<_, Value<'_>>("height")
                    .ok()
                    .and_then(|v| js_value_to_opt_f64(&v))
                    .unwrap_or(0.0)
                    .max(0.0);
                let anchor_rect = InputRect::new(x as f32, y as f32, width as f32, height as f32);
                let selected_text = obj.get::<_, String>("selectedText").unwrap_or_default();
                let editable = obj.get::<_, bool>("editable").unwrap_or(false);
                let can_cut = obj.get::<_, bool>("canCut").unwrap_or(false);
                let can_copy = obj.get::<_, bool>("canCopy").unwrap_or(false);
                let can_paste = obj.get::<_, bool>("canPaste").unwrap_or(false);
                let can_select_all = obj.get::<_, bool>("canSelectAll").unwrap_or(false);
                let can_share = obj.get::<_, bool>("canShare").unwrap_or(false);
                let can_process_text = obj.get::<_, bool>("canProcessText").unwrap_or(false);

                let mut actions = TextMenuActions::NONE;
                if editable && can_cut {
                    actions = actions.union(TextMenuActions::CUT);
                }
                if can_copy {
                    actions = actions.union(TextMenuActions::COPY);
                }
                if editable && can_paste {
                    actions = actions.union(TextMenuActions::PASTE);
                }
                if can_select_all {
                    actions = actions.union(TextMenuActions::SELECT_ALL);
                }
                if can_share {
                    actions = actions.union(TextMenuActions::SHARE);
                }
                if can_process_text {
                    actions = actions.union(TextMenuActions::PROCESS_TEXT);
                }

                match io
                    .borrow_mut()
                    .show_text_menu(anchor_rect, selected_text, editable, actions)
                {
                    Ok(token) => token.0 as f64,
                    Err(_) => 0.0,
                }
            })?,
        )?;
    }

    // updateTextMenuAnchor(token, x, y, width, height) -> void
    {
        let io = Rc::clone(&host_io);
        target.set(
            "updateTextMenuAnchor",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| {
                let Some(token) = args.0.first().and_then(js_value_to_opt_u64) else {
                    return;
                };
                if token == 0 {
                    return;
                }
                let (Some(x), Some(y), Some(w), Some(h)) = (
                    args.0.get(1).and_then(js_value_to_opt_f64),
                    args.0.get(2).and_then(js_value_to_opt_f64),
                    args.0.get(3).and_then(js_value_to_opt_f64),
                    args.0.get(4).and_then(js_value_to_opt_f64),
                ) else {
                    return;
                };
                let anchor_rect =
                    InputRect::new(x as f32, y as f32, (w as f32).max(0.0), (h as f32).max(0.0));
                let _ = io
                    .borrow_mut()
                    .update_text_menu_anchor(TextMenuToken(token), anchor_rect);
            })?,
        )?;
    }

    // hideTextMenu(token?) -> void
    {
        let io = Rc::clone(&host_io);
        target.set(
            "hideTextMenu",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| {
                let t = args.0.first().and_then(js_value_to_opt_u64).unwrap_or(0);
                let _ = io.borrow_mut().hide_text_menu(TextMenuToken(t));
            })?,
        )?;
    }

    // metrics() -> ViewMetricsSnapshot | null
    {
        let io = Rc::clone(&host_io);
        target.set(
            "metrics",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let Some(m) = io.borrow().metrics() else {
                        return Ok(Value::new_null(ctx));
                    };
                    let [lw, lh] = m.logical_size();
                    let obj = Object::new(ctx.clone())?;
                    obj.set("logicalWidth", f64::from(lw))?;
                    obj.set("logicalHeight", f64::from(lh))?;
                    obj.set("dpr", f64::from(m.device_pixel_ratio))?;
                    obj.set("viewPadding", insets_to_js(&ctx, m.view_padding)?)?;
                    obj.set("viewInsets", insets_to_js(&ctx, m.view_insets)?)?;
                    obj.set(
                        "systemGestureInsets",
                        insets_to_js(&ctx, m.system_gesture_insets)?,
                    )?;
                    obj.set("effectivePadding", insets_to_js(&ctx, m.effective_padding())?)?;
                    Ok(obj.into_value())
                },
            )?,
        )?;
    }

    // windowState() -> WindowStateSnapshot
    {
        let io = Rc::clone(&host_io);
        target.set(
            "windowState",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let st = io.borrow().window_state();
                    let o = Object::new(ctx.clone())?;
                    o.set("fullscreenRequested", st.fullscreen_requested)?;
                    o.set("fullscreenActual", st.fullscreen_actual)?;
                    o.set("keepAwakeRequested", st.keep_awake_requested)?;
                    o.set("keepAwakeActual", st.keep_awake_actual)?;
                    o.set(
                        "orientationRequested",
                        orientation_str(st.orientation_requested),
                    )?;
                    o.set("orientationActual", orientation_str(st.orientation_actual))?;
                    Ok(o)
                },
            )?,
        )?;
    }

    // setFullscreen(enabled: boolean) -> requestId
    {
        let io = Rc::clone(&host_io);
        target.set(
            "setFullscreen",
            Function::new(ctx.clone(), move |enabled: bool| -> f64 {
                io.borrow_mut().request_fullscreen(enabled) as f64
            })?,
        )?;
    }

    // setKeepAwake(enabled: boolean) -> requestId
    {
        let io = Rc::clone(&host_io);
        target.set(
            "setKeepAwake",
            Function::new(ctx.clone(), move |enabled: bool| -> f64 {
                io.borrow_mut().request_keep_awake(enabled) as f64
            })?,
        )?;
    }

    // setOrientation("auto" | "portrait" | "landscape") -> requestId
    {
        let io = Rc::clone(&host_io);
        target.set(
            "setOrientation",
            Function::new(ctx.clone(), move |mode: String| -> f64 {
                let lock = match mode.as_str() {
                    "portrait" => OrientationLock::Portrait,
                    "landscape" => OrientationLock::Landscape,
                    _ => OrientationLock::Auto,
                };
                io.borrow_mut().request_orientation(lock) as f64
            })?,
        )?;
    }

    // setOwnsBackNavigation(owns: boolean) -> void
    {
        let io = Rc::clone(&host_io);
        target.set(
            "setOwnsBackNavigation",
            Function::new(ctx.clone(), move |owns: bool| {
                io.borrow_mut().set_owns_back_navigation(owns);
            })?,
        )?;
    }

    // pollWindowOutcomes(max?) -> WindowCommandOutcome[]
    {
        let io = host_io;
        target.set(
            "pollWindowOutcomes",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      args: Rest<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<lim_rquickjs::rquickjs::Array<'js>> {
                    let max = args
                        .0
                        .first()
                        .and_then(js_value_to_opt_u32)
                        .filter(|&n| n > 0)
                        .unwrap_or(32) as usize;
                    let items = io.borrow_mut().poll_window_outcomes(max);
                    let arr = lim_rquickjs::rquickjs::Array::new(ctx.clone())?;
                    for (i, item) in items.into_iter().enumerate() {
                        let o = Object::new(ctx.clone())?;
                        o.set("requestId", item.request_id as f64)?;
                        o.set("accepted", item.accepted)?;
                        if let Some(r) = item.reason {
                            o.set("reason", r)?;
                        }
                        arr.set(i, o)?;
                    }
                    Ok(arr)
                },
            )?,
        )?;
    }

    Ok(())
}

fn insets_to_js<'js>(
    ctx: &Ctx<'js>,
    ins: Insets,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("top", f64::from(ins.top))?;
    o.set("right", f64::from(ins.right))?;
    o.set("bottom", f64::from(ins.bottom))?;
    o.set("left", f64::from(ins.left))?;
    Ok(o)
}

fn orientation_str(lock: OrientationLock) -> &'static str {
    match lock {
        OrientationLock::Auto => "auto",
        OrientationLock::Portrait => "portrait",
        OrientationLock::Landscape => "landscape",
    }
}

fn js_value_to_opt_u32(val: &Value<'_>) -> Option<u32> {
    if val.is_null() || val.is_undefined() {
        return None;
    }
    if let Some(i) = val.as_int() {
        return Some(i.max(0) as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
    {
        return Some(f.clamp(0.0, f64::from(u32::MAX)) as u32);
    }
    None
}

fn js_value_to_opt_u64(val: &Value<'_>) -> Option<u64> {
    if val.is_null() || val.is_undefined() {
        return None;
    }
    if let Some(i) = val.as_int() {
        return Some(i.max(0) as u64);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f >= 0.0
    {
        return Some(f.min(u64::MAX as f64) as u64);
    }
    None
}

fn js_value_to_opt_f64(val: &Value<'_>) -> Option<f64> {
    if val.is_null() || val.is_undefined() {
        return None;
    }
    if let Some(i) = val.as_int() {
        return Some(f64::from(i));
    }
    val.as_float().filter(|f| f.is_finite())
}

fn parse_ime_state_from_args(args: &[Value<'_>]) -> ImeState {
    let text = args
        .first()
        .and_then(|v| v.as_string())
        .and_then(|s| s.to_string().ok())
        .unwrap_or_default();
    let total = utf16_len(&text);
    let raw_base = args.get(1).and_then(js_value_to_opt_u32).unwrap_or(total);
    let raw_extent = args
        .get(2)
        .and_then(js_value_to_opt_u32)
        .unwrap_or(raw_base);
    let base = clamp_utf16_floor(&text, raw_base.min(total)).0;
    let extent = clamp_utf16_floor(&text, raw_extent.min(total)).0;
    let comp_start = args.get(3).and_then(js_value_to_opt_u32);
    let comp_end = args.get(4).and_then(js_value_to_opt_u32);
    let composing = match (comp_start, comp_end) {
        (Some(s), Some(e)) => {
            let cs = clamp_utf16_floor(&text, s.min(total)).0;
            let ce = clamp_utf16_floor(&text, e.min(total)).0;
            if cs < ce {
                Some(Utf16Range::new(cs, ce))
            } else {
                None
            }
        }
        _ => None,
    };
    let affinity = args
        .get(5)
        .and_then(|v| v.as_string())
        .and_then(|s| s.to_string().ok())
        .map(|s| match s.as_str() {
            "upstream" => TextAffinity::Upstream,
            _ => TextAffinity::Downstream,
        })
        .unwrap_or(TextAffinity::Downstream);
    ImeState {
        text,
        selection: Some(ImeSelection::with_affinity(base, extent, affinity)),
        composing,
    }
}

fn parse_ime_config_from_js(val: Option<&Value<'_>>) -> ImeConfig {
    let mut cfg = ImeConfig::default();
    let Some(v) = val else {
        return cfg;
    };
    let Some(obj) = v.as_object() else {
        return cfg;
    };
    if let Ok(kind_str) = obj.get::<_, String>("kind") {
        cfg.kind = match kind_str.to_ascii_lowercase().as_str() {
            "number" => ImeKind::Number,
            "decimal" => ImeKind::Decimal,
            "email" => ImeKind::Email,
            "url" => ImeKind::Url,
            "phone" | "tel" => ImeKind::Phone,
            "none" => ImeKind::None,
            _ => ImeKind::Text,
        };
    }
    if let Ok(action_str) = obj.get::<_, String>("action") {
        cfg.action = match action_str.to_ascii_lowercase().as_str() {
            "search" => ImeAction::Search,
            "go" => ImeAction::Go,
            "send" => ImeAction::Send,
            "next" => ImeAction::Next,
            "previous" => ImeAction::Previous,
            "newline" | "enter" => ImeAction::Newline,
            "none" => ImeAction::None,
            _ => ImeAction::Done,
        };
    }
    if let Ok(multiline) = obj.get::<_, bool>("multiline") {
        cfg.multiline = multiline;
    }
    if let Ok(obscure) = obj.get::<_, bool>("obscure") {
        cfg.obscure = obscure;
        if obscure {
            cfg.autocorrect = false;
        }
    }
    if let Ok(autocorrect) = obj.get::<_, bool>("autocorrect") {
        cfg.autocorrect = autocorrect;
    }
    cfg
}

fn parse_transform_4x4(val: Option<&Value<'_>>) -> Option<[f32; 16]> {
    let v = val?;
    if v.is_null() || v.is_undefined() {
        return None;
    }
    let obj = v.as_object()?;
    let mut mat = IDENTITY_TRANSFORM_4X4;
    for (i, slot) in mat.iter_mut().enumerate() {
        let elem: Value<'_> = obj.get(i as u32).ok()?;
        let num = js_value_to_opt_f64(&elem)?;
        let f = num as f32;
        if !f.is_finite() {
            return None;
        }
        *slot = f;
    }
    Some(mat)
}

#[cfg(test)]
mod tests {
    use lim_input::InputViewToken;
    use lim_rquickjs::{EnginePhase, LimJsRuntime};

    use super::*;

    #[test]
    fn host_rquickjs_ime_cursor_menu_and_engine_swap() {
        let handle = EngineHandle::new(UiEngine::new());
        let js = LimJsRuntime::new(handle.clone()).expect("js");
        let io = Rc::new(RefCell::new(HostIo::new(InputViewToken::new(0, 1))));
        let opened_count = Rc::new(RefCell::new(0usize));
        let opened_clone = Rc::clone(&opened_count);

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| {
                install(
                    &ctx,
                    Rc::clone(&io),
                    HostIoHooks {
                        on_ime_open: Some(Rc::new(move || *opened_clone.borrow_mut() += 1)),
                        ..Default::default()
                    },
                )
            })
            .expect("install");
        }

        let conn: f64 = js
            .eval(
                r#"(() => {
                    const c = __lim_host_io.openIme('hi', 2, 2, null, null, { action: 'search' });
                    __lim_host_io.setImeCaretRect(10, 20, 2, 16);
                    __lim_host_io.setCursor('ibeam');
                    __lim_host_io.showTextMenu({
                        x: 5, y: 10, width: 60, height: 24,
                        selectedText: 'hi', editable: true, canCopy: true, canCut: true
                    });
                    return c;
                })()"#,
            )
            .expect("eval");
        assert_eq!(conn, 1.0);
        assert_eq!(*opened_count.borrow(), 1);
        assert_eq!(io.borrow().cursor(), HostCursor::IBeam);
        assert_eq!(io.borrow().active_text_menu_token(), 1);

        // Verify with_swapped_engine always restores the external engine even on error.
        let mut external = UiEngine::new();
        let slot = external.create_slot(1.0f32);
        let _ = slot;
        let err = with_swapped_engine(&handle, &mut external, || -> Result<(), &'static str> {
            assert_eq!(handle.with_engine_ref(|e| Ok(e.slot_count())).unwrap(), 1);
            Err("boom")
        });
        assert!(err.is_err());
        assert_eq!(external.slot_count(), 1);
    }
}
