//! Normalizes platform keys and executes the application keyboard effects.
use super::*;
use lim_host::EventResult;
use lim_input::{KeyEvent, KeyPhase, LogicalKey, Modifiers};
use lim_ui_core::UiEngine;

/// Vendor logical keys for platform media/browser/clipboard keys outside `lim_input`'s core table.
pub mod vendor_keys {
    use lim_input::LogicalKey;

    const TAG: u8 = b'M';

    pub const BROWSER_BACK: LogicalKey = LogicalKey::from_platform_unknown(TAG, 1);
    pub const BROWSER_SEARCH: LogicalKey = LogicalKey::from_platform_unknown(TAG, 2);
    pub const BROWSER_REFRESH: LogicalKey = LogicalKey::from_platform_unknown(TAG, 3);
    pub const MEDIA_PLAY_PAUSE: LogicalKey = LogicalKey::from_platform_unknown(TAG, 4);
    pub const COPY: LogicalKey = LogicalKey::from_platform_unknown(TAG, 5);
    pub const PASTE: LogicalKey = LogicalKey::from_platform_unknown(TAG, 6);
}

/// Per-view keyboard shortcut & palette state.
#[derive(Default)]
pub(crate) struct Shortcuts {
    pub(crate) palette: Option<u64>,
    pub(crate) palette_focus: Option<usize>,
    pub(crate) right_held: bool,
    pub(crate) restore_speed: Option<f64>,
}

