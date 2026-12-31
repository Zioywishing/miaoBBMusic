//! The VM serializes user intents. Only this adapter can persist an application
//! preference patch. Raw login responses and user IDs never enter a JS number.
use super::*;
use crate::bindings::Program;
use serde::Deserialize;
use std::rc::Rc;
use tokio::runtime::Handle;

#[derive(Deserialize)]
struct Work {
    id: u64,
    patch: Value,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Origin {
    Tracks,
    Feed,
    Queue,
    Page { generation: u64, ticket: u64 },
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Projection {
    pub settings: Value,
    pub display: Option<crate::bindings::view::Presentation>,
    pub policy: Option<Policy>,
    pub changed: bool,
    pub refresh: bool,
    pub reload: bool,
    pub stale: bool,
    pub preview: bool,
    #[serde(rename = "rebindBanner")]
    pub rebind_banner: bool,
    pub patch: Option<Value>,
    pub origin: Option<Origin>,
    pub redirect: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Policy {
    pub mini: bool,
    pub restore: bool,
}

type Receipt = tokio::sync::oneshot::Sender<crate::model::Result<()>>;
pub(crate) struct Writer {
    // Request completion handles only. Ordering and the durable preference
    // value are owned by Settings, including writes from other surfaces.
    receipts: std::cell::RefCell<std::collections::HashMap<u64, Receipt>>,
    program: Program,
    runtime: Handle,
    host: Host,
    wake: WakeupHub,
    tx: Sender<(u64, crate::model::Result<Value>)>,
    rx: Receiver<(u64, crate::model::Result<Value>)>,
}
impl Writer {
    pub fn new(program: Program, runtime: Handle, host: Host, wake: WakeupHub) -> Rc<Self> {
        let (tx, rx) = mpsc::channel();
        Rc::new(Self {
            receipts: Default::default(),
            program,
            runtime,
            host,
            wake,
            tx,
            rx,
        })
    }
    pub(crate) fn category(
        &self,
        category: String,
    ) -> crate::model::Result<tokio::sync::oneshot::Receiver<crate::model::Result<()>>> {
        let id: u64 = self
            .program
            .session(&json!({"op":"category","category":category}))
            .map_err(|e| e.to_string())?;
        self.pump()?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut receipts = self.receipts.borrow_mut();
        receipts.retain(|_, tx| !tx.is_closed());
        receipts.insert(id, tx);
        Ok(rx)
    }
    pub fn pump(&self) -> crate::model::Result<()> {
        let work: Option<Work> = self
            .program
            .session(&json!({"op":"next"}))
            .map_err(|e| e.to_string())?;
        if let Some(Work { id, patch }) = work {
            let (host, wake, tx) = (self.host.clone(), self.wake.clone(), self.tx.clone());
            self.runtime.spawn(async move {
                let result = call(&host, "settings.update", patch).await;
                if tx.send((id, result)).is_ok() {
                    wake.wake();
                }
            });
        }
        Ok(())
    }
    pub fn poll(&self) -> Option<crate::model::Result<(Projection, Option<String>)>> {
        let (id, result) = self.rx.try_recv().ok()?;
        let reply = self
            .program
            .session::<Projection>(&json!({"op":"finish","id":id,"settings":result.as_ref().ok()}))
            .map_err(|e| e.to_string());
        if let Some(tx) = self.receipts.borrow_mut().remove(&id) {
            let committed = result.is_ok()
                && reply
                    .as_ref()
                    .is_ok_and(|plan| !plan.stale && matches!(plan.origin, Some(Origin::Feed)));
            let _ = tx.send(if committed {
                Ok(())
            } else {
                Err("无法保存首页分类，请重试".into())
            });
        }
        Some(reply.and_then(|plan| {
            self.pump()?;
            Ok((plan, result.err()))
        }))
    }
    fn submit(&self, origin: Value, patch: Value) -> crate::model::Result<Projection> {
        let plan = self
            .program
            .session(&json!({"op":"stage","origin":origin,"patch":patch}))
            .map_err(|e| e.to_string())?;
        self.pump()?;
        Ok(plan)
    }
}

fn identity(auth: &Value) -> Value {
    json!({"status":s(&auth["status"]),"uid":writes::decimal(&auth["user"]["id"])})
}
pub(super) fn boot(
    program: &Program,
    auth: &Value,
    settings: &Value,
    scene: &mut Scene,
) -> anyhow::Result<Policy> {
    let projection: Projection =
        program.session(&json!({"op":"boot","auth":identity(auth),"settings":settings}))?;
    scene.preferences = projection
        .display
        .ok_or_else(|| anyhow::anyhow!("missing widget presentation"))?;
    projection
        .policy
        .ok_or_else(|| anyhow::anyhow!("missing session policy"))
}
impl App {
    pub(super) fn start_read(&mut self) -> anyhow::Result<()> {
        self.session_read = self
            .scene
            .script
            .program()
            .session(&json!({"op":"begin"}))?;
        Ok(())
    }

    // Both the page response and any follow-up snapshot carry the stamp
    // captured before the request, never one created at completion time.
    pub(super) fn observe_session(
        &mut self,
        engine: &mut UiEngine,
        op: &str,
        auth: Value,
        settings: &Value,
        stamp: &Value,
    ) -> crate::model::Result<Projection> {
        let plan: Projection = self
            .scene
            .script
            .program()
            .session(&json!({"op":op,"auth":identity(&auth),
            "settings":settings,"stamp":stamp}))
            .map_err(|e| e.to_string())?;
        if plan.stale || plan.preview {
            return Ok(plan);
        }
        if plan.changed {
            self.reported_rejection = None;
            self.settings_io.receipts.borrow_mut().clear();
            // Discard previously rendered content as well as its cache key. A
            // delayed login, menu, or text input must not outlive the owner.
            self.pointer_cancel(engine);
            self.detach_ts_text_input();
            self.release_ime();
            self.focus = None;
            self.hover = None;
            self.editor = Editor::from_route(&self.screen.route);
            self.retained_pages.clear();
            self.tab_cache.release();
            self.prepared_page = None;
            self.screen.page = Page::default().into();
            self.screen.offsets = Default::default();
            self.clear_overlays();
            // Flush pending singleton DomainStore resets & dismiss any open TS overlay
            // immediately under an active UiEngine lease.
            let _ = self.scene.script.dismiss_ts_overlay(engine, true);
            self.pending_ts_overlay_dismiss = false;
            self.reset_account_views();
            self.scene.clear_text();
            crate::projections::card_facts::changed(&self.host, "auth.logout", &Value::Null);
            self.screen.fields = Value::Null;
            self.page_event("rebind", false);
        }
        if self.auth != auth {
            self.auth = auth;
            self.invalidate();
        }
        self.need_snapshot |= plan.refresh;
        self.project_preferences(&plan);
        Ok(plan)
    }

    pub(super) fn report_rejection(&mut self, dismiss: bool) {
        self.receive_rejection(dismiss, self.host.session_rejection());
    }

    pub(super) fn receive_rejection(&mut self, dismiss: bool, revision: Option<u64>) {
        if !dismiss && revision == self.reported_rejection {
            return;
        }
        let event = json!({"op":if dismiss{"dismiss"}else{"rejected"},"revision":revision.map(|v|v.to_string())});
        match self.scene.script.program().session::<Projection>(&event) {
            Ok(plan) => {
                self.reported_rejection = revision;
                self.project_preferences(&plan);
                // Two different rejections can project the same expired flag.
                // A pressed target from the first revision must still retire.
                if plan.rebind_banner {
                    self.invalidate();
                }
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
    fn project_preferences(&mut self, plan: &Projection) {
        let values = plan.settings.clone();
        let (Some(policy), Some(display)) = (&plan.policy, &plan.display) else {
            return;
        };
        let policy_changed = policy.mini != self.playback_policy.mini
            || policy.restore != self.playback_policy.restore;
        if values == self.settings && !plan.changed && !policy_changed {
            return;
        }
        self.playback_policy = Policy {
            mini: policy.mini,
            restore: policy.restore,
        };
        self.settings = values;
        self.scene.preferences.clone_from(display);
        self.scene.composition.invalidate();
        self.scene.discussion_plan.invalidate();
        self.tracks.apply_display(display);
        if self.screen.page.extra["settings"].is_object() {
            self.screen.edit().extra["settings"] = self.settings.clone();
        }
        if !policy.mini
            && self.media.playing()
            && !self.in_stage()
            && self.screen.route.name != "plugin"
        {
            self.stop_media();
        }
        if !policy.restore {
            self.media.dormant_dismissed = false;
        }
        self.queue.project_settings(None, false);
        self.invalidate();
    }

    pub(super) fn submit_settings(
        &mut self,
        origin: Value,
        patch: Value,
    ) -> crate::model::Result<()> {
        let plan = self.settings_io.submit(origin, patch)?;
        self.project_preferences(&plan);
        Ok(())
    }
    pub(super) fn poll_settings(&mut self, engine: &mut UiEngine) {
        while let Some(response) = self.settings_io.poll() {
            let (plan, error) = match response {
                Ok(r) => r,
                Err(e) => {
                    self.need_snapshot = true;
                    self.reset_writes();
                    self.notify(e);
                    continue;
                }
            };
            if plan.stale {
                self.need_snapshot = true;
                continue;
            }
            self.project_preferences(&plan);
            match plan.origin {
                Some(Origin::Queue) => self.queue.project_settings(plan.patch, error.is_some()),
                Some(Origin::Tracks) => {
                    if let Some(e) = error {
                        self.notify(format!("保存播放设置失败，{e}"))
                    }
                }
                Some(Origin::Page { generation, ticket }) => {
                    let result = error.map_or_else(|| Ok(String::new()), Err);
                    self.receive(
                        engine,
                        Event::Mutated(generation, ticket, "settings.update", result),
                    );
                }
                Some(Origin::Feed) | None => {}
            }
            self.invalidate();
        }
    }
}
