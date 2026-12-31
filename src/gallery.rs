//! Retained gallery geometry and input. Only the selected index belongs to
//! the route. One gesture session owns all contacts until the last lift.
#[cfg(test)]
use crate::image_view::CustomImageGeometry;
use crate::motion::{self, Curve, SPATIAL, STANDARD, ScalarMotion};
use lim_gestures::{
    DoubleTapConfig, DoubleTapEvent, DoubleTapRecognizer, GestureArenaManager, GestureError,
    PointerEventKind as Kind, PointerId, PointerSample, ScaleConfig, ScaleEvent, ScaleRecognizer,
    TapConfig, TapEvent, TapRecognizer,
};
#[cfg(test)]
use lim_ui_core::{NodeShape, Reactive};
use lim_ui_core::{Slot, UiEngine};
#[cfg(test)]
use skia_safe::RRect;
use skia_safe::{Image, Rect};

const IDENTITY: [f32; 4] = [1., 0., 0., 0.]; // zoom, pan x/y, slide
const SLOP: f32 = 6.;

#[derive(Clone, Copy, Default)]
pub(crate) struct Frame {
    pub stage: Rect,
    pub intrinsic: [f32; 2],
}

impl Frame {
    pub fn bounds(self, image: Option<&Image>) -> Rect {
        let width = (self.stage.width() * 0.94).min(1088.);
        let height = self.stage.height();
        let [w, h] = image.map_or(self.intrinsic, |i| [i.width() as f32, i.height() as f32]);
        let (w, h) = if w > 0. && h > 0. {
            let k = (width / w).min(height / h);
            (w * k, h * k)
        } else {
            (width.min(height), height.min(width))
        };
        Rect::from_xywh(
            self.stage.center_x() - w / 2.,
            self.stage.center_y() - h / 2.,
            w,
            h,
        )
    }

