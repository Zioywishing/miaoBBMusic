//! Pure-Rust native transition sampler and Slot driver (zero per-frame JS re-entry
//! and zero JSON serialization during `page`, `cover-in`/`cover-out`, `fullscreen-in`/`out`,
//! and `RouteSheets` transitions).
#![forbid(unsafe_code)]

use crate::script::Motion;
use anyhow::Result;
use lim_ui_core::{Slot, UiEngine, skia_safe as sk};
use std::sync::OnceLock;

const DURATION_MS: f64 = 160.0;
const MICRO_MS: f64 = 120.0;
const MEDIA_DURATION_MS: f64 = DURATION_MS * 2.0;
const DISTANCE: f64 = 18.0;
const EXIT_DISTANCE: f64 = 12.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PageTransitionSlots {
    pub incoming_frame_opacity: Slot<f32>,
    pub incoming_opacity: Slot<f32>,
    pub incoming_translation: Slot<sk::Matrix>,
    pub outgoing_frame_opacity: Slot<f32>,
    pub outgoing_opacity: Slot<f32>,
    pub outgoing_translation: Slot<sk::Matrix>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SheetSlots {
    pub enter_matrix: Slot<sk::Matrix>,
    pub enter_opacity: Slot<f32>,
    pub leave_matrix: Slot<sk::Matrix>,
    pub leave_opacity: Slot<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SheetTransitionState {
    pub has_enter: bool,
    pub enter_gallery: bool,
    pub has_leave: bool,
    pub leave_gallery: bool,
    pub viewer_anchored: bool,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CoverResume {
    pub rect: [f32; 4],
    pub image: [f32; 4],
    pub radius: f32,
    pub alpha: f32,
    pub decor_alpha: f32,
    pub decor_scale: f32,
    pub back: bool,
    pub incoming_alpha: f32,
    pub outgoing_alpha: f32,
    pub incoming_frame_alpha: f32,
    pub outgoing_frame_alpha: f32,
}

impl CoverResume {
    pub(crate) fn from_motion(m: &Motion) -> Option<Self> {
        if m.kind != "cover-in" {
            return None;
        }
        Some(Self {
            rect: m.rect?,
            image: m.image?,
            radius: m.radius,
            alpha: m.alpha,
            decor_alpha: m.decor_alpha,
            decor_scale: m.decor_scale,
            back: m.back,
            incoming_alpha: m.incoming_alpha,
            outgoing_alpha: m.outgoing_alpha,
            incoming_frame_alpha: m.incoming_frame_alpha,
            outgoing_frame_alpha: m.outgoing_frame_alpha,
        })
    }

    pub(crate) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "rect": self.rect,
            "image": self.image,
            "radius": self.radius,
            "alpha": self.alpha,
            "decorAlpha": self.decor_alpha,
            "decorScale": self.decor_scale,
            "back": self.back,
            "incomingAlpha": self.incoming_alpha,
            "outgoingAlpha": self.outgoing_alpha,
            "incomingFrameAlpha": self.incoming_frame_alpha,
            "outgoingFrameAlpha": self.outgoing_frame_alpha,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TransitionKindSpec {
    None,
    Page {
        back: bool,
        direction: f32,
    },
    Cover {
        reverse: bool,
        back: bool,
        from: [f32; 4],
        to: [f32; 4],
        image: [f32; 2],
        from_scale: f32,
        from_radius: f32,
        to_radius: f32,
        from_live: bool,
        to_live: bool,
        clip_top: f32,
        w: f32,
        h: f32,
        resume: Option<CoverResume>,
    },
    Fullscreen {
        back: bool,
        from: [f32; 4],
        to: [f32; 4],
        w: f32,
        h: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TransitionPlayback {
    pub spec: TransitionKindSpec,
    pub composite_cover: bool,
    pub sheets: Option<SheetTransitionState>,
}

impl TransitionPlayback {
    pub(crate) fn set_to_live(&mut self, live: bool) {
        if let TransitionKindSpec::Cover { to_live, .. } = &mut self.spec {
            *to_live = live;
        }
    }

    /// Samples transition state at `elapsed_ms` with exact mathematical parity
    /// against `app/layouts/Shell.ts::sampleMotion` and `coverGeometry`.
    pub(crate) fn sample(&self, elapsed_ms: f64) -> Motion {
        if !elapsed_ms.is_finite() {
            return still_motion();
        }
        let elapsed = elapsed_ms.max(0.0);
        if elapsed >= MEDIA_DURATION_MS {
            return still_motion();
        }

        match &self.spec {
            TransitionKindSpec::None => still_motion(),
            TransitionKindSpec::Fullscreen {
                back,
                from,
                to,
                w,
                h,
            } => {
                if !visible(*from, *w, *h, 0.0) || !visible(*to, *w, *h, 0.0) {
                    return still_motion();
                }
                let p = ease(elapsed / MEDIA_DURATION_MS, false, 22);
                let rect = interpolate(rect_f64(*from), rect_f64(*to), p);
                let unit = |v: f64| ((v * 64.0).trunc() / 64.0) as f32;
                Motion {
                    kind: if *back {
                        "fullscreen-out"
                    } else {
                        "fullscreen-in"
                    }
                    .to_owned(),
                    back: *back,
                    incoming_dx: 0.0,
                    outgoing_dx: 0.0,
                    outgoing_alpha: 0.0,
                    incoming_alpha: 1.0,
                    incoming_frame_alpha: 1.0,
                    outgoing_frame_alpha: 0.0,
                    rect: Some([unit(rect[0]), unit(rect[1]), unit(rect[2]), unit(rect[3])]),
                    fullscreen_progress: Some(p as f32),
                    image: None,
                    clip: Some([0.0, 0.0, *w, *h]),
                    radius: (4.0 * if *back { p } else { 1.0 - p }) as f32,
                    alpha: 1.0,
                    decor_alpha: 0.0,
                    decor_scale: 1.0,
                }
            }
            TransitionKindSpec::Cover {
                reverse,
                back,
                from,
                to,
                image,
                from_scale,
                from_radius,
                to_radius,
                from_live,
                to_live,
                clip_top,
                w,
                h,
                resume,
            } => {
                if !image[0].is_finite()
                    || !image[1].is_finite()
                    || image[0] <= 0.0
                    || image[1] <= 0.0
                    || !w.is_finite()
                    || !h.is_finite()
                    || *w <= 0.0
                    || *h <= 0.0
                {
                    return still_motion();
                }
                let time = elapsed / MEDIA_DURATION_MS;
                let p = ease(time, false, 22);
                let fade = if *from_live || *to_live {
                    ease(time, true, 22)
                } else {
                    0.0
                };
                let receding = resume.map_or(*back, |r| !r.back);
                let entering = !*reverse;
                let release = smooth(elapsed / MICRO_MS);
                let restore = smooth((elapsed - (MEDIA_DURATION_MS - MICRO_MS)) / MICRO_MS);

                let (rect, image_rect, radius) = cover_geometry(
                    *from,
                    *to,
                    *image,
                    time,
                    entering,
                    *from_scale,
                    *from_radius,
                    *to_radius,
                    resume.as_ref(),
                );

                let incoming_alpha = mix(
                    resume.map_or(if receding { 1.0 } else { 0.0 }, |r| {
                        f64::from(r.outgoing_alpha)
                    }),
                    1.0,
                    p,
                );
                let outgoing_alpha =
                    resume.map_or(1.0, |r| f64::from(r.incoming_alpha)) * (1.0 - p);
                let incoming_frame_alpha = mix(
                    resume.map_or(if receding { 1.0 } else { 0.0 }, |r| {
                        f64::from(r.outgoing_frame_alpha)
                    }),
                    1.0,
                    (p / 0.65).min(1.0),
                );
                let outgoing_frame_alpha = if receding {
                    resume.map_or(1.0, |r| f64::from(r.incoming_frame_alpha)) * (1.0 - p)
                } else {
                    1.0
                };
                let decor_alpha = if entering {
                    1.0 - release
                } else {
                    mix(
                        resume.map_or(0.0, |r| f64::from(r.decor_alpha)),
                        1.0,
                        restore,
                    )
                };
                let decor_scale = mix(
                    resume.map_or(f64::from(*from_scale), |r| f64::from(r.decor_scale)),
                    1.0,
                    release,
                );
                let from_alpha = if *from_live {
                    mix(
                        resume.map_or(0.0, |r| f64::from(r.alpha)),
                        1.0,
                        (fade / 0.3).min(1.0),
                    )
                } else {
                    1.0
                };
                let to_alpha = if *to_live { (1.0 - fade) / 0.3 } else { 1.0 };
                let alpha = from_alpha.min(to_alpha);
                let clamped_clip_top = clip_top.max(0.0);

                Motion {
                    kind: if *reverse { "cover-out" } else { "cover-in" }.to_owned(),
                    back: receding,
                    incoming_dx: 0.0,
                    outgoing_dx: 0.0,
                    outgoing_alpha: outgoing_alpha as f32,
                    incoming_alpha: incoming_alpha as f32,
                    incoming_frame_alpha: incoming_frame_alpha as f32,
                    outgoing_frame_alpha: outgoing_frame_alpha as f32,
                    rect: Some(rect),
                    fullscreen_progress: None,
                    image: Some(image_rect),
                    clip: Some([0.0, clamped_clip_top, *w, *h - clamped_clip_top]),
                    radius,
                    alpha: alpha as f32,
                    decor_alpha: decor_alpha as f32,
                    decor_scale: decor_scale as f32,
                }
            }
            TransitionKindSpec::Page { back, direction } => {
                if elapsed >= DURATION_MS {
                    return still_motion();
                }
                let p = ease(elapsed / DURATION_MS, false, 22);
                let dir = if *back {
                    -1.0
                } else if *direction == 0.0 {
                    1.0
                } else {
                    f64::from(*direction)
                };
                Motion {
                    kind: "page".to_owned(),
                    back: *back,
                    incoming_dx: (dir * DISTANCE * (1.0 - p)) as f32,
                    outgoing_dx: (-dir * EXIT_DISTANCE * p) as f32,
                    outgoing_alpha: (1.0 - p) as f32,
                    incoming_alpha: p as f32,
                    incoming_frame_alpha: if *back { 1.0 } else { p as f32 },
                    outgoing_frame_alpha: if *back { (1.0 - p) as f32 } else { 1.0 },
                    rect: None,
                    fullscreen_progress: None,
                    image: None,
                    clip: None,
                    radius: 0.0,
                    alpha: 0.0,
                    decor_alpha: 0.0,
                    decor_scale: 1.0,
                }
            }
        }
    }

    /// Writes page transition and route-sheet `Slot`s directly inside `UiEngine`
    /// with zero JS re-entry.
    pub(crate) fn apply_slots(
        &self,
        engine: &mut UiEngine,
        motion: &Motion,
        page_slots: &PageTransitionSlots,
        sheet_slots: &SheetSlots,
        elapsed_ms: f64,
    ) -> Result<()> {
        if !self.composite_cover
            && matches!(motion.kind.as_str(), "page" | "cover-in" | "cover-out")
        {
            let incoming_fg = !motion.back;
            let outgoing_fg = motion.back;
            engine.set_slot(
                page_slots.incoming_frame_opacity,
                if incoming_fg {
                    motion.incoming_frame_alpha
                } else {
                    1.0
                },
            )?;
            engine.set_slot(page_slots.incoming_opacity, motion.incoming_alpha)?;
            engine.set_slot(
                page_slots.incoming_translation,
                sk::Matrix::translate((motion.incoming_dx, 0.0)),
            )?;
            engine.set_slot(
                page_slots.outgoing_frame_opacity,
                if outgoing_fg {
                    motion.outgoing_frame_alpha
                } else {
                    1.0
                },
            )?;
            engine.set_slot(page_slots.outgoing_opacity, motion.outgoing_alpha)?;
            engine.set_slot(
                page_slots.outgoing_translation,
                sk::Matrix::translate((motion.outgoing_dx, 0.0)),
            )?;
        }

        if let Some(sheets) = &self.sheets {
            let t = ease((elapsed_ms / DURATION_MS).clamp(0.0, 1.0), false, 22) as f32;
            if sheets.has_enter {
                let a = if sheets.enter_gallery && sheets.viewer_anchored {
                    1.0
                } else {
                    t
                };
                engine.set_slot(
                    sheet_slots.enter_matrix,
                    sheet_matrix(sheets.w, sheets.h, a, sheets.enter_gallery),
                )?;
                engine.set_slot(sheet_slots.enter_opacity, a)?;
            }
            if sheets.has_leave {
                let a = if sheets.leave_gallery && sheets.viewer_anchored {
                    1.0
                } else {
                    1.0 - t
                };
                engine.set_slot(
                    sheet_slots.leave_matrix,
                    sheet_matrix(sheets.w, sheets.h, a, sheets.leave_gallery),
                )?;
                engine.set_slot(sheet_slots.leave_opacity, a)?;
            }
        }

        Ok(())
    }
}

fn still_motion() -> Motion {
    Motion {
        kind: "none".to_owned(),
        back: false,
        incoming_dx: 0.0,
        outgoing_dx: 0.0,
        outgoing_alpha: 0.0,
        incoming_alpha: 1.0,
        incoming_frame_alpha: 1.0,
        outgoing_frame_alpha: 0.0,
        rect: None,
        fullscreen_progress: None,
        image: None,
        clip: None,
        radius: 0.0,
        alpha: 0.0,
        decor_alpha: 0.0,
        decor_scale: 1.0,
    }
}

fn cubic(t: f64, a: f64, b: f64) -> f64 {
    let u = 1.0 - t;
    3.0 * t * u * (u * a + t * b) + t * t * t
}

fn ease(time: f64, cover: bool, iterations: usize) -> f64 {
    if !time.is_finite() || time <= 0.0 {
        return 0.0;
    }
    if time >= 1.0 {
        return 1.0;
    }
    let (ax, bx, ay) = if cover {
        (0.22, 0.36, 1.0)
    } else {
        (0.2, 0.2, 0.8)
    };
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..iterations {
        let t = (lo + hi) * 0.5;
        if cubic(t, ax, bx) < time {
            lo = t;
        } else {
            hi = t;
        }
    }
    cubic((lo + hi) * 0.5, ay, 1.0)
}

fn cover_stops() -> &'static [(f64, f64); 37] {
    static STOPS: OnceLock<[(f64, f64); 37]> = OnceLock::new();
    STOPS.get_or_init(|| {
        let mut stops = [(0.0_f64, 0.0_f64); 37];
        for (i, slot) in stops.iter_mut().take(32).enumerate() {
            let p = (i as f64) / 32.0;
            let time = cubic(1.0 - (1.0 - p).cbrt(), 0.22, 0.36);
            *slot = (time, p);
        }
        const TAIL: [f64; 5] = [0.65, 0.78, 0.88, 0.95, 1.0];
        for (idx, &time) in TAIL.iter().enumerate() {
            stops[32 + idx] = (time, ease(time, true, 16));
        }
        stops
    })
}

fn smooth(t: f64) -> f64 {
    let p = t.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn rect_f64(r: [f32; 4]) -> [f64; 4] {
    [
        f64::from(r[0]),
        f64::from(r[1]),
        f64::from(r[2]),
        f64::from(r[3]),
    ]
}

fn rect_f32(r: [f64; 4]) -> [f32; 4] {
    [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]
}

fn interpolate(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    [
        mix(a[0], b[0], t),
        mix(a[1], b[1], t),
        mix(a[2], b[2], t),
        mix(a[3], b[3], t),
    ]
}

fn visible(box_rect: [f32; 4], w: f32, h: f32, top: f32) -> bool {
    if !box_rect.iter().all(|v| v.is_finite()) {
        return false;
    }
    let [x, y, width, height] = box_rect;
    width > 0.0 && height > 0.0 && x < w && y < h && x + width > 0.0 && y + height > top
}

fn fit(rect: [f64; 4], image: [f64; 2], cover: bool) -> [f64; 4] {
    let [x, y, w, h] = rect;
    let [iw, ih] = image;
    let sx = w / iw;
    let sy = h / ih;
    let scale = if cover { sx.max(sy) } else { sx.min(sy) };
    [
        x + (w - iw * scale) * 0.5,
        y + (h - ih * scale) * 0.5,
        iw * scale,
        ih * scale,
    ]
}

#[allow(clippy::too_many_arguments)]
fn cover_geometry(
    from: [f32; 4],
    to: [f32; 4],
    image: [f32; 2],
    time: f64,
    entering: bool,
    from_scale: f32,
    from_radius: f32,
    to_radius: f32,
    resume: Option<&CoverResume>,
) -> ([f32; 4], [f32; 4], f32) {
    let stops = cover_stops();
    let mut i = 1usize;
    while i + 1 < stops.len() && stops[i].0 < time {
        i += 1;
    }
    let (a_time, a_p) = stops[i - 1];
    let (b_time, b_p) = stops[i];
    let fraction = (time - a_time) / (b_time - a_time);
    let progress = mix(a_p, b_p, fraction);

    let from64 = rect_f64(from);
    let to64 = rect_f64(to);
    let img64 = [f64::from(image[0]), f64::from(image[1])];
    let fs = f64::from(from_scale);

    let start = resume.map_or(
        [
            from64[0] + from64[2] * (1.0 - fs) * 0.5,
            from64[1] + from64[3] * (1.0 - fs) * 0.5,
            from64[2] * fs,
            from64[3] * fs,
        ],
        |r| rect_f64(r.rect),
    );
    let start_image = resume.map_or_else(|| fit(start, img64, entering), |r| rect_f64(r.image));
    let end_image = fit(to64, img64, !entering);
    let start_radius = resume.map_or(f64::from(from_radius) * fs, |r| f64::from(r.radius));

    (
        rect_f32(interpolate(start, to64, progress)),
        rect_f32(interpolate(start_image, end_image, progress)),
        mix(start_radius, f64::from(to_radius), progress) as f32,
    )
}

fn sheet_matrix(w: f32, h: f32, progress: f32, gallery: bool) -> sk::Matrix {
    let a = progress.clamp(0.0, 1.0);
    let k = 1.0 - a;
    if k <= 0.0 {
        return sk::Matrix::new_identity();
    }
    if gallery {
        let scale = 1.0 - 0.04 * k;
        return sk::Matrix::new_all(
            scale,
            0.0,
            w * 0.5 * (1.0 - scale),
            0.0,
            scale,
            h * 0.5 * (1.0 - scale),
            0.0,
            0.0,
            1.0,
        );
    }
    if w <= 600.0 {
        return sk::Matrix::translate((0.0, h * 0.82 * k));
    }
    sk::Matrix::translate(((w * 0.9).min(416.0) * k, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    fn assert_near(actual: f32, expected: f32, label: &str) {
        let diff = (actual - expected).abs();
        assert!(
            diff < EPS,
            "{label}: actual={actual} expected={expected} diff={diff} (>= {EPS})"
        );
    }

    fn assert_rect_near(actual: Option<[f32; 4]>, expected: [f32; 4], label: &str) {
        let actual = actual.unwrap_or_else(|| panic!("{label}: expected Some(rect), got None"));
        for (idx, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            let tol = EPS.max(e.abs() * f32::EPSILON * 2.0);
            let diff = (a - e).abs();
            assert!(
                diff <= tol,
                "{label}[{idx}]: actual={a} expected={e} diff={diff} (> {tol})"
            );
        }
    }

    #[test]
    fn page_transition_matches_shell_reference_within_1e5() {
        let playback = TransitionPlayback {
            spec: TransitionKindSpec::Page {
                back: false,
                direction: 1.0,
            },
            composite_cover: false,
            sheets: None,
        };
        let cases: &[(f64, f32, f32, f32, f32)] = &[
            (
                20.0,
                9.295_690_5,
                -5.802_873,
                0.483_572_75,
                0.516_427_3,
            ),
            (
                40.0,
                4.188_881,
                -9.207_413,
                0.767_284_4,
                0.232_715_6,
            ),
            (
                80.0,
                0.970_569_4,
                -11.352_954,
                0.946_079_5,
                0.053_920_52,
            ),
            (
                120.0,
                0.160_052_63,
                -11.893_298,
                0.991_108_2,
                0.008_891_813,
            ),
            (
                159.0,
                0.000_073_757_55,
                -11.999_95,
                0.999_995_9,
                0.000_004_097_642,
            ),
        ];
        for &(ms, dx, old_dx, alpha, old_alpha) in cases {
            let m = playback.sample(ms);
            assert_eq!(m.kind, "page");
            assert!(!m.back);
            assert_near(m.incoming_dx, dx, "page incoming_dx");
            assert_near(m.outgoing_dx, old_dx, "page outgoing_dx");
            assert_near(m.incoming_alpha, alpha, "page incoming_alpha");
            assert_near(m.incoming_frame_alpha, alpha, "page incoming_frame_alpha");
            assert_near(m.outgoing_alpha, old_alpha, "page outgoing_alpha");
            assert_near(m.outgoing_frame_alpha, 1.0, "page outgoing_frame_alpha");
        }
        assert_eq!(playback.sample(160.0).kind, "none");

        let back = TransitionPlayback {
            spec: TransitionKindSpec::Page {
                back: true,
                direction: -1.0,
            },
            composite_cover: false,
            sheets: None,
        };
        let mb = back.sample(20.0);
        assert!(mb.back);
        assert_near(mb.incoming_dx, -9.295_690_5, "back incoming_dx");
        assert_near(mb.outgoing_dx, 5.802_873, "back outgoing_dx");
        assert_near(mb.incoming_frame_alpha, 1.0, "back incoming_frame_alpha");
        assert_near(mb.outgoing_frame_alpha, 0.516_427_3, "back outgoing_frame_alpha");
    }

    #[test]
    fn cover_in_and_cover_out_match_tablet_reference_within_1e5() {
        let card = [32.0, 419.3125, 255.0, 143.4375];
        let entry = [32.0, 118.59375, 674.0, 379.125];

        let cover_in = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: false,
                back: false,
                from: card,
                to: entry,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 16.0,
                to_radius: 0.0,
                from_live: false,
                to_live: false,
                clip_top: 57.0,
                w: 1138.0,
                h: 711.0,
                resume: None,
            },
            composite_cover: false,
            sheets: None,
        };
        let cover_out = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: true,
                back: true,
                from: entry,
                to: card,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 0.0,
                to_radius: 16.0,
                from_live: false,
                to_live: false,
                clip_top: 57.0,
                w: 1138.0,
                h: 711.0,
                resume: None,
            },
            composite_cover: false,
            sheets: None,
        };

        let samples: &[(f64, f32, f32, f32, f32, [f32; 4], [f32; 4])] = &[
            (
                40.0,
                0.483_572_75,
                0.743_958_06,
                0.516_427_3,
                8.294_134,
                [32.0, 274.481_35, 456.797_36, 256.948_52],
                [32.0, 263.424_9, 472.202_64, 265.613_98],
            ),
            (
                80.0,
                0.767_284_4,
                1.0,
                0.232_715_6,
                3.769_691_5,
                [32.0, 189.444_81, 575.281_2, 323.595_67],
                [32.0, 348.461_46, 353.718_8, 198.966_83],
            ),
            (
                160.0,
                0.946_079_5,
                1.0,
                0.053_920_52,
                0.647_508_7,
                [32.0, 130.763_63, 657.043_4, 369.586_88],
                [32.0, 407.142_64, 271.956_63, 152.975_6],
            ),
            (
                240.0,
                0.991_108_2,
                1.0,
                0.008_891_813,
                0.061_885_43,
                [32.0, 119.756_88, 672.379_4, 378.213_4],
                [32.0, 418.149_38, 256.620_64, 144.349_1],
            ),
            (
                319.0,
                0.999_999,
                1.0,
                0.000_001_020_810_7,
                0.000_018_796_568,
                [32.0, 118.594_1, 673.999_5, 379.124_73],
                [32.0, 419.312_13, 255.000_5, 143.437_77],
            ),
        ];

        for &(ms, entering, frame_a, leaving, in_radius, open_rect, close_rect) in samples {
            let m_in = cover_in.sample(ms);
            assert_eq!(m_in.kind, "cover-in");
            assert!(!m_in.back);
            assert_near(m_in.incoming_alpha, entering, "cover-in incoming_alpha");
            assert_near(m_in.incoming_frame_alpha, frame_a, "cover-in frame_alpha");
            assert_near(m_in.outgoing_alpha, leaving, "cover-in outgoing_alpha");
            assert_near(m_in.outgoing_frame_alpha, 1.0, "cover-in outgoing_frame");
            assert_near(m_in.radius, in_radius, "cover-in radius");
            assert_near(m_in.alpha, 1.0, "cover-in alpha");
            assert_rect_near(m_in.rect, open_rect, "cover-in rect");
            assert_rect_near(m_in.image, open_rect, "cover-in image");
            assert_eq!(m_in.clip, Some([0.0, 57.0, 1138.0, 654.0]));

            let m_out = cover_out.sample(ms);
            assert_eq!(m_out.kind, "cover-out");
            assert!(m_out.back);
            assert_near(m_out.incoming_alpha, 1.0, "cover-out incoming_alpha");
            assert_near(m_out.incoming_frame_alpha, 1.0, "cover-out frame_alpha");
            assert_near(m_out.outgoing_alpha, leaving, "cover-out outgoing_alpha");
            assert_near(m_out.outgoing_frame_alpha, leaving, "cover-out out_frame");
            assert_near(m_out.radius, 16.0 - in_radius, "cover-out radius");
            assert_rect_near(m_out.rect, close_rect, "cover-out rect");
            assert_rect_near(m_out.image, close_rect, "cover-out image");
        }
        assert_eq!(cover_in.sample(320.0).kind, "none");
        assert_eq!(cover_out.sample(320.0).kind, "none");

        // Live handoff via set_to_live matches continuous cover curve fade.
        let mut live_in = cover_in.clone();
        live_in.set_to_live(true);
        assert_near(live_in.sample(80.0).alpha, 0.783_784_27, "to_live fade 80ms");
    }

    #[test]
    fn fullscreen_in_and_out_match_1_64px_quantization_within_1e5() {
        let stage = [0.0, 106.1875, 390.0, 218.375];
        let screen = [0.0, 0.0, 390.0, 844.0];

        let fs_in = TransitionPlayback {
            spec: TransitionKindSpec::Fullscreen {
                back: false,
                from: stage,
                to: screen,
                w: 390.0,
                h: 844.0,
            },
            composite_cover: false,
            sheets: None,
        };
        for &(ms, y, h, radius) in &[
            (40.0, 54.828125, 520.90625, 2.065_709),
            (160.0, 5.71875, 810.265625, 0.215_682_08),
            (319.0, 0.0, 843.984375, 0.000_004_083_243),
        ] {
            let m = fs_in.sample(ms);
            assert_eq!(m.kind, "fullscreen-in");
            assert_rect_near(m.rect, [0.0, y, 390.0, h], "fullscreen-in rect");
            assert_near(m.radius, radius, "fullscreen-in radius");
            let frame = m.fullscreen_frame().expect("fullscreen-in frame");
            assert_eq!(Some(frame.progress), m.fullscreen_progress);
        }

        let fs_out = TransitionPlayback {
            spec: TransitionKindSpec::Fullscreen {
                back: true,
                from: screen,
                to: stage,
                w: 390.0,
                h: 844.0,
            },
            composite_cover: false,
            sheets: None,
        };
        for &(ms, y, h, radius) in &[
            (40.0, 51.34375, 541.453125, 1.934_291),
            (160.0, 100.453125, 252.09375, 3.784_318),
            (319.0, 106.171875, 218.375, 3.999_996),
        ] {
            let m = fs_out.sample(ms);
            assert_eq!(m.kind, "fullscreen-out");
            assert_rect_near(m.rect, [0.0, y, 390.0, h], "fullscreen-out rect");
            assert_near(m.radius, radius, "fullscreen-out radius");
        }
        assert_eq!(fs_in.sample(320.0).kind, "none");
        assert_eq!(fs_out.sample(320.0).kind, "none");
    }

    #[test]
    fn resume_reversal_preserves_exact_crop_and_alphas_within_1e5() {
        let card = [47.0, 421.3125, 283.0, 159.1875];
        let entry = [32.0, 113.0, 816.0, 432.0];
        let enter = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: false,
                back: false,
                from: card,
                to: entry,
                image: [640.0, 360.0],
                from_scale: 0.984,
                from_radius: 16.0,
                to_radius: 0.0,
                from_live: false,
                to_live: false,
                clip_top: 61.0,
                w: 1280.0,
                h: 800.0,
                resume: None,
            },
            composite_cover: false,
            sheets: None,
        };
        let mid = enter.sample(40.0);
        let resume = CoverResume::from_motion(&mid).expect("cover-in at 40ms produces resume");

        let leave = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: true,
                back: true,
                from: entry,
                to: card,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 0.0,
                to_radius: 16.0,
                from_live: false,
                to_live: false,
                clip_top: 61.0,
                w: 1280.0,
                h: 800.0,
                resume: Some(resume),
            },
            composite_cover: false,
            sheets: None,
        };

        let at0 = leave.sample(0.0);
        assert!(at0.back);
        assert_eq!(at0.rect, mid.rect);
        assert_eq!(at0.image, mid.image);
        assert_near(at0.radius, mid.radius, "resume t=0 radius");
        assert_near(at0.incoming_alpha, mid.outgoing_alpha, "resume t=0 in_a");
        assert_near(at0.outgoing_alpha, mid.incoming_alpha, "resume t=0 out_a");
        assert_near(
            at0.outgoing_frame_alpha,
            mid.incoming_frame_alpha,
            "resume t=0 out_frame",
        );
        assert_near(at0.decor_alpha, mid.decor_alpha, "resume t=0 decor_alpha");

        let at80 = leave.sample(80.0);
        assert_near(at80.incoming_alpha, 0.887_465_06, "resume t=80 in_a");
        assert_near(at80.outgoing_alpha, 0.112_534_925, "resume t=80 out_a");
        assert_near(at80.incoming_frame_alpha, 1.0, "resume t=80 in_frame");
        assert_near(
            at80.outgoing_frame_alpha,
            0.173_130_65,
            "resume t=80 out_frame",
        );
        assert_near(at80.radius, 14.153_188, "resume t=80 radius");
        assert_near(at80.decor_alpha, 0.740_740_7, "resume t=80 decor_alpha");
        assert_near(at80.decor_scale, 0.996_927_3, "resume t=80 decor_scale");
        assert_rect_near(
            at80.rect,
            [45.574_436, 386.483_3, 342.927_37, 189.832_9],
            "resume t=80 rect",
        );
        assert_rect_near(
            at80.image,
            [48.297_756, 386.483_3, 337.480_7, 189.832_9],
            "resume t=80 image",
        );
    }

    #[test]
    fn apply_slots_drives_page_and_sheet_slots_with_foreground_semantics() -> Result<()> {
        let mut engine = UiEngine::new();
        let page_slots = PageTransitionSlots {
            incoming_frame_opacity: engine.create_slot(1.0_f32),
            incoming_opacity: engine.create_slot(1.0_f32),
            incoming_translation: engine.create_slot(sk::Matrix::new_identity()),
            outgoing_frame_opacity: engine.create_slot(1.0_f32),
            outgoing_opacity: engine.create_slot(0.0_f32),
            outgoing_translation: engine.create_slot(sk::Matrix::new_identity()),
        };
        let sheet_slots = SheetSlots {
            enter_matrix: engine.create_slot(sk::Matrix::new_identity()),
            enter_opacity: engine.create_slot(1.0_f32),
            leave_matrix: engine.create_slot(sk::Matrix::new_identity()),
            leave_opacity: engine.create_slot(1.0_f32),
        };

        let playback = TransitionPlayback {
            spec: TransitionKindSpec::Page {
                back: false,
                direction: 1.0,
            },
            composite_cover: false,
            sheets: Some(SheetTransitionState {
                has_enter: true,
                enter_gallery: false,
                has_leave: true,
                leave_gallery: true,
                viewer_anchored: false,
                w: 390.0,
                h: 844.0,
            }),
        };
        let motion = playback.sample(40.0);
        playback.apply_slots(&mut engine, &motion, &page_slots, &sheet_slots, 40.0)?;

        assert_near(
            *engine.get_slot(page_slots.incoming_frame_opacity)?,
            motion.incoming_frame_alpha,
            "incoming_frame_opacity",
        );
        assert_near(
            *engine.get_slot(page_slots.outgoing_frame_opacity)?,
            1.0,
            "outgoing_frame_opacity (non-foreground)",
        );
        assert_near(
            engine.get_slot(page_slots.incoming_translation)?.translate_x(),
            motion.incoming_dx,
            "incoming_translation.tx",
        );
        assert_near(
            engine.get_slot(page_slots.outgoing_translation)?.translate_x(),
            motion.outgoing_dx,
            "outgoing_translation.tx",
        );

        let t = ease(40.0 / 160.0, false, 22) as f32;
        assert_near(
            *engine.get_slot(sheet_slots.enter_opacity)?,
            t,
            "sheet enter_opacity",
        );
        assert_near(
            engine.get_slot(sheet_slots.enter_matrix)?.translate_y(),
            844.0 * 0.82 * (1.0 - t),
            "sheet enter_matrix.ty",
        );
        assert_near(
            *engine.get_slot(sheet_slots.leave_opacity)?,
            1.0 - t,
            "sheet leave_opacity",
        );
        let leave_mat = engine.get_slot(sheet_slots.leave_matrix)?;
        assert_near(leave_mat.scale_x(), 1.0 - 0.04 * t, "sheet leave gallery sx");

        // Composite cover skips page_slots mutations while leaving them untouched.
        let mut comp = playback.clone();
        comp.composite_cover = true;
        engine.set_slot(page_slots.incoming_opacity, 0.25)?;
        comp.apply_slots(&mut engine, &motion, &page_slots, &sheet_slots, 80.0)?;
        assert_near(
            *engine.get_slot(page_slots.incoming_opacity)?,
            0.25,
            "composite_cover skips page_slots",
        );
        Ok(())
    }
}
