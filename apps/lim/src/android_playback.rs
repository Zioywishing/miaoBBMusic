//! NativeHost owns the gateway registrations. Only the Android UI thread calls
//! Media3. A TextureView behind LimView supplies video without copying frames.
use std::{
    cell::{Cell, RefCell},
    path::Path,
    sync::Arc,
    time::Instant,
};

use jni::{
    JNIEnv, JavaVM,
    errors::Result as JniResult,
    objects::{GlobalRef, JLongArray, JObject, JString, JValue},
};
use miaobb_native_host::NativeHost;
use serde_json::{Value, json};
use tokio::{runtime::Handle, sync::oneshot};

thread_local! {
    static PLAYER: RefCell<Option<(JavaVM, GlobalRef)>> = const { RefCell::new(None) };
    static TRACE_FRAMES: Cell<bool> = const { Cell::new(false) };
}

fn check<T>(env: &JNIEnv<'_>, result: JniResult<T>) -> Result<T, String> {
    result.map_err(|error| {
        // Don't leave a pending Java exception on the Activity's JNI frame.
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        format!("Android 播放器调用失败 · {error}")
    })
}

pub fn init(env: &mut JNIEnv<'_>, activity: &JObject<'_>) -> Result<(), String> {
    let result = env
        .call_method(
            activity,
            "getLimPlayer",
            "()Lcom/miaobili/lim/LimPlayer;",
            &[],
        )
        .and_then(|value| value.l());
    let player = check(env, result)?;
    if player.is_null() {
        return Err("Android 播放器未初始化".into());
    }
    // The Java flag requires both a debuggable APK and the local trace marker.
    let trace = env
        .get_field(&player, "traceFrames", "Z")
        .and_then(|v| v.z());
    TRACE_FRAMES.set(check(env, trace).unwrap_or(false));
    let vm = check(env, env.get_java_vm())?;
    let player = check(env, env.new_global_ref(player))?;
    PLAYER.set(Some((vm, player)));
    Ok(())
}

pub fn shutdown() {
    TRACE_FRAMES.set(false);
    PLAYER.set(None);
}

fn with_player<T>(
    call: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> JniResult<T>,
) -> Result<T, String> {
    PLAYER.with_borrow(|bridge| {
        let (vm, player) = bridge.as_ref().ok_or("Android 播放器未初始化")?;
        let mut env = vm.get_env().map_err(|error| error.to_string())?;
        let result = env.with_local_frame(8, |env| call(env, player.as_obj()));
        check(&env, result)
    })
}

fn command(name: &str, signature: &str, args: &[JValue<'_, '_>]) -> Result<(), String> {
    with_player(|env, player| env.call_method(player, name, signature, args)?.v())
}

fn apply_scene(slots: &[f32]) -> Result<(), String> {
    with_player(|env, player| {
        let params = env.new_float_array(slots.len() as i32)?;
        env.set_float_array_region(&params, 0, slots)?;
        env.call_method(player, "setEffects", "([F)V", &[JValue::Object(&params)])?
            .v()
    })
}

pub(crate) fn pause_sample([diameter, width, height]: [i32; 3]) -> Option<skia_safe::Image> {
    let bytes = with_player(|env, player| {
        let result = env
            .call_method(
                player,
                "pauseSample",
                "(III)[B",
                &[diameter.into(), width.into(), height.into()],
            )?
            .l()?;
        if result.is_null() {
            return Ok(Vec::new());
        }
        env.convert_byte_array(jni::objects::JByteArray::from(result))
    })
    .ok()?;
    if diameter <= 0 || bytes.len() != (diameter as usize).pow(2) * 4 {
        return None;
    }
    lim_image::image_from_rgba8888(diameter as u32, diameter as u32, false, &bytes).ok()
}

fn capture_png(path: &Path) -> Result<(), String> {
    let path = path.to_str().ok_or("截图路径无效")?;
    let message = with_player(|env, player| {
        let path = env.new_string(path)?;
        let result = env
            .call_method(
                player,
                "capturePng",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&path)],
            )?
            .l()?;
        Ok(String::from(env.get_string(&JString::from(result))?))
    })?;
    if message.is_empty() {
        Ok(())
    } else {
        Err(message)
    }
}

