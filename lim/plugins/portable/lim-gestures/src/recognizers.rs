use std::f32::consts::PI;

use smallvec::SmallVec;

use crate::{
    ArenaEntry, ArenaOutcome, GestureArenaManager, GestureDisposition, GestureError,
    PointerEventKind, PointerId, PointerSample, RecognizerId, VelocityTracker,
    VelocityTrackerConfig,
};

/// Default touch slop (logical pixels) used when no platform override is provided.
pub const DEFAULT_TOUCH_SLOP: f32 = 18.0;
/// Default maximum time between first tap up and second tap down (300 ms).
pub const DEFAULT_DOUBLE_TAP_TIMEOUT_NS: u64 = 300_000_000;
/// Default maximum time between consecutive taps in [`TapAndDragRecognizer`] (380 ms).
pub const DEFAULT_CONSECUTIVE_TAP_TIMEOUT_NS: u64 = 380_000_000;
/// Default maximum spatial distance between first and second tap (logical pixels).
pub const DEFAULT_DOUBLE_TAP_SLOP: f32 = 100.0;
/// Default long-press hold duration (500 ms).
pub const DEFAULT_LONG_PRESS_DURATION_NS: u64 = 500_000_000;
/// Default angular rotation threshold (radians) to activate pure rotation in [`ScaleRecognizer`].
pub const DEFAULT_ROTATION_SLOP_RAD: f32 = 0.05;

#[inline]
fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[inline]
fn wrap_pi(mut angle: f32) -> f32 {
    while angle > PI {
        angle -= 2.0 * PI;
    }
    while angle <= -PI {
        angle += 2.0 * PI;
    }
    angle
}

// ---------------------------------------------------------------------------
// TapRecognizer
// ---------------------------------------------------------------------------

/// Configuration for [`TapRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TapConfig {
    /// Maximum pointer travel distance from Down before the tap is rejected.
    pub max_slop: f32,
}

impl Default for TapConfig {
    fn default() -> Self {
        Self {
            max_slop: DEFAULT_TOUCH_SLOP,
        }
    }
}

impl TapConfig {
    /// Validates tap configuration.
    pub fn validate(&self) -> Result<(), GestureError> {
        if !self.max_slop.is_finite() || self.max_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "max_slop must be finite and >= 0",
            ));
        }
        Ok(())
    }
}

/// Events emitted by [`TapRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TapEvent {
    /// Tap won the gesture arena after pointer Down.
    Down {
        /// Pointer that initiated the tap.
        pointer: PointerId,
        /// Initial down position.
        position: [f32; 2],
    },
    /// Pointer lifted within slop after winning the arena.
    Up {
        /// Pointer that lifted.
        pointer: PointerId,
        /// Lift position.
        position: [f32; 2],
    },
    /// Completed tap gesture.
    Tap {
        /// Pointer that completed the tap.
        pointer: PointerId,
        /// Final tap position.
        position: [f32; 2],
    },
    /// Tap was cancelled after winning or due to pointer cancel/slop violation.
    Cancel {
        /// Pointer that was cancelled.
        pointer: PointerId,
    },
}

#[derive(Debug, Clone, Copy)]
struct TapTracking {
    pointer: PointerId,
    entry: ArenaEntry,
    down_pos: [f32; 2],
    up_pos: Option<[f32; 2]>,
    won_arena: bool,
    emitted_down: bool,
}

/// Single-tap recognizer participating in [`GestureArenaManager`].
#[derive(Debug)]
pub struct TapRecognizer {
    id: RecognizerId,
    config: TapConfig,
    tracking: Option<TapTracking>,
}

impl TapRecognizer {
    /// Creates a new [`TapRecognizer`] with validated configuration.
    pub fn new(id: RecognizerId, config: TapConfig) -> Result<Self, GestureError> {
        config.validate()?;
        Ok(Self {
            id,
            config,
            tracking: None,
        })
    }

    /// Returns this recognizer's [`RecognizerId`].
    #[must_use]
    pub const fn id(&self) -> RecognizerId {
        self.id
    }

    /// Handles a [`PointerSample`], interacting with `arena` and returning any emitted [`TapEvent`]s.
    pub fn handle_pointer(
        &mut self,
        sample: PointerSample,
        arena: &mut GestureArenaManager,
    ) -> Result<SmallVec<[TapEvent; 4]>, GestureError> {
        sample.validate()?;
        let mut events = SmallVec::new();

        match sample.kind {
            PointerEventKind::Down => {
                if self.tracking.is_some() {
                    return Ok(events);
                }
                let entry = arena.add(sample.pointer, self.id)?;
                self.tracking = Some(TapTracking {
                    pointer: sample.pointer,
                    entry,
                    down_pos: sample.position,
                    up_pos: None,
                    won_arena: false,
                    emitted_down: false,
                });
            }
            PointerEventKind::Move => {
                let Some(state) = self.tracking else {
                    return Ok(events);
                };
                if state.pointer != sample.pointer || state.up_pos.is_some() {
                    return Ok(events);
                }
                if distance(state.down_pos, sample.position) > self.config.max_slop {
                    if !state.won_arena {
                        let _ = arena.resolve(state.entry, GestureDisposition::Rejected);
                    }
                    if state.emitted_down {
                        events.push(TapEvent::Cancel {
                            pointer: state.pointer,
                        });
                    }
                    self.tracking = None;
                }
            }
            PointerEventKind::Up => {
                let Some(mut state) = self.tracking else {
                    return Ok(events);
                };
                if state.pointer != sample.pointer || state.up_pos.is_some() {
                    return Ok(events);
                }
                if distance(state.down_pos, sample.position) > self.config.max_slop {
                    if !state.won_arena {
                        let _ = arena.resolve(state.entry, GestureDisposition::Rejected);
                    }
                    if state.emitted_down {
                        events.push(TapEvent::Cancel {
                            pointer: state.pointer,
                        });
                    }
                    self.tracking = None;
                    return Ok(events);
                }

                state.up_pos = Some(sample.position);
                if state.won_arena {
                    if !state.emitted_down {
                        events.push(TapEvent::Down {
                            pointer: state.pointer,
                            position: state.down_pos,
                        });
                    }
                    events.push(TapEvent::Up {
                        pointer: state.pointer,
                        position: sample.position,
                    });
                    events.push(TapEvent::Tap {
                        pointer: state.pointer,
                        position: sample.position,
                    });
                    self.tracking = None;
                } else {
                    self.tracking = Some(state);
                }
            }
            PointerEventKind::Cancel => {
                let Some(state) = self.tracking else {
                    return Ok(events);
                };
                if state.pointer != sample.pointer {
                    return Ok(events);
                }
                if !state.won_arena {
                    let _ = arena.resolve(state.entry, GestureDisposition::Rejected);
                }
                if state.emitted_down {
                    events.push(TapEvent::Cancel {
                        pointer: state.pointer,
                    });
                }
                self.tracking = None;
            }
        }

        Ok(events)
    }

    /// Processes an [`ArenaOutcome`] delivered from [`GestureArenaManager::drain_outcomes`].
    pub fn on_arena_outcome(&mut self, outcome: ArenaOutcome) -> SmallVec<[TapEvent; 4]> {
        let mut events = SmallVec::new();
        let Some(mut state) = self.tracking else {
            return events;
        };

        match outcome {
            ArenaOutcome::Won {
                pointer,
                recognizer,
            } if recognizer == self.id && pointer == state.pointer => {
                state.won_arena = true;
                if !state.emitted_down {
                    state.emitted_down = true;
                    events.push(TapEvent::Down {
                        pointer,
                        position: state.down_pos,
                    });
                }
                if let Some(up_pos) = state.up_pos {
                    events.push(TapEvent::Up {
                        pointer,
                        position: up_pos,
                    });
                    events.push(TapEvent::Tap {
                        pointer,
                        position: up_pos,
                    });
                    self.tracking = None;
                } else {
                    self.tracking = Some(state);
                }
            }
            ArenaOutcome::Lost {
                pointer,
                recognizer,
            } if recognizer == self.id && pointer == state.pointer => {
                if state.emitted_down {
                    events.push(TapEvent::Cancel { pointer });
                }
                self.tracking = None;
            }
            _ => {}
        }

        events
    }

    /// Resets internal recognizer state.
    pub fn reset(&mut self) {
        self.tracking = None;
    }
}

// ---------------------------------------------------------------------------
// DoubleTapRecognizer
// ---------------------------------------------------------------------------

