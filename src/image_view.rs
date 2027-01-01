//! Unified declarative image view specification, role policies, progressive
//! clarity stages, and 160 ms fade-in state shared across every UI surface.

#![forbid(unsafe_code)]

use crate::motion::FrameClock;
use lim_ui_core::{Slot, UiEngine};
use miaobb_native_core::infrastructure::image_variants::ImageSourcePolicy;
pub(crate) use miaobb_native_core::infrastructure::image_variants::ImageTier;
use std::time::Instant;

/// Standard UI reveal duration matching `docs/ui-guidelines.md` (160 ms).
pub const FADE_IN_SECONDS: f32 = 0.16;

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

/// Per-slot 160 ms fade-in clock adhering to reduced-motion and cache-hit zero-flash rules.
#[derive(Default)]
pub struct ImageFade {
    clock: Option<FrameClock>,
    underlay_clock: Option<FrameClock>,
    pub(crate) underlay: Option<Slot<Option<skia_safe::Image>>>,
    pub underlay_fade: Option<Slot<f32>>,
}

impl ImageFade {
    /// Starts a 160 ms fade when an image first arrives asynchronously, or snaps
    /// immediately to `1.0` when satisfied from cache, reduced motion, or disabled policy.
    ///
    /// When upgrading to a higher-clarity image while the previous preview is still mid-fade
    /// (`self.clock` active and unfinished) and `underlay_fade` is bound, transfers the
    /// preview's live fade clock to `underlay_clock` instead of snapping the underlay to `1.0`,
    /// preserving exact composite luminance at `t = 0 ms`.
    pub fn reveal(
        &mut self,
        engine: &mut UiEngine,
        alpha_slot: Slot<f32>,
        from_empty: bool,
        cached: bool,
        allow_fade: bool,
        reduced_motion: bool,
    ) -> anyhow::Result<bool> {
        if !from_empty {
            // Upgrading ThumbHash/Lqip -> Full: keep the ongoing fade (or stay at 1.0)
            // without flashing back to 0.
            return Ok(false);
        }
        if cached || !allow_fade || reduced_motion {
            self.clock = None;
            self.underlay_clock = None;
            engine.set_slot(alpha_slot, 1.0)?;
            if let Some(slot) = self.underlay {
                engine.set_slot(slot, None)?;
            }
            if let Some(u_fade) = self.underlay_fade {
                engine.set_slot(u_fade, 1.0)?;
            }
            return Ok(false);
        }
        if let Some(u_fade) = self.underlay_fade {
            if let Some(prev_clock) = self.clock.take().filter(|c| !c.finished()) {
                let prev_alpha = engine
                    .get_slot(alpha_slot)
                    .ok()
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                if prev_alpha > 1e-4 {
                    self.underlay_clock = Some(prev_clock);
                    engine.set_slot(u_fade, prev_alpha)?;
                } else {
                    self.underlay_clock = None;
                    if let Some(slot) = self.underlay {
                        engine.set_slot(slot, None)?;
                    }
                    engine.set_slot(u_fade, 1.0)?;
                }
            } else {
                self.underlay_clock = None;
                engine.set_slot(u_fade, 1.0)?;
            }
        } else {
            self.underlay_clock = None;
        }
        self.clock = Some(FrameClock::default());
        engine.set_slot(alpha_slot, 0.0)?;
        Ok(true)
    }

    #[must_use]
    pub fn active(&self) -> bool {
        self.clock.as_ref().is_some_and(|c| !c.finished())
            || self.underlay_clock.as_ref().is_some_and(|c| !c.finished())
    }

    /// Advances the fade clock(s) using the current frame presentation instant.
    pub fn tick(
        &mut self,
        engine: &mut UiEngine,
        alpha_slot: Slot<f32>,
        now: Instant,
        reduced_motion: bool,
    ) -> anyhow::Result<bool> {
        if self.clock.is_none() && self.underlay_clock.is_none() {
            return Ok(false);
        }
        if let Some(u_clock) = self.underlay_clock.as_mut() {
            let u_t = if reduced_motion {
                1.0
            } else {
                u_clock.advance(now, FADE_IN_SECONDS)
            };
            let u_eased = u_t * (2.0 - u_t);
            if let Some(u_fade) = self.underlay_fade {
                engine.set_slot(u_fade, u_eased)?;
            }
            if reduced_motion || u_clock.finished() {
                self.underlay_clock = None;
            }
        }
        if let Some(clock) = self.clock.as_mut() {
            let t = if reduced_motion {
                1.0
            } else {
                clock.advance(now, FADE_IN_SECONDS)
            };
            let eased = t * (2.0 - t);
            engine.set_slot(alpha_slot, eased)?;
            if reduced_motion || clock.finished() {
                if let Some(slot) = self.underlay {
                    engine.set_slot(slot, None)?;
                }
                if let Some(u_fade) = self.underlay_fade {
                    engine.set_slot(u_fade, 1.0)?;
                }
                self.clock = None;
                self.underlay_clock = None;
            }
        }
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
        let mut fade = ImageFade::default();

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
        // Step through frames cleanly (FrameClock clamps per-frame dt to 32 ms).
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
            ..ImageFade::default()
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

        engine.destroy_slot(underlay_fade)?;
        engine.destroy_slot(underlay)?;
        engine.destroy_slot(alpha)?;
        Ok(())
    }
}
