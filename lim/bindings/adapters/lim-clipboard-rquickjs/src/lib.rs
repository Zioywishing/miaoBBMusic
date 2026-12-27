//! Independent QuickJS adapter for `lim-clipboard` (`readClipboard` / `writeClipboard`).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-clipboard`.
//! - Reports honest boolean outcomes from [`ClipboardBackend::write_text`] (only treating a
//!   queued write as accepted when an explicit Web shell pickup buffer is supplied on Emscripten).

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_clipboard::ClipboardBackend;
use lim_rquickjs::rquickjs::{Ctx, Function, Object, Value};

/// Installs `readClipboard` and `writeClipboard` onto `globalThis.__lim_host_io` (creating the
/// object if absent).
pub fn install<'js>(
    ctx: &Ctx<'js>,
    clipboard: Rc<RefCell<Box<dyn ClipboardBackend>>>,
    pending_web_write: Option<Rc<RefCell<Option<String>>>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let globals = ctx.globals();
    let target = match globals.get::<_, Object<'js>>("__lim_host_io") {
        Ok(obj) => obj,
        Err(_) => {
            let obj = Object::new(ctx.clone())?;
            globals.set("__lim_host_io", obj.clone())?;
            obj
        }
    };
    install_into(ctx, &target, clipboard, pending_web_write)
}

/// Installs `readClipboard() -> string | null` and `writeClipboard(text: string) -> boolean`
/// directly onto `target`.
pub fn install_into<'js>(
    ctx: &Ctx<'js>,
    target: &Object<'js>,
    clipboard: Rc<RefCell<Box<dyn ClipboardBackend>>>,
    pending_web_write: Option<Rc<RefCell<Option<String>>>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    {
        let cb = Rc::clone(&clipboard);
        target.set(
            "readClipboard",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    match cb.borrow().read_text() {
                        Ok(Some(text)) => {
                            let js_str = lim_rquickjs::rquickjs::String::from_str(ctx, &text)?;
                            Ok(js_str.into_value())
                        }
                        _ => Ok(Value::new_null(ctx)),
                    }
                },
            )?,
        )?;
    }

    {
        let cb = clipboard;
        target.set(
            "writeClipboard",
            Function::new(ctx.clone(), move |text: String| -> bool {
                if let Some(pending) = &pending_web_write {
                    *pending.borrow_mut() = Some(text.clone());
                }
                let res = cb.borrow_mut().write_text(&text);
                res.is_ok() || (cfg!(target_os = "emscripten") && pending_web_write.is_some())
            })?,
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_clipboard::{ClipboardError, MemoryClipboard};
    use lim_rquickjs::lim_ui_core::UiEngine;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};

    use super::*;

    struct FailingClipboard;
    impl ClipboardBackend for FailingClipboard {
        fn read_text(&self) -> Result<Option<String>, ClipboardError> {
            Err(ClipboardError::Unavailable("denied".into()))
        }
        fn write_text(&mut self, _text: &str) -> Result<(), ClipboardError> {
            Err(ClipboardError::PermissionDenied)
        }
    }

    #[test]
    fn clipboard_rquickjs_honest_read_write_and_failure() {
        let handle = EngineHandle::new(UiEngine::new());
        let js = LimJsRuntime::new(handle.clone()).expect("js");
        let clip: Rc<RefCell<Box<dyn ClipboardBackend>>> =
            Rc::new(RefCell::new(Box::new(MemoryClipboard::with_text("alpha"))));
        let pending = Rc::new(RefCell::new(None));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| install(&ctx, Rc::clone(&clip), Some(Rc::clone(&pending))))
                .expect("install");
        }

        let res: String = js
            .eval(
                r#"(() => {
                    const before = __lim_host_io.readClipboard();
                    const ok = __lim_host_io.writeClipboard('beta');
                    return `${before}|${ok}|${__lim_host_io.readClipboard()}`;
                })()"#,
            )
            .expect("eval");
        assert_eq!(res, "alpha|true|beta");
        assert_eq!(pending.borrow().as_deref(), Some("beta"));

        // Failing backend returns honest `false` (never fakes success on native).
        *clip.borrow_mut() = Box::new(FailingClipboard);
        let ok: bool = js.eval("__lim_host_io.writeClipboard('gamma')").expect("eval");
        assert!(!ok);
        let is_null: bool = js
            .eval("__lim_host_io.readClipboard() === null")
            .expect("read");
        assert!(is_null);
    }
}
