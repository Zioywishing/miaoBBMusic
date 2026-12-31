//! Slot-driven motion for the mounted PlayerView controls and pause badge.
//! MiniPlayerBar motion lives in TS Signals (`app/layouts/MiniPlayer.ts`).
use crate::{chrome_metrics, controls, playback::Status, script::FullscreenFrame, ui::Ui};
use lim_ui_core::{Slot, UiEngine};
use skia_safe::Matrix;
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis((crate::motion::STANDARD * 1000.) as u64);
const PAUSE_DURATION: Duration = Duration::from_millis((crate::motion::SPATIAL * 1000.) as u64);

#[derive(Clone, Copy, Default)]
struct Fade {
    shown: bool,
    from: f32,
    start: Option<Instant>,
}

impl Fade {
    fn value(self, now: Instant) -> f32 {
        let target = if self.shown { 1. } else { 0. };
        let Some(start) = self.start else {
            return target;
        };
        let elapsed = now.saturating_duration_since(start);
        let t = chrome_metrics::ease(elapsed.as_secs_f32() * 1000.);
        self.from + (target - self.from) * t
    }

    fn sync(&mut self, shown: bool, reduced: bool, now: Instant) {
        if reduced {
            self.shown = shown;
            self.start = None;
        } else if shown != self.shown {
            // A pointer can reveal the bars halfway through their timeout fade.
            self.from = self.value(now);
            self.shown = shown;
            self.start = (self.from != if shown { 1. } else { 0. }).then_some(now);
        }
    }

    fn finish(&mut self, now: Instant) -> bool {
        if self
            .start
            .is_some_and(|start| now.saturating_duration_since(start) >= DURATION)
        {
            self.start = None;
            return true;
        }
        false
    }
}

fn pause_scale(t: f32) -> f32 {
    // A short ease-out back curve; the exit reads the same curve backwards.
    let u = t - 1.;
    1. + 0.74 * (2.65 * u * u * u + 1.65 * u * u)
}

/// The next fullscreen target can change while the host rotates. Interpolate
/// from the last displayed diameter over the remaining shell progress.
#[derive(Default)]
struct PauseSize {
    current: f32,
    target: f32,
    mounted: f32,
    progress: f32,
}

impl PauseSize {
    fn mount(&mut self, target: f32, flying: bool) {
        self.target = target;
        if !flying || self.current == 0. {
            self.current = target;
        }
        self.mounted = self.current.max(target);
    }

    fn sample(&mut self, progress: f32) -> f32 {
        if progress >= 1. {
            self.current = self.target;
        } else if progress > self.progress {
            self.current +=
                (self.target - self.current) * (progress - self.progress) / (1. - self.progress);
        }
        self.progress = progress;
        self.current / self.mounted.max(f32::EPSILON)
    }
}

pub(super) struct OverlayMotion {
    stage: Option<[f32; 4]>,
    geometry: controls::StageMotion,
    pause_size: PauseSize,
    pause_hit: Slot<Matrix>,
    bars: Fade,
    pause: Fade,
    pause_matrix: Slot<Matrix>,
    pause_alpha: Slot<f32>,
    bars_before_sync: Fade,
    bars_alpha: Slot<f32>,
    reduced: bool,
}

impl OverlayMotion {
    pub(super) fn new(engine: &mut UiEngine) -> Self {
        Self {
            stage: None,
            geometry: controls::StageMotion::new(engine),
            pause_size: PauseSize::default(),
            pause_hit: engine.create_slot(Matrix::new_identity()),
            bars: Fade::default(),
            pause: Fade::default(),
            pause_matrix: engine.create_slot(Matrix::new_identity()),
            pause_alpha: engine.create_slot(1.),
            bars_before_sync: Fade::default(),
            bars_alpha: engine.create_slot(0f32),
            reduced: false,
        }
    }

