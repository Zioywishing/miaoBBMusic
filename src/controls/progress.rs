//! Paint-only bindings for the mounted transport controls. A scene can have
//! several progress layers (including markers between the fill and thumb),
//! but only one elapsed-time label.
use super::{Bounds, INK, alpha, clock_seconds, paragraph, progress_ratio};
use crate::{motion, playback::Status, ui::Ui};
use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, NativeDraw, NodeId, UiEngine, VisualSpec};
use serde_json::Value;
use skia_safe::{
    AutoCanvasRestore, BlurStyle, Canvas, ClipOp, Color, MaskFilter, RRect, Rect,
    textlayout::{FontCollection, Paragraph, TextAlign},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const MINI_FILL: Duration = Duration::from_millis(260);
const MINI_REBASE: Duration = Duration::from_millis(245);
const HOVER: Duration = Duration::from_millis((motion::MICRO * 1000.) as u64);

#[derive(Default, Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: Option<Instant>,
}

impl Tween {
    fn snap(&mut self, value: f32) {
        self.to = value;
        self.start = None;
    }

    fn start(&mut self, from: f32, to: f32, now: Instant) {
        self.from = from;
        self.to = to;
        self.start = (from != to).then_some(now);
    }

    fn sample(&mut self, now: Instant, duration: Duration, eased: bool) -> f32 {
        let Some(start) = self.start else {
            return self.to;
        };
        let dt = now.saturating_duration_since(start);
        if dt >= duration {
            self.start = None;
            return self.to;
        }
        let t = dt.as_secs_f32() / duration.as_secs_f32();
        let t = if eased {
            motion::Curve::Ease.eval(t)
        } else {
            t
        };
        self.from + (self.to - self.from) * t
    }
}

/// Shared by the mounted bar and its exit snapshot. Scene rebuilds don't
/// restart a width transition or attach the old bar to the next track's clock.
pub(super) struct MiniProgress {
    pub(super) duration_ms: u64,
    value: Cell<f32>,
    target_ms: Cell<u64>,
    motion: Cell<Tween>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl MiniProgress {
    pub(super) fn new(status: &Status) -> Self {
        let ratio = progress_ratio(status.position_ms, status.duration_ms);
        Self {
            duration_ms: status.duration_ms,
            value: Cell::new(ratio),
            target_ms: Cell::new(status.position_ms),
            motion: Cell::new(Tween {
                to: ratio,
                ..Default::default()
            }),
        }
    }

    fn update(&self, ms: u64, now: Instant, reduced: bool, remounted: bool) -> bool {
        let mut tween = self.motion.get();
        let target = progress_ratio(ms, self.duration_ms);
        let elapsed = tween
            .start
            .map_or(Duration::MAX, |start| now.saturating_duration_since(start));
        let running = tween.start.is_some();
        let mut value = tween.sample(now, MINI_FILL, false);
        if reduced {
            tween.snap(target);
            self.target_ms.set(ms);
            value = target;
        } else if target != tween.to {
            // A 260 ms glide window overlaps the 250 ms playback tick cadence so
            // consecutive ticks chain seamlessly with zero freeze. Mid-window
            // decoder reads are ignored until the next cadence boundary unless
            // a seek/remount happens.
            let jumped = target < tween.to || ms.abs_diff(self.target_ms.get()) > 1000;
            let next_cadence = running && elapsed >= MINI_REBASE && elapsed < MINI_FILL;
            if !running || remounted || jumped || next_cadence {
                tween.start(value, target, now);
                self.target_ms.set(ms);
            }
        }
        self.motion.set(tween);
        self.value.replace(value) != value
    }

    #[allow(dead_code)]
    pub(super) fn paint(
        self: &Rc<Self>,
        ui: &mut Ui<'_>,
        bounds @ [x, y, w, h]: Bounds,
        frozen: bool,
        reduced: bool,
        loading: bool,
        draw: impl Fn(&Canvas, f32) + 'static,
    ) {
        if w <= 0. || h <= 0. {
            return;
        }
        if frozen || self.duration_ms == 0 {
            ui.paint(x, y, w, h, |canvas| draw(canvas, self.value.get()));
            return;
        }
        let state = self.clone();
        let node = mount(ui, bounds, move |canvas| draw(canvas, state.value.get()));
        ui.scene.clock.mini = Some(MiniRail {
            node,
            progress: self.clone(),
            reduced,
            loading: loading && !reduced,
            remounted: true,
        });
    }
}

struct MiniRail {
    node: NodeId,
    progress: Rc<MiniProgress>,
    reduced: bool,
    loading: bool,
    remounted: bool,
}

impl MiniRail {
    fn pulsing(&self) -> bool {
        self.loading && self.progress.value.get() > 0.
    }
}

#[derive(Default)]
struct Timeline {
    forced: bool,
    reduced: bool,
    amount: Rc<Cell<f32>>,
    width: Rc<Cell<f32>>,
    stage: Option<(lim_ui_core::Slot<Bounds>, f32)>,
}

struct Rail {
    node: NodeId,
    duration_ms: u64,
    fraction: Rc<Cell<f32>>,
}

/// Last-rendered snapshots for transient non-bar player overlays so they can
/// complete symmetric 120 ms fade-outs after their backing state clears.
#[derive(Default)]
pub(super) struct OverlayCache {
    pub toast: String,
    pub live_notice: Option<(String, bool)>,
    pub gesture: Value,
    pub scrub_preview: Option<(u64, String, Option<String>)>,
    pub spinner_reason: String,
    pub error: Option<String>,
    pub auto_next: Option<(String, u64)>,
    pub sleep_label: String,
    pub loop_pill: Option<(u64, Option<u64>, Option<u64>)>,
}

#[derive(Default)]
pub struct TransportClock {
    rails: Vec<Rail>,
    mini: Option<MiniRail>,
    indicators: Vec<NodeId>,
    timeline: Option<Timeline>,
    hover: bool,
    hover_motion: Tween,
    label: Option<NodeId>,
    // Keep the last paragraph across rebuilds for scrubs, hover and motion.
    // The node itself is always detached by clear().
    text: Option<Rc<TimeText>>,
    pub(super) overlays: OverlayCache,
}

impl TransportClock {
    pub fn clear(&mut self) {
        self.rails.clear();
        self.label = None;
        self.indicators.clear();
        self.mini = None;
        self.timeline = None;
        self.hover = false;
    }

