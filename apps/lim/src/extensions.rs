//! Android audio extensions are separate packages. A private LIM view can only
//! change its own parameters or run its own declared tasks. Playback, navigation,
//! authorization and file access stay with the host.
use crate::{
    extension_panel::{Frame, Interaction, Panel},
    model::{Action, Route},
    ui::Ui,
};
use serde_json::{Value, json};
use std::time::Instant;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn target(item: &Value) -> Value {
    json!({"id":item["id"],"revision":item["revision"]})
}
fn find<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    list(&state["items"])
        .iter()
        .find(|i| !id.is_empty() && i["id"] == id)
}
fn same(a: &Value, b: &Value) -> bool {
    a["id"] == b["id"] && a["revision"] == b["revision"] && !s(&a["revision"]).is_empty()
}
fn status(item: &Value) -> &'static str {
    if !s(&item["error"]).is_empty() {
        "需要检查"
    } else if item["running"] == true {
        "处理中"
    } else if item["connected"] == true && item["stats"]["ready"] == true {
        "已启用"
    } else if item["enabled"] == true {
        "连接中"
    } else {
        "未启用"
    }
}
fn parameter(item: &Value, index: usize, value: f32) -> Action {
    if !value.is_finite() || index >= list(&item["parameters"]).len() {
        return Action::None;
    }
    let mut arg = target(item);
    arg["index"] = index.into();
    arg["value"] = value.clamp(0., 1.).into();
    Action::Run("extension.set", arg)
}
fn task(item: &Value, id: &str) -> Action {
    if !list(&item["tasks"]).iter().any(|t| t["id"] == id) || item["running"] == true {
        return Action::None;
    }
    let mut arg = target(item);
    arg["task"] = id.into();
    Action::Run("extension.run", arg)
}

