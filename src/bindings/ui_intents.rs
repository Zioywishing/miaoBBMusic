//! Closed-enum UI intent queue bridging TS Signals event handlers back to
//! `crate::model::Action` without exposing any generic host dispatch method.

#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc};

use lim_rquickjs::rquickjs::{self, Ctx, Exception, Function, Object, Value as JsValue};
use serde_json::{Map, Number, Value as JsonValue};

use crate::model::{Action, Route};

const MAX_PENDING_INTENTS: usize = 64;
const MAX_PARAMS_FIELDS: usize = 16;
const MAX_PARAM_KEY_LEN: usize = 32;
const MAX_PARAM_STRING_BYTES: usize = 1024;

/// Bounded owner-thread queue of validated UI navigation and whitelisted
/// command intents emitted by TS Signals widgets.
#[derive(Default)]
pub(crate) struct UiIntentStore {
    pending: Vec<Action>,
}

impl UiIntentStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Drains all queued validated actions in FIFO order.
    pub(crate) fn take_all(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.pending)
    }

    /// Drops all pending intents (e.g. during teardown or unmount).
    pub(crate) fn clear(&mut self) {
        self.pending.clear();
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.pending.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    fn push(&mut self, action: Action) -> Result<(), String> {
        if self.pending.len() >= MAX_PENDING_INTENTS {
            return Err(format!(
                "QueueFull: pending UI intents exceeded limit ({MAX_PENDING_INTENTS})"
            ));
        }
        self.pending.push(action);
        Ok(())
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn allowed_command(command: &str) -> Option<&'static str> {
    match command {
        "history.articleNotice" => Some("history.articleNotice"),
        "ui.dismiss" => Some("ui.dismiss"),
        "ui.dismissSessionExpired" => Some("ui.dismissSessionExpired"),
        "ui.update.start" => Some("ui.update.start"),
        "ui.update.cancel" => Some("ui.update.cancel"),
        "ui.update.browser" => Some("ui.update.browser"),
        "player.toggle" => Some("player.toggle"),
        "player.next" => Some("player.next"),
        "player.prev" => Some("player.prev"),
        "player.sleep" => Some("player.sleep"),
        "player.queue" => Some("player.queue"),
        "player.close" => Some("player.close"),
        _ => None,
    }
}

fn validate_param_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > MAX_PARAM_KEY_LEN {
        return Err(format!(
            "InvalidParams: param key length must be 1..={MAX_PARAM_KEY_LEN}"
        ));
    }
    let bytes = key.as_bytes();
    if !bytes[0].is_ascii_alphabetic()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(format!("InvalidParams: invalid param key '{key}'"));
    }
    let lower = key.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "path"
            | "url"
            | "uri"
            | "token"
            | "cookie"
            | "cookies"
            | "header"
            | "headers"
            | "authorization"
            | "secret"
            | "password"
            | "method"
            | "prototype"
            | "constructor"
    ) || lower.contains("path")
        || lower.contains("url")
        || lower.contains("token")
        || lower.contains("cookie")
        || lower.contains("header")
    {
        return Err(format!("InvalidParams: forbidden param key '{key}'"));
    }
    Ok(())
}

fn parse_param_scalar(val: &JsValue<'_>, key: &str) -> Result<JsonValue, String> {
    if val.is_null() {
        return Ok(JsonValue::Null);
    }
    if let Some(b) = val.as_bool() {
        return Ok(JsonValue::Bool(b));
    }
    if let Some(i) = val.as_int() {
        return Ok(JsonValue::Number(Number::from(i)));
    }
    if let Some(f) = val.as_float() {
        if !f.is_finite() {
            return Err(format!("InvalidParams: non-finite number for '{key}'"));
        }
        const MAX_SAFE_INT: f64 = 9_007_199_254_740_991.0;
        if f.fract() == 0.0 && (-MAX_SAFE_INT..=MAX_SAFE_INT).contains(&f) {
            if f >= 0.0 {
                return Ok(JsonValue::Number(Number::from(f as u64)));
            }
            return Ok(JsonValue::Number(Number::from(f as i64)));
        }
        let num = Number::from_f64(f)
            .ok_or_else(|| format!("InvalidParams: invalid number for '{key}'"))?;
        return Ok(JsonValue::Number(num));
    }
    if let Some(s) = val.as_string() {
        let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        if text.len() > MAX_PARAM_STRING_BYTES {
            return Err(format!(
                "InvalidParams: string param '{key}' exceeds {MAX_PARAM_STRING_BYTES} bytes"
            ));
        }
        return Ok(JsonValue::String(text));
    }
    Err(format!(
        "TypeMismatch: route param '{key}' must be a scalar (string | number | boolean | null), got {:?}",
        val.type_of()
    ))
}

