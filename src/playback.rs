//! Native, in-window media playback. A session owns one gateway registration
//! and one decoding worker. Navigation detaches its mailbox immediately,
//! including when source preparation is still pending.

use miaobb_native_host::NativeHost;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};

mod mpv;
mod stream;
#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    pub serial: u64,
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
    /// Effective output mode. stream_info["audioOnly"] describes the source.
    pub audio_only: bool,
    pub stream_info: Value,
    pub video_ready: bool,
    pub offline: bool,
    pub preview: bool,
    pub quality: u32,
    pub qualities: Vec<u32>,
    pub audio_quality: u32,
    pub audio_qualities: Vec<u32>,
    pub line: usize,
    pub lines: Vec<String>,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            loading: false,
            paused: false,
            ended: false,
            position_ms: 0,
            duration_ms: 0,
            volume: 1.,
            speed: 1.,
            error: None,
            live: false,
            audio_only: false,
            stream_info: Value::Null,
            video_ready: false,
            offline: false,
            preview: false,
            quality: 0,
            qualities: vec![],
            audio_quality: 0,
            audio_qualities: vec![],
            line: 0,
            lines: vec![],
        }
    }
}

// Only the most recent frame and seek target are useful. The worker never
// holds the mailbox while it calls libmpv or waits on the host.
struct Session {
    status: Status,
    new_frame: Option<Frame>,
    filters: Arc<str>,
    // Requested mode is separate from the decoder-confirmed output state.
    audio_focus: bool,
    can_disable_video: bool,
    seek: Option<u64>,
    switch_line: Option<usize>,
    stopped: bool,
    dirty: bool,
    cloud_resume: Option<crate::catalog::CloudResumeResolved>,
    wake: crate::wakeup::WakeupHub,
    waiter: Arc<mpv::Waiter>,
    #[cfg(test)]
    source_id: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            status: Status::default(),
            new_frame: None,
            filters: Arc::from(""),
            audio_focus: false,
            can_disable_video: false,
            seek: None,
            switch_line: None,
            stopped: false,
            dirty: false,
            cloud_resume: None,
            wake: crate::wakeup::WakeupHub::new(),
            waiter: mpv::Waiter::new(),
            #[cfg(test)]
            source_id: None,
        }
    }
}

type Shared = Arc<Mutex<Session>>;

pub struct Playback {
    host: Arc<NativeHost>,
    runtime: Handle,
    wake: crate::wakeup::WakeupHub,
    gate: Arc<tokio::sync::Mutex<()>>,
    cancel_resolve: Option<oneshot::Sender<()>>,
    nodes: Vec<Value>,
    filters: Arc<str>,
    request: Option<Value>,
    active: Option<Shared>,
    pending_cloud_resume: Option<crate::catalog::CloudResumeResolved>,
    pub status: Status,
    pub frame: Option<Frame>,
}

impl Playback {
    pub fn new(host: Arc<NativeHost>, runtime: Handle) -> Self {
        Self {
            host,
            runtime,
            wake: crate::wakeup::WakeupHub::new(),
            gate: Arc::default(),
            cancel_resolve: None,
            nodes: Vec::new(),
            filters: Arc::from(""),
            request: None,
            active: None,
            pending_cloud_resume: None,
            status: Status::default(),
            frame: None,
        }
    }

    pub fn take_cloud_resume(&mut self) -> Option<crate::catalog::CloudResumeResolved> {
        self.pending_cloud_resume.take()
    }

    pub(crate) fn set_wakeup(&mut self, wake: crate::wakeup::WakeupHub) {
        self.wake = wake.clone();
        if let Some(active) = &self.active {
            active.lock().unwrap().wake = wake;
        }
    }

