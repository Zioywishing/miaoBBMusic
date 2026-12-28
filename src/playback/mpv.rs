//! Narrow binding to the libmpv 2 client and software render APIs.
//!
//! The owner creates, polls, renders and destroys the player on one worker.
//! While rendering, only async commands and nonblocking event reads are used.
//! No callback or pointer to application state is retained by C.

use super::{Frame, Status};
use libloading::Library;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::{
    Arc, Condvar, Mutex, OnceLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

type Ptr = *mut c_void;
type Str = *const c_char;
type WakeupFn = unsafe extern "C" fn(Ptr);

/// Event-driven wakeup primitive shared between libmpv callbacks, UI control
/// commands, and the playback worker loop (replacing fixed 5/25ms sleep polling).
pub(super) struct Waiter {
    notified: Mutex<bool>,
    cv: Condvar,
}

impl Waiter {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            notified: Mutex::new(false),
            cv: Condvar::new(),
        })
    }

    pub(super) fn notify(&self) {
        let mut flag = self.notified.lock().unwrap_or_else(|p| p.into_inner());
        if !*flag {
            *flag = true;
            self.cv.notify_one();
        }
    }

    pub(super) fn clear(&self) {
        let mut flag = self.notified.lock().unwrap_or_else(|p| p.into_inner());
        *flag = false;
    }

    pub(super) fn wait_timeout(&self, timeout: Duration) {
        let mut flag = self.notified.lock().unwrap_or_else(|p| p.into_inner());
        if !*flag && !timeout.is_zero() {
            let (guard, _) = self
                .cv
                .wait_timeout_while(flag, timeout, |signalled| !*signalled)
                .unwrap_or_else(|p| p.into_inner());
            flag = guard;
        }
        *flag = false;
    }
}

unsafe extern "C" fn signal_waiter(ctx: Ptr) {
    // SAFETY: `ctx` is an `Arc::as_ptr` to `Player::waiter`. Callbacks are
    // cleared and libmpv threads terminated in `Player::drop` before `waiter`
    // is dropped, and this callback invokes zero libmpv API functions.
    if let Some(waiter) = unsafe { ctx.cast::<Waiter>().as_ref() } {
        waiter.notify();
    }
}

#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: Ptr,
}
#[repr(C)]
struct RawProperty {
    name: Str,
    format: c_int,
    data: Ptr,
}
#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
    // Only the prefix common to all supported versions is read.
}
#[repr(C)]
struct Param {
    kind: c_int,
    data: Ptr,
}

const END: Param = Param {
    kind: 0,
    data: null_mut(),
};
const STRING: c_int = 1;
const FLAG: c_int = 3;
const INT64: c_int = 4;
const DOUBLE: c_int = 5;

// Keep the library alive for every player, including workers shutting down
// concurrently. Its functions are resolved once, using libmpv's client.h and
// render.h declarations. The application can still open without libmpv.
macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?),* $(,)?) => {
        struct Api {
            _library: Library,
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }
        impl Api {
            fn load() -> Result<Self, String> {
                // SAFETY: only the platform's versioned libmpv ABI is loaded.
                // Each symbol's type below matches its exported C signature.
                unsafe {
                    let name = if cfg!(windows) {
                        "libmpv-2.dll"
                    } else if cfg!(target_os = "macos") {
                        "libmpv.2.dylib"
                    } else {
                        "libmpv.so.2"
                    };
                    let lib = Library::new(name)
                        .map_err(|_| format!("无法加载 {name}，请安装 libmpv 后重启应用"))?;
                    Ok(Self {
                        $($name: *lib.get(concat!(stringify!($name), "\0").as_bytes())
                            .map_err(|e| format!("libmpv 接口不兼容：{e}"))?,)*
                        _library: lib,
                    })
                }
            }
        }
    };
}
api! {
    mpv_create: fn() -> Ptr,
    mpv_initialize: fn(Ptr) -> c_int,
    mpv_terminate_destroy: fn(Ptr),
    mpv_error_string: fn(c_int) -> Str,
    mpv_set_option_string: fn(Ptr, Str, Str) -> c_int,
    mpv_observe_property: fn(Ptr, u64, Str, c_int) -> c_int,
    mpv_command_async: fn(Ptr, u64, *const Str) -> c_int,
    mpv_wait_event: fn(Ptr, f64) -> *const RawEvent,
    mpv_set_wakeup_callback: fn(Ptr, Option<WakeupFn>, Ptr),
    mpv_render_context_create: fn(*mut Ptr, Ptr, *mut Param) -> c_int,
    mpv_render_context_set_update_callback: fn(Ptr, Option<WakeupFn>, Ptr),
    mpv_render_context_update: fn(Ptr) -> u64,
    mpv_render_context_render: fn(Ptr, *mut Param) -> c_int,
    mpv_render_context_free: fn(Ptr),
}