    pub(super) fn sync(&mut self, controls: bool, reduced: bool) {
        let now = crate::motion::now();
        self.stage = None;
        self.geometry.reset(None);
        self.reduced = reduced;
        self.bars_before_sync = self.bars;
        self.bars.sync(controls, reduced, now);
    }

    pub(super) fn begin_fullscreen(&mut self) {
        self.pause_size.progress = 0.;
    }

    pub(super) fn clear_pause(&mut self) {
        self.pause_size = PauseSize::default();
        self.pause = Fade::default();
    }

    pub(super) fn teardown(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        self.clear_pause();
        self.geometry.teardown(engine)?;
        engine.destroy_slot(self.pause_hit)?;
        engine.destroy_slot(self.pause_matrix)?;
        engine.destroy_slot(self.pause_alpha)?;
        engine.destroy_slot(self.bars_alpha)?;
        Ok(())
    }

    pub(super) fn active(&self) -> bool {
        self.pause.start.is_some() || self.bars.start.is_some()
    }

    pub(super) fn bars_alpha_value(&self) -> f32 {
        self.bars.value(crate::motion::now()).clamp(0., 1.)
    }

    pub(super) fn finished(&mut self) -> bool {
        self.finish_at(crate::motion::now())
    }

    fn finish_at(&mut self, now: Instant) -> bool {
        let pause_done = self
            .pause
            .start
            .is_some_and(|start| now.saturating_duration_since(start) >= PAUSE_DURATION);
        if pause_done {
            self.pause.start = None;
        }
        let bars_done = self.bars.finish(now);
        pause_done || bars_done
    }

    pub(super) fn sample(
        &mut self,
        engine: &mut UiEngine,
        flight: Option<FullscreenFrame>,
    ) -> anyhow::Result<()> {
        self.sample_at(engine, flight, crate::motion::now())
    }

    fn sample_at(
        &mut self,
        engine: &mut UiEngine,
        flight: Option<FullscreenFrame>,
        now: Instant,
    ) -> anyhow::Result<()> {
        let current = self
            .geometry
            .sample(engine, flight.map(|frame| frame.rect))?;
        engine.set_slot(self.bars_alpha, self.bars.value(now))?;
        if let Some(stage) = self.stage {
            let (x, y) = controls::stage_center(stage);
            let center = controls::stage_center(current.unwrap_or(stage));
            let t = self.pause.start.map_or(1., |start| {
                (now.saturating_duration_since(start).as_secs_f32() / PAUSE_DURATION.as_secs_f32())
                    .clamp(0., 1.)
            });
            let a = if self.pause.shown { t } else { 1. - t };
            let ratio = self
                .pause_size
                .sample(flight.map_or(1., |frame| frame.progress));
            let around_center = |scale: f32| {
                let mut matrix = Matrix::new_identity();
                matrix.set_scale_translate(
                    (scale, scale),
                    (center.0 - x * scale, center.1 - y * scale),
                );
                matrix
            };
            let scale = ratio * pause_scale(a);
            engine.set_slot(self.pause_hit, around_center(ratio))?;
            let alpha = (a * 3.).min(1.);
            engine.set_slot(self.pause_matrix, around_center(scale))?;
            engine.set_slot(self.pause_alpha, alpha)?;
        }
        Ok(())
    }

