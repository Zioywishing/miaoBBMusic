//! Native VideoTileContextMenu, UiPopover and UiSelect. The shell installs the
//! transparent dismiss target underneath us and owns dispatch and transitions.
use crate::{
    chrome,
    model::{Action, Button},
    scene::{Scene, fill},
    ui::{Palette, Ui},
};
use lim_ui_core::{BoundsPolicy, DrawOp, NodeId, NodeShape, Reactive, UiEngine, VisualSpec};
use skia_safe::{
    Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, RRect, Rect,
    font_style::{Slant, Width},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextStyle},
};

const LANE: &str = "action.menu";
const EDGE: f32 = 8.;
const GAP: f32 = 6.;
const PAD: f32 = dp(11.2);
const OPTION: f32 = dp(37.6);

const fn dp(px: f32) -> f32 {
    (px * 64.) as i32 as f32 / 64.
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Video,
    Select,
    Cloud,
    Later,
    History,
    Follow,
    Detail,
    Popover,
}

fn is_option(action: &Action) -> bool {
    match action {
        Action::Replace(route) | Action::Go(route) => {
            (route.name == "favorites" && route.params.get("folderId").is_some())
                || (route.name == "ranking" && route.params.get("weeklyNumber").is_some())
        }
        Action::Run("settings.update" | "downloads.setQuota", _) => true,
        Action::Run("ui.params" | "ui.watch", v) => {
            v.get("localSort").is_some() || v.get("watchSection").is_some()
        }
        _ => false,
    }
}

impl Kind {
    fn of(items: &[Button]) -> Self {
        // Folder names are user content and may coincide with an action label.
        if items.iter().any(|b| is_option(&b.action))
            && items
                .iter()
                .all(|b| b.action == Action::None || is_option(&b.action))
        {
            return Self::Select;
        }
        let has = |s: &str| items.iter().any(|b| b.label == s);
        let queue = items
            .iter()
            .any(|b| matches!(b.action, Action::Run("ui.enqueueAll", _)));
        let detail = items.iter().any(|b| {
            matches!(b.action, Action::Run("ui.detailLater", _))
                || matches!(b.label.as_str(), "复制视频链接" | "一键三连")
        });
        let video_action = items.iter().any(|b| {
            matches!(
                b.action,
                Action::Run(
                    "queue.insertNext"
                        | "watchLater.add"
                        | "watchLater.remove"
                        | "blocklist.addUp"
                        | "blocklist.removeUp"
                        | "ui.loginHint",
                    _
                )
            ) || matches!(&b.action, Action::Go(r) if r.name == "space")
        });
        if detail || (queue && !video_action) {
            Self::Detail
        } else if has("刷新收藏夹") || has("导入到本地") {
            Self::Cloud
        } else if has("清除已看完") || has("清空稍后再看") {
            Self::Later
        } else if has("暂停记录云端历史") {
            Self::History
        } else if has("标记为想看") || has("标记为在看") {
            Self::Follow
        } else if video_action || queue {
            Self::Video
        } else {
            Self::Popover
        }
    }

    fn inset(self) -> f32 {
        if self == Self::Detail {
            1. + dp(4.8)
        } else {
            5.
        }
    }

    fn gap(self) -> f32 {
        match self {
            Self::Video | Self::Detail | Self::Follow => 2.,
            Self::History => dp(2.4),
            _ => 0.,
        }
    }

    fn divider_insets(self) -> (f32, f32) {
        match self {
            Self::Video => (8., 4.),
            Self::Detail => (dp(6.4), dp(3.2)),
            Self::History => (dp(5.6), dp(3.2)),
            _ => (dp(5.6), 4.),
        }
    }

    fn min_height(self, touch: bool) -> f32 {
        match self {
            Self::Video | Self::Detail | Self::Select | Self::Follow if touch => 44.,
            Self::Video | Self::Detail => 38.,
            _ => OPTION,
        }
    }

    fn width(self, vw: f32, anchor: Rect, content: f32) -> f32 {
        let natural = content + 2. * self.inset();
        let width = match self {
            // Reserve enough width for the longest async tile action
            // ("取消屏蔽此 UP 主") so right-aligned menus never jump left.
            Self::Video => natural.clamp(212., 256.),
            Self::Select => anchor.width().max(144.),
            Self::Detail => natural.max(216.),
            Self::Cloud => natural.max(168.),
            Self::History => 10. + 248f32.min(vw - 32.),
            Self::Follow => natural.max(154.),
            _ => natural.max(152.),
        };
        width.min(vw - 2. * EDGE)
    }
}

