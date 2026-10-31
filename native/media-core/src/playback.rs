//! Output-driven state transitions. This module never polls plugins or owns their tasks.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Preparing,
    Playing,
    Paused,
    Buffering,
    Seeking,
    Ended,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Playing,
    Paused,
    Stopped,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Audio = 0,
    Video = 1,
}
#[derive(Clone, Copy, Debug)]
pub struct Watermarks {
    pub startup_us: i64,
    pub seek_us: i64,
    pub recovery_us: i64,
}
#[derive(Clone, Copy, Debug)]
pub struct Coverage {
    pub start_us: i64,
    pub end_us: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidTime,
    InvalidWatermark,
    NoRequiredOutput,
    EpochExhausted,
}

pub struct Session {
    epoch: u64,
    state: State,
    intent: Intent,
    position_us: i64,
    required: [bool; 2],
    coverage: [Option<Coverage>; 2],
    watermarks: Watermarks,
    resume_watermark_us: i64,
    eos_us: Option<i64>,
    device_ready: bool,
}

impl Session {
    pub fn new(audio: bool, video: bool, watermarks: Watermarks) -> Result<Self, Error> {
        if !audio && !video {
            return Err(Error::NoRequiredOutput);
        }
        if [
            watermarks.startup_us,
            watermarks.seek_us,
            watermarks.recovery_us,
        ]
        .iter()
        .any(|&x| x < 0)
        {
            return Err(Error::InvalidWatermark);
        }
        Ok(Self {
            epoch: 0,
            state: State::Idle,
            intent: Intent::Stopped,
            position_us: 0,
            required: [audio, video],
            coverage: [None, None],
            watermarks,
            resume_watermark_us: watermarks.startup_us,
            eos_us: None,
            device_ready: false,
        })
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn intent(&self) -> Intent {
        self.intent
    }
    pub fn position_us(&self) -> i64 {
        self.position_us
    }
    /// Explicit sink selection (e.g. app backgrounding). This never bypasses
    /// a processor on a required path or substitutes another audio output.
    pub fn require_outputs(&mut self,audio:bool,video:bool)->Result<(),Error> {
        if !audio && !video {return Err(Error::NoRequiredOutput);}
        self.required=[audio,video];self.evaluate();Ok(())
    }

    pub fn open(&mut self, autoplay: bool) -> Result<u64, Error> {
        self.next_epoch()?;
        self.position_us = 0;
        self.intent = if autoplay {
            Intent::Playing
        } else {
            Intent::Paused
        };
        self.resume_watermark_us = self.watermarks.startup_us;
        self.state = if autoplay {
            State::Preparing
        } else {
            State::Paused
        };
        Ok(self.epoch)
    }
    pub fn seek(&mut self, position_us: i64) -> Result<u64, Error> {
        if position_us < 0 {
            return Err(Error::InvalidTime);
        }
        self.next_epoch()?;
        self.position_us = position_us;
        self.resume_watermark_us = self.watermarks.seek_us;
        self.state = if self.intent == Intent::Playing {
            State::Seeking
        } else {
            State::Paused
        };
        Ok(self.epoch)
    }
    fn next_epoch(&mut self) -> Result<(), Error> {
        self.epoch = self.epoch.checked_add(1).ok_or(Error::EpochExhausted)?;
        self.coverage = [None, None];
        self.eos_us = None;
        Ok(())
    }
    pub fn pause(&mut self) {
        self.intent = Intent::Paused;
        if self.state != State::Error {
            self.state = State::Paused;
        }
    }
    pub fn play(&mut self) {
        self.intent = Intent::Playing;
        if !matches!(self.state, State::Error | State::Ended) {
            self.evaluate();
        }
    }
    pub fn stop(&mut self) -> Result<(), Error> {
        self.next_epoch()?;
        self.intent = Intent::Stopped;
        self.state = State::Idle;
        Ok(())
    }
    pub fn device_ready(&mut self, ready: bool) {
        self.device_ready = ready;
        self.evaluate();
    }

    /// The sink publishes its current contiguous valid horizon, not task progress.
    /// Returns false for an old execution; old data must not unblock a new seek.
    pub fn supply(
        &mut self,
        epoch: u64,
        stream: Stream,
        coverage: Coverage,
    ) -> Result<bool, Error> {
        if epoch != self.epoch {
            return Ok(false);
        }
        if coverage.start_us < 0 || coverage.end_us < coverage.start_us {
            return Err(Error::InvalidTime);
        }
        self.coverage[stream as usize] = Some(coverage);
        self.evaluate();
        Ok(true)
    }
    /// Called only after the graph has drained all required outputs for this epoch.
    pub fn finish(&mut self, epoch: u64, final_us: i64) -> Result<bool, Error> {
        if epoch != self.epoch {
            return Ok(false);
        }
        if final_us < self.position_us {
            return Err(Error::InvalidTime);
        }
        self.eos_us = Some(final_us);
        self.evaluate();
        Ok(true)
    }
    pub fn fail(&mut self, epoch: u64) -> bool {
        if epoch != self.epoch {
            return false;
        }
        self.state = State::Error;
        true
    }
    pub fn buffered_us(&self) -> i64 {
        self.required
            .iter()
            .enumerate()
            .filter(|(_, yes)| **yes)
            .map(|(i, _)| {
                self.coverage[i]
                    .filter(|r| r.start_us <= self.position_us)
                    .map_or(0, |r| r.end_us.saturating_sub(self.position_us).max(0))
            })
            .min()
            .unwrap_or(0)
    }
    /// A sink may commit only the portion that all required outputs can present.
    /// Device silence while buffering is deliberately not a media-time advance.
    pub fn present(&mut self, epoch: u64, duration_us: i64) -> Result<i64, Error> {
        if duration_us < 0 {
            return Err(Error::InvalidTime);
        }
        if epoch != self.epoch || self.state != State::Playing {
            return Ok(0);
        }
        let mut take = duration_us.min(self.buffered_us());
        if let Some(end) = self.eos_us {
            take = take.min(end.saturating_sub(self.position_us));
        }
        self.position_us = self
            .position_us
            .checked_add(take)
            .ok_or(Error::InvalidTime)?;
        self.evaluate();
        Ok(take)
    }
    pub fn waiting_outputs(&self)->[bool;2] {
        let required=if self.state==State::Playing {1}else{self.resume_watermark_us.max(1)};
        let required=self.eos_us.map_or(required,|end|required.min(end.saturating_sub(self.position_us).max(0)));
        [0,1].map(|index|self.required[index] && self.coverage[index].is_none_or(|range|range.start_us>self.position_us || range.end_us-self.position_us<required))
    }
    fn evaluate(&mut self) {
        if self.state == State::Error || self.intent == Intent::Stopped {
            return;
        }
        if self.eos_us == Some(self.position_us) {
            self.state = State::Ended;
            self.intent = Intent::Paused;
            return;
        }
        if self.intent == Intent::Paused {
            self.state = State::Paused;
            return;
        }
        let ready = self.buffered_us();
        if self.state == State::Playing && self.device_ready && ready > 0 {
            return;
        }
        if self.state == State::Playing {
            self.resume_watermark_us = self.watermarks.recovery_us;
        }
        let tail_ready = self
            .eos_us
            .is_some_and(|end| end > self.position_us && ready >= end - self.position_us);
        if self.device_ready && ready > 0 && (ready >= self.resume_watermark_us || tail_ready) {
            self.state = State::Playing;
        } else if !matches!(self.state, State::Preparing | State::Seeking) {
            self.state = State::Buffering;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> Session {
        Session::new(
            true,
            true,
            Watermarks {
                startup_us: 20_000,
                seek_us: 10_000,
                recovery_us: 30_000,
            },
        )
        .unwrap()
    }
    fn both(s: &mut Session, epoch: u64, start_us: i64, end_us: i64) {
        for kind in [Stream::Audio, Stream::Video] {
            s.supply(epoch, kind, Coverage { start_us, end_us })
                .unwrap();
        }
    }
    #[test]
    fn slow_required_output_buffers_both_and_silence_does_not_advance() {
        let mut s = session();
        let e = s.open(true).unwrap();
        s.device_ready(true);
        both(&mut s, e, 0, 20_000);
        assert_eq!(s.state(), State::Playing);
        assert_eq!(s.present(e, 40_000).unwrap(), 20_000);
        assert_eq!(s.state(), State::Buffering);
        assert_eq!(s.present(e, 50_000).unwrap(), 0);
        assert_eq!(s.position_us(), 20_000);
        s.supply(
            e,
            Stream::Audio,
            Coverage {
                start_us: 20_000,
                end_us: 100_000,
            },
        )
        .unwrap();
        assert_eq!(s.state(), State::Buffering);
        s.supply(
            e,
            Stream::Video,
            Coverage {
                start_us: 20_000,
                end_us: 50_000,
            },
        )
        .unwrap();
        assert_eq!(s.state(), State::Playing);
    }
    #[test]
    fn pause_and_seek_win_over_late_completions_and_old_errors() {
        let mut s = session();
        let old = s.open(true).unwrap();
        s.device_ready(true);
        s.pause();
        both(&mut s, old, 0, 100_000);
        assert_eq!(s.state(), State::Paused);
        s.play();
        let current = s.seek(500_000).unwrap();
        assert!(
            !s.supply(
                old,
                Stream::Audio,
                Coverage {
                    start_us: 0,
                    end_us: 900_000
                }
            )
            .unwrap()
        );
        assert!(!s.fail(old));
        assert_eq!(s.state(), State::Seeking);
        both(&mut s, current, 500_000, 510_000);
        assert_eq!(s.state(), State::Playing);
    }
    #[test]
    fn eos_tail_smaller_than_watermark_drains_instead_of_waiting_forever() {
        let mut s = session();
        let e = s.open(true).unwrap();
        s.device_ready(true);
        both(&mut s, e, 0, 5_000);
        assert_eq!(s.state(), State::Preparing);
        s.finish(e, 5_000).unwrap();
        assert_eq!(s.state(), State::Playing);
        assert_eq!(s.present(e, 20_000).unwrap(), 5_000);
        assert_eq!(s.state(), State::Ended);
    }
}
