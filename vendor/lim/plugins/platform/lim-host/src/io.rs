//! Single-authority per-view host I/O state: authoritative [`ImeSession`], pending
//! [`HostImeCommand`] queue, native pointer [`HostCursor`], and native OS text context menu
//! token/command management.

#![forbid(unsafe_code)]

use std::collections::VecDeque;

use lim_input::{
    ImeCloseReason, ImeConfig, ImeConnectionId, ImeGeometry, ImeSession, ImeState, InputError,
    InputRect, InputViewToken,
};

use crate::codec::{serialize_ime_commands_json, serialize_text_menu_commands_json};
use crate::types::{
    HostCursor, HostError, HostImeCommand, HostTextMenuCommand, HostWindowCommand, OrientationLock,
    TextMenuActions, TextMenuRequest, TextMenuToken, ViewMetrics, WindowCommandOutcome,
    WindowStateSnapshot,
};

/// Per-view authoritative host I/O controller owning the single [`ImeSession`], view-scoped
/// [`ViewMetrics`] snapshot, window/power/orientation commands, back-navigation ownership flag,
/// native cursor state, and native text context menu presentation state.
///
/// Both Rust host event handlers and script adapters (via `Rc<RefCell<HostIo>>`) mutate this same
/// instance directly so [`ImeConnectionId`] and [`TextMenuToken`] allocation always have a single
/// source of truth with zero shadow counters.
#[derive(Debug)]
pub struct HostIo {
    ime_session: ImeSession,
    ime_geometry: Option<ImeGeometry>,
    pending_ime_commands: Vec<HostImeCommand>,
    cursor: HostCursor,
    next_text_menu_token: u64,
    active_text_menu_token: u64,
    pending_text_menu_commands: Vec<HostTextMenuCommand>,
    metrics: Option<ViewMetrics>,
    window_state: WindowStateSnapshot,
    next_window_request_id: u64,
    pending_window_commands: Vec<HostWindowCommand>,
    window_outcomes: VecDeque<WindowCommandOutcome>,
    owns_back_navigation: bool,
}

impl HostIo {
    /// Creates a new [`HostIo`] bound to `view_token`.
    #[must_use]
    pub fn new(view_token: InputViewToken) -> Self {
        Self {
            ime_session: ImeSession::new(view_token),
            ime_geometry: None,
            pending_ime_commands: Vec::new(),
            cursor: HostCursor::Default,
            next_text_menu_token: 1,
            active_text_menu_token: 0,
            pending_text_menu_commands: Vec::new(),
            metrics: None,
            window_state: WindowStateSnapshot::default(),
            next_window_request_id: 1,
            pending_window_commands: Vec::new(),
            window_outcomes: VecDeque::new(),
            owns_back_navigation: false,
        }
    }

    /// Updates the [`InputViewToken`] attached to the underlying [`ImeSession`] when idle.
    pub fn set_view_token(&mut self, token: InputViewToken) {
        if !self.ime_session.is_open() {
            self.ime_session = ImeSession::new(token);
        }
    }

    /// Explicitly invalidates any open IME session and active text menu when the native view is
    /// destroyed and recreated under `new_token`.
    pub fn on_view_recreated(&mut self, new_token: InputViewToken) {
        let _ = self.close_ime(ImeCloseReason::ViewDestroyed);
        self.pending_ime_commands.clear();
        self.active_text_menu_token = 0;
        self.pending_text_menu_commands.clear();
        self.ime_session = ImeSession::new(new_token);
    }

    /// Updates the view-scoped [`ViewMetrics`] snapshot (including `view_padding`, `view_insets`,
    /// `system_gesture_insets`, and `effective_padding`).
    #[inline]
    pub fn set_metrics(&mut self, metrics: ViewMetrics) {
        self.metrics = Some(metrics);
    }

    /// Returns the latest view-scoped [`ViewMetrics`] snapshot, if initialized.
    #[inline]
    #[must_use]
    pub fn metrics(&self) -> Option<ViewMetrics> {
        self.metrics
    }

    /// Returns the latest requested vs actual [`WindowStateSnapshot`].
    #[inline]
    #[must_use]
    pub fn window_state(&self) -> WindowStateSnapshot {
        self.window_state
    }

