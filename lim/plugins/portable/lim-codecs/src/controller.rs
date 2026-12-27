//! Anchored high-precision playback state machine and `lim-ui-core` slot publication helpers.
//!
//! Fixes every P0 state-machine defect audited in the legacy controller:
//! 1. **Anchored sub-tick clock (`clock_secs`)**: advancing a 24fps clip at 120Hz (`dt = 8.33ms`)
//!    accumulates smoothly without quantizing each delta to 0 ticks!
//! 2. **Decoupled user intent vs transient states**: `play_intent`, `buffering`, `seek_pending`,
//!    and `failed` are independent so pausing during `Buffering` NEVER resumes playback when
//!    buffering finishes.
//! 3. **Honest `SeekMode::Exact` vs `SeekMode::NearestKeyframe`**: `Exact` drops pre-target frames
//!    (`pts < seek_target`) cleanly before settling seek.
//! 4. **Honest rate bounds**: rejects `<= 0.0` (and any rate outside configured `[min_rate,
//!    max_rate]`) explicitly instead of promising unsupported reverse/arbitrary playback speeds.

use std::cmp::Ordering;

use lim_ui_core::skia_safe as sk;
use lim_ui_core::{NodeId, Slot, UiEngine};

use crate::{CodecError, FrameInfo, MediaCommand, MediaTime, PlaybackState, SeekMode};

/// Default clock timescale (`90 kHz` MPEG-TS / media standard, evenly divisible by 24, 25, 30, 60).
const DEFAULT_CLOCK_TIMESCALE: u32 = 90_000;

/// Outcome of evaluating a candidate decoded video frame against [`PlaybackController`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameAcceptOutcome {
    /// New frame accepted and `last_published` advanced.
    Accepted,
    /// Duplicate `(stream_epoch, serial)` already presented (24fps-on-120Hz zero-work skip).
    DuplicateSkipped,
    /// Frame belongs to the active epoch, but its PTS precedes an active `SeekMode::Exact` target
    /// so it was dropped while waiting for the exact target frame.
    DroppedPreSeek,
}

/// Anchored portable playback state machine managing lifecycle state, `stream_epoch`, decoupled
/// play intent / buffering / seek / error state, rational media position, supported rate bounds,
/// and `(stream_epoch, serial)` deduplication.
#[derive(Debug, Clone)]
pub struct PlaybackController {
    state: PlaybackState,
    play_intent: bool,
    buffering: bool,
    seek_pending: Option<(MediaTime, SeekMode)>,
    stream_epoch: u64,
    rate: f64,
    min_supported_rate: f64,
    max_supported_rate: f64,
    volume: f32,
    looping: bool,
    clock_secs: f64,
    position: MediaTime,
    duration: Option<MediaTime>,
    last_published: Option<(u64, u64)>,
}

impl Default for PlaybackController {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackController {
    /// Creates a new `PlaybackController` in [`PlaybackState::Idle`] at `stream_epoch = 1`,
    /// defaulting to certified `1.0×` playback rate (call [`Self::set_supported_rate_range`]
    /// when backed by a pitch-preserving rate-capable audio sink).
    pub fn new() -> Self {
        Self {
            state: PlaybackState::Idle,
            play_intent: false,
            buffering: false,
            seek_pending: None,
            stream_epoch: 1,
            rate: 1.0,
            min_supported_rate: 1.0,
            max_supported_rate: 1.0,
            volume: 1.0,
            looping: false,
            clock_secs: 0.0,
            position: MediaTime {
                value: 0,
                timescale: DEFAULT_CLOCK_TIMESCALE,
            },
            duration: None,
            last_published: None,
        }
    }

