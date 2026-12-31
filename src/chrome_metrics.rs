//! Pure non-drawing route and dock geometry metrics shared by the native host.
//! All chrome rendering, glass materials, and interactions live in TS Signals
//! (`app/layouts/NavigationBar.ts`, `app/layouts/TopBar.ts`, `app/layouts/MiniPlayer.ts`).

#![forbid(unsafe_code)]

use crate::model::Route;
use serde_json::Value;
use skia_safe::Rect;

pub(crate) const NARROW: f32 = 750.;
pub(crate) use crate::bindings::routes::TABS;
#[allow(unused_imports)]
pub(crate) use crate::motion::{FrameClock, ease, smooth};

#[derive(Clone, Copy, Default)]
pub(crate) struct Frame {
    pub bar: bool,
    pub inset: bool,
    pub mini: bool,
    pub resume: bool,
}

pub(crate) fn frame(route: &Route) -> Frame {
    crate::bindings::routes::FRAMES
        .iter()
        .find(|(id, _)| *id == route.name)
        .map(|(_, pair)| pair[usize::from(!route.params["roomId"].is_null())])
        .unwrap_or_default()
}

pub(crate) fn primary(route: &Route) -> bool {
    TABS.contains(&route.name)
}

pub fn edge(w: f32) -> f32 {
    if w <= NARROW {
        16.
    } else if w < 1280. {
        24.
    } else {
        32.
    }
}

fn inset(settings: &Value, key: &str) -> f32 {
    settings[key].as_f64().unwrap_or(0.).max(0.) as f32
}

pub fn metrics(_: f32, _: f32, route: &Route, settings: &Value) -> (f32, f32) {
    if settings["immersive"] != true && frame(route).bar {
        (52., 0.)
    } else {
        (0., 0.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    pub track: Rect,
    pub search: Rect,
    pub mini: [f32; 4],
    pub phone: bool,
}

impl Dock {
    pub fn new(w: f32, h: f32, settings: &Value, primary: bool) -> Self {
        Self::at(
            w,
            h,
            [
                inset(settings, "safeAreaInsetTop"),
                inset(settings, "safeRight"),
                inset(settings, "safeAreaInsetBottom"),
                inset(settings, "safeLeft"),
            ],
            primary,
        )
    }

    pub fn at(
        w: f32,
        h: f32,
        [top, safe_right, safe_bottom, safe_left]: [f32; 4],
        primary: bool,
    ) -> Self {
        let phone = w <= NARROW;
        let bottom = h - safe_bottom - 20.;
        let available = (w - safe_left - safe_right).max(1.);
        let length = 308_f32
            .min(if phone { available - 16. } else { bottom - top })
            .max(1.);
        let d = 60_f32.min(length / 5.);
        let gap = 12_f32.min(length * 0.04);
        let len = length - d - gap;
        let x = safe_left
            + if phone {
                (available - length) / 2.
            } else {
                edge(w)
            };
        let y = if phone {
            bottom - d
        } else {
            top + ((h - safe_bottom - top - length) / 2.).max(0.)
        };
        let (track, search) = if phone {
            (
                Rect::from_xywh(x, y, len, d),
                Rect::from_xywh(x + len + gap, y, d, d),
            )
        } else {
            (
                Rect::from_xywh(x, y, d, len),
                Rect::from_xywh(x, y + len + gap, d, d),
            )
        };
        let mini = if phone {
            let mh = 72.;
            [x, if primary { y - 12. } else { bottom } - mh, length, mh]
        } else {
            let width =
                (available - 2. * (edge(w) + if primary { 76. } else { 0. })).clamp(1., 688.);
            [
                safe_left + (available - width) / 2.,
                bottom - 64.,
                width,
                64.,
            ]
        };
        Self {
            track,
            search,
            mini,
            phone,
        }
    }

    #[cfg(test)]
    pub fn button(&self, index: usize) -> Rect {
        let r = self.track;
        let pad = 6.;
        let step = ((if self.phone { r.width() } else { r.height() }) - 2. * pad) / 4.;
        let start = pad + index as f32 * step;
        if self.phone {
            Rect::from_xywh(r.left + start, r.top, step, r.height())
        } else {
            Rect::from_xywh(r.left, r.top + start, r.width(), step)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dock_alignment_and_safe_area() {
        for (viewport, width) in [(390., 308.), (320., 304.), (288., 272.)] {
            let d = Dock::new(viewport, 844., &json!({"safeAreaInsetBottom":16}), true);
            assert_eq!(d.track.left, d.mini[0]);
            assert_eq!(d.search.right, d.mini[0] + width);
            assert_eq!(d.track.top - d.mini[1] - 72., 12.);
            assert_eq!(d.track.bottom, 808.);
            assert!(d.button(0).width() >= 44.);
        }
    }

    #[test]
    fn responsive_rail_geometry() {
        let d = Dock::new(1138., 711., &Value::Null, true);
        assert_eq!(d.track.left, 24.);
        assert_eq!(d.search.top, d.track.bottom + 12.);
    }
}