    /// Applies an authoritative actual window state update from the platform host.
    pub fn apply_window_state(&mut self, state: WindowStateSnapshot) {
        self.window_state.fullscreen_actual = state.fullscreen_actual;
        self.window_state.keep_awake_actual = state.keep_awake_actual;
        self.window_state.orientation_actual = state.orientation_actual;
    }

    /// Queues an asynchronous [`HostWindowCommand::SetFullscreen`] and returns its `request_id`.
    pub fn request_fullscreen(&mut self, enabled: bool) -> u64 {
        let id = self.next_window_request_id;
        self.next_window_request_id = id.wrapping_add(1).max(1);
        self.window_state.fullscreen_requested = enabled;
        self.pending_window_commands
            .push(HostWindowCommand::SetFullscreen {
                request_id: id,
                enabled,
            });
        id
    }

    /// Queues an asynchronous [`HostWindowCommand::SetKeepAwake`] and returns its `request_id`.
    pub fn request_keep_awake(&mut self, enabled: bool) -> u64 {
        let id = self.next_window_request_id;
        self.next_window_request_id = id.wrapping_add(1).max(1);
        self.window_state.keep_awake_requested = enabled;
        self.pending_window_commands
            .push(HostWindowCommand::SetKeepAwake {
                request_id: id,
                enabled,
            });
        id
    }

    /// Queues an asynchronous [`HostWindowCommand::SetOrientation`] and returns its `request_id`.
    pub fn request_orientation(&mut self, lock: OrientationLock) -> u64 {
        let id = self.next_window_request_id;
        self.next_window_request_id = id.wrapping_add(1).max(1);
        self.window_state.orientation_requested = lock;
        self.pending_window_commands
            .push(HostWindowCommand::SetOrientation {
                request_id: id,
                lock,
            });
        id
    }

    /// Drains all pending [`HostWindowCommand`]s in FIFO order.
    pub fn take_window_commands(&mut self) -> Vec<HostWindowCommand> {
        std::mem::take(&mut self.pending_window_commands)
    }

    /// Records a platform-reported [`WindowCommandOutcome`] for script or native polling.
    pub fn push_window_outcome(&mut self, outcome: WindowCommandOutcome) {
        if self.window_outcomes.len() >= 128 {
            self.window_outcomes.pop_front();
        }
        self.window_outcomes.push_back(outcome);
    }

    /// Drains up to `max` recorded [`WindowCommandOutcome`]s.
    pub fn poll_window_outcomes(&mut self, max: usize) -> Vec<WindowCommandOutcome> {
        let n = max.min(self.window_outcomes.len());
        self.window_outcomes.drain(..n).collect()
    }

    /// Publishes whether the application currently owns platform back navigation (e.g. non-root
    /// router stack or active modal).
    #[inline]
    pub fn set_owns_back_navigation(&mut self, owns: bool) {
        self.owns_back_navigation = owns;
    }

    /// Returns whether the application currently owns platform back navigation.
    #[inline]
    #[must_use]
    pub fn owns_back_navigation(&self) -> bool {
        self.owns_back_navigation
    }

    /// Read-only access to the authoritative [`ImeSession`].
    #[inline]
    #[must_use]
    pub fn ime_session(&self) -> &ImeSession {
        &self.ime_session
    }

    /// Mutable access to the authoritative [`ImeSession`] (e.g. for platform editable/textarea
    /// reconciliation).
    #[inline]
    pub fn ime_session_mut(&mut self) -> &mut ImeSession {
        &mut self.ime_session
    }

    /// Returns the currently active generational [`ImeConnectionId`], if an IME session is open.
    #[inline]
    #[must_use]
    pub fn active_ime_connection(&self) -> Option<ImeConnectionId> {
        self.ime_session.active_connection()
    }

    /// Returns `true` when an IME session is currently open.
    #[inline]
    #[must_use]
    pub fn is_ime_open(&self) -> bool {
        self.ime_session.is_open()
    }

    /// Returns the last validated [`ImeGeometry`], if reported.
    #[inline]
    #[must_use]
    pub fn ime_geometry(&self) -> Option<ImeGeometry> {
        self.ime_geometry
    }

