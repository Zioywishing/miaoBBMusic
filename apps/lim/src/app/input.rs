use super::*;
use lim_input_router::{HitTestEntry, PointerEvent as Contact};
use skia_safe::Contains;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    #[cfg(any(test, target_os = "android"))]
    pub document: lim_text_input::TextEditingController,
    pub active: bool,
    pub composing: bool,
    pub all: bool,
    pub text: String,
    pub preedit: String,
    pub cursor: usize,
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
pub(super) struct Pointer {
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
    video: bool,
    mini: Option<bool>,
    boost: Option<f64>,
    time: u64,
    volume: f32,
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
    pub(super) fn reset_input(&mut self) {
        self.close_input_session();
        self.drawer_parent = None;
        self.modal = None;
        self.popup.cancel();
        self.pointer_cancel();
        self.focus = None;
        self.hover = None;
        self.suggest_at = None;
        self.pull = 0.;
        self.editor = Editor::from_route(&self.screen.route);
        self.pip = false;
        self.media.fullscreen = false;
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
    pub(super) fn close_input_session(&mut self) {
        #[cfg(any(test, target_os = "android"))]
        self.ime.close(lim_input::ImeCloseReason::AppClosed);
        self.editor.composing = false;
    }
    pub(super) fn blur(&mut self) {
        self.close_input_session();
        self.editor.active = false;
        self.editor.preedit.clear();
        self.editor.all = false;
        self.suggest_at = None;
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
        self.hover
            .as_ref()
            .is_some_and(|h| h.action != Action::None || h.slider.is_some())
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
        if !self.editor.active {
            return;
        }
        let edit = &mut self.editor;
        if edit.all {
            edit.text.clear();
            edit.cursor = 0;
            edit.all = false;
        }
        let input: String = t
            .chars()
            .filter(|c| !c.is_control() || (*c == '\n' && self.modal.is_some()))
            .take(65536)
            .collect();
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
            self.suggest_at = (!self.editor.composing
                && !self.editor.text.trim().is_empty()
                && !crate::search_ui::is_jump(&self.editor.text))
            .then(|| Instant::now() + Duration::from_millis(200));
        }
        self.invalidate()
    }
    pub(super) fn submit(&mut self) {
        let action = match self.modal.take() {
            Some(Modal::Confirm(_, a)) => a,
            Some(Modal::Input(_, mut a)) => {
                fill_input(&mut a, &self.editor.text);
                a
            }
            None if self.screen.route.name == "search" => {
                crate::search_ui::submit(&self.screen.route, &self.editor.text)
            }
            other => {
                self.modal = other;
                return;
            }
        };
        self.dismiss();
        self.dispatch(action)
    }
    pub fn key(&mut self, key: Key) -> bool {
        if matches!(key, Key::Back | Key::Escape) {
            return self.back();
        }
        if self.editor.active {
            let e = &mut self.editor;
            match key {
                Key::SelectAll => e.all = true,
                Key::Enter => {
                    self.submit();
                    return true;
                }
                Key::Backspace | Key::Delete => {
                    if e.all {
                        e.text.clear();
                        e.cursor = 0;
                        e.all = false
                    } else if key == Key::Backspace {
                        let n = e.before();
                        e.text.replace_range(n..e.cursor, "");
                        e.cursor = n;
                    } else {
                        e.text.replace_range(e.cursor..e.after(), "")
                    }
                    self.edited();
                    return true;
                }
                Key::Left => {
                    e.cursor = if e.all { 0 } else { e.before() };
                    e.all = false
                }
                Key::Right => {
                    e.cursor = if e.all { e.text.len() } else { e.after() };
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
                        .and_then(|i| self.scene.target(self.scene.order[i]))
                    {
                        let y = t.rect.center_y();
                        if y < 62. || y > self.h - 60. {
                            self.wheel(y - self.h / 2.)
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
                    self.dispatch(a)
                }
            }
            Key::Enter if self.modal.is_some() => self.submit(),
            Key::Search => {
                if self.screen.route.name != "search" {
                    self.navigate(Route::root("search"), false)
                }
                self.focus_search()
            }
            Key::Refresh => self.dispatch(Action::Refresh),
            Key::Fullscreen => self.set_fullscreen(!self.fullscreen()),
            Key::Space if self.media.playing() => self.dispatch(run("player.toggle")),
            Key::Left | Key::Right if self.in_stage() => self.dispatch(run(if key == Key::Left {
                "player.rewind"
            } else {
                "player.forward"
            })),
            Key::Up | Key::Down if self.in_stage() => self.dispatch(Action::Run(
                "player.volume",
                json!(
                    (self.player.status.volume + if key == Key::Up { 0.05 } else { -0.05 })
                        .clamp(0., 1.)
                ),
            )),
            Key::Up => self.wheel(-52.),
            Key::Down => self.wheel(52.),
            Key::Home => self.wheel(-1e7),
            Key::End => self.wheel(1e7),
            Key::PageUp => self.wheel(-self.h * 0.8),
            Key::PageDown | Key::Space => self.wheel(self.h * 0.8),
            _ => return false,
        }
        true
    }
    fn allowed_lane(&self, id: &str) -> bool {
        match &self.modal {
            Some(Modal::Menu(..)) => id == "action.menu",
            Some(Modal::Drawer(_)) => id == "drawer" || id.starts_with("drawer-"),
            Some(_) => false,
            None => true,
        }
    }
    pub fn wheel(&mut self, dy: f32) {
        let (x, y) = self.mouse;
        let Some(hit) = self.scene.route(Contact::hover(1, sk::Point::new(x, y))) else {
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
            if self.scene.scroll(id, |state| {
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
        t: &Target,
        mapping: &Option<(HitTestEntry, f32)>,
        x: f32,
        y: f32,
        commit: bool,
    ) -> bool {
        if t.slider.is_none() && !matches!(t.action, Action::Run("player.scrub", _)) {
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
            self.dispatch(make(v));
            return true;
        }
        if matches!(t.action, Action::Run("player.scrub", _)) {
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
    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.pointer_cancel();
        self.mouse = (x, y);
        self.focus = None;
        let Some(hit) = self
            .scene
            .route(Contact::touch_down(0, sk::Point::new(x, y)))
        else {
            return;
        };
        let target = hit
            .hit_path
            .iter()
            .rev()
            .find(|id| self.scene.actions.contains_key(id))
            .copied()
            .and_then(|node| self.scene.target(node))
            .or_else(|| self.scene.hit(x, y));
        // Keep the sequence-start transform even if a scrub redraws the
        // controls. Re-reading moving screen bounds would move the thumb.
        let mapping = target.as_ref().and_then(|target| {
            let entry = hit
                .initial_hit
                .as_ref()?
                .entries
                .iter()
                .find(|e| e.target == target.node)?;
            Some((
                entry.clone(),
                self.scene.engine.layout(target.node).ok()?.size.width,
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
        let video = matches!(
            target.as_ref().map(|t| &t.action),
            Some(Action::Run("player.controls", _))
        ) && self.settings["enablePlayerGestures"] != false;
        // Let LIM pick the axis before writing a value. A vertical gesture
        // starting on a parameter should scroll its containing pane.
        let defer_slider = self.coarse
            && vertical.is_some()
            && target.as_ref().is_some_and(|t| t.slider.is_some());
        if !defer_slider && let Some(t) = &target {
            self.slide(t, &mapping, x, y, false);
        }
        let now = Instant::now();
        self.pointer = Some(Pointer {
            start: (x, y),
            last: (x, y),
            at: now,
            gesture: gesture::Gesture::down(x, y, now, video),
            target: target.clone(),
            mapping,
            defer_slider,
            vertical,
            horizontal,
            lane: None,
            video,
            mini: (self.modal.is_none()
                && x >= 28.
                && x <= self.w - 28.
                && self.media.playing()
                && !self.in_stage()
                && self.overlays.mini_visible()
                && matches!(
                    target.as_ref().map(|t| &t.action),
                    Some(Action::Go(Route { name: "player", .. }))
                ))
            .then_some(false),
            boost: None,
            time: self.player.status.position_ms,
            volume: self.player.status.volume,
        });
        self.hover = target;
        self.dirty = true;
    }
    pub fn pointer_move(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        let Some(mut p) = self.pointer.take() else {
            let target = self.scene.hit(x, y);
            if self.hover.as_ref().map(|t| t.node) != target.as_ref().map(|t| t.node) {
                let tile = |t: &Target| {
                    matches!(
                        &t.action,
                        Action::Run("ui.tile", _)
                            | Action::Menu(_)
                            | Action::Go(Route {
                                name: "detail" | "space",
                                ..
                            })
                    )
                };
                if !self.coarse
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
        self.scene
            .route(Contact::touch_move(0, sk::Point::new(x, y)));
        let (dx, dy) = (x - p.start.0, y - p.start.1);
        if !p.defer_slider
            && let Some(t) = &p.target
            && self.slide(t, &p.mapping, x, y, false)
        {
            self.pointer = Some(p);
            return;
        }
        let first = p.gesture.axis().is_none();
        let axis = p.gesture.moved(x, y, Instant::now());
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
                self.pointer = Some(p);
                return;
            }
        }
        if p.defer_slider
            && axis == Some(gesture::Axis::Horizontal)
            && let Some(t) = &p.target
        {
            self.slide(t, &p.mapping, x, y, false);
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
                self.scene.scroll(id, |s| {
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
        {
            let [left, _, width, height] = self.media.rect.unwrap_or([0., 0., self.w, self.h]);
            if axis == gesture::Axis::Horizontal && !self.player.status.live {
                let ms = (p.time as f64 + dx as f64 / width as f64 * 120000.)
                    .clamp(0., self.player.status.duration_ms as f64)
                    as u64;
                self.media.scrub = Some(ms);
                self.media.gesture =
                    json!({"mode":"seek","targetMs":ms,"deltaMs":ms as i64-p.time as i64});
            } else if p.start.0 > left + width * 0.5 {
                let v = (p.volume - dy / height).clamp(0., 1.);
                self.player.set_volume(v);
                self.media.gesture = json!({"mode":"volume","value":v});
            } else {
                self.media.brightness =
                    (self.media.brightness + (p.last.1 - y) / height).clamp(0.1, 1.);
                self.media.gesture = json!({"mode":"brightness","value":self.media.brightness});
            }
            self.invalidate()
        } else if let Some(id) = p.lane {
            let dt = p.at.elapsed().as_secs_f32().clamp(0.005, 0.1);
            if id == "page"
                && self
                    .scene
                    .lanes
                    .get(id)
                    .is_some_and(|l| l.state.offset()[1] <= 0.)
                && matches!(self.screen.route.name, "home" | "following")
            {
                self.pull = (dy * 0.45).clamp(0., 84.);
            }
            self.scene.scroll(id, |s| {
                if s.is_dragging() {
                    s.drag_by([p.last.0 - x, p.last.1 - y], dt)?;
                }
                Ok(())
            });
            self.moved()
        }
        p.last = (x, y);
        p.at = Instant::now();
        self.pointer = Some(p)
    }
    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let Some(mut p) = self.pointer.take() else {
            return;
        };
        let end = p.gesture.up(x, y, Instant::now());
        self.scene.route(Contact::touch_up(0, sk::Point::new(x, y)));
        self.mouse = (x, y);
        self.dirty = true;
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
                    self.dispatch(run("player.next"));
                } else if dx > 0. && self.queue.can_prev() {
                    self.dispatch(run("player.prev"));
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
        if let Some(lane) = p.lane {
            self.scene.scroll(lane, |s| {
                if s.is_dragging() {
                    s.end_drag()?;
                }
                Ok(())
            });
            self.moved();
        }
        if self.pull > 48. && !self.fetching {
            self.refresh_page()
        }
        self.pull = 0.;
        if p.defer_slider {
            if matches!(
                end,
                gesture::End::Tap | gesture::End::Drag(gesture::Axis::Horizontal)
            ) && let Some(t) = &p.target
            {
                self.slide(t, &p.mapping, x, y, true);
            }
            return;
        }
        if let gesture::End::Drag(_) = end {
            if self.modal.is_none()
                && self.screen.route.name == "image"
                && self.screen.route.params["zoomed"] != true
                && p.start.0 >= 28.
                && p.start.0 <= self.w - 28.
            {
                let dx = x - p.start.0;
                if dx.abs() >= 48. && dx.abs() > 1.3 * (y - p.start.1).abs() {
                    self.dispatch(crate::social_ui::image_step(
                        &self.screen.route,
                        if dx < 0. { 1 } else { -1 },
                    ));
                }
            }
            if let Some(ms) = self.media.scrub.take() {
                self.player.seek(ms)
            }
            if p.video {
                self.media.gesture = Value::Null;
                self.invalidate()
            }
            return;
        }
        if let Some(t) = &p.target
            && self.slide(t, &p.mapping, x, y, true)
        {
            return;
        }
        if end != gesture::End::Tap {
            return;
        }
        if let Some(t) = p.target {
            if !t.rect.contains(sk::Point::new(x, y)) {
                return;
            }
            if self.scene.hit(x, y).is_some_and(|v| v.action == t.action) {
                self.dispatch(t.action)
            }
        } else if self.editor.active && self.modal.is_none() {
            self.blur()
        }
    }
    pub fn pointer_cancel(&mut self) {
        if let Some(mut p) = self.pointer.take() {
            self.scene.route(Contact::Cancel { pointer_id: 0 });
            p.gesture.cancel();
            if p.mini == Some(true) {
                self.overlays.mini_drag(0.);
            }
            if let Some(lane) = p.lane {
                self.scene.scroll(lane, |s| {
                    s.cancel();
                    Ok(())
                });
            }
            if let Some(v) = p.boost {
                self.player.set_speed(v)
            }
            self.media.boost = false;
            self.media.gesture = Value::Null;
            self.media.scrub = None;
            self.pull = 0.;
            self.dirty = true;
        }
    }
    pub(super) fn poll_input(&mut self, now: Instant) {
        if let Some(p) = &mut self.pointer
            && p.video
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
            if !self.editor.active || self.modal.is_some() || self.editor.composing {
                return;
            }
            let (host, tx, id, text) = (
                self.host.clone(),
                self.tx.clone(),
                self.generation,
                self.editor.text.clone(),
            );
            self.runtime.spawn(async move {
                if let Ok(v) = call(&host, "search.suggest", json!({"term":text})).await {
                    let _ = tx.send(Event::Suggested(id, text, v["items"].clone()));
                }
            });
        }
    }
}
