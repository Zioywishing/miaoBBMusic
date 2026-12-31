//! Temporary legacy Live page (`live` route) rendering isolated from the
//! deleted M5 `social_ui.rs` so Wave 5 (M6 playback & live migration) can
//! replace and delete this module cleanly without disturbing M5.

use crate::bindings::view::{Destination, Link};
use crate::model::{Action, Button, Page, Route};
use crate::ui::Ui;
use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use skia_safe::{
    Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{
        Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderAlignment, PlaceholderStyle,
        TextStyle,
    },
};
use std::{cell::RefCell, rc::Rc};

const RATIO: f32 = 9. / 16.;
const MOBILE: f32 = 600.;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}
fn n(v: &Value) -> u64 {
    v.as_u64().or_else(|| s(v).parse().ok()).unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn first<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|k| s(&v[*k]))
        .find(|t| !t.is_empty())
        .unwrap_or_default()
}
fn touch(ui: &Ui<'_>) -> bool {
    ui.w <= MOBILE
        || ui.settings["coarsePointer"]
            .as_bool()
            .unwrap_or(cfg!(target_os = "android"))
}
fn signed_in(ui: &Ui<'_>) -> bool {
    ui.auth["status"] == "authenticated"
        || (ui.auth["status"].is_null() && n(&ui.auth["user"]["id"]) != 0)
}
fn go(name: &'static str, params: Value) -> Action {
    Action::Go(Route::new(name, params))
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Context {
    signed_in: bool,
    auth_known: bool,
    pending: bool,
    owner: bool,
    collection: bool,
    tab: String,
    order: String,
    mode: String,
}

#[derive(Deserialize)]
struct Tab {
    label: String,
    active: bool,
    params: Value,
}
impl Tab {
    fn entry<'a>(&'a self, route: &Route) -> crate::tabs::Entry<'a> {
        crate::tabs::Entry::new(&self.label, self.active, filter(route, self.params.clone()))
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Interaction {
    Follow,
    Unfollow,
    Login,
    Disabled,
}

#[derive(Deserialize)]
struct Control {
    active: bool,
    label: String,
    icon: String,
    intent: Interaction,
    confirm: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Subject {
    Mid,
    Uid,
    AuthorMid,
}
#[derive(Deserialize)]
struct Buttons {
    target: Subject,
    #[serde(rename = "self")]
    own: Option<Control>,
    unknown: Option<Control>,
    inactive: Control,
    active: Control,
    mutual: Control,
}

struct Bound<'a> {
    style: &'a Control,
    action: Action,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Controls {
    login: Link,
    live_hint: String,
    user: Destination,
    room: Buttons,
    followed: bool,
    live_tabs: [Tab; 2],
}

thread_local! {
    static PLANS: RefCell<Vec<(Context, Rc<Controls>)>> = const { RefCell::new(Vec::new()) };
}

fn plan(ui: &Ui<'_>) -> anyhow::Result<Rc<Controls>> {
    let token = |key: &str| {
        let t = s(&ui.route.params[key]);
        if t.len() <= 24 && t.bytes().all(|b| b.is_ascii_alphabetic()) {
            t.to_owned()
        } else {
            String::new()
        }
    };
    let ctx = Context {
        signed_in: signed_in(ui),
        auth_known: ui.auth["status"].is_string(),
        pending: ui.pending,
        owner: false,
        collection: false,
        tab: token("tab"),
        order: token("order"),
        mode: token("feedType"),
    };
    if let Some(hit) = PLANS.with_borrow(|plans| {
        plans
            .iter()
            .rev()
            .find(|(k, _)| k == &ctx)
            .map(|(_, v)| v.clone())
    }) {
        return Ok(hit);
    }
    let result = Rc::new(
        ui.scene
            .script
            .program()
            .social_controls::<Controls>(&ctx)?,
    );
    PLANS.with_borrow_mut(|plans| {
        if plans.len() >= 16 {
            plans.remove(0);
        }
        plans.push((ctx, result.clone()));
    });
    Ok(result)
}

fn controls(ui: &mut Ui<'_>) -> Option<Rc<Controls>> {
    match plan(ui) {
        Ok(v) => Some(v),
        Err(error) => {
            ui.scene.error = Some(error);
            None
        }
    }
}

impl Controls {
    fn login(&self) -> Action {
        Action::Go(Route::root(self.login.dest.0))
    }
    fn user(&self, mid: &Value) -> Action {
        match n(mid) {
            0 => Action::None,
            mid => go(self.user.0, json!({ "mid": mid })),
        }
    }
    fn bind<'a>(&self, ui: &Ui<'_>, buttons: &'a Buttons, v: &Value) -> Option<Bound<'a>> {
        let mid = match buttons.target {
            Subject::Mid => &v["mid"],
            Subject::Uid => &v["uid"],
            Subject::AuthorMid => &v["authorMid"],
        };
        let id = n(mid);
        if id == 0 {
            return None;
        }
        let own = id == n(&ui.auth["user"]["id"]);
        let style = if own {
            buttons.own.as_ref()?
        } else {
            match (v["following"].as_bool(), v["isFollowing"].as_bool()) {
                (Some(true), _) | (_, Some(true)) if v["mutual"] == true => &buttons.mutual,
                (Some(true), _) | (_, Some(true)) => &buttons.active,
                (None, None) => buttons.unknown.as_ref()?,
                _ => &buttons.inactive,
            }
        };
        let action = match style.intent {
            Interaction::Disabled => Action::None,
            Interaction::Login => self.login(),
            Interaction::Follow | Interaction::Unfollow => {
                if own || !signed_in(ui) || ui.pending {
                    return None;
                }
                let run = Action::Run(
                    "video.interact",
                    json!({ "targetMid": mid, "action": style.intent }),
                );
                match &style.confirm {
                    Some(prompt) => Action::Confirm(prompt.clone(), Box::new(run)),
                    None => run,
                }
            }
        };
        Some(Bound { style, action })
    }
}

fn user_link(ui: &Ui<'_>, mid: &Value) -> Action {
    match plan(ui) {
        Ok(p) => p.user(mid),
        Err(e) => {
            eprintln!("{e}");
            Action::None
        }
    }
}
fn local(params: Value) -> Action {
    Action::Run("ui.control", params)
}
fn input(label: &str, initial: &str, submit: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: initial.into(),
        submit: Box::new(submit),
    }
}
fn patch(base: &Value, changes: Value) -> Value {
    let mut result = base.as_object().cloned().unwrap_or_default();
    if let Value::Object(map) = changes {
        for (key, value) in map {
            if value.is_null() {
                result.remove(&key);
            } else {
                result.insert(key, value);
            }
        }
    }
    Value::Object(result)
}
fn filter(route: &Route, changes: Value) -> Action {
    let base = patch(
        &route.params,
        json!({ "offset": null, "next": null, "cursor": null, "page": null }),
    );
    Action::Replace(Route::new(route.name, patch(&base, changes)))
}
fn count(value: &Value, compact: bool) -> String {
    let number = n(value);
    let (div, unit) = match number {
        100_000_000.. => (100_000_000., "亿"),
        10_000.. => (10_000., "万"),
        _ => return number.to_string(),
    };
    let scaled = number as f64 / div;
    let base = (scaled * 10.).floor();
    let t = base as u64 + u64::from(scaled.mul_add(10., -base) >= 0.5);
    if compact && t % 10 == 0 {
        format!("{}{unit}", t / 10)
    } else {
        format!("{}.{:01}{unit}", t / 10, t % 10)
    }
}
fn seconds(v: &Value) -> i64 {
    let ts = n(v);
    (if ts > 1_000_000_000_000 {
        ts / 1000
    } else {
        ts
    }) as i64
}
fn accent_ink(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        ui.p.accent
    } else {
        Color::from_rgb(189, 51, 93)
    }
}
fn live_color(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(251, 90, 122)
    } else {
        Color::from_rgb(220, 53, 69)
    }
}
fn with_image_background(ui: &mut Ui<'_>, color: Color, render: impl FnOnce(&mut Ui<'_>)) {
    let saved = std::mem::replace(&mut ui.p.soft, color);
    render(ui);
    ui.p.soft = saved;
}

