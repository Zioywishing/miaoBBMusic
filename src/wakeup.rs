//! Cross-platform rebindable wakeup hub bridging all background async sources
//! to `lim_host::HostWakeup` without polling or `unsafe` code.

#![forbid(unsafe_code)]

use std::sync::{Arc, RwLock};

use lim_host::HostWakeup;

/// Shared, cheaply cloneable wakeup forwarder updated whenever the host attaches
/// or rebinds a view generation via [`lim_host::HostApp::on_wakeup_attached`].
///
/// Distributed across all 7 asynchronous sources (`UiSender`, `Images`, `Playback`,
/// `Tracks`, `Queue`, `LiveChat`, and `Controllers`) so completions immediately wake
/// an idle UI owner thread and stale view generations automatically become no-ops.
#[derive(Clone, Default)]
pub struct WakeupHub {
    inner: Arc<RwLock<Option<HostWakeup>>>,
}

impl std::fmt::Debug for WakeupHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let attached = self
            .inner
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(HostWakeup::is_alive);
        f.debug_struct("WakeupHub")
            .field("attached_alive", &attached)
            .finish()
    }
}

impl WakeupHub {
    /// Creates an unattached [`WakeupHub`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds (or rebinds) the active generation-scoped [`HostWakeup`] handle.
    pub fn attach(&self, wakeup: HostWakeup) {
        *self.inner.write().unwrap_or_else(|p| p.into_inner()) = Some(wakeup);
    }

    /// Detaches the current wakeup handle during teardown.
    pub fn detach(&self) {
        *self.inner.write().unwrap_or_else(|p| p.into_inner()) = None;
    }

    /// Signals the attached host wakeup handle outside of any internal lock.
    ///
    /// Returns `true` if a live host generation accepted the signal.
    pub fn wake(&self) -> bool {
        let handle = self
            .inner
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        handle.is_some_and(|wakeup| wakeup.wake())
    }

    /// Produces a type-erased callback suitable for worker subsystems expecting
    /// `Arc<dyn Fn() + Send + Sync>`.
    #[must_use]
    pub fn notifier(&self) -> Arc<dyn Fn() + Send + Sync> {
        let hub = self.clone();
        Arc::new(move || {
            let _ = hub.wake();
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use lim_host::{HostWakeupController, ViewToken};
    use lim_ui_core::ViewportId;

    use super::*;

    #[test]
    fn rebind_and_detach_follow_view_generation_without_lost_wakes() {
        let hub = WakeupHub::new();
        assert!(!hub.wake());

        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = Arc::clone(&count);
        let mut ctrl = HostWakeupController::new(
            ViewToken::new(ViewportId(0), 1),
            Some(Arc::new(move || {
                count_clone.fetch_add(1, Ordering::Relaxed);
            })),
        );

        let notify = hub.notifier();
        hub.attach(ctrl.handle());
        notify();
        notify();
        assert_eq!(count.load(Ordering::Relaxed), 1);

        let gen2 = ctrl.rebind(ViewToken::new(ViewportId(0), 2));
        // Old handle is now stale before reattach.
        assert!(!hub.wake());
        hub.attach(gen2);
        notify();
        assert_eq!(count.load(Ordering::Relaxed), 2);

        hub.detach();
        assert!(!hub.wake());
    }
}
