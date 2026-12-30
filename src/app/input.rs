use super::*;
use lim_host::EventResult;
use lim_input::{
    PointerEvent, PointerKind, PointerPhase, PointerSignal, ScrollUnit, pointer_buttons,
};
use lim_input_router::{HitTestEntry, PointerEvent as Contact};
use lim_ui_core::UiEngine;
use skia_safe::Contains;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Key {
    Back,
    Escape,
    Enter,
    Space,
    Tab,
    ShiftTab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Search,
    Refresh,
    Fullscreen,
    SelectAll,
}
#[derive(Default)]
pub(super) struct Editor {
    pub ime_policy: Option<(ime::Field, lim_input::ImeConfig)>,
    pub document: lim_text_input::TextEditingController,
    pub active: bool,
    pub composing: bool,
    pub all: bool,
    pub text: String,
    pub preedit: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
}
impl Editor {
    pub fn input(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
            active: true,
            ..Self::default()
        }
    }
    pub fn from_route(route: &Route) -> Self {
        let mut e = Self::input(if route.name == "search" {
            s(&route.params["query"]).into()
        } else {
            String::new()
        });
        e.active = false;
        e
    }
    fn replace_selection(&mut self) -> bool {
        if self.all {
            self.text.clear();
            self.cursor = 0;
            self.all = false;
            self.anchor = None;
            return true;
        }
        if let Some(a) = self.anchor.take()
            && a != self.cursor
        {
            let start = a.min(self.cursor);
            self.text.replace_range(start..a.max(self.cursor), "");
            self.cursor = start;
            return true;
        }
        false
    }
    fn before(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |v| v.0)
    }
    fn after(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }
}
// A pull belongs to one contact. Both Home and Following require touch-down
// at rest at the top, before begin_drag cancels inertia or reaches the top.
enum Pull {
    Inactive,
    Active { armed: bool },
}
impl Pull {
    fn armed(&self) -> bool {
        match *self {
            Self::Active { armed } => armed,
            Self::Inactive => false,
        }
    }
}

const PULL_SLOP: f32 = 12.;
const PULL_TRIGGER: f32 = 120.;
const PULL_CANCEL: f32 = 90.;
const VIDEO_GESTURE_SLOP: f32 = 12.;

#[derive(Clone, Copy, Default)]
struct EdgeZone {
    top: bool,
    right: bool,
    bottom: bool,
    left: bool,
}

impl EdgeZone {
    fn any(self) -> bool {
        self.top || self.right || self.bottom || self.left
    }

    fn inward(self, axis: gesture::Axis, dx: f32, dy: f32) -> bool {
        match axis {
            gesture::Axis::Vertical => (self.top && dy > 0.) || (self.bottom && dy < 0.),
            gesture::Axis::Horizontal => (self.left && dx > 0.) || (self.right && dx < 0.),
            gesture::Axis::Any => {
                (self.top && dy > 0.)
                    || (self.bottom && dy < 0.)
                    || (self.left && dx > 0.)
                    || (self.right && dx < 0.)
            }
        }
    }
}

// A node id can expire between down and up during an ordinary frame.
// Only a currently mounted binding in the original input scope may dispatch.
#[derive(PartialEq, Eq)]
struct InputScope {
    page: u64,
    media: u64,
    menu: u64,
    modal: Option<std::mem::Discriminant<Modal>>,
}
impl InputScope {
    fn current(app: &App) -> Self {
        Self {
            page: app.generation,
            media: app.media.controller_epoch,
            menu: app.menu_id,
            modal: app.modal.as_ref().map(std::mem::discriminant),
        }
    }
}
pub(super) struct Pointer {
    scope: InputScope,
    scrub: bool,
    start: (f32, f32),
    last: (f32, f32),
    gesture: gesture::Gesture,
    at: Instant,
    target: Option<Target>,
    mapping: Option<(HitTestEntry, f32)>,
    defer_slider: bool,
    vertical: Option<&'static str>,
    horizontal: Option<&'static str>,
    lane: Option<&'static str>,
    pull: Pull,
    edge: EdgeZone,
    edge_blocked: bool,
    video: bool,
    context: Option<Action>,
    down_ns: u64,
    video_active: bool,
    mini: Option<bool>,
    boost: Option<f64>,
    time: u64,
    volume: f32,
    start_brightness: f32,
    mutated_volume: bool,
    mutated_brightness: bool,
}
impl Pointer {
    // While pulling, a reversal retracts the indicator first. Only motion
    // past the original touch point goes back into the list's scroll physics.
    fn page_drag_y(&mut self, y: f32, at_top: bool) -> f32 {
        let dy = y - self.start.1;
        let delta = self.last.1 - y;
        match &mut self.pull {
            Pull::Active { armed } if at_top && dy > 0. => {
                *armed = dy >= PULL_TRIGGER || (*armed && dy > PULL_CANCEL);
                return 0.;
            }
            Pull::Active { .. } => {
                self.pull = Pull::Inactive;
                if at_top {
                    return delta.min(-dy);
                }
            }
            Pull::Inactive => {}
        }
        delta
    }

