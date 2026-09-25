//! Original-media production; independent of separation/model availability.
use super::fragmented_media::{FragmentManifest, FragmentedMedia};
use super::media_gateway::NativeMediaGateway;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

type Result<T> = std::io::Result<T>;
fn invalid(message: impl ToString) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message.to_string())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTimeline {
    pub origin_micros: i64,
    pub video_start_micros: i64,
    pub audio_start_micros: i64,
    pub duration_micros: i64,
}

#[derive(Deserialize)]
struct ProbeStream {
    codec_name: String,
    start_time: Option<String>,
    duration: Option<String>,
}
#[derive(Deserialize)]
struct ProbeFormat {
    start_time: Option<String>,
    duration: Option<String>,
}
#[derive(Deserialize)]
struct ProbeResult {
    frames: Vec<ProbeFrame>,
    streams: Vec<ProbeStream>,
    format: ProbeFormat,
}
#[derive(Deserialize)]
struct ProbeFrame {
    best_effort_timestamp_time: Option<String>,
}
struct Probe {
    start: i64,
    duration: i64,
    codec: String,
}

fn micros(value: Option<&str>) -> Result<i64> {
    let value = value
        .ok_or_else(|| invalid("source timestamp unavailable"))?
        .parse::<f64>()
        .map_err(invalid)?;
    if !value.is_finite() || value.abs() > 86_400.0 * 365.0 {
        return Err(invalid("invalid source timestamp"));
    }
    Ok((value * 1_000_000.0).round() as i64)
}
async fn probe(executable: &Path, url: &str, selector: &str) -> Result<Probe> {
    let mut command = tokio::process::Command::new(executable);
    command.kill_on_drop(true).args([
        "-v",
        "error",
        "-protocol_whitelist",
        "http,tcp",
        "-rw_timeout",
        "15000000",
        "-select_streams",
        selector,
        "-show_frames",
        "-read_intervals",
        "%+#32",
        "-show_entries",
        "stream=codec_name,start_time,duration:frame=best_effort_timestamp_time:format=start_time,duration",
        "-of",
        "json",
        url,
    ]);
    let result = tokio::time::timeout(Duration::from_secs(20), command.output())
        .await
        .map_err(|_| invalid("source probe timeout"))??;
    if !result.status.success() {
        return Err(invalid("source probe failed"));
    }
    let result: ProbeResult = serde_json::from_slice(&result.stdout).map_err(invalid)?;
    let stream = result
        .streams
        .first()
        .ok_or_else(|| invalid("required source track missing"))?;
    let declared_start = micros(
        stream
            .start_time
            .as_deref()
            .or(result.format.start_time.as_deref()),
    )?;
    let duration = micros(
        stream
            .duration
            .as_deref()
            .or(result.format.duration.as_deref()),
    )?;
    let start = micros(
        result
            .frames
            .first()
            .and_then(|frame| frame.best_effort_timestamp_time.as_deref()),
    )?;
    let duration = declared_start + duration - start;
    if duration <= 0 {
        return Err(invalid("empty source duration"));
    }
    Ok(Probe {
        start,
        duration,
        codec: stream.codec_name.clone(),
    })
}

pub struct OriginalMediaProducer {
    pub timeline: SourceTimeline,
    pub video_directory: PathBuf,
    pub audio_directory: PathBuf,
    video: FragmentedMedia,
    audio: FragmentedMedia,
}

impl OriginalMediaProducer {
    pub async fn start(
        ffmpeg: &Path,
        ffprobe: &Path,
        gateway: &NativeMediaGateway,
        video_url: &str,
        audio_url: Option<&str>,
        directory: &Path,
    ) -> Result<Self> {
        let audio_url = audio_url.unwrap_or(video_url);
        if !gateway.contains_registration(video_url) || !gateway.contains_registration(audio_url) {
            return Err(invalid(
                "media source must be a live native gateway registration",
            ));
        }
        let (video_info, audio_info) = tokio::try_join!(
            probe(ffprobe, video_url, "v:0"),
            probe(ffprobe, audio_url, "a:0")
        )?;
        if video_info.codec != "h264" || audio_info.codec != "aac" {
            return Err(invalid("source requires unsupported codec normalization"));
        }
        let origin = video_info.start.min(audio_info.start);
        let duration = (video_info.start + video_info.duration)
            .min(audio_info.start + audio_info.duration)
            - origin;
        if duration <= video_info.start.max(audio_info.start) - origin {
            return Err(invalid("source tracks do not overlap"));
        }
        let timeline = SourceTimeline {
            origin_micros: origin,
            video_start_micros: video_info.start - origin,
            audio_start_micros: audio_info.start - origin,
            duration_micros: duration,
        };
        std::fs::create_dir(directory)?;
        let video_directory = directory.join("video");
        let audio_directory = directory.join("original");
        let mut video_command = Command::new(ffmpeg);
        video_command.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "http,tcp,pipe",
            "-rw_timeout",
            "15000000",
            "-i",
            video_url,
            "-map",
            "0:v:0",
            "-an",
            "-c:v",
            "copy",
            "-video_track_timescale",
            "90000",
            "-movflags",
            "+empty_moov+default_base_moof+frag_keyframe",
            "-min_frag_duration",
            "2000000",
            "-flush_packets",
            "1",
            "-f",
            "mp4",
            "pipe:1",
        ]);
        let video = FragmentedMedia::spawn_normalized(
            video_command,
            &video_directory,
            timeline.video_start_micros,
            0,
        )?;
        video.set_valid_duration((i128::from(duration) * 90000 / 1_000_000) as u64)?;
        let mut audio_command = Command::new(ffmpeg);
        audio_command.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "http,tcp,pipe",
            "-rw_timeout",
            "15000000",
            "-i",
            audio_url,
            "-map",
            "0:a:0",
            "-vn",
            "-c:a",
            "aac",
            "-profile:a",
            "aac_low",
            "-ar",
            "44100",
            "-ac",
            "2",
            "-b:a",
            "192k",
            "-movflags",
            "+empty_moov+default_base_moof",
            "-frag_duration",
            "2000000",
            "-flush_packets",
            "1",
            "-f",
            "mp4",
            "pipe:1",
        ]);
        let audio = FragmentedMedia::spawn_normalized(
            audio_command,
            &audio_directory,
            timeline.audio_start_micros,
            1024,
        )?;
        audio.set_valid_duration((i128::from(duration) * 44100 / 1_000_000) as u64)?;
        Ok(Self {
            timeline,
            video_directory,
            audio_directory,
            video,
            audio,
        })
    }
    pub fn has_exited(&mut self) -> Result<bool> {
        Ok(self.video.has_exited()? && self.audio.has_exited()?)
    }

    pub fn snapshot(&self) -> Result<(FragmentManifest, FragmentManifest)> {
        Ok((self.video.snapshot()?, self.audio.snapshot()?))
    }
    /// Host runs drain on a blocking executor; dropping the owner kills both producers.
    pub fn finish(self) -> Result<(FragmentManifest, FragmentManifest)> {
        Ok((self.video.finish()?, self.audio.finish()?))
    }
}