impl Api {
    fn check(&self, code: c_int) -> Result<(), String> {
        if code >= 0 {
            return Ok(());
        }
        // SAFETY: libmpv returns a static, nul-terminated description for
        // every code, including unknown errors.
        let error = unsafe { CStr::from_ptr((self.mpv_error_string)(code)) };
        Err(format!("媒体播放失败（{}）", error.to_string_lossy()))
    }
}

#[derive(Debug)]
pub(super) enum Event {
    Loaded,
    Playing,
    Seeking,
    End,
    Position(u64),
    Duration(u64),
    Buffering(bool),
    Audio(u32),
    VideoTrack(Option<u64>),
    Info(&'static str, Value),
}

pub(super) struct Player {
    api: &'static Api,
    core: Ptr,
    render: Ptr,
    width: i64,
    height: i64,
    redraw_first: bool,
    buffers: Vec<Arc<[u8]>>,
    waiter: Arc<Waiter>,
}

impl Player {
    #[cfg(test)]
    pub(super) fn open(
        url: &str,
        audio: Option<&str>,
        status: &Status,
        filters: &str,
    ) -> Result<Self, String> {
        Self::open_with_waiter(url, audio, status, filters, Waiter::new())
    }

    pub(super) fn open_with_waiter(
        url: &str,
        audio: Option<&str>,
        status: &Status,
        filters: &str,
        waiter: Arc<Waiter>,
    ) -> Result<Self, String> {
        Self::configured(url, audio, status, filters, &[], waiter)
    }

