use std::collections::HashMap;

use slotmap::{SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::{GestureError, PointerId};

new_key_type! {
    /// Generational handle identifying a gesture recognizer registered with [`GestureArenaManager`].
    pub struct RecognizerId;

    /// Generational handle representing a single recognizer's membership in a pointer's arena.
    pub struct ArenaEntry;
}

/// Explicit resolution vote cast by an arena member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureDisposition {
    /// Claim victory in the arena (rejecting all other competitors).
    Accepted,
    /// Voluntarily withdraw from the arena.
    Rejected,
}

/// Notification emitted by [`GestureArenaManager`] when a member wins or loses a pointer's arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaOutcome {
    /// The recognizer won the arena for `pointer`.
    Won {
        /// Pointer whose arena resolved.
        pointer: PointerId,
        /// Winning recognizer.
        recognizer: RecognizerId,
    },
    /// The recognizer lost (or was cancelled/rejected in) the arena for `pointer`.
    Lost {
        /// Pointer whose arena resolved.
        pointer: PointerId,
        /// Losing recognizer.
        recognizer: RecognizerId,
    },
}

#[derive(Debug, Clone, Copy)]
struct EntryData {
    pointer: PointerId,
    recognizer: RecognizerId,
    resolved: bool,
}

#[derive(Debug)]
struct GestureArena {
    members: SmallVec<[ArenaEntry; 8]>,
    all_entries: SmallVec<[ArenaEntry; 8]>,
    is_open: bool,
    is_held: bool,
    has_pending_sweep: bool,
    eager_winner: Option<ArenaEntry>,
}

impl GestureArena {
    fn new() -> Self {
        Self {
            members: SmallVec::new(),
            all_entries: SmallVec::new(),
            is_open: true,
            is_held: false,
            has_pending_sweep: false,
            eager_winner: None,
        }
    }
}

/// Flutter-compatible Gesture Arena manager implementing all 9 competition rules:
///
/// 1. [`Self::add`] allows members to join while the pointer's arena is open (Down dispatch).
/// 2. [`Self::close`] closes the arena after Down dispatch; if a single member remains and the
///    arena is not held, it wins immediately (or if an eager winner accepted during Down, it wins).
/// 3. The first explicit [`Self::resolve`] with [`GestureDisposition::Accepted`] wins immediately
///    (once closed, or upon [`Self::close`] if declared while open) and rejects all others.
/// 4. When all other members reject leaving 1 member (and the arena is closed & not held),
///    the last remaining member wins immediately.
/// 5. [`Self::sweep`] (on pointer Up) resolves an unheld arena in favor of the first-added
///    remaining member (or records a pending sweep if held).
/// 6. [`Self::hold`] / [`Self::release`] defer default resolution and sweep (e.g. for DoubleTap).
/// 7. [`Self::cancel`] rejects and cleans up all remaining members unconditionally.
/// 8. Every member receives at most ONE [`ArenaOutcome::Won`] or [`ArenaOutcome::Lost`] event.
/// 9. Stale/invalid entries, double resolutions, and additions to closed arenas return explicit
///    `Err(GestureError)`.
#[derive(Debug, Default)]
pub struct GestureArenaManager {
    recognizers: SlotMap<RecognizerId, ()>,
    entries: SlotMap<ArenaEntry, EntryData>,
    arenas: HashMap<PointerId, GestureArena>,
    outcomes: Vec<ArenaOutcome>,
}

impl GestureArenaManager {
    /// Creates an empty [`GestureArenaManager`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a recognizer and returns its generational [`RecognizerId`].
    pub fn register_recognizer(&mut self) -> RecognizerId {
        self.recognizers.insert(())
    }

    /// Unregisters a recognizer, rejecting any live arena memberships it currently holds.
    pub fn unregister_recognizer(&mut self, recognizer: RecognizerId) -> Result<(), GestureError> {
        if self.recognizers.remove(recognizer).is_none() {
            return Err(GestureError::InvalidRecognizer);
        }
        let active_entries: SmallVec<[ArenaEntry; 4]> = self
            .entries
            .iter()
            .filter_map(|(entry, data)| {
                if data.recognizer == recognizer && !data.resolved {
                    Some(entry)
                } else {
                    None
                }
            })
            .collect();
        for entry in active_entries {
            let _ = self.resolve(entry, GestureDisposition::Rejected);
        }
        Ok(())
    }

