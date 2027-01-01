//! Sanitized TS projections and lifecycle helpers for pure-TS shell overlays
//! (`UpdateModal`, `PlayerDrawerHost`, `TsOverlayHost`, `ActionBanner`, `RetryConfirm`).

use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Message {
    pub ticket: u64,
    pub lifetime: u64,
}

/// Projects `updater_modal` into a TS `UpdateModalState` JSON payload.
pub(super) fn update_modal_payload(dialog: &update::UpdateDialog) -> Option<Value> {
    let view = dialog.view.as_ref()?;
    let (downloaded, total) = dialog.progress;
    let denom = total.max(downloaded).max(1);
    let frac = (downloaded as f32 / denom as f32).clamp(0., 1.);
    let pct = (frac * 100.0).round() as u32;
    let progress_label = matches!(
        view.status.as_ref().map(|s| s.kind),
        Some(update::StatusKind::Meter)
    )
    .then(|| {
        format!(
            "{} / {} ({pct}%)",
            crate::updater::format_bytes(downloaded),
            crate::updater::format_bytes(denom)
        )
    });
    let status = view.status.as_ref().map(|st| {
        let kind = match st.kind {
            update::StatusKind::Meter => "meter",
            update::StatusKind::Hint => "hint",
            update::StatusKind::Error => "error",
        };
        json!({
            "kind": kind,
            "height": f32::from(st.height),
            "offset": f32::from(st.offset),
            "text": st.text,
        })
    });
    Some(json!({
        "title": view.title,
        "meta": view.meta,
        "notes": dialog.manifest.notes,
        "fallback": view.fallback,
        "blockDismiss": view.block_dismiss,
        "status": status,
        "hint": dialog.hint,
        "progressLabel": progress_label,
        "progressFraction": frac,
        "hasDownloadedBytes": downloaded > 0,
        "primary": view.primary,
        "secondary": view.secondary,
        "browser": view.browser,
    }))
}

pub(super) fn action_banner_payload(notice: Option<&Notice>) -> Value {
    let Some(n) = notice else {
        return Value::Null;
    };
    json!({
        "ticket": n.ticket,
        "text": n.text,
        "actionLabel": n.label,
    })
}

pub(super) fn retry_confirm_payload(retry: Option<&(u64, Action, String, bool)>) -> Value {
    let Some((seq, _, message, is_confirm)) = retry else {
        return Value::Null;
    };
    json!({
        "seq": seq,
        "message": message,
        "kind": if *is_confirm { "confirm" } else { "retry" },
    })
}

pub(super) fn pending_input_payload(pending: Option<&(u64, String, String, Action)>) -> Value {
    let Some((seq, label, initial, _)) = pending else {
        return Value::Null;
    };
    json!({
        "seq": seq,
        "label": label,
        "initial": initial,
    })
}

impl App {
    pub(super) fn has_active_modal(&self) -> bool {
        self.updater_modal.is_some() || self.scene.script.ts_overlay_open()
    }

    pub(super) fn has_blocking_drawer(&self) -> bool {
        self.active_drawer.is_some() && !self.scene.script.drawer_split()
    }

    // Called after the owner drops the corresponding modal and message tickets.
    pub(super) fn clear_overlays(&mut self) {
        self.tray_view = Value::Null;
        self.updater.abort_all();
        self.updater_modal = None;
        self.active_drawer = None;
        self.drawer_from_hub = false;
        self.drawer_anchor = None;
        self.extensions.drawer_id.clear();
        self.selected_queue_row = None;
        self.retry_confirm = None;
        self.pending_input = None;
        self.pending_ts_overlay_dismiss = self.scene.script.ts_overlay_open();
        self.notice = None;
        self.toast = None;
    }

    pub(super) fn dismiss_ts_overlay(&mut self, engine: &mut UiEngine, immediate: bool) -> bool {
        self.pending_ts_overlay_dismiss = false;
        if !self.scene.script.ts_overlay_open() {
            return false;
        }
        self.detach_ts_text_input();
        match self.scene.script.dismiss_ts_overlay(engine, immediate) {
            Ok(dismissed) => {
                if dismissed {
                    self.focus = None;
                    self.dirty = true;
                    self.invalidate();
                }
                dismissed
            }
            Err(e) => {
                self.scene.error = Some(e);
                false
            }
        }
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

    pub(super) fn open_update_modal(
        &mut self,
        engine: &mut UiEngine,
        mut dialog: update::UpdateDialog,
    ) {
        self.dismiss_ts_overlay(engine, true);
        let _ = self.overlay::<Value>(json!({
            "op": "show",
            "kind": "update",
            "capture": false
        }));
        if let Err(e) = dialog.project(&self.scene.script.program()) {
            let _ = self.overlay::<Value>(json!({
                "op": "close",
                "animate": false,
                "reduced": self.reduced,
                "playing": self.media.playing()
            }));
            self.notify(e.to_string());
            return;
        }
        self.updater_modal = Some(dialog);
        self.invalidate();
    }

    pub(super) fn open_drawer(
        &mut self,
        section: &str,
        from_hub: bool,
        anchor: Option<[f32; 4]>,
    ) {
        let _ = self.overlay::<Value>(json!({
            "op": "show",
            "kind": "drawer",
            "section": section,
            "capture": false
        }));
        self.active_drawer = Some(section.to_owned());
        self.drawer_from_hub = from_hub;
        self.drawer_anchor = anchor;
        self.invalidate();
    }

    pub(super) fn close_drawer(&mut self) {
        if self.active_drawer.take().is_some() {
            self.drawer_from_hub = false;
            self.drawer_anchor = None;
            self.extensions.drawer_id.clear();
            self.selected_queue_row = None;
            let _ = self.overlay::<Value>(json!({
                "op": "close",
                "animate": false,
                "reduced": self.reduced,
                "playing": self.media.playing()
            }));
            self.invalidate();
        }
    }

    pub(super) fn consume_notice(&mut self) -> Option<Action> {
        let old = self.notice.take()?;
        self.invalidate();
        self.overlay::<bool>(json!({
            "op": "activate",
            "ticket": old.ticket,
            "elapsed": crate::motion::now() >= old.expires
        }))
        .unwrap_or(false)
        .then_some(old.action)
    }

    pub(super) fn consume_notice_ticket(&mut self, ticket: u64) -> Option<Action> {
        if self.notice.as_ref().is_none_or(|n| n.ticket != ticket) {
            return None;
        }
        self.consume_notice()
    }

    pub(super) fn dismiss_notice(&mut self) {
        if self.notice.take().is_some() {
            self.invalidate();
        }
    }
}