    pub(super) fn pull_indicator(&self) -> Option<(f32, bool)> {
        let offset = match self.pull {
            Pull::Active { .. } if self.lane == Some("page") => {
                let dy = self.last.1 - self.start.1;
                ((dy - PULL_SLOP) * 0.45).clamp(0., 84.)
            }
            _ => return None,
        };
        (offset > 0.).then_some((offset, self.pull.armed()))
    }
}
fn replace(v: &mut Value, text: &str) {
    match v {
        Value::String(t) if t == "$input" => *t = text.into(),
        Value::Array(a) => {
            for x in a {
                replace(x, text)
            }
        }
        Value::Object(o) => {
            for x in o.values_mut() {
                replace(x, text)
            }
        }
        _ => {}
    }
}
fn fill_input(a: &mut Action, text: &str) {
    match a {
        Action::Run(_, v) => replace(v, text),
        Action::Go(r) | Action::Replace(r) => replace(&mut r.params, text),
        Action::Confirm(_, a) => fill_input(a, text),
        _ => {}
    }
}
impl App {
    pub(super) fn reset_input(&mut self, engine: &mut UiEngine) {
        self.close_input_session();
        self.drawer_parent = None;
        self.close_modal(false);
        self.pointer_cancel(engine);
        self.focus = None;
        self.hover = None;
        self.editor = Editor::from_route(&self.screen.route);
        self.pip = false;
        self.media.fullscreen = false;
        self.media.locked = false;
        self.media.rect = None;
    }
    pub(super) fn focus_search(&mut self) {
        if !matches!(self.modal, Some(Modal::Input(..))) && self.screen.route.name != "search" {
            return;
        }
        if !self.editor.active {
            self.editor.active = true;
            self.editor.cursor = self.editor.text.len();
        }
        self.invalidate()
    }
    pub(super) fn cancel_suggestions(&mut self) {
        self.suggest_at = None;
        self.program_event(json!({"type":"blur"}));
    }
    pub(super) fn close_input_session(&mut self) {
        self.cancel_suggestions();
        let _ = self.host_io.close_ime(lim_input::ImeCloseReason::AppClosed);
        self.editor.composing = false;
    }
    pub(super) fn blur(&mut self) {
        self.close_input_session();
        self.editor.active = false;
        self.editor.preedit.clear();
        self.editor.all = false;
        if self.screen.route.name == "search" {
            merge(
                &mut self.screen.route.params,
                json!({"_suggestions":null,"_activeSuggestion":null}),
            );
        }
        self.invalidate()
    }
    pub fn wants_text(&self) -> bool {
        self.editor.active
    }
    pub fn input_text(&self) -> Option<&str> {
        self.editor.active.then_some(self.editor.text.as_str())
    }
    pub fn ime_position(&self) -> (f32, f32) {
        if self.modal.is_none()
            && self.screen.route.name == "search"
            && let Some(r) = self.scene.search_rect
        {
            return (r.left + 44., r.bottom.min(self.h - 10.));
        }
        let mut y = if self.modal.is_some() {
            self.h / 2.
        } else if self.screen.route.params["query"].is_null() {
            self.h * 0.22 + 120.
        } else {
            116.
        };
        y = y.min(self.h - 10.);
        ((self.w / 2. - 260.).max(26.), y)
    }
    pub fn pointer_active(&self) -> bool {
        self.hover.as_ref().is_some_and(|h| {
            self.scene
                .bound(h)
                .is_some_and(|action| *action != Action::None || h.slider.is_some())
        })
    }
    pub fn preedit(&mut self, t: &str) {
        if self.editor.active {
            self.editor.preedit = t.into();
            self.invalidate()
        }
    }
    pub fn replace_text(&mut self, t: &str) {
        if self.editor.active {
            self.editor.all = true;
            self.text(t)
        }
    }
    pub fn text(&mut self, t: &str) {
        if !self.editor.active || self.discussion.sending {
            return;
        }
        let edit = &mut self.editor;
        edit.replace_selection();
        let input: String = t
            .chars()
            .filter(|c| !c.is_control() || (*c == '\n' && self.modal.is_some()))
            .take(65536)
            .collect();
        if self.discussion.composer.is_some()
            && input.encode_utf16().count() + edit.text.encode_utf16().count() > 65536
        {
            self.notify("评论内容过长，请缩短后再试");
            return;
        }
        edit.text.insert_str(edit.cursor, &input);
        edit.cursor += input.len();
        edit.preedit.clear();
        self.edited()
    }
    pub(super) fn edited(&mut self) {
        if self.screen.route.name == "search" && self.modal.is_none() {
            merge(
                &mut self.screen.route.params,
                json!({"_suggestions":null,"_activeSuggestion":null}),
            );
            self.suggest_at = None;
            self.program_event(json!({"type":"edit","page":self.generation,"text":self.editor.text,
                "composing":self.editor.composing,"direct":crate::search_ui::is_jump(&self.editor.text)}));
        }
        self.invalidate()
    }
    pub(super) fn submit(&mut self, engine: &mut UiEngine) {
        if self.discussion.composer.is_some() {
            self.send_comment();
            return;
        }
        // Peek/clone the action BEFORE calling dismiss() so Modal::Confirm and
        // Modal::Input animate out cleanly via popup.hide(old) on OK/Enter.
        let action = match self.modal.as_ref() {
            Some(Modal::Confirm(_, a)) => a.clone(),
            Some(Modal::Input(_, a)) => {
                let mut filled = a.clone();
                fill_input(&mut filled, &self.editor.text);
                filled
            }
            None if self.screen.route.name == "search" => {
                match crate::search_ui::submit(
                    &self.scene.script.program(),
                    &self.screen.route,
                    &self.editor.text,
                ) {
                    Ok(action) => action,
                    Err(error) => {
                        self.notify(error.to_string());
                        return;
                    }
                }
            }
            _ => return,
        };
        self.dismiss();
        self.dispatch(engine, action)
    }
    pub(super) fn reveal_focus(&mut self, engine: &mut UiEngine, lane: &str) {
        let Some(id) = self.focus.and_then(|i| self.scene.order.get(i)).copied() else {
            return;
        };
        let Some(view) = self.scene.lanes.get(lane).map(|l| l.node) else {
            return;
        };
        let (Some(rect), Some(view)) = (
            self.scene.bounds(engine, id),
            self.scene.bounds(engine, view),
        ) else {
            return;
        };
        let delta = (rect.top - view.top).min(0.) + (rect.bottom - view.bottom).max(0.);
        if delta != 0.
            && self.scene.scroll(engine, lane, |state| {
                state.jump_to([0., state.offset()[1] + delta])?;
                Ok(())
            })
        {
            self.moved()
        }
    }

