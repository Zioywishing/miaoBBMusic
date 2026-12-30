//! The rail, search button and mini player share one safe-area-aware geometry.
//! These are overlay nodes, never part of a list or its captured cover frame.
use crate::{
    model::{Action, Route},
    ui::Ui,
};
use serde_json::{Value, json};
use skia_safe::{
    self as sk, AutoCanvasRestore, BlurStyle, Canvas, Color, MaskFilter, PaintCap, PaintJoin, Path,
    Rect,
};

mod navigation;
pub(crate) use navigation::NavigationBar;

pub(crate) const NARROW: f32 = 750.;
pub(crate) const TABS: [&str; 4] = ["home", "following", "messages", "me"];
pub(crate) fn primary(route: &Route) -> bool {
    TABS.contains(&route.name)
}
pub fn edge(w: f32) -> f32 {
    if w <= NARROW {
        16.
    } else if w < 1280. {
        24.
    } else {
        32.
    }
}
pub fn rail_width(w: f32) -> f32 {
    if w >= 1280. { 416. } else { 368. }
}
fn inset(settings: &Value, key: &str) -> f32 {
    settings[key].as_f64().unwrap_or(0.).max(0.) as f32
}
pub fn metrics(_: f32, _: f32, route: &Route, settings: &Value) -> (f32, f32) {
    let stage = matches!(route.name, "player" | "detail" | "dynamic" | "comments")
        || route.name == "live" && !route.params["roomId"].is_null();
    if settings["immersive"] == true || stage || primary(route) || route.name == "search" {
        (0., 0.)
    } else {
        (52., 0.)
    }
}
pub fn title(route: &Route) -> &'static str {
    match route.name {
        "favorites" if route.params["pick"].as_str().is_some_and(|s| !s.is_empty()) => "收藏到",
        "favorites" => "我的收藏",
        "later" => "稍后再看",
        "history" => "观看历史",
        "downloads" => "离线缓存",
        "plugins" => "插件管理",
        "plugin" => "插件详情",
        "login" => "账号与登录",
        "settings" => match route.params["section"].as_str() {
            Some("appearance") => "外观",
            Some("content") => "界面与内容",
            Some("playback") => "播放体验",
            Some("storage") => "存储空间",
            Some("backup") => "备份与迁移",
            Some("diagnostics") => "关于与诊断",
            Some("shortcuts") => "快捷键说明",
            Some("blocklist") => "屏蔽管理",
            _ => "设置",
        },
        "space" if route.params["standalone"] == true => "关注与粉丝",
        "space" => "个人空间",
        "collection" => "合集详情",
        "groups" => "关注与分组",
        "dynamic" => "动态详情",
        "comments" => "评论",
        "image" => "图片",
        "live" => "直播",
        "ranking" => "排行榜",
        _ => "",
    }
}
pub fn account(auth: &Value) -> Route {
    if auth["status"] != "authenticated" {
        return Route::root("login");
    }
    let id = &auth["user"]["id"];
    if let Some(mid) = id
        .as_u64()
        .or_else(|| id.as_str()?.parse().ok())
        .filter(|id| *id > 0)
    {
        Route::new("space", json!({"mid":mid}))
    } else {
        Route::root("login")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    pub track: Rect,
    pub search: Rect,
    pub mini: [f32; 4],
    pub phone: bool,
}
impl Dock {
    pub fn new(w: f32, h: f32, settings: &Value, primary: bool) -> Self {
        Self::at(
            w,
            h,
            [
                inset(settings, "safeAreaInsetTop"),
                inset(settings, "safeRight"),
                inset(settings, "safeAreaInsetBottom"),
                inset(settings, "safeLeft"),
            ],
            primary,
        )
    }
    pub fn at(
        w: f32,
        h: f32,
        [top, safe_right, safe_bottom, safe_left]: [f32; 4],
        primary: bool,
    ) -> Self {
        let phone = w <= NARROW;
        let bottom = h - safe_bottom - 20.;
        let available = (w - safe_left - safe_right).max(1.);
        let length = 308_f32
            .min(if phone { available - 16. } else { bottom - top })
            .max(1.);
        let d = 60_f32.min(length / 5.);
        let gap = 12_f32.min(length * 0.04);
        let len = length - d - gap;
        let x = safe_left
            + if phone {
                (available - length) / 2.
            } else {
                edge(w)
            };
        let y = if phone {
            bottom - d
        } else {
            top + ((h - safe_bottom - top - length) / 2.).max(0.)
        };
        let (track, search) = if phone {
            (
                Rect::from_xywh(x, y, len, d),
                Rect::from_xywh(x + len + gap, y, d, d),
            )
        } else {
            (
                Rect::from_xywh(x, y, d, len),
                Rect::from_xywh(x, y + len + gap, d, d),
            )
        };
        let mini = if phone {
            let mh = 72.;
            [x, if primary { y - 12. } else { bottom } - mh, length, mh]
        } else {
            let width =
                (available - 2. * (edge(w) + if primary { 76. } else { 0. })).clamp(1., 688.);
            [
                safe_left + (available - width) / 2.,
                bottom - 64.,
                width,
                64.,
            ]
        };
        Self {
            track,
            search,
            mini,
            phone,
        }
    }
    pub fn button(&self, index: usize) -> Rect {
        let r = self.track;
        let pad = 6.;
        let step = ((if self.phone { r.width() } else { r.height() }) - 2. * pad) / 4.;
        let start = pad + index as f32 * step;
        if self.phone {
            Rect::from_xywh(r.left + start, r.top, step, r.height())
        } else {
            Rect::from_xywh(r.left, r.top + start, r.width(), step)
        }
    }
}
fn shift(w: f32, safe: [f32; 4], shown: f32) -> sk::Matrix {
    let off = 1. - shown;
    sk::Matrix::translate(if w <= NARROW {
        (0., (104. + safe[2]) * off)
    } else {
        (-(edge(w) + 84. + safe[3]) * off, 0.)
    })
}
pub(crate) use crate::motion::{FrameClock, ease, smooth};
fn brush(v: u32) -> sk::Paint {
    crate::scene::fill(Color::from(v))
}
fn stroke(v: u32, w: f32) -> sk::Paint {
    let mut p = brush(v);
    p.set_stroke(true)
        .set_stroke_width(w)
        .set_stroke_cap(PaintCap::Round)
        .set_stroke_join(PaintJoin::Round);
    p
}
fn glyph(
    c: &Canvas,
    i: usize,
    xx: f32,
    yy: f32,
    size: f32,
    ink: u32,
    shadow: bool,
    selection: f32,
) {
    let scale = size / 24.;
    let draw = |x: f32, y: f32, shade: bool, selected: bool, amount: f32| {
        if amount <= 0. {
            return;
        }
        let _guard = AutoCanvasRestore::guard(c, true);
        c.translate((x - size * 0.5, y - size * 0.5))
            .scale((scale, scale));
        let fg = if shade { 0x61121721u32 } else { ink };
        let fg = (fg & 0xffffff) | ((((fg >> 24) as f32 * amount).round() as u32) << 24);
        let mut p = stroke(fg, if i == 4 { 2.12 } else { 1.86 });
        let mut fill = brush(fg);
        if shade {
            for pa in [&mut p, &mut fill] {
                pa.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 0.72 / scale, true));
            }
        }
        let path = |s: &str| {
            c.draw_path(&Path::from_svg(s).unwrap(), &p);
        };
        match i {
            0 => {
                let s = "M2.3 10.4 Q2.3 8.92 3.55 7.87 L10.19 2.48 Q12 1.04 13.81 2.48 L20.45 7.87 Q21.7 8.92 21.7 10.4 V18.79 Q21.7 21.7 18.79 21.7 H15.45 Q14.28 21.7 14.28 20.54 V15.24 C14.28 12.43 9.72 12.43 9.72 15.24 V20.54 Q9.72 21.7 8.55 21.7 H5.21 Q2.3 21.7 2.3 18.79Z";
                c.draw_path(
                    &Path::from_svg(s).unwrap(),
                    if selected { &fill } else { &p },
                );
            }
            1 => {
                // A continuous four-lobe silhouette with open counters in both states.
                let pin=Path::from_svg(concat!(
        "M12 2.45 V12 C9.363 12 7.225 9.862 7.225 7.225 C7.225 4.588 9.363 2.45 12 2.45 Z ",
        "M21.55 12 H12 C12 9.363 14.138 7.225 16.775 7.225 C19.412 7.225 21.55 9.363 21.55 12 Z ",
        "M12 21.55 V12 C14.637 12 16.775 14.138 16.775 16.775 C16.775 19.412 14.637 21.55 12 21.55 Z ",
        "M2.45 12 H12 C12 14.637 9.862 16.775 7.225 16.775 C4.588 16.775 2.45 14.637 2.45 12 Z"
      )).unwrap();
                let mut line = p.clone();
                line.set_stroke_width(if selected { 2.18 } else { 1.86 });
                c.draw_path(&pin, &line);
            }
            2 if selected => {
                let mut outline = String::from(
                    "M12 1.95 C18.3 1.95 22.96 6.19 22.96 11.81 C22.96 17.4 18.3 21.66 12 21.66 Q9.8 21.66 7.8 20.97 L3.95 22.12 Q1.35 23 1.97 20.34 L3.14 17.4 Q1.04 14.96 1.04 11.81 C1.04 6.19 5.7 1.95 12 1.95 Z ",
                );
                for x in [7.45, 12., 16.55] {
                    outline += &format!(
                        "M{} 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z ",
                        x - 1.35
                    );
                }
                let mut outline = Path::from_svg(outline).unwrap();
                outline.set_fill_type(sk::PathFillType::EvenOdd);
                c.draw_path(&outline, &fill);
            }
            3 if selected => {
                c.draw_circle((12., 6.65), 4.98, &fill);
                c.draw_path(&Path::from_svg("M2.92 19.94 C3.09 15.67 7.34 13.14 12 13.14 C16.68 13.14 20.93 15.67 21.08 19.94 Q21.2 22.1 18.6 22.1 H5.4 Q2.8 22.1 2.92 19.94Z").unwrap(),&fill);
            }
            2 => {
                path(
                    "M12 2.88 C17.9 2.88 22.02 6.76 22.02 11.81 C22.02 16.8 17.92 20.74 12 20.74 Q9.79 20.74 7.83 20.01 L3.66 21.27 Q2.66 21.55 2.95 20.52 L4.11 17.22 Q1.98 14.83 1.98 11.81 C1.98 6.76 6.36 2.88 12 2.88 Z",
                );
                for x in [7.65, 12., 16.35] {
                    c.draw_circle((x, 11.95), 1.12, &fill);
                }
            }
            3 => {
                c.draw_circle((12., 7.3), 4.22, &p);
                path(
                    "M3.93 19.57 C4.22 16.16 7.44 14.03 12 14.03 C16.61 14.03 19.78 16.16 20.07 19.57 Q20.19 21.15 18.21 21.15 L5.79 21.15 Q3.79 21.15 3.93 19.57Z",
                );
            }
            4 => {
                c.draw_circle((10.55, 10.55), 7.52, &p);
                path("M15.89 15.89 L21.52 21.52");
            }
            _ => {}
        }
    };
    // At most two glyphs are between their outline and their filled state.
    for (selected, amount) in [(false, 1. - selection), (true, selection)] {
        if shadow {
            draw(xx, yy + 0.42, true, selected, amount);
        }
        draw(xx, yy, false, selected, amount);
    }
}
/// Soft vertical fade scrim blending scrolled content cleanly into the
/// status bar or fixed top bar background with zero offscreen SaveLayer.
pub fn fade_mask(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, solid_h: f32, fade_h: f32, color: Color) {
    let total = (solid_h + fade_h).max(0.);
    if w <= 0. || total <= 0. {
        return;
    }
    let solid = solid_h.clamp(0., total);
    let fade = (total - solid).max(0.);
    ui.paint(x, y, w, total, |c| {
        use sk::gradient::{Colors, Gradient, Interpolation, shaders};
        let stop = |t: f32| (solid + fade * t) / total;
        let alpha = |a: f32| color.with_a((color.a() as f32 * a).round() as u8).into();
        let (colors, positions): (Vec<sk::Color4f>, Vec<f32>) = if fade <= 0.01 {
            (vec![alpha(1.), alpha(1.)], vec![0., 1.])
        } else if solid <= 0.01 {
            (
                vec![alpha(1.), alpha(0.70), alpha(0.26), alpha(0.04), alpha(0.)],
                vec![0., 0.26, 0.58, 0.84, 1.],
            )
        } else {
            (
                vec![
                    alpha(1.),
                    alpha(1.),
                    alpha(0.70),
                    alpha(0.26),
                    alpha(0.04),
                    alpha(0.),
                ],
                vec![0., stop(0.), stop(0.26), stop(0.58), stop(0.84), 1.],
            )
        };
        let gradient = Gradient::new(
            Colors::new(&colors, Some(&positions), sk::TileMode::Clamp, None),
            Interpolation::default(),
        );
        let mut paint = sk::Paint::default();
        paint.set_shader(shaders::linear_gradient(
            ((0., 0.), (0., total)),
            &gradient,
            None,
        ));
        c.draw_rect(Rect::from_wh(w, total), &paint);
    });
}

