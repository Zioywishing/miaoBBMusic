//! Owner-thread application adapter. Only semantic changes reach the program.
//! The fixture tree below is a separate, read-only consumer of mounted state.
#![forbid(unsafe_code)]

use super::App;
use lim_ui_core::UiEngine;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Focus {
    HideGrid,
    SaveDraft,
    Focus,
    Blur,
    Keep,
}

impl App {
    pub(super) fn platform_editor_focus(
        &mut self,
        engine: &mut UiEngine,
        id: u64,
        focused: bool,
    ) -> bool {
        let conn = lim_input::ImeConnectionId(id);
        // A late callback must never affect the replacement editable.
        if self.host_io.active_ime_connection() != Some(conn) {
            return false;
        }
        if let Some(target) = self.active_ts_text_target()
            && target.connection_id == Some(conn)
        {
            if !focused {
                return self.blur_ts_text_input(engine);
            }
            if target.suppress_soft_keyboard {
                let _ = self.dispatch_ts_text_host_event(engine, "focus", target.controller_id);
                return true;
            }
            return false;
        }
        let event = json!({
            "op":"focus", "focused":focused, "composer":self.discussion.composer.is_some(),
            "grid":self.discussion.grid, "sending":self.discussion.sending, "wantsText":self.wants_text()
        });
        match self.scene.script.program().platform::<Focus>(&event) {
            Ok(Focus::HideGrid) => self.show_grid(false),
            Ok(Focus::SaveDraft) => self.close_comment(true),
            Ok(Focus::Focus) => self.focus_search(),
            Ok(Focus::Blur) => self.blur(),
            Ok(Focus::Keep) => return false,
            Err(error) => {
                eprintln!("{error}");
                return false;
            }
        }
        true
    }
}

#[cfg(target_os = "android")]
pub(super) use presentation::{PlatformView, Session};

#[cfg(target_os = "android")]
mod presentation {
    use super::*;
    use crate::{image_view::ImageRole, model::Page, platform::PlatformCommand};
    use anyhow::{Context, Result};
    use lim_ui_core::{UiEngine, skia_safe as sk};
    use miaobb_native_core::infrastructure::image_variants::ImageTier;
    use serde::Serialize;
    use std::rc::{Rc, Weak};

