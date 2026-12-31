//! FollowingPageView, DynamicFeedCard, LivePageView, SpacePageView and
//! their drawers. Dimensions below are CSS border boxes at the 16px root.
//! Routes select content. The scene owns transient motion and gestures.
use crate::bindings::view::{Destination, Link, Moderation, PostLink};
use crate::image_view::{ImageRole, ImageSpec};
use crate::model::{Action, Button, Card, Page, Route};
use crate::ui::Ui;
use chrono::{DateTime, Local};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use skia_safe::{
    Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{
        Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderAlignment, PlaceholderStyle,
        RectHeightStyle, RectWidthStyle, TextAlign, TextDecoration, TextStyle,
    },
};
use std::{cell::RefCell, rc::Rc};
use std::{ops::Range, sync::LazyLock};

const RATIO: f32 = 9. / 16.;
const MOBILE: f32 = 600.;
const STREAM: f32 = 736.;
const CARD_GAP: f32 = 13.59375;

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
fn fallback<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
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
    counter: Option<String>,
}
impl Tab {
    fn entry<'a>(&'a self, route: &Route) -> crate::tabs::Entry<'a> {
        crate::tabs::Entry::new(&self.label, self.active, filter(route, self.params.clone()))
    }
}

#[derive(Deserialize)]
struct Stat {
    label: String,
    key: String,
    tab: String,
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
    group: Option<String>,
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
    group: Option<(&'a str, Action)>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PostCommand {
    Copy,
    Author,
    Refresh,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Like {
    Like,
    Unlike,
    Login,
    Disabled,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostControls {
    dest: Destination,
    read: String,
    expand: String,
    collapse: String,
    like: Like,
    unlike: Like,
    label: String,
    comment: String,
    menu: Vec<PostCommand>,
    copy: String,
    author: String,
    refresh: String,
}
#[derive(Deserialize)]
struct AllUsers {
    label: String,
    params: Value,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RelationCopy {
    label: String,
    placeholder: String,
    hint: String,
    hidden: String,
    empty: String,
    empty_query: String,
    limited: String,
    end: String,
    profile_error: String,
    feed_error: String,
    retry: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Controls {
    login: Link,

    relation_copy: RelationCopy,
    feed_title: String,
    feed_hint: String,
    live_hint: String,
    user: Destination,
    all: AllUsers,
    group: Destination,
    stats: [Stat; 3],
    manage: Option<String>,
    profile: Buttons,
    members: Buttons,
    relations: Buttons,
    author: Buttons,
    room: Buttons,
    post: PostControls,
    stream: bool,
    feed_tabs: [Tab; 3],
    space_tabs: Vec<Tab>,
    orders: Vec<Tab>,
    relation_tabs: [Tab; 2],
    relation_search: bool,

    followed: bool,

    live_tabs: [Tab; 2],
}

// Memoize pure, identity-free plans on the owner thread. Never cache a bound
// Action, account, page, Program or JS value, even across stacked drawers.
thread_local! {
    static PLANS: RefCell<Vec<(Context,Rc<Controls>)>> = const {RefCell::new(Vec::new())};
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
        owner: is_self(ui),
        collection: ui.route.name == "collection",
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
            mid => go(self.user.0, json!({"mid":mid})),
        }
    }
    fn like(&self, v: &Value) -> Action {
        let intent = if v["liked"] == true {
            &self.post.unlike
        } else {
            &self.post.like
        };
        // The feed's opaque ID is accepted by dynamic.like. Only the
        // comment service requires a numeric subject.
        if s(&v["id"]).is_empty() && !v["id"].is_u64() {
            return Action::None;
        }
        match intent {
            Like::Login => self.login(),
            Like::Disabled => Action::None,
            Like::Like | Like::Unlike => Action::Run(
                "dynamic.like",
                json!({"dynamicId":v["id"],"like":matches!(intent,Like::Like)}),
            ),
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
                    json!({"targetMid":mid,"action":style.intent}),
                );
                match &style.confirm {
                    Some(prompt) => Action::Confirm(prompt.clone(), Box::new(run)),
                    None => run,
                }
            }
        };
        let group = style
            .group
            .as_deref()
            .map(|label| (label, go(self.group.0, json!({"mid":id,"name":v["name"]}))));
        Some(Bound {
            style,
            action,
            group,
        })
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
        json!({"offset":null, "next":null, "cursor":null, "page":null}),
    );
    Action::Replace(Route::new(route.name, patch(&base, changes)))
}
fn cards(page: &Page) -> impl Iterator<Item = &Card> {
    page.cards().iter()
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
fn duration(ms: u64) -> String {
    let sec = ms / 1000;
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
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
fn date(v: &Value, fmt: &str) -> String {
    if n(v) == 0 {
        return String::new();
    }
    DateTime::from_timestamp(seconds(v), 0)
        .map(|time| time.with_timezone(&Local).format(fmt).to_string())
        .unwrap_or_default()
}
fn relative_time(v: &Value) -> String {
    if n(v) == 0 {
        return String::new();
    }
    let diff = Local::now().timestamp() - seconds(v);
    match diff {
        ..60 => "刚刚".into(),
        60..3600 => format!("{}分钟前", diff / 60),
        3600..86400 => format!("{}小时前", diff / 3600),
        86400..604800 => format!("{}天前", diff / 86400),
        _ => date(v, "%Y-%m-%d"),
    }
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
// The shared image widget fills its empty slot with p.soft. On these
// views a cover has its own well and an avatar retains its fallback
// underneath the bound image, including when image loading fails.
fn with_image_background(ui: &mut Ui<'_>, color: Color, render: impl FnOnce(&mut Ui<'_>)) {
    let saved = std::mem::replace(&mut ui.p.soft, color);
    render(ui);
    ui.p.soft = saved;
}
fn surface3(ui: &Ui<'_>) -> Color {
    ui.p.surface_elevated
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
        if ui.pending && matches!(&action,Action::Run(method,_) if !method.starts_with("ui.")) {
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

// Additional Lucide glyphs not present in icons.rs, in the same 24-unit
// coordinate system. Standard icons delegate directly to ui.icon().
fn glyph(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, size: f32, color: Color) {
    let delegate = match name {
        "like" => Some("thumb-up"),
        "queue" => Some("list-plus"),
        "user-plus" | "user-check" | "heart" | "smile" | "send" | "down" | "up" => Some(name),
        _ => None,
    };
    if let Some(icon) = delegate {
        ui.icon(icon, x, y, size, color);
        return;
    }
    let path = match name {
        "users" => {
            "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2 M16 3.128a4 4 0 0 1 0 7.744 M22 21v-2a4 4 0 0 0-3-3.87 M13 7a4 4 0 1 1-8 0a4 4 0 1 1 8 0"
        }
        "liked" => {
            "M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z M7 10v12"
        }
        "comment" => {
            "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"
        }
        "repost" => {
            "M2 9l3-3 3 3 M13 18H7a2 2 0 0 1-2-2V6 M22 15l-3 3-3-3 M11 6h6a2 2 0 0 1 2 2v10"
        }
        "article" => {
            "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z M14 2v5a1 1 0 0 0 1 1h5 M10 9H8 M16 13H8 M16 17H8"
        }
        "groups" => {
            "M10.3 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.98a2 2 0 0 1 1.69.9l.66 1.2A2 2 0 0 0 12 6h8a2 2 0 0 1 2 2v3.3 M14.305 19.53l.923-.382 M15.228 16.852l-.923-.383 M16.852 15.228l-.383-.923 M16.852 20.772l-.383.924 M19.148 15.228l.383-.923 M19.53 21.696l-.382-.924 M20.772 16.852l.924-.383 M20.772 19.148l.924.383 M21 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0"
        }
        "lock" => {
            "M7 11V7a5 5 0 0 1 10 0v4 M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2Z"
        }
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
                .set_style(if name == "liked" {
                    PaintStyle::StrokeAndFill
                } else {
                    PaintStyle::Stroke
                })
                .set_stroke_width(if name.starts_with("photo-") { 2. } else { 1.5 })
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
// Blink accumulates subpixel advances. Rounding every label to a whole
// pixel before adding pill padding visibly displaces the last few tabs.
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
    // Font-size and line-height are quantized separately in the original
    // layout. Use measured line boxes for repeated feed and profile rows.
    match (size, leading) {
        (14.4, 1.65) => 23.765625,
        (14.08, 1.45) => 20.40625,
        (12.16, 1.5) => 18.234375,
        (13.44, 1.55) => 20.828125,
        (12., 1.35) => 16.1875,
        _ => (size * leading * 64.).round() / 64.,
    }
}
struct CopyBlock {
    para: Paragraph,
    height: f32,
}
impl CopyBlock {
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
        Self::styled(ui, text, w, size, leading, &style)
    }
    fn styled(
        ui: &Ui<'_>,
        text: &str,
        w: f32,
        size: f32,
        leading: f32,
        style: &ParagraphStyle,
    ) -> Self {
        let mut para = ParagraphBuilder::new(style, ui.fonts.clone())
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

// The room and drawer have independent scroll frames. Initial request
// failures have no loaded rows or server-side item metadata.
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
fn empty(ui: &mut Ui<'_>, a: Area, label: &str) -> f32 {
    a.center(ui, label, 224., 14., false, ui.p.muted);
    224.
}
fn login_gate(ui: &mut Ui<'_>, plan: &Controls, a: Area, live: bool) -> f32 {
    let bh = if touch(ui) { 44. } else { 36. };
    if live {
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
    } else {
        let h = 32. + 24. + 20.640625 + bh + CARD_GAP * 3.;
        let total = (ui.h * 0.5).max(h + 64.);
        let b = a.down((total - h) * 0.5);
        glyph(ui, "users", b.x + b.w * 0.5 - 16., b.y, 32., ui.p.muted);
        b.down(32. + CARD_GAP)
            .center(ui, &plan.feed_title, 24., 16., true, ui.p.ink);
        b.down(56. + CARD_GAP * 2.)
            .center(ui, &plan.feed_hint, 20.64, 13.76, false, ui.p.muted);
        b.down(h - bh)
            .limit(76.)
            .action(ui, &plan.login.label, bh, true, plan.login());
        total
    }
}

fn rail_fades(ui: &mut Ui<'_>, a: Area, h: f32, offset: f32, total: f32, id: &str) {
    let left = offset > 1.;
    let right = total - offset - a.w > 1.;
    let fw = a.w.min(if left && right { 20. } else { 24. });
    let color = if id == "comments.packages" {
        ui.p.surface
    } else {
        ui.p.bg
    };
    if left {
        crate::components::fade_edge(ui, a.x, a.y, fw, h, color, true);
    }
    if right {
        crate::components::fade_edge(ui, a.x + a.w - fw, a.y, fw, h, color, false);
    }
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
fn folder_skeleton(ui: &mut Ui<'_>, a: Area, count: usize) -> f32 {
    let mobile = ui.w <= MOBILE;
    let gap = 18.;
    let (columns, cell) = grid_layout(ui.w, a.w, 244., gap);
    let total = count.max(columns).div_ceil(columns) * columns;
    let cw = if mobile {
        if ui.w <= 360. { 104. } else { 120. }
    } else {
        cell
    };
    let ch = cw * RATIO;
    let row_h = if mobile { ch.max(66.) } else { ch + 74. };
    let row_gap = if mobile { 16. } else { 24. };
    let step = row_h + row_gap;
    for i in 0..total {
        let b = a.at(
            (i % columns) as f32 * (cell + gap),
            (i / columns) as f32 * step,
            cell,
        );
        b.at(0., 0., cw)
            .fill(ui, ch, if mobile { 10. } else { 12. }, ui.p.soft);
        let text = if mobile {
            b.at(cw + 12., 0., (cell - cw - 12.).max(0.))
        } else {
            b.down(ch + 9.6)
        };
        text.fill(ui, 13.5, 6., ui.p.soft);
        text.at(0., 21., text.w * 0.62).fill(ui, 12., 6., ui.p.soft);
        text.at(0., 43., text.w * 0.42)
            .fill(ui, 11., 5.5, ui.p.soft);
    }
    (total / columns) as f32 * step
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
    // Match loaded room_card height: 2-line title + anchor + live status row.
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

// Inline content is laid out in one SkParagraph. Links use its actual UTF-16
// glyph boxes and emoji use placeholders, so wrapping doesn't move hit regions.
enum Inline {
    Emote(String, f32),
}
struct Rich {
    body: CopyBlock,
    links: Vec<(Range<usize>, Action)>,
    inline: Vec<Inline>,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dynamic,
    Original,
    Article,
}

static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?i:https?)://[^\s\x{3000}-\x{303F}\x{4E00}-\x{9FFF}\x{FF00}-\x{FFEF}<>"'“”‘’]+|\[[^\[\]\r\n]+\]|BV1[0-9A-Za-z]{9}|(?i:av)[1-9][0-9]{3,11}|@[^\s@:：,，.。!！?？;；()（）\[\]【】<>"']+|[0-9]{1,3}[:：][0-9]{2}(?:[:：][0-9]{2})?"#
).expect("rich text tokens")
});
static BILI_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^https://(?:(?:www|m)\.)?bilibili\.com/(?:video/(BV1[0-9a-z]{9}|av[1-9][0-9]{3,11})|bangumi/play/((?:ep|ss)[1-9][0-9]*))(?:[/#?]|$)"
).expect("video links")
});

// Never expose a NativeHost media capability to the clipboard. Only the
// image loader may consume its loopback URL.
fn public_link(raw: &str) -> Option<reqwest::Url> {
    if raw.contains('\\') || raw.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    let host = url.host_str()?.trim_end_matches('.');
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.to_canonical())
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    {
        return None;
    }
    Some(url)
}
fn copy_link(label: &str, url: &str) -> Button {
    Button::new(label, Action::Run("ui.copy", json!({"text":url})))
}
fn external_link(raw: &str) -> Action {
    let Some(url) = public_link(raw) else {
        return Action::None;
    };
    let host = url.host_str().unwrap_or_default();
    // Keep this in sync with the desktop and Android external open handlers.
    if url.scheme() == "https"
        && url.port().is_none()
        && (matches!(host, "bilibili.com" | "b23.tv" | "www.b23.tv")
            || host.ends_with(".bilibili.com"))
    {
        Action::Run("ui.openUrl", json!({"url":url.as_str()}))
    } else {
        Action::Menu(vec![copy_link("复制链接", raw)])
    }
}

fn normalized_id(value: &str) -> String {
    if value.starts_with("BV")
        || value.starts_with("bv")
        || value.starts_with("Bv")
        || value.starts_with("bV")
    {
        format!("BV{}", &value[2..])
    } else {
        value.to_ascii_lowercase()
    }
}
impl Rich {
    fn layout(ui: &mut Ui<'_>, v: &Value, kind: Kind, w: f32, limit: Option<usize>) -> Self {
        let p = ui.p;
        let text = v["text"].as_str().unwrap_or_default();
        let (size, leading, color) = match kind {
            Kind::Dynamic => (14.4, 1.65, p.ink),
            Kind::Original => (13.44, 1.55, p.ink),
            Kind::Article => (if ui.w <= 360. { 14. } else { 15. }, 1.7, p.ink),
        };
        let style = paragraph_style(&font(size, leading, 400, color), limit);
        let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
        let mut inline = Vec::new();
        let mut links = Vec::new();
        let mut start = 0;
        let mut units = 0;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        for hit in TOKENS.find_iter(text) {
            if hit.start() < start {
                continue;
            }
            let raw = hit.as_str();
            let left = text[..hit.start()].chars().next_back();
            let right = text[hit.end()..].chars().next();
            if !raw.starts_with('[') && left.is_some_and(word) {
                continue;
            }
            let is_url = raw.to_ascii_lowercase().starts_with("http");
            let mut label = if is_url {
                raw.trim_end_matches(['.', ',', ';', ':', '!', '?', ']'])
            } else {
                raw
            };
            if is_url {
                let surplus = label
                    .matches(')')
                    .count()
                    .saturating_sub(label.matches('(').count());
                let trailing = label.len() - label.trim_end_matches(')').len();
                label = &label[..label.len() - surplus.min(trailing)];
            }
            let mut end = hit.start() + label.len();
            let mut action = Action::None;
            let mut color = if kind == Kind::Article {
                p.secondary
            } else {
                accent_ink(ui)
            };
            let mut weight = 500;
            let mut image = None;
            let link_id;
            if raw.starts_with('[') {
                let Some(emote) = list(&v["emotes"])
                    .iter()
                    .find(|e| e["text"] == raw)
                    .or_else(|| v["emotes"].get(raw))
                else {
                    continue;
                };
                let url = s(&emote["url"]);
                if url.is_empty() || ui.image_failed(url) {
                    continue;
                }
                let side = if n(&emote["size"]) == 2 {
                    40.
                } else {
                    size * 1.25
                };
                image = Some((url, side));
            } else if raw.starts_with('@') {
                if let Some((name, mid)) = v["mentions"].as_object().and_then(|map| {
                    map.iter()
                        .filter(|(name, mid)| {
                            let tail = &text[hit.start() + 1..];
                            n(mid) > 0
                                && !name.is_empty()
                                && tail.starts_with(name.as_str())
                                && !(name.chars().next_back().is_some_and(word)
                                    && tail[name.len()..].chars().next().is_some_and(word))
                        })
                        .max_by_key(|(name, _)| name.len())
                }) {
                    end = hit.start() + 1 + name.len();
                    label = &text[hit.start()..end];
                    action = user_link(ui, mid);
                }
            } else if raw.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            } else if is_url && !BILI_LINK.is_match(label) {
                action = external_link(label);
                if action == Action::None {
                    continue;
                }
                weight = 400;
            } else {
                if !is_url && right.is_some_and(word) {
                    continue;
                }
                if let Some(caps) = BILI_LINK.captures(label)
                    && let Some(part) = caps.get(1).or_else(|| caps.get(2))
                {
                    link_id = normalized_id(part.as_str());
                    label = &link_id;
                }
                action = go("detail", json!({"videoId":normalized_id(label)}));
                if kind == Kind::Article {
                    color = p.ink;
                    weight = 550;
                } else {
                    weight = 400;
                }
            }
            let prefix = &text[start..hit.start()];
            builder.add_text(prefix);
            units += prefix.encode_utf16().count();
            if let Some((url, side)) = image {
                let pad = size * 0.08;
                builder.add_placeholder(&PlaceholderStyle {
                    width: side + 2. * pad,
                    height: side,
                    alignment: PlaceholderAlignment::Middle,
                    ..Default::default()
                });
                inline.push(Inline::Emote(url.to_string(), side));
                units += 1;
            } else {
                let mut span = font(size, leading, weight, color);
                if !matches!(action, Action::None) {
                    span.set_decoration_type(TextDecoration::UNDERLINE);
                    span.set_decoration_color(color);
                }
                builder.push_style(&span).add_text(label).pop();
                let next = units + label.encode_utf16().count();
                if !matches!(action, Action::None) {
                    links.push((units..next, action));
                }
                units = next;
            }
            start = end;
        }
        builder.add_text(&text[start..]);
        let mut para = builder.build();
        para.layout(w.max(1.));
        let inline_grows = inline.iter().any(|Inline::Emote(_, d)| *d > size * leading);
        let height = if text.is_empty() {
            0.
        } else if inline_grows {
            para.height()
        } else {
            para.line_number() as f32 * css_line(size, leading)
        };
        Self {
            body: CopyBlock { para, height },
            links,
            inline,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        self.body.draw(ui, a);
        let para = &self.body.para;
        let top = a.y + (self.body.height - para.height()) * 0.5;
        for (range, action) in &self.links {
            for tb in para.get_rects_for_range(
                range.clone(),
                RectHeightStyle::Tight,
                RectWidthStyle::Tight,
            ) {
                let r = tb.rect;
                ui.hit(
                    a.x + r.left,
                    top + r.top,
                    r.width(),
                    r.height(),
                    action.clone(),
                );
            }
        }
        if self.inline.is_empty() {
            return;
        }
        for (Inline::Emote(url, d), tb) in self.inline.iter().zip(para.get_rects_for_placeholders())
        {
            let r = tb.rect;
            if r.width() <= 0. {
                continue;
            }
            ui.emote_image(
                url,
                a.x + r.center_x() - d / 2.,
                top + r.center_y() - d / 2.,
                *d,
                *d,
                0.,
            );
        }
    }
}

fn clip(v: &Value) -> Card {
    let id = first(v, &["bvid", "id", "videoId"]);
    let mut params = json!({"videoId":id,"authorId":v["authorId"],"tile":v});
    if !s(&v["partId"]).is_empty() {
        params["partId"] = v["partId"].clone();
    }
    Card {
        title: fallback(s(&v["title"]), id).to_owned(),
        meta: s(&v["creator"]).to_owned(),
        cover: first(v, &["coverResourceId", "coverUrl"]).to_owned(),
        badge: duration(n(&v["durationMs"])),
        action: if id.is_empty() {
            Action::None
        } else {
            go("detail", params)
        },
    }
}
fn image_url(image: &Value) -> &str {
    if image.is_string() {
        s(image)
    } else {
        s(&image["url"])
    }
}

/// Keep wrapping, hit geometry and gallery ordering identical across watch,
/// nested threads and social replies. Decoding never changes the row height.
pub(crate) fn comment_pictures(
    ui: &mut Ui<'_>,
    item: &Value,
    x: f32,
    y: f32,
    width: f32,
    before: f32,
) -> f32 {
    const H: f32 = 84.;
    const GAP: f32 = 8.;
    let pics = list(&item["pictures"]);
    let meta = |i: usize| {
        if pics[i].is_object() {
            &pics[i]
        } else {
            &item["pictureMeta"][i]
        }
    };
    let mut gallery = None;
    let (mut dx, mut h) = (0., 0.);
    for (i, pic) in pics.iter().enumerate() {
        let url = image_url(pic);
        if url.is_empty() || width <= 0. {
            continue;
        }
        let [iw, ih] = Photo::new(url, meta(i)).size;
        let ratio = if iw > 0. && ih > 0. {
            (iw / ih).clamp(2. / 3., 16. / 9.)
        } else {
            1.
        };
        let w = (H * ratio).min(width);
        if dx == 0. || dx + w > width {
            h += GAP + H;
            dx = 0.;
        }
        if y + h < before && ui.visible_band(y + h - H, H) {
            let images = gallery.get_or_insert_with(|| pics.iter().enumerate().map(|(j, v)| {
                let m = meta(j);
                json!({"url":image_url(v),"caption":item["memberName"],"width":m["width"],"height":m["height"],"originalUrl":m["originalUrl"]})
            }).collect::<Vec<_>>());
            ui.image_view(
                ImageSpec::new(url, ImageRole::Thumbnail, x + dx, y + h - H, w, H, 12.)
                    .with_backdrop(ui.p.soft),
            );
            ui.hit(x + dx, y + h - H, w, H, image_link(images, i, &Value::Null));
        }
        dx += w + GAP;
    }
    h
}

fn image_link(images: &[Value], selected: usize, dynamic_id: &Value) -> Action {
    let Some(item) = images.get(selected) else {
        return Action::None;
    };
    let url = image_url(item);
    if url.is_empty() {
        return Action::None;
    }
    let mut urls = Vec::new();
    let mut meta = Vec::new();
    let mut index = 0;
    for (i, v) in images.iter().enumerate() {
        let src = image_url(v);
        if src.is_empty() {
            continue;
        }
        if i == selected {
            index = urls.len();
        }
        urls.push(src);
        if v.is_object() {
            meta.push(json!({"caption":v["caption"],"width":v["width"],"height":v["height"],"originalUrl":v["originalUrl"]}));
        } else {
            meta.push(Value::Null);
        }
    }
    let mut params = json!({"url":url,"caption":item["caption"],"images":urls,"index":index});
    if meta.iter().any(Value::is_object) {
        params["imageMeta"] = Value::Array(meta);
    }
    if n(dynamic_id) > 0 {
        params["dynamicId"] = dynamic_id.clone();
    }
    go("image", params)
}

#[derive(Clone, Copy)]
struct Photo<'a> {
    url: &'a str,
    caption: &'a str,
    original: &'a str,
    size: [f32; 2],
}
impl<'a> Photo<'a> {
    fn new(url: &'a str, meta: &'a Value) -> Self {
        Self {
            url,
            caption: s(&meta["caption"]),
            original: s(&meta["originalUrl"]),
            size: [n(&meta["width"]) as f32, n(&meta["height"]) as f32],
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct PhotoControls {
    size: f32,
    arrows: bool,
    loading: String,
    missing: String,
    retry: String,
    links: Vec<PhotoLink>,
    steps: Vec<PhotoStep>,
}
#[derive(Debug, Deserialize)]
struct PhotoLink {
    target: PhotoTarget,
    label: String,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum PhotoTarget {
    Original,
    Post,
}
#[derive(Debug, Deserialize)]
struct PhotoStep {
    direction: PhotoDirection,
    label: String,
    icon: String,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum PhotoDirection {
    Previous,
    Next,
}

struct Lightbox<'a> {
    photos: Vec<Photo<'a>>,
    index: usize,
    dynamic_id: u64,
}
impl<'a> Lightbox<'a> {
    fn new(params: &'a Value) -> Option<Self> {
        let url = s(&params["url"]);
        let mut photos: Vec<_> = list(&params["images"])
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let src = image_url(v);
                if src.is_empty() {
                    return None;
                }
                let meta = if v.is_object() {
                    v
                } else {
                    &params["imageMeta"][i]
                };
                Some(Photo::new(src, meta))
            })
            .collect();
        if photos.is_empty() {
            if url.is_empty() {
                return None;
            }
            photos.push(Photo::new(url, params));
        }
        let index = if params["index"].is_null() {
            photos.iter().position(|p| p.url == url).unwrap_or(0)
        } else {
            n(&params["index"]).min((photos.len() - 1) as u64) as usize
        };
        let photo = &mut photos[index];
        if photo.url == url {
            photo.caption = fallback(photo.caption, s(&params["caption"]));
            photo.original = fallback(photo.original, s(&params["originalUrl"]));
        }
        Some(Self {
            photos,
            index,
            dynamic_id: n(&params["dynamicId"]),
        })
    }
    fn current(&self) -> Photo<'a> {
        self.photos[self.index]
    }
    fn step(&self, delta: isize) -> Action {
        let Some(index) = self.index.checked_add_signed(delta) else {
            return Action::None;
        };
        let Some(photo) = self.photos.get(index) else {
            return Action::None;
        };
        local(
            json!({"kind":"photo","index":index,"url":photo.url,"caption":photo.caption,
            "originalUrl":photo.original}),
        )
    }
    fn links(&self, spec: &PhotoControls) -> Vec<Button> {
        let photo = self.current();
        spec.links
            .iter()
            .filter_map(|link| match link.target {
                PhotoTarget::Original => [photo.original, photo.url]
                    .into_iter()
                    .find(|s| public_link(s).is_some())
                    .map(|url| copy_link(&link.label, url)),
                PhotoTarget::Post if self.dynamic_id != 0 => Some(copy_link(
                    &link.label,
                    &format!("https://t.bilibili.com/{}", self.dynamic_id),
                )),
                PhotoTarget::Post => None,
            })
            .collect()
    }
}

// The shell can use the same bounded actions for arrow keys or a horizontal
// swipe. Changing slides never pushes a route or re-fetches the post.
pub fn image_step(route: &Route, delta: isize) -> Action {
    if route.name != "image" || !matches!(delta, -1 | 1) {
        return Action::None;
    }
    Lightbox::new(&route.params).map_or(Action::None, |gallery| gallery.step(delta))
}
fn dynamic_route(post: &PostControls, v: &Value) -> Action {
    let id = s(&v["id"]);
    if id.is_empty() {
        return Action::None;
    }
    let title = s(&v["title"]);
    let mut params = json!({
        "dynamicId": id,
        "title": title,
        "authorName": v["authorName"],
        "authorMid": v["authorMid"],
        "authorAvatarUrl": v["authorAvatarUrl"],
        "commentCount": v["commentCount"],
        "likeCount": v["likeCount"],
        "liked": v["liked"],
        "forwardCount": v["forwardCount"],
        "commentIdStr": v["commentIdStr"],
        "commentType": v["commentType"],
        "pubTimeLabel": v["pubTimeLabel"],
        "kind": v["kind"],
    });
    let text = s(&v["text"]);
    if !text.is_empty() {
        let preview: String = text.chars().take(240).collect();
        params["previewText"] = json!(preview);
    }
    go(post.dest.0, params)
}

fn post_link(post: &PostControls, v: &Value, link: PostLink) -> Action {
    let video = &v["video"];
    let id = first(video, &["bvid", "id", "videoId"]);
    match link {
        PostLink::Video if video.is_object() => clip(video).action,
        PostLink::Dynamic => dynamic_route(post, v),
        PostLink::VideoComments if !id.is_empty() => go(
            "detail",
            json!({
                "videoId":id,"tab":"comments","watchSide":"comments",
                "watchMobile":"comments","tile":video,"authorId":video["authorId"]
            }),
        ),
        PostLink::TypedComments
            if !s(&v["commentIdStr"]).is_empty() && n(&v["commentType"]) > 0 =>
        {
            go(
                "comments",
                json!({"oidStr":v["commentIdStr"],"replyType":n(&v["commentType"]),"authorMid":v["authorMid"],"commentCount":v["commentCount"]}),
            )
        }
        PostLink::AidComments if n(&video["aid"]) > 0 => {
            go("comments", json!({"aid":video["aid"],"videoId":id}))
        }
        _ => Action::None,
    }
}

struct Attachment {
    card: Card,
    title: CopyBlock,
    meta: CopyBlock,
    live: Option<bool>,
    video: bool,
    nested: bool,
    stacked: bool,
    cw: f32,
    pad: f32,
    gap: f32,
    height: f32,
}
impl Attachment {
    fn new(ui: &Ui<'_>, v: &Value, key: &str, w: f32, nested: bool) -> Self {
        let video = key == "video";
        let stacked = video && ui.w <= 480.;
        let mut live = None;
        let mut meta = Vec::new();
        let card = if video {
            if n(&v["durationMs"]) > 0 {
                meta.push(duration(n(&v["durationMs"])));
            }
            if n(&v["playCount"]) > 0 {
                meta.push(format!("{}播放", count(&v["playCount"], true)));
            }
            if n(&v["danmakuCount"]) > 0 {
                meta.push(format!("{}弹幕", count(&v["danmakuCount"], true)));
            }
            clip(v)
        } else {
            let action = if key == "live" {
                let on = n(&v["liveStatus"]) == 1;
                live = Some(on);
                meta.push(if on { "直播中" } else { "已下播" }.into());
                if !s(&v["areaName"]).is_empty() {
                    meta.push(s(&v["areaName"]).into());
                }
                if on {
                    let watched = s(&v["watchedText"]);
                    if !watched.is_empty() {
                        meta.push(watched.to_owned());
                    } else if n(&v["online"]) > 0 {
                        meta.push(format!("{}人气", count(&v["online"], true)));
                    }
                }
                go("live", json!({"roomId":v["roomId"]}))
            } else {
                meta.push(fallback(s(&v["badge"]), "番剧").into());
                for k in ["playText", "durationText"] {
                    if !s(&v[k]).is_empty() {
                        meta.push(s(&v[k]).into());
                    }
                }
                let ep = n(&v["epId"]);
                let season = n(&v["seasonId"]);
                let id = if ep > 0 {
                    format!("ep{ep}")
                } else {
                    format!("ss{season}")
                };
                if ep == 0 && season == 0 {
                    Action::None
                } else {
                    go(
                        "detail",
                        json!({"videoId":id,"tile":{"title":v["title"],"creator":v["badge"],"coverResourceId":v["coverUrl"]}}),
                    )
                }
            };
            Card {
                title: s(&v["title"]).into(),
                meta: String::new(),
                cover: first(v, &["coverUrl", "coverResourceId"]).into(),
                badge: String::new(),
                action,
            }
        };
        let (pad, gap, cw) = if stacked {
            (11., 8.796875, w - 22.)
        } else if video {
            (11., 13.59375, 216.)
        } else if ui.w <= 360. {
            if nested {
                (8.2, 8., 84.)
            } else {
                (8.2, 8.8, 96.)
            }
        } else if ui.w <= 480. {
            if nested {
                (8.2, 8.8, 96.)
            } else {
                (9., 10.4, 108.)
            }
        } else {
            (10.6, 13.6, if nested { 136. } else { 160. })
        };
        let cw = cw.min(w - 2. * pad).max(1.);
        let tw =
            (w - 2. * pad - if stacked { 0. } else { cw + gap } - if video { 4. } else { 3.2 })
                .max(1.);
        let title = CopyBlock::new(
            ui,
            &card.title,
            tw,
            if video {
                14.08
            } else if ui.w <= 360. {
                13.2
            } else {
                14.
            },
            1.45,
            550,
            ui.p.ink,
            Some(2),
        );
        let meta = CopyBlock::new(
            ui,
            &meta.join(" · "),
            tw - if live.is_some() { 11.6 } else { 0. },
            if video { 12.16 } else { 12. },
            if video { 1.5 } else { 1.4 },
            400,
            ui.p.muted,
            None,
        );
        let text_h = title.height
            + if meta.height > 0. {
                5.59375 + meta.height
            } else {
                0.
            };
        let height = pad * 2.
            + if stacked {
                cw * RATIO + gap + text_h
            } else {
                (cw * RATIO).max(text_h)
            };
        Self {
            card,
            title,
            meta,
            live,
            video,
            nested,
            stacked,
            cw,
            pad,
            gap,
            height,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        let p = ui.p;
        let radius = if self.video { 12. } else { 10. };
        a.fill(
            ui,
            self.height,
            radius,
            if self.nested { p.surface } else { p.soft },
        );
        a.edge(ui, self.height, radius, p.line);
        let inner = a.inset(self.pad, self.pad);
        let ch = self.cw * RATIO;
        let cover = inner.at(
            0.,
            if self.stacked {
                0.
            } else {
                (self.height - 2. * self.pad - ch) / 2.
            },
            self.cw,
        );
        let r = if self.video { 10. } else { 6. };
        let background = surface3(ui);
        if self.card.cover.is_empty() && !self.video {
            cover.fill(ui, ch, r, background);
            ui.icon(
                if self.live.is_some() {
                    "following"
                } else {
                    "live"
                },
                cover.x + self.cw / 2. - 10.8,
                cover.y + ch / 2. - 10.8,
                21.6,
                p.tertiary,
            );
        } else {
            with_image_background(ui, background, |ui| {
                if self.live.is_some() {
                    ui.image(&self.card.cover, cover.x, cover.y, self.cw, ch, r);
                } else {
                    ui.cover(&self.card, cover.x, cover.y, self.cw, ch, r);
                }
            });
        }
        cover.edge(ui, ch, r, p.line.with_a(20));
        let text_h = self.title.height
            + if self.meta.height > 0. {
                5.59375 + self.meta.height
            } else {
                0.
            };
        let mut b = if self.stacked {
            inner.down(ch + self.gap)
        } else {
            inner.at(
                self.cw + self.gap,
                (self.height - 2. * self.pad - text_h) / 2.,
                inner.w - self.cw - self.gap,
            )
        };
        self.title.draw(ui, b);
        b = b.down(self.title.height + 5.59375);
        if let Some(on) = self.live {
            b.at(0., 5.4, 6.)
                .fill(ui, 6., 3., if on { live_color(ui) } else { p.tertiary });
            b = b.at(11.6, 0., b.w - 11.6);
        }
        self.meta.draw(ui, b);
        a.hit(ui, self.height, self.card.action.clone());
    }
}

// Hidden entries have already been excluded by the owner.
pub(crate) fn posts<'a>(page: &'a Page, key: &str) -> Vec<(&'a Value, bool)> {
    list(&page.extra[key])
        .iter()
        .map(|v| (v, v["orig"].is_object()))
        .collect()
}

struct Gallery<'a> {
    images: &'a [Value],
    dynamic_id: &'a Value,
    cols: usize,
    cell: f32,
    height: f32,
}
impl<'a> Gallery<'a> {
    fn new(post: &'a Value, w: f32) -> Self {
        const GAP: f32 = 8.;
        let images = list(&post["images"]);
        let (cols, max) = match images.len() {
            0 | 1 => (1, 384.),
            2 | 4 => (2, 392.),
            _ => (3, 464.),
        };
        let mut cell = ((w.min(max) + GAP) / cols as f32 - GAP).max(1.);
        let mut height = images.len().div_ceil(cols) as f32 * (cell + GAP) - GAP;
        if images.len() == 1 {
            let iw = n(&images[0]["width"]) as f32;
            let ih = n(&images[0]["height"]) as f32;
            let max_w = w.min(max).max(1.);
            let max_h = 336.;
            if iw > 0. && ih > 0. {
                let ratio = (iw / ih).clamp(2. / 3., 16. / 9.);
                let target_w = max_w.min(max_h * ratio);
                cell = target_w.max(120f32.min(max_w));
                height = (cell / ratio).min(max_h);
            } else {
                cell = max_w.min(280.);
                height = (cell * 0.75).min(max_h);
            }
        }
        Self {
            images,
            dynamic_id: &post["id"],
            cols,
            cell,
            height,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        const GAP: f32 = 8.;
        for (i, item) in self.images.iter().enumerate() {
            let step = self.cell + GAP;
            let b = a.at(
                (i % self.cols) as f32 * step,
                (i / self.cols) as f32 * step,
                self.cell,
            );
            let h = if self.cols == 1 {
                self.height
            } else {
                self.cell
            };
            let url = image_url(item);
            if !url.is_empty() {
                ui.image_view(
                    ImageSpec::new(url, ImageRole::Thumbnail, b.x, b.y, b.w, h, 12.)
                        .with_backdrop(ui.p.soft),
                );
            } else {
                b.fill(ui, h, 12., ui.p.soft);
            }
            b.edge(ui, h, 12., ui.p.line.with_a(20));
            b.hit(ui, h, image_link(self.images, i, self.dynamic_id));
        }
    }
}

enum Piece<'a> {
    Paragraph(CopyBlock),
    Body(Rich, bool),
    Link(String, Action, bool),
    Media(Attachment),
    Pictures(Gallery<'a>),
    Quote(Vec<(f32, Piece<'a>)>, f32),
    Author(&'a Value),
    Deleted(&'a str),
}
struct Body<'a> {
    parts: Vec<(f32, Piece<'a>)>,
    h: f32,
    gap: f32,
    expanded: bool,
}
impl<'a> Body<'a> {
    fn push(&mut self, piece: Piece<'a>, height: f32) {
        if self.h > 0. {
            self.h += self.gap;
        }
        self.parts.push((self.h, piece));
        self.h += height;
    }
    fn new(ui: &mut Ui<'_>, v: &'a Value, w: f32, nested: bool, show_orig: bool) -> Self {
        let mut result = Self {
            parts: Vec::new(),
            h: 0.,
            gap: if nested { 8.796875 } else { 11.1875 },
            expanded: false,
        };
        if nested && v["deleted"] == true {
            result.push(
                Piece::Deleted(fallback(s(&v["deletedReason"]), "原动态已失效")),
                28.16,
            );
            return result;
        }
        if nested && !s(&v["authorName"]).is_empty() {
            result.push(Piece::Author(v), 40.);
        }
        let title = s(&v["title"]);
        if !nested && !title.is_empty() && title != s(&v["video"]["title"]) {
            let title = CopyBlock::new(ui, title, w, 15.2, 1.45, 600, ui.p.ink, None);
            let h = title.height;
            result.push(Piece::Paragraph(title), h);
        }
        let full = v["hasFullArticle"] == true;
        if !s(&v["text"]).is_empty() {
            let key = format!("_expanded_{}", s(&v["id"]));
            let expanded = !full && ui.route.params[&key] == true;
            if !nested && expanded {
                result.expanded = true;
            }
            let kind = if nested {
                Kind::Original
            } else {
                Kind::Dynamic
            };
            let body = Rich::layout(ui, v, kind, w, (!nested && !expanded).then_some(6));
            let toggle = body.body.para.did_exceed_max_lines()
                || (expanded && body.body.para.line_number() > 6);
            let h = body.body.height;
            result.push(Piece::Body(body, !nested && expanded), h);
            if !nested
                && !full
                && toggle
                && let Some(plan) = controls(ui)
            {
                result.push(
                    Piece::Link(
                        if expanded {
                            &plan.post.collapse
                        } else {
                            &plan.post.expand
                        }
                        .clone(),
                        local(json!({"kind":"expandPost","id":s(&v["id"]),"open":!expanded})),
                        false,
                    ),
                    if touch(ui) { 44. } else { 36. },
                );
            }
        }
        if !nested
            && full
            && let Some(plan) = controls(ui)
        {
            result.push(
                Piece::Link(plan.post.read.clone(), dynamic_route(&plan.post, v), true),
                if touch(ui) { 44. } else { 40. },
            );
        }
        for key in ["video", "live", "pgc"] {
            if v[key].is_object() {
                if key == "live" && n(&v[key]["roomId"]) == 0 {
                    continue;
                }
                if key == "pgc" && n(&v[key]["epId"]) == 0 && n(&v[key]["seasonId"]) == 0 {
                    continue;
                }
                let media = Attachment::new(ui, &v[key], key, w, nested);
                let h = media.height;
                result.push(Piece::Media(media), h);
            }
        }
        if !list(&v["images"]).is_empty() {
            let photos = Gallery::new(v, w);
            let h = photos.height;
            result.push(Piece::Pictures(photos), h);
        }
        if show_orig && v["kind"] == "forward" && v["orig"].is_object() {
            let orig = Self::new(ui, &v["orig"], w - 34., true, false);
            let h = orig.h + 29.2;
            result.push(Piece::Quote(orig.parts, h), h + 1.6);
        }
        result
    }
    fn draw(ui: &mut Ui<'_>, a: Area, parts: &[(f32, Piece<'_>)]) {
        for (y, part) in parts {
            let b = a.down(*y);
            match part {
                Piece::Paragraph(text) => text.draw(ui, b),
                Piece::Body(body, true) => {
                    crate::components::disclosure(ui, "dynamic.expand", true, |ui| {
                        body.draw(ui, b);
                    });
                }
                Piece::Body(body, false) => body.draw(ui, b),
                Piece::Media(card) => card.draw(ui, b),
                Piece::Pictures(images) => images.draw(ui, b),
                Piece::Link(label, action, full) => {
                    let full = *full;
                    let h = if touch(ui) {
                        44.
                    } else if full {
                        40.
                    } else {
                        36.
                    };
                    let dx = if full { 19.12 } else { 0. };
                    if full {
                        glyph(
                            ui,
                            "article",
                            b.x,
                            b.y + (h - 14.) * 0.5,
                            14.,
                            ui.p.secondary,
                        );
                    }
                    let width = b.at(dx, 0., b.w - dx).line(
                        ui,
                        label,
                        h,
                        if full { 13. } else { 13.12 },
                        false,
                        if full { ui.p.secondary } else { ui.p.muted },
                    );
                    b.at(
                        0.,
                        0.,
                        (width + dx + 10.4).max(if touch(ui) { 44. } else { 0. }),
                    )
                    .hit(ui, h, action.clone());
                }
                Piece::Author(v) => {
                    let width = b.line(
                        ui,
                        &format!("@{}", s(&v["authorName"])),
                        40.,
                        13.12,
                        true,
                        ui.p.ink,
                    );
                    let hh = if touch(ui) { 44. } else { 40. };
                    b.at(
                        0.,
                        (40. - hh) * 0.5,
                        width.max(if touch(ui) { 44. } else { 0. }),
                    )
                    .hit(ui, hh, user_link(ui, &v["authorMid"]));
                }
                Piece::Deleted(text) => {
                    b.line(ui, text, 28.16, 13.44, false, ui.p.muted);
                }
                Piece::Quote(content, h) => {
                    let q = b.down(1.6);
                    q.fill(ui, *h, 12., ui.p.soft);
                    q.edge(ui, *h, 12., ui.p.line);
                    Self::draw(ui, q.inset(17., 14.6), content);
                }
            }
        }
    }
}

fn byline(ui: &mut Ui<'_>, a: Area, v: &Value, article: bool) {
    let p = ui.p;
    let mut time = s(&v["pubTimeLabel"]).to_owned();
    if !article && time.is_empty() {
        time = relative_time(&v["pubTs"]);
    }
    let name = s(&v["authorName"]);
    let (aw, gap, size, ts) = if article {
        (24., 7.2, 12.48, 12.48)
    } else {
        (if ui.w <= MOBILE { 34. } else { 38. }, 11.2, 14.4, 12.16)
    };
    let dx = if article && name.is_empty() {
        0.
    } else {
        aw + gap
    };
    if dx > 0. {
        // Keep a true circle centered vertically inside the 40 dp row instead
        // of stretching the avatar to 34x40 / 38x40.
        let av = a.at(0., (40. - aw) * 0.5, aw);
        let image = s(&v["authorAvatarUrl"]);
        av.avatar(ui, image, name, if article { 11.2 } else { 13.44 });
    }
    let wt = if time.is_empty() {
        0.
    } else {
        inline_width(ui, &format!("· {time}"), ts, false) + 7.2
    };
    let nw = a.at(dx, 0., a.w - dx - wt).line(
        ui,
        name,
        40.,
        size,
        true,
        if article { p.secondary } else { p.ink },
    );
    let hit_h = if touch(ui) { 44. } else { 40. };
    a.at(
        0.,
        (40. - hit_h) * 0.5,
        (dx + nw).max(if touch(ui) { 44. } else { 0. }),
    )
    .hit(ui, hit_h, user_link(ui, &v["authorMid"]));
    if !time.is_empty() {
        let x = dx + nw + 7.2;
        a.at(x, if article { 0. } else { 1. }, a.w - x).line(
            ui,
            &format!("· {time}"),
            40.,
            ts,
            false,
            p.muted,
        );
    }
}
fn footer(ui: &mut Ui<'_>, plan: &Controls, v: &Value, link: PostLink, a: Area, h: f32) {
    let liked = v["liked"] == true;
    let comments = post_link(&plan.post, v, link);
    let inactive = matches!(comments, Action::None);
    let mut left = 0.;
    let actions = [
        (
            "likeCount",
            if liked { "liked" } else { "like" },
            plan.post.label.as_str(),
            plan.like(v),
            true,
        ),
        (
            "commentCount",
            "comment",
            if inactive {
                "0"
            } else {
                plan.post.comment.as_str()
            },
            comments,
            !inactive,
        ),
        // Repost/forward is intentionally display-only (no repost API).
        ("forwardCount", "repost", "0", Action::None, false),
    ];
    for (key, icon, empty, action, interactive) in actions {
        let active = icon == "liked";
        let label = if n(&v[key]) == 0 {
            empty.into()
        } else {
            count(&v[key], true)
        };
        let width = (24.4 + 14.72 + 5.6 + inline_width(ui, &label, 12.8, active)).min(a.w - left);
        if width <= 0. {
            break;
        }
        let b = a.at(left, 0., width);
        if active {
            b.fill(
                ui,
                h,
                h * 0.5,
                ui.p.accent.with_a(if ui.p.dark { 33 } else { 26 }),
            );
        }
        let ink = if active {
            ui.p.ink
        } else if interactive {
            ui.p.muted
        } else {
            ui.p.tertiary
        };
        let icon_color = if active {
            ui.p.accent
        } else if interactive {
            ui.p.muted
        } else {
            ui.p.tertiary
        };
        glyph(
            ui,
            icon,
            b.x + 12.2,
            b.y + (h - 14.72) * 0.5,
            14.72,
            icon_color,
        );
        b.at(32.52, 0., width - 32.52)
            .line(ui, &label, h, 12.8, active, ink);
        if interactive {
            b.hit(ui, h, action);
        }
        left += width + 5.6;
    }
}
fn stream(ui: &mut Ui<'_>, page: &Page, a: Area, entries: &[(&Value, bool)], no_data: &str) -> f32 {
    let a = a.limit(STREAM);
    let mobile = ui.w <= MOBILE;
    if entries.is_empty() {
        crate::components::disclosure(ui, "dynamic.expand", false, |_| {});
        if !ui.loading {
            return empty(ui, a, no_data);
        }
        let pad_x = if mobile { 16. } else { 20. };
        let pad_y = if mobile { 16. } else { 18. };
        let radius = 20.;
        let av = if mobile { 34. } else { 38. };
        let indent = if mobile { 0. } else { 49.1875 };
        let button_h = if mobile { 44. } else { 34. };
        let card_h = pad_y * 2. + 50.390625 + 36. + 11.1875 + 128. + 13.578125 + button_h;
        let mut h = 0.;
        for _ in 0..3 {
            let b = a.down(h);
            b.fill(ui, card_h, radius, ui.p.surface);
            let inside = b.inset(pad_x, pad_y);
            inside
                .at(0., (40. - av) * 0.5, av)
                .fill(ui, av, av * 0.5, ui.p.soft);
            inside
                .at(av + 11.2, 12., 136_f32.min((inside.w - av - 11.2).max(0.)))
                .fill(ui, 15., 6., ui.p.soft);
            let content = inside.at(indent, 50.390625, (inside.w - indent).max(0.));
            skeleton_lines(ui, content, 2);
            content.down(47.2).fill(ui, 128., 12., ui.p.soft);
            let footer_y = 47.2 + 128. + 13.578125;
            for j in 0..3 {
                content
                    .at(j as f32 * 70., footer_y + (button_h - 16.) * 0.5, 52.)
                    .fill(ui, 16., 8., ui.p.soft);
            }
            h += card_h + CARD_GAP;
        }
        return h;
    }
    let mut h = 0.;
    let pad_x = if mobile { 16. } else { 20. };
    let pad_y = if mobile { 16. } else { 18. };
    let button = if touch(ui) { 44. } else { 34. };
    let Some(plan) = controls(ui) else { return 0. };
    let mut any_expanded = false;
    for (&(post, orig), binding) in entries.iter().zip(&page.posts) {
        let b = a.down(h);
        let inside = b.inset(pad_x, pad_y);
        let indent = if mobile { 0. } else { 49.1875 };
        let content = inside.at(indent, 50.390625, inside.w - indent);
        let body = Body::new(ui, post, content.w, false, orig);
        any_expanded |= body.expanded;
        let fy = body.h + if body.h > 0. { 11.1875 } else { 0. } + 2.390625;
        let card_h = pad_y * 2. + 50.390625 + fy + button;
        if ui.visible_band(b.y, card_h) {
            // Standard 20 dp solid card on B1 warm-grey background per UI guidelines.
            b.fill(ui, card_h, 20., ui.p.surface);
            let card_open = post_link(&plan.post, post, binding.card);
            b.hit(ui, card_h, card_open);
            byline(ui, inside, post, false);
            Body::draw(ui, content, &body.parts);
            footer(
                ui,
                &plan,
                post,
                binding.discussion,
                content.down(fy),
                button,
            );
        }
        h += card_h + CARD_GAP;
    }
    if !any_expanded {
        crate::components::disclosure(ui, "dynamic.expand", false, |_| {});
    }
    if page.next.is_some() {
        if ui.appending {
            a.down(h + 10.)
                .center(ui, "加载更多…", 28., 12., false, ui.p.muted);
            h += 48.;
        }
    } else {
        a.down(h + 1. + CARD_GAP + 5.6 + 10.4).center(
            ui,
            "已经到底了",
            18.,
            12.,
            false,
            ui.p.tertiary,
        );
        h += 1. + CARD_GAP + 5.6 + 20.8 + 18.;
    }
    h
}

fn up_strip(ui: &mut Ui<'_>, plan: &Controls, a: Area) -> f32 {
    let Some(state) = ui.following else { return 0. };
    let portal = &state.portal;
    let loading = state.loading && portal.is_null();
    let mut seen = std::collections::HashSet::new();
    let creators: Vec<_> = list(&portal["liveUsers"])
        .iter()
        .filter(|v| n(&v["roomId"]) > 0)
        .map(|v| (v, true))
        .chain(list(&portal["items"]).iter().map(|v| (v, false)))
        .filter(|(v, _)| n(&v["mid"]) > 0 && seen.insert(n(&v["mid"])))
        .collect();
    let account = ui.auth["user"]["id"].clone();
    let mobile = ui.w <= MOBILE;
    let gap = if mobile { 9.59375 } else { 13.59375 };
    let side = if mobile { 44. } else { 48. };
    let name_y = 8.78125 + side + 6.390625;
    let height = name_y + 24.;
    let mut total = 0.;
    ui.hscroll("following.ups", a.x, a.y, a.w, height, |ui| {
        let p = ui.p;
        let mut left = 0.;
        let w = if mobile { 64. } else { 72. };
        let all_action = go(plan.user.0, patch(&plan.all.params, json!({"mid":account})));
        for (v, on) in std::iter::once((&Value::Null, false)).chain(creators) {
            let all = v.is_null();
            let name = if all {
                plan.all.label.as_str()
            } else {
                s(&v["name"])
            };
            let action = if all {
                all_action.clone()
            } else {
                go(plan.user.0, json!({"mid":v["mid"]}))
            };
            let b = Area {
                x: left,
                y: 5.59375,
                w,
            };
            let av = b.at((w - side) / 2., 3.1875, side);
            if all {
                av.fill(ui, side, side / 2., p.soft);
                for k in 0..4 {
                    ui.rect(
                        av.x + side / 2. - 10. + (k % 2) as f32 * 12.,
                        av.y + side / 2. - 10. + (k / 2) as f32 * 12.,
                        8.,
                        8.,
                        2.,
                        p.ink,
                    );
                }
            } else {
                av.avatar(
                    ui,
                    first(v, &["avatarResourceId", "avatarUrl"]),
                    name,
                    14.72,
                );
                if on {
                    av.inset(-2., -2.)
                        .edge(ui, side + 4., side / 2. + 2., p.accent);
                    av.inset(-1., -1.)
                        .edge(ui, side + 2., side / 2. + 1., p.accent);
                    av.edge(ui, side, side / 2., p.bg);
                    av.inset(1., 1.).edge(ui, side - 2., side / 2. - 1., p.bg);
                    let dot = av.at(side - 11., side - 11., 10.);
                    dot.fill(ui, 10., 5., p.bg);
                    dot.inset(2., 2.).fill(ui, 6., 3., live_color(ui));
                } else if v["hasUpdate"] == true {
                    let dot = av.at(side - 9., 1., 8.);
                    dot.fill(ui, 8., 4., p.bg);
                    dot.inset(2., 2.).fill(ui, 4., 2., p.accent);
                }
            }
            b.at(0., name_y - 5.6, w).center(
                ui,
                name,
                15.392,
                11.84,
                false,
                if all || on { p.ink } else { p.muted },
            );
            b.hit(ui, height - 6., action);
            left += w + gap;
        }
        if loading {
            while left < a.w {
                ui.rect(
                    left + (w - side) * 0.5,
                    8.78125,
                    side,
                    side,
                    side * 0.5,
                    p.soft,
                );
                ui.rect(left + (w - 36.) * 0.5, name_y + 4., 36., 8., 4., p.soft);
                left += w + gap;
            }
        }
        total = left - gap + 4.;
        total
    });
    let offset = ui.rail_offset("following.ups", 0., total, a.w);
    rail_fades(ui, a, height, offset, total, "following.ups");
    height
}
const FEED_TABS: [(&str, f32, f32); 3] =
    [("video", 64., 24.), ("all", 88., 52.), ("draw", 64., 24.)];

pub(crate) fn indicator(kind: &str) -> [f32; 2] {
    let mut x = 4.;
    for (key, step, width) in FEED_TABS {
        if kind == key {
            return [x, width];
        }
        x += step;
    }
    [4., 24.]
}

pub fn following_header(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    let a = Area { x, y, w };
    let gap = if ui.w <= MOBILE { 16. } else { 18.390625 };
    let h = up_strip(ui, &plan, a) + gap;
    let extent = FEED_TABS.iter().map(|t| t.1).sum::<f32>();
    let slots = crate::components::row(
        Rect::from_xywh(a.x, a.y + h, extent, 44.),
        FEED_TABS.map(|t| Some(t.1)),
    );
    for (tab, r) in plan.feed_tabs.iter().zip(slots) {
        let item = crate::tabs::TabItem::new(r, tab.active);
        item.label(ui, &tab.label, 16., 6., 0.);
        if tab.active {
            let key = s(&tab.params["feedType"]);
            crate::tabs::underline(
                ui,
                a.x,
                a.y + h + 36.,
                extent,
                indicator(key),
                ui.following.map(|v| &v.transition),
            );
        } else {
            let action = filter(ui.route, tab.params.clone());
            item.hit(ui, || action);
        }
    }
    h + 44.
}

pub fn following_content(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let gap = if ui.w <= MOBILE { 16. } else { 18.390625 };
    let mut h = 0.;
    crate::tabs::body(ui, ui.following.map(|v| &v.transition), |ui| {
        h += following_body(ui, page, Area { x, y, w }, gap);
    });
    h
}

pub(crate) fn login_prompt(ui: &mut Ui<'_>, a: Area, live: bool) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    login_gate(ui, &plan, a, live)
}

fn following_body(ui: &mut Ui<'_>, page: &Page, a: Area, gap: f32) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    let mut h = 0.;
    h += error_blocks(ui, page, a.down(h));
    if page.extra["loginPrompt"] == true {
        let button = Button::new(&plan.login.label, plan.login());
        h += ui.buttons(std::slice::from_ref(&button), a.x, a.y + h, a.w);
        return h;
    }
    let entries = posts(page, "dynamics");
    if plan.stream && (page.extra["dynamics"].is_array() || cards(page).next().is_none()) {
        return h + stream(ui, page, a.down(h), &entries, "关注动态暂时为空");
    }
    let clips: Vec<_> = if page.extra["dynamics"].is_array() {
        entries
            .iter()
            .filter(|(v, _)| v["video"].is_object())
            .map(|(v, _)| {
                let mut item = v["video"].clone();
                item["pubTs"] = v["pubTs"].clone();
                item["dynamicId"] = v["id"].clone();
                clip(&item)
            })
            .collect()
    } else {
        cards(page).cloned().collect()
    };
    let row_gap = if ui.w <= crate::chrome_metrics::NARROW {
        20.
    } else {
        24.
    };
    if clips.is_empty() {
        if ui.loading {
            return h
                + (social_tiles::placeholders(ui, a.x, a.y + h, a.w, 8) - row_gap).max(0.)
                + gap;
        }
        return h + empty(ui, a.down(h), "关注列表暂时没有新的视频投稿");
    }
    h += (social_tiles::grid(ui, &clips, a.x, a.y + h, a.w) - row_gap).max(0.);
    if page.next.is_none() {
        h += gap * 2. + 1. + 24.;
        a.down(h)
            .center(ui, "已浏览全部内容", 18., 12., false, ui.p.muted);
        h += 26.;
    }
    h + gap
}

// SpacePageView keeps the profile and primary tab strip in place when a
// collection is opened. The owner validates the prior projection before reuse.
fn is_self(ui: &Ui<'_>) -> bool {
    let mid = n(&ui.route.params["mid"]);
    mid != 0 && n(&ui.auth["user"]["id"]) == mid
}
fn icon_button(
    ui: &mut Ui<'_>,
    b: Area,
    h: f32,
    label: &str,
    icon: &str,
    primary: bool,
    action: Action,
) {
    let p = ui.p;
    let color = if primary {
        p.on_cta
    } else if icon == "groups" {
        p.secondary
    } else {
        p.ink
    };
    b.fill(ui, h, h / 2., if primary { p.cta } else { p.soft });
    if !primary {
        b.edge(ui, h, h / 2., p.line);
    }
    let size = if icon == "groups" || icon == "queue" {
        15.2
    } else {
        17.6
    };
    let font = if icon == "queue" { 13.12 } else { 14. };
    let width = inline_width(ui, label, font, primary).min((b.w - size - 7.2).max(0.));
    let left = (b.w - size - 7.2 - width) / 2.;
    glyph(ui, icon, b.x + left, b.y + (h - size) / 2., size, color);
    b.at(left + size + 7.2, 0., width)
        .center(ui, label, h, font, primary, color);
    b.hit(ui, h, action);
}
fn bound_button(ui: &mut Ui<'_>, a: Area, h: f32, button: Bound<'_>) {
    let style = button.style;
    icon_button(
        ui,
        a,
        h,
        &style.label,
        &style.icon,
        !style.active,
        button.action,
    );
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
        local(json!({"kind":key,"open":!expanded})),
    );
}
fn profile(
    ui: &mut Ui<'_>,
    plan: &Controls,
    moderation: Option<&Moderation>,
    a: Area,
    v: &Value,
) -> f32 {
    let narrow = ui.w <= 680.;
    let small = ui.w <= MOBILE;
    let coarse = touch(ui);
    let p = ui.p;
    let (px, py, gap) = if narrow {
        (19.390625, 18.59375, 13.59375)
    } else {
        (25., 21., 20.)
    };
    let b = a.inset(px, py);
    if !v.is_object() {
        crate::components::disclosure(ui, "space.bio", false, |_| {});
        if !ui.loading {
            return 0.;
        }
        let side = if small { 52. } else { 64. };
        let own = is_self(ui);
        let actions_h = if narrow { 44. } else { 38. };
        let info_h = 106.;
        let main_h = info_h + if narrow && !own { gap + actions_h } else { 0. };
        let h = py * 2. + main_h;
        a.panel(ui, h, 16.);
        b.at(0., 0., side).fill(ui, side, side * 0.5, p.soft);
        let text_w = (b.w - side - gap - if narrow || own { 0. } else { 116. }).max(0.);
        let tx = side + gap;
        b.at(tx, 2., 160_f32.min(text_w)).fill(ui, 20., 6., p.soft);
        skeleton_lines(ui, b.at(tx, 32., text_w), 2);
        b.at(tx, 84., 188_f32.min(text_w)).fill(ui, 13., 6., p.soft);
        if !own {
            if narrow {
                b.at(0., info_h + gap, b.w)
                    .fill(ui, actions_h, actions_h * 0.5, p.soft);
            } else {
                b.at(b.w - 96., 0., 96.)
                    .fill(ui, actions_h, actions_h * 0.5, p.soft);
            }
        }
        return h;
    }
    let mid = n(&v["mid"]);
    let moderation = moderation.filter(|_| mid != 0 && mid == n(&ui.route.params["mid"]));
    let mut button = plan.bind(ui, &plan.profile, v);
    // A reused profile must still belong to this route.
    if n(&v["mid"]) != n(&ui.route.params["mid"]) {
        button = None;
    }
    let active = button.as_ref().is_some_and(|b| b.style.active);
    let group = button.as_mut().and_then(|b| b.group.take());
    let own = button.is_none();

    let side = if small { 52. } else { 64. };
    let follow_w = if active { 102.375 } else { 88.375 };
    let group_w = if group.is_some() { 76.4 + 8. } else { 0. };
    let actions_w = if own {
        0.
    } else if narrow {
        b.w
    } else {
        follow_w + group_w
    };
    let text_w = b.w - side - gap - if narrow || own { 0. } else { actions_w + gap };
    let text = b.at(side + gap, 0., text_w);
    let name = CopyBlock::new(ui, s(&v["name"]), text.w, 20., 1.3, 650, p.ink, None);
    let expanded = ui.route.params["_bio"] == true;
    let sign = CopyBlock::new(
        ui,
        s(&v["sign"]),
        text.w,
        13.44,
        1.55,
        400,
        p.muted,
        (!expanded).then_some(3),
    );
    let show_toggle = expanded || sign.para.did_exceed_max_lines();
    let off = name.height
        + if sign.height > 0. {
            4.796875 + sign.height + if show_toggle { 32. } else { 0. }
        } else {
            0.
        };
    let stat_y = off + 6.390625;
    let stat_h = if coarse { 28. } else { 19.1875 };
    let col_gap = if ui.w <= 420. {
        10.390625
    } else if ui.w <= 480. {
        8.
    } else {
        7.1875
    };
    let row_gap = if ui.w <= 480. {
        4.
    } else if coarse {
        12.
    } else {
        7.1875
    };
    let dot = if ui.w <= 420. {
        0.
    } else {
        inline_width(ui, "·", 12.8, false) + col_gap
    };
    let mut stats = Vec::new();
    let (mut left, mut top) = (0., stat_y);
    for stat in &plan.stats {
        let (label, key, tab) = (stat.label.as_str(), stat.key.as_str(), stat.tab.as_str());
        let val = count(&v[key], false);
        let lw = inline_width(ui, label, 12.8, false);
        let vx = lw
            + if !coarse && tab.is_empty() {
                inline_width(ui, " ", 12.8, false)
            } else {
                4.
            };
        let val_w = inline_width(ui, &val, 12.8, true);
        let width = vx + val_w;
        if left > 0. && left + dot + width > text.w + 0.1 {
            left = 0.;
            top += stat_h + row_gap;
        }
        let separator = left > 0. && dot > 0.;
        if separator {
            left += dot;
        }
        stats.push((text.at(left, top, width), separator, label, vx, val, tab));
        left += width + col_gap;
    }
    let info_h = (top + stat_h).max(side);
    let actions_h = if narrow { 44. } else { 38. };
    let main_h = info_h + if narrow && !own { gap + actions_h } else { 0. };
    let blocked_h = if matches!(moderation, Some(Moderation::Unblock { .. })) {
        15.2 + 14.6 + if small { 76. } else { 36. }
    } else {
        0.
    };
    let h = py * 2. + main_h + blocked_h;
    a.panel(ui, h, 16.);
    let av = b.at(0., 0., side);
    av.avatar(ui, first(v, &["avatarResourceId", "avatarUrl"]), "", 14.);
    if let Some(Moderation::Block { label, confirm }) = moderation {
        let action = Action::Run("blocklist.addUp", json!({"mid":mid,"name":v["name"]}));
        av.hit(
            ui,
            side,
            Action::Menu(vec![Button::new(
                label,
                Action::Confirm(confirm.clone(), Box::new(action)),
            )]),
        );
    }
    name.draw(ui, text);
    let sign_area = text.down(name.height + 4.796875);
    if expanded {
        crate::components::disclosure(ui, "space.bio", true, |ui| {
            sign.draw(ui, sign_area);
        });
    } else {
        crate::components::disclosure(ui, "space.bio", false, |_| {});
        sign.draw(ui, sign_area);
    }
    if show_toggle {
        toggle(ui, text.down(off - 28.), "bio", expanded);
    }
    for (b, sep, label, vx, value, tab) in stats {
        if sep {
            b.at(-dot, 0., dot - col_gap)
                .center(ui, "·", stat_h, 12.8, false, p.muted);
        }
        b.line(ui, label, stat_h, 12.8, false, p.muted);
        b.at(vx, 0., b.w - vx).center(
            ui,
            &value,
            stat_h,
            12.8,
            true,
            if tab.is_empty() { p.secondary } else { p.ink },
        );
        if !tab.is_empty() {
            let hit_w = if coarse { b.w.max(44.) } else { b.w + 11.2 };
            let hit_h = if coarse { 44. } else { stat_h + 4. };
            b.at((b.w - hit_w) * 0.5, (stat_h - hit_h) * 0.5, hit_w)
                .hit(
                    ui,
                    hit_h,
                    go(plan.user.0, json!({"mid":v["mid"],"tab":tab})),
                );
        }
    }
    if let Some(button) = button {
        let row = b.at(
            b.w - actions_w,
            if narrow { info_h + gap } else { 0. },
            actions_w,
        );
        bound_button(ui, row.at(0., 0., row.w - group_w), actions_h, button);
        if let Some((label, action)) = group {
            icon_button(
                ui,
                row.at(row.w - 76.4, 0., 76.4),
                actions_h,
                label,
                "groups",
                false,
                action,
            );
        }
    }
    if let Some(Moderation::Unblock { label, message }) = moderation {
        let banner = b.down(main_h + 15.2);
        banner.fill(ui, 1., 0., p.line);
        banner.down(14.6).line(
            ui,
            message,
            if small { 20. } else { 36. },
            13.12,
            false,
            p.muted,
        );
        banner
            .at(
                if small { 0. } else { b.w - 76. },
                if small { 46.6 } else { 14.6 },
                76.,
            )
            .action(
                ui,
                label,
                if small { 44. } else { 36. },
                false,
                Action::Run("blocklist.removeUp", json!({"mid":mid})),
            );
    }
    h
}
pub(crate) fn profile_header(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    moderation: Option<&Moderation>,
) -> f32 {
    let Some(plan) = controls(ui) else { return 0. };
    let mut h = 0.;
    let data = &page.extra["profile"];
    let ph = profile(ui, &plan, moderation, a.down(h), data);
    if ph > 0. {
        h += ph + 20.;
    }
    h
}
pub(crate) fn profile_tabs(ui: &mut Ui<'_>, a: Area) -> f32 {
    let Some(plan) = controls(ui) else { return 0. };
    let items: Vec<_> = plan
        .space_tabs
        .iter()
        .map(|tab| {
            let params = patch(&tab.params, json!({"mid":ui.route.params["mid"]}));
            Button::new(
                tab.label.as_str(),
                Action::Replace(Route::new(plan.user.0, params)),
            )
            .active(tab.active)
        })
        .collect();
    let tab_h = if touch(ui) { 44. } else { 36. };
    pill_strip_buttons(ui, a, "space.tabs", tab_h, 13., &items) + 20.
}
fn search_field(ui: &mut Ui<'_>, a: Area, relation: bool, hint: &str, label: &str) -> f32 {
    let p = ui.p;
    let coarse = touch(ui);
    let h = if coarse { 44. } else { 38. };
    let radius = if relation { 10. } else { h * 0.5 };
    let keyword = s(&ui.route.params["keyword"]);
    a.fill(ui, h, radius, p.soft);
    a.edge(ui, h, radius, p.line);
    ui.icon(
        "search",
        a.x + if relation { 13. } else { 14.59375 },
        a.y + (h - 14.72) / 2.,
        14.72,
        p.muted,
    );
    let x = if relation { 35.4 } else { 39.703125 };
    a.at(x, 0., a.w - x - 44.).line(
        ui,
        fallback(keyword, hint),
        h,
        13.12,
        false,
        if keyword.is_empty() {
            p.tertiary
        } else {
            p.ink
        },
    );
    a.hit(
        ui,
        h,
        input(
            label,
            keyword,
            filter(ui.route, json!({"keyword":"$input"})),
        ),
    );
    if !keyword.is_empty() {
        let clear = if coarse { 44. } else { 32. };
        ui.icon(
            "close",
            a.x + a.w - clear * 0.5 - 8.,
            a.y + h / 2. - 8.,
            16.,
            p.muted,
        );
        a.at(a.w - clear, (h - clear) * 0.5, clear).hit(
            ui,
            clear,
            filter(ui.route, json!({"keyword":null})),
        );
    }
    h
}
fn privacy(ui: &mut Ui<'_>, a: Area, label: &str, hint: &str) -> f32 {
    let b = a.down(24.).limit(384.);
    b.panel(ui, 144., 16.);
    glyph(ui, "lock", b.x + b.w / 2. - 11., b.y + 33., 22., ui.p.muted);
    b.down(64.6)
        .center(ui, label, 21., 14., false, ui.p.secondary);
    b.down(92.8)
        .center(ui, hint, 18.1, 12.48, false, ui.p.muted);
    192.
}
fn space_end(ui: &mut Ui<'_>, a: Area, label: &str, gap: f32) -> f32 {
    let offset = 2. * gap + 1. + 20.;
    a.down(offset)
        .center(ui, label, 18., 12., false, ui.p.muted);
    offset + 26.
}
fn folders(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    fav: bool,
    message: &str,
    pending: bool,
    footer: &str,
) -> f32 {
    let items = list(&page.extra["items"]);
    if items.is_empty() {
        if pending {
            return folder_skeleton(ui, a, 4);
        }
        return empty(ui, a, message);
    }
    let p = ui.p;
    let mobile = ui.w <= MOBILE;
    let (cols, cell) = grid_layout(ui.w, a.w, 244., 18.);
    let mut h = 0.;
    for row in items.chunks(cols) {
        let mut row_h = 0_f32;
        for (i, folder) in row.iter().enumerate() {
            let b = a.at(i as f32 * (cell + 18.), h, cell);
            let tiny = fav && ui.w <= 360.;
            let cw = if mobile {
                if tiny { 104. } else { 120. }
            } else {
                cell
            };
            let ch = cw * RATIO;
            let photo = b.at(0., 0., cw);
            let url = first(folder, &["coverResourceId", "coverUrl"]);
            photo.photo(ui, url, ch, if mobile && fav { 10. } else { 12. });
            if fav && url.is_empty() {
                ui.icon(
                    "favorites",
                    b.x + (cw - 24.) / 2.,
                    b.y + (ch - 24.) / 2.,
                    24.,
                    p.tertiary,
                );
            } else if !fav {
                let badge = format!("共 {} 集", n(&folder["total"]));
                let bw = inline_width(ui, &badge, 11.2, false) + 14.4;
                let tag = photo.at(cw - 7.2 - bw, ch - 7.2 - 19.36, bw);
                tag.fill(ui, 19.36, 6., Color::from_argb(199, 14, 15, 18));
                tag.center(ui, &badge, 19.36, 11.2, false, Color::WHITE);
            }
            let dx = cw + if tiny { 10.4 } else { 12. };
            let copy = if mobile {
                b.at(dx, 0., cell - dx)
            } else {
                b.down(ch + 9.6)
            };
            let title = CopyBlock::new(
                ui,
                s(&folder["title"]),
                copy.w,
                if fav { 14. } else { 14.08 },
                1.45,
                550,
                p.ink,
                Some(2),
            );
            title.draw(ui, copy);
            let sub = if fav {
                format!("共 {} 个视频", n(&folder["mediaCount"]))
            } else if n(&folder["updatedAt"]) > 0 {
                date(&folder["updatedAt"], "更新于 %Y-%m")
            } else if folder["kind"] == "season" {
                "合集".into()
            } else {
                "视频列表".into()
            };
            let fs = if fav { 12.48 } else { 12.16 };
            copy.down(title.height + 3.52)
                .line(ui, &sub, fs * 1.5, fs, false, p.muted);
            let height = ch.max(copy.y - b.y + title.height + 3.52 + fs * 1.5);
            let action = if fav {
                go(
                    "favorites",
                    json!({"tab":"cloud","folderId":folder["id"],"readOnly":true}),
                )
            } else {
                go(
                    "collection",
                    json!({"id":folder["id"],"kind":folder["kind"],"mid":ui.route.params["mid"]}),
                )
            };
            b.hit(ui, height, action);
            row_h = row_h.max(height);
        }
        h += row_h + if mobile { 16. } else { 24. };
    }
    h -= if mobile { 16. } else { 24. };
    if !footer.is_empty() {
        h += space_end(ui, a.down(h), footer, if fav { 16. } else { 18. });
    }
    h + 16.
}
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub(crate) enum NoticeField {
    Profile,
    Feed,
}

fn notice(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    field: NoticeField,
    title: &str,
    retry: &str,
) -> f32 {
    let key = match field {
        NoticeField::Profile => "profileError",
        NoticeField::Feed => "feedError",
    };
    let Some(message) = page.extra[key].as_str() else {
        return 0.;
    };
    ui.action_row(
        title,
        message,
        "",
        &Action::Refresh,
        &[Button::new(retry, Action::Refresh)],
        a.x,
        a.y,
        a.w,
    )
}
fn tab_content(ui: &mut Ui<'_>, draw: impl FnOnce(&mut Ui<'_>) -> f32) -> f32 {
    let mut h = 0.;
    crate::tabs::route_body(ui, "space.tabs", |ui| h = draw(ui));
    h
}
pub(crate) fn profile_notice(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    field: NoticeField,
    title: &str,
    retry: &str,
) -> f32 {
    let draw = |ui: &mut Ui<'_>| notice(ui, page, a, field, title, retry);
    match field {
        NoticeField::Profile => draw(ui),
        NoticeField::Feed => tab_content(ui, draw),
    }
}
pub(crate) fn profile_login(ui: &mut Ui<'_>, a: Area) -> f32 {
    let Some(plan) = controls(ui) else { return 0. };
    tab_content(ui, |ui| {
        a.limit(76.)
            .action(ui, &plan.login.label, 44., true, plan.login());
        56.
    })
}
pub(crate) fn profile_order(ui: &mut Ui<'_>, a: Area, placeholder: &str, label: &str) -> f32 {
    let Some(plan) = controls(ui) else { return 0. };
    tab_content(ui, |ui| {
        let mut h = 0.;
        let mobile = ui.w <= MOBILE;
        let orders: Vec<_> = plan
            .orders
            .iter()
            .map(|tab| {
                Button::new(tab.label.as_str(), filter(ui.route, tab.params.clone()))
                    .active(tab.active)
            })
            .collect();
        let th = if touch(ui) { 44. } else { 36. };
        pill_strip_buttons(
            ui,
            a.at(
                0.,
                h,
                if mobile {
                    a.w
                } else {
                    (a.w - 292.).max(257.25)
                },
            ),
            "space.order",
            th,
            13.,
            &orders,
        );
        if mobile {
            h += th + 9.59375;
            h += search_field(ui, a.down(h), false, placeholder, label);
        } else {
            let fh = if touch(ui) { 44. } else { 38. };
            search_field(
                ui,
                a.at(a.w - 280., h + (th - fh) / 2., 280.),
                false,
                placeholder,
                label,
            );
            h += th.max(fh);
        }

        h + 18.
    })
}
pub(crate) fn profile_privacy(ui: &mut Ui<'_>, a: Area, title: &str, hint: &str) -> f32 {
    tab_content(ui, |ui| privacy(ui, a, title, hint))
}
pub(crate) fn profile_posts(ui: &mut Ui<'_>, page: &Page, a: Area, message: &str) -> f32 {
    tab_content(ui, |ui| stream(ui, page, a, &posts(page, "items"), message))
}
pub(crate) fn profile_folders(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    favorites: bool,
    message: &str,
    pending: bool,
    footer: &str,
) -> f32 {
    tab_content(ui, |ui| {
        folders(ui, page, a, favorites, message, pending, footer)
    })
}
pub(crate) fn profile_clips(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    order: bool,
    placeholders: usize,
    message: &str,
    footer: &str,
    gap: f32,
) -> f32 {
    tab_content(ui, |ui| {
        let draw = |ui: &mut Ui<'_>| {
            let clips: Vec<_> = cards(page).cloned().collect();
            let row_gap = if ui.w <= crate::chrome_metrics::NARROW {
                20.
            } else {
                24.
            };
            if clips.is_empty() {
                return if placeholders > 0 {
                    (social_tiles::placeholders(ui, a.x, a.y, a.w, placeholders) - row_gap).max(0.)
                        + 18.
                } else {
                    empty(ui, a, message)
                };
            }
            let mut h = (social_tiles::grid(ui, &clips, a.x, a.y, a.w) - row_gap).max(0.);
            if !footer.is_empty() {
                h += space_end(ui, a.down(h), footer, gap);
            }
            h + 18.
        };
        if !order {
            return draw(ui);
        }
        let mut h = 0.;
        crate::tabs::route_body(ui, "space.order", |ui| h = draw(ui));
        h
    })
}

