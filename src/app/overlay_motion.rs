//! Slot-driven motion for the mounted PlayerView and MiniPlayerBar overlays.
//! Sync and mount only on scene rebuilds. The frame loop just samples the slots.
use crate::{chrome, controls, playback::Status, script::FullscreenFrame, ui::Ui};
use lim_ui_core::{Slot, UiEngine};
use skia_safe::Matrix;
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis((crate::motion::STANDARD * 1000.) as u64);
const PAUSE_DURATION: Duration = Duration::from_millis((crate::motion::SPATIAL * 1000.) as u64);
const MINI_TRAVEL: f32 = 16.;

#[derive(Default)]
struct Drag {
    dx: f32,
    release: Option<Instant>,
}

impl Drag {
    fn set(&mut self, dx: f32, now: Instant) {
        if dx.is_finite() && dx != 0. {
            self.dx = dx.clamp(-36., 36.);
            self.release = None;
        } else if self.dx != 0. && self.release.is_none() {
            self.release = Some(now);
        }
    }

    fn value(&self, now: Instant) -> f32 {
        self.release.map_or(self.dx, |start| {
            self.dx
                * (1. - chrome::ease(now.saturating_duration_since(start).as_secs_f32() * 1000.))
        })
    }

    fn finish(&mut self, now: Instant) -> bool {
        if self
            .release
            .is_some_and(|t| now.saturating_duration_since(t) >= DURATION)
        {
            *self = Self::default();
            return true;
        }
        false
    }
}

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
        let t = chrome::ease(elapsed.as_secs_f32() * 1000.);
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
        // Keep a large enough fixed device-space crop even on the way out.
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
    pub(super) pause_plate: crate::glass::PausePlate,
    bars_before_sync: Fade,
    bars_alpha: Slot<f32>,
    mini: Fade,
    mini_alpha: Slot<f32>,
    mini_matrix: Slot<Matrix>,
    drag: Drag,
    drag_matrix: Slot<Matrix>,
    snapshot: Option<controls::MiniSnapshot>,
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
            pause_plate: crate::glass::PausePlate::new(engine),
            bars_before_sync: Fade::default(),
            bars_alpha: engine.create_slot(0f32),
            mini: Fade::default(),
            mini_alpha: engine.create_slot(0f32),
            mini_matrix: engine.create_slot(Matrix::translate((0., MINI_TRAVEL))),
            drag: Drag::default(),
            drag_matrix: engine.create_slot(Matrix::new_identity()),
            snapshot: None,
            reduced: false,
        }
    }

    pub(super) fn sync(&mut self, controls: bool, mini: bool, reduced: bool) {
        let now = crate::motion::now();
        self.stage = None;
        self.geometry.reset(None);
        self.reduced = reduced;
        self.bars_before_sync = self.bars;
        self.bars.sync(controls, reduced, now);
        self.mini.sync(mini, reduced, now);
        if reduced {
            self.drag = Drag::default();
        } else if !mini {
            self.drag.set(0., now);
        }
        if !mini && self.mini.start.is_none() {
            self.snapshot = None;
            self.drag = Drag::default();
        }
    }

    pub(super) fn begin_fullscreen(&mut self) {
        self.pause_size.progress = 0.;
    }

    pub(super) fn clear_pause(&mut self) {
        self.pause_size = PauseSize::default();
        self.pause = Fade::default();
        self.pause_plate.clear();
    }

    pub(super) fn teardown(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        self.clear_pause();
        self.pause_plate.teardown(engine)?;
        self.geometry.teardown(engine)?;
        engine.destroy_slot(self.pause_hit)?;
        engine.destroy_slot(self.pause_matrix)?;
        engine.destroy_slot(self.pause_alpha)?;
        engine.destroy_slot(self.bars_alpha)?;
        engine.destroy_slot(self.mini_alpha)?;
        engine.destroy_slot(self.mini_matrix)?;
        engine.destroy_slot(self.drag_matrix)?;
        Ok(())
    }

    pub(super) fn active(&self) -> bool {
        self.pause.start.is_some()
            || self.bars.start.is_some()
            || self.mini.start.is_some()
            || self.drag.release.is_some()
    }

    /// Input already applied the pointer multiplier. A held drag only
    /// repaints on pointer events, the return trip owns its own clock.
    pub(super) fn mini_drag(&mut self, dx: f32) {
        if !self.reduced && self.mini.shown {
            self.drag.set(dx, crate::motion::now());
        }
    }

    pub(super) fn mini_visible(&self) -> bool {
        self.mini.shown || self.mini.start.is_some()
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
            if !self.pause.shown {
                self.pause_plate.clear();
            }
        }
        let bars_done = self.bars.finish(now);
        let mini_done = self.mini.finish(now);
        let drag_done = self.drag.finish(now);
        if mini_done && !self.mini.shown {
            self.snapshot = None;
            self.drag = Drag::default();
        }
        pause_done || bars_done || mini_done || drag_done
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
            self.pause_plate.sample(engine, center, scale, alpha)?;
            engine.set_slot(self.pause_matrix, around_center(scale))?;
            engine.set_slot(self.pause_alpha, alpha)?;
        }
        let a = self.mini.value(now);
        engine.set_slot(self.mini_alpha, a)?;
        engine.set_slot(
            self.drag_matrix,
            Matrix::translate((self.drag.value(now), 0.)),
        )?;
        engine.set_slot(
            self.mini_matrix,
            Matrix::translate((0., MINI_TRAVEL * (1. - a))),
        )?;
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
        if !paused && self.pause.start.is_none() {
            self.pause_plate.clear();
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
            // Keep the lens, shadow, glyph and hit area on the same centre.
            // No isolating SaveLayer: the glass must read the video underneath.
            controls::pause_badge(
                ui,
                stage,
                self.pause_size.mounted,
                paused,
                self.pause_matrix,
                flying.then_some(self.pause_hit),
                &mut self.pause_plate,
                !status.audio_only && status.video_ready,
                self.pause.start.is_some().then_some(self.pause_alpha),
            );
        }
    }

    pub(super) fn mini(
        &mut self,
        ui: &mut Ui<'_>,
        rect: [f32; 4],
        status: &Status,
        title: &str,
        cover: &str,
    ) {
        let props = &ui.route.params["playerUi"];
        if props["dormant"] == true || props["reducedMotion"] == true {
            self.drag = Drag::default();
        } else if let Some(dx) = props["swipeOffsetX"].as_f64() {
            self.mini_drag(dx as f32);
        }
        self.snapshot = Some(controls::MiniSnapshot::capture(
            ui,
            rect,
            status,
            title,
            cover,
            self.snapshot.as_ref(),
        ));
        self.draw_mini(ui);
    }

    /// Call in the !mini branch, including when a stage has replaced the bar.
    pub(super) fn mini_exit(&self, ui: &mut Ui<'_>) {
        if !self.mini.shown && self.mini.start.is_some() {
            self.draw_mini(ui);
        }
    }

    fn draw_mini(&self, ui: &mut Ui<'_>) {
        let Some(data) = &self.snapshot else { return };
        let moving = self.mini.start.is_some();
        controls::layer(
            ui,
            moving.then_some(self.mini_matrix),
            moving.then_some(self.mini_alpha),
            self.mini.shown,
            |ui| {
                controls::layer(
                    ui,
                    self.mini.shown.then_some(ui.scene.mini_shift),
                    None,
                    true,
                    |ui| controls::mini(ui, data, !self.mini.shown, self.drag_matrix),
                )
            },
        );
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
    fn repeated_sync_preserves_progress_and_reverse_has_no_jump() {
        let mut engine = UiEngine::new();
        let mut motion = OverlayMotion::new(&mut engine);
        motion.sync(true, true, false);
        let start = motion.mini.start.unwrap();
        motion.sync(true, true, false);
        assert_eq!(motion.mini.start, Some(start));
        motion.sample_at(&mut engine, None, start).unwrap();
        close(
            engine
                .get_slot(motion.mini_matrix)
                .unwrap()
                .map_point((0., 0.))
                .y,
            16.,
        );
        // At t=.5 on the parametric cubic, x=.275 (44ms) and y=.8.
        let mid = start + Duration::from_millis(44);
        motion.sample_at(&mut engine, None, mid).unwrap();
        close(*engine.get_slot(motion.bars_alpha).unwrap(), 0.8);
        close(*engine.get_slot(motion.mini_alpha).unwrap(), 0.8);
        close(
            engine
                .get_slot(motion.mini_matrix)
                .unwrap()
                .map_point((0., 0.))
                .y,
            3.2,
        );
        motion.mini.sync(false, false, mid);
        close(motion.mini.value(mid), 0.8);
        let reverse = mid + Duration::from_millis(44);
        motion.mini.sync(true, false, reverse);
        close(motion.mini.value(reverse), 0.16);
        motion.sync(false, false, true);
        assert!(!motion.mini_visible() && !motion.active());
        motion.sync(true, true, true);
        assert!(motion.mini_visible() && !motion.active());
        close(motion.bars.value(start), 1.);
    }

    #[test]
    fn mini_drag_is_direct_until_release_then_returns_in_160ms() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let mut motion = OverlayMotion::new(&mut engine);
        motion.sync(false, true, true);
        motion.mini_drag(27.);
        assert_eq!(motion.drag.dx, 0.);
        motion.sync(false, true, false);
        motion.mini_drag(-42.);
        assert!(!motion.active());
        motion.sample(&mut engine, None)?;
        let original = engine.get_slot(motion.drag_matrix)?.map_point((100., 20.));
        close(original.x, 64.);
        close(original.y, 20.);
        motion.mini_drag(0.);
        assert!(motion.active());
        let start = motion.drag.release.unwrap();
        motion.mini_drag(0.);
        assert_eq!(motion.drag.release, Some(start));
        motion.sample_at(&mut engine, None, start + Duration::from_millis(44))?;
        close(
            engine.get_slot(motion.drag_matrix)?.map_point((0., 0.)).x,
            -7.2,
        );
        motion.mini_drag(18.);
        assert!(!motion.active());
        motion.mini_drag(0.);
        let start = motion.drag.release.unwrap();
        assert!(!motion.finish_at(start + Duration::from_millis(159)));
        assert!(motion.finish_at(start + DURATION));
        assert!(!motion.active());
        motion.sample_at(&mut engine, None, start + DURATION)?;
        assert!(engine.get_slot(motion.drag_matrix)?.is_identity());
        Ok(())
    }

    #[test]
    fn exiting_mini_and_controls_keep_only_the_transformed_stage_tappable() -> anyhow::Result<()> {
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
        motion.sync(false, true, true);
        motion.mini(&mut ui, [0., 580., 390., 57.], &status, "mini", "");
        assert_eq!(
            ui.scene.hit(ui.engine, 360., 609.).unwrap().action,
            Action::Run("player.close", Value::Null)
        );
        ui.scene.clear(ui.engine)?;
        ui.parent = ui.scene.layer(ui.engine, ui.scene.root, 390., 640.);
        motion.sync(false, false, false);
        let start = motion.mini.start.unwrap();
        motion.sync(false, false, false);
        assert_eq!(motion.mini.start, Some(start));
        let stage = [0., 0., 390., 640.];
        motion.controls(&mut ui, stage, true, &status, "stage", true, false);
        motion.mini_exit(&mut ui);
        motion.sample_at(ui.engine, None, start)?;
        let tap = Action::Run("player.controls", Value::Null);
        assert_eq!(ui.scene.order.len(), 1);
        assert_eq!(ui.scene.hit(ui.engine, 360., 609.).unwrap().action, tap);
        assert!(!motion.finish_at(start + Duration::from_millis(159)));
        assert!(motion.mini_visible() && motion.snapshot.is_some());
        assert!(motion.finish_at(start + DURATION));
        assert!(!motion.mini_visible() && motion.snapshot.is_none());
        assert!(!motion.finish_at(start + DURATION));

        ui.scene.clear(ui.engine)?;
        ui.parent = ui.scene.layer(ui.engine, ui.scene.root, 390., 640.);
        motion.sync(true, false, true);
        motion.sync(false, false, false);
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
        assert_eq!(ui.scene.hit(ui.engine, 49., 97.).unwrap().action, tap);
        assert_eq!(ui.scene.hit(ui.engine, 49., 383.).unwrap().action, tap);
        assert!(ui.scene.hit(ui.engine, 300., 300.).is_none());
        for invalid in [[0., 0., 0., 1.], [f32::NAN, 0., 1., 1.]] {
            motion.sample(ui.engine, frame(invalid))?;
            assert_eq!(ui.scene.hit(ui.engine, 300., 300.).unwrap().action, tap);
        }
        ui.scene.teardown(ui.engine)?;
        motion.teardown(ui.engine)?;
        Ok(())
    }
}