fn parse_route_params(val: &JsValue<'_>) -> Result<JsonValue, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(JsonValue::Null);
    }
    if val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: intent.params must be a plain object, got {:?}",
            val.type_of()
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: intent.params must be a plain object, got {:?}",
            val.type_of()
        ));
    };

    let mut map = Map::new();
    for entry in obj.props::<String, JsValue<'_>>() {
        let (key, prop_val) = entry.map_err(|e| format!("JsError: {e}"))?;
        if prop_val.is_undefined() {
            continue;
        }
        validate_param_key(&key)?;
        if map.len() >= MAX_PARAMS_FIELDS {
            return Err(format!(
                "InvalidParams: too many route params (max {MAX_PARAMS_FIELDS})"
            ));
        }
        let scalar = parse_param_scalar(&prop_val, &key)?;
        map.insert(key, scalar);
    }
    Ok(JsonValue::Object(map))
}

fn parse_intent(val: &JsValue<'_>) -> Result<Action, String> {
    if val.is_null() || val.is_undefined() || val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: intent must be an object, got {:?}",
            val.type_of()
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: intent must be an object, got {:?}",
            val.type_of()
        ));
    };

    let kind_val: JsValue<'_> = obj.get("kind").map_err(|e| format!("JsError: {e}"))?;
    let Some(kind_js) = kind_val.as_string() else {
        return Err(format!(
            "TypeMismatch: intent.kind must be a string, got {:?}",
            kind_val.type_of()
        ));
    };
    let kind = kind_js.to_string().map_err(|e| format!("JsError: {e}"))?;
    if !matches!(kind.as_str(), "go" | "replace" | "back" | "run" | "menuSelect") {
        return Err(format!("InvalidIntent: unsupported intent kind '{kind}'"));
    }

    for entry in obj.props::<String, JsValue<'_>>() {
        let (key, prop_val) = entry.map_err(|e| format!("JsError: {e}"))?;
        if prop_val.is_undefined() {
            continue;
        }
        let allowed = match kind.as_str() {
            "go" | "replace" => matches!(key.as_str(), "kind" | "route" | "params"),
            "back" => key == "kind",
            "run" => matches!(key.as_str(), "kind" | "command"),
            "menuSelect" => matches!(key.as_str(), "kind" | "index"),
            _ => false,
        };
        if !allowed {
            return Err(format!(
                "InvalidIntent: unexpected property '{key}' for intent kind '{kind}'"
            ));
        }
    }

    match kind.as_str() {
        "go" | "replace" => {
            let route_val: JsValue<'_> = obj.get("route").map_err(|e| format!("JsError: {e}"))?;
            let Some(route_js) = route_val.as_string() else {
                return Err(format!(
                    "TypeMismatch: intent.route must be a string, got {:?}",
                    route_val.type_of()
                ));
            };
            let route_str = route_js.to_string().map_err(|e| format!("JsError: {e}"))?;
            let dest = crate::bindings::routes::route_name(&route_str)
                .map_err(|e| format!("InvalidRoute: {e}"))?;
            let params_val: JsValue<'_> = obj.get("params").map_err(|e| format!("JsError: {e}"))?;
            let params = parse_route_params(&params_val)?;
            let route = Route::new(dest, params);
            if kind == "go" {
                Ok(Action::Go(route))
            } else {
                Ok(Action::Replace(route))
            }
        }
        "back" => Ok(Action::Back),
        "run" => {
            let cmd_val: JsValue<'_> = obj.get("command").map_err(|e| format!("JsError: {e}"))?;
            let Some(cmd_js) = cmd_val.as_string() else {
                return Err(format!(
                    "TypeMismatch: intent.command must be a string, got {:?}",
                    cmd_val.type_of()
                ));
            };
            let cmd_str = cmd_js.to_string().map_err(|e| format!("JsError: {e}"))?;
            let Some(whitelisted) = allowed_command(&cmd_str) else {
                return Err(format!(
                    "InvalidCommand: command '{cmd_str}' is not whitelisted"
                ));
            };
            Ok(Action::Run(whitelisted, JsonValue::Null))
        }
        "menuSelect" => {
            let idx_val: JsValue<'_> = obj.get("index").map_err(|e| format!("JsError: {e}"))?;
            let index = if let Some(i) = idx_val.as_int() {
                if i < 0 {
                    return Err("InvalidParams: menuSelect index must be non-negative".into());
                }
                i as u64
            } else if let Some(f) = idx_val.as_float() {
                if !f.is_finite() || f.fract() != 0.0 || f < 0.0 || f > 65535.0 {
                    return Err("InvalidParams: menuSelect index must be a valid integer".into());
                }
                f as u64
            } else {
                return Err(format!(
                    "TypeMismatch: intent.index must be a non-negative integer, got {:?}",
                    idx_val.type_of()
                ));
            };
            Ok(Action::Run("ui.menu.select", JsonValue::Number(Number::from(index))))
        }
        _ => unreachable!(),
    }
}