// Keep the host action, including the original nested menu/confirm/input and
// the selected CID and title. Only normalize display aliases for ui.tile.
struct Entry<'a> {
    button: &'a Button,
    label: &'a str,
    icon: &'static str,
    group: u8,
    danger: bool,
}

impl<'a> Entry<'a> {
    fn new(kind: Kind, b: &'a Button) -> Self {
        let mut item = Self {
            button: b,
            label: &b.label,
            icon: "",
            group: 0,
            danger: false,
        };
        if kind == Kind::Select {
            return item;
        }
        if kind == Kind::Video {
            item.label = match (b.label.as_str(), &b.action) {
                ("下一首播放", Action::Run("queue.insertNext", _)) => "下一个播放",
                ("加入队列", Action::Run("ui.enqueueAll", _)) => "加入播放队列",
                ("稍后再看", Action::Run("watchLater.add", _)) => "加入稍后再看",
                ("稍后再看", Action::Run("watchLater.remove", _)) => "移出稍后再看",
                ("查看 UP 主", Action::Go(r)) if r.name == "space" => "前往 UP 主空间",
                _ => &b.label,
            };
        }
        let label = item.label;
        let toggle = label == "移出稍后再看" && (b.active || kind == Kind::Detail);
        item.icon = match label {
            "下一个播放" => "next",
            "加入播放队列" => "list-plus",
            "加入稍后再看" => "history",
            _ if toggle => "check",
            "正在查询稍后再看…" | "稍后再看状态暂不可用" | "登录后查看稍后再看"
                if kind == Kind::Detail =>
            {
                "space"
            }
            "前往 UP 主空间" => "login",
            "屏蔽此 UP 主" | "取消屏蔽此 UP 主" => "ban",
            "移至其他收藏夹" | "移到此处" => "move",
            "复制到收藏夹" | "复制到此" => "copy",
            "收藏" => "favorites",
            "复制链接" | "复制视频链接" => "link",
            _ if label.starts_with("复制当前进度链接") => "history",
            "一键三连" => "sparkles",
            "导入到本地" | "下载" => "downloads",
            "刷新收藏夹" => "refresh",
            "编辑收藏夹" => "edit",
            "清理失效视频" => "eraser",
            "取消订阅" => "unsubscribe",
            "清除已看完" => "checks",
            "取消追番" | "取消追剧" | "取消追看" => "unfollow",
            "删除云端历史" | "删除历史记录" | "移出此收藏夹" | "从收藏夹移除" | "移出稍后再看"
            | "删除收藏夹" | "清空稍后再看" | "清空云端历史" | "移除" => "trash",
            _ if kind == Kind::Follow || kind == Kind::Later => {
                if b.active {
                    "check"
                } else {
                    "space"
                }
            }
            _ if kind == Kind::Detail && matches!(b.action, Action::Play { .. }) => "play",
            _ => "",
        };
        item.danger =
            matches!(item.icon, "trash" | "unsubscribe" | "unfollow") || label == "屏蔽此 UP 主";
        item.group = match kind {
            Kind::Video => match item.icon {
                "next" | "list-plus" | "history" | "check" => 0,
                "login" | "ban" => 1,
                "trash" => 3,
                _ => 2,
            },
            Kind::Cloud => u8::from(!matches!(item.icon, "downloads" | "refresh")),
            Kind::Later => match item.icon {
                "checks" => 0,
                "trash" => 1,
                _ => 2,
            },
            Kind::Detail => {
                u8::from(label.starts_with("复制") || matches!(item.icon, "downloads" | "play"))
            }
            Kind::History | Kind::Follow => u8::from(item.danger),
            _ => 0,
        };
        item
    }

    fn icon_size(&self, kind: Kind) -> (f32, f32) {
        if self.icon.is_empty() {
            return (0., 0.);
        }
        match kind {
            Kind::Video => (16., 10.),
            Kind::Detail => (dp(15.2), dp(8.8)),
            Kind::Cloud | Kind::Later => (dp(14.72), dp(8.8)),
            _ => (15., 8.),
        }
    }

    fn switch(&self) -> bool {
        matches!(self.button.action, Action::Run("history.cloudShadowSet", _))
    }
}

fn entries(kind: Kind, items: &[Button]) -> Vec<Entry<'_>> {
    let mut rows: Vec<_> = items.iter().map(|b| Entry::new(kind, b)).collect();
    if kind == Kind::Video {
        rows.sort_by_key(|item| match item.icon {
            "next" => 0,
            "list-plus" => 1,
            "history" | "check" => 2,
            "login" => 3,
            "ban" => 4,
            "trash" => 6,
            _ => 5,
        });
    }
    rows
}