    /// Opens (or supersedes) the authoritative [`ImeSession`] and queues a matching
    /// [`HostImeCommand::Open`].
    ///
    /// Returns the exact generational [`ImeConnectionId`] assigned by [`ImeSession::open`].
    pub fn open_ime(
        &mut self,
        config: ImeConfig,
        state: ImeState,
        geometry: Option<ImeGeometry>,
    ) -> Result<ImeConnectionId, InputError> {
        let effective_geom = geometry.or(self.ime_geometry);
        let conn = self.ime_session.open(config, state.clone())?;
        if let Some(geom) = effective_geom {
            let _ = self.ime_session.set_geometry(conn, geom);
            self.ime_geometry = Some(geom);
        }
        self.pending_ime_commands.push(HostImeCommand::Open {
            connection: conn,
            config,
            state,
            geometry: effective_geom,
        });
        Ok(conn)
    }

    /// Synchronizes authoritative editing `state` into the active [`ImeSession`] mirror and queues
    /// [`HostImeCommand::SetState`] only when `state` actually differs from the current mirror
    /// (zero echo).
    ///
    /// Returns `Ok(true)` if the mirror changed and a command was queued, `Ok(false)` when no
    /// session is open or `state` matched the existing mirror.
    pub fn sync_ime_state(&mut self, state: ImeState) -> Result<bool, InputError> {
        state.validate()?;
        let Some(conn) = self.ime_session.active_connection() else {
            return Ok(false);
        };
        if self.ime_session.state() == Some(&state) {
            return Ok(false);
        }
        self.ime_session.set_state(conn, state.clone())?;
        self.pending_ime_commands.push(HostImeCommand::SetState {
            connection: conn,
            state,
        });
        Ok(true)
    }

    /// Updates the authoritative [`ImeSession`] mirror directly without queuing a
    /// [`HostImeCommand::SetState`] (used when reconciling platform-originated `ImeEvent::StateChanged`
    /// back into the local mirror without echoing).
    pub fn update_ime_mirror_silent(&mut self, state: ImeState) {
        if let Some(conn) = self.ime_session.active_connection() {
            let _ = self.ime_session.set_state(conn, state);
        }
    }

    /// Appends a [`HostImeCommand::SetState`] for an already-applied `ImeSession` state transition
    /// (e.g. `ime_session_mut().apply_insert_text(...)`).
    pub fn push_ime_set_state_command(&mut self, connection: ImeConnectionId, state: ImeState) {
        self.pending_ime_commands
            .push(HostImeCommand::SetState { connection, state });
    }

    /// Updates caret/composing geometry with deduplication, syncing into the active [`ImeSession`]
    /// and queuing [`HostImeCommand::SetGeometry`] when open.
    ///
    /// Returns `Ok(true)` if geometry changed.
    pub fn set_ime_geometry(&mut self, geometry: ImeGeometry) -> Result<bool, InputError> {
        geometry.candidate_anchor_in_view()?;
        if self.ime_geometry == Some(geometry) {
            return Ok(false);
        }
        self.ime_geometry = Some(geometry);
        if let Some(conn) = self.ime_session.active_connection()
            && self.ime_session.set_geometry(conn, geometry).is_ok()
        {
            // Hydrate any undrained `Open` for the same connection that was queued without initial
            // geometry so platform IME bridges receive the real caret anchor on open.
            for cmd in self.pending_ime_commands.iter_mut().rev() {
                if let HostImeCommand::Open {
                    connection,
                    geometry: open_geom,
                    ..
                } = cmd
                    && *connection == conn
                {
                    if open_geom.is_none() {
                        *open_geom = Some(geometry);
                    }
                    break;
                }
            }
            self.pending_ime_commands.push(HostImeCommand::SetGeometry {
                connection: conn,
                geometry,
            });
        }
        Ok(true)
    }

    /// Closes the active [`ImeSession`] (if any), clears cached geometry, resets `IBeam` cursor to
    /// `Default`, and queues [`HostImeCommand::Close`] only when `reason == ImeCloseReason::AppClosed`.
    pub fn close_ime(&mut self, reason: ImeCloseReason) -> Option<ImeConnectionId> {
        let conn = self.ime_session.active_connection();
        if conn.is_some() {
            let _ = self.ime_session.close(reason);
        }
        self.ime_geometry = None;
        if self.cursor == HostCursor::IBeam {
            self.cursor = HostCursor::Default;
        }
        if let Some(c) = conn
            && reason == ImeCloseReason::AppClosed
        {
            self.pending_ime_commands
                .push(HostImeCommand::Close { connection: c });
        }
        conn
    }

