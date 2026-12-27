//! Configurable thresholds and timing parameters for [`crate::AppInteraction`].

#![forbid(unsafe_code)]

use lim_gestures::{DragConfig, LongPressConfig, TapAndDragConfig};

/// Tunable interaction thresholds and timers for [`crate::AppInteraction`].
///
/// Defaults reflect real-device values validated across macOS, Android, and Web.
#[derive(Debug, Clone, PartialEq)]
pub struct InteractionConfig {
    /// Scroll drag recognizer configuration (default: vertical 8dp slop).
    pub drag: DragConfig,
    /// Mouse text-selection tap/multi-tap/drag recognizer configuration.
    pub mouse_tap_drag: TapAndDragConfig,
    /// Touch editable text-selection tap/multi-tap/drag recognizer configuration.
    pub touch_tap_drag: TapAndDragConfig,
    /// Touch long-press recognizer configuration for text selection (default: 420ms hold, 12dp slop).
    pub touch_long_press: LongPressConfig,
    /// General widget long-press recognizer configuration (default: 420ms hold, 12dp slop).
    pub widget_long_press: LongPressConfig,
    /// Touch travel threshold (logical dp) beyond which touch scroll wins over tap.
    pub touch_scroll_slop: f32,
    /// Mouse travel threshold (logical dp) beyond which press cancels and tap does not fire.
    pub mouse_click_slop: f32,
    /// Logical pixels per `ScrollUnit::Line` wheel tick.
    pub wheel_line_px: f32,
    /// Fraction of logical viewport height per `ScrollUnit::Page` wheel tick.
    pub wheel_page_ratio: f32,
    /// Half-period in seconds for collapsed text caret blink notifications (0.53s default).
    pub caret_blink_period_secs: f32,
    /// Extra logical dp margin used when scrolling an a11y-focused node into view.
    pub a11y_focus_scroll_padding: f32,
    /// Default logical dp scroll distance for assistive-tech directional scroll actions.
    pub a11y_scroll_step_px: f32,
}

impl Default for InteractionConfig {
    fn default() -> Self {
        Self {
            drag: DragConfig::vertical(8.0),
            mouse_tap_drag: TapAndDragConfig {
                drag_start_slop: 0.0,
                consecutive_tap_timeout_ns: 380_000_000,
                max_consecutive_tap_slop: 8.0,
                ..Default::default()
            },
            touch_tap_drag: TapAndDragConfig {
                drag_start_slop: 12.0,
                consecutive_tap_timeout_ns: 350_000_000,
                max_consecutive_tap_slop: 40.0,
                ..Default::default()
            },
            touch_long_press: LongPressConfig {
                hold_duration_ns: 420_000_000,
                max_slop: 12.0,
            },
            widget_long_press: LongPressConfig {
                hold_duration_ns: 420_000_000,
                max_slop: 12.0,
            },
            touch_scroll_slop: 10.0,
            mouse_click_slop: 14.0,
            wheel_line_px: 36.0,
            wheel_page_ratio: 0.85,
            caret_blink_period_secs: 0.53,
            a11y_focus_scroll_padding: 28.0,
            a11y_scroll_step_px: 180.0,
        }
    }
}