    fn configured(
        url: &str,
        audio: Option<&str>,
        status: &Status,
        filters: &str,
        output: &[(&CStr, &str)],
        waiter: Arc<Waiter>,
    ) -> Result<Self, String> {
        static API: OnceLock<Result<Api, String>> = OnceLock::new();
        let api = API.get_or_init(Api::load).as_ref().map_err(Clone::clone)?;
        // SAFETY: an owned libmpv instance has no borrowed inputs. After a
        // successful creation, Drop handles every partial initialization path.
        let core = unsafe { (api.mpv_create)() };
        if core.is_null() {
            return Err("无法创建媒体播放器".into());
        }
        let mut player = Self {
            api,
            core,
            render: null_mut(),
            width: 0,
            height: 0,
            redraw_first: false,
            buffers: Vec::new(),
            waiter,
        };
        for (name, value) in [
            (c"config", "no"),
            (c"load-scripts", "no"),
            (c"ytdl", "no"),
            (c"audio-file-auto", "no"),
            (c"audio-display", "no"),
            (c"sub-auto", "no"),
            (c"vo", "libmpv"),
            (c"video-sync", "audio"),
            (c"osd-level", "0"),
            (c"network-timeout", "12"),
            (c"pause", if status.paused { "yes" } else { "no" }),
        ] {
            player.option(name, value)?;
        }
        #[cfg(test)]
        player.option(c"ao", "null")?;
        for &(name, value) in output {
            player.option(name, value)?;
        }
        if status.live {
            // The gateway rewrites HLS paths to opaque, extensionless IDs.
            player.option(
                c"demuxer-lavf-o",
                "allowed_extensions=ALL,extension_picky=0",
            )?;
        } else if status.position_ms != 0 {
            player.option(c"start", &seconds(status.position_ms))?;
        }
        player.option(c"volume", &(status.volume * 100.).to_string())?;
        player.option(c"speed", &status.speed.to_string())?;
        if !filters.is_empty() {
            player.option(c"af", filters)?;
        }
        if let Some(audio) = audio {
            // Escape URL separators in libmpv’s Unix path list.
            player.option(c"audio-files", &audio.replace(':', r"\:"))?;
        }

        // SAFETY: the core is live and confined to this thread. All names
        // and the render backend string are static. The last parameter is
        // the required terminator. No render call precedes successful setup.
        unsafe {
            api.check((api.mpv_initialize)(core))?;
            for (id, name, format) in [
                (1, c"time-pos", DOUBLE),
                (2, c"duration", DOUBLE),
                (3, c"dwidth", INT64),
                (4, c"dheight", INT64),
                (5, c"paused-for-cache", FLAG),
                (6, c"audio-params/samplerate", INT64),
                (7, c"vid", STRING),
                (8, c"video-params/w", INT64),
                (9, c"video-params/h", INT64),
                (10, c"container-fps", DOUBLE),
                (11, c"video-format", STRING),
                (12, c"audio-codec-name", STRING),
                (13, c"video-bitrate", DOUBLE),
                (14, c"audio-bitrate", DOUBLE),
                (15, c"audio-params/channel-count", INT64),
            ] {
                api.check((api.mpv_observe_property)(core, id, name.as_ptr(), format))?;
            }
            let mut params = [
                Param {
                    kind: 1,
                    data: c"sw".as_ptr().cast_mut().cast(),
                },
                END,
            ];
            let mut render = null_mut();
            api.check((api.mpv_render_context_create)(
                &mut render,
                core,
                params.as_mut_ptr(),
            ))?;
            player.render = render;
            let waiter_ptr = Arc::as_ptr(&player.waiter).cast_mut().cast();
            (api.mpv_set_wakeup_callback)(core, Some(signal_waiter), waiter_ptr);
            (api.mpv_render_context_set_update_callback)(render, Some(signal_waiter), waiter_ptr);
        }
        player.command(&["loadfile", url])?;
        Ok(player)
    }

    fn option(&self, name: &CStr, value: &str) -> Result<(), String> {
        let value = CString::new(value).map_err(|_| "媒体选项无效")?;
        // SAFETY: both strings remain valid for the entire option call.
        let result =
            unsafe { (self.api.mpv_set_option_string)(self.core, name.as_ptr(), value.as_ptr()) };
        self.api
            .check(result)
            .map_err(|e| format!("{} · {e}", name.to_string_lossy()))
    }

    pub(super) fn command(&self, args: &[&str]) -> Result<(), String> {
        let strings: Vec<_> = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<_, _>>()
            .map_err(|_| "媒体地址无效")?;
        let mut argv: Vec<_> = strings.iter().map(|s| s.as_ptr()).collect();
        argv.push(std::ptr::null());
        // SAFETY: the null-terminated vector and its C strings outlive the
        // call. mpv_command_async copies its arguments before returning.
        self.api
            .check(unsafe { (self.api.mpv_command_async)(self.core, 0, argv.as_ptr()) })
    }

    pub(super) fn seek(&self, ms: u64) -> Result<(), String> {
        self.command(&["seek", &seconds(ms), "absolute+exact"])
    }

    pub(super) fn select_video(&self, track: Option<u64>) -> Result<(), String> {
        let vid = track.map_or_else(|| "no".to_owned(), |id| id.to_string());
        self.command(&["set", "vid", &vid])
    }