/// Configuration for [`DoubleTapRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoubleTapConfig {
    /// Maximum elapsed time (in nanoseconds) between first tap Up and second tap Down.
    pub double_tap_timeout_ns: u64,
    /// Maximum pointer movement during an individual tap before rejection.
    pub max_slop: f32,
    /// Maximum spatial distance between the first tap and second tap down positions.
    pub max_double_tap_slop: f32,
}

impl Default for DoubleTapConfig {
    fn default() -> Self {
        Self {
            double_tap_timeout_ns: DEFAULT_DOUBLE_TAP_TIMEOUT_NS,
            max_slop: DEFAULT_TOUCH_SLOP,
            max_double_tap_slop: DEFAULT_DOUBLE_TAP_SLOP,
        }
    }
}

impl DoubleTapConfig {
    /// Validates double-tap configuration.
    pub fn validate(&self) -> Result<(), GestureError> {
        if self.double_tap_timeout_ns == 0 {
            return Err(GestureError::InvalidConfig(
                "double_tap_timeout_ns must be > 0",
            ));
        }
        if !self.max_slop.is_finite() || self.max_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "max_slop must be finite and >= 0",
            ));
        }
        if !self.max_double_tap_slop.is_finite() || self.max_double_tap_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "max_double_tap_slop must be finite and >= 0",
            ));
        }
        Ok(())
    }
}

/// Events emitted by [`DoubleTapRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DoubleTapEvent {
    /// Completed double-tap gesture.
    DoubleTap {
        /// Position of the second tap.
        position: [f32; 2],
    },
    /// Second tap was cancelled after starting.
    Cancel,
}

#[derive(Debug, Clone, Copy)]
enum DoubleTapState {
    Idle,
    FirstDown {
        pointer: PointerId,
        entry: ArenaEntry,
        down_pos: [f32; 2],
        arena_resolved: bool,
    },
    WaitingSecondTap {
        first_pointer: PointerId,
        first_entry: ArenaEntry,
        first_pos: [f32; 2],
        deadline_ns: u64,
        first_arena_resolved: bool,
    },
    SecondDown {
        pointer: PointerId,
        entry: ArenaEntry,
        down_pos: [f32; 2],
        arena_resolved: bool,
    },
}

/// Double-tap recognizer using [`GestureArenaManager::hold`] / [`GestureArenaManager::release`]
/// for delayed disambiguation against single-tap recognizers.
///
/// Driven purely by [`Self::handle_pointer`], [`Self::tick`], and [`Self::on_arena_outcome`]
/// (zero threads or OS timers).
#[derive(Debug)]
pub struct DoubleTapRecognizer {
    id: RecognizerId,
    config: DoubleTapConfig,
    state: DoubleTapState,
}

impl DoubleTapRecognizer {
    /// Creates a new [`DoubleTapRecognizer`] with validated configuration.
    pub fn new(id: RecognizerId, config: DoubleTapConfig) -> Result<Self, GestureError> {
        config.validate()?;
        Ok(Self {
            id,
            config,
            state: DoubleTapState::Idle,
        })
    }

    /// Returns this recognizer's [`RecognizerId`].
    #[must_use]
    pub const fn id(&self) -> RecognizerId {
        self.id
    }

    /// Returns `true` if the first tap completed and the recognizer is waiting for a second tap.
    #[must_use]
    pub const fn is_waiting_second_tap(&self) -> bool {
        matches!(self.state, DoubleTapState::WaitingSecondTap { .. })
    }

    /// Returns the next deadline timestamp (in nanoseconds) if waiting for a second tap.
    #[must_use]
    pub const fn next_deadline_ns(&self) -> Option<u64> {
        match self.state {
            DoubleTapState::WaitingSecondTap { deadline_ns, .. } => Some(deadline_ns),
            _ => None,
        }
    }

    /// Advances the internal timeout clock to `now_ns`.
    ///
    /// If waiting for a second tap and `now_ns >= deadline_ns`, rejects the first tap's arena
    /// entry and releases the held arena so competing recognizers (such as [`TapRecognizer`])
    /// can win immediately.
    pub fn tick(&mut self, now_ns: u64, arena: &mut GestureArenaManager) {
        if let DoubleTapState::WaitingSecondTap {
            first_pointer,
            first_entry,
            deadline_ns,
            first_arena_resolved,
            ..
        } = self.state
            && now_ns >= deadline_ns
        {
            if !first_arena_resolved {
                let _ = arena.resolve(first_entry, GestureDisposition::Rejected);
            }
            arena.release(first_pointer);
            self.state = DoubleTapState::Idle;
        }
    }

    /// Handles a [`PointerSample`], returning any emitted [`DoubleTapEvent`]s.
    pub fn handle_pointer(
        &mut self,
        sample: PointerSample,
        arena: &mut GestureArenaManager,
    ) -> Result<SmallVec<[DoubleTapEvent; 2]>, GestureError> {
        sample.validate()?;
        let mut events = SmallVec::new();

        match self.state {
            DoubleTapState::Idle => {
                if sample.kind == PointerEventKind::Down {
                    let entry = arena.add(sample.pointer, self.id)?;
                    self.state = DoubleTapState::FirstDown {
                        pointer: sample.pointer,
                        entry,
                        down_pos: sample.position,
                        arena_resolved: false,
                    };
                }
            }
            DoubleTapState::FirstDown {
                pointer,
                entry,
                down_pos,
                arena_resolved,
            } => {
                if sample.pointer != pointer {
                    return Ok(events);
                }
                match sample.kind {
                    PointerEventKind::Move => {
                        if distance(down_pos, sample.position) > self.config.max_slop {
                            if !arena_resolved {
                                let _ = arena.resolve(entry, GestureDisposition::Rejected);
                            }
                            self.state = DoubleTapState::Idle;
                        }
                    }
                    PointerEventKind::Up => {
                        if distance(down_pos, sample.position) > self.config.max_slop {
                            if !arena_resolved {
                                let _ = arena.resolve(entry, GestureDisposition::Rejected);
                            }
                            self.state = DoubleTapState::Idle;
                        } else {
                            if !arena_resolved {
                                arena.hold(pointer);
                            }
                            self.state = DoubleTapState::WaitingSecondTap {
                                first_pointer: pointer,
                                first_entry: entry,
                                first_pos: down_pos,
                                deadline_ns: sample
                                    .timestamp_ns
                                    .saturating_add(self.config.double_tap_timeout_ns),
                                first_arena_resolved: arena_resolved,
                            };
                        }
                    }
                    PointerEventKind::Cancel => {
                        if !arena_resolved {
                            let _ = arena.resolve(entry, GestureDisposition::Rejected);
                        }
                        self.state = DoubleTapState::Idle;
                    }
                    PointerEventKind::Down => {}
                }
            }
            DoubleTapState::WaitingSecondTap {
                first_pointer,
                first_entry,
                first_pos,
                deadline_ns,
                first_arena_resolved,
            } => {
                if sample.kind == PointerEventKind::Down {
                    let timed_out = sample.timestamp_ns >= deadline_ns;
                    let too_far =
                        distance(first_pos, sample.position) > self.config.max_double_tap_slop;

                    if timed_out || too_far {
                        if !first_arena_resolved {
                            let _ = arena.resolve(first_entry, GestureDisposition::Rejected);
                        }
                        arena.release(first_pointer);
                        let entry = arena.add(sample.pointer, self.id)?;
                        self.state = DoubleTapState::FirstDown {
                            pointer: sample.pointer,
                            entry,
                            down_pos: sample.position,
                            arena_resolved: false,
                        };
                    } else {
                        // Claim victory on the first tap's held arena so TapRecognizer loses,
                        // and eagerly accept the second tap's arena as well.
                        if !first_arena_resolved {
                            let _ = arena.resolve(first_entry, GestureDisposition::Accepted);
                        }
                        arena.release(first_pointer);

                        let entry = arena.add(sample.pointer, self.id)?;
                        let _ = arena.resolve(entry, GestureDisposition::Accepted);
                        self.state = DoubleTapState::SecondDown {
                            pointer: sample.pointer,
                            entry,
                            down_pos: sample.position,
                            arena_resolved: false,
                        };
                    }
                }
            }
            DoubleTapState::SecondDown {
                pointer,
                entry,
                down_pos,
                arena_resolved,
            } => {
                if sample.pointer != pointer {
                    return Ok(events);
                }
                match sample.kind {
                    PointerEventKind::Move => {
                        if distance(down_pos, sample.position) > self.config.max_slop {
                            if !arena_resolved {
                                let _ = arena.resolve(entry, GestureDisposition::Rejected);
                            }
                            events.push(DoubleTapEvent::Cancel);
                            self.state = DoubleTapState::Idle;
                        }
                    }
                    PointerEventKind::Up => {
                        if distance(down_pos, sample.position) <= self.config.max_slop {
                            if !arena_resolved {
                                let _ = arena.resolve(entry, GestureDisposition::Accepted);
                            }
                            events.push(DoubleTapEvent::DoubleTap {
                                position: sample.position,
                            });
                        } else {
                            if !arena_resolved {
                                let _ = arena.resolve(entry, GestureDisposition::Rejected);
                            }
                            events.push(DoubleTapEvent::Cancel);
                        }
                        self.state = DoubleTapState::Idle;
                    }
                    PointerEventKind::Cancel => {
                        if !arena_resolved {
                            let _ = arena.resolve(entry, GestureDisposition::Rejected);
                        }
                        events.push(DoubleTapEvent::Cancel);
                        self.state = DoubleTapState::Idle;
                    }
                    PointerEventKind::Down => {}
                }
            }
        }

        Ok(events)
    }

