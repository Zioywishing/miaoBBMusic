//! Render resources and sanitized TS projections for modals and transient messages.
//! All popup/menu/modal/sheet animations live in TS Signals (`Popover`, `Menu`,
//! `ModalSheet`, `GlobalMenu`, `UpdateModal`, `Dialog`, `LegacyOverlayHost`).
use super::*;
use crate::chrome_metrics;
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

/// Pure non-drawing lifecycle retainer for legacy native-content modals
/// (`Confirm`, `Input`, `Drawer`) while TS animates their 160 ms exit.
#[derive(Default)]
pub(super) struct ClosingModal {
    modal: Option<Modal>,
    synced: bool,
    keep_sheet: bool,
    menu_anchor: Option<(u64, Rect, Option<String>)>,
}

impl ClosingModal {
    pub(super) fn get(&self) -> Option<&Modal> {
        self.modal.as_ref()
    }

    pub(super) fn hide(&mut self, modal: Modal) {
        // Pure-TS modals (`Menu`, `Update`) freeze their own projection in TS.
        if matches!(modal, Modal::Menu(..) | Modal::Update(_)) {
            self.modal = None;
            self.synced = false;
            return;
        }
        self.modal = Some(modal);
        self.synced = false;
    }

    pub(super) fn mark_synced(&mut self) {
        if self.modal.is_some() {
            self.synced = true;
        }
    }

    pub(super) fn clear_if_done(&mut self, ts_closing: bool) -> bool {
        if self.modal.is_some() && self.synced && !ts_closing {
            self.modal = None;
            self.synced = false;
            return true;
        }
        false
    }

    pub(super) fn keep_sheet(&mut self) {
        self.modal = None;
        self.synced = false;
        self.keep_sheet = true;
    }

    pub(super) fn take_keep_sheet(&mut self) -> bool {
        std::mem::take(&mut self.keep_sheet)
    }

    pub(super) fn cancel(&mut self) {
        self.modal = None;
        self.synced = false;
        self.keep_sheet = false;
        self.menu_anchor = None;
    }

    pub(super) fn cached_menu_anchor(&self, menu_id: u64) -> Option<(Rect, Option<String>)> {
        self.menu_anchor
            .as_ref()
            .filter(|(id, _, _)| *id == menu_id)
            .map(|(_, rect, title)| (*rect, title.clone()))
    }

    pub(super) fn set_menu_anchor(&mut self, menu_id: u64, rect: Rect, title: Option<String>) {
        self.menu_anchor = Some((menu_id, rect, title));
    }

    pub(super) fn clear_menu_anchor(&mut self) {
        self.menu_anchor = None;
    }
}

fn action_tag(action: &Action) -> (String, &Value) {
    match action {
        Action::Go(route) => (format!("go:{}", route.name), &route.params),
        Action::Replace(route) => (format!("replace:{}", route.name), &route.params),
        Action::Run(name, args) => ((*name).to_owned(), args),
        Action::None => ("none".to_owned(), &Value::Null),
        Action::Play { .. } => ("play".to_owned(), &Value::Null),
        _ => ("other".to_owned(), &Value::Null),
    }
}

fn is_video_menu(items: &[Button]) -> bool {
    items.iter().any(|b| match &b.action {
        Action::Run(
            "queue.insertNext"
            | "watchLater.add"
            | "watchLater.remove"
            | "favorite.removeVideo"
            | "history.remove",
            _,
        ) => true,
        Action::Confirm(_, inner) => matches!(
            inner.as_ref(),
            Action::Run("favorite.removeVideo" | "history.remove", _)
        ),
        _ => false,
    })
}

fn is_select_menu(items: &[Button]) -> bool {
    items.iter().any(|b| match &b.action {
        Action::Run("ui.control", _) => true,
        Action::Go(route) | Action::Replace(route) => {
            route.params.get("folderId").is_some() || route.params.get("weeklyNumber").is_some()
        }
        _ => false,
    })
}