#[derive(Clone, Copy)]
pub(crate) struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}
impl Area {
    fn at(self, dx: f32, dy: f32, w: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: w.max(0.),
        }
    }
    fn down(self, dy: f32) -> Self {
        self.at(0., dy, self.w)
    }
    fn inset(self, px: f32, py: f32) -> Self {
        self.at(px, py, self.w - 2. * px)
    }
    fn limit(self, width: f32) -> Self {
        self.inset(((self.w - width) * 0.5).max(0.), 0.)
    }
    fn hit(self, ui: &mut Ui<'_>, height: f32, action: Action) {
        if ui.pending && matches!(&action, Action::Run(method, _) if !method.starts_with("ui.")) {
            return;
        }
        if self.w > 0. && height > 0. && !matches!(action, Action::None) {
            ui.hit(self.x, self.y, self.w, height, action);
        }
    }
    fn fill(self, ui: &mut Ui<'_>, height: f32, radius: f32, color: Color) {
        if self.w > 0. && height > 0. {
            ui.rect(self.x, self.y, self.w, height, radius, color);
        }
    }
    fn edge(self, ui: &mut Ui<'_>, height: f32, radius: f32, color: Color) {
        if self.w > 0. && height > 0. {
            ui.border(self.x, self.y, self.w, height, radius, color);
        }
    }
    fn center(self, ui: &mut Ui<'_>, text: &str, height: f32, size: f32, bold: bool, color: Color) {
        if self.w > 0. && !text.is_empty() {
            ui.center(text, self.x, self.y, self.w, height, size, bold, color);
        }
    }
    fn line(
        self,
        ui: &mut Ui<'_>,
        text: &str,
        height: f32,
        size: f32,
        bold: bool,
        color: Color,
    ) -> f32 {
        let width = self.w.min(inline_width(ui, text, size, bold));
        self.at(0., 0., width)
            .center(ui, text, height, size, bold, color);
        width
    }
    fn panel(self, ui: &mut Ui<'_>, height: f32, r: f32) {
        self.shadow(ui, height, r);
        self.fill(ui, height, r, ui.p.surface);
        self.edge(ui, height, r, ui.p.line);
    }
    fn shadow(self, ui: &mut Ui<'_>, height: f32, r: f32) {
        crate::components::panel_shadow(ui, self.x, self.y, self.w, height, r, false);
    }
    fn photo(self, ui: &mut Ui<'_>, url: &str, h: f32, r: f32) {
        self.fill(ui, h, r, ui.p.soft);
        if !url.is_empty() {
            ui.image(url, self.x, self.y, self.w, h, r);
        }
        self.edge(ui, h, r, ui.p.line.with_a(20));
    }
    fn avatar(self, ui: &mut Ui<'_>, url: &str, name: &str, font: f32) {
        crate::components::avatar(
            ui,
            self.x,
            self.y,
            self.w,
            url,
            crate::components::Avatar::Creator(name, font),
        );
    }
    fn action(self, ui: &mut Ui<'_>, label: &str, h: f32, primary: bool, action: Action) {
        let p = ui.p;
        crate::components::pill(
            ui,
            Rect::from_xywh(self.x, self.y, self.w, h),
            if primary { p.cta } else { p.soft },
            (!primary).then_some(p.line),
        );
        self.center(
            ui,
            label,
            h,
            14.,
            primary,
            if primary { p.on_cta } else { p.ink },
        );
        self.hit(ui, h, action);
    }
}