    /// Removes any queued [`HostImeCommand::Close`] matching `connection` (used to avoid echoing
    /// `Close` back to the platform when a platform-initiated dismissal triggers a UI blur handler).
    pub fn suppress_close_echo(&mut self, connection: ImeConnectionId) {
        self.pending_ime_commands.retain(|cmd| {
            !matches!(cmd, HostImeCommand::Close { connection: c } if *c == connection)
        });
    }

    /// Clears any pending IME commands without closing the session.
    pub fn clear_pending_ime_commands(&mut self) {
        self.pending_ime_commands.clear();
    }

    /// Drains all pending [`HostImeCommand`]s in FIFO order.
    pub fn take_ime_commands(&mut self) -> Vec<HostImeCommand> {
        std::mem::take(&mut self.pending_ime_commands)
    }

    /// Drains all pending [`HostImeCommand`]s serialized as a compact JSON array, or returns
    /// `None` when empty.
    pub fn drain_ime_commands_json(&mut self) -> Option<String> {
        let cmds = self.take_ime_commands();
        if cmds.is_empty() {
            None
        } else {
            Some(serialize_ime_commands_json(&cmds))
        }
    }

    /// Returns the currently requested [`HostCursor`].
    #[inline]
    #[must_use]
    pub fn cursor(&self) -> HostCursor {
        self.cursor
    }

    /// Sets the requested [`HostCursor`].
    #[inline]
    pub fn set_cursor(&mut self, cursor: HostCursor) {
        self.cursor = cursor;
    }

    /// Returns the active native text context menu token (`0` when closed).
    #[inline]
    #[must_use]
    pub fn active_text_menu_token(&self) -> u64 {
        self.active_text_menu_token
    }

    /// Allocates a new generational [`TextMenuToken`], validates the request, updates the active
    /// menu token, and queues [`HostTextMenuCommand::Show`].
    pub fn show_text_menu(
        &mut self,
        anchor_rect: InputRect,
        selected_text: String,
        editable: bool,
        actions: TextMenuActions,
    ) -> Result<TextMenuToken, HostError> {
        let token = TextMenuToken(self.next_text_menu_token);
        let req = TextMenuRequest {
            token,
            anchor_rect,
            selected_text,
            editable,
            actions,
        };
        req.validate()?;
        self.next_text_menu_token = token.0.wrapping_add(1).max(1);
        self.active_text_menu_token = token.0;
        self.pending_text_menu_commands
            .push(HostTextMenuCommand::Show(req));
        Ok(token)
    }

    /// Updates the anchor rectangle of the currently visible text menu if `token` matches the
    /// active token, queuing [`HostTextMenuCommand::UpdateAnchor`].
    pub fn update_text_menu_anchor(
        &mut self,
        token: TextMenuToken,
        anchor_rect: InputRect,
    ) -> Result<bool, HostError> {
        if token.0 == 0 || token.0 != self.active_text_menu_token {
            return Ok(false);
        }
        if !anchor_rect.is_valid() {
            return Err(HostError::InvalidConfig(
                "TextMenu anchor_rect must be finite with non-negative width and height",
            ));
        }
        self.pending_text_menu_commands
            .push(HostTextMenuCommand::UpdateAnchor { token, anchor_rect });
        Ok(true)
    }

    /// Hides the currently active text menu if `token.0 == 0` (wildcard) or matches the active
    /// token, queuing [`HostTextMenuCommand::Hide`].
    pub fn hide_text_menu(&mut self, token: TextMenuToken) -> bool {
        if self.active_text_menu_token != 0
            && (token.0 == 0 || token.0 == self.active_text_menu_token)
        {
            self.active_text_menu_token = 0;
            self.pending_text_menu_commands
                .push(HostTextMenuCommand::Hide { token });
            return true;
        }
        false
    }

    /// Clears the active text menu token when the platform notifies that `token` was dismissed,
    /// without queuing an echo `Hide` command.
    pub fn on_text_menu_dismissed(&mut self, token: TextMenuToken) {
        if token.0 == 0 || token.0 == self.active_text_menu_token {
            self.active_text_menu_token = 0;
        }
    }

    /// Drains all pending [`HostTextMenuCommand`]s in FIFO order.
    pub fn take_text_menu_commands(&mut self) -> Vec<HostTextMenuCommand> {
        std::mem::take(&mut self.pending_text_menu_commands)
    }