/// Resolves the live trigger bounds for `Modal::Menu` before `begin_update`
/// clears the previous frame's native action table.
pub(super) fn resolve_menu_trigger(
    engine: &mut UiEngine,
    scene: &mut Scene,
    items: &[Button],
    mouse: (f32, f32),
) -> (Rect, Option<String>) {
    const EDGE: f32 = 8.;
    let (mx, my) = mouse;
    let video_kind = is_video_menu(items);
    let video = items.iter().find_map(|b| match &b.action {
        Action::Run(
            "queue.insertNext"
            | "watchLater.add"
            | "watchLater.remove"
            | "favorite.removeVideo"
            | "history.remove",
            v,
        ) => v.get("videoId"),
        Action::Confirm(_, inner) => match inner.as_ref() {
            Action::Run("favorite.removeVideo" | "history.remove", v) => v.get("videoId"),
            _ => None,
        },
        _ => None,
    });
    let mut title = None;
    let candidates: Vec<_> = scene
        .order
        .iter()
        .rev()
        .filter_map(|&id| match scene.actions.get(&id)? {
            Action::Menu(options) if options.as_slice() == items => Some(id),
            Action::Run("ui.tile", v)
                if video_kind
                    && (video.is_some() && v.get("videoId") == video || video.is_none()) =>
            {
                Some(id)
            }
            Action::Menu(options) => {
                if let Some(parent) = options
                    .iter()
                    .find(|b| matches!(&b.action, Action::Menu(sub) if sub.as_slice() == items))
                {
                    title = Some(parent.label.clone());
                }
                None
            }
            _ => None,
        })
        .collect();
    if !candidates.is_empty() && engine.spatial_snapshot(scene.viewport).is_ok() {
        let mut first = None;
        for id in candidates {
            let Some(hit) = scene
                .bounds(engine, id)
                .filter(|r| r.width() > 0. && r.height() > 0.)
            else {
                continue;
            };
            let rect = if video_kind && hit.width() == 40. && hit.height() == 40. {
                hit.with_inset((5., 5.))
            } else {
                hit
            };
            if mx >= hit.left && mx <= hit.right && my >= hit.top && my <= hit.bottom {
                return (rect, None);
            }
            first.get_or_insert(rect);
        }
        if let Some(rect) = first
            && (!video_kind || mouse == (0., 0.))
        {
            return (rect, None);
        }
    }
    let width = if video_kind { 196. } else { 0. };
    (
        Rect::from_xywh(mx.max(EDGE), my.max(EDGE), width, 0.),
        title,
    )
}

pub(super) fn menu_viewport(
    w: f32,
    h: f32,
    route: &Route,
    settings: &Value,
    has_mini: bool,
    items: &[Button],
) -> [f32; 4] {
    const EDGE: f32 = 8.;
    let (bar, nav) = chrome_metrics::metrics(w, h, route, settings);
    let safe = |key: &str| settings[key].as_f64().unwrap_or_default().max(0.) as f32;
    let top = if bar > 0. {
        let min = if is_select_menu(items) || is_video_menu(items) {
            56.
        } else {
            EDGE
        };
        ((bar + safe("safeAreaInsetTop")).round() + EDGE).max(min)
    } else {
        EDGE + safe("safeAreaInsetTop")
    };
    let primary = chrome_metrics::primary(route);
    let dock = chrome_metrics::Dock::new(w, h, settings, primary);
    let dock_clearance = if has_mini {
        (h - dock.mini[1]).max(0.)
    } else if primary && dock.phone {
        (h - dock.track.top).max(0.)
    } else {
        safe("safeAreaInsetBottom")
    };
    let clearance = nav.max(dock_clearance).min((h - 120.).max(0.));
    let bottom = (h - clearance - EDGE).max(top + 40.).min(h - EDGE);
    let left = (EDGE + safe("safeLeft")).min(w - EDGE);
    let right = (w - EDGE - safe("safeRight")).max(left + 32.);
    let clamped_top = top.min(bottom - 32.);
    [
        left,
        clamped_top,
        (right - left).max(1.),
        (bottom - clamped_top).max(1.),
    ]
}