    /// Processes an [`ArenaOutcome`] delivered from [`GestureArenaManager::drain_outcomes`].
    pub fn on_arena_outcome(&mut self, outcome: ArenaOutcome) -> SmallVec<[DoubleTapEvent; 2]> {
        let mut events = SmallVec::new();
        match (self.state, outcome) {
            (
                DoubleTapState::FirstDown {
                    pointer,
                    entry,
                    down_pos,
                    ..
                },
                ArenaOutcome::Won {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                self.state = DoubleTapState::FirstDown {
                    pointer,
                    entry,
                    down_pos,
                    arena_resolved: true,
                };
            }
            (
                DoubleTapState::FirstDown { pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                self.state = DoubleTapState::Idle;
            }
            (
                DoubleTapState::WaitingSecondTap {
                    first_pointer,
                    first_entry,
                    first_pos,
                    deadline_ns,
                    ..
                },
                ArenaOutcome::Won {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == first_pointer => {
                self.state = DoubleTapState::WaitingSecondTap {
                    first_pointer,
                    first_entry,
                    first_pos,
                    deadline_ns,
                    first_arena_resolved: true,
                };
            }
            (
                DoubleTapState::WaitingSecondTap { first_pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == first_pointer => {
                self.state = DoubleTapState::Idle;
            }
            (
                DoubleTapState::SecondDown {
                    pointer,
                    entry,
                    down_pos,
                    ..
                },
                ArenaOutcome::Won {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                self.state = DoubleTapState::SecondDown {
                    pointer,
                    entry,
                    down_pos,
                    arena_resolved: true,
                };
            }
            (
                DoubleTapState::SecondDown { pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                events.push(DoubleTapEvent::Cancel);
                self.state = DoubleTapState::Idle;
            }
            _ => {}
        }
        events
    }

    /// Resets internal recognizer state.
    pub fn reset(&mut self) {
        self.state = DoubleTapState::Idle;
    }
}

// ---------------------------------------------------------------------------
// LongPressRecognizer
// ---------------------------------------------------------------------------

/// Configuration for [`LongPressRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LongPressConfig {
    /// Required hold duration (in nanoseconds) before long-press activates.
    pub hold_duration_ns: u64,
    /// Maximum pointer drift allowed before the hold deadline is reached.
    pub max_slop: f32,
}

impl Default for LongPressConfig {
    fn default() -> Self {
        Self {
            hold_duration_ns: DEFAULT_LONG_PRESS_DURATION_NS,
            max_slop: DEFAULT_TOUCH_SLOP,
        }
    }
}

impl LongPressConfig {
    /// Validates long-press configuration.
    pub fn validate(&self) -> Result<(), GestureError> {
        if self.hold_duration_ns == 0 {
            return Err(GestureError::InvalidConfig("hold_duration_ns must be > 0"));
        }
        if !self.max_slop.is_finite() || self.max_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "max_slop must be finite and >= 0",
            ));
        }
        Ok(())
    }
}

/// Events emitted by [`LongPressRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LongPressEvent {
    /// Long-press threshold was reached and the recognizer won the arena.
    Start {
        /// Active pointer.
        pointer: PointerId,
        /// Current position when long-press started.
        position: [f32; 2],
    },
    /// Pointer moved while long-press is active.
    MoveUpdate {
        /// Active pointer.
        pointer: PointerId,
        /// Current position.
        position: [f32; 2],
        /// Offset from the initial down position.
        offset_from_origin: [f32; 2],
    },
    /// Pointer lifted after long-press activated.
    End {
        /// Active pointer.
        pointer: PointerId,
        /// Lift position.
        position: [f32; 2],
    },
    /// Active long-press was cancelled.
    Cancel {
        /// Active pointer.
        pointer: PointerId,
    },
}

#[derive(Debug, Clone, Copy)]
enum LongPressState {
    Idle,
    Pending {
        pointer: PointerId,
        entry: ArenaEntry,
        down_pos: [f32; 2],
        last_pos: [f32; 2],
        deadline_ns: u64,
        won_arena: bool,
        deadline_reached: bool,
    },
    Active {
        pointer: PointerId,
        down_pos: [f32; 2],
    },
}

/// Long-press recognizer driven explicitly by [`Self::tick`] (zero threads or OS timers).
#[derive(Debug)]
pub struct LongPressRecognizer {
    id: RecognizerId,
    config: LongPressConfig,
    state: LongPressState,
}

impl LongPressRecognizer {
    /// Creates a new [`LongPressRecognizer`] with validated configuration.
    pub fn new(id: RecognizerId, config: LongPressConfig) -> Result<Self, GestureError> {
        config.validate()?;
        Ok(Self {
            id,
            config,
            state: LongPressState::Idle,
        })
    }

    /// Returns this recognizer's [`RecognizerId`].
    #[must_use]
    pub const fn id(&self) -> RecognizerId {
        self.id
    }

    /// Returns `true` while a pointer is held and awaiting the long-press deadline.
    #[must_use]
    pub const fn is_pending(&self) -> bool {
        matches!(self.state, LongPressState::Pending { .. })
    }

    /// Returns `true` while a long-press gesture has activated and is tracking movement until lift.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self.state, LongPressState::Active { .. })
    }

    /// Returns the hold deadline timestamp (in nanoseconds) while pending.
    #[must_use]
    pub const fn next_deadline_ns(&self) -> Option<u64> {
        match self.state {
            LongPressState::Pending {
                deadline_ns,
                deadline_reached: false,
                ..
            } => Some(deadline_ns),
            _ => None,
        }
    }

    /// Advances the clock to `now_ns`.
    ///
    /// When `now_ns >= deadline_ns`, claims victory in `arena`. If the recognizer already won
    /// the arena (e.g. sole competitor), immediately transitions to active and emits
    /// [`LongPressEvent::Start`].
    pub fn tick(
        &mut self,
        now_ns: u64,
        arena: &mut GestureArenaManager,
    ) -> SmallVec<[LongPressEvent; 2]> {
        let mut events = SmallVec::new();
        if let LongPressState::Pending {
            pointer,
            entry,
            down_pos,
            last_pos,
            deadline_ns,
            won_arena,
            deadline_reached,
        } = self.state
            && !deadline_reached
            && now_ns >= deadline_ns
        {
            if won_arena {
                self.state = LongPressState::Active { pointer, down_pos };
                events.push(LongPressEvent::Start {
                    pointer,
                    position: last_pos,
                });
            } else {
                let _ = arena.resolve(entry, GestureDisposition::Accepted);
                self.state = LongPressState::Pending {
                    pointer,
                    entry,
                    down_pos,
                    last_pos,
                    deadline_ns,
                    won_arena,
                    deadline_reached: true,
                };
            }
        }
        events
    }

    /// Handles a [`PointerSample`], returning any emitted [`LongPressEvent`]s.
    pub fn handle_pointer(
        &mut self,
        sample: PointerSample,
        arena: &mut GestureArenaManager,
    ) -> Result<SmallVec<[LongPressEvent; 2]>, GestureError> {
        sample.validate()?;
        let mut events = SmallVec::new();

        match self.state {
            LongPressState::Idle => {
                if sample.kind == PointerEventKind::Down {
                    let entry = arena.add(sample.pointer, self.id)?;
                    self.state = LongPressState::Pending {
                        pointer: sample.pointer,
                        entry,
                        down_pos: sample.position,
                        last_pos: sample.position,
                        deadline_ns: sample
                            .timestamp_ns
                            .saturating_add(self.config.hold_duration_ns),
                        won_arena: false,
                        deadline_reached: false,
                    };
                }
            }
            LongPressState::Pending {
                pointer,
                entry,
                down_pos,
                deadline_ns,
                won_arena,
                deadline_reached,
                ..
            } => {
                if sample.pointer != pointer {
                    return Ok(events);
                }
                match sample.kind {
                    PointerEventKind::Move => {
                        if distance(down_pos, sample.position) > self.config.max_slop {
                            if !won_arena {
                                let _ = arena.resolve(entry, GestureDisposition::Rejected);
                            }
                            self.state = LongPressState::Idle;
                        } else {
                            self.state = LongPressState::Pending {
                                pointer,
                                entry,
                                down_pos,
                                last_pos: sample.position,
                                deadline_ns,
                                won_arena,
                                deadline_reached,
                            };
                        }
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel => {
                        if !won_arena {
                            let _ = arena.resolve(entry, GestureDisposition::Rejected);
                        }
                        self.state = LongPressState::Idle;
                    }
                    PointerEventKind::Down => {}
                }
            }
            LongPressState::Active { pointer, down_pos } => {
                if sample.pointer != pointer {
                    return Ok(events);
                }
                match sample.kind {
                    PointerEventKind::Move => {
                        events.push(LongPressEvent::MoveUpdate {
                            pointer,
                            position: sample.position,
                            offset_from_origin: [
                                sample.position[0] - down_pos[0],
                                sample.position[1] - down_pos[1],
                            ],
                        });
                    }
                    PointerEventKind::Up => {
                        events.push(LongPressEvent::End {
                            pointer,
                            position: sample.position,
                        });
                        self.state = LongPressState::Idle;
                    }
                    PointerEventKind::Cancel => {
                        events.push(LongPressEvent::Cancel { pointer });
                        self.state = LongPressState::Idle;
                    }
                    PointerEventKind::Down => {}
                }
            }
        }

        Ok(events)
    }

    /// Processes an [`ArenaOutcome`] delivered from [`GestureArenaManager::drain_outcomes`].
    pub fn on_arena_outcome(&mut self, outcome: ArenaOutcome) -> SmallVec<[LongPressEvent; 2]> {
        let mut events = SmallVec::new();
        match (self.state, outcome) {
            (
                LongPressState::Pending {
                    pointer,
                    entry,
                    down_pos,
                    last_pos,
                    deadline_ns,
                    deadline_reached,
                    ..
                },
                ArenaOutcome::Won {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                if deadline_reached {
                    self.state = LongPressState::Active { pointer, down_pos };
                    events.push(LongPressEvent::Start {
                        pointer,
                        position: last_pos,
                    });
                } else {
                    self.state = LongPressState::Pending {
                        pointer,
                        entry,
                        down_pos,
                        last_pos,
                        deadline_ns,
                        won_arena: true,
                        deadline_reached: false,
                    };
                }
            }
            (
                LongPressState::Pending { pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                self.state = LongPressState::Idle;
            }
            (
                LongPressState::Active { pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                events.push(LongPressEvent::Cancel { pointer });
                self.state = LongPressState::Idle;
            }
            _ => {}
        }
        events
    }

    /// Resets internal recognizer state.
    pub fn reset(&mut self) {
        self.state = LongPressState::Idle;
    }
}

// ---------------------------------------------------------------------------
// DragRecognizer
// ---------------------------------------------------------------------------

/// Constrained axis for [`DragRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragAxis {
    /// Recognizes horizontal drag (`|dx| >= touch_slop`).
    Horizontal,
    /// Recognizes vertical drag (`|dy| >= touch_slop`).
    Vertical,
    /// Recognizes free 2D pan (`hypot(dx, dy) >= touch_slop`).
    Any,
}

impl DragAxis {
    #[inline]
    fn metric(self, delta: [f32; 2]) -> f32 {
        match self {
            Self::Horizontal => delta[0].abs(),
            Self::Vertical => delta[1].abs(),
            Self::Any => delta[0].hypot(delta[1]),
        }
    }

    #[inline]
    fn mask(self, v: [f32; 2]) -> [f32; 2] {
        match self {
            Self::Horizontal => [v[0], 0.0],
            Self::Vertical => [0.0, v[1]],
            Self::Any => v,
        }
    }
}

/// Configuration for [`DragRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragConfig {
    /// Axis constraint for slop detection, delta masking, and velocity masking.
    pub axis: DragAxis,
    /// Minimum movement along `axis` required to claim the arena and start dragging.
    pub touch_slop: f32,
    /// Configuration for the integrated [`VelocityTracker`].
    pub velocity_config: VelocityTrackerConfig,
}

impl Default for DragConfig {
    fn default() -> Self {
        Self {
            axis: DragAxis::Any,
            touch_slop: DEFAULT_TOUCH_SLOP,
            velocity_config: VelocityTrackerConfig::default(),
        }
    }
}

impl DragConfig {
    /// Convenience constructor for a horizontal drag configuration.
    #[must_use]
    pub fn horizontal(touch_slop: f32) -> Self {
        Self {
            axis: DragAxis::Horizontal,
            touch_slop,
            velocity_config: VelocityTrackerConfig::default(),
        }
    }

    /// Convenience constructor for a vertical drag configuration.
    #[must_use]
    pub fn vertical(touch_slop: f32) -> Self {
        Self {
            axis: DragAxis::Vertical,
            touch_slop,
            velocity_config: VelocityTrackerConfig::default(),
        }
    }

    /// Convenience constructor for a 2D pan configuration.
    #[must_use]
    pub fn pan(touch_slop: f32) -> Self {
        Self {
            axis: DragAxis::Any,
            touch_slop,
            velocity_config: VelocityTrackerConfig::default(),
        }
    }

    /// Validates drag configuration.
    pub fn validate(&self) -> Result<(), GestureError> {
        if !self.touch_slop.is_finite() || self.touch_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "touch_slop must be finite and >= 0",
            ));
        }
        self.velocity_config.validate()
    }
}

/// Events emitted by [`DragRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragEvent {
    /// Drag crossed `touch_slop` and won the arena.
    Start {
        /// Active pointer.
        pointer: PointerId,
        /// Starting position of the drag.
        position: [f32; 2],
    },
    /// Incremental drag movement update.
    Update {
        /// Active pointer.
        pointer: PointerId,
        /// Current pointer position.
        position: [f32; 2],
        /// Incremental axis-masked delta `[dx, dy]`.
        delta: [f32; 2],
    },
    /// Drag finished cleanly on pointer Up with estimated release velocity.
    End {
        /// Active pointer.
        pointer: PointerId,
        /// Final pointer position.
        position: [f32; 2],
        /// Axis-masked release velocity `[vx, vy]` in units per second (dp/s).
        velocity: [f32; 2],
    },
    /// Active drag was cancelled.
    Cancel {
        /// Active pointer.
        pointer: PointerId,
    },
}

