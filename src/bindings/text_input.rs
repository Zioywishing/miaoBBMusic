//! QuickJS text input adapter and host IME synchronization bridge.
//!
//! Delegates `__lim_text_input` core editing primitives to `lim-text-input-rquickjs`,
//! augments the global with explicit host focus/blur/detach/programmatic-sync hooks,
//! and provides UTF-16-safe bidirectional synchronization between `lim_input::ImeState`
//! and `TextInputAdapterStore` with zero echo loops and strict generation/connection
//! isolation across routes, accounts, and component lifetimes.

#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc};

use anyhow::Result;
use lim_input::{ImeConnectionId, ImeSelection, ImeState, Utf16Range};
use lim_rquickjs::EngineHandle;
use lim_rquickjs::rquickjs::{self, Ctx, Exception, Function, Object, Value};
use lim_text_input::{
    TextAffinity, TextEditAction, TextEditEffects, TextEditingValue, TextInputError, TextRange,
    TextSelection, utf16_len, utf16_range_to_utf8, utf16_to_utf8,
};
use lim_ui_core::NodeId;

pub(crate) use lim_text_input_rquickjs::TextInputAdapterStore;

const MAX_PLACEHOLDER_BYTES: usize = 512;

const fn to_input_affinity(affinity: TextAffinity) -> lim_input::TextAffinity {
    match affinity {
        TextAffinity::Upstream => lim_input::TextAffinity::Upstream,
        TextAffinity::Downstream => lim_input::TextAffinity::Downstream,
    }
}

const fn from_input_affinity(affinity: lim_input::TextAffinity) -> TextAffinity {
    match affinity {
        lim_input::TextAffinity::Upstream => TextAffinity::Upstream,
        lim_input::TextAffinity::Downstream => TextAffinity::Downstream,
    }
}

fn is_read_only_safe_action(action: &TextEditAction) -> bool {
    matches!(
        action,
        TextEditAction::MoveLeft { .. }
            | TextEditAction::MoveRight { .. }
            | TextEditAction::MoveWordLeft { .. }
            | TextEditAction::MoveWordRight { .. }
            | TextEditAction::MoveLineStart { .. }
            | TextEditAction::MoveLineEnd { .. }
            | TextEditAction::MoveDocStart { .. }
            | TextEditAction::MoveDocEnd { .. }
            | TextEditAction::SelectAll
            | TextEditAction::CollapseSelection { .. }
            | TextEditAction::Copy
    )
}

fn value_to_ime_state(val: &TextEditingValue) -> ImeState {
    ImeState {
        text: val.text.clone(),
        selection: Some(ImeSelection::with_affinity(
            val.selection.base,
            val.selection.extent,
            to_input_affinity(val.selection.affinity),
        )),
        composing: val.composing.map(|r| Utf16Range::new(r.start, r.end)),
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn parse_u32(val: &Value<'_>, field: &str) -> std::result::Result<u32, String> {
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

fn required_argb<'js>(ctx: &Ctx<'js>, opts: &Object<'js>, field: &str) -> rquickjs::Result<i32> {
    let value = opts.get::<_, Value<'js>>(field)?;
    if let Some(i) = value.as_int() {
        return Ok(i);
    }
    if let Some(f) = value.as_float()
        && f.fract() == 0.0
        && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&f)
    {
        return Ok(f as i32);
    }
    Err(throw_js(
        ctx,
        format!("TypeMismatch: expected i32 for '{field}'"),
    ))
}

fn required_font_size<'js>(ctx: &Ctx<'js>, opts: &Object<'js>) -> rquickjs::Result<f32> {
    let value = opts.get::<_, Value<'js>>("fontSize")?;
    value
        .as_int()
        .map(f64::from)
        .or_else(|| value.as_float())
        .map(|size| size as f32)
        .filter(|size| size.is_finite() && *size > 0.0)
        .ok_or_else(|| throw_js(ctx, "TypeMismatch: expected positive finite 'fontSize'"))
}

fn parse_string_default(obj: &Object<'_>, field: &str) -> String {
    let Ok(val) = obj.get::<_, Value<'_>>(field) else {
        return String::new();
    };
    let Some(s) = val.as_string() else {
        return String::new();
    };
    let Ok(text) = s.to_string() else {
        return String::new();
    };
    if text.len() <= MAX_PLACEHOLDER_BYTES {
        text
    } else {
        let mut end = MAX_PLACEHOLDER_BYTES;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text[..end].to_owned()
    }
}