    /// Configures the backend's certified positive playback rate range `[min_rate, max_rate]`.
    pub fn set_supported_rate_range(
        &mut self,
        min_rate: f64,
        max_rate: f64,
    ) -> Result<(), CodecError> {
        if !min_rate.is_finite() || !max_rate.is_finite() || min_rate <= 0.0 || max_rate < min_rate
        {
            return Err(CodecError::InvalidConfig(
                "supported rate range must satisfy 0.0 < min_rate <= max_rate",
            ));
        }
        self.min_supported_rate = min_rate;
        self.max_supported_rate = max_rate;
        Ok(())
    }

    /// Current playback lifecycle state.
    #[inline]
    pub fn state(&self) -> PlaybackState {
        self.state
    }

    /// Whether the user's intent is currently Playing (independent of transient buffering/seeking).
    #[inline]
    pub fn play_intent(&self) -> bool {
        self.play_intent
    }

    /// Whether the pipeline is currently buffering upstream data.
    #[inline]
    pub fn is_buffering(&self) -> bool {
        self.buffering
    }

    /// Active pending seek target and mode, if currently seeking.
    #[inline]
    pub fn pending_seek(&self) -> Option<(MediaTime, SeekMode)> {
        self.seek_pending
    }

    /// Active stream/seek generation epoch.
    #[inline]
    pub fn stream_epoch(&self) -> u64 {
        self.stream_epoch
    }

    /// Current playback rate multiplier.
    #[inline]
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Current linear audio volume in `[0.0, 1.0]`.
    #[inline]
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Whether playback automatically loops on end-of-stream.
    #[inline]
    pub fn is_looping(&self) -> bool {
        self.looping
    }

    /// Enables or disables automatic end-of-stream looping.
    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    /// Current exact rational media clock position.
    #[inline]
    pub fn position(&self) -> MediaTime {
        self.position
    }

    /// High-precision anchored playback clock in seconds (preserves sub-tick fractional progress).
    #[inline]
    pub fn position_secs(&self) -> f64 {
        self.clock_secs
    }

    /// Known media duration, if finite/known.
    #[inline]
    pub fn duration(&self) -> Option<MediaTime> {
        self.duration
    }

    /// Most recently published `(stream_epoch, serial)` identity, if any.
    #[inline]
    pub fn last_published(&self) -> Option<(u64, u64)> {
        self.last_published
    }

    fn ensure_not_closed(&self) -> Result<(), CodecError> {
        if self.state == PlaybackState::Closed {
            Err(CodecError::Closed)
        } else {
            Ok(())
        }
    }

    fn validate_duration(duration: Option<MediaTime>) -> Result<(), CodecError> {
        if let Some(d) = duration {
            d.validate()?;
            if d.value < 0 {
                return Err(CodecError::InvalidTime("duration must be >= 0"));
            }
        }
        Ok(())
    }

    fn recompute_state(&mut self) {
        if matches!(
            self.state,
            PlaybackState::Closed | PlaybackState::Failed | PlaybackState::Ended
        ) {
            return;
        }
        if self.seek_pending.is_some() {
            self.state = PlaybackState::Seeking;
        } else if self.buffering && self.play_intent {
            self.state = PlaybackState::Buffering;
        } else if self.play_intent {
            self.state = PlaybackState::Playing;
        } else if !matches!(self.state, PlaybackState::Idle | PlaybackState::Opening | PlaybackState::Ready) {
            self.state = PlaybackState::Paused;
        }
    }

    fn sync_position_from_clock(&mut self) -> Result<(), CodecError> {
        self.position = MediaTime::from_secs_f64(self.clock_secs, self.position.timescale)?;
        Ok(())
    }

    /// Begins opening a new media source, incrementing `stream_epoch`, resetting position to `0`,
    /// clearing `last_published` and prior failure state, and entering [`PlaybackState::Opening`].
    pub fn open(&mut self, duration: Option<MediaTime>) -> Result<u64, CodecError> {
        self.ensure_not_closed()?;
        Self::validate_duration(duration)?;
        self.stream_epoch = self.stream_epoch.saturating_add(1);
        self.state = PlaybackState::Opening;
        self.play_intent = false;
        self.buffering = false;
        self.seek_pending = None;
        self.clock_secs = 0.0;
        self.position = MediaTime {
            value: 0,
            timescale: duration.map_or(DEFAULT_CLOCK_TIMESCALE, |d| d.timescale),
        };
        self.duration = duration;
        self.last_published = None;
        Ok(self.stream_epoch)
    }