#[derive(Debug)]
enum DragState {
    Idle,
    Possible {
        pointer: PointerId,
        entry: ArenaEntry,
        start_pos: [f32; 2],
        last_pos: [f32; 2],
        won_arena: bool,
        slop_crossed: bool,
    },
    Active {
        pointer: PointerId,
        last_pos: [f32; 2],
    },
}

/// Horizontal, vertical, or 2D pan drag recognizer with integrated [`VelocityTracker`].
#[derive(Debug)]
pub struct DragRecognizer {
    id: RecognizerId,
    config: DragConfig,
    state: DragState,
    velocity_tracker: VelocityTracker,
}

impl DragRecognizer {
    /// Creates a new [`DragRecognizer`] with validated configuration.
    pub fn new(id: RecognizerId, config: DragConfig) -> Result<Self, GestureError> {
        config.validate()?;
        let velocity_tracker = VelocityTracker::with_config(config.velocity_config)?;
        Ok(Self {
            id,
            config,
            state: DragState::Idle,
            velocity_tracker,
        })
    }

    /// Returns this recognizer's [`RecognizerId`].
    #[must_use]
    pub const fn id(&self) -> RecognizerId {
        self.id
    }

    /// Returns the configured [`DragAxis`].
    #[must_use]
    pub const fn axis(&self) -> DragAxis {
        self.config.axis
    }

