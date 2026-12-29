//! Cross-platform hardware keyboard & shortcut policy driven purely by `lim_input::KeyEvent`.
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
    pub(crate) right_held: bool,
    pub(crate) restore_speed: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Key(Key),
    Palette,
    Help,
    Pip,
    RefreshList,
    MoveQueue(i8),
    Seek(i64),
    Jump(u8),
    StepRate(i8),
    Player(&'static str),
}

pub(crate) fn shortcut_binding(
    key: LogicalKey,
    mods: Modifiers,
    editing: bool,
) -> Option<Shortcut> {
    use Shortcut::*;
    let command = mods.control() || mods.meta();
    if mods.alt() {
        if command || mods.shift() {
            return None;
        }
        return match key {
            LogicalKey::ARROW_LEFT => Some(Key(crate::app::Key::Back)),
            LogicalKey::ARROW_UP if !editing => Some(MoveQueue(-1)),
            LogicalKey::ARROW_DOWN if !editing => Some(MoveQueue(1)),
            _ => None,
        };
    }
    if command {
        if let Some(ch) = key.as_char() {
            match ch {
                'k' | 'K' if !mods.shift() => return Some(Palette),
                'm' | 'M' if mods.shift() && !editing => return Some(Pip),
                _ => {}
            }
        }
    } else if !editing && let Some(ch) = key.as_char() {
        let shortcut = match ch {
            'k' | 'K' => Player("player.toggle"),
            'j' | 'J' => Seek(-10_000),
            'l' | 'L' => Seek(10_000),
            '0'..='9' if !mods.shift() => Jump((ch as u8) - b'0'),
            '[' | '<' => StepRate(-1),
            ']' | '>' => StepRate(1),
            'm' | 'M' => Player("player.volume"),
            'd' | 'D' => Player("player.danmaku"),
            'c' | 'C' => Player("player.subtitles"),
            's' | 'S' => Player("player.screenshot"),
            'a' | 'A' => Player("queue.loopA"),
            'b' | 'B' => Player("queue.loopB"),
            'x' | 'X' => Player("queue.loopClear"),
            'n' | 'N' => Player("player.next"),
            'p' | 'P' => Player("player.prev"),
            'r' | 'R' if !mods.shift() => RefreshList,
            '?' => Help,
            _ => return key_binding(key, mods, editing).map(Key),
        };
        return Some(shortcut);
    }
    key_binding(key, mods, editing).map(Key)
}

pub(crate) fn key_binding(key: LogicalKey, mods: Modifiers, editing: bool) -> Option<Key> {
    if mods.control() || mods.meta() {
        return match key.as_char() {
            Some('a' | 'A') if editing => Some(Key::SelectAll),
            Some('f' | 'F') => Some(Key::Search),
            Some('k' | 'K') if editing => Some(Key::Search),
            Some('r' | 'R') => Some(Key::Refresh),
            _ => None,
        };
    }
    Some(match key {
        vendor_keys::BROWSER_BACK => Key::Back,
        LogicalKey::ESCAPE => Key::Escape,
        LogicalKey::ENTER => Key::Enter,
        LogicalKey::SPACE | vendor_keys::MEDIA_PLAY_PAUSE if !editing => Key::Space,
        LogicalKey::TAB if mods.shift() => Key::ShiftTab,
        LogicalKey::TAB => Key::Tab,
        LogicalKey::BACKSPACE if !editing => Key::Back,
        LogicalKey::BACKSPACE => Key::Backspace,
        LogicalKey::DELETE => Key::Delete,
        LogicalKey::ARROW_LEFT => Key::Left,
        LogicalKey::ARROW_RIGHT => Key::Right,
        LogicalKey::ARROW_UP => Key::Up,
        LogicalKey::ARROW_DOWN => Key::Down,
        LogicalKey::HOME => Key::Home,
        LogicalKey::END => Key::End,
        LogicalKey::PAGE_UP => Key::PageUp,
        LogicalKey::PAGE_DOWN => Key::PageDown,
        vendor_keys::BROWSER_SEARCH => Key::Search,
        LogicalKey::F5 | vendor_keys::BROWSER_REFRESH => Key::Refresh,
        LogicalKey::F11 => Key::Fullscreen,
        _ => match key.as_char() {
            Some('/') if !editing => Key::Search,
            Some('f' | 'F') if !editing => Key::Fullscreen,
            _ => return None,
        },
    })
}

