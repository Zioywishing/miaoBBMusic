//! Accessibility focus navigation, scroll-into-view, single-pass action resolution, and
//! zero-recompile focus ring updates.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_a11y::FocusMoveResult;
use lim_a11y::accesskit::{Action as A11yAction, ActionRequest as A11yActionRequest};
use lim_scroll_store::ScrollStore;
use lim_ui_core::NodeId;

use crate::AppInteraction;
use crate::sink::{
    A11yTreeAccess, EngineAccess, InteractionError, InteractionIntent, InteractionSink,
};

impl AppInteraction {
    /// Returns whether the zero-recompile keyboard focus ring is currently visible.
    #[inline]
    #[must_use]
    pub const fn focus_ring_visible(&self) -> bool {
        self.focus_ring_visible
    }

    /// Writes `[x, y, w, h]` directly into the registered focus ring `Slot<[f32; 4]>` in pure
    /// Rust (zero script calls, zero layout, zero render-plan recompile).
    pub(crate) fn set_focus_ring_rect_in_rust<E: EngineAccess>(
        &mut self,
        engine: &E,
        rect: [f32; 4],
    ) {
        self.focus_ring_visible = rect[2] > 0.5 && rect[3] > 0.5;
        let slot = self.registry.borrow().focus_ring_slot();
        if let Some(slot) = slot {
            let _ = engine.with_engine(|eng| eng.set_slot(slot, rect).map(|_| ()));
        }
    }

    /// Hides the keyboard focus ring in O(1) without touching script or layout.
    pub fn hide_focus_ring<E: EngineAccess>(&mut self, engine: &E) {
        if !self.focus_ring_visible {
            return;
        }
        self.focus_ring_target_ak = None;
        self.set_focus_ring_rect_in_rust(engine, [0.0, 0.0, 0.0, 0.0]);
    }

    /// Refreshes the visible keyboard focus ring rect from live `SpatialSnapshot` geometry.
    pub fn refresh_focus_ring<E: EngineAccess, A: A11yTreeAccess>(
        &mut self,
        engine: &E,
        a11y: &A,
    ) {
        if !self.focus_ring_visible {
            return;
        }
        let rect = engine
            .with_engine(|eng| Ok(a11y.with_a11y_tree(|t| t.focused_rect(eng).ok().flatten())))
            .ok()
            .flatten();
        match rect {
            Some(r) => self.set_focus_ring_rect_in_rust(engine, r),
            None => self.hide_focus_ring(engine),
        }
    }