    pub(super) fn event(&mut self) -> Result<Option<Event>, String> {
        loop {
            // SAFETY: this is the only caller of mpv_wait_event. Its nonnull
            // result and nested data stay valid until the next call. Only
            // event-specific, format-checked values are copied out.
            unsafe {
                let raw = &*(self.api.mpv_wait_event)(self.core, 0.);
                let event = match raw.id {
                    0 => return Ok(None),
                    1 => return Err("播放器已关闭".into()),
                    5 => {
                        self.api.check(raw.error)?;
                        continue;
                    }
                    7 if !raw.data.is_null() => {
                        let end = &*raw.data.cast::<EndFile>();
                        match end.reason {
                            0 => Event::End,
                            4 => {
                                self.api.check(end.error)?;
                                return Err("无法打开媒体流".into());
                            }
                            5 => continue, // playlist redirect
                            _ => return Err("播放已中断".into()),
                        }
                    }
                    8 => Event::Loaded,
                    20 => Event::Seeking,
                    21 => Event::Playing,
                    22 if !raw.data.is_null() => {
                        let property = &*raw.data.cast::<RawProperty>();
                        let data = property.data;
                        if property.format == 0 || data.is_null() {
                            match raw.userdata {
                                3 => self.width = 0,
                                4 => self.height = 0,
                                _ => {}
                            }
                            continue;
                        }
                        match (raw.userdata, property.format) {
                            (1, DOUBLE) => Event::Position(milliseconds(*data.cast::<f64>())),
                            (2, DOUBLE) => Event::Duration(milliseconds(*data.cast::<f64>())),
                            (3, INT64) => {
                                self.width = *data.cast::<i64>();
                                continue;
                            }
                            (4, INT64) => {
                                self.height = *data.cast::<i64>();
                                continue;
                            }
                            (5, FLAG) => Event::Buffering(*data.cast::<c_int>() != 0),
                            (6, INT64) if *data.cast::<i64>() > 0 => {
                                Event::Audio(*data.cast::<i64>() as u32)
                            }
                            (7 | 11 | 12, STRING) => {
                                // MPV_FORMAT_STRING points to a borrowed char *.
                                let text = *data.cast::<Str>();
                                if text.is_null() {
                                    continue;
                                }
                                let Ok(text) = CStr::from_ptr(text).to_str() else {
                                    continue;
                                };
                                match raw.userdata {
                                    7 if text == "no" => {
                                        self.redraw_first = false;
                                        Event::VideoTrack(None)
                                    }
                                    7 => match text.parse::<u64>() {
                                        Ok(id) if id > 0 => Event::VideoTrack(Some(id)),
                                        _ => continue, // "auto" before track selection
                                    },
                                    11 => Event::Info("videoCodec", json!(text)),
                                    _ => Event::Info("audioCodec", json!(text)),
                                }
                            }
                            (8 | 9 | 15, INT64) => {
                                let size = *data.cast::<i64>();
                                if size <= 0 {
                                    continue;
                                }
                                let key = match raw.userdata {
                                    8 => "videoWidth",
                                    9 => "videoHeight",
                                    _ => "audioChannels",
                                };
                                Event::Info(key, json!(size))
                            }
                            (10 | 13 | 14, DOUBLE) => {
                                let value = *data.cast::<f64>();
                                if !value.is_finite() || value <= 0. {
                                    continue;
                                }
                                if raw.userdata == 10 {
                                    Event::Info("fps", json!(value))
                                } else {
                                    let key = if raw.userdata == 13 {
                                        "videoBitrateKbps"
                                    } else {
                                        "audioBitrateKbps"
                                    };
                                    Event::Info(key, json!((value / 1000.).round().max(1.) as u64))
                                }
                            }
                            _ => continue,
                        }
                    }
                    _ => continue,
                };
                return Ok(Some(event));
            }
        }
    }

