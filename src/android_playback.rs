//! Pure-Rust Media3 playback state machine + `gateway::Resolver` (zero JNI).
//!
//! All player control commands emit asynchronous `PlatformCommand::Media*` carrying
//! a monotonic `epoch` so stale Java events after track switches or stops are dropped.
//! Playback progress is extrapolated locally between `PlatformEvent::MediaSnapshot`
//! updates with zero per-frame JNI round-trips.

#![forbid(unsafe_code)]

use std::{
    collections::VecDeque,
    sync::Arc,
    time::Instant,
};

use miaobb_native_host::NativeHost;
use serde_json::{Value, json};
use tokio::{runtime::Handle, sync::oneshot};

use crate::{
    platform::{AndroidMediaSnapshot, PlatformCommand},
    wakeup::WakeupHub,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub loading: bool,
    pub paused: bool,
    pub ended: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub speed: f64,
    pub error: Option<String>,
    pub live: bool,
    /// The effective mode. `stream_info["audioOnly"]` describes the source itself.
    pub audio_only: bool,
    pub stream_info: Value,
    pub quality: u32,
    pub qualities: Vec<u32>,
    pub line: usize,
    pub lines: Vec<String>,
    pub audio_quality: u32,
    pub audio_qualities: Vec<u32>,
    pub offline: bool,
    pub preview: bool,
    /// LIM keeps the cover opaque until the current video surface renders a frame.
    pub video_ready: bool,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            loading: false,
            paused: false,
            ended: false,
            position_ms: 0,
            duration_ms: 0,
            volume: 1.0,
            speed: 1.0,
            error: None,
            live: false,
            audio_only: false,
            stream_info: Value::Null,
            quality: 0,
            qualities: Vec::new(),
            line: 0,
            lines: Vec::new(),
            audio_quality: 0,
            audio_qualities: Vec::new(),
            offline: false,
            preview: false,
            video_ready: false,
        }
    }
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn qualities(value: &Value) -> Vec<u32> {
    items(value)
        .iter()
        .filter_map(|q| q.get("qn").unwrap_or(q).as_u64())
        .filter_map(|q| u32::try_from(q).ok())
        .collect()
}

// Preserve detailed host codecs (e.g. mp4a.40.2) when Media3 only knows
// the MIME type. Never copy arbitrary source metadata into drawer props.
fn codec_info(info: &mut Value, key: &str, host: &Value, decoded: &Value) {
    let candidates = [decoded.as_str(), host.as_str()];
    let valid = |codec: &&str| {
        !codec.is_empty()
            && codec.len() <= 64
            && codec
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    };
    let Some(codec) = candidates.into_iter().flatten().find(valid).or_else(|| {
        let mime = decoded.as_str()?;
        mime.strip_prefix("audio/")
            .or_else(|| mime.strip_prefix("video/"))
            .filter(valid)
    }) else {
        return;
    };
    let lower = codec.to_ascii_lowercase();
    let label = match lower.split('.').next().unwrap_or_default() {
        "avc" | "avc1" | "avc3" | "h264" => "H.264 (AVC)",
        "hevc" | "hev1" | "hvc1" | "h265" => "H.265 (HEVC)",
        "av01" | "av1" => "AV1",
        "vp09" | "vp9" | "x-vnd.on2.vp9" => "VP9",
        "flac" => "Hi-Res FLAC",
        "mp4a" if lower == "mp4a.40.2" => "AAC-LC",
        "mp4a" if lower == "mp4a.40.5" => "HE-AAC",
        "mp4a" | "mp4a-latm" | "aac" => "AAC",
        "opus" => "Opus",
        _ => codec,
    };
    info[key] = json!(codec);
    info[format!("{key}Label")] = json!(label);
}