    /// Drains all pending [`HostTextMenuCommand`]s serialized as a compact JSON array (`"[]"` when
    /// empty).
    pub fn drain_text_menu_commands_json(&mut self) -> String {
        let cmds = self.take_text_menu_commands();
        serialize_text_menu_commands_json(&cmds)
    }
}

#[cfg(test)]
mod tests {
    use lim_input::{ImeAction, ImeKind, ImeSelection};

    use super::*;

    #[test]
    fn host_io_single_authority_ime_lifecycle_and_dedup() {
        let mut io = HostIo::new(InputViewToken::new(0, 1));
        assert!(!io.is_ime_open());
        assert_eq!(io.active_ime_connection(), None);
        assert_eq!(io.drain_ime_commands_json(), None);

        let cfg = ImeConfig {
            kind: ImeKind::Text,
            action: ImeAction::Search,
            obscure: false,
            multiline: false,
            autocorrect: true,
        };
        let c1 = io
            .open_ime(cfg, ImeState::from_text_end("hi"), None)
            .expect("open 1");
        assert_eq!(c1, ImeConnectionId(1));
        assert_eq!(io.active_ime_connection(), Some(ImeConnectionId(1)));
        assert_eq!(io.take_ime_commands().len(), 1);

        // Identical state produces zero echo commands.
        assert!(!io.sync_ime_state(ImeState::from_text_end("hi")).unwrap());
        assert!(io.take_ime_commands().is_empty());

        // Real state change queues SetState once.
        let next = ImeState {
            text: "hello".into(),
            selection: Some(ImeSelection::new(0, 5)),
            composing: None,
        };
        assert!(io.sync_ime_state(next).unwrap());
        assert_eq!(io.take_ime_commands().len(), 1);

        // Geometry deduplication.
        let geom = ImeGeometry::new(InputRect::new(10.0, 20.0, 2.0, 18.0));
        assert!(io.set_ime_geometry(geom).unwrap());
        assert!(!io.set_ime_geometry(geom).unwrap());
        assert_eq!(io.take_ime_commands().len(), 1);

        // AppClosed queues Close and resets IBeam cursor.
        io.set_cursor(HostCursor::IBeam);
        assert_eq!(
            io.close_ime(ImeCloseReason::AppClosed),
            Some(ImeConnectionId(1))
        );
        assert_eq!(io.cursor(), HostCursor::Default);
        assert_eq!(
            io.drain_ime_commands_json().as_deref(),
            Some(r#"[{"type":"close","connection":1}]"#)
        );

        // Reopen advances authoritative connection ID monotonically.
        let c2 = io
            .open_ime(cfg, ImeState::from_text_end(String::new()), None)
            .expect("open 2");
        assert_eq!(c2, ImeConnectionId(2));
        let _ = io.take_ime_commands();

        // PlatformDismissed does not emit Close echo.
        assert_eq!(
            io.close_ime(ImeCloseReason::PlatformDismissed),
            Some(ImeConnectionId(2))
        );
        assert!(io.take_ime_commands().is_empty());
    }

    #[test]
    fn host_io_text_menu_tokens_and_commands() {
        let mut io = HostIo::new(InputViewToken::new(0, 1));
        assert_eq!(io.active_text_menu_token(), 0);
        assert_eq!(io.drain_text_menu_commands_json(), "[]");

        let tok = io
            .show_text_menu(
                InputRect::new(10.0, 20.0, 80.0, 24.0),
                "VERRE".into(),
                true,
                TextMenuActions::COPY,
            )
            .expect("show");
        assert_eq!(tok, TextMenuToken(1));
        assert_eq!(io.active_text_menu_token(), 1);

        assert!(
            io.update_text_menu_anchor(tok, InputRect::new(14.0, 24.0, 80.0, 24.0))
                .unwrap()
        );
        assert!(
            !io.update_text_menu_anchor(TextMenuToken(99), InputRect::new(0.0, 0.0, 10.0, 10.0))
                .unwrap()
        );
        assert!(io.hide_text_menu(tok));
        assert!(!io.hide_text_menu(tok));
        assert_eq!(io.active_text_menu_token(), 0);

        let cmds = io.take_text_menu_commands();
        assert_eq!(cmds.len(), 3);
    }
}
