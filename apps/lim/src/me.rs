//! Account hub. An unauthed session can still use the local library.
use crate::{
    chrome,
    model::{Action, Block, Card, Page, Route},
    ui::Ui,
};

fn go(name: &'static str) -> Action {
    Action::Go(Route::root(name))
}
pub(crate) fn render(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let ph = ui.w <= chrome::NARROW;
    let gap = if ui.w >= 1280. { 32. } else { 24. };
    let user = &ui.auth["user"];
    let guest = ui.auth["status"] != "authenticated";
    let name = if guest {
        "登录"
    } else {
        user["name"].as_str().unwrap_or("我的账号")
    };
    let avatar = user["avatarResourceId"].as_str().unwrap_or_default();
    let p = ui.p;
    let d = if ph { 64. } else { 72. };
    let mut top = y + if ph { 12. } else { 16. };
    let [face, _, text, _, arrow] = crate::components::row(
        skia_safe::Rect::from_xywh(x, top, w, d),
        [Some(d), Some(16.), None, Some(12.), Some(20.)],
    );
    crate::components::avatar(
        ui,
        face.left,
        face.top,
        d,
        if guest { "" } else { avatar },
        crate::components::Avatar::Profile(p.surface),
    );
    ui.text(
        name,
        text.left,
        top + d / 2. - 31.,
        text.width(),
        22.,
        true,
        p.ink,
        1,
    );
    ui.text(
        if guest {
            "登录后同步观看记录和收藏"
        } else {
            "查看个人主页"
        },
        text.left,
        top + d / 2. + 5.,
        text.width(),
        14.,
        false,
        p.muted,
        1,
    );
    ui.icon("chevron", arrow.left, arrow.center_y() - 10., 20., p.muted);
    ui.hit(x, top, w, d, Action::Go(chrome::account(ui.auth)));
    top += d + gap;
    ui.rect(x, top, w, 96., 20., p.surface);
    let cell = w / 4.;
    for (i, (key, label)) in [
        ("history", "历史"),
        ("favorites", "收藏"),
        ("later", "稍后再看"),
        ("downloads", "离线缓存"),
    ]
    .iter()
    .enumerate()
    {
        let left = x + i as f32 * cell;
        ui.icon(key, left + cell / 2. - 13., top + 22., 26., p.ink);
        ui.center(
            label,
            left,
            top + 50.,
            cell,
            30.,
            if cell < 65. { 12. } else { 14. },
            false,
            p.ink,
        );
        ui.hit(left, top, cell, 96., go(key));
    }
    top += 96. + gap;
    if !page.blocks.is_empty() {
        ui.text("最近观看", x, top, w - 72., 18., true, p.ink, 1);
        ui.text("全部", x + w - 50., top + 4., 32., 13., false, p.muted, 1);
        ui.icon("chevron", x + w - 16., top + 6., 16., p.muted);
        ui.hit(x + w - 64., top - 10., 64., 44., go("history"));
        top += 40.;
        let n = if ui.w < 1280. { 4. } else { 5. };
        let cw = if ph { 156. } else { (w - (n - 1.) * 16.) / n };
        let ch = cw * 9. / 16.;
        ui.hscroll("me.recent", x, top, w, ch + 54., |ui| {
            let mut left = 0.;
            for (i, b) in page.blocks.iter().enumerate() {
                if let Block::Row {
                    title,
                    image,
                    action,
                    ..
                } = b
                {
                    let v = &page.extra["recent"][i];
                    let pos = v["positionMs"].as_u64().unwrap_or_default();
                    let dur = v["durationMs"].as_u64().unwrap_or_default();
                    let card = Card {
                        title: title.clone(),
                        cover: image.clone(),
                        action: action.clone(),
                        meta: String::new(),
                        badge: String::new(),
                    };
                    ui.cover(&card, left, 0., cw, ch, 16.);
                    if dur > 0 {
                        ui.rect(
                            left + 10.,
                            ch - 6.,
                            cw - 20.,
                            2.,
                            1.,
                            skia_safe::Color::WHITE.with_a(110),
                        );
                        ui.rect(
                            left + 10.,
                            ch - 6.,
                            (cw - 20.) * pos.min(dur) as f32 / dur as f32,
                            2.,
                            1.,
                            skia_safe::Color::WHITE,
                        );
                    }
                    ui.text(title, left, ch + 8., cw, 14., false, p.ink, 2);
                    ui.hit(left, 0., cw, ch + 52., action.clone());
                    left += cw + if ph { 12. } else { 16. };
                }
            }
            left
        });
        top += ch + 54. + gap;
    }
    ui.rect(x, top, w, 120., 20., p.surface);
    for (key, label) in [("plugins", "插件管理"), ("settings", "设置")] {
        ui.icon(key, x + 18., top + 19., 22., p.ink);
        ui.text(label, x + 54., top + 18., w - 96., 16., false, p.ink, 1);
        ui.icon("chevron", x + w - 36., top + 21., 18., p.muted);
        ui.hit(x, top, w, 60., go(key));
        top += 60.;
        if key == "plugins" {
            ui.rect(x + 54., top, w - 70., 1., 0., p.line)
        }
    }
    top - y
}