    /// Returns `true` if `recognizer` is currently registered.
    #[must_use]
    pub fn contains_recognizer(&self, recognizer: RecognizerId) -> bool {
        self.recognizers.contains_key(recognizer)
    }

    /// Adds `recognizer` to `pointer`'s arena, creating an open arena if none exists yet.
    ///
    /// Fails with:
    /// - [`GestureError::InvalidRecognizer`] if `recognizer` is not registered.
    /// - [`GestureError::ArenaClosed`] if `pointer`'s arena is already closed.
    /// - [`GestureError::DuplicateMember`] if `recognizer` already joined `pointer`'s arena.
    pub fn add(
        &mut self,
        pointer: PointerId,
        recognizer: RecognizerId,
    ) -> Result<ArenaEntry, GestureError> {
        if !self.recognizers.contains_key(recognizer) {
            return Err(GestureError::InvalidRecognizer);
        }
        if let Some(arena) = self.arenas.get(&pointer) {
            if !arena.is_open {
                return Err(GestureError::ArenaClosed(pointer));
            }
            let duplicate = arena.all_entries.iter().any(|&entry| {
                self.entries
                    .get(entry)
                    .is_some_and(|data| data.recognizer == recognizer)
            });
            if duplicate {
                return Err(GestureError::DuplicateMember);
            }
        }

        let entry = self.entries.insert(EntryData {
            pointer,
            recognizer,
            resolved: false,
        });
        let arena = self.arenas.entry(pointer).or_insert_with(GestureArena::new);
        arena.members.push(entry);
        arena.all_entries.push(entry);
        Ok(entry)
    }

    /// Closes `pointer`'s arena after Down dispatch.
    ///
    /// If an eager winner accepted while open, resolves in its favor immediately.
    /// Otherwise, if exactly one member remains and the arena is not held, that member wins.
    pub fn close(&mut self, pointer: PointerId) {
        let eager = match self.arenas.get_mut(&pointer) {
            Some(arena) => {
                arena.is_open = false;
                arena.eager_winner
            }
            None => return,
        };
        if let Some(winner) = eager {
            self.resolve_in_favor_of(pointer, winner);
        } else {
            self.try_to_resolve_arena(pointer);
        }
    }

    /// Marks `pointer`'s arena as held, deferring single-member auto-win and [`Self::sweep`]
    /// until [`Self::release`] is called.
    pub fn hold(&mut self, pointer: PointerId) {
        if let Some(arena) = self.arenas.get_mut(&pointer) {
            arena.is_held = true;
        }
    }

    /// Releases a held arena for `pointer`.
    ///
    /// If a [`Self::sweep`] occurred while held, executes the sweep immediately; otherwise
    /// attempts default single-member resolution.
    pub fn release(&mut self, pointer: PointerId) {
        let has_pending_sweep = match self.arenas.get_mut(&pointer) {
            Some(arena) => {
                arena.is_held = false;
                arena.has_pending_sweep
            }
            None => return,
        };
        if has_pending_sweep {
            self.sweep(pointer);
        } else {
            self.try_to_resolve_arena(pointer);
        }
    }

    /// Sweeps `pointer`'s arena on pointer Up.
    ///
    /// - If the arena is held, marks a pending sweep and waits for [`Self::release`].
    /// - Otherwise, awards victory to the first-added remaining member and rejects all others.
    pub fn sweep(&mut self, pointer: PointerId) {
        let Some(arena) = self.arenas.get_mut(&pointer) else {
            return;
        };
        if arena.is_held {
            arena.has_pending_sweep = true;
            return;
        }
        let arena = self.arenas.remove(&pointer).expect("arena checked present");
        if let Some((&first, rest)) = arena.members.split_first() {
            self.emit_outcome_for_entry(first, true);
            for &loser in rest {
                self.emit_outcome_for_entry(loser, false);
            }
        }
        self.cleanup_arena_entries(&arena);
    }

    /// Cancels `pointer`'s arena unconditionally, rejecting all remaining members and cleaning up.
    pub fn cancel(&mut self, pointer: PointerId) {
        let Some(arena) = self.arenas.remove(&pointer) else {
            return;
        };
        for &member in &arena.members {
            self.emit_outcome_for_entry(member, false);
        }
        self.cleanup_arena_entries(&arena);
    }