    /// A final sample is still due if a transition elapsed while the window
    /// was asleep. Ordinary playback rails and labels never schedule frames.
    pub fn active(&self) -> bool {
        !self.indicators.is_empty()
            || (self.timeline.is_some() && self.hover_motion.start.is_some())
            || self
                .mini
                .as_ref()
                .is_some_and(|m| m.pulsing() || m.progress.motion.get().start.is_some())
    }

    pub fn timeline_hover(&mut self, on: bool) {
        self.hover = on;
    }

    pub fn advance(&mut self, position_ms: u64, engine: &mut UiEngine) -> anyhow::Result<()> {
        self.advance_at(position_ms, engine, crate::motion::now())
    }

    fn advance_at(
        &mut self,
        position_ms: u64,
        engine: &mut UiEngine,
        now: Instant,
    ) -> anyhow::Result<()> {
        for &node in &self.indicators {
            engine.invalidate_node_visual(node, false)?;
        }
        if let Some(mini) = &mut self.mini {
            let changed = mini
                .progress
                .update(position_ms, now, mini.reduced, mini.remounted);
            mini.remounted = false;
            if changed || mini.pulsing() {
                engine.invalidate_node_visual(mini.node, false)?;
            }
        }
        let mut resized = false;
        if let Some(timeline) = &self.timeline {
            let target = if timeline.forced || self.hover {
                1.
            } else {
                0.
            };
            let tween = &mut self.hover_motion;
            let mut amount = tween.sample(now, HOVER, true);
            if timeline.reduced {
                tween.snap(target);
                amount = target;
            } else if tween.to != target {
                tween.start(amount, target, now);
            }
            resized = timeline.amount.replace(amount) != amount;
            // A paused playhead still travels as the stage widens. Change the
            // actual rail length so its thumb, ticks and labels retain their dp.
            if let Some((stage, padding)) = timeline.stage {
                let width = (engine.get_slot(stage)?[2] - padding).max(1.);
                resized |= timeline.width.replace(width) != width;
            }
        } else {
            self.hover_motion.snap(0.);
        }
        for rail in &self.rails {
            let moved = rail.duration_ms != 0 && {
                let next = progress_ratio(position_ms, rail.duration_ms);
                rail.fraction.replace(next) != next
            };
            if moved || resized {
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
        ui.engine,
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

pub(crate) fn indicator(ui: &mut Ui<'_>, bounds: Bounds, draw: impl Fn(&Canvas) + 'static) {
    let node = mount(ui, bounds, draw);
    ui.scene.clock.indicators.push(node);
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

    pub(super) fn track(
        self,
        ui: &mut Ui<'_>,
        bounds: Bounds,
        stage: Option<(lim_ui_core::Slot<Bounds>, f32)>,
        buffered: f32,
        forced: bool,
        reduced: bool,
    ) {
        ui.scene.clock.timeline = Some(Timeline {
            forced,
            reduced,
            stage,
            width: Rc::new(Cell::new(bounds[2])),
            ..Default::default()
        });
        let base = crate::scene::fill(alpha(Color::WHITE, 0.22));
        let buffer = crate::scene::fill(alpha(Color::WHITE, 0.34));
        let fill = crate::scene::fill(INK);
        self.rail(ui, bounds, move |canvas, ratio, hover, width| {
            let height = 3. + 2. * hover;
            let r = height * 0.5;
            for (fraction, paint) in [(1., &base), (buffered, &buffer), (ratio, &fill)] {
                if fraction > 0. {
                    let rect = Rect::from_xywh(0., 1. - hover, width * fraction, height);
                    canvas.draw_round_rect(rect, r, r, paint);
                }
            }
        });
    }

    pub(super) fn rail(
        self,
        ui: &mut Ui<'_>,
        bounds @ [_, _, w, h]: Bounds,
        draw: impl Fn(&Canvas, f32, f32, f32) + 'static,
    ) {
        if w <= 0. || h <= 0. {
            return;
        }
        let initial = progress_ratio(self.position_ms, self.duration_ms);
        // A scrub freezes the fill and thumb position, but the track may
        // still be in the middle of expanding to 5dp.
        let timeline = ui.scene.clock.timeline.as_ref().unwrap();
        let hover = timeline.amount.clone();
        let width = timeline.width.clone();
        let mut bounds = bounds;
        if timeline.stage.is_some() {
            // The draw envelope includes the full travel up to the viewport edge.
            bounds[2] += (ui.w - width.get()).max(0.);
        }
        let fraction = Rc::new(Cell::new(initial));
        let value = fraction.clone();
        let node = mount(ui, bounds, move |canvas| {
            draw(canvas, value.get(), hover.get(), width.get())
        });
        ui.scene.clock.rails.push(Rail {
            node,
            duration_ms: if self.frozen { 0 } else { self.duration_ms },
            fraction,
        });
    }

    pub(super) fn thumb(self, ui: &mut Ui<'_>, x: f32, cy: f32, width: f32, coarse: bool) {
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
        self.rail(ui, bounds, move |canvas, ratio, hover, width| {
            let opacity = if coarse { 1. } else { hover };
            if opacity <= 0. {
                return;
            }
            let canvas = AutoCanvasRestore::guard(canvas, true);
            canvas.translate(((width - 12.).max(0.) * ratio, 0.));
            let (mut tinted_shadow, mut tinted_white);
            let (shadow, white) = if opacity < 1. {
                let scale = 0.85 + 0.15 * opacity;
                let inset = side * (1. - scale) * 0.5;
                canvas.translate((inset, inset));
                canvas.scale((scale, scale));
                tinted_shadow = shadow.clone();
                tinted_white = white.clone();
                tinted_shadow.set_color(alpha(Color::BLACK, 0.48 * opacity));
                tinted_white.set_color(alpha(Color::WHITE, opacity));
                (&tinted_shadow, &tinted_white)
            } else {
                (&shadow, &white)
            };
            {
                let clipped = AutoCanvasRestore::guard(&canvas, true);
                clipped.clip_rrect(knob, ClipOp::Difference, true);
                clipped.draw_round_rect(shade, 6., 6., shadow);
            }
            canvas.draw_rrect(knob, white);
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
    const VP: lim_ui_core::ViewportId = lim_ui_core::ViewportId(0);

    #[test]
    fn mini_linear_fill_does_not_feed_its_own_frame_loop() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let node =
            engine.create_viewport(VP, skia_safe::Size::new(200., 2.), 1., Default::default())?;
        let progress = Rc::new(MiniProgress::new(&Status {
            duration_ms: 4000,
            position_ms: 1000,
            ..Default::default()
        }));
        let mut clock = TransportClock {
            mini: Some(MiniRail {
                node,
                progress: progress.clone(),
                reduced: false,
                loading: false,
                remounted: true,
            }),
            ..Default::default()
        };
        let start = Instant::now();
        clock.advance_at(1000, &mut engine, start)?;
        assert!(!clock.active());
        // Decoder position keeps changing while animation frames are requested.
        for (tick, expected) in [
            (0, 0.25),
            (65, 0.375),
            (130, 0.5),
            (195, 0.625),
            (260, 0.75),
        ] {
            clock.advance_at(
                3000 + tick,
                &mut engine,
                start + Duration::from_millis(tick),
            )?;
            assert!((progress.value.get() - expected).abs() < 1e-4);
            assert_eq!(clock.active(), tick < 260);
        }
        clock.mini.as_mut().unwrap().loading = true;
        assert!(clock.active());
        clock.mini.as_mut().unwrap().reduced = true;
        clock.mini.as_mut().unwrap().loading = false;
        clock.advance_at(4000, &mut engine, start + Duration::from_secs(1))?;
        assert_eq!(progress.value.get(), 1.);
        assert!(!clock.active());
        clock.clear();
        clock.advance_at(0, &mut engine, start + Duration::from_secs(2))?;
        assert_eq!(
            progress.value.get(),
            1.,
            "the exiting bar keeps the last sample"
        );
        Ok(())
    }

    #[test]
    fn hover_animates_the_track_without_advancing_a_frozen_scrub() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let node =
            engine.create_viewport(VP, skia_safe::Size::new(200., 36.), 1., Default::default())?;
        let timeline = Timeline::default();
        let intensity = timeline.amount.clone();
        let held = Rc::new(Cell::new(0.25));
        let mut clock = TransportClock {
            timeline: Some(timeline),
            rails: vec![Rail {
                node,
                duration_ms: 0,
                fraction: held.clone(),
            }],
            ..Default::default()
        };
        let start = Instant::now();
        clock.timeline_hover(true);
        clock.advance_at(3200, &mut engine, start)?;
        assert!(clock.active());
        let middle = start + Duration::from_millis(33);
        clock.advance_at(3233, &mut engine, middle)?;
        assert!((intensity.get() - 0.8).abs() < 0.01);
        clock.advance_at(3320, &mut engine, start + HOVER)?;
        assert_eq!(intensity.get(), 1.);
        assert!(!clock.active());
        clock.timeline_hover(false);
        clock.advance_at(3340, &mut engine, start + HOVER)?;
        assert!(clock.active());
        clock.timeline.as_mut().unwrap().reduced = true;
        clock.advance_at(3341, &mut engine, start + HOVER)?;
        assert_eq!(intensity.get(), 0.);
        assert_eq!(held.get(), 0.25);
        assert!(!clock.active());
        clock.indicators.push(node);
        assert!(clock.active());
        clock.clear();
        assert!(!clock.active());
        Ok(())
    }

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
            ..Default::default()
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

    #[test]
    fn mini_progress_glides_continuously_across_250ms_playback_ticks() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let node =
            engine.create_viewport(VP, skia_safe::Size::new(200., 2.), 1., Default::default())?;
        let progress = Rc::new(MiniProgress::new(&Status {
            duration_ms: 10_000,
            position_ms: 1000,
            ..Default::default()
        }));
        let mut clock = TransportClock {
            mini: Some(MiniRail {
                node,
                progress: progress.clone(),
                reduced: false,
                loading: false,
                remounted: true,
            }),
            ..Default::default()
        };
        let t0 = Instant::now();
        clock.advance_at(1000, &mut engine, t0)?;
        assert!(!clock.active());

        // First 250 ms playback tick arrives at t0 and initiates the 260 ms glide.
        clock.advance_at(1250, &mut engine, t0)?;
        assert!(clock.active());

        // Simulate 250 ms decoder ticks sampled every 50 ms across multiple
        // cadences: the bar glides monotonically with zero mid-cadence freeze.
        let mut prev = progress.value.get();
        for step in 1..=15_u64 {
            let elapsed_ms = step * 50;
            let decoded_ms = 1250 + (elapsed_ms / 250) * 250;
            clock.advance_at(
                decoded_ms,
                &mut engine,
                t0 + Duration::from_millis(elapsed_ms),
            )?;
            let val = progress.value.get();
            assert!(
                val > prev,
                "stalled at {elapsed_ms} ms: prev={prev}, val={val}"
            );
            assert!(clock.active(), "dropped active at {elapsed_ms} ms");
            prev = val;
        }
        // Once playback pauses (position stops advancing), the tween settles cleanly.
        let paused_pos = 2000;
        let t_pause = t0 + Duration::from_millis(750);
        clock.advance_at(paused_pos, &mut engine, t_pause)?;
        clock.advance_at(
            paused_pos,
            &mut engine,
            t_pause + Duration::from_millis(260),
        )?;
        assert!((progress.value.get() - 0.2).abs() < 1e-4);
        assert!(!clock.active());
        Ok(())
    }
}