struct Session {
    key: Value,
    panel: Result<Panel, String>,
    last_input: Option<(Value, f32, f32)>,
    frame: Option<Frame>,
}
#[derive(Default)]
pub(crate) struct Extensions {
    state: Value,
    pub(crate) drawer_id: String,
    pub(crate) next_stats: Option<Instant>,
    session: Option<Session>,
}
impl Extensions {
    pub fn connected(&self) -> bool {
        list(&self.state["items"])
            .iter()
            .any(|p| p["connected"] == true && p["enabled"] == true)
    }
    pub fn items(&self) -> &[Value] {
        list(&self.state["items"])
    }
    pub fn update(&mut self, state: Value) -> bool {
        if state == self.state {
            return false;
        }
        if let Some(old) = &self.session
            && !find(&state, s(&old.key["id"]))
                .is_some_and(|i| i["enabled"] == true && same(i, &old.key))
        {
            self.session = None;
        }
        self.state = state;
        true
    }
    pub fn accepts(&self, arg: &Value) -> bool {
        find(&self.state, s(&arg["id"])).is_some_and(|i| same(i, arg))
    }
    pub fn release(&mut self) {
        self.session = None;
        self.next_stats = None;
    }
    pub fn sync_panel(
        &mut self,
        id: &str,
        load: impl FnOnce(&Value) -> Result<String, String>,
    ) -> bool {
        let Some(item) = find(&self.state, id).filter(|item| item["enabled"] == true) else {
            return self.session.take().is_some();
        };
        if self
            .session
            .as_ref()
            .is_some_and(|old| same(item, &old.key))
        {
            return false;
        }
        let key = target(item);
        let panel = load(&key).and_then(|script| {
            if script.is_empty() || script.len() > 256 * 1024 {
                return Err("面板文件大小不正确".into());
            }
            Panel::new(&script).map_err(|e| format!("面板加载失败 · {e}"))
        });
        self.session = Some(Session {
            key,
            panel,
            last_input: None,
            frame: None,
        });
        true
    }
    pub fn page(
        &mut self,
        ui: &mut Ui<'_>,
        x: f32,
        y: f32,
        width: f32,
        dpr: f32,
        playing: bool,
    ) -> f32 {
        let w = width.min(640.);
        let x = x + (width - w) * 0.5;
        let id = if ui.route.name == "plugin" {
            s(&ui.route.params["id"])
        } else {
            ""
        }
        .to_owned();
        let title = if id.is_empty() {
            "音效与插件"
        } else {
            "播放器插件"
        };
        let top = y + 10.;
        ui.icon("back", x + 5., top + 12., 19., ui.p.ink);
        ui.hit(x - 8., top, 44., 44., Action::Back);
        ui.text(title, x + 38., top + 9., w - 114., 19., true, ui.p.ink, 1);
        ui.icon("refresh", x + w - 30., top + 12., 18., ui.p.muted);
        ui.hit(
            x + w - 44.,
            top,
            44.,
            44.,
            Action::Run("extension.refresh", Value::Null),
        );
        let mut cy = top + 60.;
        if id.is_empty() {
            cy += self.catalog(ui, x, cy, w, false);
            cy += 14.;
            ui.text("内置音效", x + 3., cy, w - 6., 13., true, ui.p.muted, 1);
            cy += 26.;
            for (id, name, note) in crate::plugin_support::BUILTINS {
                tile(
                    ui,
                    x,
                    cy,
                    w,
                    name,
                    note,
                    "",
                    Action::Go(Route::new("plugin", json!({"id":id}))),
                );
                cy += 76.;
            }
        } else {
            cy += self.detail(ui, &id, x, cy, w, dpr, playing);
        }
        cy - y + 28.
    }
    /// Returns the same extent during the bottom sheet's measurement and paint passes.
    pub fn catalog(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32, drawer: bool) -> f32 {
        let mut cy = y;
        ui.text(
            "独立插件",
            x + 3.,
            cy + 4.,
            w - 62.,
            13.,
            true,
            ui.p.muted,
            1,
        );
        if drawer {
            ui.icon("refresh", x + w - 26., cy + 1., 17., ui.p.muted);
            ui.hit(
                x + w - 46.,
                cy - 8.,
                46.,
                36.,
                Action::Run("extension.refresh", Value::Null),
            );
        }
        cy += 29.;
        let error = s(&self.state["error"]);
        if !error.is_empty() {
            cy += ui.text(error, x + 4., cy, w - 8., 13., false, ui.p.danger, 3) + 12.;
        }
        if self.items().is_empty() && error.is_empty() {
            let label = if self.state["loading"] == true {
                "正在查找本机插件…"
            } else {
                "安装音频插件 APK 后，返回这里即可启用。"
            };
            ui.rect(x, cy, w, 68., 12., ui.p.surface);
            ui.text(label, x + 14., cy + 15., w - 28., 13., false, ui.p.muted, 2);
            cy += 76.;
        }
        for item in self.items() {
            let note = format!("{}  ·  {}", s(&item["author"]), s(&item["version"]));
            let open = if drawer {
                Action::Run("extension.open", target(item))
            } else {
                Action::Go(Route::new(
                    "plugin",
                    json!({"id":item["id"],"extension":true}),
                ))
            };
            tile(ui, x, cy, w, s(&item["name"]), &note, status(item), open);
            cy += 76.;
        }
        cy - y + 4.
    }
    pub fn detail(
        &mut self,
        ui: &mut Ui<'_>,
        id: &str,
        x: f32,
        y: f32,
        w: f32,
        dpr: f32,
        playing: bool,
    ) -> f32 {
        let Some(item) = find(&self.state, id) else {
            ui.text(
                "未找到这个插件，请确认安装状态。",
                x + 5.,
                y,
                w - 10.,
                14.,
                false,
                ui.p.muted,
                2,
            );
            return 64.;
        };
        let enabled = item["enabled"] == true;
        let p = ui.p;
        let mut cy = y;
        let name = s(&item["name"]);
        let button = if enabled { "停用" } else { "启用" };
        ui.text(name, x + 3., cy + 2., w - 92., 17., true, p.ink, 1);
        ui.text(
            &format!("{}  ·  {}", s(&item["author"]), s(&item["version"])),
            x + 3.,
            cy + 29.,
            w - 92.,
            12.,
            false,
            p.muted,
            1,
        );
        let toggle = if enabled {
            Action::Run("extension.disable", target(item))
        } else {
            let prompt = if self.items().iter().any(|p| p["enabled"] == true) {
                "切换并允许新插件处理播放音频？将停止当前插件，可能短暂打开新插件。"
            } else {
                "允许插件接收和处理播放音频？系统可能短暂打开插件。可随时停用。"
            };
            Action::Confirm(
                prompt.into(),
                Box::new(Action::Run("extension.enable", target(item))),
            )
        };
        pill(ui, x + w - 76., cy + 2., 76., button, toggle, !enabled);
        cy += 54.;
        cy += ui.text(id, x + 3., cy, w - 6., 11., false, p.tertiary, 2) + 9.;
        let err = s(&item["error"]);
        if !err.is_empty() {
            cy += ui.text(err, x + 3., cy, w - 6., 13., false, p.danger, 3) + 9.;
        }
        if !enabled {
            cy += ui.text(
                s(&item["description"]),
                x + 3.,
                cy,
                w - 6.,
                14.,
                false,
                p.secondary,
                5,
            ) + 18.;
            cy+=ui.text("只启用你信任的插件。启用后将加载插件自带的 LIM 界面，关闭界面后音效和任务仍可运行。",x+3.,cy,w-6.,13.,false,p.muted,4);
            return cy - y + 16.;
        }
        let ready = item["connected"] == true && item["stats"]["ready"] == true;
        let state = if !ready {
            status(item).into()
        } else if item["running"] == true {
            "后台任务运行中".to_string()
        } else if playing && item["stats"]["frames"].as_u64().unwrap_or_default() > 0 {
            "正在处理播放音频".into()
        } else {
            "已连接，等待播放".into()
        };
        ui.text(&state, x + 3., cy, w - 6., 13., false, p.muted, 1);
        cy += 30.;
        if let Some(session) = &mut self.session
            && same(item, &session.key)
        {
            let model = json!({"dark":p.dark, "playing":playing, "values":item["values"],
                "running":item["running"]==true, "task":item["task"].as_object().cloned().unwrap_or_default(),
                "stats":item["stats"].as_object().cloned().unwrap_or_default()});
            let input = (model, w, dpr);
            if session.last_input.as_ref() != Some(&input)
                && let Ok(panel) = &mut session.panel
            {
                match panel.render(&input.0, w, dpr) {
                    Ok(frame) => {
                        session.frame = Some(frame);
                        session.last_input = Some(input);
                    }
                    Err(e) => {
                        session.panel = Err(format!("面板显示失败 · {e}"));
                        session.frame = None;
                    }
                }
            }
            if let Some(frame) = &session.frame {
                draw_panel(ui, item, frame, x, cy, w, ready);
                cy += frame.height + 14.;
            } else if let Err(msg) = &session.panel {
                cy += ui.text(msg, x + 3., cy, w - 6., 13., false, p.danger, 4) + 8.;
                pill(
                    ui,
                    x,
                    cy,
                    96.,
                    "重载面板",
                    Action::Run("extension.reload", target(item)),
                    false,
                );
                cy += 52.;
            }
        }
        if item["running"] == true {
            pill(
                ui,
                x,
                cy,
                96.,
                "取消任务",
                Action::Run("extension.cancel", target(item)),
                false,
            );
            cy += 52.;
        }
        cy - y + 8.
    }
}

