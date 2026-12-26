//! The drawer only sees presentation data. The gateway URL, identity,
//! cookies, and any unknown resolver fields stay in the decoding worker.
use super::Status;
use serde_json::{Value, json};

// Derive labels locally. In particular, never forward an arbitrary label,
// demuxer tag, or metadata string from a live line.
fn codec_label(codec: &str) -> Option<&'static str> {
    if codec.len() > 64 {
        return None;
    }
    let lower = codec.to_ascii_lowercase();
    let mut parts = lower.split('.');
    let name = parts.next()?;
    // RFC 6381 profile components (avc1.640028, hev1.1.6.L120.90, etc.).
    if !parts.all(|part| {
        !part.is_empty()
            && part.len() <= 8
            && part
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b"hlm".contains(&b))
    }) {
        return None;
    }
    Some(match name {
        "h264" | "avc" | "avc1" | "avc3" => "H.264 (AVC)",
        "h265" | "hevc" | "hvc1" | "hev1" => "H.265 (HEVC)",
        "av1" | "av01" => "AV1",
        "vp9" | "vp09" => "VP9",
        "vp8" => "VP8",
        "mpeg4" => "MPEG-4",
        "mpeg2video" => "MPEG-2",
        "flac" => "Hi-Res FLAC",
        "mp4a" if lower == "mp4a.40.2" => "AAC-LC",
        "mp4a" if lower == "mp4a.40.5" => "HE-AAC",
        "aac" | "mp4a" => "AAC",
        "opus" => "Opus",
        "mp3" => "MP3",
        "vorbis" => "Vorbis",
        "ac3" => "AC-3",
        "eac3" => "E-AC-3",
        "pcm_s16le" | "pcm_s24le" | "pcm_s32le" | "pcm_f32le" => "PCM",
        _ => return None,
    })
}

fn set_codec(info: &mut Value, key: &str, value: &Value) -> bool {
    let Some(codec) = value.as_str().map(str::trim) else {
        return false;
    };
    let Some(label) = codec_label(codec) else {
        return false;
    };
    let label_key = format!("{key}Label");
    // libmpv reports codec families. Retain profile details from the
    // resolver when they agree, e.g. mp4a.40.2 with an AAC decoder.
    let previous = info[&label_key].as_str();
    if previous == Some(label) || (label == "AAC" && matches!(previous, Some("AAC-LC" | "HE-AAC")))
    {
        return false;
    }
    info[key] = json!(codec);
    info[label_key] = json!(label);
    true
}

pub(super) fn resolved(source: &Value, status: &Status) -> Value {
    let input = &source["streamInfo"];
    let mut info = json!({
        "audioOnly": source["audioOnly"] == true || input["audioOnly"] == true
            || (!status.live && source["videoUrl"].as_str().is_none_or(str::is_empty)
                && source["audioUrl"].as_str().is_some_and(|url| !url.is_empty())),
        "offline": status.offline,
    });
    for key in [
        "videoWidth",
        "videoHeight",
        "videoBitrateKbps",
        "audioBitrateKbps",
        "videoQuality",
        "audioQuality",
        "audioSampleRate",
        "audioChannels",
    ] {
        if let Some(n) = input[key]
            .as_u64()
            .filter(|&n| n > 0 && n <= u32::MAX as u64)
        {
            info[key] = json!(n);
        }
    }
    for (key, quality) in [
        ("videoQuality", status.quality),
        ("audioQuality", status.audio_quality),
    ] {
        if quality > 0 {
            info[key] = json!(quality);
        }
    }
    let video_codec = if status.live {
        &source["lines"][status.line]["codec"]
    } else {
        &input["videoCodec"]
    };
    set_codec(&mut info, "videoCodec", video_codec);
    set_codec(&mut info, "audioCodec", &input["audioCodec"]);
    if let Some(fps) = input["fps"].as_f64().filter(|&v| v.is_finite() && v > 0.) {
        info["fps"] = json!(fps);
    }
    if input["audioFallbackReason"] == "flac-to-aac" {
        info["audioFallbackReason"] = json!("flac-to-aac");
    }
    if info["audioOnly"] == true {
        audio_only(&mut info);
    }
    info
}

pub(super) fn audio_only(info: &mut Value) {
    info["audioOnly"] = json!(true);
    if let Some(fields) = info.as_object_mut() {
        fields.retain(|key, _| !key.starts_with("video") && key != "fps");
    }
}

/// Prefer the native track dimensions to the software display buffer, which
/// is capped at 1080p. Keep nominal rates from the host when available.
pub(super) fn observed(info: &mut Value, key: &'static str, value: Value) -> bool {
    match key {
        "videoWidth" | "videoHeight" | "fps" | "audioSampleRate" | "audioChannels" => {}
        "videoCodec" | "audioCodec" => return set_codec(info, key, &value),
        "videoBitrateKbps" | "audioBitrateKbps" if info[key].is_null() => {}
        _ => return false,
    }
    if !value.as_f64().is_some_and(|n| n.is_finite() && n > 0.) || info[key] == value {
        return false;
    }
    info[key] = value;
    true
}
