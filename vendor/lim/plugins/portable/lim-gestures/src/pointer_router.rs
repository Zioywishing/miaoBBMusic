use std::collections::HashMap;

use slotmap::{SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::{GestureError, PointerId, RecognizerId};

new_key_type! {
    /// Generational handle identifying a route registered with a [`PointerRouter`].
    pub struct RouteId;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AttachedRoute {
    id: RouteId,
    added_seq: u64,
}

#[derive(Debug, Default)]
struct PointerSlot {
    routes: SmallVec<[AttachedRoute; 8]>,
    next_seq: u64,
}

/// Per-pointer ordered route registry with Flutter-compatible mutation semantics during dispatch.
///
/// Dispatch invariants:
/// - Routes removed via [`Self::remove_route`], [`Self::clear_pointer`], or [`Self::destroy_route`]
///   during [`Self::dispatch`] take effect **immediately** (they will not be invoked during the
///   remainder of the current dispatch).
/// - Routes added via [`Self::add_route`] during [`Self::dispatch`] (including re-adding a route
///   that was just removed) take effect starting on the **next** dispatch.
#[derive(Debug, Default)]
pub struct PointerRouter {
    routes: SlotMap<RouteId, Option<RecognizerId>>,
    pointers: HashMap<PointerId, PointerSlot>,
}

impl PointerRouter {
    /// Creates an empty [`PointerRouter`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a new generational [`RouteId`] without an associated recognizer.
    pub fn create_route(&mut self) -> RouteId {
        self.routes.insert(None)
    }

    /// Allocates a new generational [`RouteId`] tagged with a [`RecognizerId`].
    pub fn create_route_for(&mut self, recognizer: RecognizerId) -> RouteId {
        self.routes.insert(Some(recognizer))
    }

    /// Returns the [`RecognizerId`] associated with `route`, if any.
    #[must_use]
    pub fn recognizer_of(&self, route: RouteId) -> Option<RecognizerId> {
        self.routes.get(route).copied().flatten()
    }

    /// Returns `true` if `route` is currently alive (not destroyed).
    #[must_use]
    pub fn contains_route(&self, route: RouteId) -> bool {
        self.routes.contains_key(route)
    }

    /// Destroys `route` permanently and detaches it from every pointer immediately.
    ///
    /// Returns [`GestureError::InvalidRoute`] if `route` does not exist or was already destroyed.
    pub fn destroy_route(&mut self, route: RouteId) -> Result<(), GestureError> {
        if self.routes.remove(route).is_none() {
            return Err(GestureError::InvalidRoute);
        }
        self.pointers.retain(|_, slot| {
            slot.routes.retain(|entry| entry.id != route);
            !slot.routes.is_empty()
        });
        Ok(())
    }

    /// Attaches `route` to `pointer` in registration order.
    ///
    /// If called while dispatching `pointer`, the route becomes active starting on the **next**
    /// dispatch call. Returns [`GestureError::InvalidRoute`] if `route` is unknown/destroyed or
    /// [`GestureError::DuplicateRoute`] if `route` is already attached to `pointer`.
    pub fn add_route(&mut self, pointer: PointerId, route: RouteId) -> Result<(), GestureError> {
        if !self.routes.contains_key(route) {
            return Err(GestureError::InvalidRoute);
        }
        let slot = self.pointers.entry(pointer).or_default();
        if slot.routes.iter().any(|entry| entry.id == route) {
            return Err(GestureError::DuplicateRoute);
        }
        let seq = slot.next_seq;
        slot.next_seq = slot.next_seq.wrapping_add(1);
        slot.routes.push(AttachedRoute {
            id: route,
            added_seq: seq,
        });
        Ok(())
    }

    /// Detaches `route` from `pointer`.
    ///
    /// If called while dispatching `pointer`, removal takes effect **immediately** for the
    /// remaining routes in the current dispatch. Returns [`GestureError::InvalidRoute`] if
    /// `route` is not currently attached to `pointer`.
    pub fn remove_route(&mut self, pointer: PointerId, route: RouteId) -> Result<(), GestureError> {
        let Some(slot) = self.pointers.get_mut(&pointer) else {
            return Err(GestureError::InvalidRoute);
        };
        let Some(pos) = slot.routes.iter().position(|entry| entry.id == route) else {
            return Err(GestureError::InvalidRoute);
        };
        slot.routes.remove(pos);
        if slot.routes.is_empty() {
            self.pointers.remove(&pointer);
        }
        Ok(())
    }

    /// Detaches all routes from `pointer`.
    ///
    /// If called while dispatching `pointer`, all remaining routes in the current dispatch are
    /// skipped immediately.
    pub fn clear_pointer(&mut self, pointer: PointerId) {
        self.pointers.remove(&pointer);
    }

    /// Returns the currently attached routes for `pointer` in dispatch order.
    #[must_use]
    pub fn routes_for(&self, pointer: PointerId) -> SmallVec<[RouteId; 8]> {
        match self.pointers.get(&pointer) {
            Some(slot) => slot.routes.iter().map(|entry| entry.id).collect(),
            None => SmallVec::new(),
        }
    }

    /// Dispatches an event for `pointer` to all routes attached at the moment `dispatch` begins.
    ///
    /// - Routes removed during dispatch are skipped immediately.
    /// - Routes added during dispatch (including re-adding a removed route) are NOT invoked
    ///   during this call and take effect on the next `dispatch`.
    pub fn dispatch<F>(&mut self, pointer: PointerId, mut f: F)
    where
        F: FnMut(&mut Self, RouteId),
    {
        let snapshot: SmallVec<[AttachedRoute; 8]> = match self.pointers.get(&pointer) {
            Some(slot) => slot.routes.clone(),
            None => return,
        };

        for entry in snapshot {
            let still_active = self.routes.contains_key(entry.id)
                && self
                    .pointers
                    .get(&pointer)
                    .is_some_and(|slot| slot.routes.contains(&entry));
            if still_active {
                f(self, entry.id);
            }
        }
    }
}