    #[derive(Clone, Copy, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Facts {
        op: &'static str,
        route: &'static str,
        narrow: bool,
        dark: bool,
        hero: bool,
        room: bool,
        pending: bool,
        fullscreen: bool,
        stage: bool,
        attached: bool,
        portrait: bool,
        auto_rotate: Option<bool>,
        locked: bool,
        modal: bool,
        editing: bool,
        audio_only: bool,
        paused: bool,
        ended: bool,
        failed: bool,
        loading: bool,
        transition: bool,
        published: bool,
        force: bool,
    }

    #[derive(Clone, Copy, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Policy {
        allow_rotation: bool,
        keep_screen_on: bool,
        light_status_bar: bool,
        light_nav_bar: bool,
        keep_search: bool,
        playing: bool,
        session: Delivery,
        background_ms: u32,
    }

    #[derive(Clone, Copy, Deserialize)]
    #[serde(rename_all = "camelCase")]
    enum Delivery {
        Stop,
        Wait,
        Publish,
    }

    pub(in crate::app) enum Session<'a> {
        Stop,
        Wait,
        Publish {
            title: &'a str,
            artist: &'a str,
            cover: &'a str,
            position: u64,
            duration: u64,
            speed: f32,
            playing: bool,
            loading: bool,
            live: bool,
            can_prev: bool,
            can_next: bool,
        },
    }

    #[derive(Default)]
    pub(in crate::app) struct PlatformView {
        policy: Option<(Facts, Policy)>,
        page: Weak<Page>,
        hero: bool,
        window: Option<WindowSnapshot>,
        editor: Option<EditorSnapshot>,
    }

    impl PlatformView {
        // Page edits use Rc::make_mut, invalidating the weak identity. Avoid
        // scanning the feed on every pointer move, frame or decoder tick.
        fn resolve(&mut self, app: &App, published: bool, force: bool) -> Result<(Facts, Policy)> {
            if self.page.as_ptr() != Rc::as_ptr(&app.screen.page) {
                self.page = Rc::downgrade(&app.screen.page);
                self.hero = app.screen.page.poster.is_some();
            }
            let status = &app.player.status;
            let facts = Facts {
                op: "presentation",
                route: app.screen.route.name,
                narrow: app.w <= crate::chrome_metrics::NARROW,
                dark: app
                    .retained
                    .map_or(app.override_dark || app.system_dark, |(p, _)| p.dark),
                hero: self.hero,
                room: !app.screen.route.params["roomId"].is_null(),
                pending: app.loading,
                fullscreen: app.fullscreen(),
                stage: app.in_stage(),
                attached: app.media.playing(),
                portrait: app.portrait_video(),
                auto_rotate: app.settings["autoRotateFullscreen"].as_bool(),
                locked: app.media.locked,
                modal: app.has_active_modal(),
                editing: app.wants_text(),
                audio_only: status.audio_only,
                paused: status.paused,
                ended: status.ended,
                failed: status.error.is_some(),
                loading: status.loading,
                transition: app.media.transition.is_some(),
                published,
                force,
            };
            if let Some(pair) = self.policy
                && pair.0 == facts
            {
                return Ok(pair);
            }
            let policy = app.scene.script.program().platform::<Policy>(&facts)?;
            self.policy = Some((facts, policy));
            Ok((facts, policy))
        }

        pub(in crate::app) fn background_ms(&self) -> Option<u64> {
            self.policy
                .map(|(_, policy)| u64::from(policy.background_ms))
        }

        pub(in crate::app) fn rotate(&mut self, app: &mut App, fullscreen: bool) -> Result<()> {
            // Revalidate the asynchronous sensor request against current state,
            // even if its window presentation has not been painted yet.
            let published = self.policy.is_some_and(|(facts, _)| facts.published);
            if self.resolve(app, published, false)?.1.allow_rotation {
                app.set_fullscreen(fullscreen);
            }
            Ok(())
        }

        pub(in crate::app) fn collect<'a>(
            &mut self,
            app: &'a mut App,
            engine: &mut UiEngine,
            after_paint: bool,
            published: bool,
            force: bool,
            out: &mut Vec<PlatformCommand>,
        ) -> Result<Session<'a>> {
            let (facts, policy) = self.resolve(app, published, force)?;
            if after_paint {
                let window = WindowSnapshot {
                    density: app.dpr,
                    back: app.can_back(),
                    hand: app.pointer_active(),
                    fullscreen: facts.fullscreen,
                    keep_screen_on: policy.keep_screen_on,
                    in_stage: facts.stage,
                    auto_rotate_fullscreen: policy.allow_rotation,
                    portrait_video: facts.portrait,
                    screen_locked: facts.locked,
                    light_status_bar: policy.light_status_bar,
                    light_nav_bar: policy.light_nav_bar,
                };
                let prev_window = self.window.replace(window);
                // Only emit "present" when window-level attributes actually changed; ignore per-frame
                // video rect interpolation during 320ms fullscreen/cover transitions.
                if prev_window.is_none_or(|prev| {
                    prev.back != window.back
                        || prev.hand != window.hand
                        || prev.fullscreen != window.fullscreen
                        || prev.keep_screen_on != window.keep_screen_on
                        || prev.in_stage != window.in_stage
                        || prev.auto_rotate_fullscreen != window.auto_rotate_fullscreen
                        || prev.portrait_video != window.portrait_video
                        || prev.screen_locked != window.screen_locked
                        || prev.light_status_bar != window.light_status_bar
                        || prev.light_nav_bar != window.light_nav_bar
                }) {
                    out.push(PlatformCommand::PresentWindow {
                        video_rect: app.video_rect().unwrap_or_default(),
                        back: window.back,
                        hand: window.hand,
                        fullscreen: window.fullscreen,
                        keep_screen_on: window.keep_screen_on,
                        in_stage: window.in_stage,
                        auto_rotate_fullscreen: window.auto_rotate_fullscreen,
                        portrait_video: window.portrait_video,
                        screen_locked: window.screen_locked,
                        light_status_bar: window.light_status_bar,
                        light_nav_bar: window.light_nav_bar,
                    });
                }

                let frame = editor_frame(engine, app)?;
                let field = frame.as_ref().map(|item| item.snapshot);
                let prev_editor = self.editor.replace(field.unwrap_or_default());
                let prev_active = prev_editor.filter(|e| e.id != 0);
                let rescale =
                    prev_window.is_some_and(|w| (w.density - window.density).abs() > 1e-4);
                let created = field.map(|f| f.id) != prev_active.map(|f| f.id);
                let (selection_base, caret) = if let Some(item) = frame.as_ref().filter(|_| created)
                {
                    (item.selection_base_utf16, item.caret_utf16)
                } else {
                    (0, 0)
                };

                // Strictly emit PositionEditor BEFORE DecorateComment so HostCommandDispatcher creates or
                // rescales the matching LimEditText before attaching comment emote ImageSpans.
                if prev_active != field || (rescale && field.is_some()) {
                    let f = field.unwrap_or_default();
                    let (initial, hint) = if let Some(item) = frame.as_ref().filter(|_| created) {
                        (Some(item.initial_text.clone()), Some(item.hint.clone()))
                    } else {
                        (None, None)
                    };
                    out.push(PlatformCommand::PositionEditor {
                        id: f.id,
                        initial,
                        hint,
                        bounds: f.bounds,
                        top: f.top,
                        alpha: f.alpha,
                        size: f.size,
                        ink: f.ink,
                        muted: f.muted,
                        active: f.active,
                        search: f.search,
                        multiline: f.multiline,
                        comment: f.comment,
                        grid: f.grid,
                        sending: f.sending,
                        selection_base,
                        caret,
                    });
                }

                if let Some(item) = frame.as_ref()
                    && !created
                    && let Some(sync) = item.programmatic_sync.as_ref()
                {
                    out.push(PlatformCommand::CorrectEditor {
                        id: item.snapshot.id,
                        revision: 0,
                        text: sync.text.clone(),
                        base: sync.base,
                        extent: sync.extent,
                        comp_start: sync.comp_start,
                        comp_end: sync.comp_end,
                    });
                }

                if let Some(f) = field
                    && f.comment
                {
                    if created || rescale {
                        app.discussion.emotes.decorated.clear();
                    }
                    for (token, item) in &app.discussion.emotes.used {
                        if app.discussion.emotes.decorated.contains(token)
                            || !app.editor.text.contains(token)
                        {
                            continue;
                        }
                        let Some(url) = item["url"].as_str() else {
                            continue;
                        };
                        if let Some(image) =
                            app.images
                                .request_for_role(url, ImageRole::Emote, ImageTier::Small)
                            && let Some(data) = image.encode(None, sk::EncodedImageFormat::PNG, 100)
                        {
                            out.push(PlatformCommand::DecorateComment {
                                id: f.id,
                                token: token.clone(),
                                png_bytes: data.as_bytes().to_vec(),
                            });
                            app.discussion.emotes.decorated.insert(token.clone());
                        }
                    }
                }
            } else if !policy.keep_search && self.editor.is_some_and(|e| e.id != 0 && e.search) {
                // Remove the old overlay before the next buffer swap.
                self.editor = None;
                out.push(PlatformCommand::PositionEditor {
                    id: 0,
                    initial: None,
                    hint: None,
                    bounds: [0.; 4],
                    top: 0.,
                    alpha: 0.,
                    size: 0.,
                    ink: 0,
                    muted: 0,
                    active: false,
                    search: false,
                    multiline: false,
                    comment: false,
                    grid: false,
                    sending: false,
                    selection_base: 0,
                    caret: 0,
                });
            }
            let status = &app.player.status;
            Ok(match policy.session {
                Delivery::Stop => Session::Stop,
                Delivery::Wait => Session::Wait,
                Delivery::Publish => Session::Publish {
                    title: &app.media.title,
                    artist: app.queue.controller()["author"]
                        .as_str()
                        .unwrap_or_default(),
                    cover: &app.media.cover,
                    position: status.position_ms,
                    duration: status.duration_ms,
                    speed: status.speed as f32,
                    playing: policy.playing,
                    loading: status.loading,
                    live: status.live,
                    can_prev: app.queue.can_prev(),
                    can_next: app.queue.can_next(),
                },
            })
        }
    }

    impl App {
        pub(in crate::app) fn session_artwork(&mut self, cover: &str) -> Option<sk::Image> {
            self.images
                .request_for_role(cover, ImageRole::Artwork, ImageTier::Medium)
        }

        #[cfg(target_os = "android")]
        pub(in crate::app) fn trace_playback(&mut self, trace: bool) {
            self.player.set_trace_frames(trace);
        }

        pub(in crate::app) fn clear_external_video_frame(&mut self) {
            if self.media.frame.take().is_some() {
                self.dirty = true;
            }
        }
    }
    #[derive(Clone, Copy, PartialEq)]
    struct WindowSnapshot {
        density: f32,
        back: bool,
        hand: bool,
        fullscreen: bool,
        keep_screen_on: bool,
        in_stage: bool,
        auto_rotate_fullscreen: bool,
        portrait_video: bool,
        screen_locked: bool,
        light_status_bar: bool,
        light_nav_bar: bool,
    }

    #[derive(Clone, Copy, PartialEq, Default)]
    struct EditorSnapshot {
        id: u64,
        bounds: [f32; 4],
        top: f32,
        alpha: f32,
        size: f32,
        ink: i32,
        muted: i32,
        active: bool,
        search: bool,
        multiline: bool,
        comment: bool,
        grid: bool,
        sending: bool,
    }

    struct ProgrammaticEditorSync {
        text: String,
        base: i32,
        extent: i32,
        comp_start: i32,
        comp_end: i32,
    }

    struct ResolvedEditorFrame {
        snapshot: EditorSnapshot,
        initial_text: String,
        hint: String,
        selection_base_utf16: i32,
        caret_utf16: i32,
        programmatic_sync: Option<ProgrammaticEditorSync>,
    }

    fn editor_frame(engine: &mut UiEngine, app: &mut App) -> Result<Option<ResolvedEditorFrame>> {
        if let Some(target) = app.active_ts_text_target() {
            if !engine.contains_node(target.node_id) {
                app.detach_ts_text_input();
                app.close_input_session();
                return Ok(None);
            }
            let Some(mut rect) = app.scene.bounds(engine, target.node_id) else {
                app.detach_ts_text_input();
                app.close_input_session();
                return Ok(None);
            };
            let prog_dirty = app
                .scene
                .script
                .text_input_bridge()
                .borrow_mut()
                .take_programmatic_dirty();
            let (id, search, multiline) = app.input_connection()?;
            let size_on_page = engine.layout(target.node_id)?.size;
            rect = sk::Rect::from_xywh(
                if search {
                    rect.left
                } else {
                    rect.center_x() - size_on_page.width * 0.5
                },
                rect.center_y() - size_on_page.height * 0.5,
                size_on_page.width,
                size_on_page.height,
            );
            let value = app
                .scene
                .script
                .text_input_store()
                .borrow()
                .value(target.controller_id)
                .cloned();
            let (initial_text, selection_base_utf16, caret_utf16, programmatic_sync) = match value {
                Some(val) => {
                    let sync = prog_dirty.then(|| ProgrammaticEditorSync {
                        text: val.text.clone(),
                        base: val.selection.base as i32,
                        extent: val.selection.extent as i32,
                        comp_start: val.composing.map_or(-1, |r| r.start as i32),
                        comp_end: val.composing.map_or(-1, |r| r.end as i32),
                    });
                    (
                        val.text,
                        val.selection.base as i32,
                        val.selection.extent as i32,
                        sync,
                    )
                }
                None => (String::new(), 0, 0, None),
            };
            return Ok(Some(ResolvedEditorFrame {
                snapshot: EditorSnapshot {
                    id,
                    bounds: [rect.left, rect.top, rect.width(), rect.height()],
                    top: if search {
                        app.retained.map_or(0., |(_, top)| top)
                    } else {
                        0.
                    },
                    size: target.font_size,
                    alpha: if search && app.previous.is_some() {
                        app.search_flight.as_ref().map_or(1., |f| f.text_alpha())
                    } else {
                        1.
                    },
                    ink: target.ink_argb,
                    muted: target.muted_argb,
                    active: true,
                    search,
                    multiline,
                    comment: false,
                    grid: target.suppress_soft_keyboard,
                    sending: false,
                },
                initial_text,
                hint: target.placeholder,
                selection_base_utf16,
                caret_utf16,
                programmatic_sync,
            }));
        }
        let Some((node, size, ink, muted, ref hint)) = app.scene.field else {
            app.close_input_session();
            return Ok(None);
        };
        let hint = hint.clone();
        let mut rect = app
            .scene
            .bounds(engine, node)
            .context("input node is no longer mounted")?;
        let (id, search, multiline) = app.input_connection()?;
        let size_on_page = engine.layout(node)?.size;
        rect = sk::Rect::from_xywh(
            if search {
                rect.left
            } else {
                rect.center_x() - size_on_page.width * 0.5
            },
            rect.center_y() - size_on_page.height * 0.5,
            size_on_page.width,
            size_on_page.height,
        );
        let argb = |c: sk::Color| i32::from_be_bytes([c.a(), c.r(), c.g(), c.b()]);
        let comment = app.discussion.composer.is_some();
        let text = &app.editor.text;
        let utf16_at = |byte_offset: usize| -> i32 {
            text.get(..byte_offset.min(text.len()))
                .unwrap_or(text)
                .encode_utf16()
                .count() as i32
        };
        let (selection_base_utf16, caret_utf16) = if app.editor.all {
            (0, text.encode_utf16().count() as i32)
        } else {
            let extent = utf16_at(app.editor.cursor);
            let base = app.editor.anchor.map_or(extent, utf16_at);
            (base, extent)
        };
        Ok(Some(ResolvedEditorFrame {
            snapshot: EditorSnapshot {
                id,
                bounds: [rect.left, rect.top, rect.width(), rect.height()],
                top: if search {
                    app.retained.map_or(0., |(_, top)| top)
                } else {
                    0.
                },
                size,
                alpha: if search && app.previous.is_some() {
                    app.search_flight.as_ref().map_or(1., |f| f.text_alpha())
                } else {
                    1.
                },
                ink: argb(ink),
                muted: argb(muted),
                active: app.wants_text(),
                search,
                multiline,
                comment,
                grid: app.discussion.grid,
                sending: app.discussion.sending,
            },
            initial_text: app.editor.text.clone(),
            hint,
            selection_base_utf16,
            caret_utf16,
            programmatic_sync: None,
        }))
    }
}