/// Authoritative identity & visual metadata of the single active TS text input target.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ActiveTextFieldTarget {
    pub(crate) controller_id: u32,
    pub(crate) node_id: NodeId,
    pub(crate) caret: Option<lim_ui_core::Slot<[f32; 4]>>,
    pub(crate) page_generation: u64,
    pub(crate) connection_id: Option<ImeConnectionId>,
    pub(crate) multiline: bool,
    pub(crate) search: bool,
    pub(crate) suppress_soft_keyboard: bool,
    pub(crate) rich_emotes: bool,
    pub(crate) sending: bool,
    pub(crate) placeholder: String,
    pub(crate) font_size: f32,
    pub(crate) ink_argb: i32,
    pub(crate) muted_argb: i32,
}

/// Tracks the currently focused TS text input controller for host `HostIo` / `ImeEvent`
/// and Android native editor routing, keyed by `(controller_id, node_id, page_generation,
/// connection_id)` with explicit focus/blur/detach and edit-source separation.
#[derive(Debug, Default)]
pub(crate) struct ActiveTextFieldBridge {
    active: Option<ActiveTextFieldTarget>,
    current_page_generation: u64,
    programmatic_dirty: bool,
    focus_changed: bool,
    previous_replaced_id: Option<u32>,
}

impl ActiveTextFieldBridge {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            active: None,
            current_page_generation: 0,
            programmatic_dirty: false,
            focus_changed: false,
            previous_replaced_id: None,
        }
    }

    /// Updates the authoritative page/session generation. If the currently focused TS text
    /// field belonged to an older generation, it is immediately detached and its old
    /// `controller_id` is returned so the host can close the stale IME session.
    pub(crate) fn set_page_generation(&mut self, generation: u64) -> Option<u32> {
        self.current_page_generation = generation;
        if let Some(target) = &self.active
            && target.page_generation != generation
        {
            let old_id = target.controller_id;
            self.active = None;
            self.programmatic_dirty = false;
            self.focus_changed = true;
            return Some(old_id);
        }
        None
    }

    /// Focuses a TS text input target in the current page generation.
    /// Preserves `connection_id` when updating metadata on the exact same live target
    /// `(controller_id, node_id, page_generation, multiline, search)` so theme/layout
    /// updates never recreate an active Android `LimEditText` session.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn focus(
        &mut self,
        controller_id: u32,
        node_id: NodeId,
        multiline: bool,
        search: bool,
        suppress_soft_keyboard: bool,
        rich_emotes: bool,
        sending: bool,
        placeholder: String,
        font_size: f32,
        ink_argb: i32,
        muted_argb: i32,
    ) {
        if let Some(existing) = &mut self.active
            && existing.controller_id == controller_id
            && existing.node_id == node_id
            && existing.page_generation == self.current_page_generation
            && existing.multiline == multiline
            && existing.search == search
        {
            let meta_changed = existing.suppress_soft_keyboard != suppress_soft_keyboard
                || existing.rich_emotes != rich_emotes
                || existing.sending != sending
                || existing.placeholder != placeholder
                || (existing.font_size - font_size).abs() > 1e-3
                || existing.ink_argb != ink_argb
                || existing.muted_argb != muted_argb;
            existing.suppress_soft_keyboard = suppress_soft_keyboard;
            existing.rich_emotes = rich_emotes;
            existing.sending = sending;
            existing.placeholder = placeholder;
            existing.font_size = font_size;
            existing.ink_argb = ink_argb;
            existing.muted_argb = muted_argb;
            if meta_changed {
                self.focus_changed = true;
            }
            return;
        }
        if let Some(prev) = self.active.take()
            && prev.controller_id != controller_id
        {
            self.previous_replaced_id = Some(prev.controller_id);
        }
        self.active = Some(ActiveTextFieldTarget {
            caret: None,
            controller_id,
            node_id,
            page_generation: self.current_page_generation,
            connection_id: None,
            multiline,
            search,
            suppress_soft_keyboard,
            rich_emotes,
            sending,
            placeholder,
            font_size,
            ink_argb,
            muted_argb,
        });
        self.programmatic_dirty = true;
        self.focus_changed = true;
    }

    /// Blurs the active target only when `controller_id` matches the currently active target.
    pub(crate) fn blur(&mut self, controller_id: u32) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|t| t.controller_id == controller_id)
        {
            self.active = None;
            self.programmatic_dirty = false;
            self.focus_changed = true;
            return true;
        }
        false
    }

    /// Detaches either a specific controller (`Some(id)`) or unconditionally (`None`).
    /// Unconditional detach records the removed controller in `previous_replaced_id` so the
    /// next host flush delivers a `"blur"` event to the displaced TS `<TextInput>`.
    pub(crate) fn detach(&mut self, controller_id: Option<u32>) -> Option<ActiveTextFieldTarget> {
        let should_detach = match (controller_id, self.active.as_ref()) {
            (Some(id), Some(cur)) => cur.controller_id == id,
            (None, Some(_)) => true,
            _ => false,
        };
        if should_detach {
            self.programmatic_dirty = false;
            self.focus_changed = true;
            let removed = self.active.take();
            if controller_id.is_none()
                && let Some(ref target) = removed
            {
                self.previous_replaced_id = Some(target.controller_id);
            }
            removed
        } else {
            None
        }
    }

    /// Marks the active controller as having a programmatic (non-host) edit that must be
    /// pushed to the platform IME / Android native editor without triggering an echo loop.
    pub(crate) fn notify_programmatic_sync(&mut self, controller_id: u32) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|t| t.controller_id == controller_id)
        {
            self.programmatic_dirty = true;
            return true;
        }
        false
    }

    /// Consumes and returns whether a programmatic edit needs to be pushed to the host IME.
    pub(crate) fn take_programmatic_dirty(&mut self) -> bool {
        std::mem::take(&mut self.programmatic_dirty)
    }

    /// Consumes and returns whether focus/blur/detach/metadata changed since the last sync.
    pub(crate) fn take_focus_changed(&mut self) -> bool {
        std::mem::take(&mut self.focus_changed)
    }

    /// Consumes a previously focused controller ID that was displaced by another TS `TextInput`
    /// claiming focus, so the host can notify the displaced input to blur cleanly.
    pub(crate) fn take_replaced_controller(&mut self) -> Option<u32> {
        self.previous_replaced_id.take()
    }

    /// Returns the currently active TS text field target if it matches the active generation.
    #[must_use]
    pub(crate) fn active_target(&self) -> Option<&ActiveTextFieldTarget> {
        self.active
            .as_ref()
            .filter(|t| t.page_generation == self.current_page_generation)
    }

    /// Binds or clears the host `ImeConnectionId` on the active target only if both
    /// `controller_id` and `page_generation` still match.
    pub(crate) fn set_connection_id(
        &mut self,
        controller_id: u32,
        page_generation: u64,
        conn: Option<ImeConnectionId>,
    ) -> bool {
        if let Some(target) = &mut self.active
            && target.controller_id == controller_id
            && target.page_generation == page_generation
            && page_generation == self.current_page_generation
        {
            target.connection_id = conn;
            return true;
        }
        false
    }

    /// Returns the active target only if it is bound to `conn` and belongs to the current
    /// `page_generation`, preventing stale connections from mutating a new input box.
    #[must_use]
    pub(crate) fn matches_connection(&self, conn: ImeConnectionId) -> Option<&ActiveTextFieldTarget> {
        self.active_target()
            .filter(|t| t.connection_id == Some(conn))
    }

    #[must_use]
    pub(crate) fn active(&self) -> Option<u32> {
        self.active_target().map(|t| t.controller_id)
    }

    pub(crate) fn clear(&mut self) {
        if self.active.take().is_some() {
            self.focus_changed = true;
        }
        self.programmatic_dirty = false;
        self.previous_replaced_id = None;
    }

    #[must_use]
    pub(crate) fn to_ime_state(&self, store: &TextInputAdapterStore) -> Option<ImeState> {
        to_ime_state(store, self.active()?)
    }

    pub(crate) fn apply_host_ime_state(
        &self,
        store: &mut TextInputAdapterStore,
        state: ImeState,
    ) -> Result<Option<(TextEditEffects, ImeState)>> {
        let Some(target) = self.active_target() else {
            return Ok(None);
        };
        if target.sending {
            return Ok(to_ime_state(store, target.controller_id).map(|normalized| {
                let sync_to_ime = normalized != state;
                (
                    TextEditEffects {
                        sync_to_ime,
                        ..TextEditEffects::default()
                    },
                    normalized,
                )
            }));
        }
        apply_host_ime_state(store, target.controller_id, state)
    }

    pub(crate) fn apply_host_edit_command(
        &self,
        store: &mut TextInputAdapterStore,
        action: TextEditAction,
    ) -> Result<Option<(TextEditEffects, ImeState)>> {
        let Some(target) = self.active_target() else {
            return Ok(None);
        };
        if target.sending && !is_read_only_safe_action(&action) {
            return Ok(to_ime_state(store, target.controller_id)
                .map(|normalized| (TextEditEffects::default(), normalized)));
        }
        apply_host_edit_command(store, target.controller_id, action)
    }

    pub(crate) fn cancel_composing(&self, store: &mut TextInputAdapterStore) -> Option<ImeState> {
        cancel_composing(store, self.active()?)
    }
}

