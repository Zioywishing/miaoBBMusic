//! Bounded idle GPU shader warmup and offscreen home-page capture executed
//! strictly inside `HostApp::on_gpu_import` using the host's scoped Skia `DirectContext`.
//!
//! Zero `unsafe` code, zero parallel EGL/Ganesh ownership, and complete reset
//! on `on_gpu_context_lost()`.

#![forbid(unsafe_code)]

use lim_ui_core::UiEngine;
use skia_safe::{
    self as sk, AlphaType, BlurStyle, Canvas, ClipOp, Color, ColorType, ImageInfo, MaskFilter,
    Paint, RRect, Rect, Surface, TileMode, gpu,
    gradient::{Colors, Gradient, Interpolation, shaders},
};

use super::App;

const SIDE: i32 = 64;
const COLOR_BYTES: usize = SIDE as usize * SIDE as usize * 4;

#[derive(Clone, Copy)]
enum Pass {
    Hole,
    ReturnShade,
    Shade,
    Rail,
    Border,
    Thumb,
}

// One bounded draw per already-idle callback. A synchronous driver compilation
// can take longer than a vsync, so never drain this list in a loop.
const ENTRY: [(Pass, &str); 5] = [
    (Pass::Hole, "WarmFsHole"),
    (Pass::Shade, "WarmFsShade"),
    (Pass::Rail, "WarmFsRail"),
    (Pass::Border, "WarmFsBorder"),
    (Pass::Thumb, "WarmFsThumb"),
];

const RETURN: (Pass, &str) = (Pass::ReturnShade, "WarmFsReturn");
const DONE: usize = ENTRY.len() + 1;

pub(super) struct GpuWarmup {
    next_fs_pass: usize,
    cover_warmed: bool,
}