/// The scrolling lane and its fixed header are siblings on the same page
/// layer. They share the shell's transform, opacity and outgoing capture.
pub(crate) fn page_scaffold(
    ui: &mut Ui<'_>,
    content_x: f32,
    height: f32,
    body: impl FnOnce(&mut Ui<'_>) -> f32,
) {
    ui.scroll("page", 0., 0., ui.w, height, body);
    let top = inset(ui.settings, "safeAreaInsetTop");
    let bar_h = metrics(ui.w, ui.h, ui.route, ui.settings).0;
    let stage = matches!(ui.route.name, "player" | "detail")
        || (ui.route.name == "live" && !ui.route.params["roomId"].is_null());
    let idle_search = ui.route.name == "search"
        && ui.route.params["query"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .is_empty();
    if bar_h > 0. {
        fade_mask(ui, 0., 0., ui.w, top + bar_h, 6., ui.p.bg);
        ui.hit(0., 0., ui.w, top + bar_h, Action::None);
        let safe = crate::components::window(ui, false);
        let left = (content_x - 10.).max(safe.left);
        let bar = crate::components::TopBar::layout(
            Rect::from_xywh(left, top + 4., (safe.right - left - 16.).max(0.), 44.),
            0.,
            0.,
        );
        bar.back(ui, ui.p.ink);
        ui.text(
            title(ui.route),
            bar.title.left,
            top + 11.,
            bar.title.width(),
            20.,
            true,
            ui.p.ink,
            1,
        );
    } else if !stage && !idle_search && top > 0. {
        let fade = top.min(6.);
        fade_mask(ui, 0., 0., ui.w, (top - fade).max(0.), fade, ui.p.bg);
        ui.hit(0., 0., ui.w, top, Action::None);
    }
}

pub fn render_session(ui: &mut Ui<'_>) {
    let top = inset(ui.settings, "safeAreaInsetTop");
    let expired = primary(ui.route) && ui.settings["sessionExpired"] == true;
    ui.scene.sync_session_banner(expired);
    if primary(ui.route) && (expired || ui.scene.session_banner_visible()) {
        crate::controls::layer(
            ui,
            Some(ui.scene.session_shift),
            Some(ui.scene.session_alpha),
            expired,
            |ui| {
                let w = (ui.w - 32.).clamp(1., 400.);
                let x = (ui.w - w) * 0.5;
                ui.rect(x, top + 8., w, 48., 24., ui.p.surface);
                ui.text(
                    "登录已过期，点此重新登录",
                    x + 16.,
                    top + 21.,
                    w - 64.,
                    14.,
                    false,
                    ui.p.ink,
                    1,
                );
                ui.hit(x, top + 8., w - 48., 48., Action::Go(Route::root("login")));
                ui.icon("close", x + w - 32., top + 24., 16., ui.p.muted);
                ui.hit(
                    x + w - 48.,
                    top + 8.,
                    48.,
                    48.,
                    Action::Run("ui.dismissSessionExpired", Value::Null),
                );
            },
        );
    }
}

fn returning_search(ui: &mut Ui<'_>, b: Rect, light: bool) {
    crate::glass::search_plate(ui, b, light);
    crate::controls::layer(ui, Some(ui.scene.search_icon_shift), None, true, |ui| {
        ui.paint(b.left, b.top, b.width(), b.height(), |c| {
            glyph(
                c,
                4,
                b.width() / 2.,
                b.height() / 2.,
                25.,
                if light { 0xff17191f } else { 0xffffffff },
                !light,
                0.,
            )
        });
        ui.hit(
            b.left,
            b.top,
            b.width(),
            b.height(),
            Action::Go(Route::root("search")),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_alignment_and_safe_area() {
        for (viewport, width) in [(390., 308.), (320., 304.), (288., 272.)] {
            let d = Dock::new(viewport, 844., &json!({"safeAreaInsetBottom":16}), true);
            assert_eq!(d.track.left, d.mini[0]);
            assert_eq!(d.search.right, d.mini[0] + width);
            assert_eq!(d.track.top - d.mini[1] - 72., 12.);
            assert_eq!(d.track.bottom, 808.);
            assert!(d.button(0).width() >= 44.);
        }
    }
    #[test]
    fn responsive_rail_and_return() {
        let d = Dock::new(1138., 711., &Value::Null, true);
        assert_eq!(d.track.left, 24.);
        assert_eq!(d.search.top, d.track.bottom + 12.);
        for w in [390., 1138.] {
            let exit = shift(w, [0.; 4], 0.).map_point((0., 0.));
            assert!(if w <= 750. {
                exit.y > 80.
            } else {
                exit.x < -84.
            });
            assert_eq!(
                shift(w, [0.; 4], 1.).map_point((0., 0.)),
                sk::Point::default()
            );
            assert_eq!(shift(w, [0.; 4], 0.5).map_point((0., 0.)), exit * 0.5);
        }
    }
}