fn glyph(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, size: f32, color: Color) {
    let delegate = match name {
        "user-plus" | "user-check" | "heart" | "smile" | "send" | "down" | "up" => Some(name),
        _ => None,
    };
    if let Some(icon) = delegate {
        ui.icon(icon, x, y, size, color);
        return;
    }
    let path = match name {
        "arrow-down" => "M12 5v14 M19 12l-7 7-7-7",
        "send-diagonal" => {
            "M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.178a2 2 0 0 1 1.114 1.114z M21.854 2.147l-10.94 10.939"
        }
        _ => {
            ui.icon(name, x, y, size, color);
            return;
        }
    };
    ui.paint(x, y, size, size, |canvas| {
        if let Some(path) = Path::from_svg(path) {
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_color(color)
                .set_style(PaintStyle::Stroke)
                .set_stroke_width(1.5)
                .set_stroke_cap(PaintCap::Round)
                .set_stroke_join(PaintJoin::Round);
            canvas.save();
            canvas.scale((size / 24., size / 24.));
            canvas.draw_path(&path, &paint);
            canvas.restore();
        }
    });
}

fn font(size: f32, leading: f32, weight: i32, color: Color) -> TextStyle {
    let mut style = TextStyle::new();
    style
        .set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
        .set_font_size(size)
        .set_height(leading)
        .set_half_leading(true)
        .set_height_override(true)
        .set_color(color);
    style
}
fn paragraph_style(style: &TextStyle, limit: Option<usize>) -> ParagraphStyle {
    let mut p = ParagraphStyle::new();
    p.set_text_style(style)
        .set_max_lines(limit)
        .set_apply_rounding_hack(false);
    if limit.is_some() {
        p.set_ellipsis("…");
    }
    p
}
fn inline_width(ui: &Ui<'_>, text: &str, size: f32, bold: bool) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let style = paragraph_style(
        &font(size, 1.45, if bold { 600 } else { 400 }, ui.p.ink),
        Some(1),
    );
    let mut para = ParagraphBuilder::new(&style, ui.fonts.clone())
        .add_text(text)
        .build();
    para.layout(1e6);
    (para.longest_line() * 64.).ceil() / 64.
}
fn css_line(size: f32, leading: f32) -> f32 {
    (size * leading * 64.).round() / 64.
}
struct CopyBlock {
    para: Paragraph,
    height: f32,
}
impl CopyBlock {
    #[allow(clippy::too_many_arguments)]
    fn new(
        ui: &Ui<'_>,
        text: &str,
        w: f32,
        size: f32,
        leading: f32,
        weight: i32,
        color: Color,
        limit: Option<usize>,
    ) -> Self {
        let style = paragraph_style(&font(size, leading, weight, color), limit);
        let mut para = ParagraphBuilder::new(&style, ui.fonts.clone())
            .add_text(text)
            .build();
        para.layout(w.max(1.));
        let height = if text.is_empty() {
            0.
        } else {
            para.line_number() as f32 * css_line(size, leading)
        };
        Self { para, height }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        if self.height > 0. && a.w > 0. {
            ui.paint(a.x, a.y, a.w, self.height, |c| {
                self.para
                    .paint(c, (0., (self.height - self.para.height()) * 0.5))
            });
        }
    }
}

fn initial_error(ui: &mut Ui<'_>, page: &Page, a: Area) -> Option<f32> {
    let message = page.failure.as_deref()?;
    if ui.loading || page.extra.is_object() {
        return None;
    }
    let b = a.limit(448.).down(12.);
    b.panel(ui, 148., 16.);
    b.down(12.).center(ui, "加载失败", 32., 16., true, ui.p.ink);
    ui.text(
        message,
        b.x + 18.,
        b.y + 44.,
        (b.w - 36.).max(1.),
        13.,
        false,
        ui.p.muted,
        2,
    );
    b.limit(88.)
        .down(94.)
        .action(ui, "重试", 38., true, Action::Refresh);
    Some(172.)
}
pub(crate) fn error_blocks(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    ui.issues(page, a.x, a.y, a.w)
}
pub(crate) fn login_prompt(ui: &mut Ui<'_>, a: Area) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    let bh = if touch(ui) { 44. } else { 36. };
    let height = 32. + 16. + 21. + 16. + bh + 66.;
    let total = (ui.h * 0.46).max(height + 48.);
    let b = a.limit(384.).down((total - height) * 0.5);
    b.panel(ui, height, 16.);
    ui.icon("live", b.x + b.w * 0.5 - 16., b.y + 33., 32., ui.p.muted);
    b.down(81.)
        .center(ui, &plan.live_hint, 21., 14., false, ui.p.secondary);
    b.down(118.)
        .limit(76.)
        .action(ui, &plan.login.label, bh, true, plan.login());
    total
}

fn pill_strip_buttons(
    ui: &mut Ui<'_>,
    a: Area,
    key: &'static str,
    h: f32,
    font_size: f32,
    items: &[Button],
) -> f32 {
    let entries: Vec<_> = items
        .iter()
        .map(|b| crate::tabs::Entry::new(&b.label, b.active, b.action.clone()))
        .collect();
    crate::tabs::pill_strip(ui, key, key, a.x, a.y, a.w, h, &entries, font_size)
}