/// Resolve the actual trigger in the LIM tree. Tile payloads carry content-
/// relative coordinates, while the popover is a sibling of the scroll view.
/// Reading the mapped hit rect also accounts for nested lanes and safe areas.
fn trigger(
    ui: &mut Ui<'_>,
    kind: Kind,
    items: &[Button],
    mouse: (f32, f32),
) -> (Rect, Option<String>) {
    let (mx, my) = mouse;
    let video = items.iter().find_map(|b| match &b.action {
        Action::Run(
            "queue.insertNext"
            | "watchLater.add"
            | "watchLater.remove"
            | "favorite.removeVideo"
            | "history.remove",
            v,
        ) => v.get("videoId"),
        Action::Confirm(_, inner) => match inner.as_ref() {
            Action::Run("favorite.removeVideo" | "history.remove", v) => v.get("videoId"),
            _ => None,
        },
        _ => None,
    });
    let mut title = None;
    let candidates: Vec<_> = ui
        .scene
        .order
        .iter()
        .rev()
        .filter_map(|&id| match ui.scene.actions.get(&id)? {
            Action::Menu(options) if options.as_slice() == items => Some(id),
            Action::Run("ui.tile", v)
                if kind == Kind::Video
                    && (video.is_some() && v.get("videoId") == video || video.is_none()) =>
            {
                Some(id)
            }
            Action::Menu(options) => {
                if let Some(parent) = options
                    .iter()
                    .find(|b| matches!(&b.action, Action::Menu(sub) if sub.as_slice() == items))
                {
                    title = Some(parent.label.clone());
                }
                None
            }
            _ => None,
        })
        .collect();
    if !candidates.is_empty() && ui.engine.spatial_snapshot(ui.scene.viewport).is_ok() {
        let mut first = None;
        for id in candidates {
            let Some(hit) = ui
                .scene
                .bounds(ui.engine, id)
                .filter(|r| r.width() > 0. && r.height() > 0.)
            else {
                continue;
            };
            // Fine-pointer tiles extend the 30px button by 5px on all sides.
            let rect = if kind == Kind::Video && hit.width() == 40. && hit.height() == 40. {
                hit.with_inset((5., 5.))
            } else {
                hit
            };
            if mx >= hit.left && mx <= hit.right && my >= hit.top && my <= hit.bottom {
                return (rect, None);
            }
            first.get_or_insert(rect);
        }
        if let Some(rect) = first
            && (kind != Kind::Video || mouse == (0., 0.))
        {
            return (rect, None);
        }
    }
    // VideoTile.triggerMenu uses a synthetic 196px anchor for context clicks.
    let width = if kind == Kind::Video { 196. } else { 0. };
    (
        Rect::from_xywh(mx.max(EDGE), my.max(EDGE), width, 0.),
        title,
    )
}

fn viewport(ui: &Ui<'_>, kind: Kind) -> Rect {
    let (bar, nav) = chrome::metrics(ui.w, ui.h, ui.route, ui.settings);
    let safe = |key: &str| ui.settings[key].as_f64().unwrap_or_default().max(0.) as f32;
    let top = if bar > 0. {
        let min = if matches!(kind, Kind::Select | Kind::Video) {
            56.
        } else {
            EDGE
        };
        ((bar + safe("safeAreaInsetTop")).round() + EDGE).max(min)
    } else {
        EDGE + safe("safeAreaInsetTop")
    };
    let primary = chrome::primary(ui.route);
    let dock = chrome::Dock::new(ui.w, ui.h, ui.settings, primary);
    let has_mini = ui.settings["immersive"] != true
        && ui.settings["enableMiniPlayer"] != false
        && ui.route.params["playerUi"].is_object()
        && !matches!(ui.route.name, "detail" | "player" | "live");
    let dock_clearance = if has_mini {
        (ui.h - dock.mini[1]).max(0.)
    } else if primary && dock.phone {
        (ui.h - dock.track.top).max(0.)
    } else {
        safe("safeAreaInsetBottom")
    };
    let clearance = nav.max(dock_clearance).min((ui.h - 120.).max(0.));
    let bottom = (ui.h - clearance - EDGE).max(top + 40.).min(ui.h - EDGE);
    let left = (EDGE + safe("safeLeft")).min(ui.w - EDGE);
    let right = (ui.w - EDGE - safe("safeRight")).max(left + 32.);
    Rect::new(left, top.min(bottom - 32.), right, bottom)
}

