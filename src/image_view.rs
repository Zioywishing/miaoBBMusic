//! Unified declarative image view specification, role policies, progressive
//! clarity stages, and 160 ms fade-in state shared across every UI surface.

#![forbid(unsafe_code)]

use lim_motion_rquickjs::{TweenController, TweenPayload};
use lim_ui_core::{Slot, UiEngine};
use miaobb_native_core::infrastructure::image_variants::ImageSourcePolicy;
pub(crate) use miaobb_native_core::infrastructure::image_variants::ImageTier;
use std::time::Instant;

/// Monotonic progressive loading clarity stage for a mounted image slot.
///
/// Transitions are strictly non-decreasing (`Empty -> ThumbHash -> Lqip -> Full`)
/// so a higher-resolution frame is never overwritten by a blurrier placeholder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImageStage {
    #[default]
    Empty = 0,
    ThumbHash = 1,
    Lqip = 2,
    Full = 3,
}

impl ImageStage {
    #[must_use]
    pub const fn is_full(self) -> bool {
        matches!(self, Self::Full)
    }

    #[must_use]
    pub const fn has_visual(self) -> bool {
        !matches!(self, Self::Empty)
    }
}

/// Semantic role of an image across the application.
///
/// Callers declare *what* the image represents instead of hardcoding CDN URLs,
/// progressive flags, fade durations, or resize tiers per screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageRole {
    /// Feed, ranking, search, library, watch, and live card covers & hero stages.
    Cover,
    /// Dynamic gallery tiles, reply attachments, and article illustrations.
    Photo,
    /// Comment thumbnails and adjacent gallery slides never request an original.
    Thumbnail,
    /// Fullscreen zoomable image viewer: opens with any cached lower tier and upgrades to Original.
    Viewer,
    /// User / creator avatars: small tier, skips LQIP roundtrip, preserves backdrop.
    Avatar,
    /// Inline / panel emotes: compact tier, preserves animation/alpha, crisp no-fade reveal.
    Emote,
    /// Player scrub timeline thumbnails: immediate swap with no LQIP or fade.
    Scrub,
    /// Login QR code SVG: exact nearest-neighbor rasterization without scaling or fade.
    Qr,
    /// Non-UI system artwork (e.g. Android MediaSession lockscreen/notification cover).
    #[allow(dead_code)]
    Artwork,
}

/// Policy automatically derived from an [`ImageRole`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImagePolicy {
    pub source: ImageSourcePolicy,
    pub progressive: bool,
    pub fade_in: bool,
    pub contain: bool,
    pub preserve_animation: bool,
    pub allow_thumb_preview: bool,
    pub nearest_sampling: bool,
    pub is_qr: bool,
}