/// Projects `Modal::Menu` into a sanitized TS `GlobalMenuState` JSON payload
/// containing zero raw URLs, paths, or `Action` payloads.
pub(super) fn menu_payload(
    menu_id: u64,
    items: &[Button],
    anchor: Rect,
    nested_title: Option<&str>,
    viewport: [f32; 4],
    coarse: bool,
) -> Value {
    let sanitized: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(index, b)| {
            let (action, props) = action_tag(&b.action);
            json!({
                "index": index,
                "label": b.label,
                "active": b.active,
                "action": action,
                "folder": props.get("folderId").is_some(),
                "weekly": props.get("weeklyNumber").is_some(),
                "localSort": props["kind"] == "localSort",
                "watchSection": props["kind"] == "section",
            })
        })
        .collect();
    json!({
        "id": menu_id,
        "items": sanitized,
        "anchor": [anchor.left, anchor.top, anchor.width(), anchor.height()],
        "nestedTitle": nested_title,
        "viewport": viewport,
        "coarse": coarse,
    })
}

/// Projects `Modal::Update` into a TS `UpdateModalState` JSON payload.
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

/// Builds the TS `LegacyOverlayPayload` for remaining M6 legacy overlays
/// (`Modal::Drawer` and comment/danmaku `EditorPlacement`).
pub(super) fn legacy_overlay_payload(
    modal: Option<&Modal>,
    route: &Route,
    w: f32,
    h: f32,
    full: bool,
    live: bool,
    stage: [f32; 4],
    live_anchors: [Option<[f32; 4]>; 2],
    settings: &Value,
    discussion: &Discussion,
    coarse: bool,
    keep_sheet: bool,
) -> Option<Value> {
    let modal = modal?;
    match modal {
        Modal::Drawer(section) => {
            let [sx, sy, sw, sh] = stage;
            let is_live_popup = crate::drawer::live_selector(live, section);
            if is_live_popup {
                let narrow = w <= 600.;
                if narrow {
                    let safe = settings["safeAreaInsetBottom"].as_f64().unwrap_or_default() as f32;
                    let panel_h = (h * 0.65).min(384.);
                    let y = (h - panel_h - safe.max(12.)).max(0.);
                    return Some(json!({
                        "key": format!("drawer-popup:{section}"),
                        "variant": "bottom-sheet",
                        "sheetX": 0.0,
                        "sheetY": y,
                        "sheetWidth": w,
                        "sheetHeight": (h - y).max(1.),
                        "showScrim": true,
                        "embedded": false,
                        "keepSheet": keep_sheet,
                    }));
                }
                let quality = section == "quality";
                let [ax, ay, aw, _] =
                    live_anchors[usize::from(quality)].unwrap_or([sx + sw - 16., sy + sh - 60., 0., 0.]);
                let pw = 96_f32.max(aw + 12.);
                let ph = 224_f32.min(h * 0.48);
                let px = (ax + aw - pw).clamp(8., (w - pw - 8.).max(8.));
                let py = (ay - 8. - ph).clamp(6., (h - ph - 6.).max(6.));
                return Some(json!({
                    "key": format!("drawer-popup:{section}"),
                    "variant": "popover",
                    "sheetX": px,
                    "sheetY": py,
                    "sheetWidth": pw,
                    "sheetHeight": ph,
                    "showScrim": false,
                    "embedded": false,
                    "keepSheet": keep_sheet,
                    "anchorX": px + pw,
                    "anchorY": py + ph,
                }));
            }
            let embedded = !full
                && matches!(route.name, "detail" | "player" | "live")
                && (sw < w - 1. || sh < h - 1.);
            let docked = embedded && sw < w - 1.;
            let split = full && w >= 960.;
            let sheet = !full && !docked;
            let width = if docked {
                w - sx - sw
            } else if sheet {
                if embedded { w } else { w.min(640.) }
            } else {
                (w * 0.88).min(360.)
            };
            let height = if docked || full {
                h
            } else if embedded {
                h - sy - sh
            } else {
                (h * 0.74).min(620.)
            };
            let (x, y) = if docked {
                (sx + sw, 0.)
            } else if sheet {
                ((w - width) / 2., h - height)
            } else {
                (w - width, 0.)
            };
            let has_handle = sheet && !embedded;
            let show_scrim = has_handle || (full && !split);
            Some(json!({
                "key": "drawer",
                "variant": if sheet { "bottom-sheet" } else { "side-sheet" },
                "sheetX": x,
                "sheetY": y,
                "sheetWidth": width.max(1.),
                "sheetHeight": height.max(1.),
                "showScrim": show_scrim,
                "embedded": split,
                "keepSheet": keep_sheet,
            }))
        }
        Modal::Input(_, Action::Run(method, _)) => {
            let compact = w <= 600.;
            if *method == "watch.send" && (discussion.composer.is_some() || discussion.closing.is_some()) {
                if compact {
                    let grid_h = if discussion.grid {
                        let last = settings["lastImeHeight"].as_f64().unwrap_or_default() as f32;
                        if last > 0. { last } else { (h * 0.38).min(320.) }
                    } else {
                        0.
                    };
                    let sheet_h = 116. + grid_h;
                    return Some(json!({
                        "key": "editor:comment",
                        "variant": "bottom-sheet",
                        "sheetX": 0.0,
                        "sheetY": (h - sheet_h).max(0.),
                        "sheetWidth": w,
                        "sheetHeight": sheet_h,
                        "showScrim": true,
                        "embedded": false,
                    }));
                }
                return Some(json!({
                    "key": "editor:comment",
                    "variant": "dialog",
                    "sheetX": 0.0,
                    "sheetY": 0.0,
                    "sheetWidth": w,
                    "sheetHeight": h,
                    "showScrim": true,
                    "embedded": false,
                }));
            }
            if (coarse || compact) && matches!(*method, "live.sendDanmaku" | "danmaku.send") {
                let ime = settings["imeHeight"].as_f64().unwrap_or_default() as f32;
                let safe = settings["safeAreaInsetBottom"].as_f64().unwrap_or_default() as f32;
                let sheet_h = 62. + ime.max(safe);
                return Some(json!({
                    "key": format!("editor:{method}"),
                    "variant": "bottom-sheet",
                    "sheetX": 0.0,
                    "sheetY": (h - sheet_h).max(0.),
                    "sheetWidth": w,
                    "sheetHeight": sheet_h,
                    "showScrim": true,
                    "embedded": false,
                }));
            }
            None
        }
        _ => None,
    }
}

impl App {
    // Called after the owner drops the corresponding modal and message tickets.
    pub(super) fn clear_overlays(&mut self) {
        self.tray_view = Value::Null;
        self.updater.abort_all();
        self.modal = None;
        self.pending_ts_overlay_dismiss = self.scene.script.ts_overlay_open();
        self.drawer_parent = None;
        self.closing_modal.cancel();
        self.notice = None;
        self.closing_notice = None;
        self.toast = None;
        self.scene.sync_notice(false);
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
    pub(super) fn present_modal_with_engine(
        &mut self,
        engine: &mut UiEngine,
        modal: Modal,
        capture: bool,
    ) {
        self.dismiss_ts_overlay(engine, true);
        self.present_modal(modal, capture);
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
        self.closing_modal.cancel();
        if self.scene.script.ts_overlay_open() {
            self.pending_ts_overlay_dismiss = true;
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