    pub(super) fn controls(
        &mut self,
        ui: &mut Ui<'_>,
        stage: [f32; 4],
        flying: bool,
        status: &Status,
        title: &str,
        full: bool,
        shown: bool,
    ) {
        self.stage = Some(stage);
        self.geometry.reset(flying.then_some(stage));
        self.pause_size
            .mount(controls::pause_diameter(ui.w, stage, full), flying);
        let shown = controls::shown(ui, status, shown);
        if shown != self.bars.shown {
            // The stage knows about pause, buffering and the open drawer. If
            // these override the raw timeout flag, don't restart an active fade.
            self.bars = self.bars_before_sync;
            self.bars.sync(shown, self.reduced, crate::motion::now());
        }
        let locked = full && ui.route.params["playerUi"]["screenLocked"] == true;
        let paused = !locked
            && status.paused
            && !status.ended
            && !status.live
            && !status.loading
            && status.error.is_none()
            && !ui.route.params["playerUi"]["sidebar"].is_boolean();
        let now = crate::motion::now();
        if self.pause.shown != paused {
            // On interruption reverse the spring from its current position.
            self.pause.start = Some(self.pause.start.map_or(now, |s| {
                now - PAUSE_DURATION.saturating_sub(now.saturating_duration_since(s))
            }));
            self.pause.shown = paused;
        }
        if self.reduced {
            self.pause.start = None;
        }
        let opacity = self.bars.start.map(|_| self.bars_alpha);
        self.geometry.clip_stage(ui, |ui| {
            controls::render(
                ui,
                &self.geometry,
                stage,
                status,
                title,
                full,
                shown,
                opacity,
            );
        });
        if paused || self.pause.start.is_some() {
            controls::pause_badge(
                ui,
                stage,
                self.pause_size.mounted,
                paused,
                self.pause_matrix,
                flying.then_some(self.pause_hit),
                self.pause.start.is_some().then_some(self.pause_alpha),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, Route};
    use serde_json::Value;

    fn close(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn pause_has_one_soft_overshoot_and_returns_to_unscaled_size() {
        close(pause_scale(0.), 0.26);
        close(pause_scale(1.), 1.);
        assert!((1.04..1.09).contains(&pause_scale(0.6)));
    }

    #[test]
    fn repeated_sync_preserves_progress_and_controls_keep_transformed_stage_tappable()
    -> anyhow::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let images = crate::images::Images::new(runtime.handle().clone())?;
        let vp = lim_ui_core::ViewportId(0);
        let mut engine = UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, vp)?;
        engine.set_viewport_size(vp, skia_safe::Size::new(390., 640.), 1.)?;
        let mut motion = OverlayMotion::new(&mut engine);
        let parent = scene.layer(&mut engine, scene.root, 390., 640.);
        let mut ui = Ui {
            parent,
            fonts: scene.fonts.clone(),
            engine: &mut engine,
            scene: &mut scene,
            images: &images,
            window: None,
            mouse: None,
            offsets: &mut Default::default(),
            p: crate::ui::Palette::new(false),
            w: 390.,
            h: 640.,
            route: &Route::root("player"),
            settings: &Value::Null,
            following: None,
            discussion: None,
            auth: &Value::Null,
            loading: false,
            pending: false,
            appending: false,
            draft: "",
            position_ms: 0,
            editing: false,
            preedit: "",
            select_all: false,
            cursor: 0,
        };
        let status = Status::default();
        let stage = [0., 0., 390., 640.];
        let tap = Action::Run("player.controls", Value::Null);
        motion.sync(true, true);
        motion.sync(false, false);
        motion.controls(&mut ui, stage, true, &status, "stage", true, false);
        let frame = |rect| {
            Some(FullscreenFrame {
                rect,
                progress: 0.5,
                radius: 2.,
            })
        };
        motion.sample(ui.engine, frame([30., 80., 195., 320.]))?;
        assert_eq!(ui.scene.order.len(), 1);
        assert_eq!(ui.scene.action_at(ui.engine, 49., 97.).unwrap(), tap);
        assert_eq!(ui.scene.action_at(ui.engine, 49., 383.).unwrap(), tap);
        assert!(ui.scene.hit(ui.engine, 300., 300.).is_none());
        for invalid in [[0., 0., 0., 1.], [f32::NAN, 0., 1., 1.]] {
            motion.sample(ui.engine, frame(invalid))?;
            assert_eq!(ui.scene.action_at(ui.engine, 300., 300.).unwrap(), tap);
        }
        ui.scene.teardown(ui.engine)?;
        motion.teardown(ui.engine)?;
        Ok(())
    }
}