    fn has_video(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    pub(super) fn frame(&mut self) -> Result<Option<Frame>, String> {
        // SAFETY: the render context lives until Drop, and no other thread
        // calls render or update. The default API permits polling for frames.
        if unsafe { (self.api.mpv_render_context_update)(self.render) } & 1 == 0
            && !(self.redraw_first && self.has_video())
        {
            return Ok(None);
        }
        // Some demuxers don't publish display dimensions until their
        // first frame has been consumed. Render it once, then redraw that
        // same frame at its real size before handing it to the UI.
        self.redraw_first = !self.has_video();
        let [width, height] = output_size(self.width, self.height);
        let mut size = [width, height];
        let mut stride = width as usize * 4;
        let len = height as usize * stride;

        // Never reuse the buffer of a frame still held by the UI. At most
        // three pooled surfaces are retained even if the UI falls behind.
        let index = self
            .buffers
            .iter()
            .position(|b| Arc::strong_count(b) == 1)
            .unwrap_or_else(|| {
                if self.buffers.len() < 3 {
                    self.buffers.push(Arc::from([]));
                }
                self.buffers.len() - 1
            });
        let buffer = &mut self.buffers[index];
        if buffer.len() != len || Arc::get_mut(buffer).is_none() {
            *buffer = vec![0; len].into();
        }
        let pixels = Arc::get_mut(buffer).expect("exclusive render buffer");
        if pixels.as_ptr().align_offset(4) != 0 {
            return Err("视频帧内存未对齐".into());
        }
        let mut params = [
            Param {
                kind: 17,
                data: size.as_mut_ptr().cast(),
            },
            Param {
                kind: 18,
                data: c"rgb0".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: 19,
                data: std::ptr::from_mut(&mut stride).cast(),
            },
            Param {
                kind: 20,
                data: pixels.as_mut_ptr().cast(),
            },
            END,
        ];
        // SAFETY: size, stride and the four-byte aligned, exclusively owned
        // stride * height bytes live for this synchronous render call.
        self.api.check(unsafe {
            (self.api.mpv_render_context_render)(self.render, params.as_mut_ptr())
        })?;
        if self.redraw_first {
            return Ok(None);
        }
        // rgb0's fourth channel is unspecified. Set four pixels per word
        // so even unoptimized desktop builds can keep up with 1080p video.
        // SAFETY: every u128 bit pattern is valid and align_to_mut splits
        // disjoint, aligned slices. The buffer and all cuts are 4-aligned.
        let (prefix, words, suffix) = unsafe { pixels.align_to_mut::<u128>() };
        for word in words {
            *word |= 0xff000000_ff000000_ff000000_ff000000_u128.to_le();
        }
        for edge in [prefix, suffix] {
            for pixel in edge.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
        }
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        Ok(Some(Frame {
            width: width as u32,
            height: height as u32,
            rgba: Arc::clone(buffer),
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        }))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: each successful creation is owned by this Player. Clear
        // wakeup callbacks and free render context before terminating core so
        // no callback can observe `self.waiter` after drop.
        unsafe {
            (self.api.mpv_set_wakeup_callback)(self.core, None, null_mut());
            if !self.render.is_null() {
                (self.api.mpv_render_context_set_update_callback)(self.render, None, null_mut());
                (self.api.mpv_render_context_free)(self.render);
            }
            (self.api.mpv_terminate_destroy)(self.core);
        }
    }
}

fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

fn milliseconds(s: f64) -> u64 {
    (s * 1000.).round() as u64
}

fn output_size(width: i64, height: i64) -> [i32; 2] {
    // Bound software conversion work while retaining portrait and anamorphic
    // aspect ratios. A stream can report its dimensions after the first frame.
    if width <= 0 || height <= 0 {
        return [640, 360];
    }
    let (w, h) = (width as f64, height as f64);
    let scale = (1920. / w.max(h)).min(1080. / w.min(h)).min(1.);
    [
        (w * scale).round().max(1.) as i32,
        (h * scale).round().max(1.) as i32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_natural_aspect_ratio_and_bounds_allocations() {
        assert_eq!(output_size(3840, 2160), [1920, 1080]);
        assert_eq!(output_size(1440, 2560), [1080, 1920]);
        assert_eq!(output_size(640, 480), [640, 480]);
        assert_eq!(output_size(i64::MAX, 1), [1920, 1]);
        assert_eq!(seconds(12345), "12.345");
    }

    #[test]
    #[ignore = "requires ffmpeg and libmpv2"]
    fn checks_real_pcm_after_equalization_and_pitch_shift() {
        use serde_json::json;
        use std::{
            process::Command,
            time::{Duration, Instant},
        };

        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("tone.wav");
        let wave = dir.path().join("output.wav");
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=f=500:r=48000:d=1",
                    "-ac",
                    "2"
                ])
                .arg(&input)
                .status()
                .unwrap()
                .success()
        );
        let render = |nodes: &[serde_json::Value]| {
            let graph = nodes
                .iter()
                .enumerate()
                .map(|(index, n)| {
                    let name = n["pluginId"]
                        .as_str()
                        .unwrap()
                        .split('.')
                        .next_back()
                        .unwrap();
                    let m = crate::app::desktop_store::effect_fixture(
                        name,
                        n["configuration"].clone(),
                        n["parameters"].clone(),
                        index as u64,
                    );
                    m["filter"].as_str().unwrap().to_owned()
                })
                .collect::<Vec<_>>()
                .join(",");
            let af = if graph.is_empty() {
                graph
            } else {
                format!("lavfi=[{graph}]")
            };
            let mut player = Player::configured(
                input.to_str().unwrap(),
                None,
                &Status::default(),
                &af,
                &[(c"ao", "pcm"), (c"ao-pcm-file", wave.to_str().unwrap())],
                Waiter::new(),
            )
            .unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if matches!(player.event().unwrap(), Some(Event::End)) {
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            drop(player);
            let pcm = Command::new("ffmpeg")
                .args(["-nostdin", "-loglevel", "error", "-i"])
                .arg(&wave)
                .args(["-ac", "1", "-ar", "48000", "-f", "f32le", "-"])
                .output()
                .unwrap();
            assert!(
                pcm.status.success(),
                "{}",
                String::from_utf8_lossy(&pcm.stderr)
            );
            let mono = pcm
                .stdout
                .chunks_exact(4)
                .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
                .collect::<Vec<_>>();
            assert!(mono.len() > 40_000 && mono.iter().all(|x| x.is_finite()));
            let clean = &mono[12000..36000];
            let power = clean.iter().map(|x| x * x).sum::<f32>();
            let hz = clean.windows(2).filter(|w| w[0] < 0. && w[1] >= 0.).count() * 2;
            std::fs::remove_file(&wave).unwrap();
            (power.sqrt(), hz)
        };
        let (raw, hz) = render(&[]);
        assert!(hz.abs_diff(500) <= 3);
        let (boosted, _) = render(&[
            json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","parameters":{"4":6,"13":0}}),
        ]);
        assert!((boosted / raw - 2.).abs() < 0.05);
        let (gained, _) = render(&[
            json!({"pluginId":"org.miaobb.gain","configuration":{"gain":3.0,"limiter":false}}),
        ]);
        assert!((gained / raw - 3.).abs() < 0.05);
        let (limited, _) = render(&[
            json!({"pluginId":"org.miaobb.gain","configuration":{"gain":4.0,"limiter":false}}),
            json!({"pluginId":"org.miaobb.gain","configuration":{"gain":4.0,"limiter":true}}),
        ]);
        assert!(
            limited / raw > 8. && limited / raw < 11.,
            "limiter ratio {}",
            limited / raw
        );
        let (processed, shifted) = render(&[
            json!({"pluginId":"org.miaobb.reverb","nodeId":"reverb","configuration":{"preset":"hall"}}),
            json!({"pluginId":"org.miaobb.dynamics","nodeId":"dynamics","configuration":{"preset":"night"}}),
            json!({"pluginId":"org.miaobb.equalizer","nodeId":"eq","configuration":{"preset":"pop"}}),
            json!({"pluginId":"org.miaobb.pitch","nodeId":"pitch","configuration":{"semitones":12,"leveling":true}}),
        ]);
        assert!(
            processed > 0. && shifted.abs_diff(1000) < 15,
            "level {processed} · {shifted} Hz"
        );
    }
}