    fn menu_focus(&mut self, engine: &mut UiEngine, key: Key) -> bool {
        if !matches!(self.modal, Some(Modal::Menu(..)))
            || !matches!(
                key,
                Key::Tab | Key::ShiftTab | Key::Up | Key::Down | Key::Home | Key::End
            )
        {
            return false;
        }
        // The backdrop dismisses on touch but is never a menu selection.
        let order = &self.scene.order;
        let first = order
            .iter()
            .rposition(|id| {
                matches!(
                    self.scene.actions.get(id),
                    Some(Action::Run("ui.dismiss", _))
                )
            })
            .map_or(0, |i| i + 1);
        if first >= order.len() {
            self.focus = None;
            return true;
        }
        let last = order.len() - 1;
        let current = self.focus.filter(|i| (first..=last).contains(i));
        self.focus = Some(match key {
            Key::Home => first,
            Key::End => last,
            Key::Up | Key::ShiftTab => current.filter(|&i| i > first).map_or(last, |i| i - 1),
            _ => current.filter(|&i| i < last).map_or(first, |i| i + 1),
        });
        self.reveal_focus(engine, "action.menu");
        self.dirty = true;
        true
    }
    pub fn key(&mut self, engine: &mut UiEngine, key: Key) -> bool {
        if matches!(key, Key::Back | Key::Escape) {
            return self.back(engine);
        }
        if self.discussion.sending {
            return true;
        }
        if self.discussion.composer.is_some() && key == Key::Enter {
            self.text("\n");
            return true;
        }
        if self.editor.active {
            let e = &mut self.editor;
            if !matches!(key, Key::Backspace | Key::Delete) {
                e.anchor = None;
            }
            match key {
                Key::SelectAll => e.all = true,
                Key::Enter => {
                    self.submit(engine);
                    return true;
                }
                Key::Backspace | Key::Delete => {
                    if e.replace_selection() {
                        self.edited();
                        return true;
                    }
                    if key == Key::Backspace {
                        let n = self
                            .discussion
                            .emotes
                            .before(&e.text, e.cursor)
                            .unwrap_or_else(|| e.before());
                        e.text.replace_range(n..e.cursor, "");
                        e.cursor = n;
                    } else {
                        e.text.replace_range(
                            e.cursor
                                ..self
                                    .discussion
                                    .emotes
                                    .after(&e.text, e.cursor)
                                    .unwrap_or_else(|| e.after()),
                            "",
                        )
                    }
                    self.edited();
                    return true;
                }
                Key::Left => {
                    e.cursor = if e.all {
                        0
                    } else {
                        self.discussion
                            .emotes
                            .before(&e.text, e.cursor)
                            .unwrap_or_else(|| e.before())
                    };
                    e.all = false
                }
                Key::Right => {
                    e.cursor = if e.all {
                        e.text.len()
                    } else {
                        self.discussion
                            .emotes
                            .after(&e.text, e.cursor)
                            .unwrap_or_else(|| e.after())
                    };
                    e.all = false
                }
                Key::Home => {
                    e.cursor = 0;
                    e.all = false
                }
                Key::End => {
                    e.cursor = e.text.len();
                    e.all = false
                }
                Key::Up | Key::Down => {
                    let p = &mut self.screen.route.params;
                    let n = p["_suggestions"].as_array().map_or(0, Vec::len);
                    if n > 0 {
                        let step = if key == Key::Down { 1 } else { n - 1 };
                        let i = p["_activeSuggestion"]
                            .as_u64()
                            .map_or(if key == Key::Down { 0 } else { n - 1 }, |i| {
                                (i as usize + step) % n
                            });
                        p["_activeSuggestion"] = json!(i);
                    }
                }
                Key::Tab | Key::ShiftTab => self.blur(),
                _ => return false,
            }
            self.invalidate();
            return true;
        }
        if self.menu_focus(engine, key) {
            return true;
        }
        if matches!(self.modal, Some(Modal::Menu(..)))
            && matches!(key, Key::Left | Key::Right | Key::Space | Key::Enter)
            && self.focus.is_none()
        {
            return true;
        }
        match key {
            Key::Tab | Key::ShiftTab => {
                let n = self.scene.order.len();
                if n > 0 {
                    let delta = if key == Key::Tab { 1 } else { n - 1 };
                    self.focus = Some(
                        self.focus
                            .map_or(if key == Key::Tab { 0 } else { n - 1 }, |i| (i + delta) % n),
                    );
                    if let Some(t) = self
                        .focus
                        .and_then(|i| self.scene.target(engine, self.scene.order[i]))
                    {
                        let y = t.rect.center_y();
                        if y < 62. || y > self.h - 60. {
                            self.wheel(engine, y - self.h / 2.)
                        }
                    }
                    self.dirty = true
                }
            }
            Key::Enter | Key::Space if self.focus.is_some() => {
                if let Some(a) = self
                    .focus
                    .and_then(|i| self.scene.order.get(i))
                    .and_then(|id| self.scene.actions.get(id))
                    .cloned()
                {
                    // Scrubbing needs a pointer coordinate. With the timeline
                    // focused, arrows seek and the activation key toggles playback.
                    if matches!(a, Action::Run("player.scrub", _)) {
                        self.dispatch(engine, run("player.toggle"))
                    } else {
                        self.dispatch(engine, a)
                    }
                }
            }
            Key::Enter if self.modal.is_some() => self.submit(engine),
            Key::Search => {
                if self.screen.route.name != "search" {
                    self.navigate(engine, Route::root("search"), false)
                }
                self.focus_search()
            }
            Key::Refresh => self.dispatch(engine, Action::Refresh),
            Key::Fullscreen => self.set_fullscreen(!self.fullscreen()),
            Key::Space if self.media.playing() => self.dispatch(engine, run("player.toggle")),
            Key::Left | Key::Right if self.screen.route.name == "image" && self.modal.is_none() => {
                let delta = if key == Key::Left { -1 } else { 1 };
                self.dispatch(
                    engine,
                    crate::social_ui::image_step(&self.screen.route, delta),
                )
            }
            Key::Left | Key::Right if self.in_stage() => self.dispatch(
                engine,
                run(if key == Key::Left {
                    "player.rewind"
                } else {
                    "player.forward"
                }),
            ),
            Key::Up | Key::Down if self.in_stage() => self.dispatch(
                engine,
                Action::Run(
                    "player.volume",
                    json!(
                        (self.player.status.volume + if key == Key::Up { 0.05 } else { -0.05 })
                            .clamp(0., 1.)
                    ),
                ),
            ),
            Key::Up => self.wheel(engine, -52.),
            Key::Down => self.wheel(engine, 52.),
            Key::Home => self.wheel(engine, -1e7),
            Key::End => self.wheel(engine, 1e7),
            Key::PageUp => self.wheel(engine, -self.h * 0.8),
            Key::PageDown | Key::Space => self.wheel(engine, self.h * 0.8),
            _ => return false,
        }
        true
    }
    fn allowed_lane(&self, id: &str) -> bool {
        match &self.modal {
            Some(Modal::Menu(..)) => id == "action.menu",
            Some(Modal::Drawer(_)) => id == "drawer" || id.starts_with("drawer-"),
            Some(Modal::Input(..)) if self.discussion.composer.is_some() => {
                matches!(id, "comment.packs" | "comment.emotes")
            }
            Some(Modal::Update(_)) => id == "update.notes",
            Some(_) => false,
            None => self.screen.route.name != "image",
        }
    }
    pub fn wheel(&mut self, engine: &mut UiEngine, dy: f32) {
        let (x, y) = self.mouse;
        let Some(hit) = self
            .scene
            .route(engine, Contact::hover(1, sk::Point::new(x, y)))
        else {
            return;
        };
        let mut lanes: Vec<_> =
            hit.hit_path
                .iter()
                .rev()
                .filter_map(|node| {
                    self.scene.lanes.iter().find_map(|(&id, l)| {
                        (l.node == *node && self.allowed_lane(id)).then_some(id)
                    })
                })
                .collect();
        if lanes.is_empty() && self.allowed_lane("page") {
            lanes.push("page")
        }
        let mut remainder = dy;
        for id in lanes {
            if remainder.abs() < 0.001 {
                break;
            }
            let Some(l) = self.scene.lanes.get(id) else {
                continue;
            };
            let axis = usize::from(!l.horizontal);
            let mut delta = [0., 0.];
            delta[axis] = remainder;
            if self.scene.scroll(engine, id, |state| {
                let (_, rest) = state.apply_wheel_with_remainder(delta)?;
                remainder = rest[axis];
                Ok(())
            }) {
                self.moved()
            }
        }
    }
    fn slide(
        &mut self,
        engine: &mut UiEngine,
        contact: &Pointer,
        x: f32,
        y: f32,
        commit: bool,
    ) -> bool {
        let Some(t) = &contact.target else {
            return false;
        };
        // The timeline owns this sequence. Drawing its preview replaces the
        // LIM node itself. Keep the starting transform until release or cancel.
        let scrub = contact.scrub;
        let mapping = &contact.mapping;
        if t.slider.is_none() && !scrub {
            return false;
        }
        let v = if let Some((entry, width)) = mapping {
            let Ok(point) = entry.map_point(sk::Point::new(x, y)) else {
                return true;
            };
            point.x / width.max(1.)
        } else {
            (x - t.rect.left) / t.rect.width().max(1.)
        }
        .clamp(0., 1.);
        if let Some(make) = &t.slider {
            self.dispatch(engine, make(v));
            return true;
        }
        if scrub {
            let ms = (self.player.status.duration_ms as f64 * v as f64) as u64;
            self.media.scrub = (!commit).then_some(ms);
            if commit {
                self.player.seek(ms)
            }
            self.media.show();
            self.invalidate();
            return true;
        }
        false
    }
    fn gallery_pointer(&mut self, engine: &mut UiEngine, ev: &PointerEvent) -> bool {
        use crate::gallery::{Frame, Intent};
        use lim_gestures::{PointerEventKind as Kind, PointerId, PointerSample};
        if self.screen.route.name != "image"
            || self.modal.is_some()
            || self.active_contact.is_some()
        {
            return false;
        }
        let kind = match ev.phase {
            PointerPhase::Down
                if ev.kind != PointerKind::Mouse || ev.buttons & pointer_buttons::PRIMARY != 0 =>
            {
                Kind::Down
            }
            PointerPhase::Move => Kind::Move,
            PointerPhase::Up => Kind::Up,
            PointerPhase::Cancel => Kind::Cancel,
            _ => return false,
        };
        let [x, y] = ev.position.map(|v| v as f32);
        let stage = self.scene.viewer.stage;
        let mut backdrop = false;
        if !self.scene.viewer.tracking() {
            if kind != Kind::Down || y < stage.top {
                return false;
            }
            match self
                .scene
                .hit(engine, x, y)
                .and_then(|t| self.scene.bound(&t))
            {
                Some(Action::Back) => backdrop = true,
                Some(Action::None) => {}
                _ => return false,
            }
        }
        let edge =
            x < self.gesture_insets[3].max(28.) || x > self.w - self.gesture_insets[1].max(28.);
        let sample = PointerSample {
            pointer: PointerId(ev.pointer as u32),
            kind,
            position: [x, y],
            timestamp_ns: ev.timestamp_ns,
        };
        let image = self
            .scene
            .images
            .iter()
            .rev()
            .find(|i| i.role == crate::image_view::ImageRole::Viewer)
            .and_then(|i| engine.get_slot(i.slot).ok()?.as_ref());
        let base = Frame {
            stage,
            intrinsic: [0., 0.],
        }
        .bounds(image);
        self.mouse = (x, y);
        match self
            .scene
            .viewer
            .input(sample, base, backdrop, edge, self.reduced)
        {
            Intent::Step(delta) => self.dispatch(
                engine,
                crate::social_ui::image_step(&self.screen.route, delta),
            ),
            Intent::Dismiss => self.dispatch(engine, Action::Back),
            Intent::None => {}
        }
        self.dirty = true;
        true
    }

