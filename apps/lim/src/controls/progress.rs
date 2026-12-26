//! Paint-only bindings for the mounted transport controls. A scene can have
//! several progress layers (including markers between the fill and thumb),
//! but only one elapsed-time label.
use super::{Bounds, INK, alpha, clock_seconds, paragraph, progress_ratio};
use crate::{playback::Status, ui::Ui};
use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, NativeDraw, NodeId, UiEngine, VisualSpec};
use skia_safe::{
    AutoCanvasRestore, BlurStyle, Canvas, ClipOp, Color, MaskFilter, RRect, Rect,
    textlayout::{FontCollection, Paragraph, TextAlign},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct Rail {
    node: NodeId,
    duration_ms: u64,
    fraction: Rc<Cell<f32>>,
}

#[derive(Default)]
pub struct TransportClock {
    rails: Vec<Rail>,
    label: Option<NodeId>,
    // Keep the last paragraph across rebuilds for scrubs, hover and motion.
    // The node itself is always detached by clear().
    text: Option<Rc<TimeText>>,
}

impl TransportClock {
    pub fn clear(&mut self) {
        self.rails.clear();
        self.label = None;
    }

    pub fn advance(&mut self, position_ms: u64, engine: &mut UiEngine) -> anyhow::Result<()> {
        for rail in &self.rails {
            let next = progress_ratio(position_ms, rail.duration_ms);
            if rail.fraction.replace(next) != next {
                engine.invalidate_node_visual(rail.node, false)?;
            }
        }
        if let (Some(node), Some(text)) = (self.label, &self.text)
            && text.set_second(position_ms / 1000)
        {
            engine.invalidate_node_visual(node, false)?;
        }
        Ok(())
    }
}

struct Draw<F>(F);

impl<F: Fn(&Canvas)> NativeDraw for Draw<F> {
    fn draw(&self, canvas: &Canvas) {
        (self.0)(canvas);
    }
}

fn mount(ui: &mut Ui<'_>, [x, y, w, h]: Bounds, draw: impl Fn(&Canvas) + 'static) -> NodeId {
    ui.scene.add(
        ui.parent,
        Rect::from_xywh(x, y, w, h),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            content: vec![DrawOp::Custom {
                draw: Box::new(Draw(draw)),
                bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
            }],
            ..Default::default()
        },
    )
}

#[derive(Clone, Copy, PartialEq)]
struct TimeFormat {
    width: f32,
    total_seconds: Option<u64>,
    pip: bool,
}

impl TimeFormat {
    fn layout(self, fonts: &FontCollection, second: u64) -> Paragraph {
        let total = self
            .total_seconds
            .map_or_else(String::new, |s| format!(" / {}", clock_seconds(s)));
        let tint = if self.pip { 0.88 } else { 0.62 };
        paragraph(
            fonts,
            &[
                (&clock_seconds(second), 12., 500, alpha(INK, 0.88)),
                (&total, 12., 500, alpha(INK, tint)),
            ],
            self.width,
            1,
            TextAlign::Left,
        )
    }
}

struct TimeText {
    format: TimeFormat,
    fonts: FontCollection,
    second: Cell<u64>,
    layout: RefCell<Paragraph>,
}

impl TimeText {
    fn set_second(&self, second: u64) -> bool {
        if self.second.replace(second) == second {
            return false;
        }
        self.layout.replace(self.format.layout(&self.fonts, second));
        true
    }
}

#[derive(Clone, Copy)]
pub(super) struct Playhead {
    position_ms: u64,
    duration_ms: u64,
    frozen: bool,
}

impl Playhead {
    pub(super) fn new(status: &Status, frozen: Option<u64>) -> Self {
        Self {
            position_ms: frozen.unwrap_or(status.position_ms),
            duration_ms: status.duration_ms,
            frozen: frozen.is_some(),
        }
    }

    pub(super) fn rail(
        self,
        ui: &mut Ui<'_>,
        bounds @ [x, y, w, h]: Bounds,
        draw: impl Fn(&Canvas, f32) + 'static,
    ) {
        if w <= 0. || h <= 0. {
            return;
        }
        let initial = progress_ratio(self.position_ms, self.duration_ms);
        // Draft seeks and dormant queue previews belong to the mounted UI,
        // never to the decoder clock. Unknown duration has no moving fill.
        if self.frozen || self.duration_ms == 0 {
            ui.paint(x, y, w, h, |canvas| draw(canvas, initial));
            return;
        }
        let fraction = Rc::new(Cell::new(initial));
        let value = fraction.clone();
        let node = mount(ui, bounds, move |canvas| draw(canvas, value.get()));
        ui.scene.clock.rails.push(Rail {
            node,
            duration_ms: self.duration_ms,
            fraction,
        });
    }