    pub(crate) fn layout(
        self,
        image: Option<&Image>,
        pose: [f32; 4],
        phase: f32,
        relative: isize,
        anchor: Option<Rect>,
    ) -> (Rect, Rect, f32) {
        let base = self.bounds(image);
        let [z, x, y, slide] = pose;
        let active = relative == 0;
        let scale = if active { z } else { 1. };
        let (w, h) = (base.width() * scale, base.height() * scale);
        let cx = base.center_x()
            + slide
            + relative as f32 * self.stage.width()
            + if active { x } else { 0. };
        let cy = base.center_y() + if active { y } else { 0. };
        let dst = Rect::from_xywh(cx - w / 2., cy - h / 2., w, h);
        if active
            && let Some(a) = anchor
            && phase < 1.
        {
            // Interpolate the crop window, keeping pixels uniformly scaled as
            // the thumbnail's cover crop expands to the entire photograph.
            let lerp = |a: f32, b: f32| a + (b - a) * phase;
            let clip = Rect::new(
                lerp(a.left, dst.left),
                lerp(a.top, dst.top),
                lerp(a.right, dst.right),
                lerp(a.bottom, dst.bottom),
            );
            let k = (clip.width() / w).max(clip.height() / h);
            let full = Rect::from_xywh(
                clip.center_x() - w * k / 2.,
                clip.center_y() - h * k / 2.,
                w * k,
                h * k,
            );
            (clip, full, 12. * (1. - phase))
        } else {
            (dst, dst, 0.)
        }
    }
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct Slide {
    pub frame: Frame,
    pub relative: isize,
    pose: Slot<[f32; 4]>,
    phase: Slot<f32>,
    anchor: Option<Rect>,
}

#[cfg(test)]
impl Slide {
    pub fn geometry(self, image: Slot<Option<Image>>) -> CustomImageGeometry {
        let deps = [image.into(), self.pose.into(), self.phase.into()];
        let shape = Reactive::dynamic(deps, move |ctx| {
            let (clip, _, r) = self.frame.layout(
                ctx.read(image)?.as_ref(),
                *ctx.read(self.pose)?,
                *ctx.read(self.phase)?,
                self.relative,
                self.anchor,
            );
            Ok(NodeShape::RRect(RRect::new_rect_xy(clip, r, r)))
        });
        let dst = Reactive::dynamic(deps, move |ctx| {
            Ok(self
                .frame
                .layout(
                    ctx.read(image)?.as_ref(),
                    *ctx.read(self.pose)?,
                    *ctx.read(self.phase)?,
                    self.relative,
                    self.anchor,
                )
                .1)
        });
        CustomImageGeometry {
            shape,
            dst,
            auto_bounds: true,
        }
    }
}

pub(crate) struct Viewer {
    pub alpha: Slot<f32>,
    pose: Slot<[f32; 4]>,
    phase: ScalarMotion,
    motion: [ScalarMotion; 4],
    anchor: Option<Rect>,
    pub stage: Rect,
    index: Option<usize>,
    count: usize,
    gesture: Gesture,
}

impl Viewer {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            alpha: engine.create_slot(1.),
            pose: engine.create_slot(IDENTITY),
            phase: ScalarMotion::at(1.),
            motion: IDENTITY.map(ScalarMotion::at),
            anchor: None,
            stage: Rect::default(),
            index: None,
            count: 0,
            gesture: Gesture::new(),
        }
    }
    pub fn teardown(&self, engine: &mut UiEngine) -> anyhow::Result<()> {
        engine.destroy_slot(self.pose)?;
        engine.destroy_slot(self.alpha)?;
        Ok(())
    }
    pub fn open(&mut self, anchor: Option<Rect>, animate: bool) {
        self.index = None;
        self.gesture = Gesture::new();
        self.motion = IDENTITY.map(ScalarMotion::at);
        self.anchor = anchor;
        self.phase.snap(0.);
        self.phase.to(1., !animate || anchor.is_none());
    }
    pub fn close(&mut self, anchor: Option<Rect>, animate: bool) {
        self.gesture = Gesture::new();
        self.anchor = anchor;
        if !animate || anchor.is_none() {
            self.phase.snap(1.);
        } else {
            self.phase.to(0., false);
        }
    }
    pub fn anchored(&self) -> bool {
        self.anchor.is_some()
    }
    pub fn transitioning(&self) -> bool {
        self.phase.active()
    }
    pub fn active(&self) -> bool {
        self.transitioning() || self.motion.iter().any(ScalarMotion::active)
    }
    pub fn sample(&mut self, engine: &mut UiEngine, reduced: bool) -> anyhow::Result<()> {
        let now = motion::now();
        let progress = self.phase.step(now, SPATIAL, Curve::Cover, reduced);
        engine.set_slot(self.alpha, progress)?;
        let values = self
            .motion
            .each_mut()
            .map(|v| v.step(now, STANDARD, Curve::Ease, reduced));
        engine.set_slot(self.pose, values)?;
        Ok(())
    }
    pub fn mount(&mut self, stage: Rect, index: usize, count: usize, reduced: bool) {
        if self.stage != stage || self.index.is_some_and(|old| old != index) {
            let old = self.index;
            let dx = self.motion[3].value;
            self.motion = IDENTITY.map(ScalarMotion::at);
            self.gesture = Gesture::new();
            if self.stage == stage
                && let Some(old) = old
                && index.abs_diff(old) == 1
            {
                // Rebase on the new slide without jumping on finger lift.
                self.motion[3].snap(dx + (index as f32 - old as f32) * stage.width());
                self.motion[3].to(0., reduced);
            }
        }
        self.stage = stage;
        self.index = Some(index);
        self.count = count;
    }
    #[cfg(test)]
    pub fn slide(&self, intrinsic: [f32; 2], index: usize) -> Slide {
        Slide {
            frame: Frame {
                stage: self.stage,
                intrinsic,
            },
            relative: index as isize - self.index.unwrap_or(0) as isize,
            pose: self.pose,
            phase: self.alpha,
            anchor: self.anchor,
        }
    }
    pub fn zoom(&self) -> f32 {
        self.motion[0].value
    }
    pub fn pose_value(&self) -> [f32; 4] {
        self.motion.map(|m| m.value)
    }
    pub fn alpha_value(&self) -> f32 {
        self.phase.value
    }
    pub fn anchor_rect(&self) -> Option<Rect> {
        self.anchor
    }
    pub fn tracking(&self) -> bool {
        !self.gesture.contacts.is_empty()
    }
    pub fn cancel(&mut self, reduced: bool) {
        self.gesture = Gesture::new();
        self.motion[3].to(0., reduced);
    }

    // Preserve the point under the fingers, clamping each axis separately.
    fn transform(
        &mut self,
        base: Rect,
        zoom: f32,
        focal: [f32; 2],
        delta: [f32; 2],
        instant: bool,
    ) {
        let ratio = zoom / self.zoom();
        let center = [base.center_x(), base.center_y()];
        let limits = [
            (base.width() * zoom - self.stage.width()).max(0.) * 0.5,
            (base.height() * zoom - self.stage.height()).max(0.) * 0.5,
        ];
        for i in 0..2 {
            let d = focal[i] - center[i];
            let pan = (self.motion[i + 1].value - d + delta[i]) * ratio + d;
            self.motion[i + 1].to(pan.clamp(-limits[i], limits[i]), instant);
        }
        self.motion[0].to(zoom, instant);
    }

    pub fn input(
        &mut self,
        sample: PointerSample,
        base: Rect,
        backdrop: bool,
        edge: bool,
        reduced: bool,
    ) -> Intent {
        let [x, y] = sample.position;
        if sample.kind == Kind::Cancel {
            self.cancel(reduced);
            return Intent::None;
        }
        if sample.kind == Kind::Down {
            if !self.tracking() {
                self.gesture.start = [x, y];
                self.gesture.slide_start = self.motion[3].value;
                self.gesture.backdrop = backdrop;
                self.gesture.can_page = !edge && self.zoom() <= 1.001;
                self.gesture.axis = None;
                for m in &mut self.motion[..3] {
                    m.snap(m.value);
                }
            } else {
                // A pinch owns the entire remaining contact sequence, even
                // after returning to 1x or lifting all but one finger.
                self.gesture.can_page = false;
                self.motion[3].to(0., reduced);
            }
            self.gesture.base_zoom = self.zoom();
        }
        let Ok(events) = self.gesture.send(sample) else {
            self.cancel(reduced);
            return Intent::None;
        };
        let [sx, sy] = self.gesture.start;
        let (dx, dy) = (x - sx, y - sy);
        if events.dismiss {
            return Intent::Dismiss;
        }
        if events.double {
            let z = if self.motion[0].target > 1.001 {
                1.
            } else {
                2.
            };
            self.transform(base, z, [x, y], [0.; 2], reduced);
        }
        if let Some((focal, delta, scale)) = events.update {
            if self.gesture.can_page {
                let horizontal = self.gesture.axis.get_or_insert(dx.abs() > 1.3 * dy.abs());
                if *horizontal {
                    let i = self.index.unwrap_or(0);
                    let end = dx > 0. && i == 0 || dx < 0. && i + 1 >= self.count;
                    let offset = self.gesture.slide_start + if end { dx * 0.18 } else { dx };
                    self.motion[3].snap(offset.clamp(-self.stage.width(), self.stage.width()));
                }
            } else {
                let z = (self.gesture.base_zoom * scale).clamp(1., 4.);
                self.transform(base, z, focal, delta, true);
            }
        }
        if sample.kind == Kind::Up {
            self.gesture.base_zoom = self.zoom();
            if !self.tracking() {
                let step = if dx < 0. { 1 } else { -1 };
                if self.gesture.can_page
                    && self.gesture.axis == Some(true)
                    && dx.abs() >= 48.
                    && dx.abs() > 1.3 * dy.abs()
                    && self
                        .index
                        .and_then(|i| i.checked_add_signed(step))
                        .is_some_and(|i| i < self.count)
                {
                    return Intent::Step(step);
                }
                self.motion[3].to(0., reduced);
            }
        }
        Intent::None
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Intent {
    None,
    Dismiss,
    Step(isize),
}

#[derive(Default)]
struct Events {
    dismiss: bool,
    double: bool,
    update: Option<([f32; 2], [f32; 2], f32)>,
}

struct Gesture {
    arena: GestureArenaManager,
    scale: ScaleRecognizer,
    tap: TapRecognizer,
    double: DoubleTapRecognizer,
    contacts: Vec<PointerId>,
    start: [f32; 2],
    slide_start: f32,
    base_zoom: f32,
    backdrop: bool,
    can_page: bool,
    axis: Option<bool>,
}

impl Gesture {
    fn new() -> Self {
        let mut arena = GestureArenaManager::new();
        let scale = ScaleRecognizer::new(
            arena.register_recognizer(),
            ScaleConfig {
                min_pointers: 1,
                touch_slop: SLOP.next_up(),
                ..Default::default()
            },
        )
        .expect("valid scale slop");
        let tap = TapRecognizer::new(arena.register_recognizer(), TapConfig { max_slop: SLOP })
            .expect("valid tap slop");
        let double = DoubleTapRecognizer::new(
            arena.register_recognizer(),
            DoubleTapConfig {
                max_slop: SLOP,
                ..Default::default()
            },
        )
        .expect("valid double tap slop");
        Self {
            arena,
            scale,
            tap,
            double,
            contacts: vec![],
            start: [0.; 2],
            slide_start: 0.,
            base_zoom: 1.,
            backdrop: false,
            can_page: false,
            axis: None,
        }
    }

    fn send(&mut self, sample: PointerSample) -> Result<Events, GestureError> {
        self.double.tick(sample.timestamp_ns, &mut self.arena);
        if sample.kind == Kind::Down {
            if let [first] = self.contacts.as_slice() {
                // Do not let the first finger complete a tap after a pinch.
                let cancel = PointerSample {
                    pointer: *first,
                    kind: Kind::Cancel,
                    ..sample
                };
                self.tap.handle_pointer(cancel, &mut self.arena)?;
                self.double.handle_pointer(cancel, &mut self.arena)?;
            }
            self.contacts.push(sample.pointer);
        } else if !self.contacts.contains(&sample.pointer) {
            return Ok(Events::default());
        }
        let mut taps = Default::default();
        let mut doubles = Default::default();
        if self.contacts.len() == 1 {
            if self.backdrop {
                taps = self.tap.handle_pointer(sample, &mut self.arena)?;
            } else {
                doubles = self.double.handle_pointer(sample, &mut self.arena)?;
            }
        }
        let mut scales = self.scale.handle_pointer(sample, &mut self.arena)?;
        match sample.kind {
            Kind::Down => self.arena.close(sample.pointer),
            Kind::Up => {
                self.arena.sweep(sample.pointer);
                self.contacts.retain(|id| *id != sample.pointer);
            }
            _ => {}
        }
        for outcome in self.arena.drain_outcomes() {
            taps.extend(self.tap.on_arena_outcome(outcome));
            doubles.extend(self.double.on_arena_outcome(outcome));
            scales.extend(self.scale.on_arena_outcome(outcome));
        }
        Ok(Events {
            dismiss: taps.iter().any(|e| matches!(e, TapEvent::Tap { .. })),
            double: doubles
                .iter()
                .any(|e| matches!(e, DoubleTapEvent::DoubleTap { .. })),
            update: scales.iter().find_map(|e| match *e {
                ScaleEvent::Update {
                    focal_point,
                    focal_delta,
                    scale,
                    ..
                } => Some((focal_point, focal_delta, scale)),
                _ => None,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_zoom_and_origin_crop_keep_pixel_aspect() {
        let frame = Frame {
            stage: Rect::from_xywh(0., 64., 1280., 712.),
            intrinsic: [1600., 800.],
        };
        let wide = frame.bounds(None);
        assert_eq!([wide.width(), wide.height()], [1088., 544.]);
        let portrait = Frame {
            intrinsic: [480., 960.],
            ..frame
        }
        .bounds(None);
        assert_eq!([portrait.width(), portrait.height()], [356., 712.]);
        let zoom = frame.layout(None, [2., 0., 0., 0.], 1., 0, None).1;
        assert_eq!(zoom.width(), wide.width() * 2.);
        assert_eq!(zoom.center(), wide.center());
        let origin = Rect::from_xywh(45., 77., 56., 84.);
        for t in [0., 0.3, 0.6, 1.] {
            let (clip, dst, _) = frame.layout(None, IDENTITY, t, 0, Some(origin));
            assert!((dst.width() / dst.height() - 2.).abs() < 0.001);
            if t == 0. {
                assert_eq!(clip, origin);
            }
            if t == 1. {
                assert_eq!(dst, wide);
            }
        }
        let phone = Frame {
            stage: Rect::from_wh(390., 780.),
            ..frame
        };
        assert!((phone.bounds(None).width() - 366.6).abs() < 0.01);
    }

    #[test]
    fn spatial_reversal_retargets_visible_frame_and_reduced_motion_snaps() -> anyhow::Result<()> {
        let mut engine = UiEngine::new();
        let mut viewer = Viewer::new(&mut engine);
        let start = motion::now();
        let sample = |viewer: &mut Viewer, engine: &mut UiEngine, ms: u64, reduced: bool| {
            let _frame = motion::Frame::at(start + std::time::Duration::from_millis(ms));
            viewer.sample(engine, reduced).unwrap();
            *engine.get_slot(viewer.alpha).unwrap()
        };
        let anchor = Some(Rect::from_wh(56., 84.));
        viewer.open(anchor, true);
        assert_eq!(sample(&mut viewer, &mut engine, 0, false), 0.);
        let progress = sample(&mut viewer, &mut engine, 32, false);
        assert!(progress > 0. && progress < 1.);
        viewer.close(anchor, true);
        assert_eq!(sample(&mut viewer, &mut engine, 48, false), progress);
        assert!(sample(&mut viewer, &mut engine, 80, false) < progress);
        assert_eq!(sample(&mut viewer, &mut engine, 96, true), 0.);
        viewer.open(anchor, false);
        assert_eq!(sample(&mut viewer, &mut engine, 112, true), 1.);
        assert!(!viewer.active());
        viewer.teardown(&mut engine)
    }

    #[test]
    fn gallery_swipe_resists_edges_and_rebases_without_a_jump() {
        let mut engine = UiEngine::new();
        let mut viewer = Viewer::new(&mut engine);
        let stage = Rect::from_wh(400., 700.);
        viewer.mount(stage, 0, 3, false);
        let input = |v: &mut Viewer, kind, x| {
            v.input(
                PointerSample {
                    pointer: PointerId(1),
                    kind,
                    position: [x, 350.],
                    timestamp_ns: 0,
                },
                stage,
                false,
                false,
                false,
            )
        };
        input(&mut viewer, Kind::Down, 120.);
        input(&mut viewer, Kind::Move, 220.);
        assert!(viewer.motion[3].value > 0. && viewer.motion[3].value < 50.);
        assert_eq!(input(&mut viewer, Kind::Up, 220.), Intent::None);
        assert_eq!(viewer.motion[3].target, 0.);
        viewer.sample(&mut engine, true).unwrap();
        input(&mut viewer, Kind::Down, 280.);
        input(&mut viewer, Kind::Move, 90.);
        assert_eq!(viewer.motion[3].value, -190.);
        assert_eq!(input(&mut viewer, Kind::Up, 90.), Intent::Step(1));
        viewer.mount(stage, 1, 3, false);
        assert_eq!(viewer.motion[3].value, 210.);
        assert_eq!(viewer.motion[3].target, 0.);
        viewer.cancel(true);
        assert!(!viewer.active());
    }
}
