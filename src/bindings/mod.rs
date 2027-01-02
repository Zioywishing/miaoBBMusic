//! Application VM. Domain handlers only operate on owned data. They never
//! receive UiEngine, a NativeHost, or a method name supplied by a caller.
use anyhow::{Context, Result, anyhow};
use lim_rquickjs::{
    EnginePhase, LimJsRuntime,
    rquickjs::{self, CatchResultExt, Function, Object},
};
use serde::{Serialize, de::DeserializeOwned};
use std::rc::Rc;

// Count the actual VM entry and wire encoder sites, independent of view updates.
#[cfg(test)]
thread_local! {
 pub(crate) static RECORDINGS:std::cell::Cell<usize>=const {std::cell::Cell::new(0)};
 pub(crate) static JS_ENTRIES:std::cell::Cell<usize>=const {std::cell::Cell::new(0)};
 pub(crate) static ENCODINGS:std::cell::Cell<usize>=const {std::cell::Cell::new(0)};
}
pub(crate) mod deadline;
pub(crate) mod extension_panel_host;
pub(crate) mod gallery_surface;
pub(crate) mod media_image;
mod reply;
pub(crate) use reply::{Controller, Decision};
pub(crate) mod stage_surface;
mod tasks;
pub(crate) mod text_input;
pub(crate) mod ui_intents;
pub(crate) mod view;
pub(crate) mod routes {
    use anyhow::{Result, bail};
    include!(concat!(env!("OUT_DIR"), "/routes.rs"));
    include!(concat!(env!("OUT_DIR"), "/filters.rs"));
}
pub(crate) use tasks::{Port, Tasks, install};

/// A capability of the existing owner thread. Rc also prevents sending a VM
/// handle through the Tokio request queue.
#[derive(Clone)]
pub(crate) struct Program(Rc<LimJsRuntime>);

macro_rules! entry {
    ($($name:ident),* $(,)?) => {$(
        pub(crate) fn $name<T: DeserializeOwned>(&self, event: &impl Serialize) -> Result<T> {
            self.call(stringify!($name), event)
        }
    )*}
}

impl Program {
    pub(crate) fn for_owner(runtime: Rc<LimJsRuntime>) -> Self {
        Self(runtime)
    }

    entry!(
        player,
        overlays,
        session,
        platform,
        viewport,
        resource_change,
        composer,
        documents,
        login,
        preference_page,
        pagination,
        tracks,
        downloads,
        keyboard,
        command,
        library,
        plugins,
        social,
        queue,
        startup,
        discovery,
        feed,
        navigation,
        writes,
        updater,
        dispatch_batch,
        take_effects
    );

    fn call<T: DeserializeOwned>(&self, entry: &'static str, input: &impl Serialize) -> Result<T> {
        let _scope = lim_ui_core::profile::scope("App.controller");
        let data = {
            let _encode = lim_ui_core::profile::scope("App.encode");
            #[cfg(test)]
            ENCODINGS.set(ENCODINGS.get() + 1);
            serde_json::to_vec(input)?
        };
        let output = {
            let _phase = self.0.engine().enter_phase(EnginePhase::Script)?;
            #[cfg(test)]
            JS_ENTRIES.set(JS_ENTRIES.get() + 1);
            self.0.with_ctx(|ctx| {
                let invoke = || -> rquickjs::Result<String> {
                    let app: Object = ctx.globals().get("__app")?;
                    let handler: Function = app.get(entry)?;
                    let result: rquickjs::Value = handler.call((ctx.json_parse(data)?,))?;
                    ctx.json_stringify(result)?
                        .ok_or(rquickjs::Error::Unknown)?
                        .to_string()
                };
                // The JS exception may contain user text, paths or response data.
                invoke()
                    .catch(&ctx)
                    .map_err(|_| anyhow!("application event failed ({entry})"))
            })?
        };
        if self.0.is_job_pending() {
            let _jobs = lim_ui_core::profile::scope("App.jobs");
            self.0
                .drain_jobs()
                .map_err(|_| anyhow!("application jobs failed ({entry})"))?;
        }
        let _decode = lim_ui_core::profile::scope("App.decode");
        serde_json::from_str(&output).with_context(|| format!("application response ({entry})"))
    }
}