    pub(super) fn thumb(self, ui: &mut Ui<'_>, x: f32, cy: f32, width: f32) {
        // Same 12dp thumb and (dy=1, blur=4) cut-out shadow as PlayerView.
        // The envelope spans the entire travel, including the blur at both ends.
        let travel = (width - 12.).max(0.);
        let pad = 1. + 4. * 1.5;
        let side = 12. + pad * 2.;
        let bounds = [x - pad, cy - side * 0.5, travel + side, side];
        let knob = RRect::new_rect_xy(Rect::from_xywh(pad, pad, 12., 12.), 6., 6.);
        let shade = Rect::from_xywh(pad, pad + 1., 12., 12.);
        let mut shadow = crate::scene::fill(alpha(Color::BLACK, 0.48));
        shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 2., true));
        let white = crate::scene::fill(Color::WHITE);
        self.rail(ui, bounds, move |canvas, ratio| {
            let canvas = AutoCanvasRestore::guard(canvas, true);
            canvas.translate((travel * ratio, 0.));
            {
                let clipped = AutoCanvasRestore::guard(&canvas, true);
                clipped.clip_rrect(knob, ClipOp::Difference, true);
                clipped.draw_round_rect(shade, 6., 6., &shadow);
            }
            canvas.draw_rrect(knob, &white);
        });
    }

    pub(super) fn label(
        self,
        ui: &mut Ui<'_>,
        bounds @ [_, _, w, h]: Bounds,
        show_total: bool,
        pip: bool,
    ) {
        if w <= 0. || h <= 0. {
            return;
        }
        let format = TimeFormat {
            width: w,
            total_seconds: show_total.then_some(self.duration_ms / 1000),
            pip,
        };
        let second = self.position_ms / 1000;
        let text = match &ui.scene.clock.text {
            Some(text) if text.format == format => {
                text.set_second(second);
                text.clone()
            }
            _ => Rc::new(TimeText {
                format,
                fonts: ui.fonts.clone(),
                second: Cell::new(second),
                layout: RefCell::new(format.layout(&ui.fonts, second)),
            }),
        };
        ui.scene.clock.text = Some(text.clone());
        let node = mount(ui, bounds, move |canvas| {
            let label = text.layout.borrow();
            label.paint(canvas, (0., (h - label.height()) * 0.5));
        });
        ui.scene.clock.label = (!self.frozen).then_some(node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::VP;

    #[test]
    fn ticking_and_seeking_do_not_recompile_the_scene() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let node =
            engine.create_viewport(VP, skia_safe::Size::new(256., 48.), 1., Default::default())?;
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(skia_safe::FontMgr::new(), None);
        let format = TimeFormat {
            width: 160.,
            total_seconds: Some(4),
            pip: false,
        };
        let text = Rc::new(TimeText {
            format,
            second: Cell::new(0),
            layout: RefCell::new(format.layout(&fonts, 0)),
            fonts,
        });
        let fraction = Rc::new(Cell::new(0.));
        let mut clock = TransportClock {
            rails: vec![Rail {
                node,
                duration_ms: 4000,
                fraction: fraction.clone(),
            }],
            label: Some(node),
            text: Some(text.clone()),
        };
        engine.prepare_frame(VP)?.commit_frame();
        let before = engine.viewport_stats(VP)?;
        {
            // A replacement within this second would conflict with this borrow.
            let _layout = text.layout.borrow();
            for ms in [0, 250, 500, 999] {
                clock.advance(ms, &mut engine)?;
                engine.prepare_frame(VP)?.commit_frame();
                assert_eq!(fraction.get(), ms as f32 / 4000.);
            }
        }
        for (ms, ratio) in [(1000, 0.25), (4500, 1.), (0, 0.)] {
            clock.advance(ms, &mut engine)?;
            engine.prepare_frame(VP)?.commit_frame();
            assert_eq!(text.second.get(), ms / 1000);
            assert_eq!(fraction.get(), ratio);
        }
        let after = engine.viewport_stats(VP)?;
        assert_eq!(before.total_layout_passes, after.total_layout_passes);
        assert_eq!(before.total_plan_compiles, after.total_plan_compiles);
        clock.clear();
        engine.destroy_viewport(VP)?;
        clock.advance(2500, &mut engine)?;
        assert_eq!(fraction.get(), 0.);
        assert_eq!(text.second.get(), 0);
        Ok(())
    }
}