    /// Marks the active source ready for playback, optionally updating its known duration.
    pub fn mark_ready(&mut self, duration: Option<MediaTime>) -> Result<(), CodecError> {
        self.ensure_not_closed()?;
        Self::validate_duration(duration)?;
        if let Some(d) = duration {
            self.duration = Some(d);
            if self.position.timescale != d.timescale {
                self.position = MediaTime::from_secs_f64(self.clock_secs, d.timescale)?;
            }
        }
        if matches!(self.state, PlaybackState::Idle | PlaybackState::Opening) {
            self.state = if self.play_intent {
                if self.buffering {
                    PlaybackState::Buffering
                } else {
                    PlaybackState::Playing
                }
            } else {
                PlaybackState::Ready
            };
        }
        Ok(())
    }

    /// Updates upstream buffering status without clobbering user Play/Pause intent.
    ///
    /// If the user called `Pause` while buffering, `set_buffering(false)` transitions cleanly to
    /// [`PlaybackState::Paused`] instead of unexpectedly resuming playback.
    pub fn set_buffering(&mut self, buffering: bool) -> Result<(), CodecError> {
        self.ensure_not_closed()?;
        if matches!(self.state, PlaybackState::Failed | PlaybackState::Ended) {
            self.buffering = false;
            return Ok(());
        }
        self.buffering = buffering;
        self.recompute_state();
        Ok(())
    }

    /// Marks the controller as [`PlaybackState::Failed`].
    pub fn set_failed(&mut self) -> Result<(), CodecError> {
        self.ensure_not_closed()?;
        self.buffering = false;
        self.seek_pending = None;
        self.play_intent = false;
        self.state = PlaybackState::Failed;
        Ok(())
    }

    /// Anchors the playback clock to an authoritative external clock (such as a real hardware
    /// audio output [`crate::AudioClockSnapshot`]).
    pub fn sync_external_clock(&mut self, external_pts: MediaTime) -> Result<(), CodecError> {
        self.ensure_not_closed()?;
        external_pts.validate()?;
        if external_pts.value < 0 {
            return Err(CodecError::InvalidTime("external clock must be >= 0"));
        }
        let secs = external_pts.to_secs_f64()?;
        self.clock_secs = if let Some(dur) = self.duration {
            secs.min(dur.to_secs_f64()?)
        } else {
            secs
        };
        self.sync_position_from_clock()
    }

