//! Native system haptics primitive for LIM (`NSHapticFeedbackManager` / Android / Web Vibration).
//!
//! Provides a minimal, zero-subprocess haptic feedback abstraction with:
//! - [`HapticFeedback`] and [`HapticError`] core types (Blueprint §9.1).
//! - [`HapticsBackend`] trait for pluggable platform and test implementations.
//! - [`PlatformHaptics`] backed by AppKit `NSHapticFeedbackManager` on macOS and native shell
//!   hooks on Android (`View.performHapticFeedback`) and Web (Vibration API).
//! - [`MemoryHaptics`] for deterministic test recording.
//! - [`contract_tests`] for shared behavioral verification.

use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(target_os = "macos")]
mod macos;

/// Semantic haptic feedback patterns (Blueprint §9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HapticFeedback {
    /// Subtle selection / alignment detent.
    Selection,
    /// Light physical impact cue.
    LightImpact,
    /// Medium physical impact cue.
    MediumImpact,
    /// Heavy physical impact cue.
    HeavyImpact,
}

impl HapticFeedback {
    /// All defined haptic feedback variants in canonical order.
    pub const ALL: [Self; 4] = [
        Self::Selection,
        Self::LightImpact,
        Self::MediumImpact,
        Self::HeavyImpact,
    ];
}

/// Errors returned by haptic feedback operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HapticError {
    /// The platform or device does not support the requested feedback pattern.
    Unsupported(&'static str),
    /// The platform haptics subsystem is temporarily unavailable or failed.
    Unavailable(String),
}

impl fmt::Display for HapticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(reason) => write!(f, "haptic feedback unsupported: {reason}"),
            Self::Unavailable(reason) => write!(f, "haptic feedback unavailable: {reason}"),
        }
    }
}

impl std::error::Error for HapticError {}

/// Minimal synchronous backend trait for triggering haptic feedback.
pub trait HapticsBackend {
    /// Triggers the specified haptic feedback pattern.
    fn perform(&mut self, feedback: HapticFeedback) -> Result<(), HapticError>;
}

/// Deterministic in-memory haptics backend that records all performed feedback patterns.
#[derive(Debug, Default, Clone)]
pub struct MemoryHaptics {
    events: Vec<HapticFeedback>,
    unsupported: Vec<HapticFeedback>,
}

impl MemoryHaptics {
    /// Creates an empty in-memory haptics recorder supporting all feedback patterns.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `feedback` as unsupported so [`HapticsBackend::perform`] returns
    /// [`HapticError::Unsupported`] for that variant (e.g. simulating Web Vibration limitations).
    pub fn set_unsupported(&mut self, feedback: HapticFeedback) {
        if !self.unsupported.contains(&feedback) {
            self.unsupported.push(feedback);
        }
    }

    /// Returns the ordered sequence of successfully performed feedback events.
    #[must_use]
    pub fn recorded(&self) -> &[HapticFeedback] {
        &self.events
    }

    /// Clears the recorded event log.
    pub fn clear(&mut self) {
        self.events.clear();
    }
}

impl HapticsBackend for MemoryHaptics {
    fn perform(&mut self, feedback: HapticFeedback) -> Result<(), HapticError> {
        if self.unsupported.contains(&feedback) {
            return Err(HapticError::Unsupported(
                "haptic feedback pattern marked unsupported in MemoryHaptics",
            ));
        }
        self.events.push(feedback);
        Ok(())
    }
}

/// Hookable callback registered by Android (`View.performHapticFeedback`) or Web (Vibration API)
/// native shells to execute haptic feedback without FFI/ABI bloat.
#[derive(Clone)]
pub struct HapticsBridge {
    performer: Arc<dyn Fn(HapticFeedback) -> Result<(), HapticError> + Send + Sync>,
}

impl fmt::Debug for HapticsBridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HapticsBridge").finish_non_exhaustive()
    }
}

impl HapticsBridge {
    /// Creates a new hookable haptics bridge from a native shell callback.
    #[must_use]
    pub fn new<F>(performer: F) -> Self
    where
        F: Fn(HapticFeedback) -> Result<(), HapticError> + Send + Sync + 'static,
    {
        Self {
            performer: Arc::new(performer),
        }
    }
}

impl HapticsBackend for HapticsBridge {
    fn perform(&mut self, feedback: HapticFeedback) -> Result<(), HapticError> {
        (self.performer)(feedback)
    }
}

fn global_bridge_slot() -> &'static Mutex<Option<HapticsBridge>> {
    static BRIDGE: OnceLock<Mutex<Option<HapticsBridge>>> = OnceLock::new();
    BRIDGE.get_or_init(|| Mutex::new(None))
}

/// Registers the native shell haptics bridge (Android `View.performHapticFeedback` or Web
/// Vibration API). Passing `None` clears the registered bridge.
pub fn set_native_haptics_bridge(bridge: Option<HapticsBridge>) {
    let mut guard = global_bridge_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = bridge;
}

/// Returns a clone of the currently registered native shell haptics bridge, if any.
#[must_use]
pub fn native_haptics_bridge() -> Option<HapticsBridge> {
    let guard = global_bridge_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.clone()
}

/// Native platform haptics implementation.
///
/// - **macOS**: uses AppKit `NSHapticFeedbackManager::defaultPerformer()` via `objc2-app-kit`.
/// - **Android**: delegates to the registered [`HapticsBridge`] (`View.performHapticFeedback`).
/// - **Web (Emscripten)**: delegates to the registered [`HapticsBridge`] (Vibration API; returns
///   [`HapticError::Unsupported`] when no bridge is registered or the pattern cannot be expressed).
/// - **Other targets**: returns [`HapticError::Unsupported`].
#[derive(Debug, Default)]
pub struct PlatformHaptics {
    #[cfg(target_os = "macos")]
    inner: macos::MacOsHaptics,
    #[cfg(any(target_os = "android", target_os = "emscripten"))]
    bridge: Option<HapticsBridge>,
}