    /// Handles a [`PointerSample`], returning any emitted [`DragEvent`]s.
    pub fn handle_pointer(
        &mut self,
        sample: PointerSample,
        arena: &mut GestureArenaManager,
    ) -> Result<SmallVec<[DragEvent; 4]>, GestureError> {
        sample.validate()?;
        let mut events = SmallVec::new();

        match self.state {
            DragState::Idle => {
                if sample.kind == PointerEventKind::Down {
                    let entry = arena.add(sample.pointer, self.id)?;
                    self.velocity_tracker.reset();
                    self.velocity_tracker
                        .add_position(sample.timestamp_ns, sample.position)?;
                    self.state = DragState::Possible {
                        pointer: sample.pointer,
                        entry,
                        start_pos: sample.position,
                        last_pos: sample.position,
                        won_arena: false,
                        slop_crossed: false,
                    };
                }
            }
            DragState::Possible {
                pointer,
                entry,
                start_pos,
                won_arena,
                slop_crossed,
                ..
            } => {
                if sample.pointer != pointer {
                    return Ok(events);
                }
                match sample.kind {
                    PointerEventKind::Move => {
                        self.velocity_tracker
                            .add_position(sample.timestamp_ns, sample.position)?;
                        let total_delta = [
                            sample.position[0] - start_pos[0],
                            sample.position[1] - start_pos[1],
                        ];
                        let crossed =
                            slop_crossed || self.config.axis.metric(total_delta) >= self.config.touch_slop;
                        if crossed {
                            if won_arena {
                                self.state = DragState::Active {
                                    pointer,
                                    last_pos: sample.position,
                                };
                                events.push(DragEvent::Start {
                                    pointer,
                                    position: start_pos,
                                });
                                events.push(DragEvent::Update {
                                    pointer,
                                    position: sample.position,
                                    delta: self.config.axis.mask(total_delta),
                                });
                            } else {
                                if !slop_crossed {
                                    let _ = arena.resolve(entry, GestureDisposition::Accepted);
                                }
                                self.state = DragState::Possible {
                                    pointer,
                                    entry,
                                    start_pos,
                                    last_pos: sample.position,
                                    won_arena: false,
                                    slop_crossed: true,
                                };
                            }
                        } else {
                            self.state = DragState::Possible {
                                pointer,
                                entry,
                                start_pos,
                                last_pos: sample.position,
                                won_arena,
                                slop_crossed: false,
                            };
                        }
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel => {
                        if !won_arena {
                            let _ = arena.resolve(entry, GestureDisposition::Rejected);
                        }
                        self.velocity_tracker.reset();
                        self.state = DragState::Idle;
                    }
                    PointerEventKind::Down => {}
                }
            }
            DragState::Active { pointer, last_pos } => {
                if sample.pointer != pointer {
                    return Ok(events);
                }
                match sample.kind {
                    PointerEventKind::Move => {
                        self.velocity_tracker
                            .add_position(sample.timestamp_ns, sample.position)?;
                        let delta = self.config.axis.mask([
                            sample.position[0] - last_pos[0],
                            sample.position[1] - last_pos[1],
                        ]);
                        self.state = DragState::Active {
                            pointer,
                            last_pos: sample.position,
                        };
                        events.push(DragEvent::Update {
                            pointer,
                            position: sample.position,
                            delta,
                        });
                    }
                    PointerEventKind::Up => {
                        self.velocity_tracker
                            .add_position(sample.timestamp_ns, sample.position)?;
                        let velocity = self.config.axis.mask(self.velocity_tracker.velocity());
                        self.velocity_tracker.reset();
                        self.state = DragState::Idle;
                        events.push(DragEvent::End {
                            pointer,
                            position: sample.position,
                            velocity,
                        });
                    }
                    PointerEventKind::Cancel => {
                        self.velocity_tracker.reset();
                        self.state = DragState::Idle;
                        events.push(DragEvent::Cancel { pointer });
                    }
                    PointerEventKind::Down => {}
                }
            }
        }

        Ok(events)
    }

    /// Processes an [`ArenaOutcome`] delivered from [`GestureArenaManager::drain_outcomes`].
    pub fn on_arena_outcome(&mut self, outcome: ArenaOutcome) -> SmallVec<[DragEvent; 4]> {
        let mut events = SmallVec::new();
        match (&self.state, outcome) {
            (
                &DragState::Possible {
                    pointer,
                    entry,
                    start_pos,
                    last_pos,
                    slop_crossed,
                    ..
                },
                ArenaOutcome::Won {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                if slop_crossed {
                    self.state = DragState::Active { pointer, last_pos };
                    events.push(DragEvent::Start {
                        pointer,
                        position: start_pos,
                    });
                    events.push(DragEvent::Update {
                        pointer,
                        position: last_pos,
                        delta: self
                            .config
                            .axis
                            .mask([last_pos[0] - start_pos[0], last_pos[1] - start_pos[1]]),
                    });
                } else {
                    self.state = DragState::Possible {
                        pointer,
                        entry,
                        start_pos,
                        last_pos,
                        won_arena: true,
                        slop_crossed: false,
                    };
                }
            }
            (
                &DragState::Possible { pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                self.velocity_tracker.reset();
                self.state = DragState::Idle;
            }
            (
                &DragState::Active { pointer, .. },
                ArenaOutcome::Lost {
                    pointer: p,
                    recognizer,
                },
            ) if recognizer == self.id && p == pointer => {
                self.velocity_tracker.reset();
                self.state = DragState::Idle;
                events.push(DragEvent::Cancel { pointer });
            }
            _ => {}
        }
        events
    }

    /// Resets internal recognizer state.
    pub fn reset(&mut self) {
        self.velocity_tracker.reset();
        self.state = DragState::Idle;
    }
}

// ---------------------------------------------------------------------------
// ScaleRecognizer
// ---------------------------------------------------------------------------

/// Configuration for [`ScaleRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleConfig {
    /// Minimum focal or span movement (logical units) required to claim the arena.
    pub touch_slop: f32,
    /// Minimum rotation delta (radians) required to claim the arena for in-place rotation.
    pub rotation_slop: f32,
    /// Minimum number of simultaneous pointers required to activate scaling (typically `2`,
    /// or `1` for unified pan+pinch+rotate).
    pub min_pointers: usize,
}

impl Default for ScaleConfig {
    fn default() -> Self {
        Self {
            touch_slop: DEFAULT_TOUCH_SLOP,
            rotation_slop: DEFAULT_ROTATION_SLOP_RAD,
            min_pointers: 2,
        }
    }
}

impl ScaleConfig {
    /// Validates scale configuration.
    pub fn validate(&self) -> Result<(), GestureError> {
        if !self.touch_slop.is_finite() || self.touch_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "touch_slop must be finite and >= 0",
            ));
        }
        if !self.rotation_slop.is_finite() || self.rotation_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "rotation_slop must be finite and >= 0",
            ));
        }
        if self.min_pointers == 0 {
            return Err(GestureError::InvalidConfig("min_pointers must be >= 1"));
        }
        Ok(())
    }
}

/// Events emitted by [`ScaleRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaleEvent {
    /// Scale gesture activated.
    Start {
        /// Initial centroid of active pointers.
        focal_point: [f32; 2],
        /// Number of active pointers.
        pointer_count: usize,
    },
    /// Ongoing scale, rotation, and focal translation update.
    Update {
        /// Current centroid of active pointers.
        focal_point: [f32; 2],
        /// Incremental focal point translation since the previous update.
        focal_delta: [f32; 2],
        /// Cumulative scale factor relative to the baseline span (`1.0` initially).
        scale: f32,
        /// Cumulative unwrapped rotation angle in radians (`0.0` initially).
        rotation: f32,
        /// Number of active pointers.
        pointer_count: usize,
    },
    /// Scale gesture ended cleanly when pointers dropped below `min_pointers`.
    End {
        /// Last focal point before ending.
        focal_point: [f32; 2],
        /// Remaining pointer count.
        pointer_count: usize,
    },
    /// Active scale gesture was cancelled.
    Cancel,
}

#[derive(Debug, Clone, Copy)]
struct TrackedPointer {
    id: PointerId,
    position: [f32; 2],
    entry: ArenaEntry,
    won_arena: bool,
}

/// Multi-touch pinch, rotation, and focal-point pan recognizer.
#[derive(Debug)]
pub struct ScaleRecognizer {
    id: RecognizerId,
    config: ScaleConfig,
    pointers: SmallVec<[TrackedPointer; 4]>,
    active: bool,
    threshold_crossed: bool,
    initial_focal: [f32; 2],
    prev_focal: [f32; 2],
    initial_span: f32,
    prev_angle: Option<f32>,
    cumulative_rotation: f32,
}