    /// Scrolls the nearest enclosing scroll container in `scrolls` so `target` is inside the visible
    /// viewport using `config.a11y_focus_scroll_padding`.
    pub fn scroll_a11y_node_into_view<E, A, SE>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        target: NodeId,
    ) -> Result<bool, InteractionError<SE>>
    where
        E: EngineAccess<Error = SE>,
        A: A11yTreeAccess,
    {
        let padding = self.config.a11y_focus_scroll_padding;
        let plan = engine
            .with_engine(|eng| {
                Ok(a11y.with_a11y_tree(|t| t.compute_scroll_into_view_delta(eng, target, padding)))
            })
            .map_err(InteractionError::Sink)?
            .map_err(|e| InteractionError::Plugin(e.to_string()))?;
        let Some(plan) = plan else {
            return Ok(false);
        };
        let Some(scroll_id) = scrolls.borrow().find_by_node(plan.scroll_node) else {
            return Ok(false);
        };
        engine
            .with_engine(|eng| {
                let _ = scrolls.borrow_mut().apply_wheel(scroll_id, eng, plan.delta);
                Ok(())
            })
            .map_err(InteractionError::Sink)?;
        Ok(true)
    }

    /// Advances keyboard focus forward (`Tab`) or backward (`Shift+Tab`), respecting modal focus
    /// trapping, scrolling the focused node into view, and updating the focus ring slot in pure
    /// Rust.
    pub fn move_a11y_focus<E, A, SE>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        forward: bool,
    ) -> Result<Option<FocusMoveResult>, InteractionError<SE>>
    where
        E: EngineAccess<Error = SE>,
        A: A11yTreeAccess,
    {
        let moved = engine
            .with_engine(|eng| Ok(a11y.with_a11y_tree_mut(|t| t.move_focus(eng, forward))))
            .map_err(InteractionError::Sink)?
            .map_err(|e| InteractionError::Plugin(e.to_string()))?;
        let Some(mut moved) = moved else {
            self.hide_focus_ring(engine);
            return Ok(None);
        };

        if self.scroll_a11y_node_into_view(engine, scrolls, a11y, moved.node)?
            && let Ok(Ok(Some(updated_rect))) =
                engine.with_engine(|eng| Ok(a11y.with_a11y_tree(|t| t.focused_rect(eng))))
        {
            moved.rect = updated_rect;
        }
        self.focus_ring_target_ak = Some(moved.accesskit_id);
        self.set_focus_ring_rect_in_rust(engine, moved.rect);
        Ok(Some(moved))
    }

    /// Resolves an assistive-technology [`A11yActionRequest`] ONCE against `a11y`, dispatches the
    /// resolved action to `sink`, and applies native focus/scroll fallback when appropriate.
    pub fn on_a11y_action<E, A, S>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        sink: &mut S,
        request: &A11yActionRequest,
    ) -> Result<bool, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        A: A11yTreeAccess,
        S: InteractionSink,
    {
        let resolved = a11y.with_a11y_tree(|t| t.resolve_action(request));
        let Some(resolved) = resolved else {
            return Ok(false);
        };

        let mut handled = sink
            .dispatch(InteractionIntent::A11yAction(&resolved))
            .map_err(InteractionError::Sink)?;

        match resolved.action {
            A11yAction::Focus => {
                a11y.with_a11y_tree_mut(|t| t.set_focus(resolved.node));
                if let Some(node) = resolved.node {
                    let _ = self.scroll_a11y_node_into_view(engine, scrolls, a11y, node);
                }
                self.focus_ring_target_ak = Some(request.target_node);
                if self.focus_ring_visible {
                    self.refresh_focus_ring(engine, a11y);
                }
                handled = true;
            }
            A11yAction::Blur => {
                a11y.with_a11y_tree_mut(|t| t.set_focus(None));
                self.hide_focus_ring(engine);
                handled = true;
            }
            A11yAction::ScrollIntoView => {
                if let Some(node) = resolved.node {
                    let scrolled = self.scroll_a11y_node_into_view(engine, scrolls, a11y, node)?;
                    if scrolled && self.focus_ring_visible {
                        self.refresh_focus_ring(engine, a11y);
                    }
                    handled = true;
                }
            }
            A11yAction::ScrollUp
            | A11yAction::ScrollDown
            | A11yAction::ScrollLeft
            | A11yAction::ScrollRight
                if !handled =>
            {
                if let Some(node) = resolved.node
                    && let Some(scroll_id) = scrolls.borrow().find_by_node(node)
                {
                    let step = self.config.a11y_scroll_step_px;
                    let delta = match resolved.action {
                        A11yAction::ScrollUp => [0.0, -step],
                        A11yAction::ScrollDown => [0.0, step],
                        A11yAction::ScrollLeft => [-step, 0.0],
                        A11yAction::ScrollRight => [step, 0.0],
                        _ => [0.0, 0.0],
                    };
                    let _ = engine.with_engine(|eng| {
                        let _ = scrolls.borrow_mut().apply_wheel(scroll_id, eng, delta);
                        Ok(())
                    });
                    if self.focus_ring_visible {
                        self.refresh_focus_ring(engine, a11y);
                    }
                    handled = true;
                }
            }
            _ => {}
        }

        if self.focus_ring_visible {
            self.refresh_focus_ring(engine, a11y);
        }
        Ok(handled)
    }
}