// UiSelect's fixed box keeps fractional coordinates. UiPopover and
// VideoTileContextMenu instead round left/top after clamping the panel.
fn place(
    kind: Kind,
    view: Rect,
    vh: f32,
    anchor: Rect,
    width: f32,
    natural: f32,
    count: usize,
) -> Rect {
    let left = anchor.right - width;
    let left = match kind {
        Kind::Select => anchor.left,
        Kind::Popover if left < view.left && anchor.left + width <= view.right => anchor.left,
        Kind::Popover if anchor.width() == 0. => anchor.left,
        _ => left,
    }
    .clamp(view.left, (view.right - width).max(view.left));
    let below = view.bottom - anchor.bottom - GAP;
    let above = anchor.top - view.top - GAP;
    if kind == Kind::Select {
        let needed = 320f32.min(count as f32 * 40. + 8.);
        let up = below.max(0.) < needed && above.max(0.) > below.max(0.);
        let max_h = (if up { above } else { below })
            .clamp(32., 320.)
            .min(view.height());
        let height = natural.min(max_h);
        let top = if up {
            (anchor.top - GAP).clamp((view.top + max_h).min(view.bottom), view.bottom) - height
        } else {
            (anchor.bottom + GAP).clamp(view.top, (view.bottom - max_h).max(view.top))
        };
        return Rect::from_xywh(left, top, width, height);
    }
    let detail = kind == Kind::Detail;
    let height = if detail {
        natural.min(384.).min(vh - 24.)
    } else {
        natural
    }
    .min(view.height());
    let up = if detail {
        vh - anchor.bottom < 340. && anchor.top > vh - anchor.bottom
    } else {
        below < height && above > below
    };
    let gap = if detail { dp(5.6) } else { GAP };
    let top = if up {
        anchor.top - gap - height
    } else {
        anchor.bottom + gap
    };
    let top = top.clamp(view.top, (view.bottom - height).max(view.top));
    if detail {
        Rect::from_xywh(left, top, width, height)
    } else {
        Rect::from_xywh(left.round(), top.round(), width, height)
    }
}

fn frame(ui: &mut Ui<'_>, r: Rect) {
    let (x, y, w, h) = (r.left, r.top, r.width(), r.height());
    // --shadow-md, including the separate contact shadow in each theme.
    crate::controls::theme_shadow(ui, [x, y, w, h], 12., false);
    ui.rect(x, y, w, h, 12., ui.p.surface_elevated);
    ui.border(x, y, w, h, 12., ui.p.strong);
    ui.hit(x, y, w, h, Action::None);
}

// Menu-only Lucide paths not present in icons.rs. Standard glyphs delegate
// directly to ui.icon(). Keep the 24-unit viewBox, rounded joins and 1.5 stroke.
fn icon(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, side: f32, color: Color) {
    let data = match name {
        "" | "space" => return,
        "next" => "M3 5h6 M3 12h13 M3 19h13 M16 8l-3-3 3-3 M21 19V7a2 2 0 0 0-2-2h-6",
        "move" => {
            "M2 9V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-1 M2 13h10 M9 16l3-3-3-3"
        }
        "checks" => "M18 6 7 17l-5-5 M22 10l-7.5 7.5L13 16",
        "eraser" => {
            "M21 21H8a2 2 0 0 1-1.42-.587l-3.994-3.999a2 2 0 0 1 0-2.828l10-10a2 2 0 0 1 2.829 0l5.999 6a2 2 0 0 1 0 2.828L12.834 21 M5.082 11.09l8.828 8.828"
        }
        "unfollow" | "unsubscribe" => {
            "M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z"
        }
        _ => return ui.icon(name, x, y, side, color),
    };
    ui.paint(x, y, side, side, |canvas| {
        let mut stroke = Paint::default();
        stroke
            .set_color(color)
            .set_style(PaintStyle::Stroke)
            .set_anti_alias(true)
            .set_stroke_width(1.5)
            .set_stroke_join(PaintJoin::Round)
            .set_stroke_cap(PaintCap::Round);
        canvas.save();
        canvas.scale((side / 24., side / 24.));
        if let Some(path) = Path::from_svg(data) {
            canvas.draw_path(&path, &stroke);
        }
        if name == "unsubscribe" {
            canvas.draw_line((9., 10.), (15., 10.), &stroke);
        } else if name == "unfollow" {
            canvas.draw_line((9.5, 7.5), (14.5, 12.5), &stroke);
            canvas.draw_line((14.5, 7.5), (9.5, 12.5), &stroke);
        }
        canvas.restore();
    });
}

fn paragraph(
    ui: &Ui<'_>,
    label: &str,
    size: f32,
    weight: i32,
    color: Color,
    leading: f32,
    wrap: bool,
) -> Paragraph {
    let mut run = TextStyle::new();
    run.set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_size(size)
        .set_color(color)
        .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
        .set_height(leading)
        .set_height_override(true)
        .set_half_leading(true);
    let mut style = ParagraphStyle::new();
    style.set_text_style(&run).set_apply_rounding_hack(false);
    if !wrap {
        style.set_max_lines(1).set_ellipsis("…");
    }
    let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
    builder.add_text(label);
    builder.build()
}

