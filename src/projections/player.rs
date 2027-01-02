//! Pure non-drawing data projections and host-authoritative action resolvers
//! for `PlayerStage`, `PlayerControls`, and `CommandPalette`.
//!
//! Architecture invariants:
//! - Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw URLs/paths/tokens.
//! - High-frequency playback progress ticks are driven by `StageSurfaceStore` native slots,
//!   never triggering full JSON rebuilds on every tick.

#![forbid(unsafe_code)]

use serde_json::{Map, Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::PlayerActionOp},
    model::Action,
    playback::Status,
};

const MIN_SPEED: f64 = 0.25;
const MAX_SPEED: f64 = 4.0;
const MAX_SEEK_RELATIVE_MS: i64 = 3_600_000;

/// Host command emitted by `resolve_player_action`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PlayerHostCommand {
    Action(Action),
    ScrubPreview(Option<u64>),
    SetControlsVisible(bool),
    OpenDrawer(String),
    SeekRelative(i64),
    None,
}

/// Input facts required to project `PlayerStageProjection` without cloning whole pages.
pub(crate) struct PlayerStageInput<'a> {
    pub active: bool,
    pub is_live_route: bool,
    pub status: &'a Status,
    pub title: &'a str,
    pub poster_url: &'a str,
    pub aspect_ratio: &'a str,
    pub mirror_horizontal: bool,
    pub fullscreen: bool,
    pub pip: bool,
    pub pip_supported: bool,
    pub locked: bool,
    pub controls_visible: bool,
    pub drawer_open: bool,
    pub drawer_split: bool,
    pub boost_active: bool,
    pub gestures_enabled: bool,
    pub scrub_ms: Option<u64>,
    pub scrub_thumb_url: &'a str,
    pub scrub_chapter_title: &'a str,
    pub can_next: bool,
    pub can_prev: bool,
    pub show_danmaku: bool,
    pub danmaku_enabled: bool,
    pub show_subtitles: bool,
    pub subtitles_enabled: bool,
    pub sleep_remaining_minutes: Option<u64>,
    pub sleep_end_of_track: bool,
    pub loop_a: Option<u64>,
    pub loop_b: Option<u64>,
    pub loop_count: u64,
    pub chapters: &'a [Value],
    pub gesture_hud: &'a Value,
    pub auto_next_title: &'a str,
    pub auto_next_seconds: Option<u64>,
    pub live_online: bool,
    pub live_notice: Option<(&'a str, bool)>,
    pub coarse: bool,
    pub reduced: bool,
    pub safe: [f32; 4],
}

fn sanitize_aspect_ratio(raw: &str) -> &'static str {
    match raw.trim() {
        "fill" => "fill",
        "16:9" => "16:9",
        "4:3" => "4:3",
        _ => "fit",
    }
}