/// Installs the strictly validated global `__lim_ui_intents = { emit }` bridge
/// into QuickJS.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<UiIntentStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    ns.set(
        "emit",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, intent_val: JsValue<'js>| -> rquickjs::Result<()> {
                let action = parse_intent(&intent_val).map_err(|m| throw_js(&ctx, m))?;
                let mut guard = store
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: UiIntentStore"))?;
                guard.push(action).map_err(|m| throw_js(&ctx, m))
            },
        )?,
    )?;

    ctx.globals().set("__lim_ui_intents", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};
    use lim_ui_core::UiEngine;
    use serde_json::json;

    fn setup_runtime() -> Result<(LimJsRuntime, Rc<RefCell<UiIntentStore>>)> {
        let handle = EngineHandle::new(UiEngine::new());
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(UiIntentStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install ui_intents failed: {e}"))?;
        }
        Ok((vm, store))
    }

    #[test]
    fn emits_valid_closed_enum_intents_and_drains_in_order() -> Result<()> {
        let (vm, store) = setup_runtime()?;

        let keys_json: String =
            vm.eval("JSON.stringify(Object.keys(globalThis.__lim_ui_intents))")?;
        assert_eq!(keys_json, r#"["emit"]"#);

        vm.eval::<()>(
            r#"
            __lim_ui_intents.emit({ kind: 'go', route: 'me' });
            __lim_ui_intents.emit({
                kind: 'go',
                route: 'space',
                params: { mid: 3546555555555555, tab: 'videos', standalone: true, extra: null },
            });
            __lim_ui_intents.emit({
                kind: 'replace',
                route: 'article',
                params: { dynamicId: '42' },
            });
            __lim_ui_intents.emit({ kind: 'back' });
            __lim_ui_intents.emit({ kind: 'run', command: 'history.articleNotice' });
            __lim_ui_intents.emit({ kind: 'run', command: 'ui.dismiss' });
            __lim_ui_intents.emit({ kind: 'run', command: 'player.toggle' });
            __lim_ui_intents.emit({ kind: 'menuSelect', index: 3 });
            "#,
        )?;

        assert_eq!(store.borrow().len(), 8);
        let actions = store.borrow_mut().take_all();
        assert_eq!(store.borrow().len(), 0);
        assert!(store.borrow().is_empty());

        assert_eq!(
            actions,
            vec![
                Action::Go(Route::new("me", JsonValue::Null)),
                Action::Go(Route::new(
                    "space",
                    json!({
                        "mid": 3546555555555555_u64,
                        "tab": "videos",
                        "standalone": true,
                        "extra": null,
                    })
                )),
                Action::Replace(Route::new("dynamic", json!({ "dynamicId": "42" }))),
                Action::Back,
                Action::Run("history.articleNotice", JsonValue::Null),
                Action::Run("ui.dismiss", JsonValue::Null),
                Action::Run("player.toggle", JsonValue::Null),
                Action::Run("ui.menu.select", json!(3)),
            ]
        );

        vm.eval::<()>("__lim_ui_intents.emit({ kind: 'back' });")?;
        assert_eq!(store.borrow().len(), 1);
        store.borrow_mut().clear();
        assert_eq!(store.borrow().len(), 0);
        Ok(())
    }

    #[test]
    fn rejects_unknown_routes_commands_kinds_and_unsafe_params() -> Result<()> {
        let (vm, store) = setup_runtime()?;

        let rejected_cases = [
            ("__lim_ui_intents.emit(null)", "TypeMismatch"),
            ("__lim_ui_intents.emit(undefined)", "TypeMismatch"),
            ("__lim_ui_intents.emit([])", "TypeMismatch"),
            ("__lim_ui_intents.emit('go')", "TypeMismatch"),
            (
                "__lim_ui_intents.emit({ kind: 'play', videoId: 'BV1' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'unknown_route' })",
                "InvalidRoute",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'replace', route: '../secret' })",
                "InvalidRoute",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'back', route: 'me' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', extra: 1 })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'run', command: 'settings.update' })",
                "InvalidCommand",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'run', command: 'ui.menu.select' })",
                "InvalidCommand",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: -1 })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: 1.5 })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: '0' })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: 0, extra: 1 })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'run', command: 'history.articleNotice', payload: {} })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: [] })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: 'raw' })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { nested: { a: 1 } } })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { list: [1, 2] } })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { fn: () => {} } })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { n: NaN } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { n: Infinity } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { path: '/etc/passwd' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { url: 'http://127.0.0.1:8080/media/x' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { token: 'abc' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { cookie: 'SESSDATA=1' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { headers: 'x' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { filePath: '/tmp/a' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { imageUrl: 'http://x' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { accessToken: 'xyz' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { constructor: 'x' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: Object.defineProperty({}, '__proto__', { value: 'x', enumerable: true }) })",
                "InvalidParams",
            ),
        ];

        for (script, expected_err) in rejected_cases {
            let err = vm
                .eval::<()>(script)
                .expect_err(&format!("expected rejection for: {script}"))
                .to_string();
            assert!(
                err.contains(expected_err),
                "unexpected error for {script}: {err} (expected {expected_err})"
            );
        }
        assert_eq!(store.borrow().len(), 0);

        // Exactly 16 scalar params succeed; 17 must fail.
        vm.eval::<()>(
            r#"(() => {
                const ok = {};
                for (let i = 0; i < 16; i++) ok['k' + i] = i;
                __lim_ui_intents.emit({ kind: 'go', route: 'search', params: ok });
            })()"#,
        )?;
        assert_eq!(store.borrow().len(), 1);

        let too_many_err = vm
            .eval::<()>(
                r#"(() => {
                    const tooMany = {};
                    for (let i = 0; i < 17; i++) tooMany['k' + i] = i;
                    __lim_ui_intents.emit({ kind: 'go', route: 'search', params: tooMany });
                })()"#,
            )
            .unwrap_err()
            .to_string();
        assert!(too_many_err.contains("InvalidParams"), "{too_many_err}");
        assert_eq!(store.borrow().len(), 1);
        Ok(())
    }

    #[test]
    fn rejects_overflow_beyond_pending_intent_limit() -> Result<()> {
        let (vm, store) = setup_runtime()?;
        let fill = format!(
            "for (let i = 0; i < {MAX_PENDING_INTENTS}; i++) __lim_ui_intents.emit({{ kind: 'back' }});"
        );
        vm.eval::<()>(&fill)?;
        assert_eq!(store.borrow().len(), MAX_PENDING_INTENTS);
        assert!(
            vm.eval::<()>("__lim_ui_intents.emit({ kind: 'back' })")
                .is_err()
        );
        assert_eq!(store.borrow().len(), MAX_PENDING_INTENTS);
        Ok(())
    }
}