impl Status {
    fn media_info(&self, source: &Value, decoded: &Value, flac_retry: bool) -> Value {
        let host = &source["streamInfo"];
        let intrinsic = source["audioOnly"] == true
            || host["audioOnly"] == true
            || (!self.live
                && (source["videoUrl"] == ""
                    || (source["videoUrl"].is_null() && source["audioUrl"].is_string())))
            || decoded["audioOnly"] == true;
        let mut info = json!({"offline": self.offline, "audioOnly": intrinsic});
        for key in [
            "videoWidth",
            "videoHeight",
            "fps",
            "videoBitrateKbps",
            "audioBitrateKbps",
            "audioSampleRate",
            "audioChannels",
        ] {
            if intrinsic && (key.starts_with("video") || key == "fps") {
                continue;
            }
            if let Some(number) = [&decoded[key], &host[key]]
                .into_iter()
                .find(|n| n.as_f64().is_some_and(|n| n > 0.))
            {
                info[key] = number.clone();
            }
        }
        if !intrinsic {
            let video = if self.live {
                &source["lines"][self.line]["codec"]
            } else {
                &host["videoCodec"]
            };
            codec_info(&mut info, "videoCodec", video, &decoded["videoCodec"]);
            if self.quality > 0 {
                info["videoQuality"] = json!(self.quality);
            }
        }
        codec_info(
            &mut info,
            "audioCodec",
            &host["audioCodec"],
            &decoded["audioCodec"],
        );
        if self.audio_quality > 0 {
            info["audioQuality"] = json!(self.audio_quality);
        }
        let aac = matches!(
            info["audioCodecLabel"].as_str(),
            Some("AAC" | "AAC-LC" | "HE-AAC")
        );
        if host["audioFallbackReason"] == "flac-to-aac" || (flac_retry && aac) {
            info["audioFallbackReason"] = json!("flac-to-aac");
        }
        info
    }

    fn resolved(&mut self, source: &Value, listen_only: bool, flac_retry: bool) {
        if self.live {
            self.quality = source["currentQn"].as_u64().unwrap_or_default() as u32;
            self.qualities = qualities(&source["acceptQn"]);
            self.lines = items(&source["lines"])
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    line["label"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("线路 {}", i + 1))
                })
                .collect();
            if self.line >= self.lines.len() {
                self.line = 0;
            }
        } else {
            self.offline = source["offline"] == true;
            self.preview = source["isPreview"] == true;
            self.duration_ms = source["durationMs"].as_u64().unwrap_or_default();
            let selection = &source["selection"];
            let selected = |key: &str| {
                selection[key]
                    .as_u64()
                    .or_else(|| source["streamInfo"][key].as_u64())
                    .and_then(|q| u32::try_from(q).ok())
                    .unwrap_or_default()
            };
            self.quality = selected("videoQuality");
            self.qualities = qualities(&selection["videoQualities"]);
            self.audio_quality = selected("audioQuality");
            self.audio_qualities = qualities(&selection["audioQualities"]);
            if self.duration_ms > 0 && self.position_ms >= self.duration_ms {
                self.position_ms = 0;
            }
        }
        self.stream_info = self.media_info(source, &Value::Null, flac_retry);
        self.audio_only = listen_only || self.stream_info["audioOnly"] == true;
    }
}

struct ClockAnchor {
    epoch: u64,
    base_position_ms: u64,
    received_at: Instant,
    speed: f64,
    running: bool,
}

pub struct Playback {
    pub status: Status,
    epoch: u64,
    commands: Vec<PlatformCommand>,
    pending_snapshots: VecDeque<AndroidMediaSnapshot>,
    anchor: Option<ClockAnchor>,
    trace_frames: bool,
    wake: WakeupHub,
    nodes: Vec<Value>,
    listen_only: bool,
    flac_retry: bool,
    resolver: gateway::Resolver,
    pending: Option<gateway::Pending>,
    payload: Value,
    source: Option<gateway::Source>,
    pending_cloud_resume: Option<crate::catalog::CloudResumeResolved>,
    user_seeked: bool,
    failed_lines: usize,
    network_retries: u8,
}

impl Playback {
    pub fn new(host: Arc<NativeHost>, runtime: Handle) -> Self {
        Self {
            status: Status::default(),
            epoch: 0,
            commands: Vec::new(),
            pending_snapshots: VecDeque::new(),
            anchor: None,
            trace_frames: false,
            wake: WakeupHub::new(),
            nodes: Vec::new(),
            listen_only: false,
            flac_retry: false,
            resolver: gateway::Resolver::new(host, runtime),
            pending: None,
            payload: Value::Null,
            source: None,
            pending_cloud_resume: None,
            user_seeked: false,
            failed_lines: 0,
            network_retries: 0,
        }
    }