impl ScaleRecognizer {
    /// Creates a new [`ScaleRecognizer`] with validated configuration.
    pub fn new(id: RecognizerId, config: ScaleConfig) -> Result<Self, GestureError> {
        config.validate()?;
        Ok(Self {
            id,
            config,
            pointers: SmallVec::new(),
            active: false,
            threshold_crossed: false,
            initial_focal: [0.0, 0.0],
            prev_focal: [0.0, 0.0],
            initial_span: 0.0,
            prev_angle: None,
            cumulative_rotation: 0.0,
        })
    }

    /// Returns this recognizer's [`RecognizerId`].
    #[must_use]
    pub const fn id(&self) -> RecognizerId {
        self.id
    }

    /// Handles a [`PointerSample`], returning any emitted [`ScaleEvent`]s.
    pub fn handle_pointer(
        &mut self,
        sample: PointerSample,
        arena: &mut GestureArenaManager,
    ) -> Result<SmallVec<[ScaleEvent; 4]>, GestureError> {
        sample.validate()?;
        let mut events = SmallVec::new();

        match sample.kind {
            PointerEventKind::Down => {
                if self.pointers.iter().any(|p| p.id == sample.pointer) {
                    return Ok(events);
                }
                let entry = arena.add(sample.pointer, self.id)?;
                self.pointers.push(TrackedPointer {
                    id: sample.pointer,
                    position: sample.position,
                    entry,
                    won_arena: false,
                });
                self.reconfigure_baseline();
                if self.active {
                    // Already active and a new finger joined: claim its arena entry immediately.
                    let _ = arena.resolve(entry, GestureDisposition::Accepted);
                }
            }
            PointerEventKind::Move => {
                let Some(slot) = self.pointers.iter_mut().find(|p| p.id == sample.pointer) else {
                    return Ok(events);
                };
                slot.position = sample.position;

                if self.pointers.len() < self.config.min_pointers {
                    return Ok(events);
                }

                let focal = self.compute_focal();
                let span = self.compute_span(focal);
                let angle = self.compute_angle();

                if let (Some(prev), Some(curr)) = (self.prev_angle, angle) {
                    self.cumulative_rotation += wrap_pi(curr - prev);
                }
                self.prev_angle = angle;

                let scale = if self.initial_span > 1e-5 {
                    span / self.initial_span
                } else {
                    1.0
                };

                if !self.active {
                    let focal_shift = distance(focal, self.initial_focal);
                    let span_shift = (span - self.initial_span).abs();
                    let rot_shift = self.cumulative_rotation.abs();

                    let crossed = focal_shift >= self.config.touch_slop
                        || span_shift >= self.config.touch_slop
                        || (self.pointers.len() >= 2 && rot_shift >= self.config.rotation_slop);

                    if crossed {
                        self.threshold_crossed = true;
                        let all_won = self.pointers.iter().all(|p| p.won_arena);
                        if all_won {
                            self.active = true;
                            let focal_delta = [
                                focal[0] - self.initial_focal[0],
                                focal[1] - self.initial_focal[1],
                            ];
                            self.prev_focal = focal;
                            events.push(ScaleEvent::Start {
                                focal_point: self.initial_focal,
                                pointer_count: self.pointers.len(),
                            });
                            events.push(ScaleEvent::Update {
                                focal_point: focal,
                                focal_delta,
                                scale,
                                rotation: self.cumulative_rotation,
                                pointer_count: self.pointers.len(),
                            });
                        } else {
                            for p in &self.pointers {
                                if !p.won_arena {
                                    let _ = arena.resolve(p.entry, GestureDisposition::Accepted);
                                }
                            }
                        }
                    }
                } else {
                    let focal_delta = [focal[0] - self.prev_focal[0], focal[1] - self.prev_focal[1]];
                    self.prev_focal = focal;
                    events.push(ScaleEvent::Update {
                        focal_point: focal,
                        focal_delta,
                        scale,
                        rotation: self.cumulative_rotation,
                        pointer_count: self.pointers.len(),
                    });
                }
            }
            PointerEventKind::Up => {
                let Some(idx) = self.pointers.iter().position(|p| p.id == sample.pointer) else {
                    return Ok(events);
                };
                let removed = self.pointers.remove(idx);
                if !self.active && !removed.won_arena {
                    let _ = arena.resolve(removed.entry, GestureDisposition::Rejected);
                }

                if self.active && self.pointers.len() < self.config.min_pointers {
                    let focal = self.prev_focal;
                    self.active = false;
                    self.threshold_crossed = false;
                    events.push(ScaleEvent::End {
                        focal_point: focal,
                        pointer_count: self.pointers.len(),
                    });
                }
                if self.pointers.is_empty() {
                    self.reset_geometry();
                } else {
                    self.reconfigure_baseline();
                }
            }
            PointerEventKind::Cancel => {
                let Some(idx) = self.pointers.iter().position(|p| p.id == sample.pointer) else {
                    return Ok(events);
                };
                let removed = self.pointers.remove(idx);
                if !removed.won_arena {
                    let _ = arena.resolve(removed.entry, GestureDisposition::Rejected);
                }
                if self.active {
                    for p in &self.pointers {
                        if !p.won_arena {
                            let _ = arena.resolve(p.entry, GestureDisposition::Rejected);
                        }
                    }
                    self.pointers.clear();
                    self.active = false;
                    self.threshold_crossed = false;
                    self.reset_geometry();
                    events.push(ScaleEvent::Cancel);
                } else if self.pointers.is_empty() {
                    self.threshold_crossed = false;
                    self.reset_geometry();
                } else {
                    self.reconfigure_baseline();
                }
            }
        }

        Ok(events)
    }

    /// Processes an [`ArenaOutcome`] delivered from [`GestureArenaManager::drain_outcomes`].
    pub fn on_arena_outcome(&mut self, outcome: ArenaOutcome) -> SmallVec<[ScaleEvent; 4]> {
        let mut events = SmallVec::new();
        match outcome {
            ArenaOutcome::Won {
                pointer,
                recognizer,
            } if recognizer == self.id => {
                if let Some(slot) = self.pointers.iter_mut().find(|p| p.id == pointer) {
                    slot.won_arena = true;
                }
                if !self.active
                    && self.threshold_crossed
                    && self.pointers.len() >= self.config.min_pointers
                    && self.pointers.iter().all(|p| p.won_arena)
                {
                    let focal = self.compute_focal();
                    let span = self.compute_span(focal);
                    let scale = if self.initial_span > 1e-5 {
                        span / self.initial_span
                    } else {
                        1.0
                    };
                    let focal_delta = [
                        focal[0] - self.initial_focal[0],
                        focal[1] - self.initial_focal[1],
                    ];
                    self.active = true;
                    self.prev_focal = focal;
                    events.push(ScaleEvent::Start {
                        focal_point: self.initial_focal,
                        pointer_count: self.pointers.len(),
                    });
                    events.push(ScaleEvent::Update {
                        focal_point: focal,
                        focal_delta,
                        scale,
                        rotation: self.cumulative_rotation,
                        pointer_count: self.pointers.len(),
                    });
                }
            }
            ArenaOutcome::Lost {
                pointer,
                recognizer,
            } if recognizer == self.id => {
                if let Some(idx) = self.pointers.iter().position(|p| p.id == pointer) {
                    self.pointers.remove(idx);
                    if self.active && self.pointers.len() < self.config.min_pointers {
                        self.active = false;
                        self.threshold_crossed = false;
                        events.push(ScaleEvent::Cancel);
                    }
                    if self.pointers.is_empty() {
                        self.threshold_crossed = false;
                        self.reset_geometry();
                    } else {
                        self.reconfigure_baseline();
                    }
                }
            }
            _ => {}
        }
        events
    }

    /// Resets internal recognizer state.
    pub fn reset(&mut self) {
        self.pointers.clear();
        self.active = false;
        self.threshold_crossed = false;
        self.reset_geometry();
    }

    fn reset_geometry(&mut self) {
        self.initial_focal = [0.0, 0.0];
        self.prev_focal = [0.0, 0.0];
        self.initial_span = 0.0;
        self.prev_angle = None;
        self.cumulative_rotation = 0.0;
    }

    fn reconfigure_baseline(&mut self) {
        if self.pointers.is_empty() {
            self.reset_geometry();
            return;
        }
        let focal = self.compute_focal();
        let span = self.compute_span(focal);
        self.initial_focal = focal;
        self.prev_focal = focal;
        self.initial_span = span;
        self.prev_angle = self.compute_angle();
        if !self.active {
            self.cumulative_rotation = 0.0;
        }
    }