fn set_display(aspect: &str, mirror: bool) -> Result<(), String> {
    with_player(|env, player| {
        let mode = env.new_string(aspect)?;
        env.call_method(
            player,
            "display",
            "(Ljava/lang/String;Z)V",
            &[JValue::Object(&mode), JValue::Bool(mirror.into())],
        )?
        .v()
    })
}

fn select_audio_only(enabled: bool) -> Result<(), String> {
    let selected = with_player(|env, player| {
        env.call_method(
            player,
            "setAudioOnly",
            "(Z)Z",
            &[JValue::Bool(enabled.into())],
        )?
        .z()
    })?;
    if selected {
        Ok(())
    } else if enabled {
        Err("当前视频没有可用音轨".into())
    } else {
        Err("当前音源没有视频画面".into())
    }
}

fn decoder_formats() -> Result<Value, String> {
    let text = with_player(|env, player| {
        let info = env
            .call_method(player, "streamInfo", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(String::from(env.get_string(&JString::from(info))?))
    })?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn snapshot() -> Result<[i64; 8], String> {
    with_player(|env, player| {
        let array = env.call_method(player, "snapshot", "()[J", &[])?.l()?;
        let mut state = [0; 8];
        env.get_long_array_region(JLongArray::from(array), 0, &mut state)?;
        Ok(state)
    })
}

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
    /// The effective mode. stream_info["audioOnly"] describes the source itself.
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
    /// LIM keeps the cover opaque until this particular surface has a frame.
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

fn open(source: &Value, status: &Status) -> Result<(), String> {
    let (video, audio, hls) = if status.live {
        let line = source["lines"].get(status.line).unwrap_or(source);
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
    let start = if status.live {
        -1
    } else {
        status.position_ms.min(i64::MAX as u64) as i64
    };
    with_player(|env, player| {
        let video = env.new_string(video)?;
        let audio = env.new_string(audio)?;
        env.call_method(
            player,
            "open",
            "(Ljava/lang/String;Ljava/lang/String;ZJZFF)V",
            &[
                JValue::Object(&video),
                JValue::Object(&audio),
                JValue::Bool(hls.into()),
                JValue::Long(start),
                JValue::Bool(status.paused.into()),
                JValue::Float(status.volume),
                JValue::Float(status.speed as f32),
            ],
        )?
        .v()
    })?;
    select_audio_only(status.audio_only)
}

pub struct Playback {
    pub status: Status,
    nodes: Vec<Value>,
    display_mode: (&'static str, bool),
    listen_only: bool,
    flac_retry: bool,
    formats_at: Option<Instant>,
    resolver: gateway::Resolver,
    pending: Option<gateway::Pending>,
    payload: Value,
    source: Option<gateway::Source>,
    failed_lines: usize,
}

impl Playback {
    pub fn new(host: Arc<NativeHost>, runtime: Handle) -> Self {
        Self {
            status: Status::default(),
            nodes: Vec::new(),
            display_mode: ("fit", false),
            listen_only: false,
            flac_retry: false,
            formats_at: None,
            resolver: gateway::Resolver::new(host, runtime),
            pending: None,
            payload: Value::Null,
            source: None,
            failed_lines: 0,
        }
    }

    pub fn play(&mut self, payload: Value) {
        self.start(payload, false);
    }

    pub fn play_live(&mut self, payload: Value) {
        self.start(payload, true);
    }

    pub fn set_nodes(&mut self, nodes: Vec<Value>) -> Result<(), String> {
        crate::plugin_support::validate(&nodes)?;
        if self.nodes == nodes {
            return Ok(());
        }
        let (nodes, slots) = scenes::compile(nodes)?;
        if self.nodes != nodes {
            apply_scene(&slots)?;
            self.nodes = nodes;
        }
        Ok(())
    }

    pub fn active_nodes(&self) -> &[Value] {
        &self.nodes
    }

    pub fn snapshot(&self, path: &Path) -> Result<(), String> {
        if self.status.audio_only {
            return Err("纯音频模式暂不支持截帧".into());
        }
        if !self.status.video_ready {
            return Err("当前没有可截取的视频画面".into());
        }
        capture_png(path)
    }

    pub fn display(&mut self, aspect: &str, mirror: bool) {
        let mode = match aspect {
            "16:9" => "16:9",
            "4:3" => "4:3",
            "fill" => "fill",
            _ => "fit",
        };
        if self.display_mode != (mode, mirror) && set_display(mode, mirror).is_ok() {
            self.display_mode = (mode, mirror);
        }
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
        if self.source.is_some() {
            select_audio_only(enabled)?;
        }
        self.listen_only = enabled;
        self.status.audio_only = enabled;
        // Re-enabling video must wait for a new frame on the current texture.
        self.status.video_ready = false;
        self.formats_at = None;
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
            let _ = command("stop", "()V", &[]);
        }
        self.source = None;
        self.status.video_ready = false;
    }

    pub fn stop(&mut self) {
        self.close();
        self.payload = Value::Null;
        self.listen_only = false;
        self.flac_retry = false;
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
        self.formats_at = None;
        self.failed_lines = 0;
        self.pending = Some(
            self.resolver
                .request(self.payload.clone(), self.status.live),
        );
    }

    pub fn retry(&mut self) {
        if self.payload.is_object() {
            self.status.paused = false;
            self.status.line = 0;
            if self.status.ended {
                self.status.position_ms = 0;
            }
            self.resolve();
        }
    }

    fn control(&mut self, name: &str, signature: &str, value: JValue<'_, '_>) {
        if self.source.is_some()
            && let Err(error) = command(name, signature, &[value])
        {
            self.fail(error);
        }
    }

    pub fn toggle(&mut self) {
        if self.status.error.is_some() || self.status.ended {
            self.retry();
        } else if self.pending.is_some() || self.source.is_some() {
            self.status.paused = !self.status.paused;
            self.control("setPaused", "(Z)V", JValue::Bool(self.status.paused.into()));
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
        self.payload["startMs"] = json!(target);
        self.status.position_ms = target;
        if self.status.ended {
            self.status.paused = false;
            self.resolve();
        } else {
            self.status.loading = true;
            self.control("seek", "(J)V", JValue::Long(target as i64));
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        if volume.is_finite() {
            self.status.volume = volume.clamp(0., 1.);
            self.control("setVolume", "(F)V", JValue::Float(self.status.volume));
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() && !self.status.live {
            self.status.speed = speed.clamp(0.25, 4.);
            self.control("setSpeed", "(F)V", JValue::Float(self.status.speed as f32));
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
            self.payload["quality"] = json!(if quality == 0 { 80 } else { quality });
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
        self.formats_at = None;
        if let Some(source) = &self.source {
            self.status.resolved(&source.info, self.listen_only, false);
            if let Err(error) = open(&source.info, &self.status) {
                self.fail(error);
            }
        } else if self.pending.is_none() {
            self.resolve();
        }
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
                        let _ = command(
                            "traceResolve",
                            "(JJJJJ)V",
                            &[
                                JValue::Long(timing.queue_ns),
                                JValue::Long(timing.settings_ns),
                                JValue::Long(timing.history_ns),
                                JValue::Long(timing.resolve_ns),
                                JValue::Long(timing.sent.elapsed().as_nanos() as i64),
                            ],
                        );
                    }
                    if !self.status.live && self.payload["startMs"].is_null() {
                        self.status.position_ms = source.resume_ms.unwrap_or_default();
                        self.payload["startMs"] = json!(self.status.position_ms);
                    }
                    self.status
                        .resolved(&source.info, self.listen_only, self.flac_retry);
                    let opened = open(&source.info, &self.status);
                    self.source = Some(source);
                    if let Err(error) = opened {
                        self.fail(error);
                    }
                }
            }
            return true;
        }
        let Some(source) = &self.source else {
            return false;
        };

        let [
            position,
            duration,
            paused,
            buffering,
            ended,
            frame,
            code,
            audio_only,
        ] = match snapshot() {
            Ok(state) => state,
            Err(error) => {
                self.fail(error);
                return true;
            }
        };
        if code != 0 {
            self.player_error(code);
            return true;
        }
        let status = &mut self.status;
        let mut dirty = false;
        fn update<T: PartialEq>(field: &mut T, value: T) -> bool {
            let changed = *field != value;
            *field = value;
            changed
        }
        if duration > 0 {
            dirty |= update(&mut status.duration_ms, duration as u64);
        }
        let position = if ended != 0 && status.duration_ms > 0 {
            status.duration_ms
        } else {
            position as u64
        };
        dirty |= update(&mut status.position_ms, position);
        dirty |= update(&mut status.paused, paused != 0 || ended != 0);
        dirty |= update(&mut status.ended, ended != 0);
        let frame_changed = update(&mut status.video_ready, frame != 0 && audio_only == 0);
        let audio_changed = update(&mut status.audio_only, audio_only != 0);
        dirty |= frame_changed || audio_changed;
        dirty |= update(&mut status.loading, buffering != 0);
        // Source selection is fixed for VOD. Adaptive live streams can
        // switch formats, so refresh them without allocating on every tick.
        if !status.loading
            && (status.video_ready || status.audio_only)
            && (frame_changed
                || audio_changed
                || self
                    .formats_at
                    .is_none_or(|at| status.live && at.elapsed().as_secs() >= 3))
        {
            self.formats_at = Some(Instant::now());
            if let Ok(formats) = decoder_formats() {
                let info = status.media_info(&source.info, &formats, self.flac_retry);
                dirty |= update(&mut status.stream_info, info);
            }
        }
        if !status.audio_only {
            self.listen_only = false;
        }
        if dirty {
            self.save_progress(paused != 0 || ended != 0);
        }
        if ended != 0 {
            // The texture retains the last frame. Replay requests a fresh URL.
            self.source = None;
        }
        dirty
    }

    fn player_error(&mut self, code: i64) {
        if self.status.live && self.failed_lines + 1 < self.status.lines.len() {
            self.failed_lines += 1;
            self.select_line((self.status.line + 1) % self.status.lines.len());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawer_keeps_only_playback_data_and_distinguishes_listening_from_audio_sources() {
        let mut status = Status::default();
        let source = json!({
            "videoUrl":"https://media.example/private", "sourceId":"private",
            "streamInfo":{"videoCodec":"avc1.640028", "videoWidth":640,
                "audioQuality":30280, "audioCodec":"mp4a.40.2", "audioBitrateKbps":192,
                "token":"private", "videoCodecLabel":"https://example/private"}
        });
        status.resolved(&source, true, false);
        assert!(status.audio_only);
        assert_eq!(status.stream_info["audioOnly"], false);
        let decoded = json!({"videoWidth":1280, "videoHeight":720, "fps":59.94,
            "audioCodec":"audio/mp4a-latm", "audioSampleRate":44100, "audioChannels":1,
            "audioBitrateKbps":-1, "metadata":"private"});
        let info = status.media_info(&source, &decoded, true);
        assert_eq!(info["videoWidth"], 1280);
        assert_eq!(info["videoCodecLabel"], "H.264 (AVC)");
        assert_eq!(info["audioCodecLabel"], "AAC-LC");
        assert_eq!(info["audioBitrateKbps"], 192);
        assert_eq!(info["audioSampleRate"], 44100);
        assert_eq!(info["audioChannels"], 1);
        assert_eq!(info["audioFallbackReason"], "flac-to-aac");
        assert!(!info.to_string().contains("private"));

        let offline = json!({"videoUrl":"", "audioUrl":"private", "offline":true});
        status.resolved(&offline, false, false);
        assert!(status.audio_only);
        assert_eq!(status.stream_info, json!({"offline":true,"audioOnly":true}));
    }

    #[test]
    fn live_line_switch_discards_previous_format_and_never_exports_urls() {
        let mut status = Status {
            live: true,
            ..Status::default()
        };
        let live = json!({"currentQn":400,"lines":[
            {"codec":"hevc", "streamUrl":"private"},
            {"codec":"https://example/private", "streamUrl":"private"}
        ]});
        status.resolved(&live, false, false);
        assert_eq!(status.stream_info["videoCodecLabel"], "H.265 (HEVC)");
        status.line = 1;
        status.resolved(&live, false, false);
        assert!(status.stream_info["videoCodec"].is_null());
        let info = status.media_info(&live, &json!({"videoCodec":"video/avc"}), false);
        assert_eq!(info["videoCodecLabel"], "H.264 (AVC)");
        assert!(!info.to_string().contains("private"));
    }
}

mod gateway {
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

        pub(super) fn request(&self, payload: Value, live: bool) -> Pending {
            let (reply, receiver) = oneshot::channel();
            let _ = self.0.send(Request {
                payload,
                live,
                queued: (!live && super::TRACE_FRAMES.get()).then(Instant::now),
                reply,
            });
            receiver
        }
    }

    fn preferences(payload: &mut Value, settings: &Value, live: bool) {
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
        if payload["quality"].is_null() {
            payload["quality"] = json!(match settings["preferredVideoQuality"].as_str() {
                Some("2160p") => 120,
                Some("1080p60") => 116,
                Some("720p") => 64,
                Some("480p") => 32,
                _ => 80,
            });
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
        preferences(&mut payload, settings, live);
        let restore = !live && payload["startMs"].is_null() && settings["resumePlayback"] == true;
        let method = if live {
            "live.playInfo"
        } else {
            "media.resolve"
        };
        // Start fetching the stream before reading history. Only open() needs
        // the saved position. Keep cancellation inside the request branch so
        // a completed registration is still released if the UI goes away.
        let resolving = started.map(|_| Instant::now());
        let elapsed = |at: Option<Instant>| at.map_or(0, |t| t.elapsed().as_nanos() as i64);
        let stream = async {
            let result = tokio::select! {
                biased;
                _ = reply.closed() => None,
                result = timeout(Duration::from_secs(45), host.dispatch(method, payload.clone())) => Some(result),
            };
            (result, elapsed(resolving))
        };
        let history = async {
            if !restore {
                return (None, 0);
            }
            let reading = started.map(|_| Instant::now());
            let position = resume(host, &payload).await;
            (position, elapsed(reading))
        };
        let ((result, resolve_ns), (resume_ms, history_ns)) = tokio::join!(biased; stream, history);
        let Some(result) = result else { return };
        let info = match result {
            Ok(Ok(info)) => info,
            Ok(Err(error)) => {
                let _ = reply.send(Err(error.to_string()));
                return;
            }
            Err(_) => {
                let _ = reply.send(Err("播放地址请求超时，请重试".into()));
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

    #[cfg(test)]
    mod tests {
        use super::*;
        use miaobb_native_host::HostConfig;

        #[test]
        fn explicit_quality_wins_and_episode_id_survives() {
            let defaults = json!({
                "preferredVideoQuality":"720p", "preferredAudioQuality":"high",
                "preferredLiveQuality":400
            });
            let mut vod = json!({"videoId":"ep199612", "quality":116});
            preferences(&mut vod, &defaults, false);
            assert_eq!(vod["epId"], 199612);
            assert_eq!(vod["quality"], 116);
            assert_eq!(vod["audioQuality"], 30280);
            let mut live = json!({"roomId":123});
            preferences(&mut live, &defaults, true);
            assert_eq!(live["qn"], 400);
        }

        #[tokio::test]
        async fn gateway_saves_progress_releases_all_lines_and_respects_start_zero() {
            let dir = tempfile::tempdir().unwrap();
            let host = NativeHost::new(HostConfig {
                data_dir: dir.path().into(),
                platform: "android".into(),
                source_mode: Some("fixture".into()),
            })
            .await
            .unwrap();
            host.dispatch(
                "settings.update",
                json!({
                    "resumePlayback":true, "preferredVideoQuality":"720p", "syncCloudHistory":false
                }),
            )
            .await
            .unwrap();
            let resolver = Resolver::new(host.clone(), Handle::current());
            let vod = json!({"videoId":"BV1FIXTURE001", "partId":"1000"});
            let first = resolver.request(vod.clone(), false);
            let mut source = first.await.unwrap().unwrap();
            assert_eq!(source.info["selection"]["videoQuality"], 64);
            let id = json!({"sourceId":source.info["sourceId"]});
            assert!(
                host.dispatch("media.getSourceIdentity", id.clone())
                    .await
                    .is_ok()
            );
            source.save(8500, 60000, false, true);
            drop(source);

            let resumed = resolver.request(vod.clone(), false).await.unwrap().unwrap();
            assert_eq!(resumed.resume_ms, Some(8500));
            assert!(host.dispatch("media.getSourceIdentity", id).await.is_err());
            drop(resumed);
            let mut from_start = vod.clone();
            from_start["startMs"] = json!(0);
            let fresh = resolver.request(from_start, false).await.unwrap().unwrap();
            assert_eq!(fresh.resume_ms, None);
            drop(fresh);

            let room = resolver
                .request(json!({"roomId":7734200}), true)
                .await
                .unwrap()
                .unwrap();
            let (method, ids) = release_request(&room.info, true);
            assert_eq!(ids["sourceIds"].as_array().unwrap().len(), 6);
            drop(room);
            // A cancelled reply must not hold up the following request.
            drop(resolver.request(vod.clone(), false));
            let _next = timeout(Duration::from_secs(3), resolver.request(vod, false))
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert_eq!(
                host.dispatch(method, ids).await.unwrap()["releasedCount"],
                0
            );
        }
    }
}

// The Java audio thread sees only bounded, numeric data. Each row has a stage
// number followed by 14 slots in plugins/<effect>/web/dsp.js order.
mod scenes {
    use miaobb_native_core::infrastructure::storage::sqlite::{
        StoredAudioSceneNode, validate_audio_scene_fields,
    };
    use serde_json::Value;

    const STRIDE: usize = 15;

    pub(super) fn compile(nodes: Vec<Value>) -> Result<(Vec<Value>, Vec<f32>), String> {
        if nodes.is_empty() {
            return Ok((nodes, Vec::new()));
        }
        let parsed: Vec<StoredAudioSceneNode> = serde_json::from_value(Value::Array(nodes.clone()))
            .map_err(|_| "音效节点格式无效，请检查插件和参数".to_owned())?;
        let (_, validated) =
            validate_audio_scene_fields("LIM", &parsed).map_err(|e| e.to_string())?;
        let mut rows = Vec::with_capacity(validated.len());
        for (node, original) in validated.into_iter().zip(nodes) {
            rows.push((encode(node)?, original));
        }
        // Several pitch nodes share the same Sonic processor. Reject totals
        // outside Media3's PlaybackParameters range before touching the player.
        let cents: f32 = rows
            .iter()
            .filter(|(row, _)| row[0] == 250. && row[5] >= 0.5)
            .map(|(row, _)| 100. * row[1] + row[2])
            .sum();
        if !(0.1..=8.).contains(&2_f32.powf(cents / 1200.)) {
            return Err("总音高超出播放器范围，请减少升降调幅度".into());
        }
        // Use one stable sort for both the drawer and the DSP. Retain the
        // original node objects, including instance IDs and custom settings.
        rows.sort_by_key(|(row, _)| row[0] as u32);
        let (slots, nodes): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        Ok((nodes, slots.into_flattened()))
    }

    fn encode(node: StoredAudioSceneNode) -> Result<[f32; STRIDE], String> {
        let params = node.parameters.unwrap_or_default();
        let cfg = Value::Object(node.configuration.unwrap_or_default());
        let slot = |i: usize| params.get(&i.to_string()).copied().map(|v| v as f32);
        let read =
            |i: usize, key: &str, fallback: f32, min: f32, max: f32| -> Result<f32, String> {
                let value = if let Some(value) = slot(i) {
                    value
                } else {
                    let field = match key {
                        "bands" => &cfg["bands"][i],
                        "vocalClarity" if cfg["vocalClarity"].is_null() => &cfg["clarity"],
                        _ => &cfg[key],
                    };
                    match field {
                        Value::Null => fallback,
                        Value::Bool(enabled) => u8::from(*enabled) as f32,
                        Value::Number(n) => n.as_f64().unwrap_or_default() as f32,
                        _ => return Err(format!("音效参数 {key} 无效，请检查配置")),
                    }
                };
                Ok(value.clamp(min, max))
            };
        let flag = |i, key, default| read(i, key, default, 0., 1.);
        let preset = |index, names: &[&str]| {
            slot(index)
                .map(|v| v.round() as usize)
                .or_else(|| names.iter().position(|&name| cfg["preset"] == name))
                .unwrap_or(1)
        };

        let mut row = [0.; STRIDE];
        let values = &mut row[1..];
        let (stage, count) = match (node.plugin_id.as_str(), node.node_id.as_str()) {
            ("org.miaobb.pitch", "pitch") => {
                values[0] = read(0, "semitones", 0., -12., 12.)?.round();
                values[1] = read(1, "cents", 0., -50., 50.)?.round();
                values[2] = flag(2, "leveling", 0.)?;
                values[3] = read(3, "targetLufs", -16., -20., -12.)?;
                values[4] = flag(4, "enabled", 1.)?;
                values[5] = flag(5, "limiter", 1.)?;
                (250., 6)
            }
            ("org.miaobb.equalizer", "eq") => {
                if !cfg["bands"].is_null() && !cfg["bands"].is_array() {
                    return Err("均衡器频段应为数值数组".into());
                }
                let (bands, bass, width) = match cfg["preset"].as_str().unwrap_or("flat") {
                    "vocal" => ([-2., -1.5, -1., 0.5, 2., 3.5, 4., 3., 1.5, 0.5], 0., 100.),
                    "live" => ([2.5, 2., 1., 0., -0.5, 0.5, 2., 3., 3.5, 2.5], 15., 130.),
                    "pop" => ([1.5, 2.5, 2., 0.5, -0.5, 0.5, 2., 3., 2.5, 1.5], 15., 110.),
                    "rock" => (
                        [3.5, 3., 1.5, -1., -1.5, 0.5, 2.5, 3.5, 3.5, 2.5],
                        20.,
                        115.,
                    ),
                    "bass" => ([6., 5.5, 4., 2., 0., -0.5, 0., 0.5, 1., 0.5], 55., 100.),
                    "edm" => (
                        [5., 4.5, 2.5, -0.5, -2., -0.5, 1.5, 3.5, 4.5, 4.],
                        40.,
                        125.,
                    ),
                    _ => ([0.; 10], 0., 100.),
                };
                for (i, db) in bands.into_iter().enumerate() {
                    values[i] = read(i, "bands", db, -12., 12.)?;
                }
                values[10] = read(10, "bassBoost", bass, 0., 100.)?;
                values[11] = read(11, "stereoWidth", width, 0., 200.)?;
                values[12] = flag(12, "enabled", 1.)?;
                values[13] = flag(13, "limiter", 1.)?;
                (300., 14)
            }
            ("org.miaobb.dynamics", "dynamics") => {
                let (compression, crossfeed, clarity) =
                    match preset(5, &["bypass", "night", "headphone", "clarity"]) {
                        0 => (0., 0., 0.),
                        2 => (20., 80., 10.),
                        3 => (45., 20., 75.),
                        _ => (70., 35., 20.),
                    };
                values[0] = flag(0, "enabled", 1.)?;
                values[1] = read(1, "compression", compression, 0., 100.)?;
                values[2] = read(2, "crossfeed", crossfeed, 0., 100.)?;
                values[3] = read(3, "vocalClarity", clarity, 0., 100.)?;
                values[4] = flag(4, "limiter", 1.)?;
                (325., 6)
            }
            ("org.miaobb.reverb", "reverb") => {
                let (wet, room, damping, delay, width) =
                    match preset(7, &["bypass", "studio", "livehouse", "hall", "ktv"]) {
                        0 => (0., 0.5, 0.5, 0., 85.),
                        2 => (30., 0.64, 0.45, 18., 85.),
                        3 => (42., 0.82, 0.35, 32., 95.),
                        4 => (36., 0.72, 0.48, 24., 85.),
                        _ => (18., 0.42, 0.62, 8., 85.),
                    };
                values[0] = flag(0, "enabled", 1.)?;
                values[1] = read(1, "wet", wet, 0., 80.)?;
                values[2] = read(2, "roomSize", room, 0.2, 0.92)?;
                values[3] = read(3, "damping", damping, 0.1, 0.85)?;
                values[4] = read(4, "preDelayMs", delay, 0., 60.)?;
                values[5] = read(5, "width", width, 0., 100.)?;
                values[6] = flag(6, "limiter", 1.)?;
                (350., 8)
            }
            ("org.miaobb.separation", _) => {
                return Err(
                    "请从场景中移除旧版人声分离节点，在播放器的音效与插件中启用独立插件".into(),
                );
            }
            (plugin, effect) => {
                return Err(format!("不支持音效 {plugin}/{effect}，请移除该节点后重试"));
            }
        };
        if params
            .keys()
            .any(|key| !matches!(key.parse::<usize>(), Ok(i) if i < count && key == &i.to_string()))
        {
            return Err(format!("{} 的参数编号无效，请检查音效配置", node.plugin_id));
        }
        row[0] = stage;
        Ok(row)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        #[test]
        fn slots_override_presets_and_effects_run_in_stage_order() {
            let nodes = [
                json!({"pluginId":"org.miaobb.reverb","nodeId":"reverb","parameters":{"7":3}}),
                json!({"pluginId":"org.miaobb.dynamics","nodeId":"dynamics","configuration":{"preset":"headphone"}}),
                json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","configuration":{"preset":"vocal","limiter":false},"parameters":{"0":42,"11":0}}),
                json!({"pluginId":"org.miaobb.pitch","nodeId":"pitch","configuration":{"semitones":2,"cents":-20}}),
            ];
            let (active, rows) = compile(nodes.to_vec()).unwrap();
            assert_eq!(
                active,
                [
                    nodes[3].clone(),
                    nodes[2].clone(),
                    nodes[1].clone(),
                    nodes[0].clone()
                ]
            );
            let mut rows = rows.chunks_exact(STRIDE);
            assert_eq!(&rows.next().unwrap()[..3], &[250., 2., -20.]);
            let eq = rows.next().unwrap();
            assert_eq!(
                (eq[0], eq[1], eq[6], eq[12], eq[14]),
                (300., 12., 3.5, 0., 0.)
            );
            assert_eq!(&rows.next().unwrap()[..5], &[325., 1., 20., 80., 10.]);
            assert_eq!(&rows.next().unwrap()[..4], &[350., 1., 42., 0.82]);
            assert_eq!(compile(vec![]).unwrap(), (vec![], vec![]));
        }

        #[test]
        fn equal_stage_instances_stay_in_input_order() {
            let eq = |id, gain| {
                json!({
                    "pluginId":"org.miaobb.equalizer","nodeId":"eq","instanceId":id,
                    "parameters":{"0":gain}
                })
            };
            let a = eq("second", 4);
            let b = eq("first", -2);
            let reverb = json!({"pluginId":"org.miaobb.reverb","nodeId":"reverb"});
            let (active, slots) = compile(vec![a.clone(), reverb.clone(), b.clone()]).unwrap();
            assert_eq!(active, [a, b, reverb]);
            assert_eq!((slots[1], slots[STRIDE + 1]), (4., -2.));
        }

        #[test]
        fn unsupported_or_invalid_nodes_reject_the_entire_scene() {
            let valid = json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq"});
            let octave =
                json!({"pluginId":"org.miaobb.pitch","nodeId":"pitch","parameters":{"0":12}});
            assert!(compile(vec![octave; 4]).is_err());
            for invalid in [
                json!({"pluginId":"org.miaobb.separation","nodeId":"mix"}),
                json!({"pluginId":"org.miaobb.equalizer","nodeId":"pitch"}),
                json!({"pluginId":"org.miaobb.pitch","nodeId":"pitch","parameters":{"0":"oops"}}),
                json!({"pluginId":"org.miaobb.dynamics","nodeId":"dynamics","parameters":{"6":0}}),
            ] {
                assert!(compile(vec![valid.clone(), invalid]).is_err());
            }
        }
    }
}