pub(crate) fn relations(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let Some(plan) = controls(ui) else {
        return 0.;
    };
    let copy = &plan.relation_copy;
    let following = plan.relation_search;
    let profile = &page.extra["profile"];
    let p = ui.p;
    let coarse = touch(ui);
    let labels = plan.relation_tabs.each_ref().map(|t| {
        let counter = &profile[t.counter.as_deref().unwrap_or_default()];
        if counter.is_null() {
            t.label.clone()
        } else {
            format!("{} {}", t.label, count(counter, false))
        }
    });
    let seg_entries: Vec<_> = plan
        .relation_tabs
        .iter()
        .zip(&labels)
        .map(|(t, label)| {
            crate::tabs::Entry::new(label, t.active, filter(ui.route, t.params.clone()))
        })
        .collect();
    let seg_h = if coarse { 44. } else { 38. };
    let mut h = crate::tabs::segmented(
        ui,
        "space.relations",
        a.x,
        a.y,
        a.w,
        seg_h,
        &seg_entries,
        13.,
    );
    if following {
        h += 10.;
        h += search_field(ui, a.down(h), true, &copy.placeholder, &copy.label);
        if let Some(label) = plan.manage.as_deref() {
            let size = 44.;
            h += 10.;
            let action = Action::Go(Route::root(plan.group.0));
            let bw = (inline_width(ui, label, 13., false) + 14.4 + 28.).max(96.);
            let b = a.at(a.w - bw, h, bw);
            crate::components::pill(
                ui,
                Rect::from_xywh(b.x, b.y, bw, size),
                p.soft,
                Some(p.line),
            );
            glyph(
                ui,
                "groups",
                b.x + 12.,
                b.y + (size - 14.4) * 0.5,
                14.4,
                p.secondary,
            );
            b.at(32., 0., bw - 42.)
                .center(ui, label, size, 13., false, p.ink);
            b.hit(ui, size, action);
            h += size;
        }
    }
    a.down(h + 12.).fill(ui, 1., 0., p.line);
    h += 17.;
    crate::tabs::route_body(ui, "space.relations", |ui| {
        h += error_blocks(ui, page, a.down(h));
        h += notice(
            ui,
            page,
            a.down(h),
            NoticeField::Profile,
            &copy.profile_error,
            &copy.retry,
        );
        h += notice(
            ui,
            page,
            a.down(h),
            NoticeField::Feed,
            &copy.feed_error,
            &copy.retry,
        );
        if page.extra["privacyHidden"] == true {
            h += privacy(ui, a.down(h), &copy.hidden, &copy.hint);
            return;
        }
        let tiny = ui.w <= 420.;
        let (px, py, side, gap): (f32, f32, f32, f32) = if tiny {
            (3.2, 9.6, 36., 8.)
        } else {
            (6.4, 10.4, 40., 11.2)
        };
        let bh = if coarse { 44. } else { 34. };
        let gs = if coarse { 44. } else { 34. };
        let row_h = side.max(bh).max(37.34);
        let users = list(&page.extra["items"]);
        if users.is_empty() {
            if !ui.loading {
                if !page.extra["items"].is_array() {
                    return;
                }
                let keyword = s(&ui.route.params["keyword"]);
                let msg = if !keyword.is_empty() {
                    copy.empty_query.replace("{keyword}", keyword)
                } else {
                    copy.empty.clone()
                };
                h += empty(ui, a.down(h), &msg);
                return;
            }
            let own_followings = plan.manage.is_some();
            let btn_w = if tiny { 64. } else { 72. };
            let actions_w = btn_w + if own_followings { gs + 6. } else { 0. };
            for i in 0..5 {
                let b = a.inset(px, h + py);
                b.at(0., (row_h - side) * 0.5, side)
                    .fill(ui, side, side * 0.5, p.soft);
                let text_w = (b.w - side - gap - actions_w - 10.).max(0.);
                let copy_y = (row_h - 34.) * 0.5;
                b.at(side + gap, copy_y, text_w * 0.52)
                    .fill(ui, 13.5, 6., p.soft);
                b.at(side + gap, copy_y + 20., text_w * 0.84)
                    .fill(ui, 11.5, 5.5, p.soft);
                b.at(b.w - actions_w, (row_h - bh) * 0.5, btn_w)
                    .fill(ui, bh, bh * 0.5, p.soft);
                if own_followings {
                    b.at(b.w - gs, (row_h - gs) * 0.5, gs)
                        .fill(ui, gs, gs * 0.5, p.soft);
                }
                h += py * 2. + row_h + 1.;
                if i < 4 {
                    a.down(h - 1.).fill(ui, 1., 0., p.line);
                }
            }
            return;
        }
        for (i, u) in users.iter().enumerate() {
            let button = plan.bind(ui, &plan.relations, u);
            let show = button.is_some();
            let label = button.as_ref().map_or("", |b| b.style.label.as_str());
            let group = button.as_ref().is_some_and(|b| b.group.is_some());
            let bw = (inline_width(ui, label, 12., true) + if tiny { 19.6 } else { 26. })
                .max(if coarse { 52. } else { 0. });
            let group_slot = if group { gs + 4.8 } else { 0. };
            let b = a.inset(px, h + py);
            let identity = b.at(
                0.,
                0.,
                (b.w - if show { bw + 10.4 + group_slot } else { 0. }).max(0.),
            );
            identity.at(0., (row_h - side) * 0.5, side).avatar(
                ui,
                first(u, &["avatarResourceId", "avatarUrl"]),
                s(&u["name"]),
                14.,
            );
            let sign = s(&u["sign"]);
            let copy = identity.at(
                side + gap,
                (row_h - if sign.is_empty() { 18.9 } else { 37.34 }) / 2.,
                (identity.w - side - gap).max(0.),
            );
            copy.line(ui, s(&u["name"]), 18.9, 14., true, p.ink);
            copy.down(21.14).line(ui, sign, 16.2, 12., false, p.muted);
            identity.hit(ui, row_h, plan.user(&u["mid"]));
            if let Some(button) = button {
                let active = button.style.active;
                let right = b.at(b.w - bw - group_slot, (row_h - bh) / 2., bw);
                right.fill(ui, bh, bh / 2., if active { p.soft } else { p.cta });
                if active {
                    right.edge(ui, bh, bh / 2., p.line);
                }
                right.center(
                    ui,
                    label,
                    bh,
                    12.,
                    true,
                    if active { p.secondary } else { p.on_cta },
                );
                right.hit(ui, bh, button.action);
                if let Some((_, action)) = button.group {
                    let btn = b.at(b.w - gs, (row_h - gs) / 2., gs);
                    btn.fill(ui, gs, gs * 0.5, p.soft);
                    btn.edge(ui, gs, gs * 0.5, p.line);
                    glyph(
                        ui,
                        "groups",
                        btn.x + (gs - 14.4) * 0.5,
                        btn.y + (gs - 14.4) * 0.5,
                        14.4,
                        p.secondary,
                    );
                    btn.hit(ui, gs, action);
                }
            }
            h += py * 2. + row_h + 1.;
            if i + 1 < users.len() {
                a.down(h - 1.).fill(ui, 1., 0., p.line);
            }
        }
        let limited = page.extra["limitedByPrivacy"] == true;
        if limited || page.next.is_none() {
            a.down(h + 15.4).center(
                ui,
                if limited { &copy.limited } else { &copy.end },
                17.4,
                12.,
                false,
                p.tertiary,
            );
            h += 39.2;
        }
    });
    h
}

