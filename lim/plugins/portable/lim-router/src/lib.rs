//! Pure interruptible navigation stack and transaction state machine for LIM.
//!
//! `lim-router` models route stacks, interactive pop transactions (`begin_interactive_pop` ->
//! `update_interactive_pop` -> `commit` / `cancel`), and independent per-tab navigation histories.
//! It intentionally contains no UI widgets, animation curves, gesture thresholds, or deep-link
//! policies.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

/// Monotonic generational identifier for an interactive navigation transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TransitionId(pub u64);

/// Errors returned by navigation stack and tab router operations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RouteError {
    /// Attempted to construct or operate on an empty navigation stack.
    EmptyStack,
    /// Attempted to pop or begin an interactive pop on the root entry.
    RootCannotPop,
    /// Attempted a structural stack mutation while an interactive transition is active.
    TransitionInProgress,
    /// Supplied [`TransitionId`] does not match the currently active transition.
    UnknownTransition(TransitionId),
    /// Supplied interactive progress is non-finite or outside `0.0..=1.0`.
    InvalidProgress(f32),
    /// Referenced tab key does not exist in [`TabNavigation`].
    UnknownTab,
    /// Attempted to add a tab key that already exists in [`TabNavigation`].
    DuplicateTab,
    /// Monotonic transition identifier counter overflowed.
    TransitionIdOverflow,
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyStack => write!(f, "navigation stack cannot be empty"),
            Self::RootCannotPop => write!(f, "cannot pop root route"),
            Self::TransitionInProgress => write!(f, "interactive transition is already in progress"),
            Self::UnknownTransition(id) => write!(f, "unknown or stale transition id {}", id.0),
            Self::InvalidProgress(p) => {
                write!(f, "invalid transition progress {p}: expected finite value in 0.0..=1.0")
            }
            Self::UnknownTab => write!(f, "unknown tab"),
            Self::DuplicateTab => write!(f, "tab already exists"),
            Self::TransitionIdOverflow => write!(f, "transition identifier counter overflow"),
        }
    }
}

impl std::error::Error for RouteError {}

/// Snapshot of an in-flight interactive pop transaction.
#[derive(Debug, Clone, PartialEq)]
pub struct InteractiveTransition<R> {
    /// Monotonic identifier uniquely naming this transaction.
    pub id: TransitionId,
    /// Top route being popped.
    pub from: R,
    /// Underlying route being revealed.
    pub to: R,
    /// Normalized progress in `0.0..=1.0`.
    pub progress: f32,
}

/// Non-empty route stack with atomic, interruptible interactive pop transactions.
///
/// Structural mutations (`push`, `pop`, `replace`, `pop_to_root`, `begin_interactive_pop`)
/// explicitly reject with [`RouteError::TransitionInProgress`] while an interactive transition
/// is active; callers must first `commit(id)` or `cancel(id)`.
#[derive(Debug, Clone)]
pub struct NavigationStack<R: Clone + PartialEq> {
    entries: Vec<R>,
    active: Option<InteractiveTransition<R>>,
    next_transition_id: u64,
}

impl<R: Clone + PartialEq> NavigationStack<R> {
    /// Creates a new stack containing a single `root` route.
    #[must_use]
    pub fn new(root: R) -> Self {
        Self {
            entries: vec![root],
            active: None,
            next_transition_id: 1,
        }
    }

    /// Creates a new stack from an existing list of routes (root first, top last).
    ///
    /// Returns [`RouteError::EmptyStack`] if `entries` is empty.
    pub fn from_entries(entries: Vec<R>) -> Result<Self, RouteError> {
        if entries.is_empty() {
            return Err(RouteError::EmptyStack);
        }
        Ok(Self {
            entries,
            active: None,
            next_transition_id: 1,
        })
    }

    /// Returns a reference to the current top route.
    #[must_use]
    pub fn current(&self) -> &R {
        self.entries
            .last()
            .expect("NavigationStack invariant violated: stack is never empty")
    }

    /// Returns the full slice of routes from root (index 0) to current top (last).
    #[must_use]
    pub fn entries(&self) -> &[R] {
        &self.entries
    }