    fn compute_focal(&self) -> [f32; 2] {
        let count = self.pointers.len() as f32;
        let (sx, sy) = self
            .pointers
            .iter()
            .fold((0.0_f32, 0.0_f32), |(ax, ay), p| {
                (ax + p.position[0], ay + p.position[1])
            });
        [sx / count, sy / count]
    }

    fn compute_span(&self, focal: [f32; 2]) -> f32 {
        let count = self.pointers.len() as f32;
        let total: f32 = self
            .pointers
            .iter()
            .map(|p| distance(p.position, focal))
            .sum();
        total / count
    }

    fn compute_angle(&self) -> Option<f32> {
        if self.pointers.len() < 2 {
            return None;
        }
        let a = self.pointers[0].position;
        let b = self.pointers[1].position;
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        if dx.hypot(dy) < 1e-5 {
            None
        } else {
            Some(dy.atan2(dx))
        }
    }
}

// ---------------------------------------------------------------------------
// TapAndDragRecognizer
// ---------------------------------------------------------------------------

/// Configuration for [`TapAndDragRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TapAndDragConfig {
    /// Minimum pointer travel distance required to transition from tap to drag.
    ///
    /// Defaults to `18.0` (standard touch slop). Callers may set `0.0` for immediate desktop mouse
    /// drag-selection on the first non-zero pointer movement.
    pub drag_start_slop: f32,
    /// Maximum elapsed time (in nanoseconds) between consecutive taps before resetting the tap
    /// count back to `1`.
    pub consecutive_tap_timeout_ns: u64,
    /// Maximum spatial distance between consecutive tap down positions to increment the tap count.
    pub max_consecutive_tap_slop: f32,
    /// Configuration for the integrated [`VelocityTracker`].
    pub velocity_config: VelocityTrackerConfig,
}

impl Default for TapAndDragConfig {
    fn default() -> Self {
        Self {
            drag_start_slop: DEFAULT_TOUCH_SLOP,
            consecutive_tap_timeout_ns: DEFAULT_CONSECUTIVE_TAP_TIMEOUT_NS,
            max_consecutive_tap_slop: DEFAULT_DOUBLE_TAP_SLOP,
            velocity_config: VelocityTrackerConfig::default(),
        }
    }
}

impl TapAndDragConfig {
    /// Validates tap-and-drag configuration.
    pub fn validate(&self) -> Result<(), GestureError> {
        if !self.drag_start_slop.is_finite() || self.drag_start_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "drag_start_slop must be finite and >= 0",
            ));
        }
        if self.consecutive_tap_timeout_ns == 0 {
            return Err(GestureError::InvalidConfig(
                "consecutive_tap_timeout_ns must be > 0",
            ));
        }
        if !self.max_consecutive_tap_slop.is_finite() || self.max_consecutive_tap_slop < 0.0 {
            return Err(GestureError::InvalidConfig(
                "max_consecutive_tap_slop must be finite and >= 0",
            ));
        }
        self.velocity_config.validate()
    }
}

/// Events emitted by [`TapAndDragRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TapAndDragEvent {
    /// Tap down won the gesture arena.
    TapDown {
        /// Active pointer.
        pointer: PointerId,
        /// Initial down position.
        position: [f32; 2],
        /// 1-based consecutive tap count (`1` for single tap, `2` for double, `3` for triple, ...).
        consecutive_tap_count: u32,
    },
    /// Pointer lifted before dragging after winning the arena.
    TapUp {
        /// Active pointer.
        pointer: PointerId,
        /// Lift position.
        position: [f32; 2],
        /// 1-based consecutive tap count.
        consecutive_tap_count: u32,
    },
    /// Pointer exceeded `drag_start_slop` and won the arena, transitioning to a drag.
    DragStart {
        /// Active pointer.
        pointer: PointerId,
        /// Initial down position where the drag originated.
        position: [f32; 2],
        /// 1-based consecutive tap count (`1` for click-drag, `2` for double-tap-drag, ...).
        consecutive_tap_count: u32,
    },
    /// Incremental drag movement update.
    DragUpdate {
        /// Active pointer.
        pointer: PointerId,
        /// Current pointer position.
        position: [f32; 2],
        /// Incremental delta `[dx, dy]` since the previous position.
        delta: [f32; 2],
        /// 1-based consecutive tap count.
        consecutive_tap_count: u32,
    },
    /// Drag finished cleanly on pointer Up with estimated release velocity.
    DragEnd {
        /// Active pointer.
        pointer: PointerId,
        /// Final pointer position.
        position: [f32; 2],
        /// Estimated release velocity `[vx, vy]` in units per second (dp/s).
        velocity: [f32; 2],
        /// 1-based consecutive tap count.
        consecutive_tap_count: u32,
    },
    /// Active tap or drag was cancelled after emitting [`Self::TapDown`] or [`Self::DragStart`].
    Cancel {
        /// Cancelled pointer.
        pointer: PointerId,
    },
}

#[derive(Debug, Clone, Copy)]
struct LastTapInfo {
    down_pos: [f32; 2],
    ref_timestamp_ns: u64,
}

#[derive(Debug, Clone, Copy)]
struct TapAndDragTracking {
    pointer: PointerId,
    entry: ArenaEntry,
    down_pos: [f32; 2],
    down_timestamp_ns: u64,
    last_pos: [f32; 2],
    up_pos: Option<[f32; 2]>,
    up_timestamp_ns: Option<u64>,
    won_arena: bool,
    resolved_in_arena: bool,
    emitted_tap_down: bool,
    drag_requested: bool,
    dragging: bool,
}

/// Combined multi-tap and drag recognizer mirroring Flutter's `BaseTapAndDragGestureRecognizer`
/// (`gestures/tap_and_drag.dart`) while strictly obeying [`GestureArenaManager`]'s 9 rules.
///
/// Tracks consecutive tap counts (`1`, `2`, `3`, ...) for single/double/triple tap and
/// tap-and-drag gestures (such as text caret placement, word/paragraph selection, and
/// drag-selection).
#[derive(Debug)]
pub struct TapAndDragRecognizer {
    id: RecognizerId,
    config: TapAndDragConfig,
    tracking: Option<TapAndDragTracking>,
    last_tap: Option<LastTapInfo>,
    consecutive_tap_count: u32,
    velocity_tracker: VelocityTracker,
}

impl TapAndDragRecognizer {
    /// Creates a new [`TapAndDragRecognizer`] with validated configuration.
    pub fn new(id: RecognizerId, config: TapAndDragConfig) -> Result<Self, GestureError> {
        config.validate()?;
        let velocity_tracker = VelocityTracker::with_config(config.velocity_config)?;
        Ok(Self {
            id,
            config,
            tracking: None,
            last_tap: None,
            consecutive_tap_count: 0,
            velocity_tracker,
        })
    }

    /// Returns this recognizer's [`RecognizerId`].
    #[must_use]
    pub const fn id(&self) -> RecognizerId {
        self.id
    }

    /// Returns `true` while actively tracking a pointer sequence.
    #[must_use]
    pub const fn is_tracking(&self) -> bool {
        self.tracking.is_some()
    }

    /// Returns the current 1-based consecutive tap count (`0` before any tap or after [`Self::reset`]).
    #[must_use]
    pub const fn consecutive_tap_count(&self) -> u32 {
        self.consecutive_tap_count
    }