fn text(ui: &mut Ui<'_>, label: &Paragraph, rect: Rect) {
    ui.paint(rect.left, rect.top, rect.width(), rect.height(), |canvas| {
        label.paint(canvas, (0., (rect.height() - label.height()) * 0.5));
    });
}

struct Line<'a> {
    entry: Entry<'a>,
    label: Paragraph,
    glyph: Color,
    left: f32,
    top: f32,
    height: f32,
    divider: Option<f32>,
}

impl<'a> Line<'a> {
    fn new(ui: &Ui<'_>, kind: Kind, entry: Entry<'a>) -> Self {
        let p = ui.p;
        let selected = entry.button.active;
        let alpha = if entry.button.action != Action::None {
            255
        } else {
            match kind {
                Kind::Select => 115,
                Kind::Follow => {
                    if selected {
                        255
                    } else {
                        140
                    }
                }
                _ => 107,
            }
        };
        let ink = if entry.danger {
            p.danger
        } else if kind == Kind::Detail && selected {
            if p.dark {
                p.accent
            } else {
                Color::from_rgb(189, 51, 93)
            }
        } else if matches!(kind, Kind::Follow | Kind::Detail) && !selected {
            p.secondary
        } else {
            p.ink
        };
        let glyph = match kind {
            Kind::Video if !selected && !entry.danger => p.muted,
            Kind::Detail if selected => p.accent,
            Kind::Detail => p.muted,
            _ => ink,
        }
        .with_a(alpha);
        let weight = match kind {
            _ if entry.switch() => 500,
            _ if selected => 600,
            Kind::Video => 450,
            Kind::Detail => 400,
            Kind::Select => 550,
            _ => 500,
        };
        let (size, leading) = match kind {
            Kind::Popover if entry.icon.is_empty() => (14., 1.25),
            Kind::Cloud | Kind::Later => (13., 1.25),
            _ if entry.switch() => (13., 1.3),
            _ => (13., 1.5),
        };
        let label = paragraph(
            ui,
            entry.label,
            size,
            weight,
            ink.with_a(alpha),
            leading,
            kind == Kind::Select,
        );
        let (side, gap) = entry.icon_size(kind);
        let left = side + gap + if kind == Kind::Detail { 12. } else { PAD };
        Self {
            entry,
            label,
            glyph,
            left,
            top: 0.,
            height: 0.,
            divider: None,
        }
    }

    fn intrinsic(&mut self, kind: Kind) -> f32 {
        self.label.layout(1e6);
        let right = if kind == Kind::Detail { 12. } else { PAD };
        self.left + right + (self.label.longest_line() * 64.).ceil() / 64.
    }

    fn draw(&self, ui: &mut Ui<'_>, kind: Kind, w: f32) {
        let (y, h) = (self.top, self.height);
        if let Some(dy) = self.divider {
            let (mx, _) = kind.divider_insets();
            ui.rect(mx, dy, w - mx * 2., 1., 0., ui.p.line);
        }
        let button = self.entry.button;
        if self.entry.switch() {
            self.draw_switch(ui, w);
            return;
        }
        if button.active && matches!(kind, Kind::Select | Kind::Popover | Kind::Later) {
            ui.rect(0., y, w, h, 8., ui.p.soft);
        }
        // This retained hit node doubles as the hover/focus background, so
        // scrolling clips the highlight together with its text and icon.
        ui.hit(0., y, w, h, button.action.clone());
        let (size, gap) = self.entry.icon_size(kind);
        icon(
            ui,
            self.entry.icon,
            self.left - gap - size,
            y + (h - size) / 2.,
            size,
            self.glyph,
        );
        text(
            ui,
            &self.label,
            Rect::from_xywh(self.left, y, w - self.left, h),
        );
    }

    fn draw_switch(&self, ui: &mut Ui<'_>, w: f32) {
        let p = ui.p;
        let y = self.top + self.height * 0.5;
        let bx = w - dp(10.4) - 40.;
        let active = self.entry.button.active;
        let available = bx - dp(10.4) - 12.;
        let mut hint = paragraph(
            ui,
            "开启后不再同步新播放",
            11.,
            400,
            p.tertiary,
            1.35,
            false,
        );
        hint.layout(available.max(1.));
        let top = y - (dp(16.9) + 2. + dp(14.85)) * 0.5;
        text(
            ui,
            &self.label,
            Rect::from_xywh(dp(10.4), top, available, dp(16.9)),
        );
        text(
            ui,
            &hint,
            Rect::from_xywh(dp(10.4), top + dp(16.9) + 2., available, dp(14.85)),
        );
        crate::components::switch_keyed(ui, "menu.history.cloudShadow", bx, y, active, 1., true);
        ui.hit(bx, y - 22., 40., 44., self.entry.button.action.clone());
    }
}

