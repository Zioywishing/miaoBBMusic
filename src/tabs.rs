//! Animated text tabs. The underline and the incoming list use the same clock.
//! A second tap in flight resumes at the displayed position.
use crate::{
    chrome::{FrameClock, smooth},
    ui::Ui,
};
use anyhow::Result;
use lim_ui_core::{Slot, UiEngine};
use skia_safe::Rect;

pub(crate) struct Motion {
    pub indicator: Slot<[f32; 2]>,
    pub opacity: Slot<f32>,
    translate: Slot<skia_safe::Matrix>,
    shift: [f32; 2],
    motion: Option<(FrameClock, [f32; 2], [f32; 2])>,
}
impl Motion {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            indicator: engine.create_slot([4., 24.]),
            opacity: engine.create_slot(1.),
            translate: engine.create_slot(skia_safe::Matrix::new_identity()),
            shift: [0.; 2],
            motion: None,
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        engine.destroy_slot(self.indicator)?;
        engine.destroy_slot(self.opacity)?;
        engine.destroy_slot(self.translate)?;
        self.motion = None;
        Ok(())
    }
    pub fn start(&mut self, engine: &UiEngine, reduced: bool, from: [f32; 2], to: [f32; 2]) {
        if reduced {
            self.stop();
            return;
        }
        let start = if self.active() && self.shift == [0.; 2] {
            engine.get_slot(self.indicator).copied().unwrap_or(from)
        } else {
            from
        };
        self.shift = [0.; 2];
        self.motion = Some((FrameClock::default(), start, to));
    }
    pub fn slide(&mut self, reduced: bool, offset: [f32; 2]) {
        self.shift = offset;
        self.motion = (!reduced).then(|| (FrameClock::default(), [0.; 2], [0.; 2]));
    }
    pub fn active(&self) -> bool {
        self.motion.is_some()
    }
    pub fn stop(&mut self) {
        self.motion = None;
    }

    pub fn finish(&mut self) -> bool {
        if self
            .motion
            .as_ref()
            .is_some_and(|(clock, _, _)| clock.finished())
        {
            self.stop();
            return true;
        }
        false
    }

    pub fn sample(&mut self, engine: &mut UiEngine, reduced: bool) -> Result<()> {
        let Some((clock, from, to)) = &mut self.motion else {
            return Ok(());
        };
        let t = if reduced {
            1.
        } else {
            smooth(clock.advance(crate::motion::now(), 0.16))
        };
        engine.set_slot(
            self.indicator,
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t),
        )?;
        let [x, y] = self.shift;
        engine.set_slot(
            self.translate,
            skia_safe::Matrix::translate((x * (1. - t), y * (1. - t))),
        )?;
        engine.set_slot(
            self.opacity,
            if self.shift == [0.; 2] {
                0.45 + 0.55 * t
            } else {
                0.15 + 0.85 * t
            },
        )?;
        if reduced {
            self.stop();
        }
        Ok(())
    }
}
pub(crate) fn underline(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    width: f32,
    at: [f32; 2],
    state: Option<&Motion>,
) {
    let slot = state
        .filter(|v| v.active() && v.shift == [0.; 2])
        .map(|v| v.indicator);
    line(ui, x, y, width, at, slot);
}
fn line(ui: &mut Ui<'_>, x: f32, y: f32, width: f32, at: [f32; 2], slot: Option<Slot<[f32; 2]>>) {
    use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, NodeShape, Reactive, VisualSpec};
    let Some(slot) = slot else {
        ui.rect(x + at[0], y, at[1], 3., 1.5, ui.p.ink);
        return;
    };
    let shape = Reactive::dynamic([slot.into()], move |ctx| {
        let [left, width] = *ctx.read(slot)?;
        Ok(NodeShape::RRect(skia_safe::RRect::new_rect_xy(
            Rect::from_xywh(left, 0., width, 3.),
            1.5,
            1.5,
        )))
    });
    ui.scene.add(
        ui.engine,
        ui.parent,
        Rect::from_xywh(x, y, width, 3.),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            shape,
            content: vec![DrawOp::Shape {
                geometry: None,
                paint: Reactive::Static(crate::scene::fill(ui.p.ink)),
                bounds: BoundsPolicy::Auto,
            }],
            ..Default::default()
        },
    );
}
pub(crate) fn body(ui: &mut Ui<'_>, motion: Option<&Motion>, draw: impl FnOnce(&mut Ui<'_>)) {
    let opacity = motion.filter(|m| m.active()).map(|m| m.opacity);
    let shift = motion
        .filter(|m| m.active() && m.shift != [0.; 2])
        .map(|m| m.translate);
    crate::controls::layer(ui, shift, opacity, true, draw)
}