    /// Returns the number of routes currently in the stack (`>= 1`).
    #[must_use]
    pub fn depth(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if `pop` or `begin_interactive_pop` is currently allowed.
    #[must_use]
    pub fn can_pop(&self) -> bool {
        self.entries.len() > 1 && self.active.is_none()
    }

    /// Returns the active interactive pop transition, if any.
    #[must_use]
    pub fn active_transition(&self) -> Option<&InteractiveTransition<R>> {
        self.active.as_ref()
    }

    /// Pushes `route` onto the top of the stack.
    ///
    /// Returns [`RouteError::TransitionInProgress`] if an interactive transition is active.
    pub fn push(&mut self, route: R) -> Result<(), RouteError> {
        if self.active.is_some() {
            return Err(RouteError::TransitionInProgress);
        }
        self.entries.push(route);
        Ok(())
    }

    /// Pops and returns the top route.
    ///
    /// Returns [`RouteError::TransitionInProgress`] if an interactive transition is active,
    /// or [`RouteError::RootCannotPop`] if only the root route remains.
    pub fn pop(&mut self) -> Result<R, RouteError> {
        if self.active.is_some() {
            return Err(RouteError::TransitionInProgress);
        }
        if self.entries.len() <= 1 {
            return Err(RouteError::RootCannotPop);
        }
        Ok(self
            .entries
            .pop()
            .expect("checked len > 1 before popping"))
    }

    /// Replaces the top route with `route`, returning the previous top route.
    ///
    /// Returns [`RouteError::TransitionInProgress`] if an interactive transition is active.
    pub fn replace(&mut self, route: R) -> Result<R, RouteError> {
        if self.active.is_some() {
            return Err(RouteError::TransitionInProgress);
        }
        let top = self
            .entries
            .last_mut()
            .expect("NavigationStack invariant violated: stack is never empty");
        Ok(std::mem::replace(top, route))
    }

    /// Pops all routes above the root, returning the popped routes in pop order (top first).
    ///
    /// Returns an empty `Vec` if already at root. Returns [`RouteError::TransitionInProgress`]
    /// if an interactive transition is active.
    pub fn pop_to_root(&mut self) -> Result<Vec<R>, RouteError> {
        if self.active.is_some() {
            return Err(RouteError::TransitionInProgress);
        }
        let mut popped = Vec::with_capacity(self.entries.len().saturating_sub(1));
        while self.entries.len() > 1 {
            if let Some(route) = self.entries.pop() {
                popped.push(route);
            }
        }
        Ok(popped)
    }

    /// Starts an interactive pop transaction for the current top route.
    ///
    /// Requires `depth() >= 2` and no currently active transition. The stack entries remain
    /// intact until [`Self::commit`] is called.
    pub fn begin_interactive_pop(&mut self) -> Result<TransitionId, RouteError> {
        let id = TransitionId(self.next_transition_id);
        let next = self
            .next_transition_id
            .checked_add(1)
            .ok_or(RouteError::TransitionIdOverflow)?;
        self.begin_interactive_pop_with_id(id)?;
        self.next_transition_id = next;
        Ok(id)
    }

    /// Starts an interactive pop transaction using an externally allocated router-wide
    /// [`TransitionId`] so multi-tab containers never suffer cross-tab ID collisions.
    pub(crate) fn begin_interactive_pop_with_id(
        &mut self,
        id: TransitionId,
    ) -> Result<(), RouteError> {
        if self.active.is_some() {
            return Err(RouteError::TransitionInProgress);
        }
        let len = self.entries.len();
        if len < 2 {
            return Err(RouteError::RootCannotPop);
        }
        self.active = Some(InteractiveTransition {
            id,
            from: self.entries[len - 1].clone(),
            to: self.entries[len - 2].clone(),
            progress: 0.0,
        });
        Ok(())
    }

    /// Updates the normalized progress (`0.0..=1.0`) of the active interactive pop transition.
    ///
    /// Rejects unknown/stale `id` with [`RouteError::UnknownTransition`] and invalid progress
    /// values with [`RouteError::InvalidProgress`] without mutating state.
    pub fn update_interactive_pop(
        &mut self,
        id: TransitionId,
        progress: f32,
    ) -> Result<(), RouteError> {
        let Some(active) = self.active.as_mut() else {
            return Err(RouteError::UnknownTransition(id));
        };
        if active.id != id {
            return Err(RouteError::UnknownTransition(id));
        }
        if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
            return Err(RouteError::InvalidProgress(progress));
        }
        active.progress = progress;
        Ok(())
    }

    /// Commits the active interactive pop transition, popping and returning the top route.
    pub fn commit(&mut self, id: TransitionId) -> Result<R, RouteError> {
        match self.active.as_ref() {
            Some(active) if active.id == id => {}
            _ => return Err(RouteError::UnknownTransition(id)),
        }
        self.active = None;
        Ok(self
            .entries
            .pop()
            .expect("interactive pop invariant guarantees depth >= 2"))
    }

    /// Cancels the active interactive pop transition, restoring the stack atomically.
    pub fn cancel(&mut self, id: TransitionId) -> Result<(), RouteError> {
        match self.active.as_ref() {
            Some(active) if active.id == id => {}
            _ => return Err(RouteError::UnknownTransition(id)),
        }
        self.active = None;
        Ok(())
    }
}

/// Multi-tab navigation container maintaining an independent [`NavigationStack`] per tab and
/// router-wide unique [`TransitionId`]s so delayed gesture callbacks can never collide across tabs.
#[derive(Debug, Clone)]
pub struct TabNavigation<T: Eq + Hash + Clone, R: Clone + PartialEq> {
    active_tab: T,
    order: Vec<T>,
    stacks: HashMap<T, NavigationStack<R>>,
    next_transition_id: u64,
    transition_owners: HashMap<TransitionId, T>,
}

