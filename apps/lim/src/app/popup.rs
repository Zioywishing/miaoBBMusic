//! Animated overlays reuse two LIM slots. Motion and hit tests share one
//! transform, and no widget has to be recreated on an animation tick.
use super::*;
use lim_ui_core::{
    ClipScope, HitMode, NodeShape, Prop, Reactive, SaveLayerSpec, Slot, UiEngine, VisualSpec,
};

#[derive(Copy, Clone, PartialEq, Eq)]
enum Kind {
    Sheet,
    Dialog,
    Menu,
}

#[derive(Clone, Copy)]
enum Travel {
    Horizontal(f32),
    Vertical(f32),
    Dialog(f32, f32),
    Menu,
}

pub(crate) struct Popup {
    kind: Option<Kind>,
    started: Option<Instant>,
    travel: Travel,
    matrix: Slot<sk::Matrix>,
    opacity: Slot<f32>,
    closing: Option<Modal>,
    origin: f32,
}
impl Popup {
    pub(super) fn new(engine: &mut UiEngine) -> Self {
        Self {
            kind: None,
            started: None,
            travel: Travel::Menu,
            matrix: engine.create_slot(sk::Matrix::new_identity()),
            opacity: engine.create_slot(1f32),
            closing: None,
            origin: 0.,
        }
    }
    pub(super) fn closing(&self) -> Option<&Modal> {
        self.closing.as_ref()
    }
    pub(super) fn active(&self) -> bool {
        self.started.is_some()
    }
    pub(super) fn sync(&mut self, modal: Option<&Modal>, reduced: bool) {
        if modal.is_some() || reduced {
            self.closing = None
        }
        let kind = modal.or(self.closing.as_ref()).map(|v| match v {
            Modal::Drawer(_) => Kind::Sheet,
            Modal::Menu(..) | Modal::More => Kind::Menu,
            _ => Kind::Dialog,
        });
        if kind != self.kind {
            self.origin = 0.;
            self.started = kind.filter(|_| !reduced).map(|_| Instant::now());
            self.kind = kind;
        }
        if reduced {
            self.started = None;
        }
    }
    pub(super) fn hide(&mut self, modal: Modal) {
        if self.kind.is_none() {
            return;
        }
        self.origin = self.progress();
        self.closing = Some(modal);
        self.started = Some(Instant::now());
    }
    pub(super) fn cancel(&mut self) {
        self.kind = None;
        self.started = None;
        self.closing = None;
    }
    pub(super) fn finished(&mut self) -> bool {
        if self
            .started
            .is_some_and(|start| start.elapsed() >= Duration::from_millis(160))
        {
            self.started = None;
            if self.closing.take().is_some() {
                self.kind = None
            }
            return true;
        }
        false
    }
    fn progress(&self) -> f32 {
        let progress = self.started.map_or(1., |t| {
            crate::chrome::ease(t.elapsed().as_secs_f32() * 1000.)
        });
        if self.closing.is_some() {
            self.origin * (1. - progress)
        } else {
            self.origin + (1. - self.origin) * progress
        }
    }
    pub(super) fn sample(&self, engine: &mut UiEngine) -> Result<()> {
        if !self.active() {
            return Ok(());
        }
        let a = self.progress();
        let k = 1. - a;
        let transform = match self.travel {
            Travel::Horizontal(width) => sk::Matrix::translate((width * k, 0.)),
            Travel::Vertical(height) => sk::Matrix::translate((0., height * k)),
            Travel::Dialog(cx, cy) => {
                let mut m = sk::Matrix::new_identity();
                let scale = 1. - 0.02 * k;
                m.set_scale_translate(
                    (scale, scale),
                    (cx * (1. - scale), cy * (1. - scale) + 8. * k),
                );
                m
            }
            Travel::Menu => sk::Matrix::translate((0., -4. * k)),
        };
        engine.set_slot(self.matrix, transform)?;
        engine.set_slot(self.opacity, a)?;
        Ok(())
    }
    pub(super) fn group(&mut self, ui: &mut Ui<'_>, dialog: bool) {
        self.travel = if dialog {
            Travel::Dialog(ui.w / 2., ui.h / 2.)
        } else {
            Travel::Menu
        };
        self.wrap(ui, None, true);
    }
    pub(crate) fn drawer(&mut self, ui: &mut Ui<'_>, [x, y, w, h]: [f32; 4], bottom: bool) {
        self.travel = if bottom {
            Travel::Vertical(h)
        } else {
            Travel::Horizontal(w)
        };
        self.wrap(ui, (!bottom).then(|| Rect::from_xywh(x, y, w, h)), bottom);
    }
    fn wrap(&self, ui: &mut Ui<'_>, clip: Option<Rect>, fade: bool) {
        if !self.active() {
            return;
        }
        let bounds = Rect::from_wh(ui.w, ui.h);
        if let Some(clip) = clip {
            ui.parent = ui.scene.add(
                ui.parent,
                bounds,
                VisualSpec {
                    clip: ClipScope::Children,
                    shape: Reactive::Static(NodeShape::Rect(clip)),
                    hit: HitMode::PassThroughSelf,
                    ..Default::default()
                },
            );
        }
        ui.parent = ui.scene.add(
            ui.parent,
            bounds,
            VisualSpec {
                hit: if self.closing.is_some() {
                    HitMode::IgnoreSubtree
                } else {
                    HitMode::PassThroughSelf
                },
                transform: Prop::Slot(self.matrix),
                layer: fade.then(|| SaveLayerSpec {
                    opacity: Prop::Slot(self.opacity),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
    }
    pub(crate) fn scrim(&self, ui: &mut Ui<'_>, color: sk::Color) {
        if !self.active() {
            ui.rect(0., 0., ui.w, ui.h, 0., color);
            return;
        }
        let alpha = self.opacity;
        let bounds = Rect::from_wh(ui.w, ui.h);
        ui.scene.add(
            ui.parent,
            bounds,
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                content: vec![lim_ui_core::DrawOp::Shape {
                    geometry: None,
                    bounds: lim_ui_core::BoundsPolicy::Auto,
                    paint: Reactive::dynamic([alpha.into()], move |ctx| {
                        let a = (color.a() as f32 * *ctx.read(alpha)?).round() as u8;
                        Ok(crate::scene::fill(color.with_a(a)))
                    }),
                }],
                ..Default::default()
            },
        );
    }
}
