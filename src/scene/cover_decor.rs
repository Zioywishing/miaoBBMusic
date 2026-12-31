//! Shared cover decoration overlay (progress stripe, border, tint) during
//! shared-element cover transitions.
use super::{fill, scale_alpha};
use skia_safe::{self as sk, Color, Rect};

#[derive(Default)]
pub struct CoverDecor {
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
        border(c, w, h, radius, scale_alpha(self.border, alpha));
        if let Some(tint) = self.tint {
            c.draw_round_rect(bounds, radius, radius, &fill(scale_alpha(tint, alpha)));
        }
    }
}
