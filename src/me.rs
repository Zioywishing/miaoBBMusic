//! Account hub. An unauthed session can still use the local library.
use crate::{
    chrome,
    model::{Action, Block, Card, Page, Route},
    ui::Ui,
};

fn go(name: &'static str) -> Action {
    Action::Go(Route::root(name))
}
use crate::bindings::view::{Link, Profile};
pub(crate) fn profile(ui: &mut Ui<'_>, style: &Profile, x: f32, top: f32, w: f32) -> f32 {
    let user = &ui.auth["user"];
    let name = if style.guest {
        &style.title
    } else {
        user["name"].as_str().unwrap_or(&style.title)
    };
    let avatar = user["avatarResourceId"].as_str().unwrap_or_default();
    let p = ui.p;
    let d = style.height;
    let [face, _, text, _, arrow] = crate::components::row(
        skia_safe::Rect::from_xywh(x, top, w, d),
        [Some(d), Some(16.), None, Some(12.), Some(20.)],
    );
    crate::components::avatar(
        ui,
        face.left,
        face.top,
        d,
        if style.guest { "" } else { avatar },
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
        &style.caption,
        text.left,
        top + d / 2. + 5.,
        text.width(),
        14.,
        false,
        p.muted,
        1,
    );
    ui.icon("chevron", arrow.left, arrow.center_y() - 10., 20., p.muted);
    let route = match style.mid.parse::<u64>() {
        Ok(mid) if mid > 0 => Route::new("space", serde_json::json!({"mid":mid})),
        _ => Route::root("login"),
    };
    ui.hit(x, top, w, d, Action::Go(route));
    d
}
pub(crate) fn shortcuts(ui: &mut Ui<'_>, items: &[Link; 4], x: f32, top: f32, w: f32) -> f32 {
    let p = ui.p;
    ui.rect(x, top, w, 96., 20., p.surface);
    let shortcuts = crate::components::row(skia_safe::Rect::from_xywh(x, top, w, 96.), [None; 4]);
    for (slot, item) in shortcuts.into_iter().zip(items) {
        let key = item.dest.0;
        let label = &item.label;
        let cell = slot.width();
        ui.icon(key, slot.center_x() - 13., top + 22., 26., p.ink);
        ui.center(
            label,
            slot.left,
            top + 50.,
            cell,
            30.,
            if cell < 65. { 12. } else { 14. },
            false,
            p.ink,
        );
        ui.hit(slot.left, slot.top, cell, 96., go(key));
    }
    96.
}
pub(crate) fn recent(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    loading_recent: bool,
    n: f32,
) -> f32 {
    let p = ui.p;
    let ph = ui.w <= chrome::NARROW;
    let mut top = y;
    ui.text("最近观看", x, top, w - 72., 18., true, p.ink, 1);
    if loading_recent {
        ui.rect(x + w - 48., top + 6., 48., 14., 6., p.soft);
    } else {
        ui.text("全部", x + w - 50., top + 4., 32., 13., false, p.muted, 1);
        ui.icon("chevron", x + w - 16., top + 6., 16., p.muted);
        ui.hit(x + w - 64., top - 10., 64., 44., go("history"));
    }
    top += 40.;

    let cw = if ph { 156. } else { (w - (n - 1.) * 16.) / n };
    let ch = cw * 9. / 16.;
    let step_gap = if ph { 12. } else { 16. };
    ui.hscroll("me.recent", x, top, w, ch + 54., |ui| {
        let mut left = 0.;
        if loading_recent {
            for _ in 0..4 {
                ui.rect(left, 0., cw, ch, 16., p.soft);
                ui.rect(left, ch + 8., cw * 0.88, 14., 6., p.soft);
                ui.rect(left, ch + 28., cw * 0.56, 14., 6., p.soft);
                left += cw + step_gap;
            }
            return left;
        }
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
                left += cw + step_gap;
            }
        }
        left
    });
    top + ch + 54. - y
}
pub(crate) fn links(ui: &mut Ui<'_>, items: &[Link], x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    let mut top = y;
    ui.rect(x, top, w, items.len() as f32 * 60., 20., p.surface);
    for (i, item) in items.iter().enumerate() {
        let key = item.dest.0;
        let label = &item.label;
        let [_, icon_r, _, label_r, _, arrow_r, _] = crate::components::row(
            skia_safe::Rect::from_xywh(x, top, w, 60.),
            [
                Some(18.),
                Some(22.),
                Some(14.),
                None,
                Some(12.),
                Some(18.),
                Some(18.),
            ],
        );
        ui.icon(key, icon_r.left, icon_r.center_y() - 11., 22., p.ink);
        ui.text(
            label,
            label_r.left,
            top + 18.,
            label_r.width(),
            16.,
            false,
            p.ink,
            1,
        );
        ui.icon(
            "chevron",
            arrow_r.left,
            arrow_r.center_y() - 9.,
            18.,
            p.muted,
        );
        ui.hit(x, top, w, 60., go(key));
        top += 60.;
        if i + 1 < items.len() {
            ui.rect(x + 54., top, w - 70., 1., 0., p.line)
        }
    }
    top - y
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn recent_shelf_skeleton_matches_loaded_height_for_zero_jump() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let images = crate::images::Images::new(runtime.handle().clone()).unwrap();
        let route = Route::root("me");
        let settings = json!({});
        let auth = json!({"status":"authenticated","user":{"id":1,"name":"喵春"}});
        let loaded = Page {
            blocks: vec![Block::Row {
                title: "最近观看测试".into(),
                meta: String::new(),
                image: String::new(),
                action: Action::Go(Route::new("detail", json!({"videoId":"BV1"}))),
                buttons: vec![],
            }],
            extra: json!({"recent":[{"positionMs":10000,"durationMs":60000}]}),
            ..Page::default()
        };
        for w in [390., 1024., 1360.] {
            let run_once = |page: &Page, loading: bool| {
                let mut engine = lim_ui_core::UiEngine::new();
                let mut scene =
                    crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
                let parent = scene.layer(&mut engine, scene.root, w, 844.);
                let mut offsets = crate::scene::Offsets::new();
                let fonts = scene.fonts.clone();
                let mut ui = Ui {
                    window: None,
                    images: &images,
                    mouse: None,
                    engine: &mut engine,
                    scene: &mut scene,
                    parent,
                    offsets: &mut offsets,
                    fonts,
                    p: crate::ui::Palette::new(false),
                    w,
                    h: 844.,
                    route: &route,
                    settings: &settings,
                    following: None,
                    discussion: None,
                    auth: &auth,
                    loading,
                    pending: false,
                    appending: false,
                    draft: "",
                    position_ms: 0,
                    editing: false,
                    preedit: "",
                    select_all: false,
                    cursor: 0,
                };
                let composition:crate::bindings::view::Composition=ui.scene.script.program().composition(&json!({
                    "route":"me","w":w,"loading":loading,
                    "snapshot":{"empty":page.blocks.is_empty(),"pending":loading,"authenticated":false,"userId":"0"}
                })).unwrap();
                let mut y = 0.;
                use crate::bindings::view::Row;
                for row in composition.rows {
                    y += match row {
                        Row::Profile(ref style) => profile(&mut ui, style, 16., y, w - 32.),
                        Row::Gap { height } => height,
                        Row::Shortcuts { ref items } => shortcuts(&mut ui, items, 16., y, w - 32.),
                        Row::Recent { pending, columns } => {
                            recent(&mut ui, page, 16., y, w - 32., pending, columns)
                        }
                        Row::Links { ref items } => links(&mut ui, items, 16., y, w - 32.),
                        _ => panic!("unexpected account component"),
                    }
                }
                y
            };
            let loading_h = run_once(&Page::default(), true);
            let loaded_h = run_once(&loaded, false);
            assert!(
                (loading_h - loaded_h).abs() < 0.01,
                "me hub jumped at width {w}: loading={loading_h}, loaded={loaded_h}"
            );
        }
    }
}