    /// Casts an explicit [`GestureDisposition`] for `entry`.
    ///
    /// Fails with:
    /// - [`GestureError::InvalidEntry`] if `entry` is invalid or belongs to an already-finished arena.
    /// - [`GestureError::AlreadyResolved`] if `entry` was already resolved earlier.
    pub fn resolve(
        &mut self,
        entry: ArenaEntry,
        disposition: GestureDisposition,
    ) -> Result<(), GestureError> {
        let Some(data) = self.entries.get(entry).copied() else {
            return Err(GestureError::InvalidEntry);
        };
        if data.resolved {
            return Err(GestureError::AlreadyResolved);
        }
        let pointer = data.pointer;
        if !self.arenas.contains_key(&pointer) {
            return Err(GestureError::ArenaNotFound(pointer));
        }

        match disposition {
            GestureDisposition::Rejected => {
                let is_open = {
                    let arena = self.arenas.get_mut(&pointer).expect("checked present");
                    if let Some(pos) = arena.members.iter().position(|&e| e == entry) {
                        arena.members.remove(pos);
                    }
                    if arena.eager_winner == Some(entry) {
                        arena.eager_winner = None;
                    }
                    arena.is_open
                };
                self.emit_outcome_for_entry(entry, false);
                if !is_open {
                    self.try_to_resolve_arena(pointer);
                }
                Ok(())
            }
            GestureDisposition::Accepted => {
                let is_open = self.arenas.get(&pointer).expect("checked present").is_open;
                if is_open {
                    let arena = self.arenas.get_mut(&pointer).expect("checked present");
                    if arena.eager_winner.is_none() {
                        arena.eager_winner = Some(entry);
                    }
                    return Ok(());
                }
                self.resolve_in_favor_of(pointer, entry);
                Ok(())
            }
        }
    }

    /// Returns `true` if `pointer` currently has an active (unresolved) arena.
    #[must_use]
    pub fn has_arena(&self, pointer: PointerId) -> bool {
        self.arenas.contains_key(&pointer)
    }

    /// Returns `true` if `pointer`'s arena exists and is currently held.
    #[must_use]
    pub fn is_held(&self, pointer: PointerId) -> bool {
        self.arenas
            .get(&pointer)
            .is_some_and(|arena| arena.is_held)
    }

    /// Returns a slice of pending [`ArenaOutcome`] events not yet drained.
    #[must_use]
    pub fn pending_outcomes(&self) -> &[ArenaOutcome] {
        &self.outcomes
    }

    /// Drains all pending [`ArenaOutcome`] events in FIFO order.
    pub fn drain_outcomes(&mut self) -> std::vec::Drain<'_, ArenaOutcome> {
        self.outcomes.drain(..)
    }

    /// Takes all pending [`ArenaOutcome`] events as a `Vec`.
    pub fn take_outcomes(&mut self) -> Vec<ArenaOutcome> {
        std::mem::take(&mut self.outcomes)
    }

    fn try_to_resolve_arena(&mut self, pointer: PointerId) {
        let action = match self.arenas.get(&pointer) {
            Some(arena) if !arena.is_open => {
                if arena.members.is_empty() {
                    Some(None)
                } else if arena.members.len() == 1 && !arena.is_held {
                    Some(Some(arena.members[0]))
                } else {
                    None
                }
            }
            _ => None,
        };

        match action {
            Some(None) => {
                if let Some(arena) = self.arenas.remove(&pointer) {
                    self.cleanup_arena_entries(&arena);
                }
            }
            Some(Some(winner)) => {
                self.resolve_in_favor_of(pointer, winner);
            }
            None => {}
        }
    }

    fn resolve_in_favor_of(&mut self, pointer: PointerId, winner: ArenaEntry) {
        let Some(arena) = self.arenas.remove(&pointer) else {
            return;
        };
        for &member in &arena.members {
            if member != winner {
                self.emit_outcome_for_entry(member, false);
            }
        }
        self.emit_outcome_for_entry(winner, true);
        self.cleanup_arena_entries(&arena);
    }

    fn emit_outcome_for_entry(&mut self, entry: ArenaEntry, won: bool) {
        if let Some(data) = self.entries.get_mut(entry) {
            if data.resolved {
                return;
            }
            data.resolved = true;
            let outcome = if won {
                ArenaOutcome::Won {
                    pointer: data.pointer,
                    recognizer: data.recognizer,
                }
            } else {
                ArenaOutcome::Lost {
                    pointer: data.pointer,
                    recognizer: data.recognizer,
                }
            };
            self.outcomes.push(outcome);
        }
    }

    fn cleanup_arena_entries(&mut self, arena: &GestureArena) {
        for &entry in &arena.all_entries {
            self.entries.remove(entry);
        }
    }
}
