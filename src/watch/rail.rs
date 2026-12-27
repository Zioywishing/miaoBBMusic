//! The tab row lives in the vertical lane for input routing. Its counter
//! translation is sampled from the live lane, independent of row virtualization.
use super::*;
use crate::scene::Offsets;
use lim_ui_core::{Slot, UiEngine};
use skia_safe::Matrix;

pub(crate) struct Rail {
    pub shift: Slot<Matrix>,
    pub height: Slot<f32>,
    corners: Slot<f32>,
    header: Option<(&'static str, &'static str, f32)>,
    saved: Offsets,
}
const FOLD: &str = "watch.fold";
const READING: [&str; 4] = [
    "watch.read.comments",
    "watch.read.queue",
    "watch.read.related",
    "watch.read.subtitles",
];
impl Rail {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            height: engine.create_slot(0.),
            shift: engine.create_slot(Matrix::new_identity()),
            corners: engine.create_slot(1.),
            header: None,
            saved: Offsets::new(),
        }
    }
    pub fn clear(&mut self) {
        self.header = None;
        self.saved.clear();
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        engine.destroy_slot(self.height)?;
        engine.destroy_slot(self.shift)?;
        engine.destroy_slot(self.corners)?;
        self.clear();
        Ok(())
    }
    pub(crate) fn remember(&mut self, pos: &Offsets) {
        for id in READING.into_iter().chain([FOLD]) {
            if let Some(&v) = pos.get(id) {
                self.saved.insert(id, v);
            }
        }
    }
    pub fn save(&self, out: &mut Offsets) {
        out.extend(self.saved.iter().map(|(&k, &v)| (k, v)));
        if let Some((id, key, height)) = self.header
            && let Some(&[_, dy]) = out.get(id)
        {
            let dy = dy.max(0.);
            out.insert(FOLD, [dy.min(height), height]);
            out.insert(key, [0., (dy - height).max(0.)]);
        }
    }
    pub(super) fn mount(
        &mut self,
        offsets: &mut Offsets,
        id: &'static str,
        active: &str,
        height: f32,
    ) -> f32 {
        let key = READING[match active {
            "comments" => 0,
            "queue" => 1,
            "related" => 2,
            _ => 3,
        }];
        self.header = Some((id, key, height));
        if let Some(&[folded, prior]) = self.saved.get(FOLD) {
            let pinned = folded >= prior - 0.5;
            let pos = if pinned {
                height + self.saved.get(key).map_or(0., |v| v[1])
            } else {
                folded.min(height)
            };
            offsets.insert(id, [0., pos]);
        }
        offsets.get(id).map_or(0., |v| v[1])
    }
}
impl crate::scene::Scene {
    pub fn sync_watch_header(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        if let Some((id, _, height)) = self.watch.header
            && let Some(lane) = self.lanes.get(id)
        {
            let delta = lane.state.offset()[1] - height;
            engine.set_slot(self.watch.shift, Matrix::translate((0., delta.max(0.))))?;
            engine.set_slot(self.watch.corners, (-delta / 20.).clamp(0., 1.))?;
        }
        Ok(())
    }
}
fn tab_slots(ui: &Ui<'_>, tabs: &[Tab], w: f32) -> Vec<([f32; 2], f32)> {
    let mut x = 0.;
    let compact = w < 290.;
    tabs.iter()
        .map(|tab| {
            let label = advance(ui, tab.title, 16., true).max(32.);
            let extra = if tab.id == "comments" && !compact {
                36.
            } else {
                0.
            };
            let width = label + extra + if compact { 14. } else { 26. };
            let at = ([x + 4., label - 8.], width);
            x += width;
            at
        })
        .collect()
}
impl Watch<'_> {
    pub(super) fn tabs_header(
        &self,
        ui: &mut Ui<'_>,
        tabs: &[Tab],
        active: &str,
        y: f32,
        pad: f32,
        w: f32,
    ) {
        let p = ui.p;
        let slots = tab_slots(ui, tabs, w);
        let shift = ui.scene.watch.shift;
        let right = pad + w;
        let extent = slots.last().map_or(0., |(p, _)| p[0] + 36.);
        let available = (w - 76.).max(48.).min(w);
        let cur = tabs.iter().position(|t| t.id == active);
        let state = ui.discussion.map(|v| &v.tabs);
        let draw = |ui: &mut Ui<'_>, x: f32, top: f32| {
            for (t, ([left, bar], width)) in tabs.iter().zip(&slots) {
                let tx = x + left - 4.;
                let on = active == t.id;
                line_label(
                    ui,
                    t.title,
                    tx,
                    top,
                    36.,
                    48.,
                    16.,
                    1.4,
                    on,
                    if on { p.ink } else { p.muted },
                );
                if !t.count.is_empty() && w >= 290. {
                    line_label(
                        ui,
                        &t.count,
                        tx + 37.,
                        top + 1.,
                        *width - 43.,
                        48.,
                        12.,
                        1.2,
                        false,
                        p.tertiary,
                    );
                }
                if !on {
                    let from = cur.map_or(*left, |i| slots[i].0[0]);
                    let from_w = cur.map_or(24., |i| slots[i].0[1]);
                    let r = Rect::from_xywh(tx - 4., top, width.min(available.max(44.)), 51.);
                    crate::tabs::TabItem::new(r, on).hit(ui, || {
                        Action::Run(
                            "watch.tab",
                            json!({"tab":t.id,"from":[from,from_w],"to":[left,bar]}),
                        )
                    });
                }
            }
            if let Some(i) = cur {
                crate::tabs::underline(ui, x, top + 42., extent, slots[i].0, state);
            }
        };
        crate::controls::layer(ui, Some(shift), None, true, |ui| {
            let whole = w + 2. * pad;
            ui.rect(0., y, whole, 52., 0., p.surface);
            crate::controls::layer(ui, None, Some(ui.scene.watch.corners), true, |ui| {
                ui.rect(0., y, whole, 20., 0., p.bg);
                ui.rect(0., y, whole, 42., 20., p.surface);
            });
            ui.hit(0., y, whole, 52., Action::None);
            if extent > available {
                ui.hscroll("watch.tabs", pad, y, available, 52., |ui| {
                    draw(ui, 0., 0.);
                    extent
                });
            } else {
                draw(ui, pad, y)
            }
            if active == "comments" && !self.disabled() {
                let time = ui.route.params["commentSort"] == "time";
                label(
                    ui,
                    if time { "最新" } else { "最热" },
                    right - 44.,
                    y,
                    30.,
                    48.,
                    13.,
                    false,
                    p.secondary,
                );
                ui.icon("down", right - 15., y + 17., 14., p.secondary);
                let options = [("hot", "最热"), ("time", "最新")]
                    .iter()
                    .map(|&(key, name)| {
                        Button::new(
                            name,
                            local(
                                json!({"commentSort":key,"commentOffset":null,"commentNext":null}),
                            ),
                        )
                        .active(time == (key == "time"))
                    })
                    .collect();
                ui.hit(right - 56., y, 64., 52., Action::Menu(options));
            } else if active == "related" {
                self.auto_next(ui, right, y + 2.);
            }
            ui.rect(0., y + 51.25, whole, 0.75, 0., p.line);
        });
    }
}
