//! Shared LIM controls. A row gets measured once on mount. Painting and hit
//! registration consume the same rectangles, including fractional safe insets.
use crate::{model::Action, ui::Ui};
use skia_safe::{self as sk, Color, Rect};
use taffy::prelude::{AvailableSpace, Size, Style, TaffyTree, length};

/// Fixed lengths and flexible tracks share the available row. Use unrounded
/// dp here. The root renderer converts to pixels once, at the display DPR.
pub(crate) fn row<const N: usize>(area: Rect, widths: [Option<f32>; N]) -> [Rect; N] {
    flex(area, widths, taffy::FlexDirection::Row)
}
pub(crate) fn column<const N: usize>(area: Rect, heights: [Option<f32>; N]) -> [Rect; N] {
    flex(area, heights, taffy::FlexDirection::Column)
}
fn flex<const N: usize>(
    area: Rect,
    tracks: [Option<f32>; N],
    direction: taffy::FlexDirection,
) -> [Rect; N] {
    let mut tree = TaffyTree::<()>::with_capacity(N + 1);
    tree.disable_rounding();
    let nodes = tracks.map(|w| {
        tree.new_leaf(Style {
            flex_basis: length(w.unwrap_or_default().max(0.)),
            flex_grow: if w.is_some() { 0. } else { 1. },
            flex_shrink: 0.,
            ..Default::default()
        })
        .expect("fresh flex leaf")
    });
    let root = tree
        .new_with_children(
            Style {
                flex_direction: direction,
                size: Size {
                    width: length(area.width().max(0.)),
                    height: length(area.height().max(0.)),
                },
                ..Default::default()
            },
            &nodes,
        )
        .expect("local row tree");
    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(area.width().max(0.)),
            height: AvailableSpace::Definite(area.height().max(0.)),
        },
    )
    .expect("valid row");
    nodes.map(|id| {
        let pos = tree.layout(id).expect("measured row");
        Rect::from_xywh(
            area.left + pos.location.x,
            area.top + pos.location.y,
            pos.size.width,
            pos.size.height,
        )
    })
}

/// An obstruction and the gesture inset overlap. Never add them twice.
pub(crate) fn available(view: Rect, bottom: f32, ime: f32) -> Rect {
    Rect::new(
        view.left,
        view.top,
        view.right,
        (view.bottom - bottom.max(ime)).max(view.top + 1.),
    )
}
pub(crate) fn window(ui: &Ui<'_>, avoid_ime: bool) -> Rect {
    let get = |key: &str| ui.settings[key].as_f64().unwrap_or_default().max(0.) as f32;
    let left = get("safeLeft");
    let top = get("safeAreaInsetTop");
    let bottom = get("safeAreaInsetBottom");
    available(
        Rect::new(left, top, (ui.w - get("safeRight")).max(left + 1.), ui.h),
        bottom,
        if avoid_ime { get("imeHeight") } else { 0. },
    )
}

/// Intersect the window's unsafe edges with the actual video pane once.
pub(crate) fn video_row(ui: &Ui<'_>, [x, y, w, h]: [f32; 4]) -> Rect {
    let safe = window(ui, false);
    let pad = if w <= 520. { 4. } else { 12. };
    let l = x.max(safe.left) + pad;
    let r = (x + w).min(safe.right) - pad;
    Rect::from_xywh(l, y.max(safe.top) + 4., (r - l).max(0.), 44f32.min(h))
}
pub(crate) struct TopBar {
    pub back: Rect,
    pub title: Rect,
    pub actions: Rect,
}
impl TopBar {
    pub fn layout(area: Rect, trailing: f32, gap: f32) -> Self {
        let back = 44f32.min(area.width() / 2.);
        let end = trailing.min((area.width() - back).max(0.));
        let gap = gap.min((area.width() - back - end).max(0.));
        let [back, _, title, actions] = row(area, [Some(back), Some(gap), None, Some(end)]);
        Self {
            back,
            title,
            actions,
        }
    }
    pub fn back(&self, ui: &mut Ui<'_>, ink: Color) {
        icon_button(ui, self.back, "back", 20., ink, Action::Back)
    }
}

