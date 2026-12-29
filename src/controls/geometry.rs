//! Retain the controls and their hit nodes across fullscreen frames. Only
//! surfaces stretch. A control group follows a point on the moving stage.
use super::{Bounds, layer};
use crate::ui::Ui;
use lim_ui_core::{ClipScope, HitMode, NodeShape, Reactive, Slot, UiEngine, VisualSpec};
use skia_safe::{Matrix, Rect};
use std::cell::RefCell;

type Transform = Box<dyn Fn(Bounds) -> Matrix>;

#[derive(Default)]
struct Bindings {
    slots: Vec<Slot<Matrix>>,
    transforms: Vec<Transform>,
}

/// The pool survives remounts. A new layout replaces only the active bindings.
pub(crate) struct StageMotion {
    base: Option<Bounds>,
    rect: Slot<Bounds>,
    bindings: RefCell<Bindings>,
}

impl StageMotion {
    pub(crate) fn new(engine: &mut UiEngine) -> Self {
        Self {
            base: None,
            rect: engine.create_slot([0.; 4]),
            bindings: RefCell::default(),
        }
    }

    pub(super) fn rect_slot(&self) -> Option<Slot<Bounds>> {
        self.base.map(|_| self.rect)
    }

    pub(crate) fn reset(&mut self, base: Option<Bounds>) {
        self.base = base;
        self.bindings.get_mut().transforms.clear();
    }

    pub(crate) fn teardown(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        self.reset(None);
        engine.destroy_slot(self.rect)?;
        for slot in self.bindings.get_mut().slots.drain(..) {
            engine.destroy_slot(slot)?;
        }
        Ok(())
    }

    fn bind(&self, engine: &mut UiEngine, transform: Transform) -> Slot<Matrix> {
        let mut pool = self.bindings.borrow_mut();
        let index = pool.transforms.len();
        if index == pool.slots.len() {
            pool.slots.push(engine.create_slot(Matrix::new_identity()));
        }
        pool.transforms.push(transform);
        pool.slots[index]
    }

    pub(crate) fn sample(
        &mut self,
        engine: &mut UiEngine,
        current: Option<Bounds>,
    ) -> anyhow::Result<Option<Bounds>> {
        let Some(base) = self.base else {
            return Ok(None);
        };
        let r = current
            .filter(|r| r.iter().all(|v| v.is_finite()) && r[2] > 0. && r[3] > 0.)
            .unwrap_or(base);
        engine.set_slot(self.rect, r)?;
        let pool = self.bindings.get_mut();
        for (&slot, transform) in pool.slots.iter().zip(&pool.transforms) {
            engine.set_slot(slot, transform(r))?;
        }
        Ok(Some(r))
    }

    pub(super) fn follow(
        &self,
        ui: &mut Ui<'_>,
        point: impl Fn(Bounds) -> (f32, f32) + 'static,
        draw: impl FnOnce(&mut Ui<'_>),
    ) {
        let shift = self.shift(ui.engine, point);
        layer(ui, shift, None, true, draw);
    }

    pub(super) fn shift(
        &self,
        engine: &mut UiEngine,
        point: impl Fn(Bounds) -> (f32, f32) + 'static,
    ) -> Option<Slot<Matrix>> {
        let (x, y) = point(self.base?);
        Some(self.bind(
            engine,
            Box::new(move |r| {
                let (tx, ty) = point(r);
                Matrix::translate((tx - x, ty - y))
            }),
        ))
    }

    /// Fixed-size text may use only the gap between the left and right groups.
    pub(super) fn clip_text(
        &self,
        ui: &mut Ui<'_>,
        area: Rect,
        available: impl Fn(Bounds) -> f32 + 'static,
        draw: impl FnOnce(&mut Ui<'_>),
    ) {
        self.clip(
            ui,
            HitMode::IgnoreSubtree,
            move |r| Rect::from_xywh(area.left, area.top, available(r).max(0.), area.height()),
            draw,
        );
    }

    /// A narrower intermediate stage can clip long labels and transient panels.
    pub(crate) fn clip_stage(&self, ui: &mut Ui<'_>, draw: impl FnOnce(&mut Ui<'_>)) {
        self.clip(ui, HitMode::PassThroughSelf, surface, draw);
    }

    fn clip(
        &self,
        ui: &mut Ui<'_>,
        hit: HitMode,
        bounds: impl Fn(Bounds) -> Rect + 'static,
        draw: impl FnOnce(&mut Ui<'_>),
    ) {
        let Some(rect) = self.rect_slot() else {
            return draw(ui);
        };
        let parent = ui.parent;
        ui.parent = ui.scene.add(
            ui.engine,
            parent,
            Rect::from_wh(ui.w, ui.h),
            VisualSpec {
                hit,
                clip: ClipScope::Children,
                shape: Reactive::dynamic([rect.into()], move |ctx| {
                    Ok(NodeShape::Rect(bounds(*ctx.read(rect)?)))
                }),
                ..Default::default()
            },
        );
        draw(ui);
        ui.parent = parent;
    }

    /// Only for solid fills, edge gradients and the surface/scrub hit boxes.
    pub(super) fn stretch(
        &self,
        ui: &mut Ui<'_>,
        bounds: impl Fn(Bounds) -> Rect + 'static,
        draw: impl FnOnce(&mut Ui<'_>),
    ) {
        let Some(base) = self.base else {
            return draw(ui);
        };
        let from = bounds(base);
        let matrix = self.bind(
            ui.engine,
            Box::new(move |r| crate::motion::transform(bounds(r), from, 0.)),
        );
        layer(ui, Some(matrix), None, true, draw);
    }
}

pub(super) fn surface([x, y, w, h]: Bounds) -> Rect {
    Rect::from_xywh(x, y, w, h)
}

pub(crate) fn center([x, y, w, h]: Bounds) -> (f32, f32) {
    (x + w * 0.5, y + h * 0.5)
}