    pub fn take_cloud_resume(&mut self) -> Option<crate::catalog::CloudResumeResolved> {
        self.pending_cloud_resume.take()
    }

    pub fn set_wakeup(&mut self, wake: WakeupHub) {
        self.wake = wake;
    }

    pub fn set_trace_frames(&mut self, enabled: bool) {
        self.trace_frames = enabled;
    }

    pub fn drain_commands(&mut self) -> Vec<PlatformCommand> {
        std::mem::take(&mut self.commands)
    }

    pub fn play(&mut self, payload: Value) {
        self.start(payload, false);
    }

    pub fn play_live(&mut self, payload: Value) {
        self.start(payload, true);
    }

    pub fn sync_effects(&mut self, items: &[Value]) {
        self.nodes = crate::plugin_support::active(items);
    }

    pub fn active_nodes(&self) -> &[Value] {
        &self.nodes
    }

    pub fn set_audio_only(&mut self, enabled: bool) -> Result<(), String> {
        if self.source.is_none() && self.pending.is_none() {
            return Err("请先播放，再切换纯听模式".into());
        }
        if !enabled && self.status.stream_info["audioOnly"] == true {
            return Err("当前音源没有视频画面".into());
        }
        if enabled == self.status.audio_only {
            return Ok(());
        }
        self.listen_only = enabled;
        self.status.audio_only = enabled;
        // Re-enabling video must wait for a new frame on the current surface.
        self.status.video_ready = false;
        if self.source.is_some() {
            self.commands.push(PlatformCommand::MediaSetAudioOnly {
                epoch: self.epoch,
                audio_only: enabled,
            });
        }
        Ok(())
    }

    fn emit_open(&mut self, source: &Value) -> Result<(), String> {
        let (video, audio, hls) = if self.status.live {
            let line = source["lines"].get(self.status.line).unwrap_or(source);
            let video = line["streamUrl"].as_str().unwrap_or_default();
            let kind = line["streamKind"].as_str().unwrap_or_default();
            (
                video,
                "",
                kind.starts_with("hls") || video.ends_with(".m3u8"),
            )
        } else {
            let video = source["videoUrl"].as_str().unwrap_or_default();
            let audio = source["audioUrl"].as_str().unwrap_or_default();
            (video, audio, false)
        };
        if video.is_empty() && audio.is_empty() {
            return Err("没有可用的播放地址".into());
        }
        self.epoch = self.epoch.wrapping_add(1).max(1);
        self.pending_snapshots.clear();
        self.anchor = None;
        let start_ms = if self.status.live {
            -1
        } else {
            self.status.position_ms.min(i64::MAX as u64) as i64
        };
        self.commands.push(PlatformCommand::MediaOpen {
            epoch: self.epoch,
            video_url: video.to_owned(),
            audio_url: audio.to_owned(),
            hls,
            start_ms,
            paused: self.status.paused,
            volume: f64::from(self.status.volume),
            speed: self.status.speed,
            audio_only: self.status.audio_only,
            live: self.status.live,
        });
        Ok(())
    }

    fn start(&mut self, payload: Value, live: bool) {
        self.stop();
        if !payload.is_object() {
            self.fail("播放参数无效".into());
            return;
        }
        self.status.live = live;
        if live {
            self.status.speed = 1.;
            self.status.line = payload["line"].as_u64().unwrap_or_default() as usize;
        } else {
            self.status.position_ms = payload["startMs"].as_u64().unwrap_or_default();
        }
        self.payload = payload;
        self.resolve();
    }

    fn save_progress(&mut self, force: bool) {
        let s = &self.status;
        if !s.live
            && !s.loading
            && (s.audio_only || s.video_ready || s.ended)
            && let Some(source) = &mut self.source
        {
            source.save(s.position_ms, s.duration_ms, s.ended, force);
        }
    }

    fn close(&mut self) {
        self.pending = None;
        self.save_progress(true);
        if self.source.is_some() || self.status.ended {
            self.epoch = self.epoch.wrapping_add(1).max(1);
            self.commands
                .push(PlatformCommand::MediaStop { epoch: self.epoch });
        }
        self.source = None;
        self.pending_snapshots.clear();
        self.anchor = None;
        self.status.video_ready = false;
    }

