//! Render resources for the owner-selected modal and transient message.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Message {
    pub ticket: u64,
    pub lifetime: u64,
}
#[derive(Deserialize)]
struct Open {
    capture: bool,
    stamp: u64,
}

impl App {
    // Called after the owner drops the corresponding modal and message tickets.
    pub(super) fn clear_overlays(&mut self) {
        self.tray_view = Value::Null;
        self.updater.abort_all();
        self.modal = None;
        self.drawer_parent = None;
        self.popup.cancel();
        self.notice = None;
        self.closing_notice = None;
        self.toast = None;
        self.scene.sync_notice(false);
    }
    pub(super) fn overlay<T: serde::de::DeserializeOwned>(&self, input: Value) -> Option<T> {
        match self.scene.script.program().overlays(&input) {
            Ok(plan) => Some(plan),
            Err(e) => {
                eprintln!("overlay controller: {e}");
                None
            }
        }
    }
    pub(super) fn present_modal(&mut self, mut modal: Modal, capture: bool) {
        let kind = match &modal {
            Modal::Input(..) => "input",
            Modal::Confirm(..) => "confirm",
            Modal::Menu(..) => "menu",
            Modal::Drawer(_) => "drawer",
            Modal::Update(_) => "update",
        };
        let section = if let Modal::Drawer(tab) = &modal {
            Some(tab.as_str())
        } else {
            None
        };
        let Some(plan) = self
            .overlay::<Open>(json!({"op":"show","kind":kind,"section":section,"capture":capture}))
        else {
            return;
        };
        if plan.capture
            && let Some(Modal::Drawer(section)) = &self.modal
        {
            let positions = self.offsets.clone().unwrap_or_else(|| self.scene.offsets());
            self.drawer_parent = Some((section.clone(), positions));
        }
        if let Modal::Update(dialog) = &mut modal
            && let Err(e) = dialog.project(&self.scene.script.program())
        {
            self.overlay::<()>(json!({"op":"close"}));
            self.notify(e.to_string());
            return;
        }
        self.tray_stamp = plan.stamp;
        self.modal = Some(modal);
    }
    pub(super) fn take_modal(&mut self) -> Option<Modal> {
        self.overlay::<()>(json!({"op":"take"}))?;
        self.modal.take()
    }
    pub(super) fn forget_drawer(&mut self) {
        if self.drawer_parent.take().is_some() {
            self.overlay::<()>(json!({"op":"forgetParent"}));
        }
    }
    pub(super) fn consume_notice(&mut self) -> Option<Action> {
        let old = self.notice.take()?;
        self.closing_notice = None;
        self.scene.sync_notice(false);
        self.invalidate();
        self.overlay::<bool>(json!({"op":"activate","ticket":old.ticket,
        "elapsed":crate::motion::now()>=old.expires}))
            .unwrap_or(false)
            .then_some(old.action)
    }
}