fn skeleton_lines(ui: &mut Ui<'_>, a: Area, lines: usize) -> f32 {
    for i in 0..lines {
        a.at(
            0.,
            i as f32 * 23.2,
            if i + 1 == lines { a.w * 0.65 } else { a.w },
        )
        .fill(ui, 12.8, 6., ui.p.soft);
    }
    lines as f32 * 23.2 - 10.4
}
fn grid_layout(view: f32, w: f32, min: f32, gap: f32) -> (usize, f32) {
    if view <= MOBILE {
        return (1, w);
    }
    let cols = ((w + gap) / (min + gap)).floor().max(1.);
    (cols as usize, (w + gap) / cols - gap)
}
fn live_room_skeleton(ui: &mut Ui<'_>, a: Area, count: usize) -> f32 {
    let mobile = ui.w <= MOBILE;
    let gap = 18.;
    let (columns, cell) = grid_layout(ui.w, a.w, 248., gap);
    let total = count.max(columns).div_ceil(columns) * columns;
    let (cw, cgap, radius) = if !mobile {
        (cell, 10., 12.)
    } else if ui.w <= 360. {
        (104., 10., 8.)
    } else {
        (120., 12., 8.)
    };
    let ch = cw * RATIO;
    let text_h = 39.2 + 4. + (if mobile { 16.2 } else { 17.55 }) + 4. + 16.2;
    let row_h = if mobile {
        ch.max(text_h)
    } else {
        ch + cgap + text_h + 10.
    };
    let row_gap = if mobile { 14. } else { 24. };
    let step = row_h + row_gap;
    for i in 0..total {
        let b = a.at(
            (i % columns) as f32 * (cell + gap),
            (i / columns) as f32 * step,
            cell,
        );
        b.at(0., 0., cw).fill(ui, ch, radius, ui.p.soft);
        let text = if mobile {
            b.at(cw + cgap, 0., (cell - cw - cgap).max(0.))
        } else {
            b.down(ch + cgap)
        };
        text.at(0., 2., text.w).fill(ui, 13., 6., ui.p.soft);
        text.at(0., 21., text.w * 0.72).fill(ui, 13., 6., ui.p.soft);
        text.at(0., 44., text.w * 0.45)
            .fill(ui, 11.5, 5.5, ui.p.soft);
        text.at(0., 64., text.w * 0.58)
            .fill(ui, 11., 5.5, ui.p.soft);
    }
    (total / columns) as f32 * step
}

fn bound_button(ui: &mut Ui<'_>, a: Area, h: f32, button: Bound<'_>) {
    let style = button.style;
    let primary = !style.active;
    let p = ui.p;
    let color = if primary { p.on_cta } else { p.ink };
    a.fill(ui, h, h / 2., if primary { p.cta } else { p.soft });
    if !primary {
        a.edge(ui, h, h / 2., p.line);
    }
    let size = 17.6;
    let font_size = 14.;
    let width = inline_width(ui, &style.label, font_size, primary).min((a.w - size - 7.2).max(0.));
    let left = (a.w - size - 7.2 - width) / 2.;
    glyph(ui, &style.icon, a.x + left, a.y + (h - size) / 2., size, color);
    a.at(left + size + 7.2, 0., width)
        .center(ui, &style.label, h, font_size, primary, color);
    a.hit(ui, h, button.action);
}

fn toggle(ui: &mut Ui<'_>, a: Area, key: &str, expanded: bool) {
    a.line(
        ui,
        if expanded { "收起" } else { "展开" },
        28.,
        12.,
        false,
        ui.p.muted,
    );
    glyph(
        ui,
        if expanded { "up" } else { "down" },
        a.x + 26.88,
        a.y + 7.2,
        13.6,
        ui.p.muted,
    );
    let hit_h = if touch(ui) { 44. } else { 28. };
    a.at(-6.4, (28. - hit_h) * 0.5, 53.28_f32.max(44.)).hit(
        ui,
        hit_h,
        local(json!({ "kind": key, "open": !expanded })),
    );
}

pub(crate) fn areas(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    strip: &crate::bindings::view::AreaStrip,
) -> f32 {
    let choices = list(&page.extra["areas"]);
    let h_parent = if touch(ui) { 44. } else { 34. };
    if choices.is_empty() {
        if !ui.loading {
            return 0.;
        }
        let mut x = 0.;
        for w in [56., 72., 68., 80., 64., 74.] {
            if x + w > a.w {
                break;
            }
            a.at(x, 0., w).fill(ui, h_parent, h_parent * 0.5, ui.p.soft);
            x += w + 6.;
        }
        return h_parent.max(40.) + 16.;
    }
    let mut parents = vec![
        Button::new(
            &strip.label,
            filter(ui.route, json!({ "parentAreaId": null, "areaId": null })),
        )
        .active(strip.all_parents),
    ];
    for (index, v) in choices.iter().enumerate() {
        if n(&v["id"]) > 0 && !s(&v["name"]).is_empty() {
            parents.push(
                Button::new(
                    s(&v["name"]),
                    filter(ui.route, json!({ "parentAreaId": v["id"], "areaId": null })),
                )
                .active(index as isize == strip.parent),
            );
        }
    }
    let mut h = pill_strip_buttons(ui, a, "live.areas", h_parent, 13., &parents);
    if strip.children
        && let Some(v) = choices.get(strip.parent as usize)
    {
        let mut children = vec![
            Button::new(&strip.label, filter(ui.route, json!({ "areaId": null })))
                .active(strip.all_children),
        ];
        for (index, child) in list(&v["subAreas"]).iter().enumerate() {
            if n(&child["id"]) > 0 && !s(&child["name"]).is_empty() {
                children.push(
                    Button::new(
                        s(&child["name"]),
                        filter(ui.route, json!({ "areaId": child["id"] })),
                    )
                    .active(index as isize == strip.child),
                );
            }
        }
        if children.len() > 1 {
            let h_sub = if touch(ui) { 44. } else { 32. };
            h += 7.1875
                + pill_strip_buttons(
                    ui,
                    a.down(h + 7.1875),
                    "live.subAreas",
                    h_sub,
                    12.48,
                    &children,
                );
        }
    }
    h + 16.
}