    pub fn stop(&mut self) {
        self.close();
        self.payload = Value::Null;
        self.pending_cloud_resume = None;
        self.user_seeked = false;
        self.listen_only = false;
        self.flac_retry = false;
        self.network_retries = 0;
        self.status = Status {
            volume: self.status.volume,
            speed: self.status.speed,
            ..Status::default()
        };
    }

    fn fail(&mut self, error: String) {
        self.close();
        self.status.loading = false;
        self.status.paused = true;
        self.status.error = Some(error);
    }

    fn resolve(&mut self) {
        self.close();
        if self.status.error.take().is_some() {
            self.status.paused = false;
        }
        self.status.loading = true;
        self.status.ended = false;
        self.status.stream_info = Value::Null;
        self.failed_lines = 0;
        self.pending = Some(self.resolver.request(
            self.payload.clone(),
            self.status.live,
            self.trace_frames,
            self.wake.clone(),
        ));
    }

    pub fn retry(&mut self) {
        if self.payload.is_object() {
            self.status.paused = false;
            self.status.line = 0;
            self.network_retries = 0;
            if self.status.ended {
                self.status.position_ms = 0;
            }
            self.resolve();
        }
    }

    /// Re-runs in-flight or failed online resolves after a network handoff,
    /// and resets the bounded IO-retry budget for an active stream.
    pub fn on_network_changed(&mut self, available: bool) -> bool {
        if !available || self.status.offline || !self.payload.is_object() {
            return false;
        }
        self.network_retries = 0;
        if self.pending.is_some() {
            self.resolve();
            return true;
        }
        if self.status.error.is_some() {
            if !self.status.live && !self.status.ended {
                self.payload["startMs"] = json!(self.status.position_ms);
            }
            self.retry();
            return true;
        }
        false
    }

    pub fn toggle(&mut self) {
        if self.status.error.is_some() || self.status.ended {
            self.retry();
        } else if self.pending.is_some() || self.source.is_some() {
            self.status.paused = !self.status.paused;
            if let Some(anchor) = &mut self.anchor {
                anchor.running = !self.status.paused && !self.status.loading && !self.status.ended;
                anchor.base_position_ms = self.status.position_ms;
                anchor.received_at = Instant::now();
            }
            if self.source.is_some() {
                self.commands.push(PlatformCommand::MediaSetPaused {
                    epoch: self.epoch,
                    paused: self.status.paused,
                });
            }
            if self.status.paused {
                self.save_progress(true);
            }
        }
    }