pub fn icon_button(ui: &mut Ui<'_>, r: Rect, name: &str, size: f32, color: Color, action: Action) {
    icon_action(ui, r, size, action, |ui, x, y| {
        ui.icon(name, x, y, size, color)
    })
}
pub fn icon_action(
    ui: &mut Ui<'_>,
    r: Rect,
    size: f32,
    action: Action,
    paint: impl FnOnce(&mut Ui<'_>, f32, f32),
) {
    paint(ui, r.center_x() - size / 2., r.center_y() - size / 2.);
    if action != Action::None {
        ui.hit(r.left, r.top, r.width(), r.height(), action);
    }
}
pub fn pill(ui: &mut Ui<'_>, r: Rect, bg: Color, border: Option<Color>) {
    let radius = r.height().min(r.width()) * 0.5;
    ui.rect(r.left, r.top, r.width(), r.height(), radius, bg);
    if let Some(color) = border {
        ui.border(r.left, r.top, r.width(), r.height(), radius, color);
    }
}

pub fn switch(ui: &mut Ui<'_>, x: f32, cy: f32, on: bool, opacity: f32, shadow: bool) {
    let p = ui.p;
    let fade = |c: Color| c.with_a((c.a() as f32 * opacity.clamp(0., 1.)).round() as u8);
    pill(
        ui,
        Rect::from_xywh(x, cy - 11., 40., 22.),
        fade(if on { p.cta } else { p.soft }),
        (!on).then(|| fade(p.strong)),
    );
    let cx = x + if on { 29. } else { 11. };
    if shadow {
        ui.paint(cx - 11., cy - 11., 22., 23., |c| {
            let mut paint = crate::scene::fill(fade(Color::BLACK.with_a(61)));
            paint.set_mask_filter(sk::MaskFilter::blur(sk::BlurStyle::Normal, 1., true));
            c.draw_circle((11., 12.), 8., &paint);
        });
    }
    ui.rect(
        cx - 8.,
        cy - 8.,
        16.,
        16.,
        8.,
        fade(if on { p.on_cta } else { p.muted }),
    );
}

pub enum Avatar<'a> {
    Profile(Color),
    Initial(&'a str, f32),
    Creator(&'a str, f32),
}
pub fn avatar(ui: &mut Ui<'_>, x: f32, y: f32, d: f32, url: &str, style: Avatar<'_>) {
    let p = ui.p;
    let r = d * 0.5;
    let profile = matches!(style, Avatar::Profile(_));
    let bg = if let Avatar::Profile(color) = style {
        color
    } else {
        p.soft
    };
    ui.rect(x, y, d, d, r, bg);
    let mut icon_size = d * 0.5;
    let text = match style {
        Avatar::Profile(_) => None,
        Avatar::Creator("", _) => {
            icon_size = 17.6;
            None
        }
        Avatar::Creator(n, f) | Avatar::Initial(n, f) => Some((n, f)),
    };
    if let Some((name, font)) = text {
        let initial = name
            .trim()
            .chars()
            .next()
            .unwrap_or('U')
            .to_uppercase()
            .to_string();
        ui.center(&initial, x, y, d, d, font, true, p.muted);
    } else {
        ui.icon(
            "login",
            x + r - icon_size / 2.,
            y + r - icon_size / 2.,
            icon_size,
            p.muted,
        );
    }
    if !url.is_empty() {
        let pad = if profile { 0. } else { 1. };
        ui.avatar_image(url, x + pad, y + pad, d - pad * 2., d - pad * 2., r - pad);
    }
    if !profile {
        let color = if matches!(style, Avatar::Initial(..)) {
            p.line.with_a(20)
        } else {
            p.line
        };
        ui.border(x, y, d, d, r, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asymmetric_cutouts_and_long_tools_do_not_overlap_title() {
        for (width, left, right) in [
            (320., 0., 0.),
            (844., 49., 0.),
            (931., 0., 56.),
            (711., 24.5, 24.),
        ] {
            for tools in [44., 92., 235., 467.] {
                let area = Rect::new(left + 4., 20., width - right - 4., 64.);
                let bar = TopBar::layout(area, tools, 8.);
                assert_eq!(bar.back.left, area.left);
                assert_eq!(bar.back.height(), 44.);
                assert!(
                    bar.back.right <= bar.title.left && bar.title.right <= bar.actions.left + 0.001
                );
                assert!((area.right - bar.actions.right).abs() < 0.001);
            }
        }
    }
}
