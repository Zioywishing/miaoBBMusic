//! Activity-looper JNI host. No Rust pointer or pixel buffer escapes to Java.
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JObject, JString, JValue},
    sys::{self, jboolean, jfloat, jint, jlong},
};
use lim_clipboard::{
    ClipboardBackend, ClipboardBridge, ClipboardError, PlatformClipboard,
    set_native_clipboard_bridge,
};
use miaobb_native_host::{HostConfig, NativeHost};
use serde_json::Value;
use skia_safe::{AlphaType, Canvas, ColorType, FilterMode, ImageInfo, Paint, Rect, surfaces};

use crate::app::{App, Key};
use crate::playback;

#[path = "android_gpu.rs"]
mod android_gpu;
#[path = "android_documents.rs"]
pub(crate) mod documents;
#[cfg(feature = "fixtures")]
#[path = "android_inspect.rs"]
mod inspect;

pub async fn new_host(config: HostConfig) -> Result<crate::model::Host> {
    #[cfg(feature = "fixtures")]
    if config.source_mode.as_deref() == Some("fixture") {
        use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;

        let store = SqliteUserDataStore::open(&config.data_dir.join("user-data-fixtures.sqlite3"))?;
        let source = miaobb_native_host::fixture::source_at(&config.data_dir);
        return Ok(NativeHost::with_parts(config, store, source).await?);
    }
    Ok(NativeHost::new(config).await?)
}

// MainActivity is singleTask. Its looper owns both the non-Send LIM state and
// the Media3 bridge. Worker tasks communicate with App through its own queues.
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    // App actions run while APP is mutably borrowed. Keep their Java endpoint independent.
    static ACTIVITY: RefCell<Option<(JavaVM, GlobalRef)>> = const { RefCell::new(None) };
    static WINDOW: Cell<Option<(WindowState, Option<EditorFrame>)>> = const { Cell::new(None) };
    static POINTER_EVENTS: Cell<Vec<lim_input::PointerEvent>> = const { Cell::new(Vec::new()) };
    static SESSION: Cell<Option<SessionClock>> = const { Cell::new(None) };
}

fn activity_action(method: &str, value: &str, failure: &str) -> Result<(), String> {
    ACTIVITY.with_borrow(|slot| {
        let (vm, activity) = slot.as_ref().ok_or("Android 界面未就绪")?;
        let mut env = vm.get_env().map_err(|error| error.to_string())?;
        let result = env.with_local_frame(4, |env| {
            let value = env.new_string(value)?;
            env.call_method(
                activity.as_obj(),
                method,
                "(Ljava/lang/String;)V",
                &[JValue::Object(&value)],
            )?
            .v()
        });
        result.map_err(|error| {
            // No browser, a blocked clipboard, etc. must not poison the enclosing frame.
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            format!("{failure} · {error}")
        })
    })
}

// Installed for the Activity lifetime. Only explicit foreground actions may
// ask for clipboard text. Native EditText selection and paste stay with Android.
fn read_clipboard() -> Result<Option<String>, ClipboardError> {
    ACTIVITY.with_borrow(|slot| {
        let (vm, activity) = slot
            .as_ref()
            .ok_or_else(|| ClipboardError::Unavailable("Android 界面未就绪".into()))?;
        let mut env = vm
            .get_env()
            .map_err(|e| ClipboardError::Unavailable(e.to_string()))?;
        let result = env.with_local_frame(4, |env| -> jni::errors::Result<Option<String>> {
            let value = env
                .call_method(
                    activity.as_obj(),
                    "readClipboard",
                    "()Ljava/lang/String;",
                    &[],
                )?
                .l()?;
            if value.is_null() {
                return Ok(None);
            }
            let value = JString::from(value);
            let text = String::from(env.get_string(&value)?);
            Ok(Some(text))
        });
        result.map_err(|e| {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            ClipboardError::Unavailable(e.to_string())
        })
    })
}