fn sanitize_safe(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

fn project_chapters(chapters: &[Value]) -> Vec<Value> {
    chapters
        .iter()
        .filter(|ch| ch.is_object())
        .map(|ch| {
            let from_ms = super::num(&ch["fromMs"]).max(super::num(&ch["from_ms"]));
            json!({ "fromMs": from_ms, "title": super::s(&ch["title"]) })
        })
        .collect()
}

fn project_gesture_hud(raw: &Value) -> Value {
    let mode = match super::s(&raw["mode"]) {
        "seek" => "seek",
        "volume" => "volume",
        "brightness" => "brightness",
        "doubleTapSeek" => "doubleTapSeek",
        "doubleTapToggle" => "doubleTapToggle",
        _ => return Value::Null,
    };
    let mut obj = Map::new();
    obj.insert("mode".to_owned(), json!(mode));
    if let Some(target) = raw["targetMs"].as_u64() {
        obj.insert("targetMs".to_owned(), json!(target));
    }
    if let Some(delta) = raw["deltaMs"].as_i64() {
        obj.insert("deltaMs".to_owned(), json!(delta));
    }
    if let Some(val) = raw["value"].as_f64().filter(|v| v.is_finite()) {
        obj.insert("value".to_owned(), json!(val.clamp(0.0, 1.0)));
    }
    Value::Object(obj)
}

fn project_live_qualities(status: &Status) -> Vec<Value> {
    if !status.live {
        return Vec::new();
    }
    let labels = status.stream_info["qualityLabels"].as_object();
    status
        .qualities
        .iter()
        .map(|&id| {
            let label = labels
                .and_then(|map| map.get(&id.to_string()))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            json!({ "id": id, "label": label })
        })
        .collect()
}

fn is_allowed_drawer_section(section: &str, live: bool) -> bool {
    if live {
        matches!(section, "hub" | "quality" | "line" | "display" | "info" | "danmaku")
    } else {
        matches!(
            section,
            "hub" | "quality" | "line" | "audio" | "speed" | "sleep" | "plugins" | "display"
                | "info" | "queue" | "loop" | "subtitles" | "danmaku" | "download" | "extension"
        )
    }
}

/// Projects `PlayerStageInput` into the read-only `PlayerStageProjection` JSON payload.
pub(crate) fn player_stage_projection(
    input: &PlayerStageInput<'_>,
    media_images: &mut MediaImageStore,
) -> Value {
    let status = input.status;
    let active = input.active;
    let is_live = (active && status.live) || input.is_live_route;
    let poster_asset = media_images.register_asset(input.poster_url);
    let scrub_thumb_asset = if active {
        media_images.register_asset(input.scrub_thumb_url)
    } else {
        String::new()
    };

    let duration_ms = if active { status.duration_ms } else { 0 };
    let clamp_dur = |ms: u64| if duration_ms > 0 { ms.min(duration_ms) } else { ms };
    let position_ms = if active { clamp_dur(status.position_ms) } else { 0 };
    let buffered_ms = if active {
        clamp_dur(
            super::num(&status.stream_info["bufferedMs"])
                .max(super::num(&status.stream_info["buffered_ms"])),
        )
    } else {
        0
    };
    let scrub_ms = if active { input.scrub_ms.map(clamp_dur) } else { None };

    let volume = if active && status.volume.is_finite() {
        status.volume.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let speed = if active && status.speed.is_finite() && (MIN_SPEED..=MAX_SPEED).contains(&status.speed) {
        status.speed
    } else {
        1.0
    };
    let source_audio_only = active && status.stream_info["audioOnly"] == true;
    let audio_only = active && status.audio_only;
    let audio_focus = active
        && status.stream_info["audioFocus"]
            .as_bool()
            .unwrap_or(status.audio_only && !source_audio_only);
    let error = if active {
        status.error.as_deref().map(str::trim).filter(|m| !m.is_empty())
    } else {
        None
    };

    let live_quality = if active && is_live { status.quality } else { 0 };
    let live_quality_label = if active && is_live {
        let direct = super::first(&status.stream_info, &["liveQualityLabel", "qualityLabel"]);
        if !direct.is_empty() {
            direct.to_owned()
        } else {
            status.stream_info["qualityLabels"]
                .as_object()
                .and_then(|map| map.get(&live_quality.to_string()))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_owned()
        }
    } else {
        String::new()
    };
    let live_line_index = if !active || status.lines.is_empty() {
        0
    } else {
        status.line.min(status.lines.len().saturating_sub(1))
    };
    let auto_next = if active {
        input
            .auto_next_seconds
            .filter(|&secs| secs > 0 && !is_live && !input.auto_next_title.trim().is_empty())
            .map(|seconds| json!({ "title": input.auto_next_title.trim(), "seconds": seconds }))
            .unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    let live_notice = input
        .live_notice
        .filter(|(text, _)| !text.trim().is_empty())
        .map(|(text, is_err)| json!({ "text": text.trim(), "error": is_err }))
        .unwrap_or(Value::Null);
    let [safe_top, safe_right, safe_bottom, safe_left] = input.safe;

    let mut out = Map::new();
    out.insert("active".into(), json!(active));
    out.insert("live".into(), json!(is_live));
    out.insert("videoReady".into(), json!(active && status.video_ready));
    out.insert("paused".into(), json!(!active || status.paused));
    out.insert("ended".into(), json!(active && status.ended));
    out.insert("loading".into(), json!(active && status.loading));
    if active
        && status.loading
        && let Some(reason) = status.stream_info["waitingReason"].as_str().map(str::trim)
        && !reason.is_empty()
        && reason.len() <= 96
        && !reason.contains(['/', '\\', ':'])
        && !reason.chars().any(char::is_control)
    {
        out.insert("waitingReason".into(), json!(reason));
    }
    out.insert("error".into(), json!(error));
    out.insert("audioOnly".into(), json!(audio_only));
    out.insert("audioFocus".into(), json!(audio_focus));
    out.insert("fullscreen".into(), json!(active && input.fullscreen));
    out.insert("pip".into(), json!(active && input.pip));
    out.insert("pipSupported".into(), json!(input.pip_supported && !is_live));
    out.insert("locked".into(), json!(active && input.fullscreen && !input.pip && input.locked));
    out.insert("controlsVisible".into(), json!(if active { input.controls_visible } else { true }));
    out.insert("drawerOpen".into(), json!(input.drawer_open));
    out.insert("drawerSplit".into(), json!(input.drawer_split));
    out.insert("boostActive".into(), json!(active && !is_live && input.boost_active));
    out.insert("gesturesEnabled".into(), json!(active && input.gestures_enabled));
    out.insert("title".into(), json!(input.title.trim()));
    out.insert("posterAsset".into(), json!(poster_asset));
    out.insert("aspectRatio".into(), json!(sanitize_aspect_ratio(input.aspect_ratio)));
    out.insert("mirrorHorizontal".into(), json!(active && input.mirror_horizontal));
    out.insert("positionMs".into(), json!(position_ms));
    out.insert("durationMs".into(), json!(duration_ms));
    out.insert("bufferedMs".into(), json!(buffered_ms));
    out.insert("scrubMs".into(), json!(scrub_ms));
    out.insert("scrubThumbAsset".into(), json!(scrub_thumb_asset));
    out.insert("scrubChapterTitle".into(), json!(if active { input.scrub_chapter_title.trim() } else { "" }));
    out.insert("speed".into(), json!(speed));
    out.insert("volume".into(), json!(volume));
    out.insert("muted".into(), json!(volume <= 0.0));
    out.insert("canNext".into(), json!(active && input.can_next));
    out.insert("canPrev".into(), json!(active && input.can_prev));
    out.insert("showDanmaku".into(), json!(input.show_danmaku));
    out.insert("danmakuEnabled".into(), json!(input.danmaku_enabled));
    out.insert("showSubtitles".into(), json!(input.show_subtitles));
    out.insert("subtitlesEnabled".into(), json!(input.subtitles_enabled));
    out.insert("sleepRemainingMinutes".into(), json!(if active { input.sleep_remaining_minutes } else { None }));
    out.insert("sleepEndOfTrack".into(), json!(active && input.sleep_end_of_track));
    out.insert("loopA".into(), json!(if active { input.loop_a } else { None }));
    out.insert("loopB".into(), json!(if active { input.loop_b } else { None }));
    out.insert("loopCount".into(), json!(if active { input.loop_count } else { 0 }));
    out.insert("chapters".into(), Value::Array(project_chapters(input.chapters)));
    out.insert("gestureHud".into(), if active { project_gesture_hud(input.gesture_hud) } else { Value::Null });
    out.insert("autoNext".into(), auto_next);
    out.insert("liveOnline".into(), json!(input.live_online));
    out.insert("liveQuality".into(), json!(live_quality));
    out.insert("liveQualityLabel".into(), json!(live_quality_label));
    out.insert("liveQualities".into(), Value::Array(if active && is_live { project_live_qualities(status) } else { Vec::new() }));
    out.insert("liveLineIndex".into(), json!(live_line_index));
    out.insert("liveLines".into(), json!(if active && is_live { status.lines.as_slice() } else { &[] }));
    out.insert("liveNotice".into(), live_notice);
    out.insert("coarse".into(), json!(input.coarse));
    out.insert("reduced".into(), json!(input.reduced));
    out.insert("safeTop".into(), json!(sanitize_safe(safe_top)));
    out.insert("safeRight".into(), json!(sanitize_safe(safe_right)));
    out.insert("safeBottom".into(), json!(sanitize_safe(safe_bottom)));
    out.insert("safeLeft".into(), json!(sanitize_safe(safe_left)));
    Value::Object(out)
}

/// Validates a `PlayerActionOp` against authoritative playback & stage context.
pub(crate) fn resolve_player_action(
    op: &PlayerActionOp,
    status: &Status,
    stage_active: bool,
    fullscreen: bool,
    pip: bool,
    locked: bool,
) -> PlayerHostCommand {
    let run = |cmd: &'static str, val: Value| PlayerHostCommand::Action(Action::Run(cmd, val));
    match op {
        PlayerActionOp::ToggleLock if stage_active && fullscreen && !pip => {
            run("player.lock", Value::Null)
        }
        PlayerActionOp::ToggleLock => PlayerHostCommand::None,
        PlayerActionOp::SetControlsVisible { visible } if stage_active => {
            PlayerHostCommand::SetControlsVisible(*visible)
        }
        PlayerActionOp::ScrubPreview { ms: None } => PlayerHostCommand::ScrubPreview(None),
        _ if locked || !stage_active => PlayerHostCommand::None,
        PlayerActionOp::Toggle => run("player.toggle", Value::Null),
        PlayerActionOp::Seek { ms } if !status.live && status.duration_ms > 0 => {
            run("player.seek", json!((*ms).min(status.duration_ms)))
        }
        PlayerActionOp::SeekRelative { delta_ms }
            if !status.live && status.duration_ms > 0 && *delta_ms != 0 =>
        {
            PlayerHostCommand::SeekRelative((*delta_ms).clamp(-MAX_SEEK_RELATIVE_MS, MAX_SEEK_RELATIVE_MS))
        }
        PlayerActionOp::ScrubPreview { ms: Some(ms) } if !status.live && status.duration_ms > 0 => {
            PlayerHostCommand::ScrubPreview(Some((*ms).min(status.duration_ms)))
        }
        PlayerActionOp::SetVolume { volume } if volume.is_finite() => {
            run("player.volume", json!(volume.clamp(0.0, 1.0)))
        }
        PlayerActionOp::ToggleMute => run("player.volume", Value::Null),
        PlayerActionOp::SetSpeed { speed }
            if !status.live && speed.is_finite() && (MIN_SPEED..=MAX_SPEED).contains(speed) =>
        {
            run("player.speed", json!(*speed))
        }
        PlayerActionOp::SetQuality { quality } if status.qualities.contains(quality) => {
            run("player.quality", json!(*quality))
        }
        PlayerActionOp::SetAudioQuality { quality }
            if !status.live && status.audio_qualities.contains(quality) =>
        {
            run("player.audioQuality", json!(*quality))
        }
        PlayerActionOp::SetLine { index } if status.live && *index < status.lines.len() => {
            run("player.line", json!(*index))
        }
        PlayerActionOp::ToggleFullscreen => run("player.fullscreen", Value::Null),
        PlayerActionOp::TogglePip if !status.live => run("player.pip", Value::Null),
        PlayerActionOp::ToggleDanmaku => run("player.danmaku", Value::Null),
        PlayerActionOp::ToggleSubtitles if !status.live => run("player.subtitles", Value::Null),
        PlayerActionOp::Screenshot if !pip && !status.audio_only => {
            run("player.screenshot", Value::Null)
        }
        PlayerActionOp::SetAudioFocus { enabled }
            if *enabled || status.stream_info["audioOnly"] != true =>
        {
            run("player.audioFocus", json!(*enabled))
        }
        PlayerActionOp::Retry => run("player.retry", Value::Null),
        PlayerActionOp::Prev if !status.live => run("player.prev", Value::Null),
        PlayerActionOp::Next if !status.live => run("player.next", Value::Null),
        PlayerActionOp::OpenDrawer { section }
            if is_allowed_drawer_section(section.trim(), status.live) =>
        {
            PlayerHostCommand::OpenDrawer(section.trim().to_owned())
        }
        PlayerActionOp::ConfirmAutoNext if !status.live => run("player.confirmAutoNext", Value::Null),
        PlayerActionOp::CancelAutoNext if !status.live => run("player.cancelAutoNext", Value::Null),
        PlayerActionOp::ClearLoop if !status.live => run("player.clearLoop", Value::Null),
        PlayerActionOp::ClosePlayer => run("player.close", Value::Null),
        _ => PlayerHostCommand::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vod_status() -> Status {
        Status {
            position_ms: 45_000,
            duration_ms: 180_000,
            volume: 0.75,
            speed: 1.25,
            stream_info: json!({ "audioOnly": false, "bufferedMs": 95_000 }),
            video_ready: true,
            quality: 80,
            qualities: vec![32, 64, 80, 116],
            audio_quality: 30280,
            audio_qualities: vec![30216, 30280, 30251],
            ..Status::default()
        }
    }

    fn live_status() -> Status {
        Status {
            volume: 0.5,
            live: true,
            stream_info: json!({
                "audioOnly": false,
                "qualityLabel": "4K",
                "qualityLabels": { "150": "HD", "400": "BluRay", "10000": "RAW" },
            }),
            video_ready: true,
            quality: 10000,
            qualities: vec![150, 400, 10000],
            line: 1,
            lines: vec!["Line 1".into(), "Line 2".into(), "Line 3".into()],
            ..Status::default()
        }
    }

    #[test]
    fn projection_registers_assets_and_maps_all_vod_fields() {
        let status = vod_status();
        let chapters = vec![
            json!({ "fromMs": 0, "title": "Intro" }),
            json!({ "fromMs": 60_000, "title": "Chorus" }),
        ];
        let gesture = json!({
            "mode": "seek",
            "targetMs": 72_000,
            "deltaMs": 12_000,
            "thumbUrl": "http://127.0.0.1:9999/secret-ignored",
        });
        let input = PlayerStageInput {
            active: true,
            is_live_route: false,
            status: &status,
            title: "  Acoustic Session  ",
            poster_url: "http://127.0.0.1:8080/media/poster-1",
            aspect_ratio: "16:9",
            mirror_horizontal: true,
            fullscreen: true,
            pip: false,
            pip_supported: true,
            locked: false,
            controls_visible: true,
            drawer_open: false,
            drawer_split: true,
            boost_active: true,
            gestures_enabled: true,
            scrub_ms: Some(999_999),
            scrub_thumb_url: "http://127.0.0.1:8080/media/thumb-1",
            scrub_chapter_title: "Chorus",
            can_next: true,
            can_prev: false,
            show_danmaku: true,
            danmaku_enabled: true,
            show_subtitles: true,
            subtitles_enabled: false,
            sleep_remaining_minutes: Some(15),
            sleep_end_of_track: false,
            loop_a: Some(10_000),
            loop_b: Some(30_000),
            loop_count: 2,
            chapters: &chapters,
            gesture_hud: &gesture,
            auto_next_title: "Next Track",
            auto_next_seconds: Some(5),
            live_online: true,
            live_notice: None,
            coarse: true,
            reduced: false,
            safe: [24.0, 0.0, 16.0, 12.0],
        };

        let mut store = MediaImageStore::new();
        let projected = player_stage_projection(&input, &mut store);

        assert_eq!(projected["active"], true);
        assert_eq!(projected["title"], "Acoustic Session");
        assert_eq!(projected["aspectRatio"], "16:9");
        assert_eq!(projected["positionMs"], 45_000);
        assert_eq!(projected["durationMs"], 180_000);
        assert_eq!(projected["bufferedMs"], 95_000);
        assert_eq!(projected["scrubMs"], 180_000);
        assert_eq!(projected["muted"], false);
        assert_eq!(projected["speed"], 1.25);
        assert_eq!(projected["safeTop"], 24.0);
        assert_eq!(projected["safeBottom"], 16.0);
        assert_eq!(projected["safeLeft"], 12.0);
        assert_eq!(projected["chapters"][1]["title"], "Chorus");
        assert_eq!(projected["autoNext"]["seconds"], 5);
        assert_eq!(projected["gestureHud"]["mode"], "seek");
        assert!(projected["gestureHud"].get("thumbUrl").is_none());

        let poster_key = projected["posterAsset"].as_str().unwrap();
        let thumb_key = projected["scrubThumbAsset"].as_str().unwrap();
        assert!(poster_key.starts_with("m:") && !poster_key.contains("http"));
        assert!(thumb_key.starts_with("m:") && !thumb_key.contains("http"));
        assert_eq!(store.resolve_asset(poster_key), Some("http://127.0.0.1:8080/media/poster-1"));
        assert_eq!(store.resolve_asset(thumb_key), Some("http://127.0.0.1:8080/media/thumb-1"));
    }

    #[test]
    fn projection_maps_live_and_sanitizes_invalid_values() {
        let mut status = live_status();
        status.volume = 0.0;
        status.speed = f64::NAN;
        status.line = 99;
        let input = PlayerStageInput {
            active: true,
            is_live_route: true,
            status: &status,
            title: "Live Room",
            poster_url: "",
            aspect_ratio: "bad",
            mirror_horizontal: false,
            fullscreen: false,
            pip: false,
            pip_supported: true,
            locked: true,
            controls_visible: false,
            drawer_open: false,
            drawer_split: false,
            boost_active: true,
            gestures_enabled: true,
            scrub_ms: None,
            scrub_thumb_url: "",
            scrub_chapter_title: "",
            can_next: false,
            can_prev: false,
            show_danmaku: true,
            danmaku_enabled: true,
            show_subtitles: false,
            subtitles_enabled: false,
            sleep_remaining_minutes: None,
            sleep_end_of_track: false,
            loop_a: None,
            loop_b: None,
            loop_count: 0,
            chapters: &[],
            gesture_hud: &Value::Null,
            auto_next_title: "Ignored",
            auto_next_seconds: Some(3),
            live_online: true,
            live_notice: Some(("Switched line", false)),
            coarse: false,
            reduced: true,
            safe: [-5.0, f32::NAN, 8.0, 0.0],
        };

        let mut store = MediaImageStore::new();
        let p = player_stage_projection(&input, &mut store);
        assert_eq!(p["live"], true);
        assert_eq!(p["muted"], true);
        assert_eq!(p["speed"], 1.0);
        assert_eq!(p["aspectRatio"], "fit");
        assert_eq!(p["pipSupported"], false);
        assert_eq!(p["locked"], false);
        assert_eq!(p["liveQuality"], 10000);
        assert_eq!(p["liveQualityLabel"], "4K");
        assert_eq!(p["liveQualities"].as_array().unwrap().len(), 3);
        assert_eq!(p["liveLineIndex"], 2);
        assert_eq!(p["liveNotice"]["text"], "Switched line");
        assert_eq!(p["autoNext"], Value::Null);
        assert_eq!(p["safeTop"], 0.0);
        assert_eq!(p["safeRight"], 0.0);
        assert_eq!(p["safeBottom"], 8.0);
    }

    #[test]
    fn resolve_validates_all_authoritative_guards() {
        let vod = vod_status();
        let live = live_status();
        let r = |op, st: &Status| resolve_player_action(&op, st, true, false, false, false);
        let act = |cmd: &'static str, v: Value| PlayerHostCommand::Action(Action::Run(cmd, v));

        assert_eq!(r(PlayerActionOp::Seek { ms: 999_999 }, &vod), act("player.seek", json!(180_000_u64)));
        assert_eq!(r(PlayerActionOp::Seek { ms: 10_000 }, &live), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SeekRelative { delta_ms: -10_000 }, &vod), PlayerHostCommand::SeekRelative(-10_000));
        assert_eq!(r(PlayerActionOp::SeekRelative { delta_ms: 0 }, &vod), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SeekRelative { delta_ms: 5_000 }, &live), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::ScrubPreview { ms: Some(250_000) }, &vod), PlayerHostCommand::ScrubPreview(Some(180_000)));
        assert_eq!(r(PlayerActionOp::ScrubPreview { ms: None }, &live), PlayerHostCommand::ScrubPreview(None));

        assert_eq!(r(PlayerActionOp::SetVolume { volume: 1.8 }, &vod), act("player.volume", json!(1.0_f32)));
        assert_eq!(r(PlayerActionOp::SetVolume { volume: -0.4 }, &vod), act("player.volume", json!(0.0_f32)));
        assert_eq!(r(PlayerActionOp::SetVolume { volume: f32::NAN }, &vod), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::ToggleMute, &vod), act("player.volume", Value::Null));

        assert_eq!(r(PlayerActionOp::SetSpeed { speed: 2.0 }, &vod), act("player.speed", json!(2.0)));
        assert_eq!(r(PlayerActionOp::SetSpeed { speed: 0.1 }, &vod), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SetSpeed { speed: 4.5 }, &vod), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SetSpeed { speed: 1.5 }, &live), PlayerHostCommand::None);

        assert_eq!(r(PlayerActionOp::SetQuality { quality: 116 }, &vod), act("player.quality", json!(116_u32)));
        assert_eq!(r(PlayerActionOp::SetQuality { quality: 999 }, &vod), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SetAudioQuality { quality: 30251 }, &vod), act("player.audioQuality", json!(30251_u32)));
        assert_eq!(r(PlayerActionOp::SetAudioQuality { quality: 12345 }, &vod), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SetLine { index: 2 }, &live), act("player.line", json!(2_usize)));
        assert_eq!(r(PlayerActionOp::SetLine { index: 3 }, &live), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::SetLine { index: 0 }, &vod), PlayerHostCommand::None);

        assert_eq!(resolve_player_action(&PlayerActionOp::ToggleLock, &vod, true, false, false, false), PlayerHostCommand::None);
        assert_eq!(resolve_player_action(&PlayerActionOp::ToggleLock, &vod, true, true, true, false), PlayerHostCommand::None);
        assert_eq!(resolve_player_action(&PlayerActionOp::ToggleLock, &vod, true, true, false, false), act("player.lock", Value::Null));
        assert_eq!(resolve_player_action(&PlayerActionOp::ToggleLock, &vod, true, true, false, true), act("player.lock", Value::Null));
        assert_eq!(resolve_player_action(&PlayerActionOp::SetControlsVisible { visible: true }, &vod, true, true, false, true), PlayerHostCommand::SetControlsVisible(true));
        assert_eq!(resolve_player_action(&PlayerActionOp::Toggle, &vod, true, true, false, true), PlayerHostCommand::None);

        assert_eq!(r(PlayerActionOp::OpenDrawer { section: "speed".into() }, &vod), PlayerHostCommand::OpenDrawer("speed".into()));
        assert_eq!(r(PlayerActionOp::OpenDrawer { section: "speed".into() }, &live), PlayerHostCommand::None);
        assert_eq!(r(PlayerActionOp::OpenDrawer { section: "unknown".into() }, &vod), PlayerHostCommand::None);
    }
}