type PlayerOperation = &'static str;
fn player_operation<'de, D: serde::Deserializer<'de>>(d: D) -> Result<PlayerOperation, D::Error> {
    use serde::Deserialize;
    let key = String::deserialize(d)?;
    [
        "player.toggle",
        "player.pip",
        "player.volume",
        "player.danmaku",
        "player.subtitles",
        "player.screenshot",
        "queue.loopA",
        "queue.loopB",
        "queue.loopClear",
        "player.next",
        "player.prev",
    ]
    .into_iter()
    .find(|item| *item == key)
    .ok_or_else(|| serde::de::Error::custom("unknown player shortcut"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(crate) enum Shortcut {
    Key(Key),
    Palette,
    Help,
    Pip,
    RefreshList,
    Copy,
    Paste,
    MoveQueue(i8),
    Seek(i64),
    Jump(u8),
    StepRate(i8),
    Player(#[serde(deserialize_with = "player_operation")] PlayerOperation),
}

fn binding(
    vm: &crate::bindings::Program,
    key: LogicalKey,
    mods: Modifiers,
    editing: bool,
    shortcuts: bool,
) -> Result<Option<Shortcut>> {
    let name = match key {
        vendor_keys::COPY => "Copy",
        vendor_keys::PASTE => "Paste",
        LogicalKey::INSERT => "Insert",
        vendor_keys::BROWSER_BACK => "Back",
        LogicalKey::ESCAPE => "Escape",
        LogicalKey::ENTER => "Enter",
        LogicalKey::SPACE | vendor_keys::MEDIA_PLAY_PAUSE => "Space",
        LogicalKey::TAB => "Tab",
        LogicalKey::BACKSPACE => "Backspace",
        LogicalKey::DELETE => "Delete",
        LogicalKey::ARROW_LEFT => "Left",
        LogicalKey::ARROW_RIGHT => "Right",
        LogicalKey::ARROW_UP => "Up",
        LogicalKey::ARROW_DOWN => "Down",
        LogicalKey::HOME => "Home",
        LogicalKey::END => "End",
        LogicalKey::PAGE_UP => "PageUp",
        LogicalKey::PAGE_DOWN => "PageDown",
        vendor_keys::BROWSER_SEARCH => "Search",
        LogicalKey::F5 | vendor_keys::BROWSER_REFRESH => "Refresh",
        LogicalKey::F11 => "Fullscreen",
        _ => "",
    };
    vm.keyboard(
        &json!({"op":"key","name":name,"ch":key.as_char().map(|c|c.to_string()).unwrap_or_default(),
     "editing":editing,"shortcuts":shortcuts,"command":mods.control()||mods.meta(),
     "shift":mods.shift(),"alt":mods.alt()}),
    )
}

#[derive(serde::Deserialize)]
enum Effect {
    Key(Key),
    Copy,
    Paste,
    Palette,
    Help,
    ClosePalette,
    Execute(usize),
    Focus(usize),
    Move {
        to: u64,
        lane: String,
    },
    Scroll {
        lane: String,
        pixels: f32,
        pages: f32,
        edge: Option<u8>,
    },
    Volume(f64),
    Speed(f64),
    Boost(f64),
    Seek(i64),
    Jump(String),
    Player(#[serde(deserialize_with = "player_operation")] PlayerOperation),
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    effect: Effect,
    #[serde(default)]
    release: bool,
    #[serde(default)]
    volume_notice: bool,
    arm: Option<bool>,
    notice: Option<String>,
    reveal: Option<String>,
}

impl Shortcuts {
    pub(crate) fn release_right(&mut self, app: &mut App) -> bool {
        self.right_held = false;
        let Some(speed) = self.restore_speed.take() else {
            return false;
        };
        // A pointer or a command may have changed speed during the hold.
        // Direct restoration also avoids dismissing a newly opened menu.
        if app.player.status.speed == 2. {
            app.player.set_speed(speed);
        }
        app.media.boost = false;
        app.invalidate();
        true
    }

    pub(crate) fn sync(&mut self, app: &mut App, engine: &mut UiEngine) {
        if self.right_held && !app.can_boost() {
            self.release_right(app);
        }
        if let Some(id) = self.palette {
            if id != app.menu_id || !matches!(app.modal, Some(Modal::Menu(..))) {
                // A mouse/touch command may have closed the palette without
                // going through the keyboard activation path.
                self.palette = None;
                self.palette_focus = None;
                if app.editor.active && !matches!(app.modal, Some(Modal::Input(..))) {
                    app.editor = Editor::from_route(&app.screen.route);
                    app.focus = None;
                    app.invalidate();
                }
            } else if app.update_commands(engine) {
                self.palette_focus = Some(1);
            }
        }
    }

    pub(crate) fn ime_position(&self, app: &App, engine: &mut UiEngine) -> (f32, f32) {
        if self.palette.is_some()
            && let Some(node) = app.scene.lanes.get("action.menu")
            && let Ok(layout) = engine.layout(node.node)
        {
            return (layout.location.x + 16., layout.location.y + 30.);
        }
        if let Some(target) = app.active_ts_text_target()
            && let Some(rect) = app.scene.bounds(engine, target.node_id)
        {
            return (rect.left, rect.bottom.min(app.h - 10.));
        }
        app.ime_position()
    }

    pub(crate) fn handle_key_event(
        &mut self,
        app: &mut App,
        engine: &mut UiEngine,
        ev: &KeyEvent,
    ) -> EventResult {
        // A release may be synthetic after focus loss or arrive while the IME
        // owns key presses. Always unwind a held Right arrow.
        if ev.phase == KeyPhase::Up {
            if ev.logical == LogicalKey::ARROW_RIGHT && self.release_right(app) {
                return EventResult::HANDLED_REDRAW;
            }
            return EventResult::IGNORED;
        }
        if ev.synthesized || app.is_composing() {
            return EventResult::IGNORED;
        }
        let repeat = ev.phase == KeyPhase::Repeat;
        let mods = ev.modifiers;
        let ctrl = mods.control() || mods.meta();
        let editing = app.wants_text();
        if app.active_ts_text_target().is_some() && !mods.alt() {
            use lim_text_input::TextEditAction;
            let direct_action = if mods.shift() && !ctrl {
                match ev.logical {
                    LogicalKey::ARROW_LEFT => Some(TextEditAction::MoveLeft { select: true }),
                    LogicalKey::ARROW_RIGHT => Some(TextEditAction::MoveRight { select: true }),
                    LogicalKey::HOME => Some(TextEditAction::MoveLineStart { select: true }),
                    LogicalKey::END => Some(TextEditAction::MoveLineEnd { select: true }),
                    _ => None,
                }
            } else if ctrl {
                match ev.logical.as_char().map(|c| c.to_ascii_lowercase()) {
                    Some('x') if !mods.shift() => Some(TextEditAction::Cut),
                    Some('z') if mods.shift() => Some(TextEditAction::Redo),
                    Some('z') => Some(TextEditAction::Undo),
                    Some('y') if !mods.shift() => Some(TextEditAction::Redo),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(action) = direct_action {
                let handled = app.apply_ts_edit_action(engine, action).unwrap_or(false);
                return EventResult {
                    handled,
                    needs_redraw: handled || app.dirty,
                };
            }
        }
        let binding = match binding(&app.scene.script.program(), ev.logical, mods, editing, true) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{error}");
                app.notify("快捷键处理失败");
                return EventResult::HANDLED_REDRAW;
            }
        };
        if let Some(binding) = binding {
            let handled = self.press(app, engine, binding, repeat);
            return EventResult {
                handled,
                needs_redraw: handled || app.dirty,
            };
        }
        if editing && !ctrl && !mods.alt() {
            // On macOS Metal, `LimMacView` forwards unhandled keyDown events
            // into `interpretKeyEvents:` when an IME session is open so both
            // ASCII and CJK composition flow through `NSTextInputClient`.
            #[cfg(all(target_os = "macos", feature = "macos-metal"))]
            if app.host_io.is_ime_open() {
                return EventResult::IGNORED;
            }
            if let Some(text) = ev.text.as_deref()
                && !text.is_empty()
                && !text.chars().any(char::is_control)
            {
                app.text_with_engine(engine, text);
                return EventResult::HANDLED_REDRAW;
            }
        }
        EventResult::IGNORED
    }

    pub(crate) fn press(
        &mut self,
        app: &mut App,
        engine: &mut UiEngine,
        binding: Shortcut,
        repeat: bool,
    ) -> bool {
        let (overlay, menu_count) = if let Some(kind) = app.scene.script.ts_overlay_kind() {
            match kind {
                crate::script::TsOverlayKind::Menu => (Some("menu"), 1),
                crate::script::TsOverlayKind::Confirm
                | crate::script::TsOverlayKind::Input
                | crate::script::TsOverlayKind::Composer => (Some("other"), 0),
            }
        } else {
            match &app.modal {
                Some(Modal::Menu(items, _)) => (Some("menu"), items.len()),
                Some(Modal::Drawer(section)) => (
                    Some(if section == "queue" {
                        "queue"
                    } else {
                        "drawer"
                    }),
                    0,
                ),
                Some(_) => (Some("other"), 0),
                None => (None, 0),
            }
        };
        let row = app
            .focus
            .and_then(|id| app.scene.actions.get(&id))
            .and_then(|a| match a {
                Action::Run("queue.play", row) => {
                    row["index"].as_u64().and_then(|v| u32::try_from(v).ok())
                }
                _ => None,
            });
        let focus_hint = if self.palette.is_some() {
            self.palette_focus
        } else {
            app.focus.map(|_| 0usize)
        };
        let status = &app.player.status;
        let event = json!({
            "op":"press","binding":binding,"repeat":repeat,"palette":self.palette.is_some(),
            "menuCount":menu_count,"focus":focus_hint,"queueRow":row,"overlay":overlay,
            "split":app.modal.as_ref().is_some_and(|m|m.split(app.fullscreen()||app.pip(),app.w,status.live)),
            "held":self.right_held,"boosting":self.restore_speed.is_some(),"canBack":app.can_back(),
            "canNext":app.queue.can_next(),"canPrev":app.queue.can_prev(),
            "showDanmaku":app.settings["showDanmaku"]==true,"showSubtitles":app.settings["showSubtitles"]==true,
            "volume":status.volume,"speed":status.speed,"duration":status.duration_ms.to_string(),
            "route":app.screen.route.name,"room":!app.screen.route.params["roomId"].is_null(),
            "busy":app.fetching||app.appending||app.mutation.is_some(),"stage":app.in_stage(),"live":status.live,
            "paused":status.paused,"ended":status.ended,"error":status.error.is_some(),"audio":status.audio_only,
            "pip":app.pip(),"editing":app.wants_text(),"modal":app.has_active_modal(),"pointer":app.pointer.is_some()
        });
        let decision = match app.scene.script.program().keyboard::<Option<Plan>>(&event) {
            Ok(Some(p)) => p,
            Ok(None) => return false,
            Err(e) => {
                eprintln!("{e}");
                app.notify("快捷键处理失败");
                return false;
            }
        };
        if decision.release {
            self.release_right(app);
        }
        if let Some(held) = decision.arm {
            self.right_held = held;
        }
        match decision.effect {
            Effect::Key(k) => {
                let handled = app.key(engine, k);
                if let Some(lane) = decision.reveal {
                    app.reveal_focus(engine, &lane);
                } else if decision.notice.is_none() {
                    return handled;
                }
            }
            Effect::Copy => {
                if app.active_ts_text_target().is_some() {
                    let _ = app.apply_ts_edit_action(engine, lim_text_input::TextEditAction::Copy);
                } else if let Some(text) = app.active_input_text() {
                    let _ = app.platform.clipboard().write_text(&text);
                }
            }
            Effect::Paste => {
                if let Ok(Some(text)) = app.platform.clipboard().read_text() {
                    if app.active_ts_text_target().is_some() {
                        let _ = app
                            .apply_ts_edit_action(engine, lim_text_input::TextEditAction::Paste(text));
                    } else {
                        app.text(&text);
                    }
                }
            }
            Effect::ClosePalette => {
                self.palette = None;
                self.palette_focus = None;
                return app.key(engine, Key::Escape);
            }
            Effect::Execute(i) => {
                self.palette = None;
                self.palette_focus = None;
                return app.execute_command(engine, i);
            }
            Effect::Focus(i) => {
                if i == 0 || i >= menu_count {
                    return false;
                }
                self.palette_focus = Some(i);
                app.focus = app.scene.order.get(i).copied();
                app.reveal_focus(engine, "action.menu");
                app.dirty = true;
            }
            Effect::Scroll {
                lane,
                pixels,
                pages,
                edge,
            } => {
                if app.scene.scroll(engine, &lane, |state| {
                    let y = match edge {
                        Some(0) => 0.,
                        Some(_) => state.max_offset()[1],
                        None => state.offset()[1] + pixels + state.viewport_size()[1] * pages,
                    };
                    state.jump_to([0., y])?;
                    Ok(())
                }) {
                    app.moved();
                }
            }
            Effect::Move { to, lane } => return app.move_focused_row(engine, to, &lane),
            Effect::Palette => {
                app.open_commands(engine);
                self.palette = Some(app.menu_id);
                self.palette_focus = Some(1);
            }
            Effect::Help => {
                app.set_pip(false);
                let items = app.help_buttons();
                app.open_shortcut_menu(engine, items);
            }
            Effect::Volume(level) => {
                app.dispatch(engine, Action::Run("player.volume", json!(level)))
            }
            Effect::Speed(speed) => app.dispatch(engine, Action::Run("player.speed", json!(speed))),
            Effect::Boost(speed) => {
                self.restore_speed = Some(app.player.status.speed);
                app.media.boost = true;
                app.dispatch(engine, Action::Run("player.speed", json!(speed)));
            }
            Effect::Seek(delta) => {
                let target = app.player.status.position_ms.saturating_add_signed(delta);
                app.dispatch(engine, Action::Run("player.seek", json!(target)));
            }
            Effect::Jump(ms) => {
                let Ok(target) = ms.parse::<u64>() else {
                    app.notify("无法跳转");
                    return false;
                };
                app.dispatch(engine, Action::Run("player.seek", json!(target)));
            }
            Effect::Player(name) => app.dispatch(engine, run(name)),
        }
        if let Some(notice) = decision.notice {
            app.notify(notice);
        }
        if decision.volume_notice {
            let message = app
                .scene
                .script
                .program()
                .keyboard::<String>(&json!({"op":"volume","volume":app.player.status.volume}));
            match message {
                Ok(s) => app.notify(s),
                Err(e) => app.notify(e.to_string()),
            }
        }
        true
    }
}

impl App {
    fn can_boost(&self) -> bool {
        let status = &self.player.status;
        self.scene.script.program().keyboard(&json!({"op":"boost","stage":self.in_stage(),"live":status.live,
        "paused":status.paused,"ended":status.ended,"error":status.error.is_some(),"audio":status.audio_only,
        "pip":self.pip(),"editing":self.wants_text(),"modal":self.has_active_modal(),"pointer":self.pointer.is_some()}))
        .unwrap_or_else(|err| {eprintln!("{err}");false})
    }

    fn move_focused_row(&mut self, engine: &mut UiEngine, to: u64, lane: &str) -> bool {
        let Some(focus_node) = self.focus else {
            return false;
        };
        let Some(Action::Run("queue.play", row)) = self.scene.actions.get(&focus_node) else {
            return false;
        };
        let Some(&next) = self.scene.order.iter().find(|id| {
            matches!(self.scene.actions.get(id),
            Some(Action::Run("queue.play", other)) if other["index"] == to)
        }) else {
            return false;
        };
        // Retain the scoped identity check in Queue::handle. A stale row
        // must never move whatever replaced it at the same index.
        let mut payload = row.clone();
        payload["to"] = json!(to);
        self.dispatch(engine, Action::Run("queue.move", payload));
        self.focus = Some(next);
        self.reveal_focus(engine, lane);
        true
    }

    fn open_shortcut_menu(&mut self, engine: &mut UiEngine, items: Vec<Button>) {
        self.dispatch(engine, Action::Menu(items));
        if let Some(Modal::Menu(_, anchor)) = &mut self.modal {
            *anchor = ((self.w - 320.) * 0.5, self.h * 0.12);
        }
    }

    fn open_commands(&mut self, engine: &mut UiEngine) {
        self.set_pip(false);
        self.detach_ts_text_input();
        self.editor = Editor::input(String::new());
        let buttons = self.command_buttons();
        self.open_shortcut_menu(engine, buttons);
        // The first retained action is the dismiss region. The heading is
        // read-only, so menu item indices start at one in `Shortcuts::palette_focus`.
        self.focus = self.scene.order.get(1).copied();
    }

    fn command_heading(&self) -> String {
        let edit = &self.editor;
        if edit.text.is_empty() && edit.preedit.is_empty() {
            return "快捷命令　输入关键词或链接　↑↓ 选择　↵ 执行".into();
        }
        if edit.all && edit.preedit.is_empty() {
            return format!("快捷命令　【{}】", edit.text);
        }
        let (left, right) = edit.text.split_at(edit.cursor);
        format!("快捷命令　{left}{}│{right}", edit.preedit)
    }

    fn update_commands(&mut self, engine: &mut UiEngine) -> bool {
        let Some(Modal::Menu(items, _)) = &self.modal else {
            return false;
        };
        if items
            .first()
            .is_some_and(|title| title.label == self.command_heading())
        {
            return false;
        }
        let buttons = self.command_buttons();
        if let Some(Modal::Menu(items, _)) = &mut self.modal {
            *items = buttons;
        }
        self.focus = self.scene.order.get(1).copied();
        self.scene.scroll(engine, "action.menu", |state| {
            state.jump_to([0., 0.])?;
            Ok(())
        });
        self.invalidate();
        true
    }

    fn execute_command(&mut self, engine: &mut UiEngine, index: usize) -> bool {
        let Some(Modal::Menu(items, _)) = &self.modal else {
            return false;
        };
        let Some(button) = items.get(index) else {
            return false;
        };
        let action = button.action.clone();
        self.editor = Editor::from_route(&self.screen.route);
        self.focus = None;
        match action {
            Action::Menu(items) => self.open_shortcut_menu(engine, items),
            Action::Go(ref route) if *route == Route::root("search") => {
                self.close_modal(true);
                self.key(engine, Key::Search);
            }
            _ => self.dispatch(engine, action),
        }
        true
    }

    fn help_buttons(&self) -> Vec<Button> {
        match self
            .scene
            .script
            .program()
            .keyboard::<Vec<String>>(&json!({"op":"help"}))
        {
            Ok(labels) => {
                let len = labels.len();
                labels
                    .into_iter()
                    .enumerate()
                    .map(|(i, title)| {
                        Button::new(
                            title,
                            if i + 1 == len {
                                run("ui.dismiss")
                            } else {
                                Action::None
                            },
                        )
                    })
                    .collect()
            }
            Err(e) => vec![Button::new(e.to_string(), run("ui.dismiss"))],
        }
    }
    fn command_buttons(&self) -> Vec<Button> {
        #[derive(serde::Deserialize)]
        struct Command {
            label: String,
            terms: Option<String>,
            run: Option<String>,
            route: Option<crate::bindings::view::Destination>,
            special: Option<String>,
            #[serde(default)]
            params: Value,
        }
        let draft = self.editor.text.trim();
        let query = draft.to_lowercase();
        let mut items = vec![Button::new(self.command_heading(), Action::None)];
        let vm = self.scene.script.program();
        let jump = match crate::projections::search::palette_jump(&vm, draft) {
            Ok(action) => action,
            Err(e) => {
                items.push(Button::new(e.to_string(), Action::None));
                None
            }
        };
        let p = &self.player.status;
        let request = json!({
            "op":"palette","draft":!draft.is_empty(),"jump":jump.is_some(),"playing":self.media.playing(),
            "stage":self.in_stage(),"live":p.live,"paused":p.paused,"canNext":self.queue.can_next(),
            "audioStream":p.stream_info["audioOnly"]==true,"audio":p.audio_only,
            "showDanmaku":self.settings["showDanmaku"]==true,"showSubtitles":self.settings["showSubtitles"]==true,
            "chat":self.live_chat.enabled(),"danmaku":self.tracks.danmaku_enabled(),"subtitles":self.tracks.subtitles_enabled(),
            "timer":self.media.timer.is_some(),"stopAt":self.media.stop_at,
            "queueCount":self.queue.reading().items.len(),"plugins":!self.extensions.active_nodes().is_empty()
        });
        let commands = match vm.keyboard::<Vec<Command>>(&request) {
            Ok(c) => c,
            Err(e) => {
                items.push(Button::new(e.to_string(), Action::None));
                return items;
            }
        };
        for mut command in commands {
            if let Some(terms) = command.terms {
                let index = format!("{} {terms}", command.label).to_lowercase();
                if !query.split_whitespace().all(|w| index.contains(w)) {
                    continue;
                }
            }
            let action = match (command.special.as_deref(), command.route, command.run) {
                (Some("Jump"), _, _) => {
                    let Some(a) = jump.clone() else { continue };
                    command.label.push_str(draft);
                    a
                }
                (Some("Help"), _, _) => Action::Menu(self.help_buttons()),
                (Some("Literal"), Some(route), _) => {
                    command.label.push_str(&format!("「{draft}」"));
                    command.params["query"] = json!(draft);
                    Action::Go(Route::new(route.0, command.params))
                }
                (None, Some(route), _) => Action::Go(Route::new(route.0, command.params)),
                (None, None, Some(key)) => {
                    let Some(method) = [
                        "player.toggle",
                        "player.next",
                        "player.audioFocus",
                        "player.danmaku",
                        "player.subtitles",
                        "player.more",
                        "player.timer",
                        "player.timerEnd",
                        "player.pluginBypass",
                        "settings.update",
                    ]
                    .into_iter()
                    .find(|m| *m == key) else {
                        items.push(Button::new("无效的快捷命令", Action::None));
                        continue;
                    };
                    Action::Run(method, command.params)
                }
                _ => {
                    items.push(Button::new("无效的快捷命令", Action::None));
                    continue;
                }
            };
            items.push(Button::new(command.label, action));
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Shortcut as S;

    thread_local! {static VM:crate::bindings::Program=crate::script::Script::new().unwrap().program();}
    fn key_binding(key: LogicalKey, mods: Modifiers, editing: bool) -> Option<Key> {
        match VM.with(|vm| binding(vm, key, mods, editing, false).unwrap()) {
            Some(Shortcut::Key(k)) => Some(k),
            None => None,
            _ => panic!("expected an editing key"),
        }
    }
    fn shortcut_binding(key: LogicalKey, mods: Modifiers, editing: bool) -> Option<Shortcut> {
        VM.with(|vm| binding(vm, key, mods, editing, true).unwrap())
    }
    const RATES: [f64; 9] = [0.5, 0.6, 0.75, 0.8, 0.9, 1., 1.25, 1.5, 2.];
    fn step_rate(speed: f64, step: i8) -> f64 {
        VM.with(|vm| {
            vm.keyboard(&json!({"op":"rate","speed":speed,"step":step}))
                .unwrap()
        })
    }
    fn jump_ms(ms: u64, tenth: u8) -> u64 {
        VM.with(|vm| {
            vm.keyboard::<String>(&json!({"op":"jump","ms":ms.to_string(),"tenth":tenth}))
                .unwrap()
                .parse()
                .unwrap()
        })
    }

    fn fixture() -> (tempfile::TempDir, UiEngine, App, Shortcuts) {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = UiEngine::new();
        let mut app = App::new_for_test(dir.path().into(), true, &mut engine).unwrap();
        app.resize(&mut engine, 1280., 800., 1.);
        app.set_reduced_motion(true);
        (dir, engine, app, Shortcuts::default())
    }

    fn stage(app: &mut App) {
        // Exercise action dispatch without starting a decoder or a window.
        let item = Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "示例".into(),
            cover: String::new(),
            start_ms: 0,
        };
        app.screen.route = Route::root("player");
        app.queue.begin(&item);
        app.media.current = Some(item);
        app.player.status.duration_ms = 60_000;
    }

    #[test]
    fn rate_ladder_and_digit_rounding_match_the_web_player() {
        for pair in RATES.windows(2) {
            assert_eq!(step_rate(pair[0], 1), pair[1]);
            assert_eq!(step_rate(pair[1], -1), pair[0]);
        }
        assert_eq!(step_rate(2., 1), 2.);
        assert_eq!(step_rate(0.5, -1), 0.5);
        assert_eq!(step_rate(1.35, -1), 0.9);
        assert_eq!(step_rate(1.35, 1), 1.25);
        assert_eq!(jump_ms(12345, 0), 0);
        assert_eq!(jump_ms(12345, 5), 6173);
        assert_eq!(jump_ms(12345, 9), 11111);
    }

    #[test]
    fn plain_typing_never_triggers_player_or_search_shortcuts() {
        for ch in ['f', 'K', '/', '中'] {
            assert!(key_binding(LogicalKey::from_char(ch), Modifiers::empty(), true).is_none());
        }
        assert!(matches!(
            key_binding(LogicalKey::from_char('k'), Modifiers::CONTROL, true),
            Some(Key::Search)
        ));
        assert!(matches!(
            key_binding(LogicalKey::TAB, Modifiers::SHIFT, false),
            Some(Key::ShiftTab)
        ));
    }

    #[test]
    fn desktop_player_bindings_respect_logical_keys_and_modifier_isolation() {
        let plain = Modifiers::empty();
        let shift = Modifiers::SHIFT;
        for (ch, action) in [
            (' ', S::Key(Key::Space)),
            ('k', S::Player("player.toggle")),
            ('J', S::Seek(-10_000)),
            ('l', S::Seek(10_000)),
            ('[', S::StepRate(-1)),
            (']', S::StepRate(1)),
            ('<', S::StepRate(-1)),
            ('>', S::StepRate(1)),
            ('M', S::Player("player.volume")),
            ('F', S::Key(Key::Fullscreen)),
            ('D', S::Player("player.danmaku")),
            ('c', S::Player("player.subtitles")),
            ('S', S::Player("player.screenshot")),
            ('a', S::Player("queue.loopA")),
            ('B', S::Player("queue.loopB")),
            ('x', S::Player("queue.loopClear")),
            ('n', S::Player("player.next")),
            ('P', S::Player("player.prev")),
            ('r', S::RefreshList),
            ('?', S::Help),
            ('/', S::Key(Key::Search)),
        ] {
            let key = LogicalKey::from_char(ch);
            assert_eq!(shortcut_binding(key, plain, false), Some(action));
            assert_eq!(shortcut_binding(key, plain, true), None);
            assert_eq!(shortcut_binding(key, Modifiers::ALT, false), None);
        }
        for digit in 0..10u8 {
            let key = LogicalKey::from_char((b'0' + digit) as char);
            assert_eq!(shortcut_binding(key, plain, false), Some(S::Jump(digit)));
            assert_eq!(shortcut_binding(key, shift, false), None);
            assert_eq!(shortcut_binding(key, plain, true), None);
        }
        assert_eq!(
            shortcut_binding(LogicalKey::from_char('?'), shift, false),
            Some(S::Help)
        );
        assert_eq!(
            shortcut_binding(LogicalKey::from_char('R'), shift, false),
            None
        );
        assert_eq!(shortcut_binding(LogicalKey::SPACE, plain, true), None);
        for (named, key) in [
            (LogicalKey::ARROW_LEFT, Key::Left),
            (LogicalKey::ARROW_RIGHT, Key::Right),
            (LogicalKey::ARROW_UP, Key::Up),
            (LogicalKey::ARROW_DOWN, Key::Down),
            (LogicalKey::ESCAPE, Key::Escape),
            (LogicalKey::F11, Key::Fullscreen),
            (vendor_keys::BROWSER_SEARCH, Key::Search),
            (LogicalKey::F5, Key::Refresh),
        ] {
            assert_eq!(shortcut_binding(named, plain, false), Some(S::Key(key)));
        }
    }

    #[test]
    fn command_palette_search_pip_and_queue_have_distinct_chords() {
        let alt = Modifiers::ALT;
        for cmd in [Modifiers::CONTROL, Modifiers::META] {
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('k'), cmd, false),
                Some(Shortcut::Palette)
            );
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('f'), cmd, false),
                Some(Shortcut::Key(Key::Search))
            );
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('a'), cmd, true),
                Some(Shortcut::Key(Key::SelectAll))
            );
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('S'), cmd, false),
                None
            );
            let chord = cmd | Modifiers::SHIFT;
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('M'), chord, false),
                Some(Shortcut::Pip)
            );
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('M'), chord, true),
                None
            );
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('M'), chord | alt, false),
                None
            );
            assert_eq!(
                shortcut_binding(LogicalKey::from_char('K'), chord, false),
                None
            );
        }
        for (key, offset) in [(LogicalKey::ARROW_UP, -1), (LogicalKey::ARROW_DOWN, 1)] {
            assert_eq!(
                shortcut_binding(key, alt, false),
                Some(Shortcut::MoveQueue(offset))
            );
            assert_eq!(shortcut_binding(key, alt, true), None);
        }
        assert_eq!(
            shortcut_binding(LogicalKey::ARROW_LEFT, alt, false),
            Some(Shortcut::Key(Key::Back))
        );
    }

    #[test]
    fn right_repeat_boosts_once_and_restores_on_release_or_interruption() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        stage(&mut app);
        app.player.set_speed(1.25);
        let right = S::Key(Key::Right);
        assert!(keys.press(&mut app, &mut engine, right, false));
        assert_eq!(app.player.status.speed, 1.25);
        assert!(keys.press(&mut app, &mut engine, right, true));
        assert!(app.media.boost);
        assert_eq!(app.player.status.speed, 2.);
        assert!(!keys.press(&mut app, &mut engine, right, true));
        assert!(keys.release_right(&mut app));
        assert!(!app.media.boost);
        assert_eq!(app.player.status.speed, 1.25);
        assert!(!keys.release_right(&mut app));
        keys.press(&mut app, &mut engine, right, false);
        keys.press(&mut app, &mut engine, right, true);
        app.dispatch(&mut engine, Action::Menu(app.help_buttons()));
        keys.sync(&mut app, &mut engine);
        assert!(app.modal.is_some() && !app.media.boost);
        assert_eq!(app.player.status.speed, 1.25);
        keys.press(&mut app, &mut engine, S::Key(Key::Escape), false);
        for (paused, audio_only, pip) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            app.player.status.paused = paused;
            app.player.status.audio_only = audio_only;
            app.set_pip(pip);
            keys.press(&mut app, &mut engine, right, false);
            assert!(!keys.press(&mut app, &mut engine, right, true));
            assert_eq!(app.player.status.speed, 1.25);
        }
    }

    #[test]
    fn player_actions_are_isolated_from_editors_and_modal_overlays() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        assert!(!keys.press(&mut app, &mut engine, S::Player("player.volume"), false));
        stage(&mut app);
        app.settings["showDanmaku"] = json!(false);
        app.settings["showSubtitles"] = json!(false);
        for name in [
            "player.danmaku",
            "player.subtitles",
            "player.next",
            "player.prev",
        ] {
            assert!(!keys.press(&mut app, &mut engine, S::Player(name), false));
        }
        keys.press(&mut app, &mut engine, S::Key(Key::Down), false);
        assert_eq!(app.player.status.volume, 0.95);
        keys.press(&mut app, &mut engine, S::Player("player.volume"), false);
        assert_eq!(app.player.status.volume, 0.);
        keys.press(&mut app, &mut engine, S::Player("player.volume"), false);
        assert_eq!(app.player.status.volume, 0.95);
        keys.press(&mut app, &mut engine, S::Pip, false);
        assert!(app.pip());
        assert!(!keys.press(&mut app, &mut engine, S::Player("player.screenshot"), false));
        keys.press(&mut app, &mut engine, S::Help, false);
        assert!(!app.pip());
        assert!(matches!(&app.modal, Some(Modal::Menu(items, _)) if items.len() == 22 + 2));
        for action in [
            S::Pip,
            S::Palette,
            S::Key(Key::Space),
            S::Key(Key::Fullscreen),
            S::Key(Key::Right),
            S::Player("player.volume"),
            S::Key(Key::Refresh),
        ] {
            assert!(!keys.press(&mut app, &mut engine, action, false));
        }
        assert_eq!(app.player.status.volume, 0.95);
        keys.press(&mut app, &mut engine, S::Key(Key::Escape), false);
        assert!(app.modal.is_none());
        app.editor = Editor::input("中文".into());
        app.preedit("pin");
        for action in [
            S::Player("player.volume"),
            S::Palette,
            S::Pip,
            S::Help,
            S::RefreshList,
            S::StepRate(1),
        ] {
            assert!(!keys.press(&mut app, &mut engine, action, false));
        }
        assert_eq!(app.input_text(), Some("中文"));
        assert_eq!(app.editor.preedit, "pin");
        assert_eq!(app.player.status.volume, 0.95);
    }

    #[test]
    fn fullscreen_split_keeps_the_visible_stage_keyboard_accessible() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        stage(&mut app);
        app.set_fullscreen(true);
        app.modal = Some(Modal::Drawer("queue".into()));
        app.resize(&mut engine, 959., 600., 1.);
        assert!(!keys.press(&mut app, &mut engine, S::Key(Key::Space), false));
        assert!(!keys.press(&mut app, &mut engine, S::Player("player.volume"), false));
        app.resize(&mut engine, 960., 600., 1.);
        assert!(keys.press(&mut app, &mut engine, S::Key(Key::Space), false));
        assert!(keys.press(&mut app, &mut engine, S::Player("player.toggle"), false));
        assert!(keys.press(&mut app, &mut engine, S::Player("player.volume"), false));
        assert_eq!(app.player.status.volume, 0.);
        assert!(matches!(app.modal, Some(Modal::Drawer(_))));
        assert!(keys.press(&mut app, &mut engine, S::Key(Key::Escape), false));
        assert!(app.fullscreen() && app.modal.is_none());
        app.modal = Some(Modal::Confirm("确认".into(), Action::None));
        assert!(!keys.press(&mut app, &mut engine, S::Player("player.toggle"), false));
    }

    #[test]
    fn palette_filters_committed_text_and_routes_search_and_media_links() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        assert!(keys.press(&mut app, &mut engine, S::Palette, false));
        assert!(app.wants_text());
        app.preedit("dong");
        keys.sync(&mut app, &mut engine);
        assert!(
            matches!(&app.modal, Some(Modal::Menu(items, _)) if items[0].label.contains("dong"))
        );
        app.text("动态");
        keys.sync(&mut app, &mut engine);
        assert!(
            matches!(&app.modal, Some(Modal::Menu(items, _)) if items[1].action == Action::Go(Route::root("following")))
        );
        app.replace_text("测试音乐");
        keys.sync(&mut app, &mut engine);
        assert_eq!(keys.palette_focus, Some(1));
        keys.press(&mut app, &mut engine, S::Key(Key::Up), false);
        assert_eq!(keys.palette_focus, Some(3));
        keys.press(&mut app, &mut engine, S::Key(Key::Enter), false);
        assert_eq!(app.screen.route.name, "search");
        assert_eq!(app.screen.route.params["tab"], "live");
        assert_eq!(app.screen.route.params["query"], "测试音乐");
        assert!(!app.wants_text() && app.modal.is_none());
        let jump = |input: &str| {
            crate::projections::search::palette_jump(&app.scene.script.program(), input).unwrap()
        };
        assert!(
            matches!(jump("BV1xx411c7mD"), Some(Action::Go(r)) if r.name == "detail" && r.params["videoId"] == "BV1xx411c7mD")
        );
        assert!(
            matches!(jump("https://live.bilibili.com/12345"), Some(Action::Go(r)) if r.name == "live" && r.params["roomId"] == 12345)
        );
        assert!(jump("https://example.invalid/123").is_none());
    }

    #[test]
    fn alt_arrows_only_move_a_focused_queue_row_and_follow_it() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        app.runtime
            .block_on(
                app.host
                    .dispatch("settings.update", json!({"enablePlayQueue": true})),
            )
            .unwrap();
        let _ = app.queue.handle("queue.refresh", Value::Null, 0);
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.queue.extra()["enabled"] != true && Instant::now() < deadline {
            app.queue.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.queue.extra()["enabled"], true);
        stage(&mut app);
        app.queue.enqueue(
            vec![json!({"videoId":"BV1FIXTURE002","partId":"1000","title":"下一条"})],
            false,
        );
        let page = app.queue.panel();
        let mut nodes = Vec::new();
        for index in 0..page.extra["items"].as_array().unwrap().len() {
            let action = page.row("queue.play", index);
            let node = app.scene.layer(&mut engine, app.scene.root, 100., 40.);
            app.scene.actions.insert(node, action);
            app.scene.order.push(node);
            nodes.push(node);
        }
        app.modal = Some(Modal::Drawer("queue".into()));
        assert!(!keys.press(&mut app, &mut engine, S::MoveQueue(1), false));
        app.focus = Some(nodes[0]);
        assert!(!keys.press(&mut app, &mut engine, S::MoveQueue(-1), false));
        assert!(keys.press(&mut app, &mut engine, S::MoveQueue(1), false));
        assert_eq!(app.focus, Some(nodes[1]));
        let queue = app.queue.extra();
        assert_eq!(queue["items"][1]["videoId"], "BV1FIXTURE001");
        assert_eq!(queue["currentIndex"], 1);
        assert!(!keys.press(&mut app, &mut engine, S::MoveQueue(1), false));
    }
}
