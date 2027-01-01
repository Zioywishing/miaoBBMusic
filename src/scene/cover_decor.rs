//! Shared cover decoration overlay (progress stripe, corner badges, border,
//! tint) during shared-element cover transitions.
//!
//! Purely presentational: receives already-formatted badge strings and colors
//! from TS `VideoCard` props (`CoverDecorSpec`) and draws them onto the flying
//! `PosterOverlay` during `cover-in` / `cover-out` flights with exact pixel
//! geometry parity.

#![forbid(unsafe_code)]

use super::{fill, scale_alpha};
use skia_safe::{
    self as sk, Color, FontStyle, PaintCap, PaintJoin, PathBuilder, Rect,
    font_style::{Slant, Weight, Width},
    textlayout::{FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};

const FONT_FAMILIES: &[&str] = &["Noto Sans CJK SC", "Noto Sans", "sans-serif"];
const DEFAULT_BADGE_SHADE: Color = Color::from_argb(0xB8, 0x0E, 0x0F, 0x12);
const DEFAULT_PROGRESS_COLOR: Color = Color::from_rgb(0xFB, 0x72, 0x99);
const DEFAULT_BORDER_COLOR: Color = Color::from_argb(20, 0x0F, 0x17, 0x2A);
const BADGE_FONT_SIZE: f32 = 11.0;
const BADGE_LINE_HEIGHT_RATIO: f32 = 1.35;
const BADGE_ICON_SIZE: f32 = 12.0;
const BADGE_ICON_GAP: f32 = 3.0;

/// Purely presentational cover decoration spec supplied by TS card components.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverDecorSpec {
    pub left_text: Option<String>,
    pub left_icon: bool,
    pub right_text: Option<String>,
    pub top_left_text: Option<String>,
    pub badge_inset: f32,
    pub badge_radius: f32,
    pub badge_font_size: f32,
    pub badge_shade: Color,
    pub progress: Option<f32>,
    pub progress_color: Color,
    pub progress_track: Option<Color>,
    pub progress_height: f32,
    pub progress_inset_x: f32,
    pub progress_bottom: f32,
    pub progress_radius: f32,
    pub border: Color,
    pub tint: Option<Color>,
}

impl Default for CoverDecorSpec {
    fn default() -> Self {
        Self {
            left_text: None,
            left_icon: false,
            right_text: None,
            top_left_text: None,
            badge_inset: 6.0,
            badge_radius: 6.0,
            badge_font_size: BADGE_FONT_SIZE,
            badge_shade: DEFAULT_BADGE_SHADE,
            progress: None,
            progress_color: DEFAULT_PROGRESS_COLOR,
            progress_track: None,
            progress_height: 3.0,
            progress_inset_x: 0.0,
            progress_bottom: 0.0,
            progress_radius: 0.0,
            border: DEFAULT_BORDER_COLOR,
            tint: None,
        }
    }
}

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
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return None;
        }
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

    fn draw(&self, c: &sk::Canvas, w: f32, h: f32, right: bool, top: bool, alpha: f32) {
        let x = if right {
            w - self.width - self.inset
        } else {
            self.inset
        };
        let y = if top {
            self.bottom
        } else {
            h - self.height - self.bottom
        };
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
    pub top_left: Option<CoverBadge>,
    /// `(ratio, color, height, inset_x, bottom, radius)`
    pub progress: Option<(f32, Color, f32, f32, f32, f32)>,
    pub progress_track: Option<Color>,
    pub border: Color,
    pub tint: Option<Color>,
}

pub fn border(c: &sk::Canvas, w: f32, h: f32, radius: f32, color: Color) {
    if color.a() == 0 || w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut paint = fill(color);
    paint.set_stroke(true).set_stroke_width(1.);
    let r = (radius - 0.5).max(0.);
    c.draw_round_rect(Rect::from_xywh(0.5, 0.5, w - 1., h - 1.), r, r, &paint);
}

fn shape_badge_paragraph(
    fonts: &FontCollection,
    text: &str,
    font_size: f32,
    weight: i32,
) -> Paragraph {
    let mut style = ParagraphStyle::new();
    style.set_max_lines(1);
    style.set_text_align(TextAlign::Left);
    let mut ts = TextStyle::new();
    ts.set_font_families(FONT_FAMILIES)
        .set_font_size(font_size)
        .set_height(BADGE_LINE_HEIGHT_RATIO)
        .set_height_override(true)
        .set_font_style(FontStyle::new(
            Weight::from(weight),
            Width::NORMAL,
            Slant::Upright,
        ))
        .set_color(Color::WHITE);
    style.set_text_style(&ts);
    let mut builder = ParagraphBuilder::new(&style, fonts);
    builder.add_text(text);
    let mut para = builder.build();
    para.layout(1024.0);
    para
}

fn draw_play_icon(c: &sk::Canvas, x: f32, y: f32, size: f32) {
    let s = size / 24.0;
    let mut pb = PathBuilder::new();
    pb.move_to((x + 6.0 * s, y + 4.5 * s));
    pb.line_to((x + 19.0 * s, y + 12.0 * s));
    pb.line_to((x + 6.0 * s, y + 19.5 * s));
    pb.close();
    let path = pb.detach();
    let mut paint = fill(Color::WHITE);
    paint
        .set_stroke(true)
        .set_stroke_width((2.0 * s).max(1.0))
        .set_stroke_cap(PaintCap::Round)
        .set_stroke_join(PaintJoin::Round);
    c.draw_path(&path, &paint);
}

