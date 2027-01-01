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

/// Native 120 Hz slot handles owned by pure-TS `<CoverTransitionOverlay>` and
/// written directly by Rust during `cover-in` / `cover-out` / `fullscreen-in` / `fullscreen-out`.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct CoverOverlaySlots {
    pub clip_rect: Slot<[f32; 4]>,
    pub frame_rect: Slot<[f32; 4]>,
    pub frame_radius: Slot<f32>,
    pub frame_alpha: Slot<f32>,
    pub start_image: Slot<Option<sk::Image>>,
    pub start_matrix: Slot<sk::Matrix>,
    pub start_alpha: Slot<f32>,
    pub cover_image: Slot<Option<sk::Image>>,
    pub cover_matrix: Slot<sk::Matrix>,
    pub cover_alpha: Slot<f32>,
    pub decor_matrix: Slot<sk::Matrix>,
    pub decor_alpha: Slot<f32>,
    pub reading_alpha: Slot<f32>,
}

/// Frame inputs provided by `App` for `apply_cover_overlay_slots`.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CoverOverlayFrameInput<'a> {
    /// Departing frozen stage snapshot on `cover-out` (or live video frame on `cover-in` handoff / static card cover when `cover_image` is absent).
    pub start_image: Option<&'a sk::Image>,
    /// Real target card cover image on `cover-out` (or source card cover image on `cover-in`).
    pub cover_image: Option<&'a sk::Image>,
    /// Resting card cover layout size `[width, height]` used to drive uniform `decor_matrix` without relayout.
    pub card_size: Option<[f32; 2]>,
    /// Active stage aspect ratio mode (`"fit"`, `"fill"`, `"16:9"`, `"4:3"`; defaults to `"fit"` contain).
    pub stage_aspect: &'a str,
    /// Active stage horizontal mirror flag matching `StageSurface`.
    pub stage_mirror: bool,
}

/// Deterministic sampled values written to `CoverOverlaySlots` on a single 120 Hz frame.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CoverOverlaySample {
    pub active: bool,
    pub clip_rect: [f32; 4],
    pub frame_rect: [f32; 4],
    pub frame_radius: f32,
    pub frame_alpha: f32,
    pub start_matrix: sk::Matrix,
    pub start_alpha: f32,
    pub cover_matrix: sk::Matrix,
    pub cover_alpha: f32,
    pub decor_matrix: sk::Matrix,
    pub decor_alpha: f32,
    pub reading_alpha: f32,
    pub live_handed_off: bool,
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

#[derive(Clone, Debug)]
pub(crate) struct CoverResume {
    pub rect: [f32; 4],
    pub image: [f32; 4],
    pub radius: f32,
    pub alpha: f32,
    pub start_alpha: f32,
    pub cover_alpha: f32,
    pub decor_alpha: f32,
    pub decor_scale: f32,
    pub back: bool,
    pub incoming_alpha: f32,
    pub outgoing_alpha: f32,
    pub incoming_frame_alpha: f32,
    pub outgoing_frame_alpha: f32,
    pub start_image: Option<sk::Image>,
    pub cover_image: Option<sk::Image>,
    pub live_handed_off: bool,
}

impl PartialEq for CoverResume {
    fn eq(&self, other: &Self) -> bool {
        self.rect == other.rect
            && self.image == other.image
            && self.radius == other.radius
            && self.alpha == other.alpha
            && self.start_alpha == other.start_alpha
            && self.cover_alpha == other.cover_alpha
            && self.decor_alpha == other.decor_alpha
            && self.decor_scale == other.decor_scale
            && self.back == other.back
            && self.incoming_alpha == other.incoming_alpha
            && self.outgoing_alpha == other.outgoing_alpha
            && self.incoming_frame_alpha == other.incoming_frame_alpha
            && self.outgoing_frame_alpha == other.outgoing_frame_alpha
            && self.start_image.as_ref().map(sk::Image::unique_id)
                == other.start_image.as_ref().map(sk::Image::unique_id)
            && self.cover_image.as_ref().map(sk::Image::unique_id)
                == other.cover_image.as_ref().map(sk::Image::unique_id)
            && self.live_handed_off == other.live_handed_off
    }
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
            start_alpha: 0.0,
            cover_alpha: 1.0,
            decor_alpha: m.decor_alpha,
            decor_scale: m.decor_scale,
            back: m.back,
            incoming_alpha: m.incoming_alpha,
            outgoing_alpha: m.outgoing_alpha,
            incoming_frame_alpha: m.incoming_frame_alpha,
            outgoing_frame_alpha: m.outgoing_frame_alpha,
            start_image: None,
            cover_image: None,
            live_handed_off: false,
        })
    }

    /// Captures full mid-flight interruption state (geometry, crop, `start_alpha`, `cover_alpha`,
    /// `decor_alpha`, `decor_scale`) for both `cover-in` and `cover-out` reversals.
    #[allow(dead_code)]
    pub(crate) fn from_motion_with_overlay(
        m: &Motion,
        overlay: &CoverOverlaySample,
    ) -> Option<Self> {
        Self::from_motion_with_overlay_and_images(
            m,
            overlay,
            None,
            None,
            overlay.live_handed_off,
        )
    }

    /// Captures full mid-flight interruption state including the active start/live and cover
    /// images plus whether `cover-in` had already handed off to live video, so an immediate
    /// reversal into `cover-out` continues from the live video frame without popping back to
    /// the static card cover.
    #[allow(dead_code)]
    pub(crate) fn from_motion_with_overlay_and_images(
        m: &Motion,
        overlay: &CoverOverlaySample,
        start_image: Option<sk::Image>,
        cover_image: Option<sk::Image>,
        live_handed_off: bool,
    ) -> Option<Self> {
        if !matches!(m.kind.as_str(), "cover-in" | "cover-out") {
            return None;
        }
        let handed_off = live_handed_off;
        let (start_alpha, cover_alpha) = (
            overlay.start_alpha.clamp(0.0, 1.0),
            overlay.cover_alpha.clamp(0.0, 1.0),
        );
        Some(Self {
            rect: m.rect?,
            image: m.image?,
            radius: m.radius,
            alpha: m.alpha,
            start_alpha,
            cover_alpha,
            decor_alpha: m.decor_alpha,
            decor_scale: m.decor_scale,
            back: m.back,
            incoming_alpha: m.incoming_alpha,
            outgoing_alpha: m.outgoing_alpha,
            incoming_frame_alpha: m.incoming_frame_alpha,
            outgoing_frame_alpha: m.outgoing_frame_alpha,
            start_image,
            cover_image,
            live_handed_off: handed_off,
        })
    }

    pub(crate) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "rect": self.rect,
            "image": self.image,
            "radius": self.radius,
            "alpha": self.alpha,
            "startAlpha": self.start_alpha,
            "coverAlpha": self.cover_alpha,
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
        from_radius: f32,
        to_radius: f32,
        w: f32,
        h: f32,
    },
}