pub(super) fn extension_command(method: &str, payload: &Value) -> Result<Value, String> {
    ACTIVITY.with_borrow(|slot| {
        let (vm, activity) = slot.as_ref().ok_or("Android 界面未就绪")?;
        let mut env = vm.get_env().map_err(|e| e.to_string())?;
        let result = env.with_local_frame(6, |env| -> jni::errors::Result<String> {
            let name = env.new_string(method)?;
            let arg = env.new_string(payload.to_string())?;
            let reply = JString::from(
                env.call_method(
                    activity.as_obj(),
                    "extensionCommand",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&name), JValue::Object(&arg)],
                )?
                .l()?,
            );
            let text = String::from(env.get_string(&reply)?);
            Ok(text)
        });
        let json = result.map_err(|e| {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            format!("插件通信失败 · {e}")
        })?;
        serde_json::from_str(&json).map_err(|_| "无法读取插件状态".into())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeExtensionsChanged(
    env: JNIEnv,
    _: JClass,
) {
    entry(env, |_| {
        with_app(|app| {
            app.extensions_changed();
            Ok(())
        })
    });
}

pub fn copy_text(text: &str) -> Result<(), String> {
    PlatformClipboard::new()
        .write_text(text)
        .map_err(|_| "复制失败".into())
}

pub fn open_url(url: &str) -> Result<(), String> {
    let invalid = "仅支持哔哩哔哩 HTTPS 链接";
    let parsed = reqwest::Url::parse(url).map_err(|_| invalid)?;
    let host = parsed.host_str().ok_or(invalid)?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || !(matches!(host, "bilibili.com" | "b23.tv" | "www.b23.tv")
            || host.ends_with(".bilibili.com"))
    {
        return Err(invalid.into());
    }
    // Pass only the canonical URL, never the original spelling or an intent URI.
    activity_action("openUrl", parsed.as_str(), "无法打开链接")
}

fn with_app<T>(f: impl FnOnce(&mut App) -> Result<T>) -> Result<T> {
    APP.with_borrow_mut(|slot| f(slot.as_mut().context("LIM is not initialized")?))
}

// Never unwind across JNI. Preserve an existing Java exception (e.g. an
// allocation failure), otherwise surface the native error on the caller.
fn entry<T: Default>(mut env: JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Result<T>) -> T {
    let message = match catch_unwind(AssertUnwindSafe(|| f(&mut env))) {
        Ok(Ok(value)) => return value,
        Ok(Err(error)) => format!("{error:#}"),
        Err(panic) => {
            let detail = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("unknown failure");
            format!("LIM native callback panicked: {detail}")
        }
    };
    if !env.exception_check().unwrap_or(true) {
        let _ = env.throw_new("java/lang/IllegalStateException", message);
    }
    T::default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeCreate(
    env: JNIEnv,
    view: JObject,
    activity: JObject,
) {
    entry(env, |env| {
        let fixtures = cfg!(feature = "fixtures");
        let directory = JString::from(
            env.call_method(
                &activity,
                "dataDirectory",
                "(Z)Ljava/lang/String;",
                &[fixtures.into()],
            )?
            .l()?,
        );
        let path = PathBuf::from(String::from(env.get_string(&directory)?));
        let endpoint = (env.get_java_vm()?, env.new_global_ref(&activity)?);
        playback::init(env, &activity).map_err(anyhow::Error::msg)?;
        ACTIVITY.set(Some(endpoint));
        match App::new(path, fixtures) {
            Ok(app) => {
                // Coalesce worker completions in LIM. Only the Java Handler
                // schedules a vsync and it never accesses a closed view.
                let vm = env.get_java_vm()?;
                let target = env.new_global_ref(&view)?;
                app.wake.set_signal_hook(Some(std::sync::Arc::new(move || {
                    if let Ok(mut env) = vm.attach_current_thread_as_daemon()
                        && env
                            .call_method(target.as_obj(), "wakeFromWorker", "()V", &[])
                            .is_err()
                    {
                        let _ = env.exception_clear();
                        eprintln!("Could not signal LIM view");
                    }
                })));
                set_native_clipboard_bridge(Some(ClipboardBridge::new(read_clipboard, |text| {
                    activity_action("copyText", text, "复制失败")
                        .map_err(ClipboardError::Unavailable)
                })));
                APP.set(Some(app));
            }
            Err(error) => {
                playback::shutdown();
                ACTIVITY.set(None);
                return Err(error);
            }
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeImageMemory(
    env: JNIEnv,
    _: JClass,
    pressure: jint,
) -> jint {
    use lim_image::ImageCachePressure;
    entry(env, |_| {
        with_app(|app| {
            let pressure = match pressure {
                0 => ImageCachePressure::Normal,
                1 => ImageCachePressure::Reduced,
                2 => ImageCachePressure::Background,
                3 => ImageCachePressure::Critical,
                _ => anyhow::bail!("invalid image cache pressure"),
            };
            Ok(app.images.set_pressure(pressure) as jint)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeDestroy(env: JNIEnv, _: JClass) {
    entry(env, |_| {
        // Playback::drop may still need the Java player to close the stream.
        drop(APP.take());
        set_native_clipboard_bridge(None);
        android_gpu::release(false);
        playback::shutdown();
        ACTIVITY.set(None);
        WINDOW.set(None);
        SESSION.set(None);
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeResize(
    env: JNIEnv,
    _: JClass,
    w: jfloat,
    h: jfloat,
    density: jfloat,
    ime: jfloat,
    dark: jboolean,
    reduced: jboolean,
    top: jfloat,
    right: jfloat,
    bottom: jfloat,
    left: jfloat,
) {
    entry(env, |_| {
        with_app(|app| {
            let resized = app.w != w || app.dpr != density;
            if app.keyboard.update(ime, h, resized) {
                app.invalidate();
            }
            if app.keyboard.height > 0. {
                app.discussion.waiting_ime = None;
            }
            // The window, dock, outgoing snapshots and video stay in the
            // same coordinate space. Editors consume the occlusion locally.
            app.resize(w, h, density);
            app.set_safe_area(top, right, bottom, left);
            app.set_dark(dark != 0);
            app.set_reduced_motion(reduced != 0);
            Ok(())
        })
    });
}

#[derive(Clone, Copy, PartialEq)]
struct WindowState {
    rect: [f32; 4],
    density: f32,
    back: bool,
    hand: bool,
    fullscreen: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct EditorFrame {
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
    hint: &'static str,
}

fn editor_frame(app: &mut App) -> Result<Option<EditorFrame>> {
    let Some((node, size, ink, muted, hint)) = app.scene.field else {
        app.close_input_session();
        return Ok(None);
    };
    let mut rect = app
        .scene
        .bounds(node)
        .context("input node is no longer mounted")?;
    let (id, search, multiline) = app.input_connection()?;
    // Translate the view at the transformed centre. The editable's own size
    // comes from Taffy, so a spring or opening dialog never reflows the IME.
    let size_on_page = app.scene.engine.layout(node)?.size;
    rect = Rect::from_xywh(
        if search {
            rect.left
        } else {
            rect.center_x() - size_on_page.width * 0.5
        },
        rect.center_y() - size_on_page.height * 0.5,
        size_on_page.width,
        size_on_page.height,
    );
    let argb = |c: skia_safe::Color| i32::from_be_bytes([c.a(), c.r(), c.g(), c.b()]);
    Ok(Some(EditorFrame {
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
        comment: app.discussion.composer.is_some(),
        grid: app.discussion.grid,
        sending: app.discussion.sending,
        hint,
    }))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeFrame(
    env: JNIEnv,
    view: JObject,
    bitmap: JObject,
    new_target: jboolean,
    tracing: jboolean,
    late_ns: jlong,
) -> jlong {
    entry(env, |env| {
        let now = Instant::now();
        let vsync = now
            .checked_sub(std::time::Duration::from_nanos(late_ns.max(0) as u64))
            .unwrap_or(now);
        let _frame = crate::motion::Frame::at(vsync);
        let mut presentation = None;
        let mut editor = None;
        let mut spans = Vec::new();
        let mut caret = 0i32;
        #[cfg(feature = "profiling")]
        let recording = (tracing != 0)
            .then(lim_ui_core::profile::Recording::start)
            .flatten();
        let begin = (tracing != 0).then(Instant::now);
        let mut tick_ns = 0;
        let (delay, painted, attached, starting) = with_app(|app| {
            // The shared App owns animation, player and overlay dirtiness.
            // A fresh EGL window or bitmap needs an initial full frame.
            let dirty = {
                let _scope = lim_ui_core::profile::scope("Tick");
                app.tick()
            };
            if let Some(begin) = begin {
                tick_ns = begin.elapsed().as_nanos()
            }
            let painted = if dirty || new_target != 0 {
                if bitmap.is_null() {
                    android_gpu::draw(|canvas| app.draw(canvas))?
                } else {
                    draw(env, &bitmap, |canvas| app.draw(canvas))?;
                    true
                }
            } else {
                if bitmap.is_null() {
                    android_gpu::prepare_page(app);
                }
                false
            };
            if painted {
                let _scope = lim_ui_core::profile::scope("Presentation");
                let window = WindowState {
                    rect: app.video_rect().unwrap_or_default(),
                    density: app.dpr,
                    back: app.can_back() || app.fullscreen() || app.wants_text(),
                    hand: app.pointer_active(),
                    fullscreen: app.fullscreen(),
                };
                let field = editor_frame(app)?;
                let old = WINDOW.replace(Some((window, field)));
                if old.map(|(w, _)| w) != Some(window) {
                    presentation = Some(window);
                }
                let previous = old.and_then(|(_, f)| f);
                let rescale = old.is_some_and(|(w, _)| w.density != window.density);
                let created = field.map(|f| f.id) != previous.map(|f| f.id);
                if field.is_some_and(|f| f.comment) {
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
                        if let Some(image) = app.images.request(url, false)
                            && let Some(data) =
                                image.encode(None, skia_safe::EncodedImageFormat::PNG, 100)
                        {
                            spans.push((token.clone(), data));
                            app.discussion.emotes.decorated.insert(token.clone());
                        }
                    }
                    if created {
                        caret = app
                            .editor
                            .text
                            .get(..app.editor.cursor)
                            .unwrap_or(&app.editor.text)
                            .encode_utf16()
                            .count() as i32;
                    }
                }
                if previous != field || (rescale && field.is_some()) {
                    // A new session is the only reason to seed the Editable.
                    // Never write an echo over selection or composing spans.
                    let input = if field.is_some() && field.map(|f| f.id) != previous.map(|f| f.id)
                    {
                        JObject::from(env.new_string(&app.editor.text)?)
                    } else {
                        JObject::null()
                    };
                    editor = Some((field.unwrap_or_default(), input));
                }
            }
            let delay = app.next_tick().as_millis().min(i32::MAX as u128) as jlong;
            Ok((
                delay,
                painted,
                app.media.playing(),
                app.media.transition.is_some(),
            ))
        })?;
        let paint_ns = begin.map_or(0, |t| t.elapsed().as_nanos() - tick_ns);
        let _bridge_scope = lim_ui_core::profile::scope("Bridge");
        // IME changes can dispatch Java events synchronously. Release both the
        // bitmap lock and the mutable App borrow before updating Android views.
        if let Some(window) = presentation {
            let [x, y, w, h] = window.rect;
            env.call_method(
                &view,
                "present",
                "(FFFFZZZ)V",
                &[
                    x.into(),
                    y.into(),
                    w.into(),
                    h.into(),
                    window.back.into(),
                    window.hand.into(),
                    window.fullscreen.into(),
                ],
            )?;
        }
        if let Some((f, input)) = editor {
            let [x, y, w, h] = f.bounds;
            // Java consumes both strings only when creating an editor.
            let hint = if input.is_null() {
                JObject::null()
            } else {
                JObject::from(env.new_string(f.hint)?)
            };
            env.call_method(
                &view,
                "positionEditor",
                "(JLjava/lang/String;Ljava/lang/String;FFFFFFFIIZZZZZZI)V",
                &[
                    (f.id as jlong).into(),
                    JValue::Object(&input),
                    JValue::Object(&hint),
                    x.into(),
                    y.into(),
                    w.into(),
                    h.into(),
                    f.size.into(),
                    f.top.into(),
                    f.alpha.into(),
                    f.ink.into(),
                    f.muted.into(),
                    f.active.into(),
                    f.search.into(),
                    f.multiline.into(),
                    f.comment.into(),
                    f.grid.into(),
                    f.sending.into(),
                    caret.into(),
                ],
            )?;
        }
        for (token, png) in spans {
            let text = env.auto_local(env.new_string(token)?);
            let data = env.auto_local(env.byte_array_from_slice(png.as_bytes())?);
            env.call_method(
                &view,
                "decorateComment",
                "(Ljava/lang/String;[B)V",
                &[JValue::Object(&text), JValue::Object(&data)],
            )?;
        }
        // Avoid synchronous service startup and artwork scaling during the
        // shared-cover animation. Background entry always publishes immediately.
        if !starting || !attached || SESSION.get().is_some() {
            publish_session(env, &view, attached, false)?;
        }
        if let Some(t) = begin {
            let other_ns = t.elapsed().as_nanos() - tick_ns - paint_ns;
            let tag = env.new_string("MiaoBiliLIM")?;
            let report = format!("tick_ns={tick_ns} paint_ns={paint_ns} bridge_ns={other_ns}");
            #[cfg(feature = "profiling")]
            let report = {
                drop(_bridge_scope);
                use std::fmt::Write;
                let mut report = report;
                if let Some(recording) = recording {
                    let profile = recording.finish();
                    let _ = write!(report, " lim_cut={}", u8::from(profile.truncated));
                    for node in profile.nodes {
                        // Emit static stage codes only. Never log widget content.
                        let name = if node.name.len() <= 20
                            && node.name.bytes().all(|b| b.is_ascii_alphanumeric())
                        {
                            node.name
                        } else {
                            "Other"
                        };
                        let _ = write!(
                            report,
                            " L={}:{}:{}:{}",
                            node.parent, name, node.calls, node.inclusive_ns
                        );
                    }
                }
                report
            };
            let detail = env.new_string(report)?;
            env.call_static_method(
                "android/util/Log",
                "i",
                "(Ljava/lang/String;Ljava/lang/String;)I",
                &[JValue::Object(&tag), JValue::Object(&detail)],
            )?;
        }
        Ok((delay << 1) | jlong::from(painted))
    })
}

// Android extrapolates the MediaSession clock from position and rate. Send
// transport changes and seeks immediately, with occasional timing and queue
// metadata refreshes independent of the display's frame rate.
#[derive(Clone, Copy)]
struct SessionClock {
    at: Instant,
    position: u64,
    duration: u64,
    speed: f32,
    playing: bool,
    loading: bool,
    live: bool,
}

impl SessionClock {
    fn current(&self, next: &Self) -> bool {
        if self.playing != next.playing
            || self.loading != next.loading
            || self.duration != next.duration
            || self.speed != next.speed
            || self.live != next.live
        {
            return false;
        }
        let elapsed = next.at.saturating_duration_since(self.at).as_millis() as u64;
        if !self.playing {
            return self.position == next.position && elapsed < 2_000;
        }
        if self.loading {
            return elapsed < 500 && next.position.abs_diff(self.position) < 500;
        }
        let expected = self
            .position
            .saturating_add((elapsed as f32 * self.speed) as u64);
        elapsed < 1_000 && next.position.abs_diff(expected) < 250
    }
}

// Foreground playback has already been polled by App.tick. Reading its
// snapshot here never issues a second request to the Media3 endpoint.
fn publish_session(env: &mut JNIEnv, view: &JObject, attached: bool, force: bool) -> Result<()> {
    if !attached {
        if SESSION.take().is_some() {
            env.call_method(view, "mediaStopped", "()V", &[])?;
        }
        return Ok(());
    }
    let state = with_app(|app| {
        let s = &app.player.status;
        let clock = SessionClock {
            at: Instant::now(),
            position: s.position_ms,
            duration: s.duration_ms,
            speed: s.speed as f32,
            playing: !s.paused && !s.ended && s.error.is_none(),
            loading: s.loading,
            live: s.live,
        };
        if !force && SESSION.get().is_some_and(|old| old.current(&clock)) {
            return Ok(None);
        }
        let queue = app.queue.player_ui();
        let title = env.new_string(&app.media.title)?;
        let artist = env.new_string(queue["authorName"].as_str().unwrap_or_default())?;
        let cover = env.new_string(&app.media.cover)?;
        let prev = queue["canPrev"].as_bool().unwrap_or(false);
        let next = queue["canNext"].as_bool().unwrap_or(false);
        Ok(Some((title, artist, cover, clock, prev, next)))
    })?;
    if let Some((title, artist, cover, clock, prev, next)) = state {
        // Java may immediately request artwork. APP is no longer borrowed.
        env.call_method(
            view,
            "mediaState",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;JJFZZZZZ)V",
            &[
                JValue::Object(&title),
                JValue::Object(&artist),
                JValue::Object(&cover),
                (clock.position as jlong).into(),
                (clock.duration as jlong).into(),
                clock.speed.into(),
                clock.playing.into(),
                clock.loading.into(),
                clock.live.into(),
                prev.into(),
                next.into(),
            ],
        )?;
        SESSION.set(Some(clock));
    }
    Ok(())
}

// Null means a background tick. System controls use the same Rust queue,
// gateway and decoder as the foreground UI, even when the screen is off.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeMedia(
    env: JNIEnv,
    view: JObject,
    command: JString,
    position: jlong,
) -> jint {
    entry(env, |env| {
        let command = if command.is_null() {
            None
        } else {
            Some(String::from(env.get_string(&command)?))
        };
        let delay = with_app(|app| {
            if !app.media.playing() {
                return Ok(0);
            }
            if command.is_none() {
                app.poll_media(Instant::now());
                if app.images.pending() {
                    let failed = app.images.failure_stamp();
                    if app.images.poll() {
                        app.scan = true;
                        app.dirty = true;
                    }
                    if failed != app.images.failure_stamp() {
                        app.invalidate();
                    }
                }
            }
            let s = &app.player.status;
            let paused = s.paused || s.ended || s.error.is_some();
            let action = match command.as_deref() {
                Some("play") if paused => Some("player.toggle"),
                Some("pause") if !paused => Some("player.toggle"),
                Some("prev") if app.queue.can_prev() => Some("player.prev"),
                Some("next") if app.queue.can_next() => Some("player.next"),
                Some("seek") if !s.live && position >= 0 => Some("player.seek"),
                Some("stop") => Some("player.close"),
                _ => None,
            };
            if let Some(key) = action {
                app.media_action(key, Value::from(position));
            }
            if !app.media.playing() {
                return Ok(0);
            }
            let s = &app.player.status;
            Ok(if s.loading || command.is_some() {
                250
            } else if s.paused && !s.ended {
                1_000
            } else {
                500
            })
        })?;
        publish_session(env, &view, delay > 0, command.is_some())?;
        Ok(delay)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeArtwork(
    env: JNIEnv,
    _: JClass,
    bitmap: JObject,
) -> jboolean {
    entry(env, |env| {
        let cover = with_app(|app| Ok(app.images.request(&app.media.cover, false)))?;
        let Some(image) = cover else {
            return Ok(sys::JNI_FALSE);
        };
        draw(env, &bitmap, |canvas| {
            let size = canvas.base_layer_size();
            let (w, h) = (size.width as f32, size.height as f32);
            let scale = (w / image.width() as f32).max(h / image.height() as f32);
            let (iw, ih) = (image.width() as f32 * scale, image.height() as f32 * scale);
            let dst = Rect::from_xywh((w - iw) * 0.5, (h - ih) * 0.5, iw, ih);
            canvas.draw_image_rect_with_sampling_options(
                &image,
                None,
                dst,
                FilterMode::Linear,
                &Paint::default(),
            );
            Ok(())
        })?;
        Ok(sys::JNI_TRUE)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativePointer(
    env: JNIEnv,
    _: JClass,
    action: jint,
    x: jfloat,
    y: jfloat,
    timestamp: jlong,
    device: jint,
    contact: jint,
    tool: jint,
    buttons: jint,
    pressure: jfloat,
) {
    use lim_input::{
        PointerPhase as Phase,
        android_bridge::{
            AndroidMotionSample, android_motion_action, android_motion_to_pointer_data,
        },
    };
    entry(env, |_| {
        with_app(|app| {
            let view = app.ime.view();
            if action == android_motion_action::CANCEL {
                app.contacts.cancel_all(view, timestamp as u64);
                app.pointer_cancel();
                return Ok(());
            }
            let sample = AndroidMotionSample {
                action_masked: action,
                timestamp_ns: timestamp as u64,
                device_id: device,
                pointer_id: contact,
                tool_type: tool,
                button_state: buttons as u32,
                pressure,
                x: x as f64,
                y: y as f64,
                tilt: None,
                orientation: None,
                radius: None,
                scroll_axes: None,
            };
            if let Some(raw) = android_motion_to_pointer_data(&sample) {
                // The normalizer may synthesize more than one event. Keep
                // their ordering and reuse the looper's allocation across samples.
                let mut events = POINTER_EVENTS.take();
                app.contacts.push(view, app.dpr as f64, raw, &mut events)?;
                for event in events.drain(..) {
                    let [x, y] = event.position.map(|v| v as f32);
                    match event.phase {
                        Phase::Down => app.pointer_down(x, y),
                        Phase::Up => app.pointer_up(x, y),
                        Phase::Move | Phase::Hover => app.pointer_move(x, y),
                        Phase::Cancel | Phase::Remove => app.pointer_cancel(),
                        _ => {}
                    }
                }
                POINTER_EVENTS.set(events);
            }
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeWheel(
    env: JNIEnv,
    _: JClass,
    delta: jfloat,
) {
    entry(env, |_| {
        with_app(|app| {
            app.wheel(delta);
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeKey(
    env: JNIEnv,
    _: JClass,
    code: jint,
    meta: jint,
) -> jboolean {
    use lim_input::{
        PhysicalKey as P,
        android_bridge::{android_keycode_to_physical, android_meta_to_modifiers},
    };
    entry(env, |_| {
        let mods = android_meta_to_modifiers(meta);
        with_app(|app| {
            // System navigation, DPAD_CENTER, SEARCH and REFRESH have no HID
            // mapping in LIM. All normal keyboard input uses the plugin.
            let key = match (code, android_keycode_to_physical(code)) {
                (4, _) if app.fullscreen() && !app.wants_text() && app.modal.is_none() => {
                    app.set_fullscreen(false);
                    return Ok(sys::JNI_TRUE);
                }
                (4, _) => Key::Back,
                (23, _) | (_, P::ENTER) => Key::Enter,
                (84, _) => Key::Search,
                (285, _) | (_, P::F5) => Key::Refresh,
                (_, P::ESCAPE) => Key::Escape,
                (_, P::SPACE) => Key::Space,
                (_, P::TAB) if mods.shift() => Key::ShiftTab,
                (_, P::TAB) => Key::Tab,
                (_, P::BACKSPACE) => Key::Backspace,
                (_, P::DELETE) => Key::Delete,
                (_, P::ARROW_LEFT) => Key::Left,
                (_, P::ARROW_RIGHT) => Key::Right,
                (_, P::ARROW_UP) => Key::Up,
                (_, P::ARROW_DOWN) => Key::Down,
                (_, P::HOME) => Key::Home,
                (_, P::END) => Key::End,
                (_, P::PAGE_UP) => Key::PageUp,
                (_, P::PAGE_DOWN) => Key::PageDown,
                (_, P::KEY_F) if mods.control() => Key::Search,
                (_, P::KEY_R) if mods.control() => Key::Refresh,
                (_, P::F11) => Key::Fullscreen,
                (_, P::KEY_A) if mods.control() => Key::SelectAll,
                _ => return Ok(sys::JNI_FALSE),
            };
            Ok(app.key(key).into())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeReplaceText(
    env: JNIEnv,
    view: JObject,
    id: jlong,
    input: JString,
    anchor: jint,
    caret: jint,
    start: jint,
    end: jint,
) {
    entry(env, |env| {
        let text = String::from(env.get_string(&input)?);
        if let Some(c) =
            with_app(|app| app.editable_snapshot(id as u64, text, [anchor, caret], [start, end]))?
        {
            let value = JObject::from(env.new_string(&c.text)?);
            let (s, e) = c
                .composing
                .map_or((-1, -1), |v| (v.start as jint, v.end as jint));
            env.call_method(
                &view,
                "correctEditor",
                "(JLjava/lang/String;IIII)V",
                &[
                    id.into(),
                    JValue::Object(&value),
                    (c.selection.base as jint).into(),
                    (c.selection.extent as jint).into(),
                    s.into(),
                    e.into(),
                ],
            )?;
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimView_nativeEditorFocus(
    env: JNIEnv,
    _: JClass,
    id: jlong,
    focus: jboolean,
) {
    entry(env, |_| {
        with_app(|app| {
            if app.ime.active_connection() == Some(lim_input::ImeConnectionId(id as u64)) {
                if app.discussion.composer.is_some() {
                    if focus != 0 && app.discussion.grid {
                        app.show_grid(false);
                    } else if focus == 0 && !app.discussion.grid && !app.discussion.sending {
                        app.close_comment(true);
                    }
                } else if focus != 0 {
                    app.focus_search()
                } else if app.wants_text() {
                    app.blur()
                }
            }
            Ok(())
        })
    });
}

// NDK <android/bitmap.h>. Java ARGB_8888 is RGBA_8888 in native memory.
#[repr(C)]
#[derive(Default)]
struct BitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

#[link(name = "jnigraphics")]
unsafe extern "C" {
    fn AndroidBitmap_getInfo(
        env: *mut sys::JNIEnv,
        bitmap: sys::jobject,
        info: *mut BitmapInfo,
    ) -> i32;
    fn AndroidBitmap_lockPixels(
        env: *mut sys::JNIEnv,
        bitmap: sys::jobject,
        pixels: *mut *mut c_void,
    ) -> i32;
    fn AndroidBitmap_unlockPixels(env: *mut sys::JNIEnv, bitmap: sys::jobject) -> i32;
}

struct PixelLock(*mut sys::JNIEnv, sys::jobject);
impl Drop for PixelLock {
    fn drop(&mut self) {
        // SAFETY: draw creates exactly one guard per successful lock. It drops
        // on the calling thread after Skia, before the JNI local refs expire.
        unsafe { AndroidBitmap_unlockPixels(self.0, self.1) };
    }
}

fn draw(env: &JNIEnv, bitmap: &JObject, render: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
    let (env, bitmap) = (env.get_raw(), bitmap.as_raw());
    let mut info = BitmapInfo::default();
    // SAFETY: the references belong to this JNI callback, and info has the
    // NDK layout. Only the private software bitmap created by LimView is used.
    let result = unsafe { AndroidBitmap_getInfo(env, bitmap, &mut info) };
    ensure!(
        result == 0 && info.format == 1,
        "expected an Android RGBA_8888 bitmap"
    );
    let size = (i32::try_from(info.width)?, i32::try_from(info.height)?);
    let image = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None);
    let stride = info.stride as usize;
    let len = image.compute_byte_size(stride);
    ensure!(
        stride >= image.min_row_bytes() && len > 0 && len <= isize::MAX as usize,
        "invalid bitmap layout"
    );
    let mut pixels = std::ptr::null_mut();
    // SAFETY: successful lock pins the buffer for this callback. PixelLock
    // balances it on every return, including draw failures and unwinding.
    let result = unsafe { AndroidBitmap_lockPixels(env, bitmap, &mut pixels) };
    ensure!(result == 0, "AndroidBitmap_lockPixels failed ({result})");
    let _lock = PixelLock(env, bitmap);
    ensure!(!pixels.is_null(), "Android bitmap has no pixels");
    // SAFETY: Skia borrows exactly the described rows. No slices or surfaces
    // survive the lock and no Java thread writes to this mutable bitmap.
    let buffer = unsafe { std::slice::from_raw_parts_mut(pixels.cast::<u8>(), len) };
    let mut surface = surfaces::wrap_pixels(&image, buffer, stride, Some(&crate::surface_props()))
        .context("Skia could not wrap Android bitmap")?;
    render(surface.canvas())
}