/// Installs the global `__lim_text_input` namespace backed by `store` and augments it with
/// host focus/blur/detach/programmatic-sync hooks backed by `bridge`.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<TextInputAdapterStore>>,
    bridge: Rc<RefCell<ActiveTextFieldBridge>>,
) -> rquickjs::Result<()> {
    lim_text_input_rquickjs::install(ctx, Rc::clone(&store))?;
    let ns: Object<'js> = ctx.globals().get("__lim_text_input")?;

    // Wrap destroy(id) so destroying a controller always detaches any active host focus.
    {
        let st = Rc::clone(&store);
        let br = Rc::clone(&bridge);
        ns.set(
            "destroy",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    if let Ok(mut b) = br.try_borrow_mut() {
                        b.detach(Some(id));
                    }
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextInputAdapterStore"))?;
                    Ok(guard.destroy(id))
                },
            )?,
        )?;
    }

    // focus(id, node, options) -> void
    {
        let eng = engine;
        let st = Rc::clone(&store);
        let br = Rc::clone(&bridge);
        ns.set(
            "focus",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      node_val: Value<'js>,
                      opts_obj: Object<'js>|
                      -> rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let node_id = eng
                        .extract_node_id(&node_val)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    let (ctrl_exists, ctrl_multiline) = {
                        let guard = st.try_borrow().map_err(|_| {
                            throw_js(&ctx, "ReentrantBorrow: TextInputAdapterStore")
                        })?;
                        match guard.get(id) {
                            Some(ctrl) => (true, ctrl.config().multiline),
                            None => (false, false),
                        }
                    };
                    if !ctrl_exists {
                        return Ok(());
                    }
                    let font_size = required_font_size(&ctx, &opts_obj)?;
                    let ink_argb = required_argb(&ctx, &opts_obj, "inkArgb")?;
                    let muted_argb = required_argb(&ctx, &opts_obj, "mutedArgb")?;
                    let flag = |key: &str, default: bool| -> rquickjs::Result<bool> {
                        Ok(opts_obj.get::<_, Value>(key)?.as_bool().unwrap_or(default))
                    };
                    let multiline = flag("multiline", ctrl_multiline)?;
                    let search = flag("search", false)?;
                    let suppress_soft_keyboard = flag("suppressSoftKeyboard", false)?;
                    let rich_emotes = flag("richEmotes", false)?;
                    let sending = flag("sending", false)?;
                    let placeholder = parse_string_default(&opts_obj, "placeholder");
                    let mut guard = br
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ActiveTextFieldBridge"))?;
                    let caret = opts_obj
                        .get::<_, Value>("caretSlot")
                        .ok()
                        .filter(|v| !v.is_undefined())
                        .map(|v| {
                            eng.extract_slot_vec4(&v)
                                .map_err(|e| throw_js(&ctx, e.to_string()))
                        })
                        .transpose()?;
                    guard.focus(
                        id,
                        node_id,
                        multiline,
                        search,
                        suppress_soft_keyboard,
                        rich_emotes,
                        sending,
                        placeholder,
                        font_size,
                        ink_argb,
                        muted_argb,
                    );
                    if let Some(target) = guard.active.as_mut() {
                        target.caret = caret;
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // blur(id) -> void
    {
        let br = Rc::clone(&bridge);
        ns.set(
            "blur",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = br.try_borrow_mut().map_err(|_| {
                        throw_js(&ctx, "ReentrantBorrow: ActiveTextFieldBridge")
                    })?;
                    guard.blur(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // detach(id?) -> void
    {
        let br = Rc::clone(&bridge);
        ns.set(
            "detach",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: rquickjs::function::Opt<Value<'js>>|
                      -> rquickjs::Result<()> {
                    let target_id = match id_val.0 {
                        None => None,
                        Some(v) if v.is_null() || v.is_undefined() => None,
                        Some(v) => Some(parse_u32(&v, "id").map_err(|m| throw_js(&ctx, m))?),
                    };
                    let mut guard = br.try_borrow_mut().map_err(|_| {
                        throw_js(&ctx, "ReentrantBorrow: ActiveTextFieldBridge")
                    })?;
                    guard.detach(target_id);
                    Ok(())
                },
            )?,
        )?;
    }

    // notifyProgrammaticSync(id) -> void
    {
        let br = bridge;
        ns.set(
            "notifyProgrammaticSync",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = br.try_borrow_mut().map_err(|_| {
                        throw_js(&ctx, "ReentrantBorrow: ActiveTextFieldBridge")
                    })?;
                    guard.notify_programmatic_sync(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // usesNativeEditor() -> boolean
    ns.set(
        "usesNativeEditor",
        Function::new(ctx.clone(), || -> rquickjs::Result<bool> {
            Ok(cfg!(target_os = "android"))
        })?,
    )?;

    Ok(())
}

/// Converts the authoritative [`TextEditingValue`] for controller `id` into a UTF-16
/// [`ImeState`] snapshot preserving selection direction, affinity, and composing range.
#[must_use]
pub(crate) fn to_ime_state(store: &TextInputAdapterStore, id: u32) -> Option<ImeState> {
    store.value(id).map(value_to_ime_state)
}

/// Applies an authoritative host [`ImeState`] update to controller `id` via
/// `TextEditingController::apply_ime_value`, returning the resulting effects (with
/// `sync_to_ime == false` unless config sanitization altered the input, preventing echo
/// loops) and the normalized [`ImeState`].
pub(crate) fn apply_host_ime_state(
    store: &mut TextInputAdapterStore,
    id: u32,
    state: ImeState,
) -> Result<Option<(TextEditEffects, ImeState)>> {
    let Some(ctrl) = store.get_mut(id) else {
        return Ok(None);
    };
    if ctrl.config().read_only {
        return Err(TextInputError::ReadOnly.into());
    }
    let selection = match state.selection {
        Some(sel) => {
            TextSelection::with_affinity(sel.base, sel.extent, from_input_affinity(sel.affinity))
        }
        None => TextSelection::collapsed(utf16_len(&state.text)),
    };
    let composing = match state.composing {
        Some(r) if r.is_collapsed() => {
            utf16_to_utf8(&state.text, r.start)?;
            None
        }
        Some(r) => Some(TextRange::new(r.start, r.end)),
        None => None,
    };
    let effects = ctrl.apply_ime_value(TextEditingValue {
        text: state.text,
        selection,
        composing,
    })?;
    let normalized = value_to_ime_state(ctrl.value());
    Ok(Some((effects, normalized)))
}

/// Applies a host-originated [`TextEditAction`] to controller `id` and returns the
/// resulting effects alongside the normalized [`ImeState`].
pub(crate) fn apply_host_edit_command(
    store: &mut TextInputAdapterStore,
    id: u32,
    action: TextEditAction,
) -> Result<Option<(TextEditEffects, ImeState)>> {
    let Some(ctrl) = store.get_mut(id) else {
        return Ok(None);
    };
    let effects = ctrl.apply_action(action)?;
    let normalized = value_to_ime_state(ctrl.value());
    Ok(Some((effects, normalized)))
}

/// Removes any uncommitted IME composing range on UTF-16 scalar boundaries and collapses
/// the caret back to the composing start offset (e.g. on blur or window occlusion).
///
/// Returns `Some(normalized_state)` when an active composing range was stripped, or `None`
/// if the controller does not exist, is read-only, or had no composing range.
pub(crate) fn cancel_composing(store: &mut TextInputAdapterStore, id: u32) -> Option<ImeState> {
    let ctrl = store.get_mut(id)?;
    if ctrl.config().read_only {
        return None;
    }
    let comp = ctrl.value().composing?;
    let byte_range = utf16_range_to_utf8(&ctrl.value().text, comp).ok()?;
    let mut clean = ctrl.value().text.clone();
    clean.replace_range(byte_range, "");
    let next = TextEditingValue {
        text: clean,
        selection: TextSelection::collapsed(comp.start),
        composing: None,
    };
    ctrl.set_value(next).ok()?;
    Some(value_to_ime_state(ctrl.value()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_rquickjs::{EnginePhase, LimJsRuntime};
    use lim_text_input::TextDocumentConfig;
    use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk, taffy};

    fn setup_runtime() -> Result<(
        LimJsRuntime,
        EngineHandle,
        NodeId,
        Rc<RefCell<TextInputAdapterStore>>,
        Rc<RefCell<ActiveTextFieldBridge>>,
    )> {
        let mut eng = UiEngine::new();
        let root = eng.create_viewport(
            ViewportId(0),
            sk::Size::new(800.0, 600.0),
            1.0,
            taffy::Style::default(),
        )?;
        let handle = EngineHandle::new(eng);
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(TextInputAdapterStore::new()));
        let bridge = Rc::new(RefCell::new(ActiveTextFieldBridge::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| {
                install(&ctx, handle.clone(), Rc::clone(&store), Rc::clone(&bridge))?;
                let wrapped = handle.wrap_node_id(&ctx, root)?;
                ctx.globals().set("__testNode", wrapped)
            })
            .map_err(|e| anyhow::anyhow!("install text_input failed: {e}"))?;
        }
        Ok((vm, handle, root, store, bridge))
    }

    #[test]
    fn installs_lim_text_input_global_and_round_trips_js_and_host_state() -> Result<()> {
        let (vm, _handle, root, store, bridge) = setup_runtime()?;

        let id: u32 = vm.eval(
            r#"(() => {
                const id = __lim_text_input.create({ multiline: false, maxUtf16Len: 16 });
                __lim_text_input.setValue(id, '你好🌱', 4, 1, 'upstream', 1, 4);
                __lim_text_input.focus(id, __testNode, {
                    multiline: false,
                    search: true,
                    richEmotes: true,
                    sending: true,
                    placeholder: '搜索',
                    fontSize: 15,
                    inkArgb: -1,
                    mutedArgb: -2,
                });
                return id;
            })()"#,
        )?;
        assert_eq!(store.borrow().len(), 1);
        {
            let br = bridge.borrow();
            let target = br.active_target().expect("active target");
            assert_eq!(target.controller_id, id);
            assert_eq!(target.node_id, root);
            assert!(target.search);
            assert!(target.rich_emotes);
            assert!(target.sending);
            assert_eq!(target.placeholder, "搜索");
        }
        // Metadata update (sending: true -> false) updates target in-place without dropping connection_id.
        assert!(bridge.borrow_mut().set_connection_id(id, 0, Some(ImeConnectionId(3))));
        let _ = bridge.borrow_mut().take_focus_changed();
        vm.eval::<()>(&format!(
            "__lim_text_input.focus({id}, __testNode, {{ multiline: false, search: true, richEmotes: true, sending: false, placeholder: '搜索', fontSize: 15, inkArgb: -1, mutedArgb: -2 }});"
        ))?;
        {
            let mut br = bridge.borrow_mut();
            assert!(br.take_focus_changed());
            let target = br.active_target().expect("active target");
            assert_eq!(target.connection_id, Some(ImeConnectionId(3)));
            assert!(target.rich_emotes);
            assert!(!target.sending);
        }

        let ime = to_ime_state(&store.borrow(), id).expect("controller exists");
        assert_eq!(ime.text, "你好🌱");
        assert_eq!(
            ime.selection,
            Some(ImeSelection::with_affinity(
                4,
                1,
                lim_input::TextAffinity::Upstream
            ))
        );
        assert_eq!(ime.composing, Some(Utf16Range::new(1, 4)));

        // Generation change automatically detaches the old field.
        assert_eq!(bridge.borrow_mut().set_page_generation(2), Some(id));
        assert!(bridge.borrow().active_target().is_none());

        for options in [
            "{}",
            "{ fontSize: 0, inkArgb: -1, mutedArgb: -2 }",
            "{ fontSize: Infinity, inkArgb: -1, mutedArgb: -2 }",
            "{ fontSize: 15, mutedArgb: -2 }",
            "{ fontSize: 15, inkArgb: -1 }",
            "{ fontSize: 15, inkArgb: 1.5, mutedArgb: -2 }",
            "{ fontSize: 15, inkArgb: -1, mutedArgb: 2147483648 }",
        ] {
            let rejected: bool = vm.eval(&format!(
                "(() => {{ try {{ __lim_text_input.focus({id}, __testNode, {options}); return false; }} catch (e) {{ return String(e).includes('TypeMismatch'); }} }})()"
            ))?;
            assert!(rejected, "expected invalid style to be rejected: {options}");
            assert!(bridge.borrow().active().is_none());
        }

        // Refocus on generation 2, verify usesNativeEditor() and detach(null) blur notification, then destroy.
        let native_editor: bool = vm.eval("__lim_text_input.usesNativeEditor()")?;
        assert_eq!(native_editor, cfg!(target_os = "android"));

        vm.eval::<()>(&format!(
            "__lim_text_input.focus({id}, __testNode, {{ multiline: false, search: false, fontSize: 16.5, inkArgb: -3, mutedArgb: -4 }});"
        ))?;
        assert_eq!(bridge.borrow().active(), Some(id));
        {
            let guard = bridge.borrow();
            let target = guard.active_target().expect("refocused target");
            assert_eq!(target.font_size, 16.5);
            assert_eq!((target.ink_argb, target.muted_argb), (-3, -4));
        }
        vm.eval::<()>("__lim_text_input.detach(null)")?;
        assert!(bridge.borrow().active().is_none());
        assert_eq!(bridge.borrow_mut().take_replaced_controller(), Some(id));

        vm.eval::<()>(&format!(
            "__lim_text_input.focus({id}, __testNode, {{ multiline: false, search: false, fontSize: 16.5, inkArgb: -3, mutedArgb: -4 }});"
        ))?;
        assert_eq!(bridge.borrow().active(), Some(id));
        let destroyed: bool = vm.eval(&format!("__lim_text_input.destroy({id})"))?;
        assert!(destroyed);
        assert!(store.borrow().is_empty());
        assert!(bridge.borrow().active().is_none());
        assert!(to_ime_state(&store.borrow(), id).is_none());
        Ok(())
    }

    #[test]
    fn host_ime_sync_prevents_echo_loops_and_sanitizes_single_line_and_max_len() -> Result<()> {
        let mut eng = UiEngine::new();
        let node = eng.create_viewport(
            ViewportId(0),
            sk::Size::new(400.0, 200.0),
            1.0,
            taffy::Style::default(),
        )?;
        let mut store = TextInputAdapterStore::new();
        let id = store.create(TextDocumentConfig {
            multiline: false,
            read_only: false,
            obscure: false,
            max_utf16_len: Some(6),
            max_undo_steps: 16,
        })?;
        let mut bridge = ActiveTextFieldBridge::new();
        assert_eq!(bridge.active(), None);
        assert!(bridge.to_ime_state(&store).is_none());

        bridge.focus(id, node, false, true, false, false, false, String::new(), 15.0, -1, -2);
        assert_eq!(bridge.active(), Some(id));
        assert!(bridge.set_connection_id(id, 0, Some(ImeConnectionId(7))));
        assert!(bridge.matches_connection(ImeConnectionId(7)).is_some());
        assert!(bridge.matches_connection(ImeConnectionId(9)).is_none());

        // 1. Clean IME composing update must NOT set `sync_to_ime` (zero echo loop).
        let (fx, state) = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "你好🌱ni".to_owned(),
                    selection: Some(ImeSelection::collapsed(6)),
                    composing: Some(Utf16Range::new(4, 6)),
                },
            )?
            .expect("active controller");
        assert!(fx.text_changed);
        assert!(fx.composing_changed);
        assert!(!fx.sync_to_ime);
        assert_eq!(state.text, "你好🌱ni");
        assert_eq!(state.composing, Some(Utf16Range::new(4, 6)));

        // 2. Surrogate-splitting UTF-16 offset (3 lands inside '🌱' at 2..4) must be rejected.
        let err = bridge.apply_host_ime_state(
            &mut store,
            ImeState {
                text: "你好🌱".to_owned(),
                selection: Some(ImeSelection::collapsed(3)),
                composing: None,
            },
        );
        assert!(err.is_err());
        assert_eq!(bridge.to_ime_state(&store).unwrap().text, "你好🌱ni");

        // 3. Single-line newline sanitization remaps offsets and requests IME correction.
        let (fx, state) = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "你\n好🌱".to_owned(),
                    selection: Some(ImeSelection::new(5, 2)),
                    composing: None,
                },
            )?
            .expect("active controller");
        assert!(fx.sync_to_ime);
        assert_eq!(state.text, "你好🌱");
        assert_eq!(state.selection, Some(ImeSelection::new(4, 1)));
        assert_eq!(state.composing, None);

        // 4. Truncation at `max_utf16_len = 6` must never split a 2-unit emoji surrogate pair.
        let (fx, state) = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "abcde🌱".to_owned(),
                    selection: Some(ImeSelection::collapsed(7)),
                    composing: None,
                },
            )?
            .expect("active controller");
        assert!(fx.sync_to_ime);
        assert_eq!(state.text, "abcde");
        assert_eq!(state.selection, Some(ImeSelection::collapsed(5)));

        bridge.clear();
        assert_eq!(bridge.active(), None);
        assert!(
            bridge
                .apply_host_ime_state(&mut store, ImeState::from_text_end("ignored"))?
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn host_edit_commands_and_cancel_composing_preserve_utf16_boundaries() -> Result<()> {
        let mut eng = UiEngine::new();
        let node = eng.create_viewport(
            ViewportId(0),
            sk::Size::new(400.0, 200.0),
            1.0,
            taffy::Style::default(),
        )?;
        let mut store = TextInputAdapterStore::new();
        let id = store.create(TextDocumentConfig::default())?;
        let mut bridge = ActiveTextFieldBridge::new();
        bridge.focus(id, node, false, false, false, false, false, String::new(), 14.0, -1, -2);

        let (fx, state) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::InsertText("你好🌱".to_owned()))?
            .expect("active controller");
        assert!(fx.text_changed);
        assert!(fx.sync_to_ime);
        assert_eq!(state.text, "你好🌱");
        assert_eq!(state.selection, Some(ImeSelection::collapsed(4)));

        // Active IME composition after an emoji surrogate pair.
        let _ = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "你好🌱ni".to_owned(),
                    selection: Some(ImeSelection::collapsed(6)),
                    composing: Some(Utf16Range::new(4, 6)),
                },
            )?
            .expect("active controller");

        let cancelled = bridge
            .cancel_composing(&mut store)
            .expect("composing should be stripped");
        assert_eq!(cancelled.text, "你好🌱");
        assert_eq!(cancelled.selection, Some(ImeSelection::collapsed(4)));
        assert_eq!(cancelled.composing, None);
        // Second cancel when no composing is active returns None.
        assert!(bridge.cancel_composing(&mut store).is_none());

        // SelectAll + Copy + Undo / Redo round-trip.
        let (_, sel_all) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::SelectAll)?
            .expect("active controller");
        assert_eq!(sel_all.selection, Some(ImeSelection::new(0, 4)));

        let (copy_fx, _) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Copy)?
            .expect("active controller");
        assert_eq!(copy_fx.clipboard_write.as_deref(), Some("你好🌱"));

        let (cut_fx, after_cut) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Cut)?
            .expect("active controller");
        assert_eq!(cut_fx.clipboard_write.as_deref(), Some("你好🌱"));
        assert_eq!(after_cut.text, "");

        let (_, after_undo) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Undo)?
            .expect("active controller");
        assert_eq!(after_undo.text, "你好🌱");

        let (_, after_redo) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Redo)?
            .expect("active controller");
        assert_eq!(after_redo.text, "");

        // Read-only controller rejects mutating host IME and edit commands while permitting Copy.
        let ro_id = store.create(TextDocumentConfig {
            read_only: true,
            ..TextDocumentConfig::default()
        })?;
        store.get_mut(ro_id).unwrap().set_text("readonly");
        assert!(apply_host_ime_state(&mut store, ro_id, ImeState::from_text_end("edit")).is_err());
        assert!(
            apply_host_edit_command(&mut store, ro_id, TextEditAction::DeleteBackward).is_err()
        );
        let _ = apply_host_edit_command(&mut store, ro_id, TextEditAction::SelectAll)?;
        let (ro_copy, _) = apply_host_edit_command(&mut store, ro_id, TextEditAction::Copy)?
            .expect("read-only controller");
        assert_eq!(ro_copy.clipboard_write.as_deref(), Some("readonly"));
        assert!(cancel_composing(&mut store, ro_id).is_none());

        // Unknown controller IDs cleanly return None.
        assert!(apply_host_ime_state(&mut store, 9999, ImeState::empty())?.is_none());
        assert!(apply_host_edit_command(&mut store, 9999, TextEditAction::SelectAll)?.is_none());
        assert!(cancel_composing(&mut store, 9999).is_none());
        Ok(())
    }

    #[test]
    fn c2_17_sending_preserves_active_target_with_rich_emotes_and_blocks_host_mutations()
    -> Result<()> {
        let mut eng = UiEngine::new();
        let node = eng.create_viewport(
            ViewportId(0),
            sk::Size::new(400.0, 200.0),
            1.0,
            taffy::Style::default(),
        )?;
        let mut store = TextInputAdapterStore::new();
        let id = store.create(TextDocumentConfig {
            multiline: true,
            ..TextDocumentConfig::default()
        })?;
        store.get_mut(id).unwrap().set_text("赞 [doge]");

        let mut bridge = ActiveTextFieldBridge::new();
        bridge.focus(
            id,
            node,
            true,
            false,
            false,
            true,
            false,
            "写评论".to_owned(),
            15.0,
            -1,
            -2,
        );
        assert!(bridge.set_connection_id(id, 0, Some(ImeConnectionId(11))));
        let _ = bridge.take_focus_changed();

        // Transition to sending=true in-place: target stays active, connection_id preserved, rich_emotes stays true.
        bridge.focus(
            id,
            node,
            true,
            false,
            false,
            true,
            true,
            "写评论".to_owned(),
            15.0,
            -1,
            -2,
        );
        assert!(bridge.take_focus_changed());
        let target = bridge.active_target().expect("sending keeps target mounted");
        assert!(target.sending);
        assert!(target.rich_emotes);
        assert_eq!(target.connection_id, Some(ImeConnectionId(11)));

        // Host IME mutation while sending is rejected without changing draft text, requesting IME resync.
        let (ime_fx, ime_state) = bridge
            .apply_host_ime_state(&mut store, ImeState::from_text_end("篡改内容"))?
            .expect("active target");
        assert!(!ime_fx.text_changed);
        assert!(ime_fx.sync_to_ime);
        assert_eq!(ime_state.text, "赞 [doge]");

        // Mutating host edit commands (InsertText, Paste, DeleteBackward, Cut) are blocked; SelectAll + Copy still work.
        for action in [
            TextEditAction::InsertText("x".to_owned()),
            TextEditAction::Paste("y".to_owned()),
            TextEditAction::DeleteBackward,
            TextEditAction::Cut,
        ] {
            let (fx, st) = bridge
                .apply_host_edit_command(&mut store, action)?
                .expect("active target");
            assert!(!fx.has_any());
            assert_eq!(st.text, "赞 [doge]");
        }
        let _ = bridge.apply_host_edit_command(&mut store, TextEditAction::SelectAll)?;
        let (copy_fx, _) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Copy)?
            .expect("active target");
        assert_eq!(copy_fx.clipboard_write.as_deref(), Some("赞 [doge]"));

        // Clearing sending=false restores editing cleanly.
        bridge.focus(
            id,
            node,
            true,
            false,
            false,
            true,
            false,
            "写评论".to_owned(),
            15.0,
            -1,
            -2,
        );
        let _ = bridge.apply_host_edit_command(
            &mut store,
            TextEditAction::CollapseSelection { to_end: true },
        )?;
        let (fx, st) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::InsertText("!".to_owned()))?
            .expect("active target");
        assert!(fx.text_changed);
        assert_eq!(st.text, "赞 [doge]!");
        Ok(())
    }
}
