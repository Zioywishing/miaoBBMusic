//! A finite local clip for exercising the Android live controls. Never route
//! the desktop fixture's example playlists to the network on a device.
use crate::host::{HostConfig, HostError};
use miaobb_native_core::domain::catalog::{LiveRoomDetail, LiveRoomSummary};
use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::{collections::HashMap, fs, io::Read, path::Path, sync::Mutex};
use uuid::Uuid;

pub(crate) fn enabled(config: &HostConfig) -> bool {
    config.platform == "android" && config.source_mode.as_deref() == Some("fixture")
}

// The live list and detail otherwise cause image requests to placeholder
// hosts. Keep liveStatus for the player controls, label the sample visibly.
pub(crate) fn summary<'a>(
    config: &HostConfig,
    room: &'a LiveRoomSummary,
) -> Cow<'a, LiveRoomSummary> {
    if !enabled(config) {
        return Cow::Borrowed(room);
    }
    let mut local = room.clone();
    local.title.insert_str(0, "【本地样片】");
    local.online = 0;
    local.avatar_url.clear();
    local.cover_url.clear();
    Cow::Owned(local)
}

pub(crate) fn detail(config: &HostConfig, mut room: LiveRoomDetail) -> LiveRoomDetail {
    if enabled(config) {
        room.title.insert_str(0, "【本地样片】");
        room.description = "离线合成测试视频。各线路和画质使用同一样片。".into();
        room.online = 0;
        room.live_start_ts = None;
        room.avatar_url.clear();
        room.cover_url.clear();
        room.keyframe_url = None;
    }
    room
}

enum Clip {
    Mp4,
    // Host-side resolver tests exercise lease lifetime without an APK asset.
    #[cfg(not(target_os = "android"))]
    Silence,
}

impl Clip {
    fn check(path: &Path) -> Result<Self, HostError> {
        let invalid = || HostError::Media("缺少或无法读取本地测试视频 fixture-media.mp4".into());
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() => {}
            #[cfg(not(target_os = "android"))]
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::Silence),
            _ => return Err(invalid()),
        }
        let mut header = [0; 12];
        fs::File::open(path)
            .and_then(|mut file| file.read_exact(&mut header))
            .map_err(|_| invalid())?;
        if &header[4..8] != b"ftyp" {
            return Err(invalid());
        }
        Ok(Self::Mp4)
    }
}

pub(crate) fn play_info(
    directory: &Path,
    gateway: &NativeMediaGateway,
    live_sources: &Mutex<HashMap<String, Vec<String>>>,
    room_id: u64,
    qn: Option<u32>,
) -> Result<Value, HostError> {
    // Only the asset copied by MainActivity. No URL, path or environment override.
    let path = directory.join("fixture-media.mp4");
    let clip = Clip::check(&path)?;
    let (kind, codec, label) = match clip {
        Clip::Mp4 => ("mp4", "avc", "本地样片"),
        #[cfg(not(target_os = "android"))]
        Clip::Silence => ("wav", "pcm", "测试静音"),
    };

    // Mirror the existing fixture's line counts, with independent gateway
    // leases for line switching. Every quality/line plays the same file.
    let count = if room_id == 7_734_200 { 6 } else { 3 };
    let mut registrations: Vec<(String, String)> = Vec::with_capacity(count);
    let mut lines = Vec::with_capacity(count);
    for index in 0..count {
        let result = match clip {
            Clip::Mp4 => gateway.register(&path, "video/mp4"),
            #[cfg(not(target_os = "android"))]
            Clip::Silence => gateway.register_bytes(super::fixture_wav(1), "audio/wav"),
        };
        let url = result.map_err(|_| {
            for (_, registered) in &registrations {
                gateway.unregister(registered);
            }
            HostError::Media("注册本地测试线路失败".into())
        })?;
        let id = Uuid::new_v4().to_string();
        lines.push(json!({
            "index":index, "label":format!("{label} {}", index + 1),
            "sourceId":id, "streamUrl":url, "streamKind":kind, "codec":codec,
        }));
        registrations.push((id, url));
    }

    // live.releasePlay accepts the first ID for the entire group, or the
    // individual IDs. Register the group only after all files are ready.
    let (id, url) = &registrations[0];
    {
        let mut leases = live_sources.lock().expect("live_sources lock poisoned");
        leases.insert(
            id.clone(),
            registrations.iter().map(|(_, u)| u.clone()).collect(),
        );
        for (line_id, line_url) in registrations.iter().skip(1) {
            leases.insert(line_id.clone(), vec![line_url.clone()]);
        }
    }
    let current = qn
        .filter(|q| matches!(q, 10_000 | 400 | 250))
        .unwrap_or(10_000);
    Ok(json!({
        "fixture":true, "roomId":room_id, "sourceId":id, "streamUrl":url, "streamKind":kind,
        "currentQn":current, "acceptQn":[
            {"qn":10000,"label":"原画（模拟）"}, {"qn":400,"label":"蓝光（模拟）"},
            {"qn":250,"label":"超清（模拟）"}
        ], "lines":lines,
    }))
}