impl TransitionKindSpec {
    /// Convenience constructor for zero-radius flush fullscreen flights (`from_radius = 0.0`, `to_radius = 0.0`).
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn fullscreen(back: bool, from: [f32; 4], to: [f32; 4], w: f32, h: f32) -> Self {
        Self::Fullscreen {
            back,
            from,
            to,
            from_radius: 0.0,
            to_radius: 0.0,
            w,
            h,
        }
    }
}

/// Computes `VideoDetail` reading-area opacity for fullscreen transitions:
/// - `fullscreen-in`: `1 -> 0`
/// - `fullscreen-out`: `0 -> 1`
/// - still / other transitions: `1.0`
#[allow(dead_code)]
#[must_use]
pub(crate) fn reading_alpha_for_motion(motion: &Motion) -> f32 {
    match (motion.kind.as_str(), motion.fullscreen_progress) {
        ("fullscreen-in", Some(p)) if p.is_finite() => (1.0 - p).clamp(0.0, 1.0),
        ("fullscreen-out", Some(p)) if p.is_finite() => p.clamp(0.0, 1.0),
        _ => 1.0,
    }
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
                from_radius,
                to_radius,
                w,
                h,
            } => {
                if !visible(*from, *w, *h, 0.0) || !visible(*to, *w, *h, 0.0) {
                    return still_motion();
                }
                let p = ease(elapsed / MEDIA_DURATION_MS, false, 22);
                let rect = interpolate(rect_f64(*from), rect_f64(*to), p);
                let unit = |v: f64| ((v * 64.0).trunc() / 64.0) as f32;
                let from_r = if from_radius.is_finite() {
                    from_radius.max(0.0)
                } else {
                    0.0
                };
                let to_r = if to_radius.is_finite() {
                    to_radius.max(0.0)
                } else {
                    0.0
                };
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
                    radius: mix(f64::from(from_r), f64::from(to_r), p) as f32,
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
                let receding = resume.as_ref().map_or(*back, |r| !r.back);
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
                    resume.as_ref().map_or(if receding { 1.0 } else { 0.0 }, |r| {
                        f64::from(r.outgoing_alpha)
                    }),
                    1.0,
                    p,
                );
                let outgoing_alpha =
                    resume.as_ref().map_or(1.0, |r| f64::from(r.incoming_alpha)) * (1.0 - p);
                let incoming_frame_alpha = mix(
                    resume.as_ref().map_or(if receding { 1.0 } else { 0.0 }, |r| {
                        f64::from(r.outgoing_frame_alpha)
                    }),
                    1.0,
                    (p / 0.65).min(1.0),
                );
                let outgoing_frame_alpha = if receding {
                    resume
                        .as_ref()
                        .map_or(1.0, |r| f64::from(r.incoming_frame_alpha))
                        * (1.0 - p)
                } else {
                    1.0
                };
                let decor_alpha = if entering {
                    1.0 - release
                } else {
                    mix(
                        resume.as_ref().map_or(0.0, |r| f64::from(r.decor_alpha)),
                        1.0,
                        restore,
                    )
                };
                let decor_scale = mix(
                    resume
                        .as_ref()
                        .map_or(f64::from(*from_scale), |r| f64::from(r.decor_scale)),
                    1.0,
                    release,
                );
                let from_alpha = if *from_live {
                    mix(
                        resume.as_ref().map_or(0.0, |r| f64::from(r.alpha)),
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

    /// Computes exact 120 Hz slot values for `<CoverTransitionOverlay>` (and `reading_alpha`).
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn sample_cover_overlay(
        &self,
        motion: &Motion,
        elapsed_ms: f64,
        input: CoverOverlayFrameInput<'_>,
    ) -> CoverOverlaySample {
        let reading_alpha = reading_alpha_for_motion(motion);
        let zero_mat = sk::Matrix::scale((0.0, 0.0));
        let inactive = CoverOverlaySample {
            active: false,
            clip_rect: [0.0; 4],
            frame_rect: [0.0; 4],
            frame_radius: 0.0,
            frame_alpha: 0.0,
            start_matrix: zero_mat,
            start_alpha: 0.0,
            cover_matrix: zero_mat,
            cover_alpha: 0.0,
            decor_matrix: sk::Matrix::new_identity(),
            decor_alpha: 0.0,
            reading_alpha,
            live_handed_off: false,
        };

        let is_cover_out = motion.kind == "cover-out";
        let is_cover_in = motion.kind == "cover-in";
        if !is_cover_in && !is_cover_out {
            return inactive;
        }
        let (Some(frame_rect), Some(image_rect)) = (motion.rect, motion.image) else {
            return inactive;
        };
        if frame_rect[2] <= 0.0 || frame_rect[3] <= 0.0 {
            return inactive;
        }

        let elapsed = if elapsed_ms.is_finite() {
            elapsed_ms.max(0.0)
        } else {
            0.0
        };
        let release = smooth(elapsed / MICRO_MS);
        let resume = match &self.spec {
            TransitionKindSpec::Cover { resume, .. } => resume.as_ref(),
            _ => None,
        };
        let eff_start_image = input
            .start_image
            .or_else(|| resume.and_then(|r| r.start_image.as_ref()));
        let eff_cover_image = input
            .cover_image
            .or_else(|| resume.and_then(|r| r.cover_image.as_ref()));
        let live_in_img = if is_cover_in && motion.alpha < 1.0 {
            input.start_image.or_else(|| {
                resume
                    .filter(|r| r.live_handed_off)
                    .and_then(|r| r.start_image.as_ref())
            })
        } else {
            None
        };

        let clip_rect = motion.clip.unwrap_or([
            0.0,
            0.0,
            (frame_rect[0] + frame_rect[2]).max(0.0),
            (frame_rect[1] + frame_rect[3]).max(0.0),
        ]);
        let frame_radius = motion.radius.max(0.0);

        let start_fit_matrix = |img: &sk::Image| -> sk::Matrix {
            let iw = f64::from(img.width().max(1));
            let ih = f64::from(img.height().max(1));
            let fitted = fit(rect_f64(frame_rect), [iw, ih], true);
            unit_rect_matrix(rect_f32(fitted))
        };
        let live_fit_matrix = |img: &sk::Image| -> sk::Matrix {
            live_stage_matrix(frame_rect, img, input.stage_aspect, input.stage_mirror)
        };

        let (frame_alpha, start_matrix, start_alpha, cover_matrix, cover_alpha, live_handed_off) =
            if is_cover_out {
                if let Some(r) = resume.filter(|r| r.live_handed_off)
                    && let Some(live_img) = eff_start_image
                    && eff_cover_image.is_some()
                {
                    // Reversing a live-handed-off `cover-in`: keep live video on the lower
                    // `coverImageSlot` over the black frame underlay (preserving non-16:9
                    // pillarboxes 1:1 with zero pop) and fade the static card cover back in
                    // on the upper `startImageSlot` (`r.start_alpha -> 1.0` over `MICRO_MS`).
                    let sa = (mix(f64::from(r.start_alpha), 1.0, release) as f32).clamp(0.0, 1.0);
                    let live_visible = sa < 0.9999;
                    (
                        1.0_f32,
                        unit_rect_matrix(image_rect),
                        sa,
                        if live_visible {
                            live_fit_matrix(live_img)
                        } else {
                            zero_mat
                        },
                        if live_visible { 1.0_f32 } else { 0.0_f32 },
                        true,
                    )
                } else {
                    let (sm, sa) = if let Some(start_img) = eff_start_image {
                        let start_from = resume.map_or(1.0_f64, |r| f64::from(r.start_alpha));
                        let sa = (mix(start_from, 0.0, release) as f32).clamp(0.0, 1.0);
                        (start_fit_matrix(start_img), sa)
                    } else {
                        (zero_mat, 0.0)
                    };
                    // Lower target card cover stays fully opaque (1.0) throughout `cover-out`
                    // while the upper departing slice fades `start_from -> 0.0` over `MICRO_MS`,
                    // eliminating black-backdrop luminance dip during crossfade.
                    let (cm, ca) = if eff_cover_image.is_some() {
                        (unit_rect_matrix(image_rect), 1.0_f32)
                    } else {
                        (zero_mat, 0.0_f32)
                    };
                    (1.0_f32, sm, sa, cm, ca, false)
                }
            } else if let Some(live_img) = live_in_img
                && eff_cover_image.is_some()
            {
                // `cover-in` handing off to live video: render live video in the lower
                // `coverImageSlot` (1.0) using exact StageSurface aspect + mirror geometry,
                // and fade the source card cover out on top via `startImageSlot`
                // (`motion.alpha: 1 -> 0`) inside the moving rounded clip.
                (
                    1.0_f32,
                    unit_rect_matrix(image_rect),
                    motion.alpha.clamp(0.0, 1.0),
                    live_fit_matrix(live_img),
                    1.0_f32,
                    true,
                )
            } else {
                // `cover-in`: source card cover morphs into target stage; fades out cleanly when handing off to live video.
                let frame_alpha = motion.alpha.clamp(0.0, 1.0);
                if eff_cover_image.is_some() {
                    let cover_from = resume.map_or(1.0_f64, |r| f64::from(r.cover_alpha));
                    let ca = (mix(cover_from, 1.0, release) as f32).clamp(0.0, 1.0);
                    let cm = unit_rect_matrix(image_rect);
                    let (sm, sa) = if let Some(start_img) = eff_start_image
                        && let Some(r) = resume
                        && r.start_alpha > 1e-4
                    {
                        let sa =
                            (mix(f64::from(r.start_alpha), 0.0, release) as f32).clamp(0.0, 1.0);
                        let sm = if r.live_handed_off {
                            live_fit_matrix(start_img)
                        } else {
                            start_fit_matrix(start_img)
                        };
                        (sm, sa)
                    } else {
                        (zero_mat, 0.0)
                    };
                    (frame_alpha, sm, sa, cm, ca, false)
                } else if eff_start_image.is_some() {
                    (
                        frame_alpha,
                        unit_rect_matrix(image_rect),
                        1.0,
                        zero_mat,
                        0.0,
                        false,
                    )
                } else {
                    (frame_alpha, zero_mat, 0.0, zero_mat, 0.0, false)
                }
            };

        let decor_alpha = motion.decor_alpha.clamp(0.0, 1.0);
        let decor_matrix = match input.card_size {
            Some([card_w, card_h])
                if card_w.is_finite() && card_h.is_finite() && card_w > 0.5 && card_h > 0.5 =>
            {
                let [fx, fy, cw, ch] = frame_rect;
                let s = (cw / card_w).min(ch / card_h).max(0.0001);
                let tx = fx + (cw - card_w * s) * 0.5;
                let ty = fy + (ch - card_h * s) * 0.5;
                sk::Matrix::new_all(s, 0.0, tx, 0.0, s, ty, 0.0, 0.0, 1.0)
            }
            _ => {
                let [fx, fy, _, _] = frame_rect;
                let s = motion.decor_scale.max(0.0001);
                sk::Matrix::new_all(s, 0.0, fx, 0.0, s, fy, 0.0, 0.0, 1.0)
            }
        };

        CoverOverlaySample {
            active: true,
            clip_rect,
            frame_rect,
            frame_radius,
            frame_alpha,
            start_matrix,
            start_alpha,
            cover_matrix,
            cover_alpha,
            decor_matrix,
            decor_alpha,
            reading_alpha,
            live_handed_off,
        }
    }

    /// Writes `<CoverTransitionOverlay>` + `reading_alpha` slots directly inside `UiEngine`
    /// at 120 Hz with zero JS re-entry and zero `PictureRecorder` allocations.
    #[allow(dead_code)]
    pub(crate) fn apply_cover_overlay_slots(
        &self,
        engine: &mut UiEngine,
        motion: &Motion,
        slots: &CoverOverlaySlots,
        elapsed_ms: f64,
        input: CoverOverlayFrameInput<'_>,
    ) -> Result<CoverOverlaySample> {
        let sample = self.sample_cover_overlay(motion, elapsed_ms, input);

        engine.set_slot(slots.reading_alpha, sample.reading_alpha)?;
        engine.set_slot(slots.clip_rect, sample.clip_rect)?;
        engine.set_slot(slots.frame_rect, sample.frame_rect)?;
        engine.set_slot(slots.frame_radius, sample.frame_radius)?;
        engine.set_slot(slots.frame_alpha, sample.frame_alpha)?;

        let resume = match &self.spec {
            TransitionKindSpec::Cover { resume, .. } => resume.as_ref(),
            _ => None,
        };
        let eff_start_image = input
            .start_image
            .or_else(|| resume.and_then(|r| r.start_image.as_ref()));
        let eff_cover_image = input
            .cover_image
            .or_else(|| resume.and_then(|r| r.cover_image.as_ref()));
        let cover_in_live_swap = sample.live_handed_off;
        let live_in_img = if cover_in_live_swap {
            eff_start_image
        } else {
            None
        };
        let next_start_img = if sample.active && sample.start_alpha > 1e-4 {
            if cover_in_live_swap {
                eff_cover_image
            } else {
                eff_start_image
            }
        } else {
            None
        };
        let cur_start_id = engine
            .get_slot(slots.start_image)
            .ok()
            .and_then(|opt| opt.as_ref())
            .map(sk::Image::unique_id);
        if cur_start_id != next_start_img.map(sk::Image::unique_id) {
            engine.set_slot(slots.start_image, next_start_img.cloned())?;
        }
        engine.set_slot(slots.start_matrix, sample.start_matrix)?;
        engine.set_slot(slots.start_alpha, sample.start_alpha)?;

        let next_cover_img = if sample.active && sample.cover_alpha > 1e-4 {
            if cover_in_live_swap {
                live_in_img
            } else {
                eff_cover_image
            }
        } else {
            None
        };
        let cur_cover_id = engine
            .get_slot(slots.cover_image)
            .ok()
            .and_then(|opt| opt.as_ref())
            .map(sk::Image::unique_id);
        if cur_cover_id != next_cover_img.map(sk::Image::unique_id) {
            engine.set_slot(slots.cover_image, next_cover_img.cloned())?;
        }
        engine.set_slot(slots.cover_matrix, sample.cover_matrix)?;
        engine.set_slot(slots.cover_alpha, sample.cover_alpha)?;

        engine.set_slot(slots.decor_matrix, sample.decor_matrix)?;
        engine.set_slot(slots.decor_alpha, sample.decor_alpha)?;

        Ok(sample)
    }

    /// Writes `reading_alpha` (`1 -> 0` fullscreen-in, `0 -> 1` fullscreen-out, `1` still) to `reading_alpha_slot`.
    #[allow(dead_code)]
    pub(crate) fn apply_reading_alpha_slot(
        engine: &mut UiEngine,
        motion: &Motion,
        reading_alpha_slot: Slot<f32>,
    ) -> Result<f32> {
        let alpha = reading_alpha_for_motion(motion);
        engine.set_slot(reading_alpha_slot, alpha)?;
        Ok(alpha)
    }

    /// Resets `<CoverTransitionOverlay>` slots cleanly to their idle state and restores `reading_alpha = 1.0`.
    #[allow(dead_code)]
    pub(crate) fn clear_cover_overlay_slots(
        engine: &mut UiEngine,
        slots: &CoverOverlaySlots,
    ) -> Result<()> {
        let id = sk::Matrix::new_identity();
        engine.set_slot(slots.clip_rect, [0.0; 4])?;
        engine.set_slot(slots.frame_rect, [0.0; 4])?;
        engine.set_slot(slots.frame_radius, 0.0)?;
        engine.set_slot(slots.frame_alpha, 0.0)?;
        if engine
            .get_slot(slots.start_image)
            .ok()
            .is_some_and(Option::is_some)
        {
            engine.set_slot(slots.start_image, None)?;
        }
        engine.set_slot(slots.start_matrix, id)?;
        engine.set_slot(slots.start_alpha, 0.0)?;
        if engine
            .get_slot(slots.cover_image)
            .ok()
            .is_some_and(Option::is_some)
        {
            engine.set_slot(slots.cover_image, None)?;
        }
        engine.set_slot(slots.cover_matrix, id)?;
        engine.set_slot(slots.cover_alpha, 0.0)?;
        engine.set_slot(slots.decor_matrix, id)?;
        engine.set_slot(slots.decor_alpha, 0.0)?;
        engine.set_slot(slots.reading_alpha, 1.0)?;
        Ok(())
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

fn unit_rect_matrix([x, y, w, h]: [f32; 4]) -> sk::Matrix {
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0
    {
        return sk::Matrix::scale((0.0, 0.0));
    }
    sk::Matrix::new_all(w, 0.0, x, 0.0, h, y, 0.0, 0.0, 1.0)
}

/// Computes the exact pixel-1:1 unit-rect transform for a live video frame inside `frame_rect`,
/// matching `StageSurfaceStore::sync_stage` across `"fit"` (contain), `"fill"` (cover), `"16:9"`,
/// `"4:3"`, and horizontal mirror around the frame center.
fn live_stage_matrix(
    frame_rect: [f32; 4],
    img: &sk::Image,
    aspect: &str,
    mirror: bool,
) -> sk::Matrix {
    let [sx, sy, sw, sh] = frame_rect;
    if !sx.is_finite()
        || !sy.is_finite()
        || !sw.is_finite()
        || !sh.is_finite()
        || sw <= 0.0
        || sh <= 0.0
    {
        return sk::Matrix::scale((0.0, 0.0));
    }
    let iw = img.width().max(1) as f32;
    let ih = img.height().max(1) as f32;
    let (dx, dy, dw, dh) = match aspect {
        "fill" => {
            let scale = (sw / iw).max(sh / ih);
            let w = iw * scale;
            let h = ih * scale;
            ((sw - w) * 0.5, (sh - h) * 0.5, w, h)
        }
        "16:9" | "4:3" => {
            let ratio: f32 = if aspect == "16:9" {
                16.0 / 9.0
            } else {
                4.0 / 3.0
            };
            let w = sw.min(sh * ratio);
            let h = w / ratio;
            ((sw - w) * 0.5, (sh - h) * 0.5, w, h)
        }
        _ => {
            let scale = (sw / iw).min(sh / ih);
            let w = iw * scale;
            let h = ih * scale;
            ((sw - w) * 0.5, (sh - h) * 0.5, w, h)
        }
    };
    let left = sx + dx;
    let top = sy + dy;
    if !left.is_finite()
        || !top.is_finite()
        || !dw.is_finite()
        || !dh.is_finite()
        || dw <= 0.0
        || dh <= 0.0
    {
        return sk::Matrix::scale((0.0, 0.0));
    }
    let unit = sk::Matrix::new_all(dw, 0.0, left, 0.0, dh, top, 0.0, 0.0, 1.0);
    if !mirror {
        return unit;
    }
    let flip = sk::Matrix::new_all(-1.0, 0.0, sx * 2.0 + sw, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
    sk::Matrix::concat(&flip, &unit)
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

    fn solid_raster(width: u32, height: u32, rgba: [u8; 4]) -> sk::Image {
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            bytes.extend_from_slice(&rgba);
        }
        lim_image::image_from_rgba8888(width, height, true, &bytes).unwrap()
    }

    fn make_cover_overlay_slots(engine: &mut UiEngine) -> CoverOverlaySlots {
        CoverOverlaySlots {
            clip_rect: engine.create_slot([0.0_f32; 4]),
            frame_rect: engine.create_slot([0.0_f32; 4]),
            frame_radius: engine.create_slot(0.0_f32),
            frame_alpha: engine.create_slot(0.0_f32),
            start_image: engine.create_slot(None::<sk::Image>),
            start_matrix: engine.create_slot(sk::Matrix::new_identity()),
            start_alpha: engine.create_slot(0.0_f32),
            cover_image: engine.create_slot(None::<sk::Image>),
            cover_matrix: engine.create_slot(sk::Matrix::new_identity()),
            cover_alpha: engine.create_slot(0.0_f32),
            decor_matrix: engine.create_slot(sk::Matrix::new_identity()),
            decor_alpha: engine.create_slot(0.0_f32),
            reading_alpha: engine.create_slot(1.0_f32),
        }
    }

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
    fn fullscreen_in_and_out_interpolate_radius_and_reading_alpha_zero_jump() {
        let stage = [0.0, 106.1875, 390.0, 218.375];
        let screen = [0.0, 0.0, 390.0, 844.0];

        // Default flush fullscreen (from_radius = 0, to_radius = 0) stays strictly 0.0 throughout!
        let flush_in = TransitionPlayback {
            spec: TransitionKindSpec::fullscreen(false, stage, screen, 390.0, 844.0),
            composite_cover: false,
            sheets: None,
        };
        for &(ms, y, h) in &[
            (40.0, 54.828125, 520.90625),
            (160.0, 5.71875, 810.265625),
            (319.0, 0.0, 843.984375),
        ] {
            let m = flush_in.sample(ms);
            assert_eq!(m.kind, "fullscreen-in");
            assert_rect_near(m.rect, [0.0, y, 390.0, h], "flush fullscreen-in rect");
            assert_near(m.radius, 0.0, "flush fullscreen-in stays 0 radius");
            let frame = m.fullscreen_frame().expect("fullscreen-in frame");
            assert_eq!(Some(frame.progress), m.fullscreen_progress);
            assert_near(
                reading_alpha_for_motion(&m),
                1.0 - frame.progress,
                "fullscreen-in reading_alpha = 1 - p",
            );
        }

        let flush_out = TransitionPlayback {
            spec: TransitionKindSpec::fullscreen(true, screen, stage, 390.0, 844.0),
            composite_cover: false,
            sheets: None,
        };
        for &(ms, y, h) in &[
            (40.0, 51.34375, 541.453125),
            (160.0, 100.453125, 252.09375),
            (319.0, 106.171875, 218.375),
        ] {
            let m = flush_out.sample(ms);
            assert_eq!(m.kind, "fullscreen-out");
            assert_rect_near(m.rect, [0.0, y, 390.0, h], "flush fullscreen-out rect");
            assert_near(m.radius, 0.0, "flush fullscreen-out stays 0 radius");
            let frame = m.fullscreen_frame().expect("fullscreen-out frame");
            assert_near(
                reading_alpha_for_motion(&m),
                frame.progress,
                "fullscreen-out reading_alpha = p",
            );
        }

        // Explicit non-zero endpoint radii interpolate smoothly via mix(from_radius, to_radius, p).
        let rounded_in = TransitionPlayback {
            spec: TransitionKindSpec::Fullscreen {
                back: false,
                from: stage,
                to: screen,
                from_radius: 4.0,
                to_radius: 0.0,
                w: 390.0,
                h: 844.0,
            },
            composite_cover: false,
            sheets: None,
        };
        assert_near(rounded_in.sample(40.0).radius, 2.065_709, "rounded fullscreen-in 40ms");
        assert_near(rounded_in.sample(319.0).radius, 0.000_004_083_243, "rounded fullscreen-in 319ms");
        assert_near(reading_alpha_for_motion(&flush_in.sample(320.0)), 1.0, "still reading_alpha = 1.0");
        assert_eq!(flush_in.sample(320.0).kind, "none");
        assert_eq!(flush_out.sample(320.0).kind, "none");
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
    fn apply_cover_overlay_slots_drives_cover_out_crossfade_and_resume_continuity() -> Result<()> {
        let mut engine = UiEngine::new();
        let slots = make_cover_overlay_slots(&mut engine);
        let stage_slice = solid_raster(674, 379, [20, 40, 80, 255]);
        let card_cover = solid_raster(640, 360, [220, 120, 40, 255]);
        let card = [32.0, 419.3125, 255.0, 143.4375];
        let stage = [32.0, 118.59375, 674.0, 379.125];

        let cover_out = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: true,
                back: true,
                from: stage,
                to: card,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 0.0,
                to_radius: 16.0,
                from_live: true,
                to_live: false,
                clip_top: 57.0,
                w: 1138.0,
                h: 711.0,
                resume: None,
            },
            composite_cover: false,
            sheets: None,
        };
        let input = CoverOverlayFrameInput {
            start_image: Some(&stage_slice),
            cover_image: Some(&card_cover),
            card_size: Some([card[2], card[3]]),
            stage_aspect: "fit",
            stage_mirror: false,
        };

        // t=0ms: departing stage slice is fully opaque (1.0) on top of fully opaque lower target cover (1.0).
        let m0 = cover_out.sample(0.0);
        let s0 = cover_out.apply_cover_overlay_slots(&mut engine, &m0, &slots, 0.0, input)?;
        assert!(s0.active);
        assert_near(*engine.get_slot(slots.start_alpha)?, 1.0, "cover-out t=0 start_alpha");
        assert_near(*engine.get_slot(slots.cover_alpha)?, 1.0, "cover-out t=0 cover_alpha");
        assert!(engine.get_slot(slots.start_image)?.is_some());
        assert!(engine.get_slot(slots.cover_image)?.is_some());

        // t=40ms (C2-8): lower cover_alpha stays strictly 1.0 while upper start_alpha is in (0, 1),
        // producing 0% dark-backdrop luminance dip on white-over-white crossfade.
        let m40 = cover_out.sample(40.0);
        let s40 = cover_out.apply_cover_overlay_slots(&mut engine, &m40, &slots, 40.0, input)?;
        assert_near(s40.cover_alpha, 1.0, "cover-out t=40 cover_alpha");
        assert!(s40.start_alpha > 0.0 && s40.start_alpha < 1.0);
        assert_near(s40.start_alpha, 20.0 / 27.0, "cover-out t=40 start_alpha");
        let white_composite =
            s40.start_alpha * 1.0 + (1.0 - s40.start_alpha) * (s40.cover_alpha * 1.0);
        assert_near(white_composite, 1.0, "cover-out t=40 zero dark dip");

        // t=60ms: start_alpha smoothly halfway (0.5), target cover remains 1.0 underneath.
        let m60 = cover_out.sample(60.0);
        let s60 = cover_out.apply_cover_overlay_slots(&mut engine, &m60, &slots, 60.0, input)?;
        assert_near(*engine.get_slot(slots.start_alpha)?, 0.5, "cover-out t=60 start_alpha");
        assert_near(*engine.get_slot(slots.cover_alpha)?, 1.0, "cover-out t=60 cover_alpha");
        assert!(engine.get_slot(slots.cover_image)?.is_some());

        // t=120ms: start_alpha reaches 0.0 (releases start_image), target cover is 1.0.
        let m120 = cover_out.sample(120.0);
        let _ = cover_out.apply_cover_overlay_slots(&mut engine, &m120, &slots, 120.0, input)?;
        assert_near(*engine.get_slot(slots.start_alpha)?, 0.0, "cover-out t=120 start_alpha");
        assert_near(*engine.get_slot(slots.cover_alpha)?, 1.0, "cover-out t=120 cover_alpha");
        assert!(engine.get_slot(slots.start_image)?.is_none());

        // t=319.9ms: lands pixel-exact onto card cover with decor_alpha ~ 1.0 and uniform decor scale ~ 1.0.
        let m_end = cover_out.sample(319.9);
        let _ = cover_out.apply_cover_overlay_slots(&mut engine, &m_end, &slots, 319.9, input)?;
        assert_near(*engine.get_slot(slots.cover_alpha)?, 1.0, "cover-out end cover_alpha");
        assert!(*engine.get_slot(slots.decor_alpha)? > 0.99);
        let decor_mat = *engine.get_slot(slots.decor_matrix)?;
        assert!((decor_mat.scale_x() - 1.0).abs() < 1e-3);
        assert!((decor_mat.scale_y() - 1.0).abs() < 1e-3);
        assert!((decor_mat.translate_x() - card[0]).abs() < 0.05);
        assert!((decor_mat.translate_y() - card[1]).abs() < 0.05);

        // Mid-flight interruption at t=60ms preserves exact start_alpha & cover_alpha into reverse cover-in.
        let resume = CoverResume::from_motion_with_overlay(&m60, &s60)
            .expect("cover-out mid-flight produces CoverResume");
        let reversed = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: false,
                back: false,
                from: card,
                to: stage,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 16.0,
                to_radius: 0.0,
                from_live: false,
                to_live: false,
                clip_top: 57.0,
                w: 1138.0,
                h: 711.0,
                resume: Some(resume),
            },
            composite_cover: false,
            sheets: None,
        };
        let rev0 = reversed.sample(0.0);
        let s_rev0 = reversed.apply_cover_overlay_slots(&mut engine, &rev0, &slots, 0.0, input)?;
        assert_near(s_rev0.start_alpha, s60.start_alpha, "reversed t=0 preserves start_alpha");
        assert_near(s_rev0.cover_alpha, s60.cover_alpha, "reversed t=0 preserves cover_alpha");

        // Clearing overlay resets all slots cleanly and restores reading_alpha = 1.0.
        TransitionPlayback::clear_cover_overlay_slots(&mut engine, &slots)?;
        assert_eq!(*engine.get_slot(slots.frame_rect)?, [0.0; 4]);
        assert_near(*engine.get_slot(slots.reading_alpha)?, 1.0, "clear restores reading_alpha");
        assert!(engine.get_slot(slots.start_image)?.is_none());
        assert!(engine.get_slot(slots.cover_image)?.is_none());
        Ok(())
    }

    #[test]
    fn c2_10_non_16_9_live_video_fit_mirror_and_interrupted_resume_continuity() -> Result<()> {
        let mut engine = UiEngine::new();
        let slots = make_cover_overlay_slots(&mut engine);
        // Portrait 9:16 live video entering a 16:9 stage.
        let portrait_live = solid_raster(360, 640, [40, 180, 220, 255]);
        let card_cover = solid_raster(640, 360, [220, 100, 40, 255]);
        let card = [32.0, 420.0, 256.0, 144.0];
        let stage = [32.0, 118.0, 640.0, 360.0];

        let cover_in = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: false,
                back: false,
                from: card,
                to: stage,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 16.0,
                to_radius: 0.0,
                from_live: false,
                to_live: true,
                clip_top: 57.0,
                w: 1138.0,
                h: 711.0,
                resume: None,
            },
            composite_cover: false,
            sheets: None,
        };

        // 1. At t=240ms near landing (`motion.alpha == 0.0`), check `fit` + `mirror = true` matrix
        //    matches StageSurface 1:1 (portrait 9:16 contained inside frame_rect and horizontally flipped).
        let m_end = cover_in.sample(240.0);
        assert!(m_end.alpha < 1.0);
        let [fx, fy, fw, fh] = m_end.rect.expect("cover-in rect");
        let fit_mirror_input = CoverOverlayFrameInput {
            start_image: Some(&portrait_live),
            cover_image: Some(&card_cover),
            card_size: Some([card[2], card[3]]),
            stage_aspect: "fit",
            stage_mirror: true,
        };
        let s_fit_mirror =
            cover_in.apply_cover_overlay_slots(&mut engine, &m_end, &slots, 240.0, fit_mirror_input)?;
        assert!(s_fit_mirror.live_handed_off);
        assert_near(s_fit_mirror.cover_alpha, 1.0, "live lower layer opaque");
        let expected_scale = (fw / 360.0).min(fh / 640.0);
        let expected_w = 360.0 * expected_scale;
        let expected_h = 640.0 * expected_scale;
        let expected_left = fx + (fw - expected_w) * 0.5;
        let expected_top = fy + (fh - expected_h) * 0.5;
        assert_near(
            s_fit_mirror.cover_matrix.scale_x(),
            -expected_w,
            "9:16 fit+mirror negative width",
        );
        assert!(
            (s_fit_mirror.cover_matrix.translate_x() - (expected_left + expected_w)).abs() < 1e-3,
            "9:16 fit+mirror right-edge origin: actual={} expected={}",
            s_fit_mirror.cover_matrix.translate_x(),
            expected_left + expected_w,
        );
        assert_near(
            s_fit_mirror.cover_matrix.scale_y(),
            expected_h,
            "9:16 fit+mirror height",
        );
        assert!(
            (s_fit_mirror.cover_matrix.translate_y() - expected_top).abs() < 1e-3,
            "9:16 fit+mirror top: actual={} expected={}",
            s_fit_mirror.cover_matrix.translate_y(),
            expected_top,
        );
        // Center point (0.5, 0.5) stays pinned to exact stage center under horizontal mirror.
        let center_pt = s_fit_mirror.cover_matrix.map_point(sk::Point::new(0.5, 0.5));
        assert!(
            (center_pt.x - (fx + fw * 0.5)).abs() < 1e-3,
            "mirror center x invariant: actual={} expected={}",
            center_pt.x,
            fx + fw * 0.5,
        );
        assert!(
            (center_pt.y - (fy + fh * 0.5)).abs() < 1e-3,
            "mirror center y invariant: actual={} expected={}",
            center_pt.y,
            fy + fh * 0.5,
        );

        // Also check `"fill"`, `"4:3"`, and `"16:9"` aspect modes against StageSurface formulas.
        let s_fill = cover_in.sample_cover_overlay(
            &m_end,
            240.0,
            CoverOverlayFrameInput {
                stage_aspect: "fill",
                stage_mirror: false,
                ..fit_mirror_input
            },
        );
        let fill_scale = (fw / 360.0).max(fh / 640.0);
        assert_near(s_fill.cover_matrix.scale_x(), 360.0 * fill_scale, "fill width");
        assert_near(s_fill.cover_matrix.scale_y(), 640.0 * fill_scale, "fill height");

        let s_4_3 = cover_in.sample_cover_overlay(
            &m_end,
            240.0,
            CoverOverlayFrameInput {
                stage_aspect: "4:3",
                stage_mirror: false,
                ..fit_mirror_input
            },
        );
        let w43 = fw.min(fh * (4.0 / 3.0));
        assert_near(s_4_3.cover_matrix.scale_x(), w43, "4:3 locked width");
        assert_near(s_4_3.cover_matrix.scale_y(), w43 / (4.0 / 3.0), "4:3 locked height");

        // 2. Mid-handoff interruption at t=80ms (`0 < motion.alpha < 1`, live video already handed off):
        //    reversing into `cover-out` must continue from `portrait_live` with exact fit+mirror
        //    and pixel-continuous alpha (not pop back to `card_cover`), even when `input.start_image` is None!
        let m80 = cover_in.sample(80.0);
        assert!(m80.alpha > 0.0 && m80.alpha < 1.0);
        let s80 =
            cover_in.apply_cover_overlay_slots(&mut engine, &m80, &slots, 80.0, fit_mirror_input)?;
        assert!(s80.live_handed_off);
        assert_eq!(
            engine
                .get_slot(slots.cover_image)?
                .as_ref()
                .map(sk::Image::unique_id),
            Some(portrait_live.unique_id()),
            "cover-in handoff places live video in lower coverImageSlot"
        );
        assert_eq!(
            engine
                .get_slot(slots.start_image)?
                .as_ref()
                .map(sk::Image::unique_id),
            Some(card_cover.unique_id()),
            "cover-in handoff places fading card cover in upper startImageSlot"
        );

        let resume = CoverResume::from_motion_with_overlay_and_images(
            &m80,
            &s80,
            Some(portrait_live.clone()),
            Some(card_cover.clone()),
            s80.live_handed_off,
        )
        .expect("live handoff interruption produces CoverResume");
        assert!(resume.live_handed_off);
        assert_near(
            resume.start_alpha,
            s80.start_alpha,
            "resume start_alpha captures exact upper card cover alpha",
        );
        assert!(resume.to_json().get("startImage").is_none());

        let reversed_out = TransitionPlayback {
            spec: TransitionKindSpec::Cover {
                reverse: true,
                back: true,
                from: stage,
                to: card,
                image: [640.0, 360.0],
                from_scale: 1.0,
                from_radius: 0.0,
                to_radius: 16.0,
                from_live: true,
                to_live: false,
                clip_top: 57.0,
                w: 1138.0,
                h: 711.0,
                resume: Some(resume),
            },
            composite_cover: false,
            sheets: None,
        };
        let rev_input = CoverOverlayFrameInput {
            start_image: None,
            cover_image: Some(&card_cover),
            card_size: Some([card[2], card[3]]),
            stage_aspect: "fit",
            stage_mirror: true,
        };
        let m_rev0 = reversed_out.sample(0.0);
        let s_rev0 =
            reversed_out.apply_cover_overlay_slots(&mut engine, &m_rev0, &slots, 0.0, rev_input)?;
        assert!(
            s_rev0.live_handed_off,
            "reversed cover-out preserves live_handed_off layer order (zero pillarbox pop)"
        );
        assert_near(
            s_rev0.start_alpha,
            s80.start_alpha,
            "reversed cover-out t=0 preserves exact card cover blend weight",
        );
        assert_near(s_rev0.cover_alpha, 1.0, "reversed cover-out t=0 lower live layer stays opaque");
        assert_eq!(
            engine
                .get_slot(slots.cover_image)?
                .as_ref()
                .map(sk::Image::unique_id),
            Some(portrait_live.unique_id()),
            "reversed cover-out keeps live video in lower coverImageSlot over black pillarboxes"
        );
        assert_eq!(
            engine
                .get_slot(slots.start_image)?
                .as_ref()
                .map(sk::Image::unique_id),
            Some(card_cover.unique_id()),
            "reversed cover-out fades real card cover back in on upper startImageSlot"
        );
        // Matrix of live video at t=0 of reversal matches the pre-interruption live matrix 1:1.
        assert_near(
            s_rev0.cover_matrix.scale_x(),
            s80.cover_matrix.scale_x(),
            "reversed live matrix scale_x continuous",
        );
        assert_near(
            s_rev0.cover_matrix.translate_x(),
            s80.cover_matrix.translate_x(),
            "reversed live matrix tx continuous",
        );

        // At t=120ms of reversed cover-out: card cover reaches 1.0 opaque and live slot releases.
        let m_rev120 = reversed_out.sample(120.0);
        let s_rev120 = reversed_out.apply_cover_overlay_slots(
            &mut engine,
            &m_rev120,
            &slots,
            120.0,
            rev_input,
        )?;
        assert_near(s_rev120.start_alpha, 1.0, "reversed cover-out t=120 card cover fully opaque");
        assert_near(s_rev120.cover_alpha, 0.0, "reversed cover-out t=120 lower live released");
        assert!(engine.get_slot(slots.cover_image)?.is_none());
        Ok(())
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