fn queue_item(card: &Card) -> Option<Value> {
    let Action::Go(route) = &card.action else {
        return None;
    };
    let v = &route.params["tile"];
    Some(
        json!({"videoId":route.params["videoId"],"partId":s(&route.params["partId"]),"title":card.title,"coverId":card.cover,
        "authorName":v["creator"],"authorId":v["authorId"],"durationMs":n(&v["durationMs"])}),
    )
}
pub(crate) fn collection_videos(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let mut h = 0.;
    let small = ui.w <= MOBILE;
    let p = ui.p;
    let back = a.at(0., h, 122.32);
    let bh = if small { 44. } else { 36. };
    back.fill(ui, bh, bh / 2., p.surface);
    back.edge(ui, bh, bh / 2., p.line);
    ui.icon(
        "back",
        back.x + 9.,
        back.y + (bh - 15.2) / 2.,
        15.2,
        p.muted,
    );
    back.at(30.6, 0., 82.)
        .line(ui, "返回合集列表", bh, 13.12, false, p.muted);
    back.hit(ui, bh, Action::Back);
    h += bh + 16.;
    let folder = &page.extra["folder"];
    let episodes: Vec<_> = cards(page).collect();
    let total = n(&page.extra["total"])
        .max(n(&folder["total"]))
        .max(episodes.len() as u64);
    let caption = format!("共 {total} 集");
    let title = fallback(s(&folder["title"]), &page.title);
    let desc = s(&folder["description"]);
    let queue_enabled = ui.scene.preferences.queue;
    let action_h = if small { 44. } else { 38. };
    let button_w = 114.8;
    let actions_w = if queue_enabled {
        button_w + 8.8 + 103.6
    } else {
        button_w
    };
    let stacked = small || a.w < 42. + 224. + 20. + actions_w;
    let tw = a.w - 42. - if stacked { 0. } else { actions_w + 20. };
    let heading = CopyBlock::new(ui, title, tw, 16.8, 1.35, 600, p.ink, None);
    let copy = CopyBlock::new(ui, desc, tw, 13.12, 1.5, 400, p.muted, None);
    let meta_h = heading.height
        + 4.8
        + 18.72
        + if desc.is_empty() {
            0.
        } else {
            copy.height + 4.8
        };
    let head_h = 38.8
        + if stacked {
            meta_h + 13.6 + action_h
        } else {
            meta_h.max(action_h)
        };
    a.down(h).panel(ui, head_h, 16.);
    let b = a.inset(21., h + 19.4);
    heading.draw(ui, b);
    b.down(heading.height + 4.8)
        .line(ui, &caption, 18.72, 12.48, false, p.muted);
    copy.draw(ui, b.down(heading.height + 28.32));
    let actions = if stacked {
        b.down(meta_h + 13.6)
    } else {
        b.at(b.w - actions_w, (meta_h - action_h) * 0.5, actions_w)
    };
    let queue: Vec<_> = episodes
        .iter()
        .filter_map(|card| queue_item(card))
        .collect();
    let payload = json!({"items":queue});
    let queue_action = |name| {
        if queue.is_empty() {
            Action::None
        } else {
            Action::Run(name, payload.clone())
        }
    };
    icon_button(
        ui,
        actions.at(0., 0., button_w),
        action_h,
        "播放全部",
        "play",
        true,
        queue_action("ui.playAll"),
    );
    if queue_enabled {
        icon_button(
            ui,
            actions.at(button_w + 8.8, 0., 103.6),
            action_h,
            "加入队列",
            "queue",
            false,
            queue_action("ui.enqueueAll"),
        );
    }
    h += head_h + 16.;
    if episodes.is_empty() {
        if ui.loading {
            let (pad_x, _pad_y) = if small { (12., 9.6) } else { (16., 10.4) };
            let (num, cw, ch, gap): (f32, f32, f32, f32) = if ui.w <= 420. {
                (22.4, 72., 40., 8.)
            } else {
                (28., 88., 50., 12.)
            };
            let row_h = 68.;
            let count = 5;
            let list_h = 1. + count as f32 * (row_h + 1.);
            let body = a.down(h);
            body.panel(ui, list_h, 16.);
            for i in 0..count {
                let top = 1. + i as f32 * (row_h + 1.);
                if i != 0 {
                    body.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = body.inset(pad_x + 1., top);
                row.at(0., (row_h - 12.) * 0.5, num)
                    .fill(ui, 12., 4., p.soft);
                row.at(num + gap, (row_h - ch) * 0.5, cw)
                    .fill(ui, ch, 10., p.soft);
                let tw = (row.w - num - cw - 3. * gap - 44.).max(0.);
                let tx = num + cw + 2. * gap;
                row.at(tx, (row_h - 32.) * 0.5, tw * 0.85)
                    .fill(ui, 13., 6., p.soft);
                row.at(tx, (row_h - 32.) * 0.5 + 20., tw * 0.45)
                    .fill(ui, 11.5, 5.5, p.soft);
                row.at(row.w - 38., (row_h - 12.) * 0.5, 38.)
                    .fill(ui, 12., 6., p.soft);
            }
            return h + list_h + 16.;
        }
        return h + empty(ui, a.down(h), "该合集暂无公开剧集");
    }
    let (pad_x, pad_y) = if small { (12., 9.6) } else { (16., 10.4) };
    let (num, cw, ch, gap): (f32, f32, f32, f32) = if ui.w <= 420. {
        (22.4, 72., 40., 8.)
    } else {
        (28., 88., 50., 12.)
    };
    let mut layout = Vec::with_capacity(episodes.len());
    let mut list_h = 1.;
    for card in &episodes {
        let dw = inline_width(ui, &card.badge, 12.16, false);
        let tw = a.w - 2. * (1. + pad_x) - num - cw - 3. * gap - dw;
        let title = CopyBlock::new(ui, &card.title, tw, 13.76, 1.4, 550, p.ink, Some(2));
        let play = match &card.action {
            Action::Go(r) if !r.params["tile"]["playCount"].is_null() => {
                format!("{}播放", count(&r.params["tile"]["playCount"], false))
            }
            _ => String::new(),
        };
        let copy_h = title.height + if play.is_empty() { 0. } else { 20.96 };
        let height = (2. * pad_y + ch.max(copy_h)).max(64.);
        layout.push((list_h, height, copy_h, dw, title, play));
        list_h += height + 1.;
    }
    let body = a.down(h);
    body.panel(ui, list_h, 16.);
    for (i, (top, rh, copy_h, dw, title, play)) in layout.into_iter().enumerate() {
        let card = episodes[i];
        let row = body.inset(pad_x + 1., top);
        if i != 0 {
            body.inset(1., top - 1.).fill(ui, 1., 0., p.line);
        }
        row.at(0., 0., num)
            .center(ui, &format!("{:02}", i + 1), rh, 12.48, false, p.muted);
        let cover = row.at(num + gap, (rh - ch) / 2., cw);
        cover.fill(ui, ch, 10., p.soft);
        ui.cover(card, cover.x, cover.y, cw, ch, 10.);
        cover.edge(ui, ch, 10., p.line.with_a(20));
        let text = row.at(
            num + cw + 2. * gap,
            (rh - copy_h) / 2.,
            row.w - num - cw - 3. * gap - dw,
        );
        title.draw(ui, text);
        text.down(title.height + 3.2)
            .line(ui, &play, 17.76, 11.84, false, p.muted);
        row.at(row.w - dw, 0., dw)
            .center(ui, &card.badge, rh, 12.16, false, p.muted);
        body.down(top).hit(ui, rh, card.action.clone());
    }
    h += list_h;
    if page.next.is_none() {
        h += space_end(ui, a.down(h), &caption, 16.);
    }
    h + 16.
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
        // Reserve area rail height while loading so rooms below never jump.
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
            filter(ui.route, json!({"parentAreaId":null,"areaId":null})),
        )
        .active(strip.all_parents),
    ];
    for (index, v) in choices.iter().enumerate() {
        if n(&v["id"]) > 0 && !s(&v["name"]).is_empty() {
            parents.push(
                Button::new(
                    s(&v["name"]),
                    filter(ui.route, json!({"parentAreaId":v["id"],"areaId":null})),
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
            Button::new(&strip.label, filter(ui.route, json!({"areaId":null})))
                .active(strip.all_children),
        ];
        for (index, child) in list(&v["subAreas"]).iter().enumerate() {
            if n(&child["id"]) > 0 && !s(&child["name"]).is_empty() {
                children.push(
                    Button::new(
                        s(&child["name"]),
                        filter(ui.route, json!({"areaId":child["id"]})),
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
    a.hit(ui, height, go("live", json!({"roomId":v["roomId"]})));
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

// Geometry and the last consumed scroll pulse belong to this UiEngine.
#[derive(Clone, Copy)]
pub(crate) struct ChatScroll {
    room: u64,
    upper: f32,
    bottom: bool,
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
                local(json!({"kind":"chatBottom","open":!reset})),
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
                        Action::Run("live.sendDanmaku", json!({"roomId":room,"msg":"$input"})),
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
// The underlay and controls always use the exact same media rectangle.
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
    // Avoid duplicating the back button once controls::Stage::header owns the live stage chrome.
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
                let content_h = 32. + chat_top + chat_h + 16.;
                content_h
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
        let content_h = 32. + info + chat(ui, page, b.down(info + 16.), panel) + 16.;
        content_h
    });
}

// Dynamic / Article detail metadata. Merge route seed fields with loaded detail.
fn article_info(page: &Page, route: &Route) -> Value {
    let article = &page.extra["article"];
    let mut info = json!({});
    for k in [
        "id",
        "title",
        "authorName",
        "authorMid",
        "authorAvatarUrl",
        "pubTimeLabel",
        "commentCount",
        "likeCount",
        "liked",
        "forwardCount",
        "following",
        "commentIdStr",
        "commentType",
        "kind",
    ] {
        let value = &article[k];
        info[k] = if value.is_null() || value == "" {
            route.params[k].clone()
        } else {
            value.clone()
        };
    }
    if s(&info["id"]).is_empty() {
        info["id"] = route.params["dynamicId"].clone();
    }
    info
}

fn article_code(ui: &mut Ui<'_>, a: Area, text: &str, idx: usize) -> f32 {
    // A scroll surface needs a stable ID. Bound the number of independent
    // code scrollers and wrap later blocks rather than interning remote text.
    const IDS: [&str; 16] = [
        "code.0", "code.1", "code.2", "code.3", "code.4", "code.5", "code.6", "code.7", "code.8",
        "code.9", "code.10", "code.11", "code.12", "code.13", "code.14", "code.15",
    ];
    let b = a.inset(15.4, 13.);
    let mut style = font(12.8, 1.55, 400, ui.p.ink);
    style.set_font_families(crate::ui::MONO_FAMILIES);
    let id = IDS.get(idx).copied();
    let mut code = CopyBlock::styled(
        ui,
        text,
        if id.is_some() { 100000. } else { b.w },
        12.8,
        1.55,
        &paragraph_style(&style, None),
    );
    let width = code.para.max_intrinsic_width().ceil().max(b.w);
    code.para.layout(width.max(1.));
    let h = code.height + 26.;
    a.fill(ui, h, 10., ui.p.soft);
    a.edge(ui, h, 10., ui.p.line);
    if let Some(id) = id
        && width > b.w
        && b.w > 0.
    {
        ui.hscroll(id, b.x, b.y, b.w, code.height, |ui| {
            code.draw(
                ui,
                Area {
                    x: 0.,
                    y: 0.,
                    w: width,
                },
            );
            width
        });
    } else {
        code.draw(ui, b);
    }
    h
}

fn dynamic_author_bar(ui: &mut Ui<'_>, a: Area, info: &Value) -> f32 {
    let p = ui.p;
    let name = s(&info["authorName"]);
    let time = s(&info["pubTimeLabel"]);
    let Some(plan) = controls(ui) else { return 0. };
    let control = plan.bind(ui, &plan.author, info);
    let can_follow = control.is_some();
    let following = control.as_ref().is_some_and(|b| b.style.active);
    let follow_h = 34.;
    let follow_w = if can_follow {
        if following { 82. } else { 72. }
    } else {
        0.
    };
    let av = 38.;
    let gap = 10.;
    let text_w = (a.w - av - gap - if can_follow { follow_w + 10. } else { 0. }).max(1.);
    a.at(0., 1., av)
        .avatar(ui, s(&info["authorAvatarUrl"]), name, 13.5);
    let has_time = !time.is_empty();
    let tx = a.at(av + gap, 0., text_w);
    if has_time {
        tx.at(0., 1., text_w).line(ui, name, 20., 14.5, true, p.ink);
        tx.at(0., 21., text_w)
            .line(ui, time, 18., 12., false, p.muted);
    } else {
        tx.line(ui, name, 40., 14.5, true, p.ink);
    }
    a.at(0., 0., (av + gap + text_w).min(a.w))
        .hit(ui, 44., plan.user(&info["authorMid"]));
    if let Some(btn) = control {
        let btn_action = btn.action;
        let fb = a.at(a.w - follow_w, (40. - follow_h) * 0.5, follow_w);
        crate::components::pill(
            ui,
            Rect::from_xywh(fb.x, fb.y, fb.w, follow_h),
            if following { p.soft } else { p.cta },
            following.then_some(p.line),
        );
        fb.center(
            ui,
            &btn.style.label,
            follow_h,
            13.,
            true,
            if following { p.secondary } else { p.on_cta },
        );
        fb.at(0., -5., follow_w).hit(ui, 44., btn_action);
    }
    40.
}

fn dynamic_actions_bar(ui: &mut Ui<'_>, a: Area, info: &Value, comment_total: u64) -> f32 {
    let p = ui.p;
    let h = if touch(ui) { 44. } else { 36. };
    let liked = info["liked"] == true;
    let like_label = if n(&info["likeCount"]) > 0 {
        count(&info["likeCount"], false)
    } else {
        "赞".into()
    };
    let comment_label = if comment_total > 0 {
        count(&json!(comment_total), false)
    } else {
        "评论".into()
    };
    let forward_label = if n(&info["forwardCount"]) > 0 {
        count(&info["forwardCount"], false)
    } else {
        "0".into()
    };
    let Some(plan) = controls(ui) else { return 0. };
    let like_action = plan.like(info);
    let mut left = 0.;
    for (icon, label, active, interactive, action) in [
        (
            if liked { "liked" } else { "like" },
            like_label.as_str(),
            liked,
            like_action != Action::None,
            like_action,
        ),
        (
            "comment",
            comment_label.as_str(),
            false,
            false,
            Action::None,
        ),
        // Repost/forward is display-only per spec.
        ("repost", forward_label.as_str(), false, false, Action::None),
    ] {
        let iw = 18.;
        let w = (20. + iw + 6. + inline_width(ui, label, 13., active)).min(a.w - left);
        if w <= 0. {
            break;
        }
        let b = a.at(left, 0., w);
        let color = if active {
            p.accent
        } else if interactive {
            p.secondary
        } else {
            p.muted
        };
        glyph(ui, icon, b.x + 8., b.y + (h - iw) * 0.5, iw, color);
        b.at(8. + iw + 6., 0., (w - iw - 14.).max(0.)).line(
            ui,
            label,
            h,
            13.,
            active,
            if active { p.ink } else { color },
        );
        if interactive {
            b.hit(ui, h, action);
        }
        left += w + 8.;
    }
    h
}

fn article(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let p = ui.p;
    let article = &page.extra["article"];
    let info = article_info(page, ui.route);
    if !article.is_object() {
        if !ui.loading {
            return error_blocks(ui, page, a);
        }
        let mut h = 0.;
        if !s(&info["authorName"]).is_empty() {
            h += dynamic_author_bar(ui, a, &info) + 14.;
        } else {
            a.at(0., 2., 38.).fill(ui, 38., 19., p.soft);
            a.at(48., 12., 128.).fill(ui, 15., 6., p.soft);
            h += 54.;
        }
        if !s(&info["title"]).is_empty() {
            let title = CopyBlock::new(ui, s(&info["title"]), a.w, 19., 1.4, 600, p.ink, None);
            title.draw(ui, a.down(h));
            h += title.height + 12.;
        }
        let preview = s(&ui.route.params["previewText"]);
        if !preview.is_empty() {
            let copy = CopyBlock::new(ui, preview, a.w, 15., 1.65, 400, p.secondary, Some(5));
            copy.draw(ui, a.down(h));
            h += copy.height + 14.;
        }
        h += skeleton_lines(ui, a.down(h), 4) + 14.;
        a.down(h).fill(ui, 180., 12., p.soft);
        return h + 194.;
    }
    let mut h = 0.;
    if !s(&info["authorName"]).is_empty() || !s(&info["pubTimeLabel"]).is_empty() {
        h += dynamic_author_bar(ui, a.down(h), &info) + 14.;
    }
    if !s(&info["title"]).is_empty() {
        let title = CopyBlock::new(ui, s(&info["title"]), a.w, 19., 1.4, 600, p.ink, None);
        title.draw(ui, a.down(h));
        h += title.height + 12.;
    }
    let blocks = list(&article["blocks"]);
    let emotes = &article["emotes"];
    let pictures: Vec<_> = blocks
        .iter()
        .filter(|v| v["kind"] == "image" && !s(&v["url"]).is_empty())
        .cloned()
        .collect();
    let mut photo = 0;
    let mut code = 0;
    for (i, block) in blocks.iter().enumerate() {
        let text = block["text"].as_str().unwrap_or_default();
        match s(&block["kind"]) {
            "heading" => {
                if i != 0 {
                    h += 16.;
                }
                let heading = CopyBlock::new(ui, text, a.w, 16., 1.45, 600, p.ink, None);
                heading.draw(ui, a.down(h));
                h += heading.height + 8.;
            }
            "quote" => {
                h += 12.;
                let b = a.at(16., h + 10., a.w - 30.);
                let quote = CopyBlock::new(ui, text, b.w, 14., 1.65, 400, p.secondary, None);
                let height = quote.height + 20.;
                a.down(h).fill(ui, height, 10., p.soft);
                a.at(0., h + 6., 3.)
                    .fill(ui, (height - 12.).max(8.), 1.5, p.strong);
                quote.draw(ui, b);
                h += height + 12.;
            }
            "list" => {
                h += 8.;
                for (j, item) in list(&block["items"]).iter().enumerate() {
                    if j != 0 {
                        h += 7.;
                    }
                    let marker = if block["ordered"] == true {
                        format!("{}.", j + 1)
                    } else {
                        "•".into()
                    };
                    let left = inline_width(ui, &marker, 14.5, false);
                    a.at(16. - left, h, left)
                        .center(ui, &marker, 24., 14.5, false, p.ink);
                    let b = a.at(20., h, a.w - 20.);
                    let row = CopyBlock::new(ui, s(item), b.w, 14.5, 1.68, 400, p.ink, None);
                    row.draw(ui, b);
                    h += row.height.max(24.);
                }
                h += 12.;
            }
            "image" if !s(&block["url"]).is_empty() => {
                h += 10.;
                let ratio = match (n(&block["width"]), n(&block["height"])) {
                    (iw, ih) if iw > 0 && ih > 0 => (ih as f32 / iw as f32).clamp(0.35, 1.8),
                    _ => RATIO,
                };
                let height = (a.w * ratio).min(480.);
                let frame = a.limit((height / ratio).min(a.w));
                ui.image_view(
                    ImageSpec::new(
                        s(&block["url"]),
                        ImageRole::Photo,
                        frame.x,
                        a.y + h,
                        frame.w,
                        height,
                        12.,
                    )
                    .with_backdrop(p.soft),
                );
                frame.down(h).edge(ui, height, 12., p.line.with_a(20));
                frame
                    .down(h)
                    .hit(ui, height, image_link(&pictures, photo, &info["id"]));
                photo += 1;
                h += height;
                let caption = s(&block["caption"]);
                if !caption.is_empty() {
                    let mut style = paragraph_style(&font(12., 1.45, 400, p.muted), None);
                    style.set_text_align(TextAlign::Center);
                    let caption = CopyBlock::styled(ui, caption, a.w, 12., 1.45, &style);
                    caption.draw(ui, a.down(h + 6.));
                    h += 6. + caption.height;
                }
                h += 10.;
            }
            "code" => {
                h += 10.;
                h += article_code(
                    ui,
                    a.down(h),
                    block["content"].as_str().unwrap_or_default(),
                    code,
                ) + 12.;
                code += 1;
            }
            "divider" => {
                a.down(h + 16.).fill(ui, 1., 0., p.line);
                h += 33.;
            }
            _ if !text.is_empty() => {
                let with_emotes = if emotes.is_array() && !list(emotes).is_empty() {
                    Some(json!({"text": text, "emotes": emotes}))
                } else {
                    None
                };
                let source = with_emotes.as_ref().unwrap_or(block);
                let rich = Rich::layout(ui, source, Kind::Article, a.w, None);
                rich.draw(ui, a.down(h));
                h += rich.body.height + 12.;
            }
            _ => {}
        }
    }
    for key in ["video", "live", "pgc"] {
        if article[key].is_object() {
            if key == "live" && n(&article[key]["roomId"]) == 0 {
                continue;
            }
            if key == "pgc" && n(&article[key]["epId"]) == 0 && n(&article[key]["seasonId"]) == 0 {
                continue;
            }
            h += 8.;
            let media = Attachment::new(ui, &article[key], key, a.w, false);
            let mh = media.height;
            media.draw(ui, a.down(h));
            h += mh + 8.;
        }
    }
    if article["orig"].is_object() {
        h += 8.;
        let orig = Body::new(ui, &article["orig"], (a.w - 32.).max(1.), true, false);
        let qh = orig.h + 28.;
        let q = a.down(h);
        q.fill(ui, qh, 16., p.soft);
        q.edge(ui, qh, 16., p.line);
        Body::draw(ui, q.inset(16., 14.), &orig.parts);
        h += qh + 8.;
    }
    let comment_total = page.extra["comments"]["total"]
        .as_u64()
        .unwrap_or_else(|| n(&info["commentCount"]));
    h += 8.;
    h += dynamic_actions_bar(ui, a.down(h), &info, comment_total);
    h
}

fn dynamic_more_menu(ui: &Ui<'_>, info: &Value) -> Action {
    let Ok(plan) = plan(ui) else {
        return Action::None;
    };
    let mut items = Vec::new();
    let id = s(&info["id"]);
    for command in &plan.post.menu {
        match command {
            PostCommand::Copy if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => items
                .push(copy_link(
                    &plan.post.copy,
                    &format!("https://t.bilibili.com/{id}"),
                )),
            PostCommand::Author if n(&info["authorMid"]) > 0 => items.push(Button::new(
                &plan.post.author,
                plan.user(&info["authorMid"]),
            )),
            PostCommand::Refresh => items.push(Button::new(&plan.post.refresh, Action::Refresh)),
            _ => {}
        }
    }
    Action::Menu(items)
}

fn page_top_bar(
    ui: &mut Ui<'_>,
    x: f32,
    w: f32,
    safe_top: f32,
    title: &str,
    bg: Color,
    more: Option<Action>,
) {
    let bar_h = 52.;
    let fade = 6.;
    crate::components::fade_mask(ui, x, 0., w, safe_top + bar_h, fade, bg);
    ui.hit(x, 0., w, safe_top + bar_h, Action::None);
    let pad = if w <= crate::chrome_metrics::NARROW { 12. } else { 16. };
    let row = Rect::from_xywh(x + pad, safe_top + 4., (w - 2. * pad).max(1.), 44.);
    crate::components::icon_button(
        ui,
        Rect::from_xywh(row.left, row.top, 44., 44.),
        "back",
        20.,
        ui.p.ink,
        Action::Back,
    );
    let right_reserve = if more.is_some() { 48. } else { 8. };
    Area {
        x: row.left + 48.,
        y: row.top,
        w: (row.width() - 48. - right_reserve).max(1.),
    }
    .line(ui, title, 44., 16., true, ui.p.ink);
    if let Some(action) = more {
        crate::components::icon_button(
            ui,
            Rect::from_xywh(row.right - 44., row.top, 44., 44.),
            "more",
            20.,
            ui.p.secondary,
            action,
        );
    }
}

/// Full-screen responsive dynamic/article page (left readable body + right
/// comment rail on wide viewports; warm-grey body + continuous white comment
/// section + pinned bottom composer on narrow viewports) and standalone
/// comments fallback page.
pub(crate) fn facts(ui: &Ui<'_>, page: &Page) -> Value {
    if !matches!(
        ui.route.name,
        "live" | "following" | "space" | "groups" | "dynamic" | "article"
    ) {
        return Value::Null;
    }
    let room = &page.extra["room"];
    let msg = s(&page.extra["commentsError"]);
    let profile=(ui.route.name=="space").then(||{
        let videos=page.cards().len();
        json!({
            "owner":is_self(ui),"keyword":!s(&ui.route.params["keyword"]).is_empty(),
            "denied":page.extra["privacyHidden"]==true,"blocked":page.extra["profileBlocked"],
            "profileError":page.extra["profileError"].is_string(),"feedError":page.extra["feedError"].is_string(),
            "videos":videos,"folders":list(&page.extra["items"]).len(),
            "total":n(&page.extra["total"]).max(videos as u64).to_string()
        })
    });
    let areas = page.extra["areas"].as_array().map(|choices| {
        use crate::catalog::social_id;
        let parent=social_id(&ui.route.params["parentAreaId"]);
        let parents=choices.iter().map(|v|social_id(&v["id"])).collect::<Vec<_>>();
        let selected=parents.iter().position(|id|id==&parent && !id.is_empty());
        let children=selected.map(|i|list(&choices[i]["subAreas"]).iter().map(|v|social_id(&v["id"])).collect::<Vec<_>>()).unwrap_or_default();
        json!({"parent":parent,"area":social_id(&ui.route.params["areaId"]),"parents":parents,"children":children})
    });
    let membership = page.extra["groups"].as_array().map(|groups|{
        let signed=|v:&Value|v.as_i64().map(|id|id.to_string()).unwrap_or_default();
        json!({"mid":crate::catalog::social_id(&page.extra["mid"]),"tag":signed(&ui.route.params["tagId"]),
            "tags":groups.iter().map(|tag|signed(&tag["tagId"])).collect::<Vec<_>>(),
            "stored":list(&page.extra["tagIds"]).iter().map(signed).collect::<Vec<_>>()})
    });
    json!({"profile":profile,"membership":membership,"matchingGroup":n(&ui.route.params["mid"])>0 && n(&ui.route.params["mid"])==n(&page.extra["mid"]),"members":!list(&page.extra["items"]).is_empty(),"areas":areas,"upStrip":ui.following.is_some(),"known":ui.auth["status"].is_string(),
   "prompt":page.extra["loginPrompt"]==true,
   "chat":room.is_object().then(||json!({"signed":signed_in(ui),"pending":ui.pending,
      "connection":match s(&page.extra["danmakuStatus"]) {v@("connected"|"connecting")=>v,_=>""}})),
   "hasRoom":room.is_object(),"online":n(&room["liveStatus"])==1,
   "controls":ui.route.params["playerUi"]["danmakuEnabled"].is_boolean(),
   "title":matches!(ui.route.name,"dynamic"|"article")&&!s(&article_info(page,ui.route)["title"]).is_empty(),
   "thread":ui.discussion.is_some_and(|v|v.thread.is_some()),
   "closed":msg.contains("关闭评论区")||msg.contains("评论区已不存在"),
   "mid":n(&ui.route.params["mid"])>0,"tag":ui.route.params["tagId"].is_i64()||ui.route.params["tagId"].as_i64().is_some()})
}

pub(crate) fn discussion_bar(
    ui: &mut Ui<'_>,
    page: &Page,
    [x, top, w, _]: [f32; 4],
    title: &str,
    menu: bool,
) {
    let more = menu.then(|| dynamic_more_menu(ui, &article_info(page, ui.route)));
    page_top_bar(ui, x, w, top, title, ui.p.bg, more);
}

pub(crate) fn article_body(
    ui: &mut Ui<'_>,
    page: &Page,
    [x, _, main_w, h]: [f32; 4],
    offset: f32,
    edge: f32,
    max_width: f32,
    effective_bottom: f32,
) {
    ui.rect(x, 0., main_w, h, 0., ui.p.bg);
    ui.scroll("dynamic-body", x, 0., main_w, h, |ui| {
        let content_w = (main_w - 2. * edge).min(max_width).max(1.);
        let content_x = (main_w - content_w) * 0.5;
        let body_a = Area {
            x: content_x,
            y: offset,
            w: content_w,
        };
        let body_h = if let Some(err_h) = initial_error(ui, page, body_a) {
            err_h
        } else {
            article(ui, page, body_a)
        };
        offset + body_h + effective_bottom + 32.
    });
}
pub(crate) fn comment_rail(
    ui: &mut Ui<'_>,
    page: &Page,
    [x, top, w, h]: [f32; 4],
    side: bool,
    pad: f32,
    bottom: f32,
) {
    let p = ui.p;
    if side {
        ui.rect(x - 0.75, 0., 0.75, ui.h, 0., p.line);
        ui.rect(x, 0., w, top, 0., p.surface);
    } else {
        ui.rect(x, 0., w, ui.h, 0., p.bg);
    }
    crate::watch::render_discussion_rail(
        ui,
        page,
        x,
        top,
        w,
        h,
        pad,
        bottom,
        if side {
            "dynamic-side-comments"
        } else {
            "comments-list"
        },
    );
    if side && top > 0. {
        let fade = top.min(6.);
        crate::components::fade_mask(ui, x, 0., w, (top - fade).max(0.), fade, p.surface);
        ui.hit(x, 0., w, top, Action::None);
    }
}

pub(crate) fn mobile_flow(
    ui: &mut Ui<'_>,
    page: &Page,
    [x, top_h, w, room]: [f32; 4],
    pad: f32,
    foot: f32,
    effective_bottom: f32,
) {
    let p = ui.p;
    ui.rect(x, 0., w, ui.h, 0., p.bg);
    let scroll_h = (room - foot).max(1.);
    // Behind the scroll lane: continuous white surface so comments of any height
    // rest cleanly on p.surface with zero paint-order overlap.
    ui.rect(x, top_h, w, room + effective_bottom, 0., p.surface);
    ui.scroll("dynamic-mobile-comments", x, top_h, w, scroll_h, |ui| {
        let parent = ui.parent;
        let bg = p.bg;
        let header = ui.scene.watch.height;
        ui.scene.add(
            ui.engine,
            parent,
            Rect::from_wh(w, scroll_h),
            lim_ui_core::VisualSpec {
                hit: lim_ui_core::HitMode::IgnoreSubtree,
                shape: lim_ui_core::Reactive::dynamic([header.into()], move |ctx| {
                    Ok(lim_ui_core::NodeShape::Rect(Rect::from_wh(
                        w,
                        *ctx.read(header)?,
                    )))
                }),
                content: vec![lim_ui_core::DrawOp::Shape {
                    geometry: None,
                    paint: lim_ui_core::Reactive::Static(crate::scene::fill(bg)),
                    bounds: lim_ui_core::BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        );
        let inner = (w - 2. * pad).max(1.);
        let body_a = Area {
            x: pad,
            y: 12.,
            w: inner,
        };
        let body_h = if let Some(err_h) = initial_error(ui, page, body_a) {
            err_h
        } else {
            article(ui, page, body_a)
        };
        let sheet_y = 12. + body_h + 12.;
        if let Err(e) = ui.engine.set_slot(header, sheet_y) {
            ui.scene.error = Some(e.into());
        }
        ui.rect(0., sheet_y, w, 0.75, 0., p.line);
        let comments_h = crate::watch::render_discussion_inline(ui, page, 0., sheet_y + 1., w, pad);
        (sheet_y + 1. + comments_h).max(scroll_h)
    });
}
pub(crate) fn lightbox(ui: &mut Ui<'_>, a: Area, spec: &PhotoControls) -> f32 {
    use crate::components::glass_icon_button;
    let h = (ui.h - a.y).max(0.);
    let ink = Color::from_rgb(242, 243, 245);
    let top = (ui.settings["safeAreaInsetTop"].as_f64().unwrap_or(0.) as f32).max(14.);
    let bottom = (ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32).max(16.);
    let size = spec.size;
    let toolbar = top + size + 8.;
    let stage = Rect::from_xywh(a.x, a.y + toolbar, a.w, (h - toolbar - bottom).max(1.));
    let alpha = Some(ui.scene.viewer.alpha);
    crate::controls::layer(ui, None, alpha, false, |ui| {
        a.fill(ui, h, 0., Color::from_argb(235, 8, 9, 12));
    });
    ui.hit(a.x, a.y, a.w, h, Action::Back);
    ui.scene.order.clear();
    let close = Rect::from_xywh(a.x + a.w - 16. - size, a.y + top, size, size);
    let Some(gallery) = Lightbox::new(&ui.route.params) else {
        glass_icon_button(ui, close, "close", false, alpha, Action::Back);
        a.center(ui, &spec.missing, h, 14., false, ink);
        return h;
    };
    let index = gallery.index;
    let count = gallery.photos.len();
    ui.scene.viewer.mount(stage, index, count, ui.scene.reduced);
    let photo = gallery.current();
    let failed = ui.images.original_failed(photo.url);
    // Current first in the fetch queue, at most one Small neighbour per
    // side. All three slides follow the same retained pose slot.
    for i in [Some(index), index.checked_sub(1), Some(index + 1)]
        .into_iter()
        .flatten()
    {
        let Some(p) = gallery.photos.get(i) else {
            continue;
        };
        let slide = ui.scene.viewer.slide(p.size, i);
        let role = if i == index {
            ImageRole::Viewer
        } else {
            ImageRole::Thumbnail
        };
        if let Some(node) = ui.viewer_image(p.url, a.w, h, role, move |slot| slide.geometry(slot)) {
            ui.scene.actions.insert(node, Action::None);
            if i == index && !failed {
                // Hide the loading label as soon as any pixels are available.
                let slot = ui.scene.images.last().unwrap().slot;
                let parent = ui.parent;
                ui.parent = ui.scene.add(
                    ui.engine,
                    parent,
                    Rect::from_wh(a.w, h),
                    lim_ui_core::VisualSpec {
                        shape: lim_ui_core::Reactive::dynamic([slot.into()], move |ctx| {
                            Ok(lim_ui_core::NodeShape::Rect(if ctx.read(slot)?.is_none() {
                                Rect::from_wh(stage.width(), h)
                            } else {
                                Rect::default()
                            }))
                        }),
                        clip: lim_ui_core::ClipScope::Children,
                        hit: lim_ui_core::HitMode::IgnoreSubtree,
                        ..Default::default()
                    },
                );
                a.down(toolbar)
                    .center(ui, &spec.loading, stage.height(), 14., false, ink);
                ui.parent = parent;
            }
        }
    }
    ui.hit(a.x, a.y, a.w, toolbar, Action::None);
    let nav = spec.arrows;
    let mut menu = gallery.links(spec);
    if count > 1 {
        for step in &spec.steps {
            let (delta, x) = match step.direction {
                PhotoDirection::Previous => (-1, 16.),
                PhotoDirection::Next => (1, a.w - 60.),
            };
            let action = gallery.step(delta);
            if action == Action::None {
                continue;
            }
            if nav {
                glass_icon_button(
                    ui,
                    Rect::from_xywh(x, stage.center_y() - 22., 44., 44.),
                    &step.icon,
                    false,
                    alpha,
                    action,
                );
            } else {
                menu.push(Button::new(&step.label, action));
            }
        }
        let label = format!("{} / {}", index + 1, count);
        crate::controls::layer(ui, None, alpha, true, |ui| {
            let width =
                (inline_width(ui, &label, 13., false) + 26.).min((close.left - size - 36.).max(0.));
            let badge = a.at(16., top, width);
            badge.center(ui, &label, size, 13., false, ink);
            if !nav {
                badge.hit(ui, size, Action::Menu(menu.clone()));
            }
        });
    }
    if failed {
        crate::controls::layer(ui, None, alpha, true, |ui| {
            let retry = a.down(stage.bottom - 44.).limit(162.);
            retry.center(ui, &spec.retry, 44., 14., false, ink);
            retry.hit(ui, 44., Action::Refresh);
        });
    }
    if !menu.is_empty() {
        glass_icon_button(
            ui,
            Rect::from_xywh(close.left - size - 8., close.top, size, size),
            "more",
            false,
            alpha,
            Action::Menu(menu),
        );
    }
    glass_icon_button(ui, close, "close", false, alpha, Action::Back);
    h
}

pub(crate) fn sheet_widget(route: &Route) -> Option<&'static str> {
    crate::bindings::routes::ROUTE_SHEETS
        .iter()
        .find_map(|&(name, widget, tabs)| {
            (route.name == name
                && (tabs.is_empty()
                    || route.params["standalone"] != true
                        && tabs.contains(&s(&route.params["tab"]))))
            .then_some(widget)
        })
}
pub fn is_drawer(route: &Route) -> bool {
    sheet_widget(route).is_some()
}
pub(crate) fn is_gallery(route: &Route) -> bool {
    sheet_widget(route) == Some("lightbox")
}

fn drawer(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    viewport: f32,
    backdrop: bool,
    resource: &crate::script::Sheet,
) -> f32 {
    let p = ui.p;
    let mobile = ui.w <= MOBILE;
    let width = if mobile {
        a.w
    } else {
        (ui.w * 0.9).min(416.).min(a.w)
    };
    let height = if mobile {
        (ui.h * 0.82).min(viewport)
    } else {
        viewport
    };
    let sheet = a.at(a.w - width, viewport - height, width);
    let px = if mobile { 20. } else { 24. };
    let inner = if mobile {
        sheet.down(1.)
    } else {
        sheet.at(1., 0., width - 1.)
    };
    if backdrop {
        a.fill(ui, viewport, 0., p.scrim);
        a.hit(ui, viewport, Action::Back);
    }
    ui.hit(sheet.x, sheet.y, width, height, Action::None);
    sheet.shadow(ui, height, 16.);
    sheet.fill(ui, height, 16., p.line);
    inner.fill(
        ui,
        if mobile { height - 1. } else { height },
        15.,
        p.surface,
    );
    // The straight edges of the drawer meet the viewport edge.
    // Per motion guidelines §2.2, non-draggable sheets do not draw a fake drag handle.
    if mobile {
        sheet.down(16.).fill(ui, height - 16., 0., p.surface);
    } else {
        sheet
            .at(16., 0., width - 16.)
            .fill(ui, height, 0., p.surface);
    }
    let size = if touch(ui) { 44. } else { 36. };
    let header_y = if mobile { 18. } else { 20. };
    let header_h = size - 11.2;
    let close = inner.at(inner.w - px + 7.2 - size, header_y - 5.6, size);
    let title = resource.title.replace(
        "$name",
        fallback(s(&page.extra["profile"]["name"]), &resource.placeholder),
    );
    let header = inner.at(px, header_y, close.x - inner.x - px - 16.);
    header.line(ui, &title, header_h, 15., true, p.ink);
    ui.icon(
        "close",
        close.x + size / 2. - 8.8,
        close.y + size / 2. - 8.8,
        17.6,
        p.secondary,
    );
    close.hit(ui, size, Action::Back);
    let head = header_y + header_h + if mobile { 12. } else { 14.4 };
    let safe = if mobile {
        ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32
    } else {
        0.
    };
    let body_height = (height - safe - (inner.y - sheet.y) - head).max(0.);
    ui.scroll(
        "space.relations",
        inner.x,
        inner.y + head,
        inner.w,
        body_height,
        |ui| {
            let b = Area {
                x: px,
                y: 0.,
                w: (inner.w - 2. * px).max(1.),
            };
            if let Some(h) = initial_error(ui, page, b) {
                return h;
            }
            let mut h = relations(ui, page, b);
            if page.next.is_some() {
                if ui.appending {
                    b.down(h + 10.)
                        .center(ui, "加载更多…", 32., 12., false, p.muted);
                    h += 46.;
                } else {
                    let more = b.limit(120.).down(h + 12.);
                    more.center(ui, "加载更多", 40., 14., false, p.secondary);
                    more.hit(ui, 40., Action::Run("ui.append", Value::Null));
                    h += 52.;
                }
            }
            h + px
        },
    );
    viewport
}

fn groups_create_action(prompt: &str) -> Action {
    input(
        prompt,
        "",
        Action::Run("relation.createTag", json!({"name":"$input"})),
    )
}
pub(crate) fn group_widget(
    ui: &mut Ui<'_>,
    page: &Page,
    a: Area,
    width: f32,
    widget: &crate::bindings::view::GroupWidget,
    mounted: Option<&crate::bindings::view::Mounted>,
) -> f32 {
    use crate::bindings::view::GroupWidget::*;
    let p = ui.p;
    let coarse = touch(ui);
    let a = a.limit(width);
    let params = &ui.route.params;
    let mid = n(&params["mid"]);
    let bh = if coarse { 44. } else { 38. };
    let h = 0.;
    let tags = list(&page.extra["groups"]);
    match widget {
        AssignmentHeading { label, named, hint } => {
            let name = fallback(s(&params["name"]), s(&page.extra["name"]));
            let heading = if name.is_empty() {
                label.clone()
            } else {
                named.replace("$name", name)
            };
            a.line(ui, &heading, 28., 17., true, p.ink);
            a.down(30.).line(ui, hint, 20., 12.5, false, p.muted);
            58.
        }
        Empty { message } => empty(ui, a, message),
        AssignmentPlaceholder => {
            let mut h = 0.;
            let row_h = 56.;
            let card_h = 1. + 4. * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            for i in 0..4 {
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = card.inset(18., top);
                row.at(0., (row_h - 14.) * 0.5, 112.)
                    .fill(ui, 14., 6., p.soft);
                row.at(row.w - 40., (row_h - 22.) * 0.5, 40.)
                    .fill(ui, 22., 11., p.soft);
            }
            h += card_h + 18.;
            a.at(0., h, 96.).fill(ui, bh, bh * 0.5, p.soft);
            a.at(106., h, 84.).fill(ui, bh, bh * 0.5, p.soft);
            return h + bh + 16.;
        }
        Switches { rows, unit } => {
            if mid == 0 || mid != n(&page.extra["mid"]) {
                return h;
            }
            let row_h = if coarse { 56. } else { 52. };
            let card_h = 1. + tags.len() as f32 * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            for (i, tag) in tags.iter().enumerate() {
                let Some(id) = tag["tagId"].as_i64() else {
                    continue;
                };
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let Some(entry) = rows.get(i).filter(|r| r.id == id.to_string()) else {
                    continue;
                };
                let active = entry.active;
                let row = card.inset(18., top);
                let title = s(&tag["name"]);
                let meta = format!("{}{unit}", count(&tag["count"], true));
                let label = |ui: &mut Ui<'_>| {
                    row.at(0., 8., (row.w - 60.).max(0.))
                        .line(ui, title, 20., 14., true, p.ink);
                    row.at(0., 30., (row.w - 60.).max(0.))
                        .line(ui, &meta, 16., 12., false, p.muted);
                    card.down(top).hit(
                        ui,
                        row_h,
                        local(json!({"kind":"tagSelection","id":entry.id})),
                    );
                    row_h
                };
                if let Some(plan) = mounted {
                    let Some(&node) = plan.outlets.get(&format!("group.{i}.{id}")) else {
                        ui.scene.error = Some(anyhow::anyhow!("missing group attachment"));
                        return h;
                    };
                    ui.static_widget(
                        node,
                        json!([
                            mid, id, title, meta, p.dark, row.x, row.y, row.w, row_h, ui.w, ui.h
                        ]),
                        label,
                    );
                } else {
                    label(ui);
                }
                crate::components::switch_keyed(
                    ui,
                    &format!("groups.tag.{id}"),
                    row.x + row.w - 40.,
                    row.y + row_h * 0.5,
                    active,
                    1.,
                    true,
                );
            }
            card_h + 16.
        }
        Submit {
            create,
            save,
            commit,
            reset,
            done,
        } => {
            if mid == 0 || mid != n(&page.extra["mid"]) {
                return h;
            }
            let create_w = (inline_width(ui, &create.label, 13., false) + 32.).max(92.);
            a.at(0., h, create_w).action(
                ui,
                &create.label,
                bh,
                false,
                groups_create_action(&create.prompt),
            );
            let mut cursor = create_w + 10.;
            if let Some(values) = save {
                let Ok(ids) = values
                    .iter()
                    .map(|v| v.parse::<i64>())
                    .collect::<Result<Vec<_>, _>>()
                else {
                    ui.scene.error = Some(anyhow::anyhow!("关注分组编号无效"));
                    return h;
                };
                let save_w = 88.;
                a.at(cursor, h, save_w).action(
                    ui,
                    commit,
                    bh,
                    true,
                    Action::Run("relation.setUserTags", json!({"fid":mid,"tagIds":ids})),
                );
                cursor += save_w + 10.;
                a.at(cursor, h, 80.).action(
                    ui,
                    reset,
                    bh,
                    false,
                    local(json!({"kind":"tagSelection","id":null})),
                );
            } else {
                a.at(cursor, h, 84.)
                    .action(ui, done, bh, false, Action::Back);
            }
            return h + bh + 20.;
        }
        MembersHeading { fallback, unit } => {
            let group = &page.extra["group"];
            let title = if group.is_object() {
                format!(
                    "{} · {}{unit}",
                    s(&group["name"]),
                    count(&page.extra["total"], true)
                )
            } else if !page.title.is_empty() {
                page.title.clone()
            } else {
                fallback.clone()
            };
            a.down(h).line(ui, &title, 28., 17., true, p.ink);
            38.
        }
        PeoplePlaceholder => {
            let tiny = ui.w <= 420.;
            let side: f32 = if tiny { 36. } else { 40. };
            let gap: f32 = if tiny { 8. } else { 12. };
            let row_bh: f32 = if coarse { 44. } else { 34. };
            let row_h = (side.max(row_bh) + 20.).max(64.);
            let card_h = 1. + 5. * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            for i in 0..5 {
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = card.inset(16., top);
                row.at(0., (row_h - side) * 0.5, side)
                    .fill(ui, side, side * 0.5, p.soft);
                let tw = (row.w - side - gap - 156.).max(0.);
                row.at(side + gap, (row_h - 34.) * 0.5, tw * 0.52)
                    .fill(ui, 13.5, 6., p.soft);
                row.at(side + gap, (row_h - 34.) * 0.5 + 20., tw * 0.8)
                    .fill(ui, 11.5, 5.5, p.soft);
                row.at(row.w - 148., (row_h - row_bh) * 0.5, 68.).fill(
                    ui,
                    row_bh,
                    row_bh * 0.5,
                    p.soft,
                );
                row.at(row.w - 72., (row_h - row_bh) * 0.5, 72.).fill(
                    ui,
                    row_bh,
                    row_bh * 0.5,
                    p.soft,
                );
            }
            return h + card_h + 16.;
        }
        People { assign } => {
            let Some(plan) = controls(ui) else { return 0. };
            let members = list(&page.extra["items"]);
            let tiny = ui.w <= 420.;
            let side: f32 = if tiny { 36. } else { 40. };
            let gap: f32 = if tiny { 8. } else { 12. };
            let row_bh: f32 = if coarse { 44. } else { 34. };
            let row_h = (side.max(row_bh) + 20.).max(64.);
            let card_h = 1. + members.len() as f32 * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            for (i, u) in members.iter().enumerate() {
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = card.inset(16., top);
                let active = u["following"] == true || u["isFollowing"] == true;
                let control = plan.bind(ui, &plan.members, u);
                let follow_label = control.as_ref().map_or("", |b| b.style.label.as_str());
                let follow_w = (inline_width(ui, follow_label, 12., true) + 22.).max(if coarse {
                    56.
                } else {
                    52.
                });
                let assign_w = (inline_width(ui, assign, 12., false) + 22.).max(if coarse {
                    72.
                } else {
                    68.
                });
                let actions_w = follow_w + 8. + assign_w;
                let id_w = (row.w - actions_w - 10.).max(0.);
                let identity = row.at(0., 0., id_w);
                identity.at(0., (row_h - side) * 0.5, side).avatar(
                    ui,
                    first(u, &["avatarResourceId", "avatarUrl"]),
                    s(&u["name"]),
                    14.,
                );
                let sign = s(&u["sign"]);
                let copy = identity.at(
                    side + gap,
                    (row_h - if sign.is_empty() { 19. } else { 38. }) * 0.5,
                    (id_w - side - gap).max(0.),
                );
                copy.line(ui, s(&u["name"]), 19., 14., true, p.ink);
                if !sign.is_empty() {
                    copy.down(21.).line(ui, sign, 17., 12., false, p.muted);
                }
                identity.hit(ui, row_h, plan.user(&u["mid"]));
                let follow_box = row.at(row.w - actions_w, (row_h - row_bh) * 0.5, follow_w);
                crate::components::pill(
                    ui,
                    Rect::from_xywh(follow_box.x, follow_box.y, follow_w, row_bh),
                    if active { p.soft } else { p.cta },
                    active.then_some(p.line),
                );
                follow_box.center(
                    ui,
                    follow_label,
                    row_bh,
                    12.,
                    true,
                    if active { p.secondary } else { p.on_cta },
                );
                if let Some(button) = &control {
                    follow_box.hit(ui, row_bh, button.action.clone());
                }
                let assign_box = row.at(row.w - assign_w, (row_h - row_bh) * 0.5, assign_w);
                crate::components::pill(
                    ui,
                    Rect::from_xywh(assign_box.x, assign_box.y, assign_w, row_bh),
                    p.soft,
                    Some(p.line),
                );
                if let Some((title, action)) = control.and_then(|button| button.group) {
                    assign_box.center(ui, title, row_bh, 12., false, p.ink);
                    assign_box.hit(ui, row_bh, action);
                }
            }
            card_h + 16.
        }
        Append { label } => {
            let more = a.limit(128.).down(h);
            more.action(ui, label, bh, false, Action::Run("ui.append", Value::Null));
            bh + 16.
        }
        Create { label, prompt } => {
            let create_w = (inline_width(ui, label, 14., true) + 36.).max(108.);
            a.at(0., h, create_w)
                .action(ui, label, bh, true, groups_create_action(prompt));
            bh + 16.
        }
        TagsPlaceholder => {
            let row_h = if coarse { 68. } else { 62. };
            let card_h = 1. + 4. * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            for i in 0..4 {
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = card.inset(16., top);
                row.at(0., (row_h - 36.) * 0.5, 36.)
                    .fill(ui, 36., 18., p.soft);
                row.at(48., (row_h - 34.) * 0.5, 112.)
                    .fill(ui, 14., 6., p.soft);
                row.at(48., (row_h - 34.) * 0.5 + 20., 68.)
                    .fill(ui, 11.5, 5.5, p.soft);
            }
            return h + card_h + 16.;
        }
        Tags {
            rows,
            unit,
            rename,
            prompt,
            remove,
            confirm,
        } => {
            let row_h = if coarse { 68. } else { 62. };
            let card_h = 1. + tags.len() as f32 * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            let btn_h = if coarse { 44. } else { 32. };
            for (i, tag) in tags.iter().enumerate() {
                let Some(id) = tag["tagId"].as_i64() else {
                    continue;
                };
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = card.inset(16., top);
                let name = s(&tag["name"]);
                let tip = s(&tag["tip"]);
                let meta = if tip.is_empty() {
                    format!("{}{unit}", count(&tag["count"], true))
                } else {
                    format!("{}{unit} · {tip}", count(&tag["count"], true))
                };
                let custom = rows
                    .get(i)
                    .is_some_and(|row| row.id == id.to_string() && row.editable);
                let rename_w = (inline_width(ui, rename, 12., false) + 22.).max(if coarse {
                    58.
                } else {
                    54.
                });
                let delete_w = (inline_width(ui, remove, 12., false) + 22.).max(if coarse {
                    50.
                } else {
                    46.
                });
                let trailing_w = if custom {
                    rename_w + 8. + delete_w
                } else {
                    24.
                };
                let body_w = (row.w - trailing_w - 8.).max(0.);
                let badge = row.at(0., (row_h - 36.) * 0.5, 36.);
                badge.fill(ui, 36., 18., p.soft);
                glyph(ui, "groups", badge.x + 10., badge.y + 10., 16., p.secondary);
                let copy = row.at(48., (row_h - 38.) * 0.5, (body_w - 48.).max(0.));
                copy.line(ui, name, 20., 14.5, true, p.ink);
                copy.down(21.).line(ui, &meta, 17., 12., false, p.muted);
                row.at(0., 0., body_w)
                    .hit(ui, row_h, go("groups", json!({"tagId":id})));
                if custom {
                    let ren = row.at(row.w - trailing_w, (row_h - btn_h) * 0.5, rename_w);
                    crate::components::pill(
                        ui,
                        Rect::from_xywh(ren.x, ren.y, rename_w, btn_h),
                        p.soft,
                        Some(p.line),
                    );
                    ren.center(ui, rename, btn_h, 12., false, p.ink);
                    ren.hit(
                        ui,
                        btn_h,
                        input(
                            prompt,
                            name,
                            Action::Run("relation.renameTag", json!({"tagId":id,"name":"$input"})),
                        ),
                    );
                    let del = row.at(row.w - delete_w, (row_h - btn_h) * 0.5, delete_w);
                    crate::components::pill(
                        ui,
                        Rect::from_xywh(del.x, del.y, delete_w, btn_h),
                        p.soft,
                        Some(p.line),
                    );
                    del.center(ui, remove, btn_h, 12., false, p.danger);
                    del.hit(
                        ui,
                        btn_h,
                        Action::Confirm(
                            confirm.replace("$name", name),
                            Box::new(Action::Run("relation.deleteTag", json!({"tagId":id}))),
                        ),
                    );
                } else {
                    ui.icon(
                        "chevron",
                        row.x + row.w - 16.,
                        row.y + (row_h - 16.) * 0.5,
                        16.,
                        p.muted,
                    );
                }
            }
            h + card_h + 20.
        }
    }
}

/// Draw one attached widget. The motion sampler supplies its own backdrop
/// during a transition, so only an idle root sheet draws a static one.
pub(crate) fn sheet_widget_content(
    ui: &mut Ui<'_>,
    page: &Page,
    sheet: &crate::script::Sheet,
    moving: bool,
) {
    let a = Area {
        x: 0.,
        y: 0.,
        w: ui.w,
    };
    if let Some(spec) = &sheet.photo {
        lightbox(ui, a, spec);
    } else {
        if !moving && !sheet.scrim && sheet.interactive {
            ui.hit(0., 0., ui.w, ui.h, Action::Back);
        }
        drawer(ui, page, a, ui.h, sheet.scrim && !moving, sheet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_image_action(route: &mut Route, action: Action) {
        let Action::Run("ui.control", updates) = action else {
            panic!("expected a local gallery update")
        };
        route.params = patch(&route.params, updates);
    }

    #[test]
    fn image_routes_start_on_the_clicked_thumbnail_and_stop_at_the_edges() {
        let urls = json!([
            {"url":"a","caption":"开场","width":1600,"height":900},
            "  ",
            {"url":"b","caption":"中场","width":900,"height":1600},
            {"url":"b","caption":"返场"}
        ]);
        let images = list(&urls);
        assert_eq!(image_link(images, 1, &Value::Null), Action::None);
        assert_eq!(image_link(images, 4, &Value::Null), Action::None);
        let Action::Go(mut route) = image_link(images, 2, &json!("9876543210123456789")) else {
            panic!()
        };
        assert!(is_drawer(&route));
        assert_eq!(route.params["images"], json!(["a", "b", "b"]));
        let gallery = Lightbox::new(&route.params).unwrap();
        assert_eq!(gallery.index, 1);
        assert_eq!(gallery.current().caption, "中场");
        assert_eq!(gallery.current().size, [900., 1600.]);
        assert_eq!(gallery.dynamic_id, 9876543210123456789u64);
        let next = image_step(&route, 1);
        apply_image_action(&mut route, next);
        assert_eq!(route.params["index"], 2);
        assert_eq!(route.params["caption"], "返场");
        assert!(route.params.get("zoomed").is_none());
        assert_eq!(image_step(&route, 1), Action::None);
        for _ in 0..2 {
            let previous = image_step(&route, -1);
            apply_image_action(&mut route, previous);
        }
        assert_eq!(route.params["url"], "a");
        assert_eq!(route.params["caption"], "开场");
        assert_eq!(image_step(&route, -1), Action::None);
        assert_eq!(image_step(&route, 2), Action::None);
    }

    #[test]
    fn legacy_and_single_picture_routes_are_safe_and_keep_their_selection() {
        let single = Route::new("image", json!({"url":"a","caption":"单图"}));
        assert_eq!(
            Lightbox::new(&single.params).unwrap().current().caption,
            "单图"
        );
        assert_eq!(image_step(&single, -1), Action::None);
        assert_eq!(image_step(&single, 1), Action::None);
        assert_eq!(image_step(&Route::root("following"), 1), Action::None);
        assert!(Lightbox::new(&json!({"images":[null,{}, " "]})).is_none());
        let no_index = json!({"images":["a","b"],"url":"b"});
        assert_eq!(Lightbox::new(&no_index).unwrap().index, 1);
        let out_of_bounds = json!({"images":["a",{"url":"b","caption":"第二幅"}],"index":u64::MAX});
        assert_eq!(
            Lightbox::new(&out_of_bounds).unwrap().current().caption,
            "第二幅"
        );
        let negative = json!({"images":["a","b"],"index":-1});
        assert_eq!(Lightbox::new(&negative).unwrap().index, 0);
    }

    #[test]
    fn copy_targets_the_current_public_original_or_the_source_post_never_the_proxy() {
        let media = "http://127.0.0.1:2345/media/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "https://i0.hdslb.com/bfs/example.jpg";
        let pictures = json!([{"url":media,"originalUrl":source}, {"url":media}]);
        let Action::Go(mut route) = image_link(list(&pictures), 0, &json!("378")) else {
            panic!()
        };
        use crate::bindings::view::{Composition, Row};
        let plan: Composition = crate::script::Script::new()
            .unwrap()
            .program()
            .composition(&json!({"route":"image","w":800,"h":640,"params":{},"snapshot":{}}))
            .unwrap();
        let Row::Lightbox { controls } = &plan.rows[0] else {
            panic!("missing photo controls")
        };
        assert!(controls.arrows);
        let post = copy_link("复制动态链接", "https://t.bilibili.com/378");
        assert_eq!(
            Lightbox::new(&route.params).unwrap().links(controls),
            vec![copy_link("复制原图链接", source), post.clone()]
        );
        let next = image_step(&route, 1);
        apply_image_action(&mut route, next);
        assert_eq!(
            Lightbox::new(&route.params).unwrap().links(controls),
            vec![post]
        );
        assert!(
            Lightbox::new(&json!({"url":media}))
                .unwrap()
                .links(controls)
                .is_empty()
        );
        assert_eq!(
            Lightbox::new(&json!({"url":source}))
                .unwrap()
                .links(controls),
            vec![copy_link("复制原图链接", source)]
        );
    }

    #[test]
    fn only_trusted_https_destinations_are_offered_to_the_external_opener() {
        for url in [
            "https://bilibili.com/",
            "https://space.bilibili.com/123",
            "https://b23.tv/abc",
            "https://www.b23.tv/a",
        ] {
            assert_eq!(
                external_link(url),
                Action::Run("ui.openUrl", json!({"url":url}))
            );
        }
        for url in [
            "http://bilibili.com/",
            "http://www.bilibili.com/video/BV1abcdefgh9",
            "https://bilibili.com.invalid/",
            "https://bilibili.com:8443/a",
            "https://foo.b23.tv/a",
            "https://other.example/path?q=1#section",
        ] {
            assert_eq!(
                external_link(url),
                Action::Menu(vec![copy_link("复制链接", url)])
            );
            assert!(!BILI_LINK.is_match(url));
        }
        for url in [
            "https://name:secret@www.bilibili.com/",
            "https://bilibili.com@invalid.test/",
            "http://127.0.0.1:8000/media/private",
            "http://[::1]:8000/media/private",
            "http://localhost:8000/media/private",
            "file:///tmp/test",
            "javascript:alert(0)",
        ] {
            assert_eq!(external_link(url), Action::None);
        }
        assert!(BILI_LINK.is_match("https://www.bilibili.com/video/BV1abcdefgh9"));
    }

    #[test]
    fn loaded_raster_updates_the_retained_hit_shape_and_leaves_the_backdrop_tappable()
    -> anyhow::Result<()> {
        use crate::scene::Scene;
        use lim_ui_core::{UiEngine, ViewportId};
        use skia_safe::{Size, surfaces};
        let vp = ViewportId(0);
        let mut engine = UiEngine::new();
        let mut scene = Scene::new(&mut engine, vp)?;
        engine.set_viewport_size(vp, Size::new(800., 600.), 1.)?;
        let layer = scene.layer(&mut engine, scene.root, 800., 600.);
        let backdrop = scene.add(
            &mut engine,
            layer,
            Rect::from_wh(800., 600.),
            Default::default(),
        );
        scene.actions.insert(backdrop, Action::Back);
        scene.viewer.mount(Rect::from_wh(800., 540.), 0, 1, true);
        let slide = scene.viewer.slide([0.; 2], 0);
        let node = crate::ui::mount_viewer_image(
            &mut engine,
            &mut scene,
            layer,
            "fixture",
            800.,
            600.,
            ImageRole::Viewer,
            move |slot| slide.geometry(slot),
        )
        .unwrap();
        scene.actions.insert(node, Action::None);
        let slot = scene.images[0].slot;
        let mut wide = surfaces::raster_n32_premul((320, 180)).unwrap();
        engine.set_slot(slot, Some(wide.image_snapshot()))?;
        assert_eq!(
            scene.action_at(&mut engine, 400., 266.).unwrap(),
            Action::None
        );
        assert_eq!(
            scene.action_at(&mut engine, 585., 266.).unwrap(),
            Action::None
        );
        assert_eq!(
            scene.action_at(&mut engine, 400., 40.).unwrap(),
            Action::Back
        );
        let mut tall = surfaces::raster_n32_premul((180, 320)).unwrap();
        engine.set_slot(slot, Some(tall.image_snapshot()))?;
        assert_eq!(
            scene.action_at(&mut engine, 585., 266.).unwrap(),
            Action::Back
        );
        assert_eq!(
            scene.action_at(&mut engine, 400., 136.).unwrap(),
            Action::None
        );
        scene.teardown(&mut engine)?;
        Ok(())
    }

    #[test]
    fn filters_keep_the_subject_and_drop_pagination() {
        let route = Route::new(
            "space",
            json!({"mid":"378","tab":"followings","keyword":"旧","offset":"cursor","next":9,"cursor":4,"page":2}),
        );
        let result = filter(&route, json!({"tab":"followers","keyword":null}));
        assert_eq!(
            result,
            Action::Replace(Route::new("space", json!({"mid":"378","tab":"followers"})))
        );
        assert!(is_drawer(&route));
        assert!(!is_drawer(&Route::new("space", json!({"tab":"videos"}))));
    }

    #[test]
    fn article_comments_preserve_the_feed_target_as_a_string() {
        let route = Route::new(
            "dynamic",
            json!({"dynamicId":"1789727054029837231","commentIdStr":"1789727054029837232","commentType":17,"authorMid":"398","commentCount":31}),
        );
        let page = Page {
            extra: json!({"article":{"title":"正文"}}),
            ..Default::default()
        };
        let plan = crate::script::Script::new().unwrap().program()
            .social_controls::<Controls>(&json!({"tab":"","mode":"","order":"","signedIn":true,"pending":false,"authKnown":true,"owner":false,"collection":false})).unwrap();
        for id in [json!("dyn-draw-2"), json!(u64::MAX)] {
            for liked in [true, false] {
                assert_eq!(
                    plan.like(&json!({"id": id, "liked": liked})),
                    Action::Run("dynamic.like", json!({"dynamicId":id, "like":!liked})),
                );
            }
        }
        for invalid in [Value::Null, json!(" "), json!(false), json!([])] {
            assert_eq!(plan.like(&json!({"id":invalid})), Action::None);
        }
        let card = post_link(
            &plan.post,
            &json!({"id":"dyn-draw-2","kind":"draw"}),
            PostLink::Dynamic,
        );
        assert!(
            matches!(card,Action::Go(ref dest) if dest.name=="dynamic" && dest.params["dynamicId"]=="dyn-draw-2")
        );
        let action = post_link(
            &plan.post,
            &article_info(&page, &route),
            PostLink::TypedComments,
        );
        assert_eq!(
            action,
            go(
                "comments",
                json!({"oidStr":"1789727054029837232","replyType":17,"authorMid":"398","commentCount":31})
            )
        );
        let video = json!({"kind":"av","commentType":1,"video":{"bvid":"BV1a","authorId":"398"}});
        let action = post_link(&plan.post, &video, PostLink::VideoComments);
        assert_eq!(
            action,
            go(
                "detail",
                json!({
                    "videoId": "BV1a",
                    "tab": "comments",
                    "watchSide": "comments",
                    "watchMobile": "comments",
                    "tile": video["video"],
                    "authorId": "398",
                })
            )
        );
        assert!(!is_drawer(&route));
        assert!(!is_drawer(&Route::new("comments", json!({"oidStr":"1"}))));
    }
}

/// Temporary M5 clip grid helper isolated inside `social_ui.rs` (deleted in Wave 4
/// together with `social_ui.rs` once Following/Space migrate to pure TS).
mod social_tiles {
    use crate::model::{Action, Card, Route};
    use crate::ui::Ui;
    use chrono::{DateTime, Datelike, Local, NaiveDate};
    use serde_json::{Value, json};
    use skia_safe::{
        Color, FontStyle, Rect,
        font_style::{Slant, Width},
        textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextDecoration, TextStyle},
    };
    use std::rc::Rc;

    const MOBILE: f32 = crate::chrome_metrics::NARROW;
    const COVER_RATIO: f32 = 9.0 / 16.0;

    const fn layout_px(dp: f32) -> f32 {
        (dp * 64.0) as i32 as f32 / 64.0
    }

    fn ink(ui: &Ui<'_>) -> Color {
        if ui.p.dark { Color::from_rgb(238, 238, 238) } else { ui.p.ink }
    }

    fn muted(ui: &Ui<'_>) -> Color {
        if ui.p.dark { Color::from_rgb(154, 154, 154) } else { ui.p.muted }
    }

    fn string(v: &Value) -> &str {
        v.as_str().unwrap_or_default().trim()
    }

    fn count_label(n: u64) -> String {
        let (divisor, unit) = match n {
            100_000_000.. => (100_000_000.0, "亿"),
            10_000.. => (10_000.0, "万"),
            _ => return n.to_string(),
        };
        let value = n as f64 / divisor;
        let tenths = (value * 10.0).floor();
        let rounded = tenths as u64 + u64::from(value.mul_add(10.0, -tenths) >= 0.5);
        format!("{}.{}{unit}", rounded / 10, rounded % 10)
    }

    fn text_style(size: f32, leading: f32, weight: i32, color: Color) -> TextStyle {
        let mut style = TextStyle::new();
        style
            .set_font_families(crate::ui::FONT_FAMILIES)
            .set_locale("zh-CN")
            .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
            .set_font_size(size)
            .set_height(leading)
            .set_height_override(true)
            .set_half_leading(true)
            .set_color(color);
        style
    }

    fn baseline_offset(p: &Paragraph, line_height: f32) -> f32 {
        let (_, metrics) = p.get_font_at(0).metrics();
        let ascent = (-metrics.ascent).round();
        let descent = metrics.descent.round();
        let leading = line_height - ascent - descent;
        ascent + (leading * 0.5).floor() - p.alphabetic_baseline().round()
    }

    fn shape_label(ui: &Ui<'_>, text: &str, width: f32, style: &TextStyle) -> Rc<Paragraph> {
        ui.scene.tile_labels.layout(text, width, style, || {
            let mut p = ParagraphStyle::new();
            p.set_text_style(style)
                .set_max_lines(1)
                .set_ellipsis("…")
                .set_apply_rounding_hack(false);
            ParagraphBuilder::new(&p, ui.fonts.clone()).add_text(text).build()
        })
    }

    fn draw_label(ui: &mut Ui<'_>, text: &str, x: f32, y: f32, max_w: f32, h: f32, style: &TextStyle) -> f32 {
        if text.is_empty() || max_w <= 0. {
            return 0.;
        }
        let natural = shape_label(ui, text, 1e6, style);
        let w = ((natural.longest_line() * 64.0).ceil() / 64.0).min(max_w);
        let paragraph = if w < natural.longest_line() { shape_label(ui, text, w, style) } else { natural };
        let lh = layout_px(style.font_size() * style.height());
        let dy = (h - lh) * 0.5 + baseline_offset(&paragraph, lh);
        ui.paint(x, y, w, h, |canvas| paragraph.paint(canvas, (0.0, dy)));
        w
    }

    fn grid_layout(viewport: f32, width: f32) -> (usize, f32, f32, f32) {
        let column_gap = if viewport <= MOBILE { 12. } else { 16. };
        let max_cols = if viewport <= MOBILE { 2 } else if viewport < 1280. { 4 } else { 5 };
        let columns = if viewport <= MOBILE && width >= 268. {
            2
        } else {
            (((width + column_gap) / (196. + column_gap)).floor() as usize).clamp(1, max_cols)
        };
        let cell = (width - column_gap * (columns - 1) as f32) / columns as f32;
        let row_gap = if viewport <= MOBILE { 20. } else { 24. };
        (columns, cell, column_gap, row_gap)
    }

    fn publication(item: &Value) -> Option<NaiveDate> {
        let ts = ["pubdate", "pubTs"].iter().find_map(|key| {
            let v = &item[*key];
            v.as_i64().or_else(|| string(v).parse().ok()).filter(|&n| n > 0)
        })?;
        let seconds = if ts >= 1_000_000_000_000 { ts / 1000 } else { ts };
        DateTime::from_timestamp(seconds, 0).map(|dt| dt.with_timezone(&Local).date_naive())
    }

    pub(super) fn grid(ui: &mut Ui<'_>, cards: &[Card], x: f32, y: f32, w: f32) -> f32 {
        if w <= 0.0 || cards.is_empty() {
            return 0.0;
        }
        let (columns, cell, col_gap, row_gap) = grid_layout(ui.w, w);
        let year = Local::now().year();
        let mobile = ui.w <= MOBILE;
        let title_size = if mobile { 13.44 } else { 14.0 };
        let title_lead = if mobile { 1.42 } else { 1.45 };
        let meta_size = if mobile { 11.5 } else { 13.0 };
        let meta_h = layout_px(if mobile { 12. * 1.4 } else { 13. * 1.4 });
        let cover_h = layout_px(cell * COVER_RATIO);
        let mut bottom = y;
        for chunk in cards.chunks(columns) {
            let top = if bottom > y { bottom + row_gap } else { y };
            let mut row_bottom = top + cover_h + 8. + layout_px(title_size * title_lead) * 2. + 4. + meta_h;
            if !ui.visible_band(top, row_bottom - top) {
                bottom = row_bottom;
                continue;
            }
            for (col, card) in chunk.iter().enumerate() {
                let left = x + col as f32 * (cell + col_gap);
                let cover = Rect::from_xywh(left, top, cell, cover_h);
                let params = match &card.action {
                    Action::Go(r) | Action::Replace(r) if r.name == "detail" => &r.params,
                    _ => &Value::Null,
                };
                let item = &params["tile"];
                let mut decor = crate::scene::CoverDecor {
                    border: if ui.p.dark { Color::WHITE } else { Color::from_rgb(15, 23, 42) }.with_a(20),
                    ..Default::default()
                };
                let bstyle = text_style(11., 1.35, 550, Color::WHITE);
                if !card.badge.is_empty() {
                    let p = shape_label(ui, &card.badge, cell - 12., &bstyle);
                    let bw = ((p.longest_line() * 64.0).ceil() / 64.0 + 12.).min(cell - 12.);
                    let bh = layout_px(11. * 1.35) + 4.;
                    let dy = (bh - layout_px(11. * 1.35)) * 0.5 + baseline_offset(&p, layout_px(11. * 1.35));
                    decor.right = crate::scene::CoverBadge::new((bw, bh), (6., 6.), 6., Color::from_argb(184, 14, 15, 18), move |c| {
                        p.paint(c, (6., dy));
                    });
                }
                if let Some(n) = item["playCount"].as_u64() {
                    let txt = count_label(n);
                    let p = shape_label(ui, &txt, cell - 30., &bstyle);
                    let bw = ((p.longest_line() * 64.0).ceil() / 64.0 + 23.).min(cell - 12.);
                    let bh = layout_px(11. * 1.35) + 4.;
                    let dy = (bh - layout_px(11. * 1.35)) * 0.5 + baseline_offset(&p, layout_px(11. * 1.35));
                    decor.left = crate::scene::CoverBadge::new((bw, bh), (6., 6.), 6., Color::from_argb(184, 14, 15, 18), move |c| {
                        crate::icons::draw(c, "play", 4., (bh - 12.) * 0.5, 12., Color::WHITE);
                        p.paint(c, (17., dy));
                    });
                }
                ui.decorated_cover(card, cover, 16., decor);
                let cap_y = cover.bottom + 8.;
                let tstyle = text_style(title_size, title_lead, 500, ink(ui));
                let title_p = ui.scene.tile_captions.layout(&card.title, cell, &(mobile, None::<usize>, false, ink(ui), muted(ui)), || {
                    let mut ps = ParagraphStyle::new();
                    ps.set_text_style(&tstyle).set_max_lines(2).set_ellipsis("…").set_apply_rounding_hack(false);
                    ParagraphBuilder::new(&ps, ui.fonts.clone()).add_text(&card.title).build()
                });
                let line_h = layout_px(title_size * title_lead);
                let th = title_p.line_number().min(2) as f32 * line_h;
                let base = baseline_offset(&title_p, line_h);
                ui.paint(left, cap_y, cell, th, |c| title_p.paint(c, (0., base)));
                let my = cap_y + th + 4.;
                let space_tab = ui.route.name == "space" && matches!(string(&ui.route.params["tab"]), "" | "videos");
                let selected_up = ui.route.name == "following" && !ui.route.params["hostMid"].is_null() && ui.route.params["hostMid"] != 0;
                let author = if !item.is_object() { card.meta.as_str() } else if space_tab || selected_up { "" } else { string(&item["creator"]) };
                let mut avail = cell;
                if let Some(d) = publication(item) {
                    let ds = d.format(if d.year() == year { "%m-%d" } else { "%y-%m-%d" }).to_string();
                    let dstyle = text_style(meta_size, 1.4, 400, muted(ui));
                    let p = shape_label(ui, &ds, cell, &dstyle);
                    let dw = ((p.longest_line() * 64.0).ceil() / 64.0).min(cell);
                    draw_label(ui, &ds, left + cell - dw, my, dw, meta_h, &dstyle);
                    avail -= dw + 6.;
                }
                let mid = item["authorId"].as_u64().or_else(|| string(&item["authorId"]).parse().ok()).filter(|n| *n != 0);
                if !author.is_empty() && avail > 0. {
                    let mut astyle = text_style(meta_size, 1.4, 400, muted(ui));
                    if mid.is_some() && ui.hovered(left, my, avail, meta_h) {
                        astyle.set_color(ink(ui));
                        astyle.set_decoration_type(TextDecoration::UNDERLINE);
                        astyle.set_decoration_color(ink(ui));
                    }
                    let aw = draw_label(ui, author, left, my, avail, meta_h, &astyle);
                    if let Some(mid) = mid {
                        ui.hit(left, my, aw, meta_h, Action::Go(Route::new("space", json!({"mid": mid}))));
                    }
                }
                row_bottom = row_bottom.max(my + meta_h);
                if !matches!(card.action, Action::None) {
                    let video_id = string(&params["videoId"]);
                    let menu = (!video_id.is_empty()).then(|| {
                        let bvid = string(&item["bvid"]);
                        Action::Run("ui.tile", json!({
                            "videoId": video_id,
                            "bvid": if bvid.is_empty() { video_id } else { bvid },
                            "aid": item["aid"],
                            "partId": if item["partId"].is_null() { &params["partId"] } else { &item["partId"] },
                            "title": card.title,
                            "authorName": item["creator"],
                            "authorId": if item["authorId"].is_null() { &params["authorId"] } else { &item["authorId"] },
                            "coverUrl": card.cover,
                            "durationMs": item["durationMs"].as_u64().unwrap_or(0),
                            "anchorRect": {"left": left, "top": top, "right": left + cell, "bottom": row_bottom, "width": cell, "height": row_bottom - top}
                        }))
                    });
                    ui.context_hit(Rect::from_xywh(left, top, cell, row_bottom - top), card.action.clone(), menu);
                }
            }
            bottom = row_bottom;
        }
        (bottom - y) + row_gap
    }

    pub(super) fn placeholders(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, count: usize) -> f32 {
        if w <= 0.0 {
            return 0.0;
        }
        let (columns, cell, col_gap, row_gap) = grid_layout(ui.w, w);
        let cols = columns.max(1);
        let total = count.max(cols).div_ceil(cols) * cols;
        let cover_h = layout_px(cell * COVER_RATIO);
        let caption_h = if ui.w <= MOBILE { 54.0 } else { 58.0 };
        let mut top = y;
        let mut bottom = y;
        for i in 0..total {
            let col = i % cols;
            if col == 0 && i != 0 {
                top = bottom + row_gap;
            }
            let left = x + col as f32 * (cell + col_gap);
            bottom = bottom.max(top + cover_h + 8. + caption_h);
            if !ui.visible_band(top, bottom - top) {
                continue;
            }
            ui.rect(left, top, cell, cover_h, 16.0, ui.p.soft);
            let cy = top + cover_h + 8.;
            ui.rect(left, cy + 2., cell, layout_px(12.8), 6., ui.p.soft);
            ui.rect(left, cy + 20., layout_px(cell * 0.72), layout_px(12.8), 6., ui.p.soft);
            ui.rect(left, cy + 39., layout_px(cell * 0.48), layout_px(11.2), 5.5, ui.p.soft);
        }
        (bottom - y) + row_gap
    }
}