    pub(super) fn handle_pointer_event(
        &mut self,
        engine: &mut UiEngine,
        ev: PointerEvent,
    ) -> EventResult {
        let (x, y) = (ev.position[0] as f32, ev.position[1] as f32);
        if let PointerSignal::Scroll { delta, unit } = ev.signal {
            self.mouse = (x, y);
            let dy = match unit {
                ScrollUnit::Line => delta[1] as f32 * 48.0,
                ScrollUnit::Page => delta[1] as f32 * self.h * 0.8,
                ScrollUnit::LogicalPixel | ScrollUnit::PhysicalPixel => delta[1] as f32,
            };
            if dy != 0.0 {
                self.wheel(engine, dy);
                return EventResult::HANDLED_REDRAW;
            }
            return EventResult::IGNORED;
        }
        if self.gallery_pointer(engine, &ev) {
            return EventResult::HANDLED_REDRAW;
        }
        let contact = (ev.device, ev.contact);
        match ev.phase {
            PointerPhase::Down => {
                if (ev.buttons & pointer_buttons::BACK) != 0 {
                    let handled = self.key(engine, Key::Back);
                    return EventResult {
                        handled,
                        needs_redraw: handled || self.dirty,
                    };
                }
                if ev.kind == PointerKind::Mouse && ev.buttons & pointer_buttons::SECONDARY != 0 {
                    if self.modal.is_none()
                        && self.active_contact.is_none()
                        && let Some(target) = self.scene.hit(engine, x, y)
                        && let Some(action) =
                            self.scene.context_actions.get(&target.binding_id).cloned()
                    {
                        self.mouse = (x, y);
                        self.dispatch(engine, action);
                        return EventResult::HANDLED_REDRAW;
                    }
                    return EventResult::IGNORED;
                }
                if ev.kind == PointerKind::Mouse && (ev.buttons & pointer_buttons::PRIMARY) == 0 {
                    return EventResult::IGNORED;
                }
                if self.active_contact.is_some() {
                    return EventResult::IGNORED;
                }
                self.active_contact = Some(contact);
                self.pointer_down_at(engine, x, y, ev.timestamp_ns);
                EventResult::HANDLED_REDRAW
            }
            PointerPhase::Move => {
                if self.active_contact == Some(contact) {
                    self.pointer_move(engine, x, y);
                    self.poll_context_sample(engine, &ev);
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Hover => {
                if self.active_contact.is_none() && ev.kind.supports_hover() {
                    let was_dirty = self.dirty;
                    self.pointer_move(engine, x, y);
                    EventResult {
                        handled: true,
                        needs_redraw: self.dirty || was_dirty,
                    }
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Up => {
                if self.active_contact == Some(contact) {
                    self.active_contact = None;
                    self.poll_context_sample(engine, &ev);
                    self.pointer_up(engine, x, y);
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Cancel => {
                if self.active_contact == Some(contact) {
                    self.active_contact = None;
                    self.pointer_cancel(engine);
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Remove => {
                if self.active_contact == Some(contact) {
                    self.active_contact = None;
                    self.pointer_cancel(engine);
                    EventResult::HANDLED_REDRAW
                } else if ev.kind == PointerKind::Mouse && self.active_contact.is_none() {
                    let had_hover = self.hover.take().is_some();
                    self.mouse = (-1., -1.);
                    if had_hover {
                        self.dirty = true;
                        EventResult::REDRAW
                    } else {
                        EventResult::IGNORED
                    }
                } else {
                    EventResult::IGNORED
                }
            }
            _ => EventResult::IGNORED,
        }
    }
    #[cfg(test)]
    pub fn pointer_down(&mut self, engine: &mut UiEngine, x: f32, y: f32) {
        self.pointer_down_at(engine, x, y, 0);
    }
    fn pointer_down_at(&mut self, engine: &mut UiEngine, x: f32, y: f32, down_ns: u64) {
        self.pointer_cancel(engine);
        self.mouse = (x, y);
        self.focus = None;
        let Some(hit) = self
            .scene
            .route(engine, Contact::touch_down(0, sk::Point::new(x, y)))
        else {
            return;
        };
        let target = hit
            .hit_path
            .iter()
            .rev()
            .find(|id| self.scene.actions.contains_key(id))
            .copied()
            .and_then(|node| self.scene.target(engine, node))
            .or_else(|| self.scene.hit(engine, x, y));
        // Keep the sequence-start transform even if a scrub redraws the
        // controls. Re-reading moving screen bounds would move the thumb.
        let mapping = target.as_ref().and_then(|target| {
            let entry = hit
                .initial_hit
                .as_ref()?
                .entries
                .iter()
                .find(|e| e.target == target.binding_id)?;
            Some((
                entry.clone(),
                engine.layout(target.binding_id).ok()?.size.width,
            ))
        });
        let lane = |horizontal| {
            hit.hit_path.iter().rev().find_map(|node| {
                self.scene.lanes.iter().find_map(|(&id, l)| {
                    (l.node == *node && l.horizontal == horizontal && self.allowed_lane(id))
                        .then_some(id)
                })
            })
        };
        let vertical = lane(false);
        let horizontal = lane(true);
        let [g_top, g_right, g_bottom, g_left] = self.gesture_insets;
        let edge = if self.coarse {
            EdgeZone {
                top: g_top > 0. && y < g_top,
                right: g_right > 0. && x > self.w - g_right,
                bottom: g_bottom > 0. && y > self.h - g_bottom,
                left: g_left > 0. && x < g_left,
            }
        } else {
            EdgeZone::default()
        };
        let pull = match (vertical, self.screen.route.name) {
            (Some("page"), "home" | "following")
                if !edge.top
                    && !self.fetching
                    && self
                        .scene
                        .lanes
                        .get("page")
                        .is_some_and(|l| l.state.is_idle() && l.state.offset()[1] <= 0.) =>
            {
                Pull::Active { armed: false }
            }
            _ => Pull::Inactive,
        };
        let video = !self.media.locked
            && matches!(
                target.as_ref().and_then(|t| self.scene.bound(t)),
                Some(Action::Run("player.controls", _))
            )
            && self.settings["enablePlayerGestures"] != false;
        let is_scrub = target
            .as_ref()
            .is_some_and(|t| matches!(self.scene.bound(t), Some(Action::Run("player.scrub", _))));
        let is_slider = target.as_ref().is_some_and(|t| t.slider.is_some());
        // Let LIM pick the axis before writing a value. A vertical gesture
        // starting on a parameter should scroll its containing pane, and a
        // touch inside a system gesture strip must prove it is not an edge swipe.
        let defer_slider = (self.coarse && vertical.is_some() && is_slider)
            || (edge.any() && (is_slider || is_scrub));
        if self.modal.is_none()
            && crate::chrome::primary(&self.screen.route)
            && let Some(target) = &target
        {
            self.navigation.down(target.binding_id, x, y);
        }
        let side_left = g_left.max(28.);
        let side_right = g_right.max(28.);
        let now = crate::motion::now();
        let context = target
            .as_ref()
            .filter(|_| !edge.any() && self.modal.is_none())
            .and_then(|t| self.scene.context_actions.get(&t.binding_id))
            .cloned();
        let pointer = Pointer {
            scope: InputScope::current(self),
            scrub: is_scrub,
            start: (x, y),
            last: (x, y),
            at: now,
            gesture: gesture::Gesture::down(x, y, now, (video || context.is_some()) && !edge.any()),
            context,
            down_ns,
            target: target.clone(),
            mapping,
            defer_slider,
            vertical,
            horizontal,
            lane: None,
            pull,
            edge,
            edge_blocked: false,
            video,
            video_active: false,
            mini: (self.modal.is_none()
                && x >= side_left
                && x <= self.w - side_right
                && self.media.playing()
                && !self.in_stage()
                && self.overlays.mini_visible()
                && matches!(
                    target.as_ref().and_then(|t| self.scene.bound(t)),
                    Some(Action::Go(Route { name: "player", .. }))
                ))
            .then_some(false),
            boost: None,
            time: self.player.status.position_ms,
            volume: self.player.status.volume,
            start_brightness: self.media.brightness,
            mutated_volume: false,
            mutated_brightness: false,
        };
        if !defer_slider {
            self.slide(engine, &pointer, x, y, false);
        }
        self.pointer = Some(pointer);
        self.hover = target;
        self.dirty = true;
    }
    pub fn pointer_move(&mut self, engine: &mut UiEngine, x: f32, y: f32) {
        if self
            .pointer
            .as_ref()
            .is_some_and(|p| p.scope != InputScope::current(self))
        {
            self.pointer_cancel(engine);
            return;
        }
        self.mouse = (x, y);
        let Some(mut p) = self.pointer.take() else {
            let target = self.scene.hit(engine, x, y);
            if self.hover.as_ref().map(|t| t.binding_id) != target.as_ref().map(|t| t.binding_id) {
                let picker = self.screen.route.name == "favorites"
                    && (!s(&self.screen.route.params["pick"]).is_empty()
                        || self.screen.route.params["srcFolderId"]
                            .as_u64()
                            .unwrap_or(0)
                            > 0);
                let tile = |t: &Target| match self.scene.bound(t).unwrap_or(&Action::None) {
                    Action::Run("ui.tile" | "history.articleNotice", _) => true,
                    Action::Run("ui.params", _) if picker => true,
                    Action::Menu(_) => {
                        matches!(
                            self.screen.route.name,
                            "history"
                                | "favorites"
                                | "downloads"
                                | "later"
                                | "messages"
                                | "home"
                                | "ranking"
                                | "search"
                        ) || t.rect.width() > 44.
                            || t.rect.height() > 44.
                    }
                    Action::Go(Route {
                        name: "space" | "live" | "dynamic",
                        ..
                    }) => true,
                    Action::Go(Route { name: "detail", .. }) => {
                        matches!(
                            self.screen.route.name,
                            "search" | "favorites" | "history" | "later" | "collection"
                        )
                    }
                    _ => false,
                };
                if !self.coarse
                    && self.modal.is_none()
                    && (target.as_ref().is_some_and(tile) || self.hover.as_ref().is_some_and(tile))
                {
                    self.invalidate()
                }
                self.hover = target;
                self.dirty = true
            }
            if self.in_stage()
                && self.media.rect.is_some_and(|[a, b, w, h]| {
                    Rect::from_xywh(a, b, w, h).contains(sk::Point::new(x, y))
                })
                && !self.coarse
            {
                if !self.media.visible {
                    self.invalidate()
                }
                self.media.show();
            }
            return;
        };
        let now = crate::motion::now();
        self.scene
            .route(engine, Contact::touch_move(0, sk::Point::new(x, y)));
        if p.edge_blocked {
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        let (dx, dy) = (x - p.start.0, y - p.start.1);
        if self.navigation.tracking() {
            let axis = p.gesture.moved(x, y, now);
            if axis.is_some_and(|a| p.edge.inward(a, dx, dy)) {
                p.edge_blocked = true;
                self.navigation.cancel();
                self.dirty = true;
                p.last = (x, y);
                p.at = now;
                self.pointer = Some(p);
                return;
            }
            self.navigation.drag(x, y);
            self.dirty = true;
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        if !p.defer_slider && self.slide(engine, &p, x, y, false) {
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        let first = p.gesture.axis().is_none();
        let axis = p.gesture.moved(x, y, now);
        if first && axis.is_some_and(|a| p.edge.inward(a, dx, dy)) {
            p.edge_blocked = true;
            p.pull = Pull::Inactive;
            if p.mini == Some(true) {
                self.overlays.mini_drag(0.);
            }
            p.mini = None;
            p.last = (x, y);
            p.at = now;
            self.dirty = true;
            self.pointer = Some(p);
            return;
        }
        if let Some(locked) = &mut p.mini {
            // Wait for intent on the metadata strip. Keep system back edges,
            // transport buttons and the dormant queue preview independent.
            if !*locked && dx.hypot(dy) >= 10. {
                if dx.abs() > 1.5 * dy.abs() && axis == Some(gesture::Axis::Horizontal) {
                    *locked = true;
                } else {
                    p.mini = None;
                }
            }
            if p.mini == Some(true) {
                if !self.reduced {
                    self.overlays.mini_drag((dx * 0.4).round().clamp(-36., 36.));
                }
                self.dirty = true;
                p.last = (x, y);
                p.at = now;
                self.pointer = Some(p);
                return;
            }
        }
        if p.defer_slider && axis == Some(gesture::Axis::Horizontal) && p.target.is_some() {
            self.slide(engine, &p, x, y, false);
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        if first
            && let Some(axis) = axis
            && !p.video
        {
            p.lane = if axis == gesture::Axis::Horizontal {
                p.horizontal
            } else {
                p.vertical
            };
            if let Some(id) = p.lane {
                self.scene.scroll(engine, id, |s| {
                    s.begin_drag();
                    Ok(())
                });
                if id == "page" && self.editor.active && self.modal.is_none() {
                    self.blur()
                }
            }
        }
        if let Some(axis) = axis
            && p.video
            && !self.media.locked
        {
            let threshold = if self.coarse { VIDEO_GESTURE_SLOP } else { 0. };
            if !p.video_active && dx.hypot(dy) >= threshold {
                p.video_active = true;
            }
            if p.video_active {
                let [left, _, width, height] = self.media.rect.unwrap_or([0., 0., self.w, self.h]);
                if axis == gesture::Axis::Horizontal {
                    if !self.player.status.live {
                        let ms = (p.time as f64 + dx as f64 / width as f64 * 120000.)
                            .clamp(0., self.player.status.duration_ms as f64)
                            as u64;
                        self.media.scrub = Some(ms);
                        self.media.gesture = json!({
                            "mode": "seek",
                            "targetMs": ms,
                            "deltaMs": ms as i64 - p.time as i64
                        });
                        self.invalidate();
                    }
                } else if self.fullscreen() {
                    if p.start.0 > left + width * 0.5 {
                        let v = (p.volume - dy / height).clamp(0., 1.);
                        self.player.set_volume(v);
                        p.mutated_volume = true;
                        self.media.gesture = json!({"mode":"volume","value":v});
                    } else {
                        self.media.brightness = (p.start_brightness - dy / height).clamp(0.1, 1.);
                        p.mutated_brightness = true;
                        self.media.gesture =
                            json!({"mode":"brightness","value":self.media.brightness});
                    }
                    self.invalidate();
                }
            }
        } else if let Some(id) = p.lane {
            let dt = now
                .saturating_duration_since(p.at)
                .as_secs_f32()
                .clamp(0.005, 0.1);
            self.scene.scroll(engine, id, |s| {
                if s.is_dragging() {
                    let scroll_y = if id == "page" {
                        p.page_drag_y(y, s.offset()[1] <= 0.)
                    } else {
                        p.last.1 - y
                    };
                    s.drag_by([p.last.0 - x, scroll_y], dt)?;
                }
                Ok(())
            });
            self.moved()
        }
        p.last = (x, y);
        p.at = now;
        self.pointer = Some(p)
    }
    pub fn pointer_up(&mut self, engine: &mut UiEngine, x: f32, y: f32) {
        if self
            .pointer
            .as_ref()
            .is_some_and(|p| p.scope != InputScope::current(self))
        {
            self.pointer_cancel(engine);
            return;
        }
        let Some(mut p) = self.pointer.take() else {
            return;
        };
        let end = p.gesture.up(x, y, crate::motion::now());
        self.scene
            .route(engine, Contact::touch_up(0, sk::Point::new(x, y)));
        self.mouse = (x, y);
        self.dirty = true;
        if p.edge_blocked {
            return;
        }
        if self.navigation.tracking() {
            self.hover = None;
            if self.modal.is_some() || !crate::chrome::primary(&self.screen.route) {
                self.navigation.cancel();
                return;
            }
            let route = self.navigation.release(
                x,
                y,
                end == gesture::End::Tap,
                matches!(end, gesture::End::Drag(_)),
            );
            if let Some(route) = route {
                self.dispatch(engine, Action::Go(route));
            }
            return;
        }
        if p.mini == Some(true) {
            self.overlays.mini_drag(0.);
            let dx = x - p.start.0;
            if end == gesture::End::Drag(gesture::Axis::Horizontal)
                && dx.abs() >= 48.
                && dx.abs() > 1.5 * (y - p.start.1).abs()
                && self.modal.is_none()
                && self.media.playing()
                && !self.in_stage()
            {
                if dx < 0. && self.queue.can_next() {
                    self.dispatch(engine, run("player.next"));
                } else if dx > 0. && self.queue.can_prev() {
                    self.dispatch(engine, run("player.prev"));
                }
            }
            return;
        }
        if let Some(speed) = p.boost {
            self.player.set_speed(speed);
            self.media.boost = false;
            self.invalidate();
            return;
        }
        let mut refresh = false;
        if let Some(lane) = p.lane {
            self.scene.scroll(engine, lane, |s| {
                if s.is_dragging() {
                    // Up may carry a final reversal that had no Move sample.
                    refresh = p.pull.armed()
                        && match p.pull {
                            Pull::Active { .. } => {
                                s.offset()[1] <= 0. && y - p.start.1 > PULL_CANCEL
                            }
                            Pull::Inactive => false,
                        };
                    s.end_drag()?;
                }
                Ok(())
            });
            self.moved();
        }
        if refresh
            && end == gesture::End::Drag(gesture::Axis::Vertical)
            && !self.fetching
            && self.modal.is_none()
        {
            self.refresh_page()
        }
        if p.defer_slider {
            if matches!(
                end,
                gesture::End::Tap | gesture::End::Drag(gesture::Axis::Horizontal)
            ) {
                self.slide(engine, &p, x, y, true);
            }
            return;
        }
        if let gesture::End::Drag(_) = end {
            if let Some(ms) = self.media.scrub.take() {
                self.player.seek(ms)
            }
            if p.video {
                self.media.gesture = Value::Null;
                self.invalidate()
            }
            return;
        }
        if self.slide(engine, &p, x, y, true) {
            return;
        }
        if end != gesture::End::Tap {
            return;
        }
        if let Some(t) = p.target {
            if !t.rect.contains(sk::Point::new(x, y)) {
                return;
            }
            if let Some(current) = self.scene.hit(engine, x, y)
                && current.same_item(&t)
                && let Some(action) = self.scene.bound(&current).cloned()
            {
                self.dispatch(engine, action)
            }
        } else if self.editor.active && self.modal.is_none() {
            self.blur()
        }
    }
    pub fn pointer_cancel(&mut self, engine: &mut UiEngine) {
        if self.scene.viewer.tracking() {
            self.scene.viewer.cancel(self.reduced);
        }
        self.navigation.cancel();
        if let Some(mut p) = self.pointer.take() {
            self.scene.route(engine, Contact::Cancel { pointer_id: 0 });
            p.gesture.cancel();
            if p.mini == Some(true) {
                self.overlays.mini_drag(0.);
            }
            if let Some(lane) = p.lane {
                self.scene.scroll(engine, lane, |s| {
                    s.cancel();
                    Ok(())
                });
            }
            if let Some(v) = p.boost {
                self.player.set_speed(v)
            }
            let rollback = p.mutated_volume
                || p.mutated_brightness
                || self.media.boost
                || self.media.scrub.is_some()
                || !self.media.gesture.is_null();
            if p.mutated_volume {
                self.player.set_volume(p.volume);
            }
            if p.mutated_brightness {
                self.media.brightness = p.start_brightness;
            }
            self.media.boost = false;
            self.media.gesture = Value::Null;
            self.media.scrub = None;
            if rollback {
                self.invalidate();
            } else {
                self.dirty = true;
            }
        }
    }
    pub(super) fn pointer_hold_deadline(&self) -> Option<Instant> {
        let p = self.pointer.as_ref()?;
        if p.context.is_some() {
            return p.gesture.hold_deadline();
        }
        if p.video
            && !self.media.locked
            && !p.edge.any()
            && !p.edge_blocked
            && p.boost.is_none()
            && !self.player.status.live
            && !self.player.status.paused
            && p.gesture.axis().is_none()
        {
            p.gesture.hold_deadline()
        } else {
            None
        }
    }
    // Input can arrive in a batch before a scheduled wakeup. Advance the same
    // arena with contact-relative time, independent of the render clock's epoch.
    fn poll_context_sample(&mut self, engine: &mut UiEngine, ev: &PointerEvent) {
        let Some(p) = self.pointer.as_mut().filter(|p| p.context.is_some()) else {
            return;
        };
        if ev.phase == PointerPhase::Up && p.gesture.hold_deadline().is_some() {
            // A coalesced release may be the first sample outside the tap slop.
            let [x, y] = ev.position.map(|v| v as f32);
            if (x, y) != p.last {
                p.gesture.moved(x, y, crate::motion::now());
            }
        }
        if p.gesture
            .tick_elapsed(ev.timestamp_ns.saturating_sub(p.down_ns))
        {
            self.open_context(engine);
        }
    }

    fn open_context(&mut self, engine: &mut UiEngine) {
        if self
            .pointer
            .as_ref()
            .is_some_and(|p| p.scope != InputScope::current(self))
        {
            self.pointer_cancel(engine);
            return;
        }
        let Some(p) = &mut self.pointer else { return };
        let Some(action) = p.context.take() else {
            return;
        };
        let (x, y) = p.start;
        let still_here = self.modal.is_none()
            && self.scene.hit(engine, x, y).is_some_and(|t| {
                p.target.as_ref().is_some_and(|down| down.same_item(&t))
                    && self.scene.context_actions.get(&t.binding_id) == Some(&action)
            });
        self.pointer_cancel(engine);
        if still_here {
            self.dispatch(engine, action);
        }
    }

    pub(super) fn poll_input(&mut self, engine: &mut UiEngine, now: Instant) {
        if let Some(p) = &mut self.pointer
            && p.context.is_some()
            && p.gesture.tick(now)
        {
            self.open_context(engine);
        }
        if let Some(p) = &mut self.pointer
            && p.video
            && !self.media.locked
            && !p.edge.any()
            && !p.edge_blocked
            && p.boost.is_none()
            && !self.player.status.live
            && !self.player.status.paused
            && p.gesture.tick(now)
        {
            p.boost = Some(self.player.status.speed);
            self.player.set_speed(2.);
            self.media.boost = true;
            self.invalidate()
        }
        if self.suggest_at.is_some_and(|at| at <= now) {
            self.suggest_at = None;
            self.program_event(
                json!({"type":"due","page":self.generation,"text":self.editor.text,
                "focused":self.editor.active && self.modal.is_none() && !self.editor.composing}),
            );
        }
    }
}