    /// Apply the same node and numeric parameter format as audioScenes.list.
    /// Reject an unsupported chain before changing the current one.
    pub fn sync_effects(&mut self, items: &[Value]) {
        self.nodes = crate::plugin_support::active(items);
        let mut effects: Vec<_> = items
            .iter()
            .filter(|i| i["enabled"] == true && i["effect"].is_object())
            .collect();
        effects.sort_by_key(|i| i["order"].as_i64().unwrap_or_default());
        let graph = effects
            .into_iter()
            .filter_map(|i| i["filter"].as_str().filter(|v| !v.is_empty()))
            .collect::<Vec<_>>()
            .join(",");
        let graph = if graph.is_empty() {
            graph
        } else {
            format!("lavfi=[{graph}]")
        };
        if graph != self.filters.as_ref() {
            self.filters = graph.into();
            if let Some(active) = &self.active {
                let waiter = {
                    let mut state = active.lock().unwrap();
                    state.filters = self.filters.clone();
                    state.waiter.clone()
                };
                waiter.notify();
            }
        }
    }

    pub fn active_nodes(&self) -> &[Value] {
        &self.nodes
    }

    /// Encode only the last decoded picture, without drawing the player UI.
    pub fn snapshot(&self, path: &Path) -> Result<(), String> {
        use skia_safe::{AlphaType, ColorType, Data, EncodedImageFormat, ImageInfo, images};

        if self.status.audio_only {
            return Err("纯音频模式暂不支持截帧".into());
        }
        let frame = self.frame.as_ref().ok_or("当前没有可截取的视频画面")?;
        let info = ImageInfo::new(
            (frame.width as i32, frame.height as i32),
            ColorType::RGBA8888,
            AlphaType::Opaque,
            None,
        );
        let image = images::raster_from_data(
            &info,
            Data::new_with_owner(frame.rgba.clone()),
            info.min_row_bytes(),
        )
        .ok_or("视频帧格式无效")?;
        let png = image
            .encode(None, EncodedImageFormat::PNG, None)
            .ok_or("截帧 PNG 编码失败")?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建截帧目录失败：{e}"))?;
        }
        let mut file =
            std::fs::File::create_new(path).map_err(|e| format!("创建截帧文件失败：{e}"))?;
        if let Err(error) = file.write_all(png.as_bytes()).and_then(|_| file.flush()) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(format!("保存截帧失败：{error}"));
        }
        Ok(())
    }

    /// Keep the existing demuxer, audio track and clock. The worker confirms
    /// the effective mode via mpv's selected video track property.
    pub fn set_audio_only(&mut self, enabled: bool) -> Result<(), String> {
        let active = self.active.as_ref().ok_or("当前没有正在播放的媒体")?;
        let mut state = active.lock().unwrap();
        if state.stopped || state.status.ended || state.status.error.is_some() {
            return Err("播放已停止，无法切换纯听模式".into());
        }
        if state.status.stream_info["audioOnly"] == true {
            return if enabled {
                Ok(())
            } else {
                Err("当前媒体只有音轨，无法恢复视频".into())
            };
        }
        if enabled == state.audio_focus {
            return Ok(());
        }
        if enabled && !state.can_disable_video {
            return Err("音视频轨道尚未就绪，无法切换纯听模式".into());
        }
        state.audio_focus = enabled;
        let waiter = state.waiter.clone();
        drop(state);
        waiter.notify();
        Ok(())
    }

    pub fn play(&mut self, payload: Value) {
        self.start(payload, false, false, false);
    }

    pub fn play_live(&mut self, payload: Value) {
        self.start(payload, true, false, false);
    }

    fn start(&mut self, payload: Value, live: bool, paused: bool, retain_frame: bool) {
        let audio_focus = retain_frame
            && self
                .active
                .as_ref()
                .is_some_and(|session| session.lock().unwrap().audio_focus);
        self.cancel();
        if !retain_frame || audio_focus {
            self.frame = None;
        }
        self.status = Status {
            live,
            line: payload["line"].as_u64().unwrap_or_default() as usize,
            loading: true,
            paused,
            position_ms: if live {
                0
            } else {
                payload["startMs"].as_u64().unwrap_or_default()
            },
            volume: self.status.volume,
            speed: if live { 1. } else { self.status.speed },
            audio_only: audio_focus,
            video_ready: self.frame.is_some(),
            ..Status::default()
        };
        self.request = payload.is_object().then(|| payload.clone());
        let session = Arc::new(Mutex::new(Session {
            status: self.status.clone(),
            filters: self.filters.clone(),
            audio_focus,
            dirty: true,
            wake: self.wake.clone(),
            ..Session::default()
        }));
        self.active = Some(session.clone());
        let host = self.host.clone();
        let gate = self.gate.clone();
        let wake = self.wake.clone();
        let (cancel, cancelled) = oneshot::channel();
        self.cancel_resolve = Some(cancel);
        self.runtime.spawn(async move {
            // The native gateway reuses URLs for identical remote tracks.
            // Releasing the old track after a new resolve can invalidate the
            // new URL, so each registration is closed before the next opens.
            let _owner = gate.lock().await;
            if session.lock().unwrap().stopped {
                return;
            }
            if let Err(error) = run(host, payload, live, session.clone(), cancelled).await {
                {
                    let mut state = session.lock().unwrap();
                    state.status.error = Some(error);
                    state.status.loading = false;
                    state.status.paused = true;
                    state.dirty = true;
                }
                wake.wake();
            }
        });
    }

    fn cancel(&mut self) {
        self.cancel_resolve = None;
        if let Some(active) = self.active.take() {
            let waiter = {
                let mut state = active.lock().unwrap();
                state.stopped = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }

    pub fn stop(&mut self) {
        self.cancel();
        self.frame = None;
        self.request = None;
        self.pending_cloud_resume = None;
        self.status = Status {
            volume: self.status.volume,
            speed: self.status.speed,
            ..Status::default()
        };
    }

    pub fn poll(&mut self) -> bool {
        let Some(active) = &self.active else {
            return false;
        };
        let mut state = active.lock().unwrap();
        if let Some(cloud_resume) = state.cloud_resume.take() {
            if let Some(req) = self.request.as_mut().and_then(Value::as_object_mut) {
                req.remove("cloudResume");
                req.insert("startMs".into(), json!(cloud_resume.start_ms));
                if cloud_resume.part_changed && !cloud_resume.part_id.is_empty() {
                    req.insert("partId".into(), json!(cloud_resume.part_id));
                }
            }
            self.pending_cloud_resume = Some(cloud_resume);
        }
        if !std::mem::take(&mut state.dirty) {
            return self.pending_cloud_resume.is_some();
        }
        self.status = state.status.clone();
        if !self.status.video_ready {
            self.frame = None;
        } else if let Some(frame) = state.new_frame.take() {
            self.frame = Some(frame);
        }
        true
    }

    pub fn retry(&mut self) {
        if let Some(mut req) = self.request.clone() {
            if !self.status.live {
                req["startMs"] = json!(if self.status.ended {
                    0
                } else {
                    self.status.position_ms
                });
            }
            self.start(req, self.status.live, false, true);
        }
    }

    pub fn on_network_changed(&mut self, available: bool) -> bool {
        if !available || self.status.offline {
            return false;
        }
        if self.status.error.is_some() && self.request.is_some() {
            self.retry();
            return true;
        }
        false
    }

    pub fn toggle(&mut self) {
        if self.status.ended || self.status.error.is_some() {
            self.retry();
        } else if let Some(active) = &self.active {
            let waiter = {
                let mut state = active.lock().unwrap();
                state.status.paused = !state.status.paused;
                self.status.paused = state.status.paused;
                state.dirty = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }

    pub fn seek(&mut self, position_ms: u64) {
        if self.status.live || self.status.error.is_some() {
            return;
        }
        let target = match self.status.duration_ms {
            0 => position_ms,
            end => position_ms.min(end),
        };
        if self.status.ended {
            if let Some(mut req) = self.request.clone() {
                req["startMs"] = json!(target);
                self.start(req, false, false, true);
            }
        } else if let Some(active) = &self.active {
            let waiter = {
                let mut state = active.lock().unwrap();
                state.seek = Some(target);
                state.status.position_ms = target;
                state.status.loading = true;
                state.dirty = true;
                self.status.position_ms = target;
                self.status.loading = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        if !volume.is_finite() {
            return;
        }
        self.status.volume = volume.clamp(0., 1.);
        if let Some(active) = &self.active {
            let waiter = {
                let mut state = active.lock().unwrap();
                state.status.volume = self.status.volume;
                state.dirty = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        if !speed.is_finite() || self.status.live {
            return;
        }
        self.status.speed = speed.clamp(0.25, 4.);
        if let Some(active) = &self.active {
            let waiter = {
                let mut state = active.lock().unwrap();
                state.status.speed = self.status.speed;
                state.dirty = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }

    pub fn change_quality(&mut self, quality: u32) {
        if self.status.offline {
            return;
        }
        if self.status.live {
            self.switch("qn", quality);
        } else {
            self.switch("quality", quality);
        }
    }

    pub fn change_audio_quality(&mut self, quality: u32) {
        if !self.status.live && !self.status.offline {
            self.switch("audioQuality", quality);
        }
    }

    pub fn change_line(&mut self, line: usize) {
        if !self.status.live || line >= self.status.lines.len() {
            return;
        }
        if self.status.ended || self.status.error.is_some() {
            self.switch("line", line as u32);
        } else if let Some(active) = &self.active {
            // All lines were registered by one live.playInfo call. Reuse
            // this exact list even if a later request would reorder it.
            if let Some(request) = &mut self.request {
                request["line"] = json!(line);
            }
            let waiter = {
                let mut state = active.lock().unwrap();
                state.status.line = line;
                state.status.loading = true;
                state.switch_line = Some(line);
                state.dirty = true;
                self.status.line = line;
                self.status.loading = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }

    fn switch(&mut self, key: &str, value: u32) {
        if let Some(mut req) = self.request.clone() {
            req[key] = json!(value);
            if key == "qn" {
                req["line"] = json!(0);
            }
            if !self.status.live {
                req["startMs"] = json!(if self.status.ended {
                    0
                } else {
                    self.status.position_ms
                });
            }
            self.start(
                req,
                self.status.live,
                self.status.paused && !self.status.ended && self.status.error.is_none(),
                true,
            );
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn preferences(req: &mut Value, settings: &Value, unmetered: bool, live: bool) {
    if live {
        if req["qn"].is_null()
            && settings["preferredLiveQuality"]
                .as_u64()
                .is_some_and(|v| v > 0)
        {
            req["qn"] = settings["preferredLiveQuality"].clone();
        }
        return;
    }
    if req["epId"].is_null()
        && let Some(ep) = req["videoId"]
            .as_str()
            .and_then(|s| s.strip_prefix("ep"))
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&id| id > 0)
    {
        req["epId"] = json!(ep);
    }
    if req["quality"].is_null() || req["quality"].as_u64() == Some(0) {
        req["quality"] = json!(miaobb_native_host::host::video_quality_for_settings(
            settings, unmetered
        ));
    }
    if req["audioQuality"].is_null() {
        let quality = match settings["preferredAudioQuality"].as_str() {
            Some("flac") => 30251,
            Some("high") => 30280,
            Some("standard") => 30232,
            _ => return,
        };
        req["audioQuality"] = json!(quality);
    }
}

async fn run(
    host: Arc<NativeHost>,
    mut request: Value,
    live: bool,
    session: Shared,
    cancelled: oneshot::Receiver<()>,
) -> Result<(), String> {
    if !request.is_object() {
        return Err("播放参数无效".into());
    }
    let core = host
        .dispatch("app.getCoreSnapshot", json!({}))
        .await
        .unwrap_or_default();
    let settings = &core["settings"];
    preferences(&mut request, settings, host.is_unmetered(), live);
    // An explicit zero comes from the detail screen's “从头播放” action.
    if !live
        && request["startMs"].is_null()
        && settings["resumePlayback"] == true
        && let Ok(history) = host.dispatch("history.list", json!({})).await
        && let Some(item) = history["items"].as_array().and_then(|items| {
            items.iter().find(|item| {
                item["videoId"] == request["videoId"] && item["partId"] == request["partId"]
            })
        })
        && let Some(pos) = item["positionMs"]
            .as_u64()
            .filter(|&p| p < item["durationMs"].as_u64().unwrap_or(0))
    {
        let wake = {
            let mut state = session.lock().unwrap();
            if state.seek.is_none() {
                state.status.position_ms = pos;
                state.dirty = true;
                Some(state.wake.clone())
            } else {
                None
            }
        };
        if let Some(wake) = wake {
            wake.wake();
        }
    }
    if session.lock().unwrap().stopped {
        return Ok(());
    }

    let (resolve, release) = if live {
        ("live.playInfo", "live.releasePlay")
    } else {
        ("media.resolve", "media.release")
    };
    let (source, cloud_resume) = if live {
        let source = tokio::select! {
            biased;
            _ = cancelled => return Ok(()),
            result = tokio::time::timeout(Duration::from_secs(45), host.dispatch(resolve, request.clone())) =>
                result.map_err(|_| "获取播放地址超时，请重试")?.map_err(|e| e.to_string())?,
        };
        (source, None)
    } else {
        let (res, cloud_resume) = tokio::select! {
            biased;
            _ = cancelled => return Ok(()),
            result = crate::catalog::resolve_media_with_cloud_resume(&host, &mut request) => result,
        };
        (res?, cloud_resume)
    };
    if let Some(cr) = cloud_resume {
        let wake = {
            let mut state = session.lock().unwrap();
            if state.seek.is_none() {
                state.status.position_ms = cr.start_ms;
            }
            state.cloud_resume = Some(cr);
            state.dirty = true;
            state.wake.clone()
        };
        wake.wake();
    }
    let release_payload = json!({"sourceId":source["sourceId"]});
    #[cfg(test)]
    {
        session.lock().unwrap().source_id = source["sourceId"].as_str().map(str::to_owned);
    }
    let cloud = !live
        && source["offline"] != true
        && core["auth"]["status"] == "authenticated"
        && settings["syncCloudHistory"] != false;
    let (tx, mut progress) = mpsc::unbounded_channel();
    let history = (!live).then_some(History { tx, last: None });

    // Dropping a Tokio runtime cancels async tasks before waiting for
    // blocking workers. Stop a live stream even if its UI outlives the runtime.
    struct CancelWorker(Shared);
    impl Drop for CancelWorker {
        fn drop(&mut self) {
            let waiter = {
                let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
                state.stopped = true;
                state.waiter.clone()
            };
            waiter.notify();
        }
    }
    let _cancel = CancelWorker(session.clone());
    // Once resolve succeeds, every exit (including cancellation, decoder
    // errors and a panicking worker) passes through the release below.
    let worker = tokio::task::spawn_blocking(move || play_source(&session, &source, live, history));
    // Write local progress in order, without making rendering wait for SQLite
    // or the cloud heartbeat. Drain the final checkpoint before re-opening.
    while let Some((position, duration, ended)) = progress.recv().await {
        request["positionMs"] = json!(position);
        request["durationMs"] = json!(duration);
        let _ = host.dispatch("history.upsert", request.clone()).await;
        if cloud
            && let Some(cid) = request["partId"]
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
        {
            let host = host.clone();
            let report = json!({
                "videoId":request["videoId"], "aid":request["aid"], "cid":cid,
                "playedTimeSec":position / 1000, "ended":ended,
            });
            tokio::spawn(async move {
                let _ = host.dispatch("history.reportProgress", report).await;
            });
        }
    }
    let result = worker.await;
    if release_payload["sourceId"]
        .as_str()
        .is_some_and(|id| !id.is_empty())
    {
        let _ = host.dispatch(release, release_payload).await;
    }
    result.map_err(|e| format!("播放器线程异常：{e}"))?
}

fn quality_ids(values: &Value) -> Vec<u32> {
    values
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_u64().or_else(|| v["qn"].as_u64()))
        .filter_map(|v| u32::try_from(v).ok())
        .collect()
}

fn play_source(
    session: &Shared,
    source: &Value,
    live: bool,
    mut history: Option<History>,
) -> Result<(), String> {
    let lines = source["lines"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let line = session.lock().unwrap().status.line;
    let line = if line < lines.len() { line } else { 0 };
    {
        let mut state = session.lock().unwrap();
        if state.stopped {
            return Ok(());
        }
        let status = &mut state.status;
        if live {
            status.quality = source["currentQn"].as_u64().unwrap_or_default() as u32;
            status.qualities = quality_ids(&source["acceptQn"]);
            status.lines = lines
                .iter()
                .map(|v| v["label"].as_str().unwrap_or("线路").to_owned())
                .collect();
            status.line = line;
        } else {
            let selection = &source["selection"];
            status.quality = selection["videoQuality"].as_u64().unwrap_or_default() as u32;
            status.qualities = quality_ids(&selection["videoQualities"]);
            status.audio_quality = selection["audioQuality"].as_u64().unwrap_or_default() as u32;
            status.audio_qualities = quality_ids(&selection["audioQualities"]);
            status.duration_ms = source["durationMs"].as_u64().unwrap_or_default();
            if status.duration_ms > 0 && status.position_ms >= status.duration_ms {
                status.position_ms = 0;
            }
            status.offline = source["offline"] == true;
            status.preview = source["isPreview"] == true;
        }
        status.stream_info = stream::resolved(source, status);
        status.audio_only |= status.stream_info["audioOnly"] == true;
        if status.audio_only {
            status.video_ready = false;
        }
        state.dirty = true;
    }
    session.lock().unwrap().wake.clone().wake();
    if live {
        // The primary source ID owns all lines. Keep it registered across
        // failover, then release the entire group in run().
        let count = lines.len().max(1);
        let mut last_error = "暂无可用直播线路".to_owned();
        let mut index = line;
        let mut attempts = 0;
        loop {
            {
                let mut state = session.lock().unwrap();
                if state.stopped {
                    return Ok(());
                }
                if let Some(selected) = state.switch_line.take() {
                    index = selected;
                    attempts = 0;
                }
                if attempts >= count {
                    return Err(last_error);
                }
                state.status.line = index;
                state.status.position_ms = 0;
                state.status.loading = true;
                state.status.stream_info = stream::resolved(source, &state.status);
                state.can_disable_video = false;
                state.dirty = true;
            }
            session.lock().unwrap().wake.clone().wake();
            let url = lines
                .get(index)
                .map(|v| &v["streamUrl"])
                .unwrap_or(&source["streamUrl"]);
            if let Some(url) = url.as_str().filter(|u| !u.is_empty()) {
                match decode(session, url, None, None) {
                    Ok(()) if session.lock().unwrap().switch_line.is_some() => continue,
                    Ok(()) => return Ok(()),
                    Err(error) => last_error = error,
                }
            }
            index = (index + 1) % count;
            attempts += 1;
        }
    }
    let video = source["videoUrl"].as_str().filter(|url| !url.is_empty());
    let audio = source["audioUrl"].as_str().filter(|url| !url.is_empty());
    let url = video.or(audio).ok_or("暂无可用媒体流")?;
    decode(session, url, audio.filter(|&a| a != url), history.as_mut())
}

fn decode(
    session: &Shared,
    url: &str,
    audio: Option<&str>,
    mut history: Option<&mut History>,
) -> Result<(), String> {
    let (mut current, mut filters, wake, waiter) = {
        let state = session.lock().unwrap();
        (
            state.status.clone(),
            state.filters.clone(),
            state.wake.clone(),
            state.waiter.clone(),
        )
    };
    let mut player =
        mpv::Player::open_with_waiter(url, audio, &current, &filters, waiter.clone())?;
    let mut next_filter_update = Instant::now();
    let mut loaded = false;
    let mut has_audio = false;
    // Preserve the actual selected ID across vid=no. A decoder that never
    // selected any video can also report "no" for an audio-only file.
    let mut video_id = None;
    let mut video_off = current.stream_info["audioOnly"] == true;
    let mut commanded_off = false;
    let mut started_at: Option<Instant> = None;
    let mut buffering = false;
    let mut seeking = false;
    let mut deadline = Instant::now() + Duration::from_secs(if current.live { 15 } else { 35 });
    loop {
        // Clear before polling mpv events/frames/session so any signal arriving
        // during this iteration wakes wait_timeout immediately without sleeping.
        waiter.clear();
        let (stopped, paused, volume, speed, target, next_filters, audio_focus) = {
            let mut state = session.lock().unwrap();
            (
                state.stopped || state.switch_line.is_some(),
                state.status.paused,
                state.status.volume,
                state.status.speed,
                if loaded { state.seek.take() } else { None },
                state.filters.clone(),
                state.audio_focus,
            )
        };
        if stopped {
            if started_at.is_some()
                && let Some(history) = history
            {
                history.save(&current, true);
            }
            return Ok(());
        }
        // Coalesce slider motion, matching the plugin panel update rate.
        if !Arc::ptr_eq(&filters, &next_filters) && Instant::now() >= next_filter_update {
            player.command(&["set", "af", &next_filters])?;
            filters = next_filters;
            next_filter_update = Instant::now() + Duration::from_millis(80);
        }
        if paused != current.paused {
            player.command(&["set", "pause", if paused { "yes" } else { "no" }])?;
            current.paused = paused;
            if paused
                && started_at.is_some()
                && let Some(history) = history.as_mut()
            {
                history.save(&current, true);
            }
        }
        if volume != current.volume {
            player.command(&["set", "volume", &(volume * 100.).to_string()])?;
            current.volume = volume;
        }
        if speed != current.speed {
            player.command(&["set", "speed", &speed.to_string()])?;
            current.speed = speed;
        }
        if let Some(target) = target {
            player.seek(target)?;
            current.position_ms = target;
            seeking = true;
            deadline = Instant::now() + Duration::from_secs(30);
        }

        let mut info_changed = false;
        while let Some(event) = player.event()? {
            match event {
                mpv::Event::Loaded => loaded = true,
                mpv::Event::Playing => {
                    started_at.get_or_insert_with(Instant::now);
                    seeking = false;
                    buffering = false;
                }
                mpv::Event::Seeking => seeking = true,
                mpv::Event::Position(ms) if !seeking => current.position_ms = ms,
                mpv::Event::Duration(ms) if !current.live && ms > 0 => current.duration_ms = ms,
                mpv::Event::Buffering(value) => buffering = value,
                mpv::Event::Audio(rate) => {
                    has_audio = true;
                    info_changed |=
                        stream::observed(&mut current.stream_info, "audioSampleRate", json!(rate));
                }
                mpv::Event::VideoTrack(track) => {
                    video_off = track.is_none();
                    if let Some(id) = track {
                        video_id = Some(id);
                        if current.stream_info["audioOnly"] == true {
                            current.stream_info["audioOnly"] = json!(false);
                            info_changed = true;
                        }
                    }
                }
                mpv::Event::Info(key, value) => {
                    info_changed |= stream::observed(&mut current.stream_info, key, value);
                }
                mpv::Event::End => {
                    if started_at.is_none() {
                        return Err("没有可播放的媒体内容".into());
                    }
                    if !current.live
                        && !seeking
                        && current.position_ms.saturating_add(5000) < current.duration_ms
                    {
                        return Err("媒体流提前中断，请重试".into());
                    }
                    current.ended = true;
                    current.paused = true;
                    if current.duration_ms > 0 {
                        current.position_ms = current.duration_ms;
                    }
                }
                _ => {}
            }
        }

        // mpv can continue playing a video after a separate track failed.
        // Give the audio output time to initialize, then surface the failure.
        if audio.is_some()
            && !has_audio
            && !paused
            && !buffering
            && !seeking
            && (current.ended || started_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(3)))
        {
            return Err("无法载入音轨，请重试或切换音质".into());
        }
        let can_disable_video = loaded && has_audio && video_id.is_some() && !current.ended;
        if can_disable_video && audio_focus != commanded_off {
            player.select_video(if audio_focus { None } else { video_id })?;
            commanded_off = audio_focus;
        }
        if !current.ended {
            if loaded
                && has_audio
                && video_off
                && video_id.is_none()
                && current.stream_info["audioOnly"] != true
            {
                stream::audio_only(&mut current.stream_info);
                info_changed = true;
            }
            // During a quality change the new decoder starts with video
            // enabled. Keep the previous audio-only output until vid=no
            // takes effect, unless the replacement has no playable audio.
            let retaining_audio = current.audio_only
                && audio_focus
                && (started_at.is_none() || has_audio || audio.is_some());
            current.audio_only = retaining_audio
                || (video_off && (has_audio || current.stream_info["audioOnly"] == true));
        }
        let frame = if current.ended || video_off {
            None
        } else {
            // Keep servicing mpv during the switch, but never publish a
            // transitional frame when retaining audio focus across a reload.
            player
                .frame()?
                .filter(|_| !commanded_off && !current.audio_only)
        };
        current.loading = !current.ended && (started_at.is_none() || buffering || seeking);
        if current.loading && Instant::now() >= deadline {
            return Err("播放缓冲超时，请重试".into());
        }
        if !current.loading {
            deadline = Instant::now() + Duration::from_secs(30);
        }
        if started_at.is_some()
            && (current.ended || (!paused && !current.loading))
            && let Some(history) = history.as_mut()
        {
            history.save(&current, current.ended);
        }
        let mut notify_ui = false;
        let filter_pending;
        {
            let mut state = session.lock().unwrap();
            if state.switch_line.is_some() {
                return Ok(());
            }
            filter_pending = !Arc::ptr_eq(&filters, &state.filters);
            state.can_disable_video = can_disable_video;
            if info_changed {
                state.status.stream_info = current.stream_info.clone();
                state.dirty = true;
                notify_ui = true;
            }
            if state.status.audio_only != current.audio_only {
                state.status.audio_only = current.audio_only;
                state.dirty = true;
                notify_ui = true;
            }
            if current.audio_only && state.status.video_ready {
                state.status.video_ready = false;
                state.new_frame = None;
                state.dirty = true;
                notify_ui = true;
            }
            if state.seek.is_none() || current.ended {
                // A control may have changed during render. Preserve it until
                // the worker consumes it on the next iteration.
                let status = &mut state.status;
                if status.position_ms != current.position_ms
                    || status.duration_ms != current.duration_ms
                    || status.loading != current.loading
                    || current.ended
                {
                    status.position_ms = current.position_ms;
                    status.duration_ms = current.duration_ms;
                    status.loading = current.loading;
                    status.ended = current.ended;
                    if current.ended {
                        status.paused = true;
                    }
                    state.dirty = true;
                    notify_ui = true;
                }
            }
            if frame.is_some() {
                state.status.video_ready = true;
                state.new_frame = frame;
                state.dirty = true;
                notify_ui = true;
            }
        }
        if notify_ui {
            wake.wake();
        }
        if current.ended {
            return Ok(());
        }
        let now = Instant::now();
        let mut wait = Duration::from_millis(if paused && !current.loading { 1000 } else { 50 });
        if filter_pending {
            wait = wait.min(next_filter_update.saturating_duration_since(now));
        }
        if current.loading {
            wait = wait.min(deadline.saturating_duration_since(now));
        }
        if audio.is_some()
            && !has_audio
            && !paused
            && !buffering
            && !seeking
            && let Some(started) = started_at
        {
            wait = wait.min((started + Duration::from_secs(3)).saturating_duration_since(now));
        }
        waiter.wait_timeout(wait);
    }
}

struct History {
    tx: mpsc::UnboundedSender<(u64, u64, bool)>,
    last: Option<(Instant, u64)>,
}

impl History {
    fn save(&mut self, status: &Status, force: bool) {
        let position = status.position_ms;
        if position == 0
            || (!force && position <= 1000)
            || self.last.is_some_and(|(time, pos)| {
                (!force && time.elapsed() < Duration::from_secs(15))
                    || (position == pos && !status.ended)
            })
        {
            return;
        }
        self.last = Some((Instant::now(), position));
        let _ = self.tx.send((position, status.duration_ms, status.ended));
    }
}