impl<T: Eq + Hash + Clone, R: Clone + PartialEq> TabNavigation<T, R> {
    /// Creates a new [`TabNavigation`] with one initial active tab and its root route.
    #[must_use]
    pub fn new(initial_tab: T, root_route: R) -> Self {
        let mut stacks = HashMap::new();
        stacks.insert(initial_tab.clone(), NavigationStack::new(root_route));
        Self {
            active_tab: initial_tab.clone(),
            order: vec![initial_tab],
            stacks,
            next_transition_id: 1,
            transition_owners: HashMap::new(),
        }
    }

    /// Adds a new tab with its own independent root [`NavigationStack`].
    ///
    /// Returns [`RouteError::DuplicateTab`] if `tab` already exists.
    pub fn add_tab(&mut self, tab: T, root_route: R) -> Result<(), RouteError> {
        if self.stacks.contains_key(&tab) {
            return Err(RouteError::DuplicateTab);
        }
        self.order.push(tab.clone());
        self.stacks.insert(tab, NavigationStack::new(root_route));
        Ok(())
    }

    /// Returns the currently selected tab key.
    #[must_use]
    pub fn active_tab(&self) -> &T {
        &self.active_tab
    }

    /// Switches the active tab to `tab`, preserving all tab histories independently.
    ///
    /// Returns [`RouteError::UnknownTab`] if `tab` has not been registered.
    pub fn select_tab(&mut self, tab: &T) -> Result<(), RouteError> {
        if !self.stacks.contains_key(tab) {
            return Err(RouteError::UnknownTab);
        }
        self.active_tab = tab.clone();
        Ok(())
    }

    /// Starts a router-wide uniquely identified interactive pop on the active tab.
    pub fn begin_interactive_pop(&mut self) -> Result<TransitionId, RouteError> {
        let id = TransitionId(self.next_transition_id);
        let next = self
            .next_transition_id
            .checked_add(1)
            .ok_or(RouteError::TransitionIdOverflow)?;
        self.active_stack_mut().begin_interactive_pop_with_id(id)?;
        self.next_transition_id = next;
        self.transition_owners.insert(id, self.active_tab.clone());
        Ok(id)
    }

    /// Updates progress on the active tab's interactive pop transition `id`.
    ///
    /// Rejects `id` if it belongs to a different tab or does not match the active transition.
    pub fn update_interactive_pop(
        &mut self,
        id: TransitionId,
        progress: f32,
    ) -> Result<(), RouteError> {
        if self.transition_owners.get(&id) != Some(&self.active_tab) {
            return Err(RouteError::UnknownTransition(id));
        }
        self.active_stack_mut().update_interactive_pop(id, progress)
    }

    /// Commits the active tab's interactive pop transition `id`.
    ///
    /// Rejects `id` if it belongs to a different tab or does not match the active transition.
    pub fn commit(&mut self, id: TransitionId) -> Result<R, RouteError> {
        if self.transition_owners.get(&id) != Some(&self.active_tab) {
            return Err(RouteError::UnknownTransition(id));
        }
        let popped = self.active_stack_mut().commit(id)?;
        self.transition_owners.remove(&id);
        Ok(popped)
    }

    /// Cancels the active tab's interactive pop transition `id`.
    ///
    /// Rejects `id` if it belongs to a different tab or does not match the active transition.
    pub fn cancel(&mut self, id: TransitionId) -> Result<(), RouteError> {
        if self.transition_owners.get(&id) != Some(&self.active_tab) {
            return Err(RouteError::UnknownTransition(id));
        }
        self.active_stack_mut().cancel(id)?;
        self.transition_owners.remove(&id);
        Ok(())
    }

    /// Returns the ordered list of registered tabs.
    #[must_use]
    pub fn tabs(&self) -> &[T] {
        &self.order
    }

    /// Returns the number of registered tabs.
    #[must_use]
    pub fn tab_count(&self) -> usize {
        self.order.len()
    }

    /// Returns a shared reference to the [`NavigationStack`] for `tab`.
    #[must_use]
    pub fn stack(&self, tab: &T) -> Option<&NavigationStack<R>> {
        self.stacks.get(tab)
    }

    /// Returns a mutable reference to the [`NavigationStack`] for `tab`.
    #[must_use]
    pub fn stack_mut(&mut self, tab: &T) -> Option<&mut NavigationStack<R>> {
        self.stacks.get_mut(tab)
    }

    /// Returns a shared reference to the currently active tab's [`NavigationStack`].
    #[must_use]
    pub fn active_stack(&self) -> &NavigationStack<R> {
        self.stacks
            .get(&self.active_tab)
            .expect("TabNavigation invariant violated: active_tab always exists")
    }

    /// Returns a mutable reference to the currently active tab's [`NavigationStack`].
    #[must_use]
    pub fn active_stack_mut(&mut self) -> &mut NavigationStack<R> {
        self.stacks
            .get_mut(&self.active_tab)
            .expect("TabNavigation invariant violated: active_tab always exists")
    }
}
