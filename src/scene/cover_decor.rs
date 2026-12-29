//! The card and the moving poster share the same recorded badges. Only the
//! anchors move with the corners. Text is shaped once at its normal size.
use super::{fill, scale_alpha};
use skia_safe::{self as sk, Color, Rect};

pub struct CoverBadge {
    picture: sk::Picture,
    width: f32,
    height: f32,
    inset: f32,
    bottom: f32,
}

impl CoverBadge {
    pub fn new(
        size: (f32, f32),
        insets: (f32, f32),
        radius: f32,
        shade: Color,
        paint: impl FnOnce(&sk::Canvas),
    ) -> Option<Self> {
        let (width, height) = size;
        let mut recorder = sk::PictureRecorder::new();
        let rect = Rect::from_wh(width, height);
        let canvas = recorder.begin_recording(rect, false);
        canvas.draw_round_rect(rect, radius, radius, &fill(shade));
        paint(canvas);
        Some(Self {
            picture: recorder.finish_recording_as_picture(None)?,
            width,
            height,
            inset: insets.0,
            bottom: insets.1,
        })
    }

    fn draw(&self, c: &sk::Canvas, w: f32, h: f32, right: bool, alpha: f32) {
        let x = if right {
            w - self.width - self.inset
        } else {
            self.inset
        };
        let y = h - self.height - self.bottom;
        let mut paint = sk::Paint::default();
        paint.set_alpha_f(alpha);
        c.draw_picture(
            &self.picture,
            Some(&sk::Matrix::translate((x, y))),
            (alpha < 1.).then_some(&paint),
        );
    }
}

#[derive(Default)]
pub struct CoverDecor {
    pub left: Option<CoverBadge>,
    pub right: Option<CoverBadge>,
    pub progress: Option<(f32, Color)>,
    pub border: Color,
    pub tint: Option<Color>,
}

pub fn border(c: &sk::Canvas, w: f32, h: f32, radius: f32, color: Color) {
    let mut paint = fill(color);
    paint.set_stroke(true).set_stroke_width(1.);
    let r = (radius - 0.5).max(0.);
    c.draw_round_rect(Rect::from_xywh(0.5, 0.5, w - 1., h - 1.), r, r, &paint);
}

impl CoverDecor {
    pub fn draw(&self, c: &sk::Canvas, w: f32, h: f32, radius: f32, alpha: f32) {
        if alpha <= 0. {
            return;
        }
        let bounds = Rect::from_wh(w, h);
        if let Some((progress, accent)) = self.progress {
            c.save();
            c.clip_rrect(sk::RRect::new_rect_xy(bounds, radius, radius), None, true);
            let track = Color::from_argb(148, 14, 15, 18);
            for (portion, color) in [(1., track), (progress, accent)] {
                c.draw_rect(
                    Rect::from_xywh(0., h - 3., w * portion, 3.),
                    &fill(scale_alpha(color, alpha)),
                );
            }
            c.restore();
        }
        if let Some(left) = &self.left {
            left.draw(c, w, h, false, alpha);
        }
        if let Some(right) = &self.right {
            right.draw(c, w, h, true, alpha);
        }
        border(c, w, h, radius, scale_alpha(self.border, alpha));
        if let Some(tint) = self.tint {
            c.draw_round_rect(bounds, radius, radius, &fill(scale_alpha(tint, alpha)));
        }
    }
}
