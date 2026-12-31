//! Normalizes platform keys and executes application keyboard shortcuts,
//! pure-TS CommandPalette (`TsOverlayKind::Palette`), and ShortcutHelp (`TsOverlayKind::Help`).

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

/// Per-view keyboard shortcut state (2x boost hold tracking).
#[derive(Default)]
pub(crate) struct Shortcuts {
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
    Execute(#[allow(dead_code)] usize),
    Focus(#[allow(dead_code)] usize),
    Move {
        #[allow(dead_code)]
        to: u64,
        #[allow(dead_code)]
        lane: String,
    },
    Scroll {
        #[allow(dead_code)]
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
    #[allow(dead_code)]
    reveal: Option<String>,
}

impl Shortcuts {
    pub(crate) fn release_right(&mut self, app: &mut App) -> bool {
        self.right_held = false;
        let Some(speed) = self.restore_speed.take() else {
            return false;
        };
        if app.player.status.speed == 2. {
            app.player.set_speed(speed);
        }
        app.media.boost = false;
        app.invalidate();
        true
    }

    pub(crate) fn sync(&mut self, app: &mut App, _engine: &mut UiEngine) {
        if self.right_held && !app.can_boost() {
            self.release_right(app);
        }
    }

    pub(crate) fn ime_position(&self, app: &App, engine: &mut UiEngine) -> (f32, f32) {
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

        // Pure-TS CommandPalette (`TsOverlayKind::Palette`) keyboard arbitration:
        // - Up/Down/Tab/ShiftTab/Enter/Escape drive palette selection/execution/close.
        // - Left/Right/Backspace/Delete/Home/End/SelectAll/Copy/Cut/Paste/Undo/Redo & text/IME
        //   strictly stay on the active `<TextInput>` inside the palette.
        if app.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette)
            && !ctrl
            && !mods.alt()
        {
            let palette_key = match ev.logical {
                LogicalKey::ARROW_UP => Some("Up"),
                LogicalKey::ARROW_DOWN => Some("Down"),
                LogicalKey::TAB if mods.shift() => Some("ShiftTab"),
                LogicalKey::TAB => Some("Tab"),
                LogicalKey::ENTER => Some("Enter"),
                LogicalKey::ESCAPE => Some("Escape"),
                _ => None,
            };
            if let Some(key_name) = palette_key {
                let handled = app
                    .scene
                    .script
                    .dispatch_menu_key(engine, key_name)
                    .unwrap_or(false);
                app.flush_ts_intents(engine);
                if key_name == "Escape" || !app.scene.script.ts_overlay_open() {
                    app.sync_ime_host(engine);
                }
                return EventResult {
                    handled,
                    needs_redraw: handled || app.dirty,
                };
            }
        }

        // Pure-TS ShortcutHelp (`TsOverlayKind::Help`): Escape closes, other shortcuts isolated.
        if app.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Help) {
            if ev.logical == LogicalKey::ESCAPE {
                let handled = app
                    .scene
                    .script
                    .dispatch_menu_key(engine, "Escape")
                    .unwrap_or(false);
                app.flush_ts_intents(engine);
                return EventResult {
                    handled,
                    needs_redraw: handled || app.dirty,
                };
            }
            return EventResult::IGNORED;
        }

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
        let is_palette =
            app.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette);
        let (overlay, menu_count) = if let Some(kind) = app.scene.script.ts_overlay_kind() {
            match kind {
                crate::script::TsOverlayKind::Menu => (Some("menu"), 1),
                crate::script::TsOverlayKind::Confirm
                | crate::script::TsOverlayKind::Input
                | crate::script::TsOverlayKind::Composer
                | crate::script::TsOverlayKind::Palette
                | crate::script::TsOverlayKind::Help => (Some("other"), 0),
            }
        } else if app.updater_modal.is_some() {
            (Some("other"), 0)
        } else if let Some(section) = app.active_drawer.as_deref() {
            (
                Some(if section == "queue" {
                    "queue"
                } else {
                    "drawer"
                }),
                0,
            )
        } else {
            (None, 0)
        };
        let status = &app.player.status;
        let split_drawer = app.active_drawer.as_deref().is_some_and(|sec| {
            (app.fullscreen() || app.pip())
                && app.w >= 960.
                && !crate::projections::drawer::is_live_selector(status.live, sec)
        });
        let queue_row = if app.active_drawer.as_deref() == Some("queue") {
            let reading = app.queue.reading();
            if reading.items.is_empty() {
                None
            } else {
                let candidate = app
                    .selected_queue_row
                    .or(reading.selected)
                    .unwrap_or(0)
                    .min(reading.items.len().saturating_sub(1));
                Some(candidate)
            }
        } else {
            None
        };
        let event = json!({
            "op":"press","binding":binding,"repeat":repeat,"palette":is_palette,
            "menuCount":menu_count,"focus":app.focus.map(|_| 0usize),"queueRow":queue_row,"overlay":overlay,
            "split":split_drawer,"locked":app.media.locked,
            "held":self.right_held,"boosting":self.restore_speed.is_some(),"canBack":app.can_back(),
            "canNext":app.queue.can_next(),"canPrev":app.queue.can_prev(),
            "showDanmaku":app.settings["showDanmaku"]==true,"showSubtitles":app.settings["showSubtitles"]==true,
            "volume":status.volume,"speed":status.speed,"duration":status.duration_ms.to_string(),
            "route":app.screen.route.name,"room":!app.screen.route.params["roomId"].is_null(),
            "busy":app.fetching||app.appending||app.mutation.is_some(),"stage":app.in_stage(),"live":status.live,
            "paused":status.paused,"ended":status.ended,"error":status.error.is_some(),"audio":status.audio_only,
            "pip":app.pip(),"editing":app.wants_text(),"modal":app.has_active_modal() || app.has_blocking_drawer(),"pointer":app.pointer.is_some()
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
                if decision.notice.is_none() {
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
                if let Ok(Some(text)) = app.platform.clipboard().read_text()
                    && app.active_ts_text_target().is_some()
                {
                    let _ = app
                        .apply_ts_edit_action(engine, lim_text_input::TextEditAction::Paste(text));
                }
            }
            Effect::ClosePalette => {
                return app.dismiss_ts_overlay(engine, false);
            }
            Effect::Execute(_) => {
                return false;
            }
            Effect::Focus(row) => {
                if app.active_drawer.as_deref() == Some("queue") {
                    let count = app.queue.reading().items.len();
                    if row < count {
                        app.selected_queue_row = Some(row);
                        return true;
                    }
                }
                return false;
            }
            Effect::Move { to, .. } => {
                if app.active_drawer.as_deref() != Some("queue") {
                    return false;
                }
                let to_idx = to as usize;
                let action = {
                    let reading = app.queue.reading();
                    let Some(from) = queue_row else {
                        return false;
                    };
                    if from >= reading.items.len()
                        || to_idx >= reading.items.len()
                        || from == to_idx
                    {
                        return false;
                    }
                    let row = &reading.items[from];
                    Action::Run(
                        "queue.move",
                        json!({
                            "index": from,
                            "to": to_idx,
                            "videoId": row.video_id,
                            "partId": row.part_id,
                        }),
                    )
                };
                app.selected_queue_row = Some(to_idx);
                app.dispatch(engine, action);
            }
            Effect::Scroll {
                lane,
                pixels,
                pages,
                edge,
            } => {
                let target_sid = if lane == "drawer" {
                    app.scene.script.drawer_scroll_id()
                } else {
                    app.primary_ts_scroll_id(engine)
                };
                if let Some(sid) = target_sid {
                    let changed = {
                        let mut store = app.scene.script.scroll_store().borrow_mut();
                        if let Some(binding) = store.get(sid) {
                            let max_y = binding.state.max_offset()[1];
                            let vp_h = binding.state.viewport_size()[1];
                            let cur_y = binding.state.offset()[1];
                            let y = match edge {
                                Some(0) => 0.0,
                                Some(_) => max_y,
                                None => (cur_y + pixels + vp_h * pages).clamp(0.0, max_y),
                            };
                            store.scroll_to(sid, engine, [0.0, y]).is_ok()
                        } else {
                            false
                        }
                    };
                    if changed {
                        app.flush_ts_scroll_events(engine);
                        app.moved();
                    }
                }
            }
            Effect::Palette => {
                app.open_command_palette(engine);
            }
            Effect::Help => {
                app.open_shortcut_help(engine);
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
        self.scene
            .script
            .program()
            .keyboard(&json!({
                "op":"boost","stage":self.in_stage(),"live":status.live,
                "paused":status.paused,"ended":status.ended,"error":status.error.is_some(),
                "audio":status.audio_only,"pip":self.pip(),"editing":self.wants_text(),
                "modal":self.has_active_modal() || self.has_blocking_drawer(),"pointer":self.pointer.is_some()
            }))
            .unwrap_or_else(|err| {
                eprintln!("{err}");
                false
            })
    }

    pub(super) fn command_palette_facts(&self) -> Value {
        let p = &self.player.status;
        json!({
            "openSeq": self.palette_open_seq,
            "playing": self.media.playing(),
            "stage": self.in_stage(),
            "live": p.live,
            "paused": p.paused,
            "canNext": self.queue.can_next(),
            "audioStream": p.stream_info["audioOnly"] == true,
            "audioFocus": p.audio_only,
            "showDanmaku": self.settings["showDanmaku"] == true,
            "showSubtitles": self.settings["showSubtitles"] == true,
            "liveChatEnabled": self.live_chat.enabled(),
            "danmakuEnabled": self.tracks.danmaku_enabled(),
            "subtitlesEnabled": self.tracks.subtitles_enabled(),
            "hasTimer": self.media.timer.is_some(),
            "stopAt": self.media.stop_at,
            "queueCount": self.queue.reading().items.len(),
            "hasActivePlugins": !self.extensions.active_nodes().is_empty(),
        })
    }

    pub(super) fn open_command_palette(&mut self, engine: &mut UiEngine) {
        self.set_pip(false);
        self.palette_open_seq = self.palette_open_seq.wrapping_add(1).max(1);
        let facts = self.command_palette_facts();
        match self.scene.script.open_command_palette(engine, &facts) {
            Ok(true) => {
                self.focus = None;
                self.sync_ime_host(engine);
                self.dirty = true;
                self.invalidate();
            }
            Ok(false) => {}
            Err(e) => {
                self.scene.error = Some(e);
            }
        }
    }

    pub(super) fn open_shortcut_help(&mut self, engine: &mut UiEngine) {
        self.set_pip(false);
        match self.scene.script.open_shortcut_help(engine) {
            Ok(true) => {
                self.focus = None;
                self.dirty = true;
                self.invalidate();
            }
            Ok(false) => {}
            Err(e) => {
                self.scene.error = Some(e);
            }
        }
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
        let _ = app.prepare_scene(&mut engine, true);
        (dir, engine, app, Shortcuts::default())
    }

    fn stage(app: &mut App) {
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
        }
        for (key, offset) in [(LogicalKey::ARROW_UP, -1), (LogicalKey::ARROW_DOWN, 1)] {
            assert_eq!(
                shortcut_binding(key, alt, false),
                Some(Shortcut::MoveQueue(offset))
            );
            assert_eq!(shortcut_binding(key, alt, true), None);
        }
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
        app.open_shortcut_help(&mut engine);
        keys.sync(&mut app, &mut engine);
        assert!(app.has_active_modal() && !app.media.boost);
        assert_eq!(app.player.status.speed, 1.25);
        let _ = app.dismiss_ts_overlay(&mut engine, true);
    }

    #[test]
    fn fullscreen_split_keeps_the_visible_stage_keyboard_accessible() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        stage(&mut app);
        app.set_fullscreen(true);
        app.open_drawer("queue", false, None);
        app.resize(&mut engine, 959., 600., 1.);
        let _ = app.prepare_scene(&mut engine, true);
        assert!(!keys.press(&mut app, &mut engine, S::Key(Key::Space), false));
        assert!(!keys.press(&mut app, &mut engine, S::Player("player.volume"), false));
        app.resize(&mut engine, 960., 600., 1.);
        let _ = app.prepare_scene(&mut engine, true);
        assert!(keys.press(&mut app, &mut engine, S::Key(Key::Space), false));
        assert!(keys.press(&mut app, &mut engine, S::Player("player.toggle"), false));
        assert!(keys.press(&mut app, &mut engine, S::Player("player.volume"), false));
        assert_eq!(app.player.status.volume, 0.);
        assert!(app.active_drawer.is_some());
        assert!(keys.press(&mut app, &mut engine, S::Key(Key::Escape), false));
        assert!(app.fullscreen() && app.active_drawer.is_none());
    }

    #[test]
    fn ts_palette_filters_committed_text_and_routes_search_and_media_links() {
        let (_dir, mut engine, mut app, mut keys) = fixture();
        assert!(keys.press(&mut app, &mut engine, S::Palette, false));
        assert!(app.wants_text());
        assert_eq!(
            app.scene.script.ts_overlay_kind(),
            Some(crate::script::TsOverlayKind::Palette)
        );
        app.text_with_engine(&mut engine, "测试音乐");
        assert_eq!(app.active_input_text().as_deref(), Some("测试音乐"));
        let handled_up = app
            .scene
            .script
            .dispatch_menu_key(&mut engine, "Up")
            .unwrap();
        assert!(handled_up);
        let handled_enter = app
            .scene
            .script
            .dispatch_menu_key(&mut engine, "Enter")
            .unwrap();
        assert!(handled_enter);
        app.flush_ts_intents(&mut engine);
        assert_eq!(app.screen.route.name, "search");
        assert_eq!(app.screen.route.params["query"], "测试音乐");
        assert!(!app.has_active_modal());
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
}