impl PlatformHaptics {
    /// Creates a handle to the native system haptics performer.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                inner: macos::MacOsHaptics::new(),
            }
        }
        #[cfg(any(target_os = "android", target_os = "emscripten"))]
        {
            Self { bridge: None }
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "emscripten")))]
        {
            Self {}
        }
    }

    /// Creates a `PlatformHaptics` bound to an explicit native shell [`HapticsBridge`].
    #[cfg(any(target_os = "android", target_os = "emscripten"))]
    #[must_use]
    pub fn with_bridge(bridge: HapticsBridge) -> Self {
        Self {
            bridge: Some(bridge),
        }
    }
}

impl HapticsBackend for PlatformHaptics {
    fn perform(&mut self, feedback: HapticFeedback) -> Result<(), HapticError> {
        #[cfg(target_os = "macos")]
        {
            self.inner.perform(feedback)
        }
        #[cfg(target_os = "android")]
        {
            if let Some(bridge) = &mut self.bridge {
                return bridge.perform(feedback);
            }
            if let Some(mut bridge) = native_haptics_bridge() {
                return bridge.perform(feedback);
            }
            Err(HapticError::Unavailable(
                "native Android haptics bridge not registered by platform shell".to_string(),
            ))
        }
        #[cfg(target_os = "emscripten")]
        {
            if let Some(bridge) = &mut self.bridge {
                return bridge.perform(feedback);
            }
            if let Some(mut bridge) = native_haptics_bridge() {
                return bridge.perform(feedback);
            }
            Err(HapticError::Unsupported(
                "Web Vibration haptics bridge not registered or unsupported in this browser",
            ))
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "emscripten")))]
        {
            let _ = feedback;
            Err(HapticError::Unsupported(
                "native haptics backend not implemented for this target",
            ))
        }
    }
}

/// Triggers haptic feedback on the native platform performer (Blueprint §9.1 entrypoint).
pub fn perform(feedback: HapticFeedback) -> Result<(), HapticError> {
    let mut haptics = PlatformHaptics::new();
    haptics.perform(feedback)
}

/// Shared behavioral contract tests for any [`HapticsBackend`] implementation.
pub mod contract_tests {
    use super::{HapticError, HapticFeedback, HapticsBackend, MemoryHaptics};

    /// Verifies that `backend` handles every [`HapticFeedback`] variant cleanly without panicking,
    /// returning either `Ok(())` or a non-empty [`HapticError`].
    ///
    /// # Panics
    ///
    /// Panics if a backend returns an empty error message.
    pub fn verify_haptics_contract<B: HapticsBackend>(backend: &mut B) {
        for feedback in HapticFeedback::ALL {
            match backend.perform(feedback) {
                Ok(()) => {}
                Err(HapticError::Unsupported(reason)) => {
                    assert!(
                        !reason.is_empty(),
                        "Unsupported error reason must be non-empty"
                    );
                }
                Err(HapticError::Unavailable(reason)) => {
                    assert!(
                        !reason.is_empty(),
                        "Unavailable error reason must be non-empty"
                    );
                }
            }
        }
    }

    /// Verifies ordered recording, clearing, and unsupported-pattern error reporting on
    /// [`MemoryHaptics`].
    ///
    /// # Panics
    ///
    /// Panics if any contract assertion fails.
    pub fn verify_memory_haptics_contract() {
        let mut haptics = MemoryHaptics::new();
        for feedback in HapticFeedback::ALL {
            haptics
                .perform(feedback)
                .expect("MemoryHaptics should accept all patterns by default");
        }
        assert_eq!(haptics.recorded(), &HapticFeedback::ALL);

        haptics.clear();
        assert!(haptics.recorded().is_empty());

        haptics.set_unsupported(HapticFeedback::HeavyImpact);
        assert!(matches!(
            haptics.perform(HapticFeedback::HeavyImpact),
            Err(HapticError::Unsupported(_))
        ));
        assert!(
            haptics.recorded().is_empty(),
            "failed perform must not be recorded"
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn memory_haptics_passes_contract() {
        let mut haptics = MemoryHaptics::new();
        contract_tests::verify_haptics_contract(&mut haptics);
        assert_eq!(haptics.recorded(), &HapticFeedback::ALL);
        contract_tests::verify_memory_haptics_contract();
    }

    #[test]
    fn bridge_records_supported_and_rejects_unsupported() {
        let log: Arc<Mutex<Vec<HapticFeedback>>> = Arc::new(Mutex::new(Vec::new()));
        let log_clone = Arc::clone(&log);
        let mut bridge = HapticsBridge::new(move |feedback| match feedback {
            HapticFeedback::Selection => Err(HapticError::Unsupported(
                "web vibration API cannot synthesize subtle selection detents",
            )),
            other => {
                log_clone.lock().unwrap().push(other);
                Ok(())
            }
        });
        contract_tests::verify_haptics_contract(&mut bridge);
        assert_eq!(
            *log.lock().unwrap(),
            vec![
                HapticFeedback::LightImpact,
                HapticFeedback::MediumImpact,
                HapticFeedback::HeavyImpact,
            ]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_platform_haptics_passes_contract() {
        let mut platform = PlatformHaptics::new();
        contract_tests::verify_haptics_contract(&mut platform);
    }
}
