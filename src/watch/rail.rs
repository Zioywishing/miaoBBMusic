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
    pub inline_episode: EpisodeFocus,
    pub drawer_episode: EpisodeFocus,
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
            inline_episode: EpisodeFocus::default(),
            drawer_episode: EpisodeFocus::default(),
        }
    }
    pub fn clear(&mut self) {
        self.inline_episode.row = None;
        self.drawer_episode.row = None;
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
pub(super) fn sticky_corner_radius(scroll_y: f32, header_h: f32) -> f32 {
    let delta = scroll_y - header_h;
    ((-delta / 20.).clamp(0., 1.)) * 20.
}
impl crate::scene::Scene {
    pub fn sync_watch_header(&mut self, engine: &mut UiEngine) -> anyhow::Result<()> {
        if let Some((id, _, height)) = self.watch.header
            && let Some(lane) = self.lanes.get(id)
        {
            let scroll_y = lane.state.offset()[1];
            let delta = scroll_y - height;
            engine.set_slot(self.watch.shift, Matrix::translate((0., delta.max(0.))))?;
            engine.set_slot(
                self.watch.corners,
                sticky_corner_radius(scroll_y, height) / 20.,
            )?;
        }
        Ok(())
    }
}
fn tab_slots(ui: &Ui<'_>, tabs: &[Tab], w: f32) -> Vec<([f32; 2], f32)> {
    let mut x = 0.;
    let compact = w < 290.;
    tabs.iter()
        .map(|tab| {
            let label = advance(ui, &tab.title, 16., true).max(32.);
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
        let corners = ui.scene.watch.corners;
        let right = pad + w;
        let extent = slots.last().map_or(0., |(p, width)| p[0] - 4. + width);
        let available = (w - 76.).max(48.).min(w);
        let cur = tabs.iter().position(|t| t.id == active);
        let state = ui.discussion.map(|v| &v.tabs);
        let draw = |ui: &mut Ui<'_>, x: f32, top: f32| {
            for (t, ([left, bar], width)) in tabs.iter().zip(&slots) {
                let tx = x + left - 4.;
                let on = active == t.id;
                let title_w = (*bar + 8.).max(36.);
                line_label(
                    ui,
                    &t.title,
                    tx,
                    top,
                    title_w,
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
                        tx + title_w + 1.,
                        top + 1.,
                        (*width - title_w - 7.).max(0.),
                        48.,
                        12.,
                        1.2,
                        false,
                        p.tertiary,
                    );
                }
                if !on && !self.loading {
                    let from = cur.map_or(*left, |i| slots[i].0[0]);
                    let from_w = cur.map_or(*bar, |i| slots[i].0[1]);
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
                crate::tabs::underline(ui, x, top + 42., extent.max(w), slots[i].0, state);
            }
        };
        crate::controls::layer(ui, Some(shift), None, true, |ui| {
            let whole = w + 2. * pad;
            let bg_shape = lim_ui_core::Reactive::dynamic([corners.into()], move |ctx| {
                let r = (*ctx.read(corners)? * 20.).clamp(0., 20.);
                if r <= 0.05 {
                    Ok(lim_ui_core::NodeShape::Rect(Rect::new_empty()))
                } else {
                    Ok(lim_ui_core::NodeShape::Rect(Rect::from_wh(
                        whole,
                        (r + 1.).min(20.),
                    )))
                }
            });
            ui.scene.add(
                ui.engine,
                ui.parent,
                Rect::from_xywh(0., y, whole, 20.),
                lim_ui_core::VisualSpec {
                    hit: lim_ui_core::HitMode::IgnoreSubtree,
                    shape: bg_shape,
                    content: vec![lim_ui_core::DrawOp::Shape {
                        geometry: None,
                        paint: lim_ui_core::Reactive::Static(crate::scene::fill(p.bg)),
                        bounds: lim_ui_core::BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            );
            let sheet_shape = lim_ui_core::Reactive::dynamic([corners.into()], move |ctx| {
                let r = (*ctx.read(corners)? * 20.).clamp(0., 20.);
                if r <= 0.05 {
                    Ok(lim_ui_core::NodeShape::Rect(Rect::from_wh(whole, 52.)))
                } else {
                    Ok(lim_ui_core::NodeShape::RRect(
                        skia_safe::RRect::new_rect_radii(
                            Rect::from_wh(whole, 52.),
                            &[
                                skia_safe::Vector::new(r, r),
                                skia_safe::Vector::new(r, r),
                                skia_safe::Vector::new(0., 0.),
                                skia_safe::Vector::new(0., 0.),
                            ],
                        ),
                    ))
                }
            });
            ui.scene.add(
                ui.engine,
                ui.parent,
                Rect::from_xywh(0., y, whole, 52.),
                lim_ui_core::VisualSpec {
                    hit: lim_ui_core::HitMode::IgnoreSubtree,
                    shape: sheet_shape,
                    content: vec![lim_ui_core::DrawOp::Shape {
                        geometry: None,
                        paint: lim_ui_core::Reactive::Static(crate::scene::fill(p.surface)),
                        bounds: lim_ui_core::BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            );
            ui.hit(0., y, whole, 52., Action::None);
            if extent > available {
                ui.hscroll("watch.tabs", pad, y, available, 52., |ui| {
                    draw(ui, 0., 0.);
                    extent
                });
            } else {
                draw(ui, pad, y)
            }
            if active == "comments" && !self.disabled() && !self.loading {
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
            } else if active == "related" && !self.loading {
                self.auto_next(ui, right, y + 2.);
            }
            ui.rect(0., y + 51.25, whole, 0.75, 0., p.line);
        });
    }
}

// Remember the playback identity across scene remounts, never the measured y.
// A new tab, episode or part gets one reveal after lane bounds are known.
#[derive(Default)]
pub(crate) struct EpisodeFocus {
    previous: Option<u64>,
    row: Option<(u64, f32, f32)>,
}

impl EpisodeFocus {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn mark(&mut self, identity: impl Hash, y: f32, h: f32) {
        self.row.get_or_insert((fingerprint(identity), y, h));
    }
    fn take(&mut self) -> Option<(f32, f32)> {
        let (key, y, h) = self.row.take()?;
        (self.previous.replace(key) != Some(key)).then_some((y, h))
    }
}

fn reveal_offset(
    y: f32,
    h: f32,
    offset: f32,
    pinned: f32,
    viewport: f32,
    limit: f32,
) -> Option<f32> {
    if y >= offset + pinned && y + h <= offset + viewport {
        return None;
    }
    let room = (viewport - pinned - h).max(0.);
    Some((y - pinned - room * 0.4).clamp(0., limit))
}

impl crate::scene::Scene {
    pub fn reveal_episode(&mut self, engine: &mut UiEngine, id: &'static str, pinned: f32) {
        let focus = if id == "drawer" {
            &mut self.watch.drawer_episode
        } else {
            &mut self.watch.inline_episode
        };
        let Some((y, h)) = focus.take() else { return };
        let reduced = self.reduced;
        self.scroll(engine, id, |state| {
            if !state.is_dragging()
                && let Some(target) = reveal_offset(
                    y,
                    h,
                    state.offset()[1],
                    pinned,
                    state.viewport_size()[1],
                    state.max_offset()[1],
                )
            {
                if reduced {
                    state.jump_to([0., target])?;
                } else {
                    state.animate_to([0., target], 180., 27.)?;
                }
            }
            Ok(())
        });
    }
}

#[test]
fn episode_reveal_is_bounded_and_never_fights_reading() {
    assert_eq!(reveal_offset(150., 48., 90., 52., 400., 1500.), None);
    assert_eq!(reveal_offset(120., 48., 90., 52., 400., 1500.), Some(0.));
    assert_eq!(reveal_offset(900., 48., 90., 52., 400., 1500.), Some(728.));
    assert_eq!(
        reveal_offset(1800., 48., 90., 52., 400., 1500.),
        Some(1500.)
    );
    let mut focus = EpisodeFocus::default();
    for (id, expected) in [(1, true), (1, false), (2, true)] {
        focus.mark(("season", id), 700., 44.);
        assert_eq!(focus.take().is_some(), expected);
    }
    focus.reset();
    focus.mark(("season", 2), 700., 44.);
    assert!(focus.take().is_some());
}