impl ImageRole {
    #[must_use]
    pub const fn policy(self) -> ImagePolicy {
        match self {
            Self::Cover => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: true,
                fade_in: true,
                contain: false,
                preserve_animation: false,
                allow_thumb_preview: true,
                nearest_sampling: false,
                is_qr: false,
            },
            Self::Photo | Self::Thumbnail => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: true,
                fade_in: true,
                contain: false,
                preserve_animation: false,
                allow_thumb_preview: false,
                nearest_sampling: false,
                is_qr: false,
            },
            Self::Viewer => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: true,
                fade_in: true,
                contain: true,
                preserve_animation: false,
                allow_thumb_preview: false,
                nearest_sampling: false,
                is_qr: false,
            },
            Self::Avatar => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: false,
                fade_in: true,
                contain: false,
                preserve_animation: false,
                allow_thumb_preview: false,
                nearest_sampling: false,
                is_qr: false,
            },
            Self::Emote => ImagePolicy {
                source: ImageSourcePolicy::OriginalFirst,
                progressive: false,
                fade_in: false,
                contain: true,
                preserve_animation: true,
                allow_thumb_preview: false,
                nearest_sampling: false,
                is_qr: false,
            },
            Self::Scrub => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: false,
                fade_in: false,
                contain: false,
                preserve_animation: false,
                allow_thumb_preview: false,
                nearest_sampling: false,
                is_qr: false,
            },
            Self::Qr => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: false,
                fade_in: false,
                contain: true,
                preserve_animation: false,
                allow_thumb_preview: false,
                nearest_sampling: true,
                is_qr: true,
            },
            Self::Artwork => ImagePolicy {
                source: ImageSourcePolicy::Negotiated,
                progressive: false,
                fade_in: false,
                contain: false,
                preserve_animation: false,
                allow_thumb_preview: false,
                nearest_sampling: false,
                is_qr: false,
            },
        }
    }

    /// Selects the quantized CDN/cache tier for this role at logical size `(w, h)` and `dpr`.
    #[must_use]
    pub fn target_tier(self, w: f32, h: f32, dpr: f32) -> ImageTier {
        let scale = if dpr.is_finite() && dpr > 0.0 {
            dpr.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let max_px = w.max(h).max(0.0) * scale;
        match self {
            Self::Qr | Self::Viewer | Self::Scrub => ImageTier::Original,
            Self::Emote | Self::Avatar | Self::Thumbnail => ImageTier::Small,
            Self::Artwork => ImageTier::Medium,
            Self::Cover | Self::Photo => ImageTier::from_physical_edge(max_px),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RevealSpec {
    pub duration_secs: f32,
    pub curve: lim_motion::TweenCurve,
}

/// The binding owns the two slot controllers. Moving the preview controller
/// preserves its origin and current sample across a texture replacement.
#[derive(Default)]
pub(crate) struct ImageFade {
    spec: Option<RevealSpec>,
    foreground: Option<TweenController>,
    preview: Option<TweenController>,
    pub(crate) underlay: Option<Slot<Option<skia_safe::Image>>>,
    pub(crate) underlay_fade: Option<Slot<f32>>,
}

impl ImageFade {
    pub(crate) fn new(spec: Option<RevealSpec>) -> Self {
        Self {
            spec,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self::new(Some(RevealSpec {
            duration_secs: 160. / 1000.,
            curve: lim_motion::TweenCurve::cubic_bezier(1. / 3., 2. / 3., 2. / 3., 1.).unwrap(),
        }))
    }

    pub(crate) fn cancel(&mut self) {
        self.foreground = None;
        self.preview = None;
    }

    fn finish(&mut self, engine: &mut UiEngine, alpha: Slot<f32>) -> anyhow::Result<()> {
        engine.set_slot(alpha, 1.0)?;
        if let Some(slot) = self.underlay {
            engine.set_slot(slot, None)?;
        }
        if let Some(slot) = self.underlay_fade {
            engine.set_slot(slot, 1.0)?;
        }
        self.cancel();
        Ok(())
    }

    pub fn reveal(
        &mut self,
        engine: &mut UiEngine,
        alpha: Slot<f32>,
        restart: bool,
        cached: bool,
        allow_fade: bool,
        reduced_motion: bool,
    ) -> anyhow::Result<bool> {
        if !restart && allow_fade && !reduced_motion {
            return Ok(false);
        }
        let Some(spec) = self
            .spec
            .filter(|s| s.duration_secs > 0. && !cached && allow_fade && !reduced_motion)
        else {
            self.finish(engine, alpha)?;
            return Ok(false);
        };

        if let Some(target) = self.underlay_fade {
            self.preview = self.foreground.take();
            if let Some(run) = &mut self.preview {
                let TweenPayload::Scalar { slot, current, .. } = &mut run.payload else {
                    unreachable!("only scalar opacity controllers are created")
                };
                *slot = target;
                engine.set_slot(target, *current)?;
            } else {
                engine.set_slot(target, 1.0)?;
            }
        }
        self.foreground = Some(TweenController::start_scalar(
            engine,
            alpha,
            0.,
            1.,
            spec.duration_secs,
            spec.curve,
        )?);
        Ok(true)
    }

    #[must_use]
    pub fn active(&self) -> bool {
        self.foreground.is_some()
    }

    pub fn tick(
        &mut self,
        engine: &mut UiEngine,
        alpha: Slot<f32>,
        now: Instant,
        reduced_motion: bool,
    ) -> anyhow::Result<bool> {
        let Some(run) = &mut self.foreground else {
            return Ok(false);
        };
        if !reduced_motion {
            if let Some(preview) = &mut self.preview {
                preview.step_at(engine, now)?;
                if !preview.is_active() {
                    self.preview = None;
                }
            }
            run.step_at(engine, now)?;
            if run.is_active() {
                return Ok(true);
            }
        }
        self.finish(engine, alpha)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn role_policies_and_tier_buckets_cover_every_image_surface() {
        assert!(ImageRole::Cover.policy().progressive);
        assert!(ImageRole::Cover.policy().fade_in);
        assert!(ImageRole::Photo.policy().progressive);
        assert!(ImageRole::Viewer.policy().contain);
        assert!(!ImageRole::Avatar.policy().progressive);
        assert!(ImageRole::Emote.policy().preserve_animation);
        assert!(!ImageRole::Emote.policy().fade_in);
        assert_eq!(
            ImageRole::Emote.policy().source,
            ImageSourcePolicy::OriginalFirst
        );
        for role in [
            ImageRole::Avatar,
            ImageRole::Cover,
            ImageRole::Photo,
            ImageRole::Scrub,
            ImageRole::Viewer,
            ImageRole::Artwork,
            ImageRole::Qr,
        ] {
            assert_eq!(role.policy().source, ImageSourcePolicy::Negotiated);
        }
        assert!(!ImageRole::Scrub.policy().fade_in);
        assert!(ImageRole::Qr.policy().nearest_sampling);
        assert!(ImageRole::Qr.policy().is_qr);

        assert_eq!(
            ImageRole::Thumbnail.target_tier(420., 760., 4.),
            ImageTier::Small
        );
        assert_eq!(
            ImageRole::Qr.target_tier(200., 200., 2.),
            ImageTier::Original
        );
        assert_eq!(
            ImageRole::Viewer.target_tier(800., 600., 2.),
            ImageTier::Original
        );
        assert_eq!(
            ImageRole::Avatar.target_tier(48., 48., 3.),
            ImageTier::Small
        );
        assert_eq!(ImageRole::Emote.target_tier(24., 24., 2.), ImageTier::Small);
        assert_eq!(ImageRole::Cover.target_tier(220., 124., 2.), ImageTier::Medium);
        assert_eq!(ImageRole::Cover.target_tier(640., 360., 2.), ImageTier::Large);
    }

    #[test]
    fn fade_in_respects_cache_hits_reduced_motion_and_progressive_upgrades() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let alpha = engine.create_slot(1.0_f32);
        let mut fade = ImageFade::for_test();

        // Synchronous cache hit snaps to 1.0 with zero animation.
        assert!(!fade.reveal(&mut engine, alpha, true, true, true, false)?);
        assert!(!fade.active());
        assert_eq!(*engine.get_slot(alpha)?, 1.0);

        // Async arrival starts at 0.0 and eases smoothly over 160 ms.
        assert!(fade.reveal(&mut engine, alpha, true, false, true, false)?);
        assert!(fade.active());
        assert_eq!(*engine.get_slot(alpha)?, 0.0);

        let t0 = Instant::now();
        assert!(fade.tick(&mut engine, alpha, t0, false)?);
        assert_eq!(*engine.get_slot(alpha)?, 0.0);
        // Step through samples from the shared presentation clock.
        let mut t = t0;
        for _ in 0..3 {
            t += Duration::from_millis(25);
            fade.tick(&mut engine, alpha, t, false)?;
        }
        let mid = *engine.get_slot(alpha)?;
        assert!(mid > 0.4 && mid < 1.0);

        // Progressive upgrade (from_empty = false) must NOT reset alpha back to 0.
        assert!(!fade.reveal(&mut engine, alpha, false, false, true, false)?);
        assert_eq!(*engine.get_slot(alpha)?, mid);

        for _ in 0..6 {
            t += Duration::from_millis(25);
            fade.tick(&mut engine, alpha, t, false)?;
        }
        assert!(!fade.active());
        assert_eq!(*engine.get_slot(alpha)?, 1.0);

        // Reduced motion skips fade immediately.
        assert!(!fade.reveal(&mut engine, alpha, true, false, true, true)?);
        assert!(!fade.active());
        assert_eq!(*engine.get_slot(alpha)?, 1.0);

        engine.destroy_slot(alpha)?;
        Ok(())
    }

    #[test]
    fn c2_16_mid_fade_upgrade_hands_off_underlay_fade_with_zero_brightness_jump()
    -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let alpha = engine.create_slot(1.0_f32);
        let underlay = engine.create_slot(None::<skia_safe::Image>);
        let underlay_fade = engine.create_slot(1.0_f32);
        let mut fade = ImageFade {
            underlay: Some(underlay),
            underlay_fade: Some(underlay_fade),
            ..ImageFade::for_test()
        };

        // 1. Async preview arrives and fades for 40 ms (progress = 0.25, eased = 0.4375).
        assert!(fade.reveal(&mut engine, alpha, true, false, true, false)?);
        let t0 = Instant::now();
        fade.tick(&mut engine, alpha, t0, false)?;
        fade.tick(&mut engine, alpha, t0 + Duration::from_millis(20), false)?;
        fade.tick(&mut engine, alpha, t0 + Duration::from_millis(40), false)?;
        let preview_alpha = *engine.get_slot(alpha)?;
        assert!(
            (preview_alpha - 0.4375).abs() < 1e-4,
            "expected preview alpha ~0.4375 at 40ms, got {preview_alpha}"
        );

        // 2. Full original arrives mid-fade: underlay_fade must inherit exact preview_alpha
        //    (NOT jump to 1.0) while main alpha resets to 0.0 -> composite luminance delta == 0.
        let dummy = lim_image::image_from_rgba8888(1, 1, true, &[255, 255, 255, 255]).unwrap();
        engine.set_slot(underlay, Some(dummy))?;
        assert!(fade.reveal(&mut engine, alpha, true, false, true, false)?);
        let u0 = *engine.get_slot(underlay_fade)?;
        let m0 = *engine.get_slot(alpha)?;
        assert!((u0 - preview_alpha).abs() < 1e-6);
        assert_eq!(m0, 0.0);
        let composite_t0 = m0 + (1.0 - m0) * u0;
        assert!((composite_t0 - preview_alpha).abs() < 1e-6);

        // 3. Advancing ticks steps BOTH underlay_fade (towards 1.0) and main alpha (0 -> 1).
        let mut t = t0 + Duration::from_millis(40);
        for _ in 0..4 {
            t += Duration::from_millis(20);
            fade.tick(&mut engine, alpha, t, false)?;
        }
        let u_mid = *engine.get_slot(underlay_fade)?;
        let m_mid = *engine.get_slot(alpha)?;
        assert!(u_mid > preview_alpha && u_mid <= 1.0);
        assert!(m_mid > 0.0 && m_mid < 1.0);
        assert!(engine.get_slot(underlay)?.is_some());

        // 4. Completing full 160 ms fade clears underlay and resets underlay_fade = 1.0.
        for _ in 0..8 {
            t += Duration::from_millis(20);
            fade.tick(&mut engine, alpha, t, false)?;
        }
        assert!(!fade.active());
        assert_eq!(*engine.get_slot(alpha)?, 1.0);
        assert!(engine.get_slot(underlay)?.is_none());
        assert_eq!(*engine.get_slot(underlay_fade)?, 1.0);

        // Reduced motion during a second handoff settles both slots immediately.
        assert!(fade.reveal(&mut engine, alpha, true, false, true, false)?);
        fade.tick(&mut engine, alpha, t, false)?;
        t += Duration::from_millis(40);
        fade.tick(&mut engine, alpha, t, false)?;
        let preview = lim_image::image_from_rgba8888(1, 1, true, &[255, 0, 0, 255]).unwrap();
        engine.set_slot(underlay, Some(preview))?;
        assert!(fade.reveal(&mut engine, alpha, true, false, true, false)?);
        assert!(fade.tick(&mut engine, alpha, t, true)?);
        assert!(!fade.active());
        assert_eq!(*engine.get_slot(alpha)?, 1.0);
        assert!(engine.get_slot(underlay)?.is_none());
        assert_eq!(*engine.get_slot(underlay_fade)?, 1.0);

        engine.destroy_slot(underlay_fade)?;
        engine.destroy_slot(underlay)?;
        engine.destroy_slot(alpha)?;
        Ok(())
    }
}
