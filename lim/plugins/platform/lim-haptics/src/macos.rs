//! Native macOS haptics implementation backed by AppKit `NSHapticFeedbackManager`.

use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
    NSHapticFeedbackPerformer,
};

use crate::{HapticError, HapticFeedback, HapticsBackend};

/// Maps a portable [`HapticFeedback`] to AppKit's [`NSHapticFeedbackPattern`].
#[must_use]
pub(crate) fn map_feedback_pattern(feedback: HapticFeedback) -> NSHapticFeedbackPattern {
    match feedback {
        HapticFeedback::Selection => NSHapticFeedbackPattern::Alignment,
        HapticFeedback::LightImpact => NSHapticFeedbackPattern::Generic,
        HapticFeedback::MediumImpact | HapticFeedback::HeavyImpact => {
            NSHapticFeedbackPattern::LevelChange
        }
    }
}

/// macOS haptics backend delegating to `NSHapticFeedbackManager::defaultPerformer()`.
#[derive(Debug, Default)]
pub(crate) struct MacOsHaptics;

impl MacOsHaptics {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl HapticsBackend for MacOsHaptics {
    fn perform(&mut self, feedback: HapticFeedback) -> Result<(), HapticError> {
        let pattern = map_feedback_pattern(feedback);
        autoreleasepool(|_| {
            // SAFETY: `+[NSHapticFeedbackManager defaultPerformer]` returns AppKit's shared
            // performer singleton, and `performFeedbackPattern:performanceTime:` accepts valid
            // enum constants safely on macOS (becoming a no-op if no Force Touch trackpad is active).
            unsafe {
                let performer = NSHapticFeedbackManager::defaultPerformer();
                performer.performFeedbackPattern_performanceTime(
                    pattern,
                    NSHapticFeedbackPerformanceTime::Default,
                );
            }
        });
        Ok(())
    }
}
