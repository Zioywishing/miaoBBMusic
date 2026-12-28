//! Independent QuickJS adapter for `lim-text-input` (static registration at app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-text-input`.
//! - Installs global `__lim_text_input` via [`install`].
//! - Exposes pure editing, IME synchronization, selection/handle drag, and horizontal viewport
//!   scroll primitives directly from [`TextEditingController`].

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_rquickjs::rquickjs::function::{Opt, Rest};
use lim_rquickjs::rquickjs::{Ctx, Exception, Function, Null, Object, Value};
use lim_text_input::{
    SelectionHandle, TextAffinity, TextDocumentConfig, TextEditAction, TextEditEffects,
    TextEditingController, TextEditingValue, TextInputError, TextPosition, TextRange,
    TextSelection,
};

/// Retained [`TextEditingController`] store shared between Rust host code and QuickJS.
#[derive(Debug, Default)]
pub struct TextInputAdapterStore {
    controllers: HashMap<u32, TextEditingController>,
    next_id: u32,
}

impl TextInputAdapterStore {
    /// Creates an empty [`TextInputAdapterStore`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            controllers: HashMap::new(),
            next_id: 1,
        }
    }

    /// Creates a new [`TextEditingController`] from `config`, registers it, and returns its ID.
    pub fn create(&mut self, config: TextDocumentConfig) -> Result<u32, TextInputError> {
        let id = self.allocate_id()?;
        self.controllers.insert(id, TextEditingController::new(config));
        Ok(id)
    }

    /// Destroys the controller registered under `id`. Returns `true` if one existed.
    pub fn destroy(&mut self, id: u32) -> bool {
        self.controllers.remove(&id).is_some()
    }

    /// Returns a shared reference to the [`TextEditingController`] registered under `id`.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&TextEditingController> {
        self.controllers.get(&id)
    }

    /// Returns a mutable reference to the [`TextEditingController`] registered under `id`.
    #[must_use]
    pub fn get_mut(&mut self, id: u32) -> Option<&mut TextEditingController> {
        self.controllers.get_mut(&id)
    }

    /// Returns a shared reference to the authoritative [`TextEditingValue`] registered under `id`.
    #[must_use]
    pub fn value(&self, id: u32) -> Option<&TextEditingValue> {
        self.controllers.get(&id).map(TextEditingController::value)
    }

    /// Returns the number of active text-editing controllers.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.controllers.len()
    }

    /// Returns `true` if no text-editing controllers are registered.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.controllers.is_empty()
    }

    fn allocate_id(&mut self) -> Result<u32, TextInputError> {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(TextInputError::InvalidParameter(
                "text input controller id space exhausted",
            ))?;
        Ok(id)
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn is_missing(val: &Value<'_>) -> bool {
    val.is_undefined() || val.is_null()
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

fn require_bool(val: &Value<'_>, field: &str) -> Result<bool, String> {
    val.as_bool().ok_or_else(|| {
        format!(
            "TypeMismatch: expected boolean for '{field}', got {:?}",
            val.type_of()
        )
    })
}

fn parse_opt_bool(val: Option<&Value<'_>>, field: &str) -> Result<bool, String> {
    let Some(v) = val else {
        return Ok(false);
    };
    if is_missing(v) {
        return Ok(false);
    }
    require_bool(v, field)
}

fn require_f32(val: &Value<'_>, field: &str) -> Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        f64::from(i)
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!(
            "TypeMismatch: expected number for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    let f = raw as f32;
    if !f.is_finite() {
        return Err(format!("InvalidSpec: '{field}' overflowed f32"));
    }
    Ok(f)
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

fn parse_opt_affinity(val: Option<&Value<'_>>) -> Result<TextAffinity, String> {
    let Some(v) = val else {
        return Ok(TextAffinity::Downstream);
    };
    if is_missing(v) {
        return Ok(TextAffinity::Downstream);
    }
    let s = require_string(v, "affinity")?;
    match s.as_str() {
        "upstream" => Ok(TextAffinity::Upstream),
        "downstream" => Ok(TextAffinity::Downstream),
        other => Err(format!(
            "InvalidSpec: unsupported affinity '{other}'; expected 'upstream' or 'downstream'"
        )),
    }
}

fn affinity_to_str(affinity: TextAffinity) -> &'static str {
    match affinity {
        TextAffinity::Upstream => "upstream",
        TextAffinity::Downstream => "downstream",
    }
}

fn parse_opt_range(
    start: Option<&Value<'_>>,
    end: Option<&Value<'_>>,
    start_name: &str,
    end_name: &str,
) -> Result<Option<TextRange>, String> {
    let s_present = start.is_some_and(|v| !is_missing(v));
    let e_present = end.is_some_and(|v| !is_missing(v));
    match (s_present, e_present) {
        (false, false) => Ok(None),
        (true, true) => {
            let s = parse_u32(start.unwrap(), start_name)?;
            let e = parse_u32(end.unwrap(), end_name)?;
            Ok(Some(TextRange::new(s, e)))
        }
        _ => Err(format!(
            "InvalidSpec: both '{start_name}' and '{end_name}' must be provided together"
        )),
    }
}

fn parse_handle(val: &Value<'_>) -> Result<SelectionHandle, String> {
    let s = require_string(val, "handle")?;
    match s.as_str() {
        "caret" => Ok(SelectionHandle::Caret),
        "start" => Ok(SelectionHandle::Start),
        "end" => Ok(SelectionHandle::End),
        other => Err(format!(
            "InvalidSpec: unsupported handle '{other}'; expected 'caret', 'start', or 'end'"
        )),
    }
}

fn parse_config(val: Option<Value<'_>>) -> Result<TextDocumentConfig, String> {
    let mut cfg = TextDocumentConfig::default();
    let Some(v) = val else {
        return Ok(cfg);
    };
    if is_missing(&v) {
        return Ok(cfg);
    }
    let Some(obj) = v.as_object() else {
        return Err(format!(
            "TypeMismatch: expected config object, got {:?}",
            v.type_of()
        ));
    };

    let get_val = |k: &str| obj.get::<_, Value<'_>>(k).map_err(|e| format!("JsError: {e}"));

    let multiline = get_val("multiline")?;
    if !is_missing(&multiline) {
        cfg.multiline = require_bool(&multiline, "multiline")?;
    }
    let read_only = get_val("readOnly")?;
    if !is_missing(&read_only) {
        cfg.read_only = require_bool(&read_only, "readOnly")?;
    }
    let obscure = get_val("obscure")?;
    if !is_missing(&obscure) {
        cfg.obscure = require_bool(&obscure, "obscure")?;
    }
    let max_len = get_val("maxUtf16Len")?;
    if !is_missing(&max_len) {
        cfg.max_utf16_len = Some(parse_u32(&max_len, "maxUtf16Len")?);
    }
    let max_undo = get_val("maxUndoSteps")?;
    if !is_missing(&max_undo) {
        cfg.max_undo_steps = parse_u32(&max_undo, "maxUndoSteps")? as usize;
    }

    Ok(cfg)
}

fn parse_bool_flag(payload: Option<&Value<'_>>, field: &str) -> Result<bool, String> {
    let Some(v) = payload else {
        return Ok(false);
    };
    if is_missing(v) {
        return Ok(false);
    }
    if let Some(b) = v.as_bool() {
        return Ok(b);
    }
    if let Some(obj) = v.as_object() {
        let prop: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
        if is_missing(&prop) {
            return Ok(false);
        }
        return require_bool(&prop, field);
    }
    Err(format!(
        "TypeMismatch: expected boolean or {{ {field}: boolean }} for action payload, got {:?}",
        v.type_of()
    ))
}

fn parse_action(name: &str, payload: Option<&Value<'_>>) -> Result<TextEditAction, String> {
    match name {
        "insertText" => {
            let v = payload.ok_or_else(|| {
                "TypeMismatch: 'insertText' requires a string payload".to_string()
            })?;
            Ok(TextEditAction::InsertText(require_string(v, "payload")?))
        }
        "paste" => {
            let v = payload
                .ok_or_else(|| "TypeMismatch: 'paste' requires a string payload".to_string())?;
            Ok(TextEditAction::Paste(require_string(v, "payload")?))
        }
        "deleteBackward" => Ok(TextEditAction::DeleteBackward),
        "deleteForward" => Ok(TextEditAction::DeleteForward),
        "deleteWordBackward" => Ok(TextEditAction::DeleteWordBackward),
        "deleteWordForward" => Ok(TextEditAction::DeleteWordForward),
        "deleteToLineStart" => Ok(TextEditAction::DeleteToLineStart),
        "deleteToLineEnd" => Ok(TextEditAction::DeleteToLineEnd),
        "moveLeft" => Ok(TextEditAction::MoveLeft {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveRight" => Ok(TextEditAction::MoveRight {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveWordLeft" => Ok(TextEditAction::MoveWordLeft {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveWordRight" => Ok(TextEditAction::MoveWordRight {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveLineStart" => Ok(TextEditAction::MoveLineStart {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveLineEnd" => Ok(TextEditAction::MoveLineEnd {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveDocStart" => Ok(TextEditAction::MoveDocStart {
            select: parse_bool_flag(payload, "select")?,
        }),
        "moveDocEnd" => Ok(TextEditAction::MoveDocEnd {
            select: parse_bool_flag(payload, "select")?,
        }),
        "selectAll" => Ok(TextEditAction::SelectAll),
        "collapseSelection" => Ok(TextEditAction::CollapseSelection {
            to_end: parse_bool_flag(payload, "toEnd")?,
        }),
        "copy" => Ok(TextEditAction::Copy),
        "cut" => Ok(TextEditAction::Cut),
        "undo" => Ok(TextEditAction::Undo),
        "redo" => Ok(TextEditAction::Redo),
        other => Err(format!("InvalidSpec: unknown action '{other}'")),
    }
}

fn value_to_js<'js>(
    ctx: &Ctx<'js>,
    ctrl: &TextEditingController,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let val = ctrl.value();
    let out = Object::new(ctx.clone())?;
    out.set("text", val.text.as_str())?;
    out.set("selectionBase", val.selection.base)?;
    out.set("selectionExtent", val.selection.extent)?;
    out.set("affinity", affinity_to_str(val.selection.affinity))?;
    match val.composing {
        Some(r) => {
            out.set("composingStart", r.start)?;
            out.set("composingEnd", r.end)?;
        }
        None => {
            out.set("composingStart", Null)?;
            out.set("composingEnd", Null)?;
        }
    }
    out.set("scrollX", f64::from(ctrl.scroll_x()))?;
    out.set("canUndo", ctrl.can_undo())?;
    out.set("canRedo", ctrl.can_redo())?;
    out.set("revision", ctrl.revision() as f64)?;
    Ok(out)
}

fn effects_to_js<'js>(
    ctx: &Ctx<'js>,
    fx: &TextEditEffects,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let out = Object::new(ctx.clone())?;
    out.set("textChanged", fx.text_changed)?;
    out.set("selectionChanged", fx.selection_changed)?;
    out.set("composingChanged", fx.composing_changed)?;
    out.set("syncToIme", fx.sync_to_ime)?;
    match &fx.clipboard_write {
        Some(s) => out.set("clipboardWrite", s.as_str())?,
        None => out.set("clipboardWrite", Null)?,
    }
    out.set("requestPaste", fx.request_paste)?;
    Ok(out)
}

fn scroll_result_to_js<'js>(
    ctx: &Ctx<'js>,
    changed: bool,
    scroll_x: f32,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let out = Object::new(ctx.clone())?;
    out.set("changed", changed)?;
    out.set("scrollX", f64::from(scroll_x))?;
    Ok(out)
}

fn with_ctrl_mut<'js, R>(
    ctx: &Ctx<'js>,
    store: &Rc<RefCell<TextInputAdapterStore>>,
    id_val: &Value<'js>,
    f: impl FnOnce(&mut TextEditingController) -> Result<R, String>,
) -> lim_rquickjs::rquickjs::Result<R> {
    let id = parse_u32(id_val, "id").map_err(|m| throw_js(ctx, m))?;
    let mut guard = store
        .try_borrow_mut()
        .map_err(|_| throw_js(ctx, "ReentrantBorrow: TextInputAdapterStore"))?;
    let ctrl = guard
        .controllers
        .get_mut(&id)
        .ok_or_else(|| throw_js(ctx, format!("InvalidHandle: unknown text input id {id}")))?;
    f(ctrl).map_err(|m| throw_js(ctx, m))
}

fn req_arg<'a, 'js>(
    args: &'a [Value<'js>],
    idx: usize,
    name: &str,
) -> Result<&'a Value<'js>, String> {
    args.get(idx)
        .ok_or_else(|| format!("TypeMismatch: missing required argument '{name}'"))
}

fn parse_editing_value_args(args: &[Value<'_>]) -> Result<TextEditingValue, String> {
    let text = require_string(req_arg(args, 1, "text")?, "text")?;
    let base = parse_u32(req_arg(args, 2, "base")?, "base")?;
    let extent = parse_u32(req_arg(args, 3, "extent")?, "extent")?;
    let affinity = parse_opt_affinity(args.get(4))?;
    let composing = parse_opt_range(args.get(5), args.get(6), "compStart", "compEnd")?;
    Ok(TextEditingValue {
        text,
        selection: TextSelection::with_affinity(base, extent, affinity),
        composing,
    })
}

/// Installs the global `__lim_text_input` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<TextInputAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // create(config?) -> id
    {
        let st = Rc::clone(&store);
        ns.set(
            "create",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, config_val: Opt<Value<'js>>| -> lim_rquickjs::rquickjs::Result<u32> {
                    let config = parse_config(config_val.0).map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextInputAdapterStore"))?;
                    guard
                        .create(config)
                        .map_err(|e| throw_js(&ctx, format!("TextInputError: {e}")))
                },
            )?,
        )?;
    }

    // destroy(id) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroy",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextInputAdapterStore"))?;
                    Ok(guard.destroy(id))
                },
            )?,
        )?;
    }

    // value(id) -> { text, selectionBase, selectionExtent, affinity, composingStart, composingEnd, scrollX, canUndo, canRedo, revision }
    {
        let st = Rc::clone(&store);
        ns.set(
            "value",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextInputAdapterStore"))?;
                    let ctrl = guard.controllers.get(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown text input id {id}"))
                    })?;
                    value_to_js(&ctx, ctrl)
                },
            )?,
        )?;
    }

    // setText(id, text) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "setText",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, text_val: Value<'js>| {
                    let text = require_string(&text_val, "text").map_err(|m| throw_js(&ctx, m))?;
                    let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| Ok(c.set_text(&text)))?;
                    effects_to_js(&ctx, &fx)
                },
            )?,
        )?;
    }

    // setValue(id, text, base, extent, affinity?, compStart?, compEnd?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "setValue",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
                let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                let val = parse_editing_value_args(&args.0).map_err(|m| throw_js(&ctx, m))?;
                let fx = with_ctrl_mut(&ctx, &st, id_val, |c| {
                    c.set_value(val).map_err(|e| format!("TextInputError: {e}"))
                })?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // applyImeValue(id, text, base, extent, affinity?, compStart?, compEnd?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "applyImeValue",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
                let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                let val = parse_editing_value_args(&args.0).map_err(|m| throw_js(&ctx, m))?;
                let fx = with_ctrl_mut(&ctx, &st, id_val, |c| {
                    c.apply_ime_value(val)
                        .map_err(|e| format!("TextInputError: {e}"))
                })?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // applyAction(id, actionName, payload?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "applyAction",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      action_val: Value<'js>,
                      payload_val: Opt<Value<'js>>| {
                    let name =
                        require_string(&action_val, "actionName").map_err(|m| throw_js(&ctx, m))?;
                    let action =
                        parse_action(&name, payload_val.0.as_ref()).map_err(|m| throw_js(&ctx, m))?;
                    let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| {
                        c.apply_action(action)
                            .map_err(|e| format!("TextInputError: {e}"))
                    })?;
                    effects_to_js(&ctx, &fx)
                },
            )?,
        )?;
    }

    // selectPosition(id, offset, affinity?, extend?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "selectPosition",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
                let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                let offset = parse_u32(
                    req_arg(&args.0, 1, "offset").map_err(|m| throw_js(&ctx, m))?,
                    "offset",
                )
                .map_err(|m| throw_js(&ctx, m))?;
                let affinity =
                    parse_opt_affinity(args.0.get(2)).map_err(|m| throw_js(&ctx, m))?;
                let extend =
                    parse_opt_bool(args.0.get(3), "extend").map_err(|m| throw_js(&ctx, m))?;
                let fx = with_ctrl_mut(&ctx, &st, id_val, |c| {
                    Ok(c.select_position(TextPosition::new(offset, affinity), extend))
                })?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // selectWord(id, start, end) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "selectWord",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, start_val: Value<'js>, end_val: Value<'js>| {
                    let start = parse_u32(&start_val, "start").map_err(|m| throw_js(&ctx, m))?;
                    let end = parse_u32(&end_val, "end").map_err(|m| throw_js(&ctx, m))?;
                    let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| {
                        Ok(c.select_word(TextRange::new(start, end)))
                    })?;
                    effects_to_js(&ctx, &fx)
                },
            )?,
        )?;
    }

    // beginSelectionDrag(id, offset, affinity?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "beginSelectionDrag",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
                let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                let offset = parse_u32(
                    req_arg(&args.0, 1, "offset").map_err(|m| throw_js(&ctx, m))?,
                    "offset",
                )
                .map_err(|m| throw_js(&ctx, m))?;
                let affinity =
                    parse_opt_affinity(args.0.get(2)).map_err(|m| throw_js(&ctx, m))?;
                let fx = with_ctrl_mut(&ctx, &st, id_val, |c| {
                    Ok(c.begin_selection_drag(TextPosition::new(offset, affinity)))
                })?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // beginWordSelectionDrag(id, start, end) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "beginWordSelectionDrag",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, start_val: Value<'js>, end_val: Value<'js>| {
                    let start = parse_u32(&start_val, "start").map_err(|m| throw_js(&ctx, m))?;
                    let end = parse_u32(&end_val, "end").map_err(|m| throw_js(&ctx, m))?;
                    let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| {
                        Ok(c.begin_word_selection_drag(TextRange::new(start, end)))
                    })?;
                    effects_to_js(&ctx, &fx)
                },
            )?,
        )?;
    }

    // updateSelectionDrag(id, offset, affinity?, wordStart?, wordEnd?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "updateSelectionDrag",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
                let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                let offset = parse_u32(
                    req_arg(&args.0, 1, "offset").map_err(|m| throw_js(&ctx, m))?,
                    "offset",
                )
                .map_err(|m| throw_js(&ctx, m))?;
                let affinity =
                    parse_opt_affinity(args.0.get(2)).map_err(|m| throw_js(&ctx, m))?;
                let word = parse_opt_range(args.0.get(3), args.0.get(4), "wordStart", "wordEnd")
                    .map_err(|m| throw_js(&ctx, m))?;
                let fx = with_ctrl_mut(&ctx, &st, id_val, |c| {
                    Ok(c.update_selection_drag(TextPosition::new(offset, affinity), word))
                })?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // endSelectionDrag(id) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "endSelectionDrag",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| {
                let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| Ok(c.end_selection_drag()))?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // beginHandleDrag(id, handle) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "beginHandleDrag",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, handle_val: Value<'js>| {
                    let handle = parse_handle(&handle_val).map_err(|m| throw_js(&ctx, m))?;
                    let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| Ok(c.begin_handle_drag(handle)))?;
                    effects_to_js(&ctx, &fx)
                },
            )?,
        )?;
    }

    // updateHandleDrag(id, offset, affinity?) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "updateHandleDrag",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
                let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                let offset = parse_u32(
                    req_arg(&args.0, 1, "offset").map_err(|m| throw_js(&ctx, m))?,
                    "offset",
                )
                .map_err(|m| throw_js(&ctx, m))?;
                let affinity =
                    parse_opt_affinity(args.0.get(2)).map_err(|m| throw_js(&ctx, m))?;
                let fx = with_ctrl_mut(&ctx, &st, id_val, |c| {
                    Ok(c.update_handle_drag(TextPosition::new(offset, affinity)))
                })?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // endHandleDrag(id) -> effects
    {
        let st = Rc::clone(&store);
        ns.set(
            "endHandleDrag",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| {
                let fx = with_ctrl_mut(&ctx, &st, &id_val, |c| Ok(c.end_handle_drag()))?;
                effects_to_js(&ctx, &fx)
            })?,
        )?;
    }

    // clampViewportScroll(id, viewportW, contentW, caretX, caretW) -> { changed, scrollX }
    {
        let st = Rc::clone(&store);
        ns.set(
            "clampViewportScroll",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                    let viewport_w = require_f32(
                        req_arg(&args.0, 1, "viewportW").map_err(|m| throw_js(&ctx, m))?,
                        "viewportW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let content_w = require_f32(
                        req_arg(&args.0, 2, "contentW").map_err(|m| throw_js(&ctx, m))?,
                        "contentW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let caret_x = require_f32(
                        req_arg(&args.0, 3, "caretX").map_err(|m| throw_js(&ctx, m))?,
                        "caretX",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let caret_w = require_f32(
                        req_arg(&args.0, 4, "caretW").map_err(|m| throw_js(&ctx, m))?,
                        "caretW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let (changed, scroll_x) = with_ctrl_mut(&ctx, &st, id_val, |c| {
                        Ok(c.clamp_viewport_scroll(viewport_w, content_w, caret_x, caret_w))
                    })?;
                    scroll_result_to_js(&ctx, changed, scroll_x)
                },
            )?,
        )?;
    }

    // panViewportScroll(id, deltaX, viewportW, contentW) -> { changed, scrollX }
    {
        let st = Rc::clone(&store);
        ns.set(
            "panViewportScroll",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                    let delta_x = require_f32(
                        req_arg(&args.0, 1, "deltaX").map_err(|m| throw_js(&ctx, m))?,
                        "deltaX",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let viewport_w = require_f32(
                        req_arg(&args.0, 2, "viewportW").map_err(|m| throw_js(&ctx, m))?,
                        "viewportW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let content_w = require_f32(
                        req_arg(&args.0, 3, "contentW").map_err(|m| throw_js(&ctx, m))?,
                        "contentW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let (changed, scroll_x) = with_ctrl_mut(&ctx, &st, id_val, |c| {
                        Ok(c.pan_viewport_scroll(delta_x, viewport_w, content_w))
                    })?;
                    scroll_result_to_js(&ctx, changed, scroll_x)
                },
            )?,
        )?;
    }

    // autoScrollVelocity(localX, viewportW) -> number
    {
        ns.set(
            "autoScrollVelocity",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, local_x_val: Value<'js>, viewport_w_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let local_x =
                        require_f32(&local_x_val, "localX").map_err(|m| throw_js(&ctx, m))?;
                    let viewport_w =
                        require_f32(&viewport_w_val, "viewportW").map_err(|m| throw_js(&ctx, m))?;
                    Ok(f64::from(TextEditingController::auto_scroll_velocity(
                        local_x, viewport_w,
                    )))
                },
            )?,
        )?;
    }

    // stepAutoScroll(id, dtSecs, velocity, viewportW, contentW) -> { changed, scrollX }
    {
        let st = store;
        ns.set(
            "stepAutoScroll",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                    let dt_secs = require_f32(
                        req_arg(&args.0, 1, "dtSecs").map_err(|m| throw_js(&ctx, m))?,
                        "dtSecs",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let velocity = require_f32(
                        req_arg(&args.0, 2, "velocity").map_err(|m| throw_js(&ctx, m))?,
                        "velocity",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let viewport_w = require_f32(
                        req_arg(&args.0, 3, "viewportW").map_err(|m| throw_js(&ctx, m))?,
                        "viewportW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let content_w = require_f32(
                        req_arg(&args.0, 4, "contentW").map_err(|m| throw_js(&ctx, m))?,
                        "contentW",
                    )
                    .map_err(|m| throw_js(&ctx, m))?;
                    let (changed, scroll_x) = with_ctrl_mut(&ctx, &st, id_val, |c| {
                        Ok(c.step_auto_scroll(dt_secs, velocity, viewport_w, content_w))
                    })?;
                    scroll_result_to_js(&ctx, changed, scroll_x)
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_text_input", ns)?;
    Ok(())
}