fn room_card(ui: &mut Ui<'_>, v: &Value, a: Area) -> f32 {
    let p = ui.p;
    let mobile = ui.w <= MOBILE;
    let (cw, gap, radius) = if !mobile {
        (a.w, 10., 12.)
    } else if ui.w <= 360. {
        (104., 10., 8.)
    } else {
        (120., 12., 8.)
    };
    let ch = cw * RATIO;
    a.at(0., 0., cw)
        .photo(ui, first(v, &["coverUrl", "coverResourceId"]), ch, radius);
    let b = if mobile {
        a.at(cw + gap, 0., a.w - cw - gap)
    } else {
        a.down(ch + gap)
    };
    let title = CopyBlock::new(ui, s(&v["title"]), b.w, 14., 1.4, 500, p.ink, Some(2));
    title.draw(ui, b);
    let anchor = b.down(title.height + 4.);
    let size = if mobile { 12. } else { 13. };
    let aw = anchor.line(ui, s(&v["uname"]), size * 1.35, size, false, p.muted);
    let row = anchor.down(size * 1.35 + 4.);
    row.at(0., 5.1, 6.).fill(ui, 6., 3., live_color(ui));
    let online = format!("{}人气", count(&v["online"], false));
    let width = row
        .at(11.6, 0., row.w - 11.6)
        .line(ui, &online, 16.2, 12., false, p.muted);
    let area = first(v, &["areaName", "cateName"]);
    if !area.is_empty() {
        let dot = inline_width(ui, "·", 12., false);
        let dx = 11.6 + width + 5.6;
        row.at(dx, 0., dot)
            .center(ui, "·", 16.2, 12., false, p.tertiary);
        let dx = dx + dot + 5.6;
        row.at(dx, 0., row.w - dx)
            .line(ui, area, 16.2, 12., false, p.muted);
    }
    let height = ch.max(row.y - a.y + 16.2);
    a.hit(ui, height, go("live", json!({ "roomId": v["roomId"] })));
    anchor
        .at(0., 0., aw)
        .hit(ui, size * 1.35, user_link(ui, &v["uid"]));
    height
}

pub(crate) fn live_tabs(ui: &mut Ui<'_>, a: Area) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    let entries = plan.live_tabs.each_ref().map(|t| t.entry(ui.route));
    crate::tabs::text_tabs(ui, "live.tabs", a.x, a.y, a.w, &entries, 15.)
}

pub(crate) fn live_rooms(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    let followed = plan.followed;
    let mut h = 0.;
    crate::tabs::route_body(ui, "live.tabs", |ui| {
        crate::tabs::route_body(ui, "live.areas", |ui| {
            h += error_blocks(ui, page, a.down(h));
            let rooms = list(&page.extra["items"]);
            if rooms.is_empty() {
                if ui.loading {
                    h += live_room_skeleton(ui, a.down(h), 8);
                    return;
                }
                let label = if followed {
                    "关注的主播当前均未开播"
                } else if n(&ui.route.params["parentAreaId"]) > 0 {
                    "当前分区暂时没有直播"
                } else {
                    "暂时没有推荐直播"
                };
                let height = (ui.h * 0.45).max(103.);
                a.down(h).fill(ui, height, 16., ui.p.surface);
                a.down(h).edge(ui, height, 16., ui.p.line);
                a.down(h).center(ui, label, height, 14., false, ui.p.muted);
                h += height + 16.;
                return;
            }
            let (cols, cell) = grid_layout(ui.w, a.w, 248., 18.);
            for (i, row) in rooms.chunks(cols).enumerate() {
                if i > 0 {
                    h += if ui.w <= MOBILE { 14. } else { 24. };
                }
                let mut max_h = 0_f32;
                for (j, v) in row.iter().enumerate() {
                    max_h = max_h.max(room_card(ui, v, a.at(j as f32 * (cell + 18.), h, cell)));
                }
                h += max_h;
            }
            if page.next.is_none() {
                a.down(h + 49.)
                    .center(ui, "已浏览全部直播", 18., 12., false, ui.p.muted);
                h += 75.;
            }
            h += 16.;
        });
    });
    h
}

fn live_info(ui: &mut Ui<'_>, a: Area, v: &Value, expanded: bool) -> f32 {
    let p = ui.p;
    let narrow = ui.w <= 420.;
    let follow = v["following"] == true;
    let fw = if follow { 98.4 } else { 84.4 };
    let fh = if touch(ui) { 44. } else { 36. };
    let mut sub = format!("{} · {}人气", s(&v["uname"]), count(&v["online"], false));
    if !s(&v["areaName"]).is_empty() {
        sub.push_str(&format!(" · {}", s(&v["areaName"])));
    }
    if n(&v["liveStatus"]) == 1 && n(&v["liveStartTs"]) > 0 {
        let min = (Local::now().timestamp() - seconds(&v["liveStartTs"])).max(0) / 60;
        let age = match min {
            0 => "不足 1 分".to_owned(),
            1..60 => format!("{min} 分"),
            _ if min % 60 == 0 => format!("{} 小时", min / 60),
            _ => format!("{} 小时 {} 分", min / 60, min % 60),
        };
        sub.push_str(&format!(" · 已播 {age}"));
    }
    let b = a.inset(if narrow { 14.6 } else { 17. }, 13.);
    let dx = if narrow { 52. } else { 54. };
    let text = b.at(dx, 0., b.w - dx - if narrow { 0. } else { fw + 14. });
    let meta = CopyBlock::new(ui, &sub, text.w, 13., 1.5, 400, p.muted, None);
    let row_h = (22.08 + 3.2 + meta.height).max(40.);
    let head_h = 26. + row_h + if narrow { 10. + fh } else { 0. };
    a.panel(ui, head_h, 12.);
    let avatar = b.at(0., (row_h - 40.) / 2., 40.);
    avatar.avatar(ui, first(v, &["avatarUrl", "avatarResourceId"]), "", 14.);
    avatar.hit(ui, 40., user_link(ui, &v["uid"]));
    text.line(ui, s(&v["title"]), 22.08, 16., true, p.ink);
    meta.draw(ui, text.down(25.28));
    let aw = inline_width(ui, s(&v["uname"]), 13., false).min(text.w);
    text.at(0., 25.28, aw)
        .hit(ui, 19.5, user_link(ui, &v["uid"]));
    let btn = if narrow {
        b.down(row_h + 10.)
    } else {
        b.at(b.w - fw, (row_h - fh) / 2., fw)
    };
    if let Some(plan) = controls(ui)
        && let Some(binding) = plan.bind(ui, &plan.room, v)
    {
        bound_button(ui, btn, fh, binding);
    }
    let desc = s(&v["description"]);
    if desc.is_empty() {
        crate::components::disclosure(ui, "live.desc", false, |_| {});
        return head_h;
    }
    let pos = head_h
        + if ui.w <= crate::chrome_metrics::NARROW {
            12.
        } else {
            14.
        };
    let width = a.w - 30.8;
    let mut description = CopyBlock::new(ui, desc, width, 13., 1.5, 400, p.muted, Some(1));
    let button = description.para.did_exceed_max_lines() || expanded;
    if button {
        description = CopyBlock::new(
            ui,
            desc,
            width - 65.,
            13.,
            if expanded { 1.6 } else { 1.5 },
            400,
            if expanded { p.secondary } else { p.muted },
            (!expanded).then_some(1),
        );
    }
    let h = 22. + description.height.max(if button { 28. } else { 0. });
    a.down(pos).panel(ui, h, 12.);
    let b = a.inset(15.4, pos + 11.);
    if expanded {
        crate::components::disclosure(ui, "live.desc", true, |ui| {
            description.draw(ui, b);
        });
    } else {
        crate::components::disclosure(ui, "live.desc", false, |_| {});
        description.draw(ui, b);
    }
    if button {
        toggle(ui, b.at(b.w - 48., 0., 48.), "description", expanded);
    }
    pos + h
}

