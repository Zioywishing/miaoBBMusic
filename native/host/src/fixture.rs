use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::application::ports::{
    AudioSeparator, SeparationArtifacts, SeparationError, SeparationObserver, SeparationRequest,
    SeparationUpdate,
};
use miaobb_native_core::domain::catalog::{SearchPage, VideoDetail, VideoPart, VideoSummary};
use miaobb_native_core::infrastructure::bilibili::QrLogin;

use crate::source::{LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser};

pub struct FixtureSource;

fn videos() -> Vec<VideoSummary> {
    (0..12)
        .map(|index| VideoSummary {
            bvid: format!("BV1FIXTURE{:03}", index + 1),
            title: ["晴天 · 现场版", "一路向北 · Live", "夜曲 · 乐队现场"][index % 3].into(),
            creator: ["音乐现场", "城市留声机", "深夜放映室"][index % 3].into(),
            duration_ms: 240_000 + index as u64 * 3_000,
            play_count: 1_257_000 - index as u64 * 61_000,
            cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
        })
        .collect()
}

#[async_trait]
impl SourceAdapter for FixtureSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://passport.bilibili.com/fixture".into(),
            key: "fixture-key".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Authenticated(fixture_user()))
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(Some(fixture_user()))
    }

    async fn search(&self, _query: &str, page: u32) -> Result<SearchPage, SourceError> {
        let all = videos();
        let start = ((page.saturating_sub(1)) * 6) as usize;
        Ok(SearchPage {
            items: all.iter().skip(start).take(6).cloned().collect(),
            page,
            total: all.len() as u64,
            has_more: page < 2,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        let summary = videos()
            .into_iter()
            .find(|video| video.bvid == video_id)
            .unwrap_or_else(|| videos()[0].clone());
        Ok(VideoDetail {
            summary,
            description: "通过生产 Native Host Fixture Source 返回的详情。".into(),
            parts: (0_usize..4)
                .map(|index| VideoPart {
                    cid: 1000 + index as u64,
                    page: index as u32 + 1,
                    title: ["完整现场版", "舞台近景机位", "乐队纯享版", "返场特别版"][index].into(),
                    duration_ms: 60_000,
                })
                .collect(),
        })
    }

    async fn playable(
        &self,
        _video_id: &str,
        _part_id: &str,
        _quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        if let Some(path) = std::env::var_os("MIAOBB_FIXTURE_MEDIA") {
            return Ok(PlayableStream {
                url: String::new(),
                content_type: "video/mp4".into(),
                cookie_header: None,
                bytes: Some(std::fs::read(path)?),
                quality: 64,
            });
        }
        Ok(PlayableStream {
            url: String::new(),
            content_type: "audio/wav".into(),
            cookie_header: None,
            bytes: Some(fixture_wav()),
            quality: 64,
        })
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        observer: Option<crate::source::DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        if let Some(observer) = observer {
            observer(13, Some(13));
        }
        Ok(b"fixture-media".to_vec())
    }

    fn session(&self) -> Option<String> {
        Some("SESSDATA=fixture".into())
    }

    fn logout(&self) {}
}

fn fixture_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44_100;
    const CHANNELS: u16 = 2;
    const BITS_PER_SAMPLE: u16 = 16;
    const DURATION_SECONDS: usize = 60;
    let samples = vec![0_u8; SAMPLE_RATE as usize * CHANNELS as usize * 2 * DURATION_SECONDS];
    let size = 36 + samples.len() as u32;
    let mut wav = Vec::with_capacity(44 + samples.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&CHANNELS.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * CHANNELS as u32 * 2).to_le_bytes());
    wav.extend_from_slice(&(CHANNELS * 2).to_le_bytes());
    wav.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

fn fixture_user() -> SourceUser {
    SourceUser {
        id: "fixture-user".into(),
        name: "喵春".into(),
        avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
    }
}

pub struct FixtureSeparator {
    steps: u32,
    delay_ms: u64,
    stall_ms: u64,
}

#[async_trait]
impl AudioSeparator for FixtureSeparator {
    async fn separate(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        std::fs::create_dir_all(&request.output_dir)?;
        let instrumental_path = request.output_dir.join("instrumental.wav");
        let vocal_path = request.output_dir.join("vocals.wav");
        std::fs::write(&instrumental_path, fixture_wav())?;
        std::fs::write(&vocal_path, fixture_wav())?;
        if let Some(observer) = observer {
            for index in 0..self.steps {
                if !observer(SeparationUpdate {
                    progress_permille: (index + 1) * 1_000 / self.steps,
                    total_pcm_bytes: Some(u64::from(self.steps) * 44_100 * 4 * 5),
                    instrumental_pcm: vec![0; 44_100 * 4 * 5],
                    vocal_pcm: vec![0; 44_100 * 4 * 5],
                }) {
                    return Err(SeparationError::Cancelled);
                }
                let delay = if index == 0 {
                    self.stall_ms
                } else {
                    self.delay_ms
                };
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
            }
        }
        Ok(SeparationArtifacts {
            instrumental_path,
            vocal_path,
        })
    }
}

pub fn source() -> Arc<dyn SourceAdapter> {
    Arc::new(FixtureSource)
}

pub fn separator(platform: &str) -> Arc<dyn AudioSeparator> {
    Arc::new(FixtureSeparator {
        steps: 12,
        delay_ms: if platform == "mobile" { 50 } else { 20 },
        stall_ms: 7_000,
    })
}