fn pill(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, text: &str, action: Action, primary: bool) {
    let p = ui.p;
    ui.rect(x, y, w, 40., 20., if primary { p.cta } else { p.soft });
    ui.center(
        text,
        x,
        y,
        w,
        40.,
        14.,
        true,
        if primary { p.on_cta } else { p.ink },
    );
    ui.hit(x, y - 2., w, 44., action);
}
fn tile(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    note: &str,
    status: &str,
    action: Action,
) {
    let p = ui.p;
    ui.rect(x, y, w, 68., 12., p.surface);
    ui.border(x, y, w, 68., 12., p.line);
    let extra = if status.is_empty() { 0. } else { 68. };
    ui.text(
        title,
        x + 15.,
        y + 11.,
        w - 52. - extra,
        15.,
        true,
        p.ink,
        1,
    );
    ui.text(
        note,
        x + 15.,
        y + 37.,
        w - 52. - extra,
        12.,
        false,
        p.muted,
        1,
    );
    ui.center(status, x + w - 110., y, 76., 68., 12., false, p.secondary);
    ui.icon("arrow-right", x + w - 32., y + 25., 17., p.muted);
    ui.hit(x, y, w, 68., action);
}
fn draw_panel(ui: &mut Ui<'_>, item: &Value, frame: &Frame, x: f32, y: f32, w: f32, ready: bool) {
    let h = frame.height;
    ui.paint(x, y, w, h, |canvas| {
        canvas.save();
        canvas.clip_rect(
            skia_safe::Rect::from_wh(w, h),
            skia_safe::ClipOp::Intersect,
            false,
        );
        canvas.draw_picture(&frame.picture, None, None);
        canvas.restore();
    });
    if !ready {
        return;
    }
    for hit in &frame.hits {
        let [left, top, width, height] = hit.rect;
        if !hit.rect.iter().all(|n| n.is_finite())
            || width <= 0.
            || height <= 0.
            || left < 0.
            || top < 0.
            || left + width > w + 0.01
            || top + height > h + 0.01
        {
            continue;
        }
        let (x, y) = (x + left, y + top);
        let action = match &hit.action {
            Interaction::Slider(index) => {
                let index = *index;
                if index < list(&item["parameters"]).len() {
                    let mut arg = target(item);
                    arg["index"] = index.into();
                    ui.slider(x, y, width, height, move |v| {
                        let mut data = arg.clone();
                        data["value"] = v.clamp(0., 1.).into();
                        Action::Run("extension.set", data)
                    });
                }
                continue;
            }
            Interaction::Set(index, value) => parameter(item, *index, *value),
            Interaction::Task(id) => task(item, id),
            Interaction::Cancel if item["running"] == true => {
                Action::Run("extension.cancel", target(item))
            }
            Interaction::Cancel => Action::None,
        };
        if action != Action::None {
            ui.hit(x, y, width, height, action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({"id":"test.external","revision":"signed-1","enabled":true,"connected":true,
            "values":[0.5],"parameters":[{"id":"gain"}],"tasks":[{"id":"test"}]})
    }

    #[test]
    fn consent_and_panel_cache_are_bound_to_the_exact_install() {
        let mut host = Extensions::default();
        let item = sample();
        let key = target(&item);
        assert!(!host.accepts(&key));
        host.update(json!({"items":[item]}));
        assert!(host.accepts(&key) && host.connected());
        assert!(host.sync_panel("test.external", |_| Err("invalid".into())));
        assert!(!host.sync_panel("test.external", |_| panic!("failed panel mounted twice")));
        let mut replacement = item.clone();
        replacement["revision"] = "signed-2".into();
        host.update(json!({"items":[replacement]}));
        assert!(host.session.is_none() && !host.accepts(&key));
        replacement["enabled"] = false.into();
        host.update(json!({"items":[replacement]}));
        assert!(!host.sync_panel("test.external", |_| panic!("loaded without consent")));
        assert!(!host.connected());
    }

    #[test]
    fn interactions_are_limited_to_declared_parameters_and_tasks() {
        let mut item = sample();
        assert_eq!(parameter(&item, 1, 0.1), Action::None);
        assert_eq!(parameter(&item, 0, f32::NAN), Action::None);
        assert!(
            matches!(parameter(&item,0,1.5), Action::Run("extension.set",a)
            if a["value"]==1.0 && a["revision"]=="signed-1" && a["id"]=="test.external")
        );
        assert_eq!(task(&item, "settings.update"), Action::None);
        assert!(matches!(
            task(&item, "test"),
            Action::Run("extension.run", _)
        ));
        item["running"] = true.into();
        assert_eq!(task(&item, "test"), Action::None);
    }

    #[test]
    #[ignore = "Set PRISM_PANEL to the example's independently bundled panel.js"]
    fn independent_author_panel() -> anyhow::Result<()> {
        let mut panel = Panel::new(&std::fs::read_to_string(std::env::var("PRISM_PANEL")?)?)?;
        let mut state = json!({"values":[0.65,0.85],"playing":true,"stats":{"ready":true}});
        for (w, dpr) in [(320., 2.25), (640., 1.), (285., 3.), (320., 2.25)] {
            state["running"] = false.into();
            let first = panel.render(&state, w, dpr)?;
            assert_eq!(first.hits.len(), 6);
            assert!(
                first
                    .hits
                    .iter()
                    .any(|h| matches!(&h.action,Interaction::Task(id) if id=="profile"))
            );
            let slider = first
                .hits
                .iter()
                .find(|h| h.action == Interaction::Slider(0))
                .unwrap();
            assert!((slider.rect[2] - (w - 40.)).abs() < 1.);
            let mut surface =
                skia_safe::surfaces::raster_n32_premul((w as i32, first.height as i32)).unwrap();
            surface.canvas().draw_picture(&first.picture, None, None);
            let bg = surface.peek_pixels().unwrap().get_color((10, 40));
            assert_eq!(bg, skia_safe::Color::from_rgb(0x18, 0x1f, 0x2d));
            state["running"] = true.into();
            state["values"][0] = 0.2.into();
            let second = panel.render(&state, w, dpr)?;
            assert!(second.hits.iter().any(|h| h.action == Interaction::Cancel));
            state["task"] = json!({"rmsDb":-12.3,"peakDb":-7.5});
        }
        Ok(())
    }
}