fn layout(lines: &mut [Line<'_>], kind: Kind, width: f32, touch: bool, header: f32) -> f32 {
    let mut y = header;
    let mut previous = None;
    let (_, my) = kind.divider_insets();
    for row in lines {
        if let Some(group) = previous {
            y += kind.gap();
            if group != row.entry.group {
                row.divider = Some(y + my);
                y += 1. + my * 2. + kind.gap();
            }
        }
        previous = Some(row.entry.group);
        let right = if kind == Kind::Detail { 12. } else { PAD };
        let available = if row.entry.switch() {
            width - 2. * dp(10.4) - 52.
        } else {
            width - row.left - right
        };
        row.label.layout(available.max(1.));
        row.top = y;
        row.height = if row.entry.switch() {
            44. + dp(8.8) * 2.
        } else if kind == Kind::Select {
            kind.min_height(touch)
                .max(row.label.line_number() as f32 * 19.5 + dp(7.2) * 2.)
        } else {
            kind.min_height(touch)
        };
        y += row.height;
    }
    y
}

pub fn render(ui: &mut Ui<'_>, items: &[Button], mouse: (f32, f32)) {
    if items.is_empty() || ui.w < 32. || ui.h < 48. {
        return;
    }
    let kind = Kind::of(items);
    let coarse = ui.settings["coarsePointer"]
        .as_bool()
        .unwrap_or(cfg!(target_os = "android"));
    let touch = ui.w <= 600. || coarse;
    let (anchor, nested_title) = trigger(ui, kind, items, mouse);
    if kind == Kind::Video && !coarse && anchor.height() > 0. {
        // aria-expanded keeps the fine-pointer trigger visible while open.
        ui.icon(
            "more",
            anchor.center_x() - 8.,
            anchor.center_y() - 8.,
            16.,
            ui.p.muted.with_a(217),
        );
    }
    // A nested edit menu inherits its parent command's label. Do not turn
    // disabled list options (e.g. a custom download quota) into headings.
    let (title, buttons) = match items {
        [heading, rest @ ..]
            if matches!(kind, Kind::Popover | Kind::Video | Kind::Detail)
                && heading.action == Action::None
                && !heading.active
                && !rest.is_empty() =>
        {
            (Some(heading.label.as_str()), rest)
        }
        _ => (nested_title.as_deref(), items),
    };
    let mut title = title
        .filter(|s| !s.is_empty())
        .map(|s| paragraph(ui, s, 13., 600, ui.p.ink, 1.5, false));
    let header = if title.is_some() { OPTION + 1. } else { 0. };
    let mut rows: Vec<_> = entries(kind, buttons)
        .into_iter()
        .map(|b| Line::new(ui, kind, b))
        .collect();
    let mut content = 0f32;
    if !matches!(kind, Kind::Select | Kind::History) {
        for row in &mut rows {
            content = content.max(row.intrinsic(kind));
        }
    }
    if let Some(label) = &mut title {
        label.layout(1e6);
        content = content.max(label.longest_line() + 2. * PAD);
    }
    let width = kind.width(ui.w, anchor, content);
    let inset = kind.inset();
    let inner_w = width - 2. * inset;
    let total = layout(&mut rows, kind, inner_w, touch, header);
    let panel = place(
        kind,
        viewport(ui, kind),
        ui.h,
        anchor,
        width,
        total + 2. * inset,
        rows.len(),
    );
    // Record the resolved panel anchor corner so Popup scales from the real
    // menu corner even when opened via keyboard.
    let anchor_x =
        if (anchor.center_x() - panel.left).abs() <= (anchor.center_x() - panel.right).abs() {
            panel.left
        } else {
            panel.right
        };
    let anchor_y = if panel.top >= anchor.center_y() {
        panel.top
    } else if panel.bottom <= anchor.center_y() {
        panel.bottom
    } else {
        anchor.center_y().clamp(panel.top, panel.bottom)
    };
    ui.scene.menu_anchor = Some((anchor_x, anchor_y));
    let inner_h = panel.height() - 2. * inset;
    frame(ui, panel);
    if kind == Kind::Select {
        let selected = rows
            .iter()
            .filter(|r| r.entry.button.action != Action::None)
            .min_by_key(|r| !r.entry.button.active);
        if let Some(row) = selected {
            let offset = (row.top + row.height - inner_h).max(0.).min(row.top);
            ui.offsets.entry(LANE).or_insert([0., offset]);
        }
    }
    ui.scroll(
        LANE,
        panel.left + inset,
        panel.top + inset,
        inner_w,
        inner_h,
        |ui| {
            if let Some(label) = &mut title {
                label.layout((inner_w - 2. * PAD).max(1.));
                text(
                    ui,
                    label,
                    Rect::from_xywh(PAD, 0., inner_w - 2. * PAD, OPTION),
                );
                ui.rect(8., OPTION, inner_w - 16., 1., 0., ui.p.line);
            }
            for row in &rows {
                row.draw(ui, kind, inner_w);
            }
            total
        },
    );
}

/// Called before Scene::render on hover/keyboard changes. Only update the
/// state of the affected hit nodes. The page and scroll lane stay mounted.
pub fn highlight(
    engine: &mut UiEngine,
    scene: &mut Scene,
    items: &[Button],
    p: Palette,
    hover: Option<NodeId>,
    focus: Option<NodeId>,
) {
    let Some(start) = scene
        .order
        .iter()
        .rposition(|id| matches!(scene.actions.get(id), Some(Action::Run("ui.dismiss", _))))
    else {
        return;
    };
    let nodes = &scene.order[start + 1..];
    let kind = Kind::of(items);
    let rows = entries(kind, items);
    let enabled = || rows.iter().filter(|r| r.button.action != Action::None);
    let initial = if kind == Kind::Select
        && !hover.is_some_and(|id| nodes.contains(&id))
        && !focus.is_some_and(|id| nodes.contains(&id))
    {
        enabled().position(|r| r.button.active).or(Some(0))
    } else {
        None
    };
    for (i, (&id, row)) in nodes.iter().zip(enabled()).enumerate() {
        let focused = focus == Some(id);
        let lit = focused || hover == Some(id) || initial == Some(i);
        if engine
            .visual(id)
            .is_ok_and(|v| (!v.content.is_empty(), !v.overlay.is_empty()) == (lit, focused))
        {
            continue;
        }
        if scene.actions.get(&id) != Some(&row.button.action) || row.switch() {
            continue;
        }
        let Ok(layout) = engine.layout(id) else {
            continue;
        };
        let size = layout.size;
        if size.width <= 0. || size.height <= 0. {
            continue;
        }
        let rect = Rect::from_wh(size.width, size.height);
        let rounded = |inset: f32, paint| DrawOp::Shape {
            geometry: Some(Reactive::Static(NodeShape::RRect(RRect::new_rect_xy(
                rect.with_inset((inset, inset)),
                8. - inset,
                8. - inset,
            )))),
            paint: Reactive::Static(paint),
            bounds: BoundsPolicy::Auto,
        };
        let mut visual = VisualSpec::default();
        if lit {
            let color = if row.danger {
                p.danger.with_a(if p.dark { 33 } else { 23 })
            } else {
                p.hover
            };
            visual.content.push(rounded(0., fill(color)));
        }
        if focused {
            let mut stroke = fill(if p.dark {
                Color::from_rgb(184, 184, 184)
            } else {
                Color::from_rgb(71, 80, 97)
            });
            stroke.set_stroke(true).set_stroke_width(1.5);
            visual.overlay.push(rounded(0.75, stroke));
        }
        if let Err(error) = engine.set_visual(id, visual) {
            scene.error = Some(error.into());
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Route;
    use serde_json::json;

    #[test]
    fn tile_geometry_matches_the_three_pointer_layouts() {
        let kind = Kind::Video;
        for (w, h, anchor, touch, expected) in [
            (
                1280.,
                800.,
                Rect::from_xywh(245.390625, 272., 30., 30.),
                false,
                (63., 308., 219.),
            ),
            (
                1138.,
                711.,
                Rect::from_xywh(252.5, 282.0625, 44., 44.),
                true,
                (85., 332., 249.),
            ),
            (
                390.,
                844.,
                Rect::from_xywh(340., 114.578125, 44., 44.),
                true,
                (170., 165., 249.),
            ),
        ] {
            let width = kind.width(w, anchor, 138.);
            let height = 2. * kind.inset()
                + 5. * kind.min_height(touch)
                + 5. * kind.gap()
                + 1.
                + 2. * kind.divider_insets().1;
            let panel = place(
                kind,
                Rect::new(8., 65., w - 8., h - 8.),
                h,
                anchor,
                width,
                height,
                5,
            );
            assert_eq!(panel.width(), 212.);
            assert_eq!((panel.left, panel.top, panel.height()), expected);
        }
    }

    #[test]
    fn nested_actions_and_titles_survive_tile_display_order() {
        let original = json!({"videoId":"BV1","partId":"2","title":"测试现场"});
        let items = [
            Button::new(
                "稍后再看",
                Action::Run("watchLater.add", json!({"aid":123})),
            ),
            Button::new(
                "加入队列",
                Action::Run("ui.enqueueAll", json!({"items":[original]})),
            ),
            Button::new("下一首播放", Action::Run("queue.insertNext", original)),
            Button::new("查看 UP 主", Action::Go(Route::root("space"))),
            Button::new(
                "屏蔽此 UP 主",
                Action::Confirm("屏蔽？".into(), Box::new(Action::Refresh)),
            ),
            Button::new(
                "移至其他收藏夹",
                Action::Menu(vec![Button::new("本地收藏", Action::Back)]),
            ),
        ];
        let rows = entries(Kind::of(&items), &items);
        assert_eq!(rows[0].label, "下一个播放");
        assert_eq!(rows[0].button, &items[2]);
        assert_eq!(rows[1].label, "加入播放队列");
        assert_eq!(rows[2].label, "加入稍后再看");
        assert_eq!(rows[3].label, "前往 UP 主空间");
        assert!(rows[4].danger);
        assert_eq!(rows[5].button, &items[5]);
        assert_eq!(rows[5].icon, "move");

        // Video and Detail menus retain their exact Kind even when local queue actions are absent.
        let video_no_queue = [
            Button::new(
                "加入稍后再看",
                Action::Run("watchLater.add", json!({"videoId":"BV1"})),
            ),
            Button::new("前往 UP 主空间", Action::Go(Route::root("space"))),
        ];
        assert_eq!(Kind::of(&video_no_queue), Kind::Video);
        let detail_no_queue = [
            Button::new("加入稍后再看", Action::Run("ui.detailLater", json!({}))),
            Button::new("复制视频链接", Action::Run("ui.copy", json!({"text":"https://bilibili.com"}))),
        ];
        assert_eq!(Kind::of(&detail_no_queue), Kind::Detail);
    }

    #[test]
    fn active_toggle_and_destructive_list_removal_have_different_roles() {
        let later = Button::new(
            "移出稍后再看",
            Action::Run("watchLater.remove", json!({"aid":123})),
        );
        let remove = Entry::new(Kind::Video, &later);
        assert_eq!(
            (remove.icon, remove.danger, remove.group),
            ("trash", true, 3)
        );
        let active = later.active(true);
        let toggle = Entry::new(Kind::Video, &active);
        assert_eq!(
            (toggle.icon, toggle.danger, toggle.group),
            ("check", false, 0)
        );
    }

    #[test]
    fn selects_preserve_subpixels_and_scroll_upward_for_long_lists() {
        let kind = Kind::Select;
        let view = Rect::new(8., 65., 1272., 792.);
        let trigger = Rect::from_xywh(167.390625, 151.171875, 166., 36.);
        let panel = place(
            kind,
            view,
            800.,
            trigger,
            kind.width(1280., trigger, 190.),
            10. + 3. * OPTION,
            3,
        );
        assert_eq!(
            (panel.left, panel.top, panel.width(), panel.height()),
            (167.390625, 193.171875, 166., 122.78125)
        );
        let low = Rect::from_xywh(1200., 730., 52., 36.);
        let panel = place(
            kind,
            view,
            800.,
            low,
            kind.width(1280., low, 210.),
            1200.,
            30,
        );
        assert_eq!(
            (panel.right, panel.bottom, panel.width(), panel.height()),
            (1272., 724., 144., 320.)
        );
        let quota = [
            Button::new("上限 3 GB", Action::None).active(true),
            Button::new(
                "上限 4 GB",
                Action::Run("downloads.setQuota", json!({"quotaBytes":4294967296u64})),
            ),
        ];
        assert_eq!(Kind::of(&quota), Kind::Select);
    }

    #[test]
    fn detail_loading_later_row_reserves_icon_column_width() {
        let loading = Button::new("正在查询稍后再看…", Action::None);
        let ready = Button::new(
            "加入稍后再看",
            Action::Run("watchLater.add", json!({"videoId":"BV1"})),
        );
        let loading_entry = Entry::new(Kind::Detail, &loading);
        let ready_entry = Entry::new(Kind::Detail, &ready);
        assert_eq!(
            loading_entry.icon_size(Kind::Detail),
            ready_entry.icon_size(Kind::Detail)
        );
        assert_eq!(loading_entry.group, ready_entry.group);
    }
}