#[allow(clippy::too_many_arguments)]
fn build_text_badge(
    fonts: &FontCollection,
    text: &str,
    with_play_icon: bool,
    font_size: f32,
    weight: i32,
    insets: (f32, f32),
    radius: f32,
    shade: Color,
) -> Option<CoverBadge> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let para = shape_badge_paragraph(fonts, trimmed, font_size, weight);
    let text_w = para.longest_line().ceil().max(1.0);
    let line_h = font_size * BADGE_LINE_HEIGHT_RATIO;
    let text_h = para.height().max(line_h);
    let pad_l = if with_play_icon { 5.0 } else { 6.0 };
    let pad_r = 6.0;
    let pad_v = 2.0;
    let icon_space = if with_play_icon {
        BADGE_ICON_SIZE + BADGE_ICON_GAP
    } else {
        0.0
    };
    let width = pad_l + icon_space + text_w + pad_r;
    let height = pad_v * 2.0 + text_h.max(if with_play_icon { BADGE_ICON_SIZE } else { 0.0 });
    CoverBadge::new((width, height), insets, radius, shade, |c| {
        if with_play_icon {
            let icon_y = (height - BADGE_ICON_SIZE) * 0.5;
            draw_play_icon(c, pad_l, icon_y, BADGE_ICON_SIZE);
        }
        let text_y = (height - para.height()) * 0.5;
        para.paint(c, (pad_l + icon_space, text_y));
    })
}

impl CoverDecor {
    /// Builds a retained `CoverDecor` from purely presentational TS card specs
    /// matching exact `VideoCard.ts` pixel geometry.
    pub fn from_spec(fonts: &FontCollection, spec: &CoverDecorSpec) -> Self {
        let progress = spec
            .progress
            .filter(|p| p.is_finite() && *p > 0.0)
            .map(|p| {
                (
                    p.clamp(0.0, 1.0),
                    spec.progress_color,
                    spec.progress_height.max(1.0),
                    spec.progress_inset_x.max(0.0),
                    spec.progress_bottom.max(0.0),
                    spec.progress_radius.max(0.0),
                )
            });
        let has_progress = progress.is_some();
        let inset = spec.badge_inset.max(0.0);
        let bottom = if has_progress {
            (spec.progress_bottom.max(0.0) + spec.progress_height.max(1.0) + 6.0).max(9.0)
        } else {
            inset
        };
        let radius = spec.badge_radius.max(0.0);
        let font_size = spec.badge_font_size.clamp(8.0, 24.0);
        let shade = spec.badge_shade;

        let left = spec.left_text.as_deref().and_then(|text| {
            build_text_badge(
                fonts,
                text,
                spec.left_icon,
                font_size,
                550,
                (inset, bottom),
                radius,
                shade,
            )
        });
        let right = spec.right_text.as_deref().and_then(|text| {
            build_text_badge(
                fonts,
                text,
                false,
                font_size,
                550,
                (inset, bottom),
                radius,
                shade,
            )
        });
        let top_left = spec.top_left_text.as_deref().and_then(|text| {
            build_text_badge(
                fonts,
                text,
                false,
                font_size,
                600,
                (inset, inset),
                radius,
                shade,
            )
        });

        Self {
            left,
            right,
            top_left,
            progress,
            progress_track: spec.progress_track,
            border: spec.border,
            tint: spec.tint,
        }
    }

    pub fn draw(&self, c: &sk::Canvas, w: f32, h: f32, radius: f32, alpha: f32) {
        if alpha <= 0. || w <= 0. || h <= 0. {
            return;
        }
        let bounds = Rect::from_wh(w, h);
        if let Some((progress, accent, ph, inset_x, p_bottom, p_radius)) = self.progress {
            c.save();
            c.clip_rrect(sk::RRect::new_rect_xy(bounds, radius, radius), None, true);
            let track = self
                .progress_track
                .unwrap_or(Color::from_argb(148, 14, 15, 18));
            let bar_w = (w - inset_x * 2.0).max(0.0);
            let bar_y = h - p_bottom - ph;
            for (portion, color) in [(1., track), (progress.clamp(0., 1.), accent)] {
                let rw = bar_w * portion;
                if rw <= 0.0 {
                    continue;
                }
                let rect = Rect::from_xywh(inset_x, bar_y, rw, ph);
                if p_radius > 0.0 {
                    c.draw_round_rect(rect, p_radius, p_radius, &fill(scale_alpha(color, alpha)));
                } else {
                    c.draw_rect(rect, &fill(scale_alpha(color, alpha)));
                }
            }
            c.restore();
        }
        if let Some(top_left) = &self.top_left {
            top_left.draw(c, w, h, false, true, alpha);
        }
        if let Some(left) = &self.left {
            left.draw(c, w, h, false, false, alpha);
        }
        if let Some(right) = &self.right {
            right.draw(c, w, h, true, false, alpha);
        }
        border(c, w, h, radius, scale_alpha(self.border, alpha));
        if let Some(tint) = self.tint {
            c.draw_round_rect(bounds, radius, radius, &fill(scale_alpha(tint, alpha)));
        }
    }
}
