//! Android platform accessibility bridge for LIM backed directly by `accesskit_android`.
//!
//! Strictly follows LIM's platform-plugin separation (`AGENTS.md` §3):
//! - Unidirectionally depends on `lim-a11y` and (on `target_os = "android"`) `accesskit_android`.
//! - Exposes Android `AccessibilityNodeProvider` & TalkBack hover/action constants across all
//!   hosts so contract tests run everywhere, while the JNI `AndroidA11yBridge` compiles natively
//!   on `aarch64-linux-android` with zero `.dex` injection overhead.

#[cfg(target_os = "android")]
mod android_bridge;

#[cfg(target_os = "android")]
pub use android_bridge::AndroidA11yBridge;

pub use lim_a11y;

/// Android `AccessibilityNodeProvider.HOST_VIEW_ID` (`-1`).
pub const HOST_VIEW_ID: i32 = -1;

/// Android `AccessibilityNodeInfo.FOCUS_INPUT` (`1`).
pub const FOCUS_INPUT: i32 = 1;

/// Android `AccessibilityNodeInfo.FOCUS_ACCESSIBILITY` (`2`).
pub const FOCUS_ACCESSIBILITY: i32 = 2;

/// Android `MotionEvent.ACTION_HOVER_MOVE` (`7`).
pub const MOTION_ACTION_HOVER_MOVE: i32 = 7;

/// Android `MotionEvent.ACTION_HOVER_ENTER` (`9`).
pub const MOTION_ACTION_HOVER_ENTER: i32 = 9;

/// Android `MotionEvent.ACTION_HOVER_EXIT` (`10`).
pub const MOTION_ACTION_HOVER_EXIT: i32 = 10;

/// Returns `true` if `action` is an Android touch-exploration hover event routed to
/// `accesskit_android::Adapter::on_hover_event`.
#[inline]
#[must_use]
pub const fn is_hover_motion_action(action: i32) -> bool {
    matches!(
        action,
        MOTION_ACTION_HOVER_ENTER | MOTION_ACTION_HOVER_MOVE | MOTION_ACTION_HOVER_EXIT
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_accessibility_constants_match_sdk_contract() {
        assert_eq!(HOST_VIEW_ID, -1);
        assert_eq!(FOCUS_INPUT, 1);
        assert_eq!(FOCUS_ACCESSIBILITY, 2);
        assert!(is_hover_motion_action(MOTION_ACTION_HOVER_ENTER));
        assert!(is_hover_motion_action(MOTION_ACTION_HOVER_MOVE));
        assert!(is_hover_motion_action(MOTION_ACTION_HOVER_EXIT));
        assert!(!is_hover_motion_action(0)); // ACTION_DOWN
    }
}
