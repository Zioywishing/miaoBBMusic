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
    Menu(f32, f32),
}

pub(crate) struct Popup {
    kind: Option<Kind>,
    menu_id: u64,
    started: Option<Instant>,
    travel: Travel,
    last_anchor: Option<(f32, f32)>,
    pub(super) slots: Option<(Slot<sk::Matrix>, Slot<f32>)>,
    matrix: Slot<sk::Matrix>,
    opacity: Slot<f32>,
    closing: Option<Modal>,
    origin: f32,
}
impl Popup {
    pub(super) fn new(engine: &mut UiEngine) -> Self {
        Self {
            kind: None,
            menu_id: 0,
            started: None,
            travel: Travel::Menu(0., 0.),
            last_anchor: None,
            slots: None,
            matrix: engine.create_slot(sk::Matrix::new_identity()),
            opacity: engine.create_slot(1f32),
            closing: None,
            origin: 0.,
        }
    }
    pub(super) fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        engine.destroy_slot(self.matrix)?;
        engine.destroy_slot(self.opacity)?;
        self.cancel();
        Ok(())
    }
    pub(super) fn closing(&self) -> Option<&Modal> {
        self.closing.as_ref()
    }
    pub(super) fn active(&self) -> bool {
        self.started.is_some()
    }
    pub(super) fn keep_sheet(&mut self) {
        self.kind = Some(Kind::Sheet);
        self.started = None;
        self.closing = None;
        self.origin = 1.;
    }
    pub(super) fn set_menu_anchor(&mut self, anchor: (f32, f32)) {
        self.last_anchor = Some(anchor);
        if matches!(self.travel, Travel::Menu(..)) {
            self.travel = Travel::Menu(anchor.0, anchor.1);
        }
    }
    pub(super) fn last_anchor(&self) -> Option<(f32, f32)> {
        self.last_anchor
    }
    pub(super) fn sync(&mut self, modal: Option<&Modal>, menu_id: u64, reduced: bool) {
        let reopening =
            (modal.is_some() && self.closing.is_some() && !reduced).then(|| self.progress());
        if modal.is_some() || reduced {
            self.closing = None
        }
        let kind = modal.or(self.closing.as_ref()).map(|v| match v {
            Modal::Drawer(_) => Kind::Sheet,
            Modal::Menu(..) => Kind::Menu,
            _ => Kind::Dialog,
        });
        let menu_replaced =
            kind == Some(Kind::Menu) && self.kind == Some(Kind::Menu) && self.menu_id != menu_id;
        if kind != self.kind || menu_replaced {
            self.origin = 0.;
            self.started = kind.filter(|_| !reduced).map(|_| crate::motion::now());
            self.kind = kind;
            if kind == Some(Kind::Menu) {
                self.menu_id = menu_id;
            } else {
                self.last_anchor = None;
            }
        } else if let Some(value) = reopening {
            self.origin = value;
            self.started = Some(crate::motion::now());
            if kind == Some(Kind::Menu) {
                self.menu_id = menu_id;
            }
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
        self.started = Some(crate::motion::now());
    }
    pub(super) fn cancel(&mut self) {
        self.kind = None;
        self.started = None;
        self.closing = None;
        self.last_anchor = None;
    }
    pub(super) fn finished(&mut self) -> bool {
        if self
            .started
            .is_some_and(|start| crate::motion::elapsed(&start) >= Duration::from_millis(160))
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
            crate::chrome::ease(crate::motion::elapsed(&t).as_secs_f32() * 1000.)
        });
        if self.closing.is_some() {
            self.origin * (1. - progress)
        } else {
            self.origin + (1. - self.origin) * progress
        }
    }
    pub(super) fn sample(&self, engine: &mut UiEngine) -> Result<()> {
        if self.kind.is_none() {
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
            Travel::Menu(cx, cy) => {
                let mut m = sk::Matrix::new_identity();
                let scale = 1. - 0.02 * k;
                m.set_scale_translate(
                    (scale, scale),
                    (cx * (1. - scale), cy * (1. - scale) - 4. * k),
                );
                m
            }
        };
        if let Some((matrix, opacity)) = self.slots {
            engine.set_slot(matrix, transform)?;
            engine.set_slot(opacity, a)?;
        }
        engine.set_slot(self.matrix, transform)?;
        engine.set_slot(self.opacity, a)?;
        Ok(())
    }
    pub(crate) fn group(&mut self, ui: &mut Ui<'_>, dialog: bool, anchor: (f32, f32)) {
        self.travel = if dialog {
            let window = crate::components::window(ui, true);
            Travel::Dialog(window.center_x(), window.center_y())
        } else {
            Travel::Menu(anchor.0, anchor.1)
        };
        if self.slots.is_none() {
            self.wrap(ui, None, true);
        }
    }
    pub(crate) fn drawer(&mut self, ui: &mut Ui<'_>, [x, y, w, h]: [f32; 4], bottom: bool) {
        self.travel = if bottom {
            Travel::Vertical(h)
        } else {
            Travel::Horizontal(w)
        };
        self.wrap(ui, (!bottom).then(|| Rect::from_xywh(x, y, w, h)), false);
    }
    fn wrap(&self, ui: &mut Ui<'_>, clip: Option<Rect>, fade: bool) {
        if !self.active() {
            return;
        }
        let bounds = Rect::from_wh(ui.w, ui.h);
        if let Some(clip) = clip {
            ui.parent = ui.scene.add(
                ui.engine,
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
            ui.engine,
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
        animated_scrim(ui, color, self.opacity);
    }
}
fn animated_scrim(ui: &mut Ui<'_>, color: sk::Color, alpha: Slot<f32>) {
    let bounds = Rect::from_wh(ui.w, ui.h);
    ui.scene.add(
        ui.engine,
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

/// Full-window article, comment, relation and gallery overlays with independent
/// entering and leaving slot pairs so nested returns keep the parent drawer
/// completely opaque and never double-stack scrims.
pub(super) struct DialogMotion {
    pub(super) enter_matrix: Slot<sk::Matrix>,
    pub(super) enter_opacity: Slot<f32>,
    pub(super) leave_matrix: Slot<sk::Matrix>,
    pub(super) leave_opacity: Slot<f32>,
}
impl DialogMotion {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            enter_matrix: engine.create_slot(sk::Matrix::new_identity()),
            enter_opacity: engine.create_slot(1.),
            leave_matrix: engine.create_slot(sk::Matrix::new_identity()),
            leave_opacity: engine.create_slot(1.),
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        engine.destroy_slot(self.enter_matrix)?;
        engine.destroy_slot(self.enter_opacity)?;
        engine.destroy_slot(self.leave_matrix)?;
        engine.destroy_slot(self.leave_opacity)?;
        Ok(())
    }
    fn sample_pair(
        engine: &mut UiEngine,
        matrix_slot: Slot<sk::Matrix>,
        opacity_slot: Slot<f32>,
        w: f32,
        h: f32,
        a: f32,
        gallery: bool,
    ) -> Result<()> {
        let a = a.clamp(0., 1.);
        let k = 1. - a;
        let matrix = if gallery {
            let mut m = sk::Matrix::new_identity();
            let scale = 1. - 0.04 * k;
            m.set_scale_translate(
                (scale, scale),
                (w * 0.5 * (1. - scale), h * 0.5 * (1. - scale)),
            );
            m
        } else if w <= 600. {
            let sheet_h = h * 0.82;
            sk::Matrix::translate((0., sheet_h * k))
        } else {
            let sheet_w = (w * 0.9).min(416.);
            sk::Matrix::translate((sheet_w * k, 0.))
        };
        engine.set_slot(matrix_slot, matrix)?;
        engine.set_slot(opacity_slot, a)?;
        Ok(())
    }
    pub fn sample_entering(
        &self,
        engine: &mut UiEngine,
        w: f32,
        h: f32,
        a: f32,
        gallery: bool,
    ) -> Result<()> {
        Self::sample_pair(
            engine,
            self.enter_matrix,
            self.enter_opacity,
            w,
            h,
            a,
            gallery,
        )
    }
    pub fn sample_leaving(
        &self,
        engine: &mut UiEngine,
        w: f32,
        h: f32,
        a: f32,
        gallery: bool,
    ) -> Result<()> {
        Self::sample_pair(
            engine,
            self.leave_matrix,
            self.leave_opacity,
            w,
            h,
            a,
            gallery,
        )
    }
    pub fn draw_entering(&self, ui: &mut Ui<'_>, page: &Page, with_scrim: bool) {
        self.draw_layer(
            ui,
            page,
            self.enter_matrix,
            self.enter_opacity,
            false,
            with_scrim,
        );
    }
    pub fn draw_leaving(&self, ui: &mut Ui<'_>, page: &Page, with_scrim: bool) {
        self.draw_layer(
            ui,
            page,
            self.leave_matrix,
            self.leave_opacity,
            true,
            with_scrim,
        );
    }
    fn draw_layer(
        &self,
        ui: &mut Ui<'_>,
        page: &Page,
        matrix: Slot<sk::Matrix>,
        opacity: Slot<f32>,
        leaving: bool,
        with_scrim: bool,
    ) {
        let gallery = ui.route.name == "image";
        if !gallery {
            if with_scrim {
                animated_scrim(ui, ui.p.scrim, opacity);
            }
            if !leaving {
                ui.hit(0., 0., ui.w, ui.h, Action::Back);
            }
        }
        let order = leaving.then(|| std::mem::take(&mut ui.scene.order));
        crate::controls::layer(
            ui,
            Some(matrix),
            gallery.then_some(opacity),
            !leaving,
            |ui| {
                if gallery {
                    crate::social_ui::gallery(ui);
                } else {
                    crate::social_ui::drawer_content(ui, page);
                }
            },
        );
        if let Some(order) = order {
            ui.scene.order = order;
        }
    }
}