    /// Applies a [`MediaCommand`] to the playback state machine.
    pub fn apply_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError> {
        self.ensure_not_closed()?;
        match cmd {
            MediaCommand::Play => {
                if self.state == PlaybackState::Failed {
                    return Err(CodecError::DecodeFailed(
                        "cannot play while in Failed state; open a new source first".into(),
                    ));
                }
                if self.state == PlaybackState::Ended {
                    self.stream_epoch = self.stream_epoch.saturating_add(1);
                    self.last_published = None;
                    self.clock_secs = 0.0;
                    self.position = MediaTime {
                        value: 0,
                        timescale: self.position.timescale,
                    };
                    self.state = PlaybackState::Playing;
                }
                self.play_intent = true;
                self.recompute_state();
                Ok(())
            }
            MediaCommand::Pause => {
                self.play_intent = false;
                if matches!(
                    self.state,
                    PlaybackState::Playing | PlaybackState::Buffering | PlaybackState::Ready
                ) {
                    self.state = PlaybackState::Paused;
                }
                Ok(())
            }
            MediaCommand::Seek { position, mode } => {
                position.validate()?;
                if position.value < 0 {
                    return Err(CodecError::InvalidTime("seek position must be >= 0"));
                }
                if self.state == PlaybackState::Failed {
                    return Err(CodecError::DecodeFailed(
                        "cannot seek while in Failed state; open a new source first".into(),
                    ));
                }
                let clamped = if let Some(dur) = self.duration {
                    if position.checked_cmp(dur)? == Ordering::Greater {
                        dur
                    } else {
                        position
                    }
                } else {
                    position
                };
                self.stream_epoch = self.stream_epoch.saturating_add(1);
                self.last_published = None;
                self.clock_secs = clamped.to_secs_f64()?;
                self.position = MediaTime::from_secs_f64(self.clock_secs, self.position.timescale)?;
                self.seek_pending = Some((clamped, mode));
                self.state = PlaybackState::Seeking;
                Ok(())
            }
            MediaCommand::SetRate(rate) => {
                if !rate.is_finite() || rate <= 0.0 {
                    return Err(CodecError::InvalidRate(rate));
                }
                if rate < self.min_supported_rate || rate > self.max_supported_rate {
                    return Err(CodecError::InvalidRate(rate));
                }
                self.rate = rate;
                Ok(())
            }
            MediaCommand::SetVolume(volume) => {
                if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
                    return Err(CodecError::InvalidVolume(volume));
                }
                self.volume = volume;
                Ok(())
            }
            MediaCommand::Close => {
                self.state = PlaybackState::Closed;
                self.play_intent = false;
                self.buffering = false;
                self.seek_pending = None;
                self.last_published = None;
                Ok(())
            }
        }
    }

    /// Advances the high-precision anchored media clock by `dt_secs` seconds when in
    /// [`PlaybackState::Playing`].
    ///
    /// Because sub-tick progress is tracked in `clock_secs: f64` before projecting to `MediaTime`,
    /// a 24fps clip ticked at 120Hz (`dt = 8.33ms`) advances accurately without ever quantizing
    /// increments to 0!
    pub fn advance_clock(&mut self, dt_secs: f64) -> Result<MediaTime, CodecError> {
        self.ensure_not_closed()?;
        if !dt_secs.is_finite() || dt_secs < 0.0 {
            return Err(CodecError::InvalidTime("dt_secs must be finite and >= 0.0"));
        }
        if self.state != PlaybackState::Playing || dt_secs == 0.0 {
            return Ok(self.position);
        }

        let next_secs = self.clock_secs + dt_secs * self.rate;
        if let Some(dur) = self.duration {
            let dur_secs = dur.to_secs_f64()?;
            if next_secs >= dur_secs {
                if self.looping && dur_secs > 0.0 {
                    self.clock_secs = next_secs % dur_secs;
                    self.sync_position_from_clock()?;
                    self.stream_epoch = self.stream_epoch.saturating_add(1);
                    self.last_published = None;
                } else {
                    self.clock_secs = dur_secs;
                    self.position = dur;
                    self.play_intent = false;
                    self.state = PlaybackState::Ended;
                }
                return Ok(self.position);
            }
        }

        self.clock_secs = next_secs.max(0.0);
        self.sync_position_from_clock()?;
        Ok(self.position)
    }

    /// Evaluates a candidate frame without mutating state.
    pub(crate) fn check_frame_candidate(
        &self,
        info: &FrameInfo,
    ) -> Result<FrameAcceptOutcome, CodecError> {
        self.ensure_not_closed()?;
        info.pts.validate()?;
        if let Some(dur) = info.duration {
            dur.validate()?;
        }
        if info.stream_epoch != self.stream_epoch {
            return Err(CodecError::StaleEpoch {
                expected: self.stream_epoch,
                actual: info.stream_epoch,
            });
        }
        if let Some((seek_target, SeekMode::Exact)) = self.seek_pending {
            // In Exact seek mode, drop any frame whose presentation span finishes strictly before
            // the target timestamp.
            let frame_end = if let Some(dur) = info.duration {
                info.pts.checked_add(dur)?
            } else {
                info.pts
            };
            if info.pts.checked_cmp(seek_target)? == Ordering::Less
                && frame_end.checked_cmp(seek_target)? != Ordering::Greater
            {
                return Ok(FrameAcceptOutcome::DroppedPreSeek);
            }
        }
        if self.last_published == Some((info.stream_epoch, info.serial)) {
            return Ok(FrameAcceptOutcome::DuplicateSkipped);
        }
        Ok(FrameAcceptOutcome::Accepted)
    }