#[cfg(all(target_os = "android", feature = "fixtures"))]
mod fixtures {
    use super::*;
    use crate::{app::navigation::Modal, model::Action};
    use lim_ui_core::{UiEngine, skia_safe as sk};
    use serde_json::Value;
    fn safe_props(v: &Value) -> Value {
        // Avoid text, credentials, media URLs, identifiers from accounts, etc.
        const FIELDS: &[&str] = &[
            "glassMode",
            "showSearchHistory",
            "section",
            "showFollowingNav",
            "showRankingNav",
            "showLiveNav",
            "showMessagesNav",
            "showDownloadsNav",
            "showComments",
            "showCommentBadges",
            "showRelated",
            "enableMiniPlayer",
            "enablePlayerGestures",
            "autoRotateFullscreen",
            "enablePlayQueue",
            "restoreQueueOnLaunch",
            "preferredVideoQuality",
            "preferredVideoQualityWifi",
            "preferredVideoQualityCellular",
            "preferredAudioQuality",
            "subtitlePreferredLan",
            "showDanmaku",
            "showSubtitles",
            "showVideoChapters",
            "sessionExpired",
            "navOpen",
            "blocklistOpen",
            "shortcutsOpen",
            "storageOpen",
            "diagnosticsOpen",
            "watchBrowse",
            "watchInfo",
            "watchTab",
            "part",
            "issue",
            "player",
            "commentSort",
            "panel",
            "action",
            "shortcuts",
            "sortMode",
            "orderType",
            "folderId",
            "nodeId",
            "sectionId",
            "tab",
            "standalone",
            "feedType",
            "order",
            "sort",
            "category",
            "board",
            "type",
            "mode",
            "page",
            "freshIdx",
            "qualityMenu",
            "showHomeCategories",
            "showSearchDiscovery",
            "themeMode",
            "navigationMode",
            "watchSide",
            "watchMobile",
            "watchQueue",
            "watchCommentsSeen",
            "autoNext",
            "drawerManageScenes",
            "descriptionOpen",
            "expandedInfo",
            "aspectRatio",
            "mirrorHorizontal",
            "index",
            "startMs",
            "enabled",
            "value",
            "key",
            "op",
            "speed",
            "kind",
            "folder",
            "line",
            "task",
            "actionId",
            "cancelTask",
            "saveArtifact",
            "preset",
            "delta",
            "partId",
            "id",
            "rooms",
            "roomId",
            "extension",
            "method",
            "settingsSection",
            "autoReply",
            "liked",
            "like",
        ];
        if !v.is_object() {
            return match v {
                Value::Bool(_) | Value::Number(_) => v.clone(),
                Value::String(t)
                    if t.len() <= 38
                        && t.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c)) =>
                {
                    v.clone()
                }
                _ => Value::Null,
            };
        }
        let mut out = serde_json::Map::new();
        for &key in FIELDS {
            let val = safe_props_scalar(&v[key]);
            if key == "value" && val.is_string() {
                continue;
            }
            if !val.is_null() {
                out.insert(key.into(), val);
            }
        }
        Value::Object(out)
    }

    fn safe_props_scalar(v: &Value) -> Value {
        if v.is_object() || v.is_array() {
            Value::Null
        } else {
            safe_props(v)
        }
    }

    fn describe(action: &Action) -> (String, Value) {
        let (name, props) = match action {
            Action::Go(r) => (format!("go.{}", r.name), safe_props(&r.params)),
            Action::Replace(r) => (format!("replace.{}", r.name), safe_props(&r.params)),
            Action::Back => ("back".into(), Value::Null),
            Action::Refresh => ("refresh".into(), Value::Null),
            Action::Play {
                part_id, start_ms, ..
            } => (
                "play".into(),
                safe_props(&json!({"partId":part_id,"startMs":start_ms})),
            ),
            Action::Live { .. } => ("live".into(), Value::Null),
            // Stable names in the read-only tablet fixture protocol.
            Action::Run("ui.control", v) => {
                let fields = match v["kind"].as_str().unwrap_or_default() {
                    "episodeTab" => json!({"watchQueue":v["tab"]}),
                    "searchFilters" => json!({"filterOpen":v["value"]}),
                    "chooseList" => json!({"drawerQueueTab":v["tab"]}),
                    "chooseSeason" => json!({"drawerSeason":v["index"]}),
                    "drawerReorder" => json!({"drawerReorder":v["enabled"]}),
                    // Mirror the old object shape. Never echo the input.
                    "findEpisode" => json!({}),
                    "sortComments" => json!({"commentSort":v["order"]}),
                    "aspect" => json!({"aspectRatio":v["ratio"]}),
                    "mirror" => json!({"mirrorHorizontal":v["enabled"]}),
                    "scenes" => json!({"drawerManageScenes":v["enabled"]}),
                    "expandedInfo" | "descriptionOpen" => {
                        json!({(v["kind"].as_str().unwrap()):v["value"]})
                    }
                    "photo" => json!({"index":v["index"]}),
                    _ => Value::Null,
                };
                ("ui.params".into(), safe_props(&fields))
            }
            Action::Run("ui.favorite" | "ui.comments" | "ui.dismissSuggestions", v) => {
                ("ui.params".into(), safe_props(v))
            }
            Action::Run(key, v) => (key.to_string(), safe_props(v)),
            Action::Menu(b) => (
                "menu".into(),
                json!(
                    b.iter()
                        .take(16)
                        .map(|b| describe(&b.action).0)
                        .collect::<Vec<_>>()
                ),
            ),
            Action::Confirm(_, a) => (format!("confirm.{}", describe(a).0), Value::Null),
            Action::Input { submit, .. } => (format!("input.{}", describe(submit).0), Value::Null),
            Action::None => ("slider".into(), Value::Null),
        };
        (name, props)
    }

    // Only built-in fixture scene names are public. Saved names may be user text.
    fn extension(item: &Value, task: &Value) -> Value {
        let st = &item["stats"];
        let scene = item["graph"]["active"].as_str().filter(|name| {
            matches!(
                *name,
                "" | "原始分轨" | "人声空间" | "人声升调" | "伴奏增强"
            )
        });
        let values = item["values"]
            .as_array()
            .map(|v| v.iter().map(Value::as_f64).collect::<Vec<_>>());
        let status = |v: &Value| {
            v.as_str()
                .filter(|s| {
                    s.len() <= 160
                        && s.chars()
                            .all(|c| c.is_alphanumeric() || " ，。·-_".contains(c))
                })
                .map(str::to_owned)
        };
        let mut out = json!({
            "id":safe_props_scalar(&item["id"]), "kind":safe_props_scalar(&item["kind"]),
            "version":safe_props_scalar(&item["version"]), "videoStatus":status(&item["videoStatus"]),
            "savedScenes":item["graph"]["saved"].as_array().map(Vec::len),
            "scene":scene, "values":values, "windowState":status(&st["windowState"]),
            "controllerRunning":task["running"].as_bool(), "controllerCancelled":task["cancelled"].as_bool(),
            "controllerError":task["failed"].as_bool(), "artifact":task["artifact"]["bytes"].as_u64(),
            "taskDone":item["task"].as_object().is_some_and(|t|!t.is_empty()),
            "error":!item["error"].as_str().unwrap_or("").is_empty(),
        });
        for (source, fields) in [
            (
                item,
                &[
                    "connected",
                    "enabled",
                    "bundled",
                    "rollback",
                    "signed",
                    "order",
                    "running",
                ][..],
            ),
            (
                st,
                &[
                    "windowsSkipped",
                    "windowErrors",
                    "blocks",
                    "misses",
                    "ready",
                    "changed",
                    "frames",
                    "windowsReady",
                    "changedFrames",
                    "processedFrames",
                ][..],
            ),
        ] {
            for &key in fields {
                let v = &source[key];
                out[key] = if v.is_boolean() || v.is_number() {
                    v.clone()
                } else {
                    Value::Null
                };
            }
        }
        out
    }

    impl App {
        // The engine synchronizes its spatial query cache. No mutable application
        // reference, command sink, controller calls or simulated actions are needed.
        pub(in crate::app) fn fixture_tree(&self, engine: &mut UiEngine) -> Option<Value> {
            if !self.fixture {
                return None;
            }
            let app = self;
            let ids = app
                .scene
                .order
                .iter()
                .chain(app.scene.sliders.keys())
                .copied();
            let focus = app
                .focus
                .and_then(|id| app.scene.actions.get(&id))
                .map(describe);
            let mut targets = vec![];
            let dpr = app.dpr;
            for id in ids {
                let Ok(layout) = engine.layout(id) else {
                    continue;
                };
                let size = layout.size;
                let Ok(spatial) = engine.spatial_snapshot(app.scene.viewport) else {
                    continue;
                };
                let Ok(r) =
                    spatial.map_rect(Some(id), None, sk::Rect::from_wh(size.width, size.height))
                else {
                    continue;
                };
                let l = r.left.max(0.);
                let t = r.top.max(0.);
                let w = r.right.min(app.w) - l;
                let h = r.bottom.min(app.h) - t;
                if w < 2. || h < 2. {
                    continue;
                }
                // An overlay, a clipped scroller or another target may cover the center.
                let Some((x, y)) = [(0.5, 0.5), (0.22, 0.5), (0.8, 0.5), (0.5, 0.8), (0.5, 0.2)]
                    .into_iter()
                    .map(|(a, b)| (l + w * a, t + h * b))
                    .find(|&(x, y)| {
                        spatial
                            .hit_test(sk::Point::new(x, y))
                            .iter()
                            .find(|hit| app.scene.actions.contains_key(&hit.node))
                            .is_some_and(|hit| hit.node == id)
                    })
                else {
                    continue;
                };
                let Some(a) = app.scene.actions.get(&id) else {
                    continue;
                };
                let (name, props) = describe(a);
                targets.push(json!([
                    name,
                    props,
                    (x * dpr).round() as i32,
                    (y * dpr).round() as i32,
                    (w * dpr).round() as i32,
                    (h * dpr).round() as i32
                ]));
            }
            let p = &app.player.status;
            let modal = match &app.modal {
                Some(Modal::Input(_, _)) => "input".into(),
                Some(Modal::Confirm(_, _)) => "confirm".into(),
                Some(Modal::Menu(_, _)) => "menu".into(),
                Some(Modal::Drawer(s)) => format!(
                    "drawer.{}",
                    safe_props_scalar(&json!(s)).as_str().unwrap_or_default()
                ),
                Some(Modal::Update(_)) => "update".into(),
                None => String::new(),
            };
            let scroll: serde_json::Map<_, _> = app
                .scene
                .lanes
                .iter()
                .map(|(k, v)| {
                    (
                        k.to_string(),
                        json!([v.state.offset(), v.state.max_offset()]),
                    )
                })
                .collect();
            let mut ext = vec![];
            for item in app.extensions.items() {
                let task = app
                    .controllers
                    .task(item["id"].as_str().unwrap_or_default());
                ext.push(extension(item, task));
            }
            let mut unread = serde_json::Map::new();
            for key in ["at", "reply", "like", "system", "total"] {
                if let Some(count) = app.inbox.counts[key].as_u64() {
                    unread.insert(key.to_owned(), json!(count));
                }
            }
            let part = match &app.media.current {
                Some(Action::Play { part_id, .. }) => safe_props_scalar(&json!(part_id)),
                _ => Value::Null,
            };
            let mut state = json!({"unread":if app.inbox.counts.is_object() { Value::Object(unread) } else { Value::Null },"portalEpoch":app.following.epoch,"navigation":app.scene.script.read_live_nav_inspect(engine),"overlayCount":app.controllers.overlays(app.media.controller_epoch,p.position_ms).len(),"route":app.screen.route.name,"params":safe_props(&{let mut display = app.screen.projection().params;if app.tray_view.is_object(){crate::app::merge(&mut display,app.tray_view.clone());}display}),
        "modal":modal,"focus":focus,"ready":app.settled(),"busy":app.loading||app.mutation.is_some(),
        "error":app.error.is_some(),"auth":app.auth["status"]=="authenticated","settings":safe_props(&app.settings),
        "suggestions":app.suggestions["_suggestions"].as_array().map_or(0,Vec::len),"editing":app.wants_text(),"length":app.active_input_text().map_or(0, |t| t.chars().count()),
        "full":app.fullscreen(),"locked":app.media.locked,"stage":app.in_stage(),"video":app.media.playing(),
        "part":part,"live":p.live,"offline":p.offline,"paused":p.paused,"frame":p.video_ready,
        "position":p.position_ms,"duration":p.duration_ms,"speed":p.speed,"volume":p.volume,"audioOnly":p.audio_only,
        "quality":p.quality,"line":p.line,"playerError":p.error.is_some(),
        "queue":app.queue.reading().items.len(),
        "images":app.scene.images.len(),"bound":app.scene.images.iter().filter(|i|i.stage.has_visual()).count(),
        "width":(app.w*dpr).round(),"height":((app.h - app.keyboard.height).max(0.) * dpr).round(),
        "extensions":ext,"scroll":scroll,"targets":targets});
            if app.screen.route.name == "image" {
                state["galleryZoom"] = json!(app.scene.viewer.zoom());
            }
            Some(state)
        }
    }
}