impl Default for GpuWarmup {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuWarmup {
    pub(super) const fn new() -> Self {
        Self {
            next_fs_pass: 0,
            cover_warmed: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.next_fs_pass = 0;
        self.cover_warmed = false;
    }

    fn fs_pending(&self, full: bool) -> bool {
        self.next_fs_pass < if full { DONE } else { ENTRY.len() }
    }

    fn step_fullscreen(&mut self, context: &mut gpu::DirectContext, full: bool) {
        if !self.fs_pending(full) {
            return;
        }
        let (pass, name, next) = if full {
            (RETURN.0, RETURN.1, DONE)
        } else {
            let (pass, name) = ENTRY[self.next_fs_pass];
            (pass, name, self.next_fs_pass + 1)
        };
        // Stop on allocation or submission failure. Normal rendering will still
        // compile any missing programs when the controls need them.
        self.next_fs_pass = DONE;
        if context.abandoned() || context.is_device_lost() {
            return;
        }
        let free = context
            .resource_cache_limit()
            .saturating_sub(context.resource_cache_usage().resource_bytes);
        if free < COLOR_BYTES {
            return;
        }
        let _scope = lim_ui_core::profile::scope(name);
        let info = ImageInfo::new((SIDE, SIDE), ColorType::RGBA8888, AlphaType::Premul, None);
        let Some(mut scratch) = gpu::surfaces::render_target(
            context,
            gpu::Budgeted::Yes,
            &info,
            0,
            gpu::SurfaceOrigin::BottomLeft,
            Some(&crate::surface_props()),
            false,
            false,
        ) else {
            return;
        };
        pass.draw(scratch.canvas());
        if context
            .flush_and_submit_surface(&mut scratch, gpu::SyncCpu::No)
            .is_ok()
        {
            self.next_fs_pass = next;
        }
    }

    fn warm_cover(&mut self, context: &mut gpu::DirectContext, page: &mut Surface) {
        self.cover_warmed = true;
        if context.abandoned()
            || context.is_device_lost()
            || context
                .resource_cache_limit()
                .saturating_sub(context.resource_cache_usage().resource_bytes)
                < COLOR_BYTES
        {
            return;
        }
        let _scope = lim_ui_core::profile::scope("WarmCover");
        let info = ImageInfo::new((SIDE, SIDE), ColorType::RGBA8888, AlphaType::Premul, None);
        let Some(mut tile) = gpu::surfaces::render_target(
            context,
            gpu::Budgeted::Yes,
            &info,
            0,
            gpu::SurfaceOrigin::BottomLeft,
            Some(&crate::surface_props()),
            false,
            false,
        ) else {
            return;
        };
        let image = page.image_snapshot();
        let canvas = tile.canvas();
        canvas.draw_image(&image, (0., 0.), None);
        let mut paint = Paint::default();
        paint.set_alpha_f(0.6);
        canvas.draw_image(&image, (0., 0.), Some(&paint));
        let bounds = Rect::from_xywh(3.25, 8., 55.5, 38.);
        canvas.clip_rrect(RRect::new_rect_xy(bounds, 7., 7.), ClipOp::Intersect, true);
        canvas.draw_image_rect_with_sampling_options(
            &image,
            None,
            bounds,
            sk::FilterMode::Linear,
            &paint,
        );
        let _ = context.flush_and_submit_surface(&mut tile, gpu::SyncCpu::No);
    }
}

impl Pass {
    fn draw(self, canvas: &Canvas) {
        canvas.clear(Color::TRANSPARENT);
        // overlay_motion::stage_matrix scales X and Y independently during
        // fullscreen entry. Uniform scaling misses the ellipse programs.
        canvas.scale((1.45, 1.24));
        let mut paint = Paint::default();
        match self {
            Self::Hole => {
                let bounds = Rect::from_xywh(2.5, 2.5, 36., 32.);
                canvas.clip_rrect(RRect::new_rect_xy(bounds, 5., 5.), ClipOp::Intersect, true);
                paint.set_blend_mode(sk::BlendMode::Clear);
                canvas.draw_rect(bounds, &paint);
            }
            Self::Shade | Self::ReturnShade => {
                if matches!(self, Self::ReturnShade) {
                    canvas.clip_rrect(
                        RRect::new_rect_xy(Rect::from_wh(36., 46.), 12., 12.),
                        ClipOp::Intersect,
                        true,
                    );
                }
                let base = Color::from_rgb(10, 11, 14);
                let colors = [
                    base.with_a(199).into(),
                    base.with_a(61).into(),
                    base.with_a(0).into(),
                ];
                let gradient = Gradient::new(
                    Colors::new(&colors, Some(&[0., 0.65, 1.]), TileMode::Clamp, None),
                    Interpolation::default(),
                );
                paint.set_shader(shaders::linear_gradient(
                    ((0., 0.), (0., 30.)),
                    &gradient,
                    None,
                ));
                canvas.draw_rect(Rect::from_wh(36., 30.), &paint);
            }
            Self::Rail => {
                paint.set_anti_alias(true);
                canvas.draw_round_rect(Rect::from_xywh(1., 1., 40., 3.), 1.5, 1.5, &paint);
            }
            Self::Border => {
                paint
                    .set_anti_alias(true)
                    .set_stroke(true)
                    .set_stroke_width(1.);
                canvas.draw_round_rect(Rect::from_xywh(1.5, 1.5, 35., 35.), 17.5, 17.5, &paint);
            }
            Self::Thumb => {
                let knob = RRect::new_rect_xy(Rect::from_xywh(7., 7., 12., 12.), 6., 6.);
                canvas.clip_rrect(knob, ClipOp::Difference, true);
                paint.set_anti_alias(true).set_mask_filter(MaskFilter::blur(
                    BlurStyle::Normal,
                    2.,
                    true,
                ));
                canvas.draw_round_rect(Rect::from_xywh(7., 8., 12., 12.), 6., 6., &paint);
            }
        }
    }
}

impl App {
    /// Opportunistically executes at most one bounded GPU warmup / offscreen page
    /// capture step when the scene is settled and a hardware `DirectContext` is active.
    pub(super) fn step_gpu_warmup(
        &mut self,
        engine: &mut UiEngine,
        ctx: &mut gpu::DirectContext,
    ) {
        if self.pointer.is_some()
            || self.reduced
            || self.modal.is_some()
            || self.toast.is_some()
            || self.notice.is_some()
            || !self.settled()
            || self
                .scene
                .lanes
                .values()
                .any(|lane| lane.state.is_dragging() || lane.state.is_animating())
        {
            return;
        }
        if ctx.abandoned() || ctx.is_device_lost() {
            return;
        }
        if let Some((page, blurred)) = &mut self.prepared_page {
            if !self.gpu_warmup.cover_warmed {
                self.gpu_warmup.warm_cover(ctx, page);
            } else if blurred.is_none()
                && self.screen.route.name == "home"
                && matches!(
                    self.settings["glassMode"].as_str(),
                    None | Some("auto" | "liquid")
                )
            {
                let source = page.image_snapshot();
                *blurred =
                    crate::search_ui::soften_image_with_context(Some(ctx), source, self.dpr);
                if ctx.flush_and_submit().is_err() {
                    *blurred = None;
                }
            }
            return;
        }
        if self.media.playing() {
            let status = &self.player.status;
            let full = self.fullscreen();
            if self.w > 750.
                && self.in_stage()
                && !self.pip
                && self.media.rect.is_some()
                && status.video_ready
                && !status.live
                && !status.audio_only
                && !status.loading
                && status.error.is_none()
                && self.gpu_warmup.fs_pending(full)
            {
                self.gpu_warmup.step_fullscreen(ctx, full);
            }
            return;
        }
        if !matches!(
            self.screen.route.name,
            "home" | "ranking" | "search" | "favorites" | "later" | "history"
        ) || !self.scene.images.iter().any(|i| i.card.is_some())
        {
            return;
        }
        let Some((palette, _)) = self.retained else {
            return;
        };
        let [pw, ph] = self.physical_size();
        let (Ok(w), Ok(h)) = (i32::try_from(pw), i32::try_from(ph)) else {
            return;
        };
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > super::cover::MAX_PIXELS {
            return;
        }
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Premul, None);
        let Some(mut page) = gpu::surfaces::render_target(
            ctx,
            gpu::Budgeted::Yes,
            &info,
            0,
            gpu::SurfaceOrigin::BottomLeft,
            Some(&crate::surface_props()),
            false,
            false,
        ) else {
            return;
        };
        if self
            .scene
            .capture_page_offscreen(engine, page.canvas(), palette.bg)
            .is_ok()
            && ctx
                .flush_and_submit_surface(&mut page, gpu::SyncCpu::No)
                .is_ok()
        {
            self.prepared_page = Some((page, None));
        }
    }
}