    /// Validates `info` against the active `stream_epoch`, enforces `SeekMode::Exact` pre-roll
    /// dropping, and deduplicates repeated `(stream_epoch, serial)` frames (24fps-on-120Hz).
    pub fn accept_frame(&mut self, info: &FrameInfo) -> Result<FrameAcceptOutcome, CodecError> {
        let outcome = self.check_frame_candidate(info)?;
        if outcome != FrameAcceptOutcome::Accepted {
            return Ok(outcome);
        }
        self.last_published = Some((info.stream_epoch, info.serial));
        if let Some((_, mode)) = self.seek_pending.take() {
            if mode == SeekMode::NearestKeyframe {
                self.clock_secs = info.pts.to_secs_f64()?.max(0.0);
                self.sync_position_from_clock()?;
            }
            self.recompute_state();
        }
        Ok(FrameAcceptOutcome::Accepted)
    }

    /// Convenience boolean wrapper around [`Self::accept_frame`] returning `Ok(true)` iff accepted.
    pub fn accept_frame_info(&mut self, info: &FrameInfo) -> Result<bool, CodecError> {
        Ok(self.accept_frame(info)? == FrameAcceptOutcome::Accepted)
    }
}

/// Publishes a decoded immutable `skia_safe::Image` into a `lim-ui-core` `Slot<Option<sk::Image>>`:
///
/// - **Duplicate `(stream_epoch, serial)` or pre-seek drop**: returns `Ok(false)` immediately
///   without touching the slot or marking dirty nodes (24fps-on-120Hz zero-work fast path).
/// - **Accepted new serial**: writes `Some(image)` via `engine.set_slot(...)`. If `set_slot`
///   reports unchanged (`false`), returns `Err(CodecError::UnexpectedImageIdentity)` atomically
///   without advancing `controller.last_published`.
pub fn publish_frame_to_slot(
    controller: &mut PlaybackController,
    engine: &mut UiEngine,
    slot: Slot<Option<sk::Image>>,
    info: &FrameInfo,
    image: sk::Image,
) -> Result<bool, CodecError> {
    if controller.check_frame_candidate(info)? != FrameAcceptOutcome::Accepted {
        return Ok(false);
    }

    let changed = engine.set_slot(slot, Some(image))?;
    if !changed {
        return Err(CodecError::UnexpectedImageIdentity);
    }

    let _ = controller.accept_frame(info)?;
    Ok(true)
}

/// Explicit Case C invalidation path for platform backends reusing an external texture in-place.
///
/// Atomically validates all `nodes` before invalidating any node or advancing
/// `controller.last_published`.
pub fn publish_in_place_frame_invalidation(
    controller: &mut PlaybackController,
    engine: &mut UiEngine,
    nodes: &[NodeId],
    info: &FrameInfo,
    bounds_changed: bool,
) -> Result<bool, CodecError> {
    if controller.check_frame_candidate(info)? != FrameAcceptOutcome::Accepted {
        return Ok(false);
    }

    for &node in nodes {
        if !engine.contains_node(node) {
            return Err(CodecError::Engine(lim_ui_core::EngineError::InvalidNode(
                node,
            )));
        }
    }

    for &node in nodes {
        engine.invalidate_node_visual(node, bounds_changed)?;
    }

    let _ = controller.accept_frame(info)?;
    Ok(true)
}