    pub fn seek(&mut self, position_ms: u64) {
        if self.status.live || !self.payload.is_object() || self.status.error.is_some() {
            return;
        }
        let end = self.status.duration_ms;
        let target = position_ms.min(if end == 0 { i64::MAX as u64 } else { end });
        // An explicit seek, including zero while resolve is in flight, outranks history.
        self.user_seeked = true;
        self.payload["startMs"] = json!(target);
        self.status.position_ms = target;
        if self.status.ended {
            self.status.paused = false;
            self.resolve();
        } else {
            self.status.loading = true;
            if let Some(anchor) = &mut self.anchor {
                anchor.base_position_ms = target;
                anchor.received_at = Instant::now();
                anchor.running = false;
            }
            if self.source.is_some() {
                self.commands.push(PlatformCommand::MediaSeek {
                    epoch: self.epoch,
                    position_ms: target.min(i64::MAX as u64) as i64,
                });
            }
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        if volume.is_finite() {
            self.status.volume = volume.clamp(0., 1.);
            if self.source.is_some() {
                self.commands.push(PlatformCommand::MediaSetVolume {
                    epoch: self.epoch,
                    volume: f64::from(self.status.volume),
                });
            }
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() && !self.status.live {
            self.status.speed = speed.clamp(0.25, 4.);
            if let Some(anchor) = &mut self.anchor {
                anchor.base_position_ms = self.status.position_ms;
                anchor.received_at = Instant::now();
                anchor.speed = self.status.speed;
            }
            if self.source.is_some() {
                self.commands.push(PlatformCommand::MediaSetSpeed {
                    epoch: self.epoch,
                    speed: self.status.speed,
                });
            }
        }
    }

    pub fn change_quality(&mut self, quality: u32) {
        if !self.payload.is_object() || self.status.offline {
            return;
        }
        if self.status.live {
            self.payload["qn"] = json!(quality);
            self.status.line = 0;
        } else {
            self.payload["quality"] = json!(quality);
        }
        self.status.quality = quality;
        self.resolve();
    }

    pub fn change_audio_quality(&mut self, quality: u32) {
        if !self.payload.is_object() || self.status.live || self.status.offline {
            return;
        }
        self.payload["audioQuality"] = json!(quality);
        self.status.audio_quality = quality;
        self.resolve();
    }

    pub fn change_line(&mut self, line: usize) {
        if self.status.live && line < self.status.lines.len() {
            self.failed_lines = 0;
            self.select_line(line);
        }
    }

    fn select_line(&mut self, line: usize) {
        self.status.line = line;
        self.status.loading = true;
        self.status.video_ready = false;
        self.anchor = None;
        if let Some(source) = self.source.as_ref() {
            let info = source.info.clone();
            self.status.resolved(&info, self.listen_only, false);
            if let Err(error) = self.emit_open(&info) {
                self.fail(error);
            }
        } else if self.pending.is_none() {
            self.resolve();
        }
    }

    /// Queues an asynchronous `AndroidMediaSnapshot` pushed from Java `LimPlayer`
    /// so `Playback::poll()` applies it inside `App::poll_media()` with exact before/after diffs.
    pub fn push_snapshot(&mut self, snap: AndroidMediaSnapshot) {
        if snap.epoch != self.epoch {
            return;
        }
        if self.pending_snapshots.len() >= 16 {
            self.pending_snapshots.pop_front();
        }
        self.pending_snapshots.push_back(snap);
    }

    fn apply_snapshot(&mut self, snap: AndroidMediaSnapshot) -> bool {
        if snap.epoch != self.epoch || self.source.is_none() {
            return false;
        }
        if snap.error_code != 0 {
            let http_status = snap.stream_info["errorHttpStatus"].as_u64();
            self.player_error(i64::from(snap.error_code), http_status);
            return true;
        }
        let Some(source_info) = self.source.as_ref().map(|s| s.info.clone()) else {
            return false;
        };
        let mut dirty = false;
        fn update<T: PartialEq>(field: &mut T, value: T) -> bool {
            let changed = *field != value;
            *field = value;
            changed
        }
        if !self.status.live && snap.duration_ms > 0 {
            dirty |= update(&mut self.status.duration_ms, snap.duration_ms as u64);
        }
        let ended = snap.ended();
        let paused = snap.paused() || ended;
        let audio_only = snap.audio_only();
        let video_ready = snap.video_ready() && !audio_only;
        // Keep loading spinner active while buffering or waiting for the first foreground frame.
        // In background audio playback, video_ready is false while playing() is true -> not loading.
        let loading = snap.buffering()
            || (!ended && !audio_only && !video_ready && !paused && !snap.playing());
        let position = if ended && self.status.duration_ms > 0 {
            self.status.duration_ms
        } else {
            snap.base_position_ms.max(0) as u64
        };
        dirty |= update(&mut self.status.position_ms, position);
        dirty |= update(&mut self.status.paused, paused);
        dirty |= update(&mut self.status.ended, ended);
        dirty |= update(&mut self.status.video_ready, video_ready);
        dirty |= update(&mut self.status.audio_only, audio_only);
        dirty |= update(&mut self.status.loading, loading);

        if !snap.stream_info.is_null() {
            let merged = self
                .status
                .media_info(&source_info, &snap.stream_info, self.flac_retry);
            dirty |= update(&mut self.status.stream_info, merged);
        }
        if !self.status.audio_only {
            self.listen_only = false;
        }

        let clock_running = snap.playing() && !snap.buffering() && !paused && !ended;
        if clock_running {
            self.network_retries = 0;
        }
        self.anchor = Some(ClockAnchor {
            epoch: snap.epoch,
            base_position_ms: position,
            received_at: Instant::now(),
            speed: f64::from(snap.speed).clamp(0.0, 4.0),
            running: clock_running,
        });

        if dirty {
            self.save_progress(paused || ended);
        }
        if ended {
            self.source = None;
            self.anchor = None;
        }
        dirty
    }

    pub fn poll(&mut self) -> bool {
        if let Some(pending) = &mut self.pending {
            let result = match pending.try_recv() {
                Err(oneshot::error::TryRecvError::Empty) => return false,
                Err(oneshot::error::TryRecvError::Closed) => Err("播放服务已停止".into()),
                Ok(result) => result,
            };
            self.pending = None;
            match result {
                Err(error) => self.fail(error),
                Ok(source) => {
                    if let Some(timing) = &source.startup {
                        self.commands.push(PlatformCommand::MediaTraceResolve {
                            queue: timing.queue_ns.max(0) as u64,
                            settings: timing.settings_ns.max(0) as u64,
                            history: timing.history_ns.max(0) as u64,
                            resolve: timing.resolve_ns.max(0) as u64,
                            poll: timing.sent.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                        });
                    }
                    if let Some(cloud_resume) = source.cloud_resume.clone() {
                        if let Some(obj) = self.payload.as_object_mut() {
                            obj.remove("cloudResume");
                        }
                        if !self.status.live && !self.user_seeked {
                            self.status.position_ms = cloud_resume.start_ms;
                            self.payload["startMs"] = json!(cloud_resume.start_ms);
                            if cloud_resume.part_changed && !cloud_resume.part_id.is_empty() {
                                self.payload["partId"] = json!(cloud_resume.part_id);
                            }
                        }
                        self.pending_cloud_resume = Some(cloud_resume);
                    } else if !self.status.live && self.payload["startMs"].is_null() {
                        self.status.position_ms = source.resume_ms.unwrap_or_default();
                        self.payload["startMs"] = json!(self.status.position_ms);
                    }
                    let info = source.info.clone();
                    self.status
                        .resolved(&info, self.listen_only, self.flac_retry);
                    let opened = self.emit_open(&info);
                    self.source = Some(source);
                    if let Err(error) = opened {
                        self.fail(error);
                    }
                }
            }
            return true;
        }
        if self.source.is_none() {
            self.pending_snapshots.clear();
            return false;
        }
        let mut dirty = false;
        while let Some(snap) = self.pending_snapshots.pop_front() {
            dirty |= self.apply_snapshot(snap);
            if self.source.is_none() {
                self.pending_snapshots.clear();
                return true;
            }
        }
        if dirty {
            return true;
        }
        // Smooth zero-JNI playhead extrapolation between 500ms Media3 snapshots.
        if let Some(anchor) = &self.anchor
            && anchor.epoch == self.epoch
            && anchor.running
        {
            let elapsed_ms = anchor.received_at.elapsed().as_secs_f64() * 1000.0;
            let mut pos = anchor
                .base_position_ms
                .saturating_add((elapsed_ms * anchor.speed).round().max(0.0) as u64);
            if !self.status.live && self.status.duration_ms > 0 {
                pos = pos.min(self.status.duration_ms);
            }
            if pos != self.status.position_ms {
                self.status.position_ms = pos;
                self.save_progress(false);
                return true;
            }
        }
        false
    }

    fn player_error(&mut self, code: i64, http_status: Option<u64>) {
        if self.status.live && self.failed_lines + 1 < self.status.lines.len() {
            self.failed_lines += 1;
            self.select_line((self.status.line + 1) % self.status.lines.len());
        } else if !self.status.offline
            && (code == 1003 || (2000..3000).contains(&code))
            && self.network_retries < 1
            && self.payload.is_object()
        {
            // Media3 IO/timeout errors (e.g. ISP-bound CDN URLs after a
            // Wi-Fi <-> cellular handoff): re-resolve once at the current position.
            self.network_retries += 1;
            if !self.status.live {
                self.payload["startMs"] = json!(self.status.position_ms);
            }
            self.resolve();
        } else if !self.status.live
            && !self.status.offline
            && (3000..5000).contains(&code)
            && (self.payload["allowHevc"] != false || self.payload["allowFlac"] != false)
        {
            // Media3 parser/decoder errors: one bounded retry with AVC/AAC.
            self.flac_retry = self.status.audio_quality == 30251
                || self.status.stream_info["audioCodecLabel"] == "Hi-Res FLAC";
            self.payload["allowHevc"] = json!(false);
            self.payload["allowFlac"] = json!(false);
            self.resolve();
        } else if let Some(http) = http_status.filter(|&s| code == 2004 && (100..=599).contains(&s))
        {
            self.fail(format!("播放失败，请重试（Media3 {code} / HTTP {http}）"));
        } else {
            self.fail(format!("播放失败，请重试（Media3 {code}）"));
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.close();
    }
}

mod gateway {
    use crate::wakeup::WakeupHub;
    use miaobb_native_host::NativeHost;
    use serde_json::{Value, json};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    use tokio::{
        runtime::Handle,
        sync::{mpsc, oneshot},
        time::timeout,
    };

    pub(super) struct Resolver(mpsc::UnboundedSender<Request>);
    pub(super) type Pending = oneshot::Receiver<Result<Source, String>>;

    struct Request {
        payload: Value,
        live: bool,
        queued: Option<Instant>,
        wake: WakeupHub,
        reply: oneshot::Sender<Result<Source, String>>,
    }

    pub(super) struct Startup {
        pub queue_ns: i64,
        pub settings_ns: i64,
        pub history_ns: i64,
        pub resolve_ns: i64,
        pub sent: Instant,
    }

    // Dropping this sender closes the registration, even if LIM never polled
    // the reply. Progress and release are serialized before the next resolve.
    pub(super) struct Source {
        pub info: Value,
        pub resume_ms: Option<u64>,
        pub cloud_resume: Option<crate::catalog::CloudResumeResolved>,
        pub startup: Option<Startup>,
        progress: mpsc::UnboundedSender<Progress>,
        last: Option<(Instant, u64, bool)>,
    }

    struct Progress {
        position: u64,
        duration: u64,
        ended: bool,
    }

    impl Source {
        pub(super) fn save(&mut self, position: u64, duration: u64, ended: bool, force: bool) {
            if position == 0
                || (!force && position <= 1000)
                || self.last.is_some_and(|(at, pos, done)| {
                    (pos == position && done == ended)
                        || (!force && at.elapsed() < Duration::from_secs(15))
                })
            {
                return;
            }
            self.last = Some((Instant::now(), position, ended));
            let _ = self.progress.send(Progress {
                position,
                duration,
                ended,
            });
        }
    }

    impl Resolver {
        pub(super) fn new(host: Arc<NativeHost>, runtime: Handle) -> Self {
            let (tx, mut rx) = mpsc::unbounded_channel::<Request>();
            runtime.spawn(async move {
                while let Some(request) = rx.recv().await {
                    // NativeMediaGateway may reuse one URL for the same remote
                    // audio track. Release old IDs before resolving replacement IDs.
                    serve(&host, request).await;
                }
            });
            Self(tx)
        }

        pub(super) fn request(
            &self,
            payload: Value,
            live: bool,
            trace_frames: bool,
            wake: WakeupHub,
        ) -> Pending {
            let (reply, receiver) = oneshot::channel();
            let _ = self.0.send(Request {
                payload,
                live,
                queued: (!live && trace_frames).then(Instant::now),
                wake,
                reply,
            });
            receiver
        }
    }

    fn preferences(payload: &mut Value, settings: &Value, unmetered: bool, live: bool) {
        if live {
            if payload["qn"].is_null() && settings["preferredLiveQuality"].as_u64().unwrap_or(0) > 0
            {
                payload["qn"] = settings["preferredLiveQuality"].clone();
            }
            return;
        }
        if payload["epId"].is_null()
            && let Some(ep) = payload["videoId"]
                .as_str()
                .and_then(|id| id.strip_prefix("ep"))
                .and_then(|id| id.parse::<u64>().ok())
                .filter(|id| *id > 0)
        {
            payload["epId"] = json!(ep);
        }
        if payload["quality"].is_null() || payload["quality"].as_u64() == Some(0) {
            payload["quality"] = json!(miaobb_native_host::host::video_quality_for_settings(
                settings, unmetered
            ));
        }
        if payload["audioQuality"].is_null() {
            let quality = match settings["preferredAudioQuality"].as_str() {
                Some("flac") => 30251,
                Some("high") => 30280,
                Some("standard") => 30232,
                _ => return,
            };
            payload["audioQuality"] = json!(quality);
        }
    }

    async fn resume(host: &NativeHost, payload: &Value) -> Option<u64> {
        let history = host.dispatch("history.list", json!({})).await.ok()?;
        let item = history["items"].as_array()?.iter().find(|item| {
            item["videoId"] == payload["videoId"] && item["partId"] == payload["partId"]
        })?;
        let position = item["positionMs"].as_u64()?;
        (position < item["durationMs"].as_u64()?).then_some(position)
    }

    async fn serve(host: &Arc<NativeHost>, request: Request) {
        let Request {
            mut payload,
            live,
            queued,
            wake,
            mut reply,
        } = request;
        if reply.is_closed() {
            return;
        }
        let started = queued.map(|_| Instant::now());
        let core = host
            .dispatch("app.getCoreSnapshot", json!({}))
            .await
            .unwrap_or_default();
        let settings = &core["settings"];
        preferences(&mut payload, settings, host.is_unmetered(), live);
        let restore = !live && payload["startMs"].is_null() && settings["resumePlayback"] == true;
        let method = if live {
            "live.playInfo"
        } else {
            "media.resolve"
        };
        let resolving = started.map(|_| Instant::now());
        let elapsed = |at: Option<Instant>| at.map_or(0, |t| t.elapsed().as_nanos() as i64);
        let mut resolve_payload = payload.clone();
        let stream = async {
            let result: Option<(Result<Value, String>, Option<crate::catalog::CloudResumeResolved>)> =
                if live {
                    tokio::select! {
                        biased;
                        _ = reply.closed() => None,
                        result = timeout(Duration::from_secs(45), host.dispatch(method, resolve_payload.clone())) => {
                            let mapped = result
                                .map_err(|_| "播放地址请求超时，请重试".to_owned())
                                .and_then(|res| res.map_err(|e| e.to_string()));
                            Some((mapped, None))
                        }
                    }
                } else {
                    tokio::select! {
                        biased;
                        _ = reply.closed() => None,
                        result = crate::catalog::resolve_media_with_cloud_resume(host, &mut resolve_payload) => Some(result),
                    }
                };
            (result, elapsed(resolving), resolve_payload)
        };
        let history = async {
            if !restore {
                return (None, 0);
            }
            let reading = started.map(|_| Instant::now());
            let position = resume(host, &payload).await;
            (position, elapsed(reading))
        };
        let ((result, resolve_ns, resolved_payload), (resume_ms, history_ns)) =
            tokio::join!(biased; stream, history);
        let Some((result, cloud_resume)) = result else {
            return;
        };
        payload = resolved_payload;
        let info = match result {
            Ok(info) => info,
            Err(error) => {
                let _ = reply.send(Err(error));
                wake.wake();
                return;
            }
        };
        let cloud = !live
            && info["offline"] != true
            && core["auth"]["status"] == "authenticated"
            && settings["syncCloudHistory"] != false;
        let release = release_request(&info, live);
        let (progress, mut updates) = mpsc::unbounded_channel();
        let _ = reply.send(Ok(Source {
            info,
            resume_ms,
            cloud_resume,
            startup: queued
                .zip(started)
                .zip(resolving)
                .map(|((queued, started), resolving)| Startup {
                    queue_ns: (started - queued).as_nanos() as i64,
                    settings_ns: (resolving - started).as_nanos() as i64,
                    history_ns,
                    resolve_ns,
                    sent: Instant::now(),
                }),
            progress,
            last: None,
        }));
        wake.wake();
        while let Some(Progress {
            position,
            duration,
            ended,
        }) = updates.recv().await
        {
            payload["positionMs"] = json!(position);
            payload["durationMs"] = json!(duration);
            let _ = host.dispatch("history.upsert", payload.clone()).await;
            if cloud
                && let Some(cid) = payload["partId"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
            {
                let host = host.clone();
                let report = json!({"videoId":payload["videoId"], "aid":payload["aid"], "cid":cid,
                    "playedTimeSec":position / 1000, "ended":ended});
                tokio::spawn(async move {
                    let _ = host.dispatch("history.reportProgress", report).await;
                });
            }
        }
        let _ = host.dispatch(release.0, release.1).await;
    }

    fn release_request(info: &Value, live: bool) -> (&'static str, Value) {
        if !live {
            return ("media.release", json!({ "sourceId": info["sourceId"] }));
        }
        let mut ids = Vec::new();
        let lines = info["lines"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        for entry in std::iter::once(info).chain(lines) {
            if let Some(id) = entry["sourceId"].as_str().filter(|id| !id.is_empty())
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        ("live.releasePlay", json!({ "sourceIds": ids }))
    }
}