    /// Handles a [`PointerSample`], interacting with `arena` and returning any emitted
    /// [`TapAndDragEvent`]s.
    pub fn handle_pointer(
        &mut self,
        sample: PointerSample,
        arena: &mut GestureArenaManager,
    ) -> Result<SmallVec<[TapAndDragEvent; 4]>, GestureError> {
        sample.validate()?;
        let mut events = SmallVec::new();

        match sample.kind {
            PointerEventKind::Down => {
                if self.tracking.is_some() {
                    return Ok(events);
                }
                let entry = arena.add(sample.pointer, self.id)?;
                self.velocity_tracker.reset();
                self.velocity_tracker
                    .add_position(sample.timestamp_ns, sample.position)?;

                let is_consecutive = self.last_tap.is_some_and(|prev| {
                    sample.timestamp_ns >= prev.ref_timestamp_ns
                        && sample.timestamp_ns - prev.ref_timestamp_ns
                            <= self.config.consecutive_tap_timeout_ns
                        && distance(prev.down_pos, sample.position)
                            <= self.config.max_consecutive_tap_slop
                });
                if is_consecutive {
                    self.consecutive_tap_count = self.consecutive_tap_count.saturating_add(1);
                } else {
                    self.consecutive_tap_count = 1;
                }

                self.tracking = Some(TapAndDragTracking {
                    pointer: sample.pointer,
                    entry,
                    down_pos: sample.position,
                    down_timestamp_ns: sample.timestamp_ns,
                    last_pos: sample.position,
                    up_pos: None,
                    up_timestamp_ns: None,
                    won_arena: false,
                    resolved_in_arena: false,
                    emitted_tap_down: false,
                    drag_requested: false,
                    dragging: false,
                });
            }
            PointerEventKind::Move => {
                let Some(mut state) = self.tracking else {
                    return Ok(events);
                };
                if state.pointer != sample.pointer || state.up_pos.is_some() {
                    return Ok(events);
                }

                self.velocity_tracker
                    .add_position(sample.timestamp_ns, sample.position)?;

                if state.dragging {
                    let delta = [
                        sample.position[0] - state.last_pos[0],
                        sample.position[1] - state.last_pos[1],
                    ];
                    state.last_pos = sample.position;
                    self.tracking = Some(state);
                    events.push(TapAndDragEvent::DragUpdate {
                        pointer: state.pointer,
                        position: sample.position,
                        delta,
                        consecutive_tap_count: self.consecutive_tap_count,
                    });
                    return Ok(events);
                }

                let travel = distance(state.down_pos, sample.position);
                let crossed = state.drag_requested || travel > self.config.drag_start_slop;
                if crossed {
                    if state.won_arena {
                        state.dragging = true;
                        state.drag_requested = true;
                        let delta = [
                            sample.position[0] - state.down_pos[0],
                            sample.position[1] - state.down_pos[1],
                        ];
                        state.last_pos = sample.position;
                        self.tracking = Some(state);
                        events.push(TapAndDragEvent::DragStart {
                            pointer: state.pointer,
                            position: state.down_pos,
                            consecutive_tap_count: self.consecutive_tap_count,
                        });
                        events.push(TapAndDragEvent::DragUpdate {
                            pointer: state.pointer,
                            position: sample.position,
                            delta,
                            consecutive_tap_count: self.consecutive_tap_count,
                        });
                    } else {
                        if !state.resolved_in_arena {
                            let _ = arena.resolve(state.entry, GestureDisposition::Accepted);
                            state.resolved_in_arena = true;
                        }
                        state.drag_requested = true;
                        state.last_pos = sample.position;
                        self.tracking = Some(state);
                    }
                } else {
                    state.last_pos = sample.position;
                    self.tracking = Some(state);
                }
            }
            PointerEventKind::Up => {
                let Some(mut state) = self.tracking else {
                    return Ok(events);
                };
                if state.pointer != sample.pointer || state.up_pos.is_some() {
                    return Ok(events);
                }

                if state.dragging {
                    self.velocity_tracker
                        .add_position(sample.timestamp_ns, sample.position)?;
                    let velocity = self.velocity_tracker.velocity();
                    self.velocity_tracker.reset();
                    self.last_tap = None;
                    self.tracking = None;
                    events.push(TapAndDragEvent::DragEnd {
                        pointer: state.pointer,
                        position: sample.position,
                        velocity,
                        consecutive_tap_count: self.consecutive_tap_count,
                    });
                    return Ok(events);
                }

                if state.drag_requested {
                    // Drag requested before arena outcome arrived; defer DragStart/DragEnd until Won.
                    self.velocity_tracker
                        .add_position(sample.timestamp_ns, sample.position)?;
                    state.last_pos = sample.position;
                    state.up_pos = Some(sample.position);
                    state.up_timestamp_ns = Some(sample.timestamp_ns);
                    self.tracking = Some(state);
                    return Ok(events);
                }

                // Pointer lifted before dragging: tap completion.
                if state.won_arena {
                    if !state.emitted_tap_down {
                        events.push(TapAndDragEvent::TapDown {
                            pointer: state.pointer,
                            position: state.down_pos,
                            consecutive_tap_count: self.consecutive_tap_count,
                        });
                    }
                    events.push(TapAndDragEvent::TapUp {
                        pointer: state.pointer,
                        position: sample.position,
                        consecutive_tap_count: self.consecutive_tap_count,
                    });
                    self.last_tap = Some(LastTapInfo {
                        down_pos: state.down_pos,
                        ref_timestamp_ns: sample.timestamp_ns,
                    });
                    self.velocity_tracker.reset();
                    self.tracking = None;
                } else {
                    if !state.resolved_in_arena {
                        let _ = arena.resolve(state.entry, GestureDisposition::Accepted);
                        state.resolved_in_arena = true;
                    }
                    state.up_pos = Some(sample.position);
                    state.up_timestamp_ns = Some(sample.timestamp_ns);
                    self.tracking = Some(state);
                }
            }
            PointerEventKind::Cancel => {
                let Some(state) = self.tracking else {
                    return Ok(events);
                };
                if state.pointer != sample.pointer {
                    return Ok(events);
                }
                if !state.won_arena && !state.resolved_in_arena {
                    let _ = arena.resolve(state.entry, GestureDisposition::Rejected);
                }
                if state.emitted_tap_down || state.dragging {
                    events.push(TapAndDragEvent::Cancel {
                        pointer: state.pointer,
                    });
                }
                self.velocity_tracker.reset();
                self.last_tap = None;
                self.tracking = None;
            }
        }

        Ok(events)
    }

    /// Processes an [`ArenaOutcome`] delivered from [`GestureArenaManager::drain_outcomes`].
    pub fn on_arena_outcome(&mut self, outcome: ArenaOutcome) -> SmallVec<[TapAndDragEvent; 4]> {
        let mut events = SmallVec::new();
        let Some(mut state) = self.tracking else {
            return events;
        };

        match outcome {
            ArenaOutcome::Won {
                pointer,
                recognizer,
            } if recognizer == self.id && pointer == state.pointer => {
                state.won_arena = true;
                if state.drag_requested {
                    state.dragging = true;
                    let delta = [
                        state.last_pos[0] - state.down_pos[0],
                        state.last_pos[1] - state.down_pos[1],
                    ];
                    events.push(TapAndDragEvent::DragStart {
                        pointer,
                        position: state.down_pos,
                        consecutive_tap_count: self.consecutive_tap_count,
                    });
                    events.push(TapAndDragEvent::DragUpdate {
                        pointer,
                        position: state.last_pos,
                        delta,
                        consecutive_tap_count: self.consecutive_tap_count,
                    });
                    if let Some(up_pos) = state.up_pos {
                        let velocity = self.velocity_tracker.velocity();
                        self.velocity_tracker.reset();
                        self.last_tap = None;
                        self.tracking = None;
                        events.push(TapAndDragEvent::DragEnd {
                            pointer,
                            position: up_pos,
                            velocity,
                            consecutive_tap_count: self.consecutive_tap_count,
                        });
                    } else {
                        self.tracking = Some(state);
                    }
                } else {
                    if !state.emitted_tap_down {
                        state.emitted_tap_down = true;
                        events.push(TapAndDragEvent::TapDown {
                            pointer,
                            position: state.down_pos,
                            consecutive_tap_count: self.consecutive_tap_count,
                        });
                    }
                    if let Some(up_pos) = state.up_pos {
                        events.push(TapAndDragEvent::TapUp {
                            pointer,
                            position: up_pos,
                            consecutive_tap_count: self.consecutive_tap_count,
                        });
                        self.last_tap = Some(LastTapInfo {
                            down_pos: state.down_pos,
                            ref_timestamp_ns: state
                                .up_timestamp_ns
                                .unwrap_or(state.down_timestamp_ns),
                        });
                        self.velocity_tracker.reset();
                        self.tracking = None;
                    } else {
                        self.tracking = Some(state);
                    }
                }
            }
            ArenaOutcome::Lost {
                pointer,
                recognizer,
            } if recognizer == self.id && pointer == state.pointer => {
                if state.emitted_tap_down || state.dragging {
                    events.push(TapAndDragEvent::Cancel { pointer });
                }
                self.velocity_tracker.reset();
                self.last_tap = None;
                self.tracking = None;
            }
            _ => {}
        }

        events
    }

    /// Resets internal recognizer state, including consecutive tap history.
    pub fn reset(&mut self) {
        self.tracking = None;
        self.last_tap = None;
        self.consecutive_tap_count = 0;
        self.velocity_tracker.reset();
    }
}