#[derive(Clone, Copy)]
pub(crate) struct ChatScroll {
    pub(crate) room: u64,
    pub(crate) upper: f32,
    pub(crate) bottom: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ChatPanel {
    title: String,
    status: String,
    indicator: ChatIndicator,
    empty: String,
    jump: String,
    bottom: bool,
    expanded: bool,
    editor: ChatEditor,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ChatIndicator {
    Connected,
    Pulse,
    Quiet,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ChatEditor {
    Send {
        dim: bool,
        placeholder: String,
        label: String,
        prompt: Option<String>,
    },
    Login {
        placeholder: String,
        label: String,
        dest: Destination,
    },
}

struct ChatLine<'a> {
    text: CopyBlock,
    special: Option<(&'a str, String)>,
    height: f32,
}
impl<'a> ChatLine<'a> {
    fn layout(ui: &Ui<'_>, v: &'a Value, w: f32) -> Self {
        let user = s(&v["uname"]);
        let text = s(&v["text"]);
        if v["kind"] == "superchat" {
            let body = CopyBlock::new(ui, text, w - 24.375, 13., 1.5, 400, ui.p.secondary, None);
            let height = 8. + 19.59375 + 18.71875 + 4.796875 + body.height;
            return Self {
                text: body,
                special: Some((user, format!("¥{}", n(&v["price"])))),
                height,
            };
        }
        let normal = font(14., 1.55, 400, ui.p.ink);
        let style = paragraph_style(&normal, None);
        let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
        builder
            .push_style(&font(14., 1.55, 500, ui.p.muted))
            .add_text(user)
            .pop();
        builder.add_placeholder(&PlaceholderStyle {
            width: 6.390625,
            height: 0.,
            alignment: PlaceholderAlignment::Middle,
            ..Default::default()
        });
        builder.push_style(&normal).add_text(text).pop();
        let mut para = builder.build();
        para.layout(w.max(1.));
        let height = para.line_number() as f32 * css_line(14., 1.55);
        Self {
            text: CopyBlock { para, height },
            special: None,
            height: height + 8.,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, b: Area) {
        let Some((author, price)) = &self.special else {
            self.text.draw(ui, b.down(4.));
            return;
        };
        let card = b.down(4.);
        let h = self.height - 8.;
        card.fill(ui, h, 10., ui.p.soft);
        card.edge(ui, h, 10., ui.p.line);
        let accent = ui.p.accent;
        ui.paint(card.x, card.y, card.w, h, |canvas| {
            let rect = Rect::from_wh(card.w, h);
            let mut paint = Paint::default();
            paint.set_color(accent);
            canvas.save();
            canvas.clip_rrect(
                skia_safe::RRect::new_rect_xy(rect, 10., 10.),
                skia_safe::ClipOp::Intersect,
                true,
            );
            canvas.draw_rect(Rect::from_xywh(1., 0., 2., h), &paint);
            canvas.restore();
        });
        let inner = card.inset(12.1875, 9.796875);
        let tag = inline_width(ui, price, 12., true).min(inner.w);
        inner
            .at(0., 0., inner.w - tag - 8.)
            .line(ui, author, 18.71875, 12.48, true, ui.p.ink);
        inner
            .at(inner.w - tag, 0., tag)
            .center(ui, price, 18.71875, 12., true, accent_ink(ui));
        self.text.draw(ui, inner.down(23.515625));
    }
}

fn chat(ui: &mut Ui<'_>, page: &Page, a: Area, plan: &ChatPanel) -> f32 {
    let p = ui.p;
    let signed = matches!(plan.editor, ChatEditor::Send { .. });
    let coarse = touch(ui);
    let mobile = ui.w <= crate::chrome_metrics::NARROW;
    let bottom = ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32;
    let pad_bottom = if mobile { bottom.max(10.) } else { 10. };
    let bh = if coarse { 44. } else { 32. };
    let form_h = if signed {
        8.375 + f32::max(34., bh)
    } else {
        bh + 10.
    };
    let room = n(&page.extra["room"]["roomId"]);
    let messages = list(&page.extra["messages"]);
    let rows: Vec<_> = messages
        .iter()
        .map(|v| ChatLine::layout(ui, v, a.w - 34.))
        .collect();
    let content_h =
        24. + rows.iter().map(|r| r.height).sum::<f32>() + rows.len().saturating_sub(1) as f32 * 4.;
    let chrome = 47. + 1. + 10. + form_h + pad_bottom + 1.;
    let height = if mobile {
        let max = (ui.h * 0.42).min(ui.h - 320.).max(160.);
        (chrome + content_h.min(max)).max(256.)
    } else {
        let (top, _) = crate::chrome_metrics::metrics(ui.w, ui.h, ui.route, ui.settings);
        (ui.h - top + 1. - 104.).min(600.).max(chrome + 24.)
    };
    a.panel(ui, height, 16.);
    a.inset(17., 1.)
        .line(ui, &plan.title, 45., 15., true, p.ink);
    let state = &plan.status;
    let sw = inline_width(ui, state, 12., false) + 32.;
    let tag = a.at(a.w - sw - 17., 11.5, sw);
    tag.fill(ui, 24., 12., p.soft);
    if matches!(plan.indicator, ChatIndicator::Pulse) && !ui.scene.reduced {
        static PULSE_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let dot_color = p.muted;
        crate::controls::indicator(ui, [tag.x + 10., tag.y + 9., 6., 6.], move |canvas| {
            let t = (crate::motion::elapsed(PULSE_START.get_or_init(crate::motion::now))
                .as_secs_f32()
                % 1.2)
                / 1.2;
            let alpha = (255. * (0.45 + 0.55 * (0.5 + 0.5 * (t * std::f32::consts::TAU).cos())))
                .round() as u8;
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_color(dot_color.with_a(alpha));
            canvas.draw_circle((3., 3.), 3., &paint);
        });
    } else {
        let color = match plan.indicator {
            ChatIndicator::Connected => Color::from_rgb(56, 178, 122),
            ChatIndicator::Pulse => p.muted,
            _ => p.tertiary,
        };
        tag.at(10., 9., 6.).fill(ui, 6., 3., color);
    }
    tag.at(22., 0., sw - 32.)
        .center(ui, state, 24., 12., false, p.muted);
    a.inset(1., 46.).fill(ui, 1., 0., p.line);
    let body_h = height - chrome;
    let body = a.inset(1., 47.);
    if rows.is_empty() {
        body.center(ui, &plan.empty, body_h, 13., false, p.muted);
    } else {
        let key = "live.chat";
        let scroll = ui.offsets.get(key).map(|p| p[1]);
        let reset = plan.bottom;
        let previous = ui
            .scene
            .chat_scroll
            .filter(|c| c.room == room && c.bottom == reset);
        let max = (content_h - body_h).max(0.);
        let pinned = previous.zip(scroll).is_none_or(|(c, v)| c.upper - v <= 36.) || max <= 0.;
        let full = content_h + if pinned { 0. } else { 32. };
        let upper = (full - body_h).max(0.);
        let y = if pinned {
            max
        } else {
            scroll.unwrap_or_default().clamp(0., upper)
        };
        ui.scene.chat_scroll = Some(ChatScroll {
            room,
            upper,
            bottom: reset,
        });
        let draw = |ui: &mut Ui<'_>, list: Area| {
            let mut y = 12.;
            for row in &rows {
                row.draw(ui, list.inset(16., y));
                y += row.height + 4.;
            }
        };
        if full > body_h {
            ui.offsets.insert(key, [0., y]);
            ui.scroll(key, body.x, body.y, body.w, body_h, |ui| {
                draw(
                    ui,
                    Area {
                        x: 0.,
                        y: 0.,
                        w: body.w,
                    },
                );
                full
            });
        } else {
            draw(ui, body);
        }
        if !pinned {
            let pad = if coarse { 12. } else { 11.1875 };
            let w = (pad * 2. + 20. + inline_width(ui, &plan.jump, 12., false)).max(44.);
            let h = if coarse { 36. } else { 32. };
            let jump = body.at(body.w - 10. - w, body_h - h - 10., w);
            jump.shadow(ui, h, h / 2.);
            jump.fill(ui, h, h / 2., p.surface.with_a(224));
            jump.edge(ui, h, h / 2., p.strong);
            glyph(
                ui,
                "arrow-down",
                jump.x + pad + 1.,
                jump.y + (h - 14.) / 2.,
                14.,
                p.ink,
            );
            jump.at(pad + 19., 0., w - pad * 2. - 20.)
                .center(ui, &plan.jump, h, 12., false, p.ink);
            let hit_h = if coarse { 44. } else { h };
            jump.at(0., (h - hit_h) * 0.5, w).hit(
                ui,
                hit_h,
                local(json!({ "kind": "chatBottom", "open": !reset })),
            );
        }
    }
    a.inset(1., 47. + body_h).fill(ui, 1., 0., p.line);
    let form = a.inset(13., 58. + body_h);
    form.fill(
        ui,
        form_h,
        form_h / 2.,
        if !matches!(plan.editor, ChatEditor::Send { dim: true, .. }) {
            p.soft
        } else {
            p.soft.with_a(184)
        },
    );
    form.edge(ui, form_h, form_h / 2., p.line);
    match &plan.editor {
        ChatEditor::Send {
            dim,
            placeholder,
            label,
            prompt,
        } => {
            form.at(16.1875, 0., form.w - 99.).line(
                ui,
                placeholder,
                form_h,
                14.,
                false,
                p.tertiary,
            );
            let send = form.at(form.w - 76.59, (form_h - bh) / 2., 71.59);
            let disabled = p.muted.with_a(if *dim { 92 } else { 128 });
            glyph(
                ui,
                "send-diagonal",
                send.x + 13.59375,
                send.y + (bh - 13.6) / 2.,
                13.6,
                disabled,
            );
            send.at(32., 0., 26.)
                .center(ui, label, bh, 13., true, disabled);
            if let Some(prompt) = prompt {
                form.hit(
                    ui,
                    form_h,
                    input(
                        prompt,
                        "",
                        Action::Run("live.sendDanmaku", json!({ "roomId": room, "msg": "$input" })),
                    ),
                );
            }
        }
        ChatEditor::Login {
            placeholder,
            label,
            dest,
        } => {
            form.at(15., 0., form.w - 98.)
                .line(ui, placeholder, form_h, 13., false, p.muted);
            let link = form.at(form.w - 72., 5., 67.);
            link.fill(ui, bh, bh / 2., p.cta);
            link.center(ui, label, bh, 13., true, p.on_cta);
            link.hit(ui, bh, Action::Go(Route::root(dest.0)));
        }
    }
    height
}

pub(crate) fn room_stage(
    ui: &mut Ui<'_>,
    page: &Page,
    [x, y, w, h]: [f32; 4],
    safe: bool,
    online: bool,
    back: bool,
    [offline, refresh, author]: [&str; 3],
) {
    let v = &page.extra["room"];
    if safe && y > 0. {
        ui.rect(0., 0., ui.w, y, 0., Color::BLACK);
    }
    let stage = Area { x, y, w };
    let white = Color::from_rgb(242, 243, 245);
    let r = 0.;
    stage.fill(ui, h, r, Color::BLACK);
    if !v.is_object() {
    } else if online {
        if let Some(card) = page.poster.as_ref() {
            with_image_background(ui, Color::TRANSPARENT, |ui| ui.cover(card, x, y, w, h, r));
            stage.hit(ui, h, card.action.clone());
        }
    } else {
        stage.fill(ui, h, r, Color::from_argb(230, 14, 15, 18));
        let gap = if ui.w <= 480. { 10. } else { 14.4 };
        let off = (h - 24. - gap - 38.) / 2.;
        stage.down(off).center(ui, offline, 24., 16., true, white);
        let row = stage.limit(210.).down(off + 24. + gap);
        let retry = row.at(0., 0., 88.);
        retry.fill(ui, 38., 19., Color::from_rgb(237, 238, 240));
        retry.center(ui, refresh, 38., 13., true, Color::from_rgb(14, 15, 18));
        retry.hit(ui, 38., Action::Refresh);
        let link = row.at(98., 0., 112.);
        link.fill(ui, 38., 19., Color::WHITE.with_a(20));
        link.edge(ui, 38., 19., Color::WHITE.with_a(41));
        link.center(ui, author, 38., 13., false, white);
        link.hit(ui, 38., user_link(ui, &v["uid"]));
    }
    if back {
        let row = crate::components::video_row(ui, [x, y, w, h]);
        crate::components::TopBar::layout(row, 0., 0.).back(ui, white);
    }
}

pub(crate) fn room_chat(
    ui: &mut Ui<'_>,
    page: &Page,
    [side, top, info_w, height]: [f32; 4],
    panel: &ChatPanel,
) {
    let p = ui.p;
    let v = &page.extra["room"];
    let safe = ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32;
    let viewport = (height - safe).max(0.);
    if !v.is_object() {
        if ui.loading {
            ui.scroll("live.info", side, top, info_w, viewport, |ui| {
                let b = Area {
                    x: 16.,
                    y: 16.,
                    w: (info_w - 32.).max(1.),
                };
                let narrow = ui.w <= 420.;
                let fh = if touch(ui) { 44. } else { 36. };
                let info_h = 26. + 48. + if narrow { 10. + fh } else { 0. };
                b.panel(ui, info_h, 12.);
                let inner = b.inset(if narrow { 14.6 } else { 17. }, 13.);
                inner.at(0., 4., 40.).fill(ui, 40., 20., p.soft);
                let dx = if narrow { 52. } else { 54. };
                let tw = (inner.w - dx - if narrow { 0. } else { 98. }).max(0.);
                inner.at(dx, 2., tw * 0.72).fill(ui, 16., 6., p.soft);
                inner.at(dx, 26., tw * 0.92).fill(ui, 12., 6., p.soft);
                if narrow {
                    inner.down(58.).fill(ui, fh, fh * 0.5, p.soft);
                } else {
                    inner
                        .at(inner.w - 84., 6., 84.)
                        .fill(ui, fh, fh * 0.5, p.soft);
                }
                let chat_top = info_h + 16.;
                let chat_h = (viewport - chat_top - 32.).max(264.);
                let cb = b.down(chat_top);
                cb.panel(ui, chat_h, 16.);
                cb.at(17., 15., 76.).fill(ui, 16., 6., p.soft);
                cb.at(cb.w - 84., 11.5, 67.).fill(ui, 24., 12., p.soft);
                cb.inset(1., 46.).fill(ui, 1., 0., p.line);
                skeleton_lines(ui, cb.inset(17., 64.), 4);
                cb.inset(13., chat_h - 54.).fill(ui, 42., 21., p.soft);
                32. + chat_top + chat_h + 16.
            });
            return;
        }
        let b = Area {
            x: side + 16.,
            y: top + 16.,
            w: (info_w - 32.).max(1.),
        };
        initial_error(ui, page, b).unwrap_or_else(|| error_blocks(ui, page, b));
        return;
    }
    ui.scroll("live.info", side, top, info_w, viewport, |ui| {
        let b = Area {
            x: 16.,
            y: 16.,
            w: info_w - 32.,
        };
        let info = live_info(ui, b, v, panel.expanded);
        32. + info + chat(ui, page, b.down(info + 16.), panel) + 16.
    });
}

pub(crate) fn facts(ui: &Ui<'_>, page: &Page) -> Value {
    if ui.route.name != "live" {
        return Value::Null;
    }
    let room = &page.extra["room"];
    let areas = page.extra["areas"].as_array().map(|choices| {
        use crate::catalog::social_id;
        let parent = social_id(&ui.route.params["parentAreaId"]);
        let parents = choices
            .iter()
            .map(|v| social_id(&v["id"]))
            .collect::<Vec<_>>();
        let selected = parents
            .iter()
            .position(|id| id == &parent && !id.is_empty());
        let children = selected
            .map(|i| {
                list(&choices[i]["subAreas"])
                    .iter()
                    .map(|v| social_id(&v["id"]))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        json!({
            "parent": parent,
            "area": social_id(&ui.route.params["areaId"]),
            "parents": parents,
            "children": children,
        })
    });
    json!({
        "areas": areas,
        "upStrip": false,
        "known": ui.auth["status"].is_string(),
        "prompt": page.extra["loginPrompt"] == true,
        "chat": room.is_object().then(|| json!({
            "signed": signed_in(ui),
            "pending": ui.pending,
            "connection": match s(&page.extra["danmakuStatus"]) {
                v @ ("connected" | "connecting") => v,
                _ => "",
            },
        })),
        "hasRoom": room.is_object(),
        "online": n(&room["liveStatus"]) == 1,
        "controls": ui.route.params["playerUi"]["danmakuEnabled"].is_boolean(),
        "title": false,
        "thread": false,
        "closed": false,
        "mid": false,
        "tag": false,
    })
}