/// All tab styles share a single activation rule. The caller can supply a
/// wider hit box than the text or capsule, but never a second guessed origin.
#[derive(Clone, Copy)]
pub(crate) struct TabItem {
    rect: Rect,
    selected: bool,
}
impl TabItem {
    pub fn new(rect: Rect, selected: bool) -> Self {
        Self { rect, selected }
    }
    pub fn hit(self, ui: &mut Ui<'_>, action: impl FnOnce() -> crate::model::Action) {
        let r = self.rect;
        if !self.selected && r.width() > 0. && r.height() > 0. {
            ui.hit(r.left, r.top, r.width(), r.height(), action());
        }
    }
    pub fn pill(self, ui: &mut Ui<'_>, bg: skia_safe::Color, border: Option<skia_safe::Color>) {
        crate::components::pill(ui, self.rect, bg, border);
    }
    pub fn label(self, ui: &mut Ui<'_>, text: &str, font: f32, top: f32, margin: f32) {
        let r = self.rect;
        ui.text(
            text,
            r.left,
            r.top + top,
            r.width() - margin,
            font,
            self.selected,
            if self.selected { ui.p.ink } else { ui.p.muted },
            1,
        );
    }
}

/// Search and inbox replace the same route when selecting a tab. Keep one
/// retained line for that surface. Do not animate across unrelated screens,
/// a resize, or a period where the strip was absent.
pub(crate) struct RouteLine {
    pub motion: Motion,
    last: Option<(&'static str, f32, [f32; 2])>,
    mounted: bool,
}
impl RouteLine {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            motion: Motion::new(engine),
            last: None,
            mounted: false,
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.motion.teardown(engine)
    }
    pub fn remount(&mut self) {
        if !self.mounted {
            self.last = None;
            self.motion.stop();
        }
        self.mounted = false;
    }
    fn select(
        &mut self,
        engine: &UiEngine,
        key: &'static str,
        width: f32,
        target: [f32; 2],
        reduced: bool,
    ) {
        match self.last {
            Some((id, w, old)) if key == id && w == width && !reduced => {
                if old != target {
                    self.motion.start(engine, false, old, target);
                }
            }
            _ => self.motion.stop(),
        }
        self.mounted = true;
        self.last = Some((key, width, target));
    }
}
pub(crate) fn route_line(
    ui: &mut Ui<'_>,
    key: &'static str,
    x: f32,
    y: f32,
    width: f32,
    at: [f32; 2],
) {
    ui.scene
        .tab_line
        .select(ui.engine, key, width, at, ui.scene.reduced);
    let state = &ui.scene.tab_line.motion;
    let slot = state.active().then_some(state.indicator);
    line(ui, x, y, width, at, slot);
}

#[cfg(test)]
mod tests {
    #[test]
    fn route_selection_retargets_and_does_not_leak_between_pages() {
        let mut engine = lim_ui_core::UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
        let line = &mut scene.tab_line;
        line.select(&engine, "search", 300., [4., 22.], false);
        assert!(!line.motion.active());
        line.remount();
        line.select(&engine, "search", 300., [56., 22.], false);
        line.motion.sample(&mut engine, false).unwrap();
        assert!(line.motion.active());
        let mid = [21., 22.];
        engine.set_slot(line.motion.indicator, mid).unwrap();
        line.select(&engine, "search", 300., [104., 22.], false);
        line.motion.sample(&mut engine, false).unwrap();
        assert_eq!(*engine.get_slot(line.motion.indicator).unwrap(), mid);
        line.select(&engine, "messages", 300., [4., 24.], false);
        assert!(!line.motion.active());
        line.select(&engine, "messages", 300., [66., 24.], true);
        assert!(!line.motion.active());
        line.remount();
        line.remount();
        line.select(&engine, "messages", 300., [4., 24.], false);
        assert!(!line.motion.active());
        scene.teardown(&mut engine).unwrap();
    }
}
