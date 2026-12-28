//! Independent QuickJS adapter for `lim-haptics` (`hapticImpact`).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-haptics`.
//! - Returns an honest `boolean` indicating whether the backend performed the haptic cue (`false`
//!   when unsupported or unavailable on the active platform/device).

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_haptics::{HapticFeedback, HapticsBackend};
use lim_rquickjs::rquickjs::function::Opt;
use lim_rquickjs::rquickjs::{Ctx, Function, Object};

/// Installs `hapticImpact(style?: string) -> boolean` onto `globalThis.__lim_host_io` (creating
/// the object if absent).
pub fn install<'js, B: HapticsBackend + 'static>(
    ctx: &Ctx<'js>,
    haptics: Rc<RefCell<B>>,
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
    install_into(ctx, &target, haptics)
}

/// Installs `hapticImpact(style?: string) -> boolean` directly onto `target`.
pub fn install_into<'js, B: HapticsBackend + 'static>(
    ctx: &Ctx<'js>,
    target: &Object<'js>,
    haptics: Rc<RefCell<B>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    target.set(
        "hapticImpact",
        Function::new(ctx.clone(), move |style: Opt<String>| -> bool {
            let feedback = match style.0.as_deref() {
                Some("light" | "lightImpact") => HapticFeedback::LightImpact,
                Some("medium" | "mediumImpact") => HapticFeedback::MediumImpact,
                Some("heavy" | "heavyImpact") => HapticFeedback::HeavyImpact,
                _ => HapticFeedback::Selection,
            };
            haptics.borrow_mut().perform(feedback).is_ok()
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_haptics::MemoryHaptics;
    use lim_rquickjs::lim_ui_core::UiEngine;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};

    use super::*;

    #[test]
    fn haptics_rquickjs_honest_perform_and_unsupported_result() {
        let handle = EngineHandle::new(UiEngine::new());
        let js = LimJsRuntime::new(handle.clone()).expect("js");
        let haptics = Rc::new(RefCell::new(MemoryHaptics::new()));
        haptics
            .borrow_mut()
            .set_unsupported(HapticFeedback::HeavyImpact);

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| install(&ctx, Rc::clone(&haptics)))
                .expect("install");
        }

        let results: String = js
            .eval(
                r#"JSON.stringify([
                    __lim_host_io.hapticImpact('selection'),
                    __lim_host_io.hapticImpact('light'),
                    __lim_host_io.hapticImpact('heavy'),
                ])"#,
            )
            .expect("eval");
        assert_eq!(results, "[true,true,false]");
        assert_eq!(
            haptics.borrow().recorded(),
            &[HapticFeedback::Selection, HapticFeedback::LightImpact]
        );
    }
}