const RATES: [f64; 9] = [0.5, 0.6, 0.75, 0.8, 0.9, 1., 1.25, 1.5, 2.];

fn step_rate(speed: f64, direction: i8) -> f64 {
    // The web player steps from 1× when a custom rate isn't on the ladder.
    let index = RATES
        .iter()
        .position(|r| (speed - r).abs() < 0.01)
        .unwrap_or(5);
    RATES[index
        .saturating_add_signed(direction as isize)
        .min(RATES.len() - 1)]
}

fn jump_ms(duration: u64, tenth: u8) -> u64 {
    // The web shortcut rounds to the nearest millisecond.
    ((u128::from(duration) * u128::from(tenth) + 5) / 10) as u64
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
                if app.editor.active && !matches!(app.modal, Some(Modal::Input(..))) {
                    app.editor = Editor::from_route(&app.screen.route);
                    app.focus = None;
                    app.invalidate();
                }
            } else {
                app.update_commands(engine);
            }
        }
    }

    pub(crate) fn ime_position(&self, app: &App, engine: &UiEngine) -> (f32, f32) {
        if self.palette.is_some()
            && let Some(node) = app.scene.lanes.get("action.menu")
            && let Ok(layout) = engine.layout(node.node)
        {
            return (layout.location.x + 16., layout.location.y + 30.);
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
        if ev.synthesized || app.editor.composing {
            return EventResult::IGNORED;
        }
        let repeat = ev.phase == KeyPhase::Repeat;
        let mods = ev.modifiers;
        let ctrl = mods.control() || mods.meta();
        let shift = mods.shift();
        let editing = app.wants_text();
        if editing && !mods.alt() && !repeat {
            let copy = ev.logical == vendor_keys::COPY
                || (ctrl
                    && (matches!(ev.logical.as_char(), Some('c' | 'C'))
                        || ev.logical == LogicalKey::INSERT));
            let paste = ev.logical == vendor_keys::PASTE
                || (ctrl && matches!(ev.logical.as_char(), Some('v' | 'V')))
                || (!ctrl && shift && ev.logical == LogicalKey::INSERT);
            if copy {
                if let Some(text) = app.input_text().map(str::to_owned) {
                    let _ = app.platform.clipboard().write_text(&text);
                }
                return EventResult::HANDLED;
            }
            if paste {
                match app.platform.clipboard().read_text() {
                    Ok(Some(text)) => {
                        app.text(&text);
                        return EventResult::HANDLED_REDRAW;
                    }
                    Ok(None) | Err(_) => return EventResult::HANDLED,
                }
            }
        }
        if let Some(binding) = shortcut_binding(ev.logical, mods, editing) {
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
                app.text(text);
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
        use Shortcut as S;
        if repeat
            && !matches!(
                binding,
                S::Key(
                    Key::Left
                        | Key::Right
                        | Key::Up
                        | Key::Down
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Delete
                        | Key::Backspace
                ) | S::Seek(_)
                    | S::StepRate(_)
                    | S::MoveQueue(_)
            )
        {
            return false;
        }
        if self.palette.is_some() {
            return match binding {
                S::Palette | S::Key(Key::Back | Key::Escape) => {
                    self.palette = None;
                    app.key(engine, Key::Escape)
                }
                S::Key(Key::Enter) => {
                    self.palette = None;
                    app.execute_command(engine)
                }
                S::Key(Key::Up | Key::ShiftTab) => app.select_command(engine, false),
                S::Key(Key::Down | Key::Tab) => app.select_command(engine, true),
                S::Key(key) => app.key(engine, key),
                _ => false,
            };
        }
        if app.wants_text() {
            return match binding {
                S::Key(key) => app.key(engine, key),
                _ => false,
            };
        }
        if let S::MoveQueue(direction) = binding {
            return app.move_focused_row(engine, direction);
        }
        // Match render.rs: a wide fullscreen drawer sits alongside the
        // stage. Its controls and the player's both remain keyboard targets.
        let split = app
            .modal
            .as_ref()
            .is_some_and(|m| m.split(app.fullscreen() || app.pip(), app.w, app.player.status.live));
        if app.modal.is_some() && !split {
            return match binding {
                S::Key(key) => app.modal_key(engine, key),
                _ => false,
            };
        }
        match binding {
            S::Palette => {
                self.release_right(app);
                app.open_commands(engine);
                self.palette = Some(app.menu_id);
            }
            S::RefreshList if app.list_refreshable() => return app.key(engine, Key::Refresh),
            S::Key(Key::Right) if app.in_stage() && !app.player.status.live => {
                if !repeat {
                    self.right_held = app.can_boost();
                    app.key(engine, Key::Right);
                    app.notify("快进 5s");
                } else if self.right_held && self.restore_speed.is_none() && app.can_boost() {
                    self.restore_speed = Some(app.player.status.speed);
                    app.media.boost = true;
                    app.dispatch(engine, Action::Run("player.speed", json!(2.)));
                } else {
                    return false;
                }
            }
            S::Key(Key::Left) if app.in_stage() && !app.player.status.live => {
                app.key(engine, Key::Left);
                app.notify("快退 5s");
            }
            S::Key(key @ (Key::Up | Key::Down)) if app.in_stage() => {
                let delta = if key == Key::Up { 5. } else { -5. };
                let percent = (app.player.status.volume * 100. + delta)
                    .round()
                    .clamp(0., 100.);
                app.dispatch(engine, Action::Run("player.volume", json!(percent / 100.)));
                app.volume_notice();
            }
            S::Key(Key::Back) if !app.can_back() => return false,
            S::Key(key) => return app.key(engine, key),
            _ if !app.in_stage() => return false,
            S::Player("player.volume") => {
                app.dispatch(engine, run("player.volume"));
                app.volume_notice();
            }
            S::Player("player.toggle") => app.dispatch(engine, run("player.toggle")),
            _ if app.player.status.live => return false,
            S::Pip => app.dispatch(engine, run("player.pip")),
            S::Help => {
                self.release_right(app);
                app.set_pip(false);
                app.open_shortcut_menu(engine, help_buttons());
            }
            S::Seek(delta) => {
                let target = app.player.status.position_ms.saturating_add_signed(delta);
                app.dispatch(engine, Action::Run("player.seek", json!(target)));
                app.notify(if delta < 0 {
                    "快退 10s"
                } else {
                    "快进 10s"
                });
            }
            S::Jump(tenth) if app.player.status.duration_ms > 0 => {
                let ms = jump_ms(app.player.status.duration_ms, tenth);
                app.dispatch(engine, Action::Run("player.seek", json!(ms)));
                app.notify(format!("跳转 {}%", tenth * 10));
            }
            S::StepRate(direction) => {
                let speed = step_rate(app.player.status.speed, direction);
                self.release_right(app);
                app.dispatch(engine, Action::Run("player.speed", json!(speed)));
                app.notify(format!("倍速 {speed}×"));
            }
            S::Player(name) => {
                let allowed = match name {
                    "player.danmaku" => app.settings["showDanmaku"] == true,
                    "player.subtitles" => app.settings["showSubtitles"] == true,
                    "player.screenshot" => !app.pip(),
                    "player.next" => app.queue.can_next(),
                    "player.prev" => app.queue.can_prev(),
                    "queue.loopA" | "queue.loopB" | "queue.loopClear" => true,
                    _ => false,
                };
                if !allowed {
                    return false;
                }
                if matches!(name, "player.next" | "player.prev") {
                    self.release_right(app);
                }
                app.dispatch(engine, run(name));
            }
            _ => return false,
        }
        true
    }
}

impl App {
    fn can_boost(&self) -> bool {
        let status = &self.player.status;
        self.in_stage()
            && !status.live
            && !status.paused
            && !status.ended
            && status.error.is_none()
            && !status.audio_only
            && !self.pip()
            && !self.wants_text()
            && self.modal.is_none()
            && self.pointer.is_none()
    }

    fn volume_notice(&mut self) {
        let volume = (self.player.status.volume * 100.).round();
        if volume == 0. {
            self.notify("已静音")
        } else {
            self.notify(format!("音量 {volume}%"))
        }
    }

    fn list_refreshable(&self) -> bool {
        !self.fetching
            && !self.appending
            && self.mutation.is_none()
            && match self.screen.route.name {
                "live" => self.screen.route.params["roomId"].is_null(),
                "home" | "ranking" | "following" | "space" | "favorites" | "history" | "later"
                | "messages" | "search" | "downloads" => true,
                _ => false,
            }
    }

    fn modal_key(&mut self, engine: &mut UiEngine, key: Key) -> bool {
        if matches!(self.modal, Some(Modal::Menu(..)))
            && matches!(key, Key::Down | Key::Up | Key::Home | Key::End)
        {
            return self.key(engine, key);
        }
        let lane = match self.modal {
            Some(Modal::Menu(..)) => "action.menu",
            Some(Modal::Drawer(..)) => "drawer",
            _ => "",
        };
        match key {
            Key::Back | Key::Escape | Key::Enter => self.key(engine, key),
            Key::Space if self.focus.is_some() => self.key(engine, key),
            Key::Tab | Key::ShiftTab => {
                self.key(engine, key);
                self.reveal_focus(engine, lane);
                true
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End
                if !lane.is_empty() =>
            {
                if self.scene.scroll(engine, lane, |state| {
                    let height = state.viewport_size()[1];
                    let offset = state.offset()[1];
                    let y = match key {
                        Key::Home => 0.,
                        Key::End => state.max_offset()[1],
                        Key::Up => offset - 48.,
                        Key::Down => offset + 48.,
                        Key::PageUp => offset - height * 0.8,
                        _ => offset + height * 0.8,
                    };
                    state.jump_to([0., y])?;
                    Ok(())
                }) {
                    self.moved()
                }
                true
            }
            _ => false,
        }
    }

    fn move_focused_row(&mut self, engine: &mut UiEngine, direction: i8) -> bool {
        if let Some(modal) = &self.modal
            && !matches!(modal, Modal::Drawer(section) if section == "queue")
        {
            return false;
        }
        let action = |i: usize| {
            self.scene
                .order
                .get(i)
                .and_then(|id| self.scene.actions.get(id))
        };
        let Some(Action::Run("queue.play", row)) = self.focus.and_then(action) else {
            return false;
        };
        let Some(from) = row["index"].as_u64() else {
            return false;
        };
        let Some(to) = from.checked_add_signed(i64::from(direction)) else {
            return false;
        };
        let Some(next) = self.scene.order.iter().position(|id| {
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
        self.reveal_focus(
            engine,
            if self.modal.is_some() {
                "drawer"
            } else {
                "page"
            },
        );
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
        self.editor = Editor::input(String::new());
        let buttons = self.command_buttons();
        self.open_shortcut_menu(engine, buttons);
        // The first retained action is the dismiss region. The heading is
        // read-only, so menu item indices and focus indices start at one.
        self.focus = Some(1);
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

    fn update_commands(&mut self, engine: &mut UiEngine) {
        let Some(Modal::Menu(items, _)) = &self.modal else {
            return;
        };
        if items
            .first()
            .is_some_and(|title| title.label == self.command_heading())
        {
            return;
        }
        let buttons = self.command_buttons();
        if let Some(Modal::Menu(items, _)) = &mut self.modal {
            *items = buttons;
        }
        self.focus = Some(1);
        self.scene.scroll(engine, "action.menu", |state| {
            state.jump_to([0., 0.])?;
            Ok(())
        });
        self.invalidate();
    }

    fn select_command(&mut self, engine: &mut UiEngine, down: bool) -> bool {
        let Some(Modal::Menu(items, _)) = &self.modal else {
            return false;
        };
        let count = items.len().saturating_sub(1);
        if count == 0 {
            return false;
        }
        let current = self.focus.unwrap_or(1).saturating_sub(1);
        let next = (current + if down { 1 } else { count - 1 }) % count;
        self.focus = Some(next + 1);
        self.reveal_focus(engine, "action.menu");
        self.dirty = true;
        true
    }

    fn execute_command(&mut self, engine: &mut UiEngine) -> bool {
        let Some(Modal::Menu(items, _)) = &self.modal else {
            return false;
        };
        let Some(button) = items.get(self.focus.unwrap_or(1)) else {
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

    fn command_buttons(&self) -> Vec<Button> {
        let draft = self.editor.text.trim();
        let query = draft.to_lowercase();
        let mut items = vec![Button::new(self.command_heading(), Action::None)];
        if let Some(action) = jump(draft) {
            items.push(Button::new(format!("直达　{draft}"), action));
        }
        let mut add = |title: &str, keywords: &str, action: Action| {
            let index = format!("{title} {keywords}").to_lowercase();
            if query.split_whitespace().all(|word| index.contains(word)) {
                items.push(Button::new(title, action));
            }
        };
        for (title, keywords, route) in [
            (
                "前往首页",
                "home shouye discover 发现 推荐",
                Route::root("home"),
            ),
            ("前往我的", "me wode 个人中心", Route::root("me")),
            (
                "前往关注动态",
                "following dynamic dongtai 更新",
                Route::root("following"),
            ),
            ("前往搜索", "search sousuo find 查找", Route::root("search")),
            (
                "前往观看历史",
                "history lishi 观看记录",
                Route::root("history"),
            ),
            (
                "前往 B 站云端历史",
                "cloud history 跨设备",
                Route::new("history", json!({"tab":"cloud"})),
            ),
            (
                "前往我的收藏",
                "favorites shoucang cloud 收藏夹 云端",
                Route::root("favorites"),
            ),
            (
                "前往稍后再看",
                "watch later toview 待看",
                Route::root("later"),
            ),
            (
                "前往追番追剧",
                "pgc bangumi anime cinema follow 番剧 影视",
                Route::new("favorites", json!({"tab":"pgc"})),
            ),
            (
                "每日新番时间表",
                "timeline schedule bangumi anime guochuang 国创 排期 放送",
                Route::new("favorites", json!({"tab":"timeline"})),
            ),
            (
                "打开消息中心",
                "messages inbox xiaoxi notify 通知 回复 点赞",
                Route::root("messages"),
            ),
            (
                "打开离线缓存",
                "downloads offline cache huancun 下载",
                Route::root("downloads"),
            ),
            (
                "打开插件管理",
                "plugins chajian extension 扩展",
                Route::root("plugins"),
            ),
            (
                "前往设置",
                "settings shezhi preferences 偏好",
                Route::root("settings"),
            ),
            (
                "关于与诊断",
                "about diagnostics version info 版本 信息",
                Route::new("settings", json!({"section":"diagnostics"})),
            ),
        ] {
            add(title, &format!("页面 {keywords}"), Action::Go(route));
        }
        add(
            "查看快捷键说明",
            "页面 shortcuts hotkey keyboard help 热键 键盘 ?",
            Action::Menu(help_buttons()),
        );
        if self.media.playing() {
            let status = &self.player.status;
            if !status.live {
                add(
                    if status.paused {
                        "继续播放"
                    } else {
                        "暂停播放"
                    },
                    "play pause toggle",
                    run("player.toggle"),
                );
                if self.queue.can_next() {
                    add("播放下一个", "next skip 下一条", run("player.next"));
                }
            }
            if status.stream_info["audioOnly"] != true {
                add(
                    if status.audio_only {
                        "退出纯听模式"
                    } else {
                        "切换纯听模式"
                    },
                    "audio focus 纯音频 省电",
                    Action::Run("player.audioFocus", json!(!status.audio_only)),
                );
            }
            if self.settings["showDanmaku"] == true {
                let on = if status.live {
                    self.live_chat.enabled()
                } else {
                    self.tracks.danmaku_enabled()
                };
                add(
                    if on { "关闭弹幕" } else { "开启弹幕" },
                    "danmaku dm",
                    run("player.danmaku"),
                );
            }
            if self.settings["showSubtitles"] == true && !status.live {
                add(
                    if self.tracks.subtitles_enabled() {
                        "关闭视频字幕"
                    } else {
                        "开启视频字幕"
                    },
                    "subtitle captions cc",
                    run("player.subtitles"),
                );
            }
            add(
                "打开音效插件",
                "plugin audio effect 声效",
                if self.in_stage() {
                    Action::Run("player.more", json!("plugins"))
                } else {
                    Action::Go(Route::root("plugins"))
                },
            );
            for minutes in [15, 30, 60] {
                add(
                    &format!("定时关闭　{minutes} 分钟"),
                    "sleep timer 睡眠",
                    Action::Run("player.timer", json!(minutes)),
                );
            }
            add(
                "定时关闭　播完当前视频停止",
                "sleep timer end",
                Action::Run("player.timerEnd", json!("end-of-track")),
            );
            if self.media.stop_at.as_deref() == Some("end-of-queue")
                || self.queue.extra()["items"]
                    .as_array()
                    .is_some_and(|v| v.len() > 1)
            {
                add(
                    "定时关闭　播完当前队列停止",
                    "sleep timer queue end",
                    Action::Run("player.timerEnd", json!("end-of-queue")),
                );
            }
            if self.media.timer.is_some() || self.media.stop_at.is_some() {
                add(
                    "取消定时关闭",
                    "sleep timer cancel off",
                    Action::Run("player.timer", json!(0)),
                );
            }
            if !self.player.active_nodes().is_empty() {
                add(
                    "全部停用（直通音频输出）",
                    "audio plugins bypass 音效",
                    Action::Run("player.pluginBypass", json!(true)),
                );
            }
        }
        for (title, mode) in [
            ("外观　跟随系统", "system"),
            ("外观　浅色（纯白）", "light"),
            ("外观　深色", "dark"),
        ] {
            add(
                title,
                &format!("theme appearance 主题 {mode}"),
                Action::Run("settings.update", json!({"themeMode":mode})),
            );
        }
        if !draft.is_empty() {
            for (title, tab) in [("视频", "video"), ("UP 主", "user"), ("直播", "live")] {
                items.push(Button::new(
                    format!("搜索{title}「{draft}」"),
                    Action::Go(Route::new(
                        "search",
                        json!({"query":draft,"tab":tab,"literal":true}),
                    )),
                ));
            }
        }
        items
    }
}

fn jump(input: &str) -> Option<Action> {
    if !crate::search_ui::is_jump(input) {
        return None;
    }
    // Bare IDs are literal on the search page but direct jumps in the palette.
    // Reuse the same URL validation, time/part parsing and short-link resolver.
    let url = if input.contains('/') {
        input.to_owned()
    } else {
        let id = input.to_ascii_lowercase();
        let path = if id.starts_with("ep") || id.starts_with("ss") {
            "bangumi/play"
        } else {
            "video"
        };
        format!("https://www.bilibili.com/{path}/{input}")
    };
    Some(
        match crate::search_ui::submit(&Route::root("search"), &url) {
            Action::Replace(route) => Action::Go(route),
            other => other,
        },
    )
}

fn help_buttons() -> Vec<Button> {
    let mut items = vec![Button::new("快捷键说明", Action::None)];
    items.extend(
        HELP.iter()
            .map(|(key, label)| Button::new(format!("{key}　　{label}"), Action::None)),
    );
    items.push(Button::new("关闭", run("ui.dismiss")));
    items
}

const HELP: &[(&str, &str)] = &[
    ("Space / K", "播放 / 暂停"),
    ("← / →", "快退 / 快进 5 秒"),
    ("J / L", "快退 / 快进 10 秒"),
    ("0–9", "跳转至 0%–90% 进度"),
    ("[ / ]", "降低 / 提高播放速度"),
    ("长按 →", "2.0× 倍速快进（松手恢复）"),
    ("↑ / ↓", "增大 / 减小音量"),
    ("M", "静音 / 取消静音"),
    ("F", "切换全屏"),
    ("D", "开关弹幕（开启弹幕后可用）"),
    ("C", "开关字幕（开启字幕后可用）"),
    ("S", "截取当前画面（PNG）"),
    ("Esc", "关闭面板 / 退出全屏"),
    ("A", "设定 A-B 循环起点"),
    ("B", "设定 A-B 循环终点"),
    ("X", "清除 A-B 循环"),
    ("N / P", "下一个 / 上一个"),
    ("Alt + ↑ / ↓", "调整队列顺序（聚焦队列时）"),
    ("Ctrl / Cmd + K", "打开快捷命令"),
    ("Ctrl / Cmd + Shift + M", "桌面端小窗置顶"),
    ("R", "刷新当前列表"),
    ("?", "快捷键说明（播放页）"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use Shortcut as S;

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
        app.dispatch(&mut engine, Action::Menu(help_buttons()));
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
        assert_eq!(app.focus, Some(1));
        keys.press(&mut app, &mut engine, S::Key(Key::Up), false);
        assert_eq!(app.focus, Some(3));
        keys.press(&mut app, &mut engine, S::Key(Key::Enter), false);
        assert_eq!(app.screen.route.name, "search");
        assert_eq!(app.screen.route.params["tab"], "live");
        assert_eq!(app.screen.route.params["query"], "测试音乐");
        assert!(!app.wants_text() && app.modal.is_none());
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
            .block_on(app.host.dispatch("settings.update", json!({"enablePlayQueue": true})))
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
        let page = app.queue.page();
        for block in page.blocks {
            if let Block::Row {
                action: action @ Action::Run("queue.play", _),
                ..
            } = block
            {
                let node = app.scene.layer(&mut engine, app.scene.root, 100., 40.);
                app.scene.actions.insert(node, action);
                app.scene.order.push(node);
            }
        }
        app.modal = Some(Modal::Drawer("queue".into()));
        assert!(!keys.press(&mut app, &mut engine, S::MoveQueue(1), false));
        app.focus = Some(0);
        assert!(!keys.press(&mut app, &mut engine, S::MoveQueue(-1), false));
        assert!(keys.press(&mut app, &mut engine, S::MoveQueue(1), false));
        assert_eq!(app.focus, Some(1));
        let queue = app.queue.extra();
        assert_eq!(queue["items"][1]["videoId"], "BV1FIXTURE001");
        assert_eq!(queue["currentIndex"], 1);
        assert!(!keys.press(&mut app, &mut engine, S::MoveQueue(1), false));
    }
}
