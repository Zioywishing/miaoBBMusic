//! Exercise the fullscreen controls' Ganesh programs on this DirectContext.
//! Never import a driver binary or keep a surface across EGL detach.
use skia_safe::{
    AlphaType, BlurStyle, Canvas, ClipOp, Color, ColorType, ImageInfo, MaskFilter, Paint, RRect,
    Rect, TileMode, gpu,
    gradient::{Colors, Gradient, Interpolation, shaders},
};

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

// One bounded draw per already idle callback. A synchronous driver compilation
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

pub(super) struct Warmup {
    next: usize,
}

impl Warmup {
    pub(super) fn new(samples: i32) -> Self {
        // The window normally has no MSAA. Other configurations may select
        // different Ganesh programs and would need a different scratch target.
        Self {
            next: if samples <= 1 { 0 } else { DONE },
        }
    }

    pub(super) fn pending(&self, full: bool) -> bool {
        self.next < if full { DONE } else { ENTRY.len() }
    }

    pub(super) fn step(&mut self, context: &mut gpu::DirectContext, full: bool) {
        if !self.pending(full) {
            return;
        }
        // Only pay for the return shader after a real fullscreen entry.
        // A quick tap may have consumed some or all of the entry programs
        // before the idle callbacks. Never catch up those passes here.
        let (pass, name, next) = if full {
            (RETURN.0, RETURN.1, DONE)
        } else {
            let (pass, name) = ENTRY[self.next];
            (pass, name, self.next + 1)
        };
        // Stop on allocation or submission failure. Normal rendering will
        // still compile any missing programs when the controls need them.
        self.next = DONE;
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
            self.next = next;
        }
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
                // stage_picture clears through a small animated corner (0..4 dp).
                // The 12 dp inline corner and the colored rail use other programs.
                let bounds = Rect::from_xywh(2.5, 2.5, 36., 32.);
                canvas.clip_rrect(RRect::new_rect_xy(bounds, 5., 5.), ClipOp::Intersect, true);
                paint.set_blend_mode(skia_safe::BlendMode::Clear);
                canvas.draw_rect(bounds, &paint);
            }
            Self::Shade | Self::ReturnShade => {
                // The inline footer is clipped under the nonuniform return
                // transform. Its elliptical clip differs from both endpoints.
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
                // controls/progress.rs: cut the knob out of its blurred shadow.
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
