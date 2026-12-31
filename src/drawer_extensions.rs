//! Legacy drawer-only plugin list & detail UI used exclusively by `src/drawer.rs`
//! until M6 migrates the player drawer to TS Signals. Main `Plugins` and `Plugin`
//! pages are 100% pure TS Signals and never invoke this module.

#![forbid(unsafe_code)]

use crate::{
    extension_panel::{Frame, Interaction},
    extensions::{Extensions, PanelRenderState, consent, find, list, parameter, s, target, task},
    model::{Action, Button},
    ui::Ui,
};
use serde_json::Value;

#[derive(serde::Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum DrawerCatalogPart {
    Heading { label: String },
    Failure,
    Skeleton,
    Empty { label: String },
    Installed,
}

#[derive(serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) enum DrawerStatusSource {
    Status,
    Window,
    Model,
    Video,
    Text,
}

#[derive(serde::Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum DrawerPackagePart {
    Loading,
    Missing {
        label: String,
    },
    Heading,
    Error,
    Progress {
        label: String,
    },
    LockedModel {
        label: String,
    },
    Models {
        heading: String,
        downloaded: String,
        download: String,
        active: String,
        choose: String,
        remove: String,
        import: String,
    },
    Disabled {
        label: String,
    },
    Status {
        source: DrawerStatusSource,
        label: String,
    },
    FrameInfo,
    Retry {
        label: String,
    },
    Job {
        fallback: String,
        progress: bool,
        cancel: bool,
        button: Option<String>,
    },
    Commands,
    Controls {
        ready: bool,
    },
    Panel {
        ready: bool,
        reload: String,
    },
    Routing {
        ready: bool,
    },
    Order {
        label: String,
        up: Option<String>,
        down: Option<String>,
    },
    Cancel {
        label: String,
    },
    Space,
}

pub(crate) fn drawer_catalog_part(
    ext: &Extensions,
    ui: &mut Ui<'_>,
    view: &DrawerCatalogPart,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let mut cy = y;
    match view {
        DrawerCatalogPart::Heading { label } => {
            let [header_label, header_refresh] = crate::components::row(
                skia_safe::Rect::from_xywh(x, cy, w, 44.),
                [None, Some(44.)],
            );
            ui.text(
                label,
                header_label.left + 3.,
                cy + 12.,
                (header_label.width() - 6.).max(1.),
                13.,
                true,
                ui.p.muted,
                1,
            );
            crate::components::icon_button(
                ui,
                header_refresh,
                "refresh",
                18.,
                ui.p.muted,
                Action::Run("extension.refresh", Value::Null),
            );
            cy += 44.;
        }
        DrawerCatalogPart::Failure => {
            cy += ui.text(
                s(&ext.state["error"]),
                x + 4.,
                cy,
                w - 8.,
                13.,
                false,
                ui.p.danger,
                3,
            ) + 12.;
        }
        DrawerCatalogPart::Skeleton => {
            for _ in 0..2 {
                tile_skeleton(ui, x, cy, w);
                cy += 76.;
            }
        }
        DrawerCatalogPart::Empty { label } => {
            ui.rect(x, cy, w, 68., 20., ui.p.surface);
            ui.border(x, cy, w, 68., 20., ui.p.line);
            ui.text(label, x + 16., cy + 16., w - 32., 13., false, ui.p.muted, 2);
            cy += 76.;
        }
        DrawerCatalogPart::Installed => {
            for item in ext.items() {
                let view = &ext.view["items"][s(&item["id"])];
                let note = format!(
                    "{}  ·  {}  ·  {}",
                    s(&view["kind"]),
                    s(&view["origin"]),
                    s(&item["version"])
                );
                let open = if s(&view["drawer"]) == "extension" {
                    Action::Run("extension.open", target(item))
                } else {
                    Action::None
                };
                tile(
                    ui,
                    x,
                    cy,
                    w,
                    s(&item["name"]),
                    &note,
                    s(&view["status"]),
                    open,
                );
                cy += 76.;
            }
        }
    }
    cy - y
}

pub(crate) fn drawer_package_part(
    ext: &mut Extensions,
    ui: &mut Ui<'_>,
    id: &str,
    part: &DrawerPackagePart,
    [x, y, w]: [f32; 3],
    dpr: f32,
    playing: bool,
) -> f32 {
    use DrawerPackagePart::*;
    if matches!(part, Loading) {
        let [_, refresh_r, _, _] = crate::components::row(
            skia_safe::Rect::from_xywh(x, y, w, 48.),
            [None, Some(44.), Some(6.), Some(76.)],
        );
        crate::components::icon_button(
            ui,
            refresh_r,
            "refresh",
            18.,
            ui.p.muted,
            Action::Run("extension.refresh", Value::Null),
        );
        return detail_skeleton(ui, x, y, w);
    }
    if let Missing { label } = part {
        let [msg_r, refresh_r] =
            crate::components::row(skia_safe::Rect::from_xywh(x, y, w, 44.), [None, Some(44.)]);
        crate::components::icon_button(
            ui,
            refresh_r,
            "refresh",
            18.,
            ui.p.muted,
            Action::Run("extension.refresh", Value::Null),
        );
        ui.text(
            label,
            msg_r.left + 5.,
            y + 11.,
            (msg_r.width() - 10.).max(1.),
            14.,
            false,
            ui.p.muted,
            2,
        );
        return 64.;
    }
    let p = ui.p;
    if let Panel { ready, reload } = part {
        let item_clone = match find(&ext.state, id) {
            Some(i) => i.clone(),
            None => return 0.,
        };
        let mut cy = y;
        match ext.render_panel_session(id, w, dpr, p.dark, playing) {
            PanelRenderState::Ready { frame, mount, .. } => {
                draw_panel(ui, &item_clone, frame, x, cy, w, *ready, mount);
                cy += frame.height + 14.;
            }
            PanelRenderState::Error(msg) => {
                cy += ui.text(msg, x + 3., cy, w - 6., 13., false, p.danger, 4) + 8.;
                pill(
                    ui,
                    x,
                    cy,
                    96.,
                    reload,
                    Action::Run("extension.reload", target(&item_clone)),
                    false,
                );
                cy += 52.;
            }
            PanelRenderState::Loading => {
                cy += panel_skeleton(ui, x, cy, w);
            }
        }
        return cy - y;
    }

    let Some(item) = find(&ext.state, id) else {
        return 0.;
    };
    let enabled = item["enabled"] == true;
    let mut cy = y;
    let view = &ext.view["items"][id];
    let (_, ctrl_actions, _, ctrl_err, ctrl_task) = ext.controller_parts();

    match part {
        Loading | Missing { .. } | Panel { .. } => return 0.,
        Heading => {
            let [head_r, refresh_r, _, toggle_r] = crate::components::row(
                skia_safe::Rect::from_xywh(x, cy, w, 48.),
                [None, Some(44.), Some(6.), Some(76.)],
            );
            ui.text(
                s(&item["name"]),
                head_r.left + 3.,
                cy + 2.,
                (head_r.width() - 6.).max(1.),
                17.,
                true,
                p.ink,
                1,
            );
            ui.text(
                &format!("{}  ·  {}", s(&item["author"]), s(&item["version"])),
                head_r.left + 3.,
                cy + 29.,
                (head_r.width() - 6.).max(1.),
                12.,
                false,
                p.muted,
                1,
            );
            crate::components::icon_button(
                ui,
                refresh_r,
                "refresh",
                18.,
                p.muted,
                Action::Run("extension.refresh", Value::Null),
            );
            let toggle = match s(&view["toggle"]) {
                "modelCancel" => Action::Run("extension.modelCancel", target(item)),
                "disable" => Action::Run("extension.disable", target(item)),
                "enable" => {
                    let mut arg = target(item);
                    arg["model"] = item["selectedModel"].clone();
                    consent(s(&view["enable"]), "extension.enable", arg)
                }
                _ => Action::None,
            };
            pill(
                ui,
                toggle_r.left,
                cy + 4.,
                toggle_r.width(),
                s(&view["button"]),
                toggle,
                !enabled,
            );
            cy += 54.;
            cy += ui.text(id, x + 3., cy, w - 6., 11., false, p.tertiary, 2) + 9.;
        }
        Error => {
            cy += ui.text(s(&item["error"]), x + 3., cy, w - 6., 13., false, p.danger, 3) + 9.;
        }
        Progress { label } | LockedModel { label } => {
            let Some(current) = list(&item["models"])
                .iter()
                .find(|m| m["id"] == item["selectedModel"])
            else {
                return 0.;
            };
            if matches!(part, Progress { .. }) {
                let Some(percent) = item["modelProgress"].as_u64() else {
                    return 0.;
                };
                let note = format!("正在{label} {}  ·  {percent}%", s(&current["name"]));
                ui.text(&note, x + 3., cy, w - 6., 14., true, p.ink, 1);
                ui.rect(x + 3., cy + 30., w - 6., 4., 2., p.line);
                if percent > 0 {
                    ui.rect(
                        x + 3.,
                        cy + 30.,
                        (w - 6.) * percent as f32 / 100.,
                        4.,
                        2.,
                        p.cta,
                    );
                }
                cy += 52.;
            } else {
                let note = format!("{}  ·  {label}", s(&current["name"]));
                cy += ui.text(&note, x + 3., cy, w - 6., 13., false, p.secondary, 2) + 12.;
            }
        }
        Models {
            heading,
            downloaded,
            download,
            active: active_label,
            choose,
            remove,
            import,
        } => {
            let models = list(&item["models"]);
            let Some(current) = models.iter().find(|m| m["id"] == item["selectedModel"]) else {
                return 0.;
            };
            ui.text(heading, x + 3., cy, w - 6., 15., true, p.ink, 1);
            cy += 32.;
            for model in models {
                let selected = current["id"] == model["id"];
                let size = model["size_bytes"].as_f64().unwrap_or(0.) / 1e6;
                let state = if model["local"] == true {
                    downloaded
                } else {
                    download
                };
                let [info_r, _, pick_r] = crate::components::row(
                    skia_safe::Rect::from_xywh(x, cy, w, 46.),
                    [None, Some(8.), Some(76.)],
                );
                ui.text(
                    s(&model["name"]),
                    info_r.left + 3.,
                    cy,
                    (info_r.width() - 6.).max(1.),
                    14.,
                    selected,
                    p.ink,
                    1,
                );
                ui.text(
                    &format!("{size:.1} MB  ·  {state}"),
                    info_r.left + 3.,
                    cy + 23.,
                    (info_r.width() - 6.).max(1.),
                    12.,
                    false,
                    p.muted,
                    1,
                );
                let mut arg = target(item);
                arg["model"] = model["id"].clone();
                let pill_rect =
                    skia_safe::Rect::from_xywh(pick_r.left, cy + 1., pick_r.width(), 40.);
                let hit_rect =
                    skia_safe::Rect::from_xywh(pick_r.left, cy - 1., pick_r.width(), 44.);
                let tab = crate::tabs::TabItem::new(hit_rect, selected);
                crate::components::pill(
                    ui,
                    pill_rect,
                    if selected { p.cta } else { p.soft },
                    (!selected).then_some(p.line),
                );
                ui.center(
                    if selected { active_label } else { choose },
                    pill_rect.left,
                    pill_rect.top,
                    pill_rect.width(),
                    pill_rect.height(),
                    14.,
                    true,
                    if selected { p.on_cta } else { p.ink },
                );
                tab.hit(ui, || Action::Run("extension.modelSelect", arg));
                cy += 55.;
            }
            let mut arg = target(item);
            arg["model"] = current["id"].clone();
            let (label, action) = if !s(&view["modelRemove"]).is_empty() {
                (
                    remove,
                    consent(s(&view["modelRemove"]), "extension.modelRemove", arg),
                )
            } else {
                cy += ui.text(
                    s(&current["filename"]),
                    x + 3.,
                    cy,
                    w - 6.,
                    12.,
                    false,
                    p.muted,
                    2,
                ) + 8.;
                (import, Action::Run("extension.modelImport", arg))
            };
            pill(ui, x, cy, 132., label, action, false);
            cy += 56.;
        }
        Disabled { label } => {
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
            cy += ui.text(label, x + 3., cy, w - 6., 13., false, p.muted, 4) + 16.;
        }
        Status { source, label } => {
            let text = match source {
                DrawerStatusSource::Status => s(&view["status"]),
                DrawerStatusSource::Window => s(&item["stats"]["windowState"]),
                DrawerStatusSource::Model => s(&item["stats"]["modelState"]),
                DrawerStatusSource::Video => s(&item["videoStatus"]),
                DrawerStatusSource::Text => label,
            };
            ui.text(text, x + 3., cy, w - 6., 13., false, p.muted, 1);
            cy += 30.;
        }
        FrameInfo => {
            let video = &item["stats"];
            let detail = format!(
                "{} · 目标 {:.0} fps · 已插入 {} 帧 · 迟到 {} 帧",
                s(&video["detail"]),
                video["effectiveFps"].as_f64().unwrap_or(0.),
                video["inserted"].as_u64().unwrap_or(0),
                video["late"].as_u64().unwrap_or(0)
            );
            cy += ui.text(&detail, x + 3., cy, w - 6., 13., false, p.muted, 3) + 8.;
        }
        Retry { label } => {
            if let Some(e) = ctrl_err {
                cy += ui.text(e, x + 3., cy, w - 6., 13., false, p.danger, 3) + 8.;
                pill(
                    ui,
                    x,
                    cy,
                    112.,
                    label,
                    Action::Run("extension.reload", target(item)),
                    false,
                );
                cy += 52.;
            }
        }
        Job {
            fallback,
            progress,
            cancel,
            button,
        } => {
            let msg = if *progress {
                format!(
                    "{} · {:.0}%",
                    s(&ctrl_task["message"]),
                    ctrl_task["progress"].as_f64().unwrap_or(0.) * 100.
                )
            } else if fallback.is_empty() {
                s(&ctrl_task["message"]).to_owned()
            } else {
                fallback.clone()
            };
            cy += ui.text(
                &msg,
                x + 3.,
                cy,
                w - 6.,
                13.,
                false,
                if ctrl_task["failed"] == true {
                    p.danger
                } else {
                    p.muted
                },
                3,
            ) + 8.;
            if let Some(button) = button {
                let mut arg = target(item);
                arg[if *cancel {
                    "cancelTask"
                } else {
                    "saveArtifact"
                }] = true.into();
                pill(
                    ui,
                    x,
                    cy,
                    w,
                    button,
                    Action::Run("extension.controller", arg),
                    false,
                );
                cy += 50.;
            }
        }
        Commands => {
            for (key, label) in ctrl_actions {
                let mut arg = target(item);
                arg["action"] = key.clone().into();
                pill(
                    ui,
                    x,
                    cy,
                    w,
                    label,
                    Action::Run("extension.controller", arg),
                    true,
                );
                cy += 50.;
            }
        }
        Controls { ready } => cy += default_controls(ui, item, x, cy, w, *ready),
        Routing { ready } => {
            cy += if *ready {
                routing(ui, item, x, cy, w)
            } else {
                routing_skeleton(ui, x, cy, w)
            };
        }
        Order { label, up, down } => {
            cy += ui.text(label, x + 3., cy, w - 6., 13., true, p.ink, 1) + 8.;
            for (dx, delta, name) in [(0., -1, up), (100., 1, down)] {
                if let Some(name) = name {
                    let mut arg = target(item);
                    arg["delta"] = delta.into();
                    pill(
                        ui,
                        x + dx,
                        cy,
                        94.,
                        name,
                        Action::Run("extension.move", arg),
                        false,
                    );
                }
            }
            cy += 50.;
        }
        Cancel { label } => {
            pill(
                ui,
                x,
                cy,
                96.,
                label,
                Action::Run("extension.cancel", target(item)),
                false,
            );
            cy += 52.;
        }
        Space => cy += 8.,
    }
    cy - y
}

fn default_controls(ui: &mut Ui<'_>, item: &Value, x: f32, y: f32, w: f32, ready: bool) -> f32 {
    let mut cy = y;
    let alpha = if ready { 1. } else { 0.45 };
    let fade = |c: skia_safe::Color| c.with_a((c.a() as f32 * alpha).round() as u8);
    let presets = list(&item["presets"]);
    if !presets.is_empty() {
        let entries: Vec<_> = presets
            .iter()
            .map(|preset| {
                let mut arg = target(item);
                arg["values"] = preset["values"].clone();
                let selected = preset["values"].as_object().is_some_and(|map| {
                    map.iter().all(|(key, value)| {
                        list(&item["parameters"])
                            .iter()
                            .position(|p| p["id"] == *key)
                            .is_some_and(|n| {
                                (item["values"][n].as_f64().unwrap_or(-1.)
                                    - value.as_f64().unwrap_or(-2.))
                                .abs()
                                    < 0.00001
                            })
                    })
                });
                crate::tabs::Entry::new(
                    s(&preset["label"]),
                    selected,
                    if ready {
                        Action::Run("extension.setMany", arg)
                    } else {
                        Action::None
                    },
                )
            })
            .collect();
        if ready {
            cy += crate::tabs::pill_strip(
                ui,
                "ext.presets",
                "ext.presets.rail",
                x,
                cy,
                w,
                40.,
                &entries,
                13.,
            ) + 12.;
        } else {
            let mut px = x;
            for entry in &entries {
                let pw = (ui.measure(entry.label, 13., entry.active) + 28.).max(44.);
                if px + pw > x + w {
                    break;
                }
                let bg = if entry.active {
                    fade(if ui.p.dark {
                        ui.p.surface_elevated
                    } else {
                        ui.p.surface
                    })
                } else {
                    fade(ui.p.soft)
                };
                crate::components::pill(
                    ui,
                    skia_safe::Rect::from_xywh(px, cy, pw, 40.),
                    bg,
                    Some(fade(ui.p.line)),
                );
                ui.center(
                    entry.label,
                    px,
                    cy,
                    pw,
                    40.,
                    13.,
                    entry.active,
                    fade(if entry.active { ui.p.ink } else { ui.p.muted }),
                );
                px += pw + 6.;
            }
            cy += 52.;
        }
    }
    let ext_id = s(&item["id"]);
    for (index, param) in list(&item["parameters"]).iter().enumerate() {
        let f = item["values"][index]
            .as_f64()
            .unwrap_or_default()
            .clamp(0., 1.) as f32;
        let lo = param["min"].as_f64().unwrap_or(0.);
        let hi = param["max"].as_f64().unwrap_or(1.);
        let step = param["step"].as_f64().unwrap_or(0.);
        if step == 1. && lo == 0. && hi == 1. {
            let on = f >= 0.5;
            let [label_r, switch_r] = crate::components::row(
                skia_safe::Rect::from_xywh(x, cy, w, 48.),
                [None, Some(48.)],
            );
            ui.text(
                s(&param["label"]),
                label_r.left + 3.,
                cy + 14.,
                (label_r.width() - 6.).max(1.),
                14.,
                true,
                fade(ui.p.ink),
                1,
            );
            let param_id = s(&param["id"]);
            let key = if param_id.is_empty() {
                format!("ext.{ext_id}.{index}")
            } else {
                format!("ext.{ext_id}.{param_id}")
            };
            crate::components::switch_keyed(
                ui,
                &key,
                switch_r.right - 40.,
                switch_r.center_y(),
                on,
                alpha,
                true,
            );
            if ready {
                ui.hit(
                    x,
                    cy,
                    w,
                    48.,
                    parameter(item, index, if on { 0. } else { 1. }),
                );
            }
            cy += 52.;
            continue;
        }
        let display = if param["min"].is_number() {
            let val = crate::plugin_support::physical(param, f as f64);
            let text = format!("{val:.2}");
            format!(
                "{}{}",
                text.trim_end_matches('0').trim_end_matches('.'),
                s(&param["unit"])
            )
        } else {
            format!("{:.0}%", f * 100.)
        };
        ui.text(
            &format!("{}    {display}", s(&param["label"])),
            x + 3.,
            cy,
            w - 6.,
            14.,
            true,
            fade(ui.p.ink),
            1,
        );
        let rail = (w - 20.).max(0.);
        let mut arg = target(item);
        arg["index"] = index.into();
        crate::components::slider(ui, x + 10., cy + 26., rail, 24., f, ready, move |next| {
            let mut payload = arg.clone();
            let value = next.clamp(0., 1.) as f64;
            payload["value"] = if hi > lo && step > 0. {
                ((value * (hi - lo) / step).round() * step / (hi - lo)).clamp(0., 1.)
            } else {
                value
            }
            .into();
            Action::Run("extension.set", payload)
        });
        cy += 64.;
    }
    for t in list(&item["tasks"]) {
        let a = if ready {
            task(item, s(&t["id"]))
        } else {
            Action::None
        };
        pill(ui, x, cy, w, s(&t["label"]), a, false);
        cy += 50.;
    }
    if item["task"].as_object().is_some_and(|v| !v.is_empty()) {
        let result = item["task"]["message"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| item["task"].to_string());
        cy += ui.text(&result, x + 3., cy, w - 6., 13., false, ui.p.secondary, 6) + 12.;
    }
    cy - y
}

fn routing(ui: &mut Ui<'_>, item: &Value, x: f32, y: f32, w: f32) -> f32 {
    let mut cy = y + 6.;
    let active = s(&item["graph"]["active"]);
    let act = |op: &str, value: &str| {
        let mut arg = target(item);
        arg["op"] = op.into();
        arg["preset"] = value.into();
        Action::Run("extension.graph", arg)
    };
    cy += ui.text(
        &format!(
            "分轨效果  ·  {}",
            if active.is_empty() {
                "原始分轨"
            } else {
                active
            }
        ),
        x + 3.,
        cy,
        w - 6.,
        14.,
        true,
        ui.p.ink,
        2,
    ) + 10.;
    let entries: Vec<_> = std::iter::once(("原始分轨", "dry"))
        .chain(
            list(&item["graphPresets"])
                .iter()
                .map(|p| (s(&p["label"]), s(&p["id"]))),
        )
        .enumerate()
        .map(|(i, (l, v))| {
            crate::tabs::Entry::new(
                l,
                l == active || (active.is_empty() && i == 0),
                act("preset", v),
            )
        })
        .collect();
    cy += crate::tabs::pill_strip(
        ui,
        "ext.routing",
        "ext.routing.rail",
        x,
        cy,
        w,
        40.,
        &entries,
        13.,
    ) + 12.;
    let mut choices = vec![Button::new(
        "粘贴场景 JSON",
        Action::Input {
            label: "输入或粘贴分轨场景 JSON".into(),
            initial: String::new(),
            submit: Box::new(act("import", "$input")),
        },
    )];
    if !active.is_empty() {
        choices.push(Button::new(
            "保存当前场景",
            Action::Input {
                label: "场景名称（同名覆盖）".into(),
                initial: active.to_owned(),
                submit: Box::new(act("save", "$input")),
            },
        ));
    }
    for scene in list(&item["graph"]["saved"])
        .iter()
        .filter_map(Value::as_str)
    {
        choices.push(Button::new(
            format!("应用 · {scene}"),
            act("restore", scene),
        ));
        choices.push(Button::new(
            format!("删除 · {scene}"),
            Action::Confirm(
                format!("删除场景「{scene}」？"),
                Box::new(act("remove", scene)),
            ),
        ));
    }
    pill(ui, x, cy, w, "管理分轨场景", Action::Menu(choices), false);
    cy + 52. - y
}

fn tile_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) {
    let p = ui.p;
    ui.rect(x, y, w, 68., 20., p.surface);
    ui.border(x, y, w, 68., 20., p.line);
    let inner = (w - 130.).max(40.);
    ui.rect(x + 16., y + 14., (inner * 0.56).min(180.), 15., 6., p.soft);
    ui.rect(x + 16., y + 40., (inner * 0.82).min(240.), 12., 6., p.soft);
    ui.rect(x + w - 92., y + 26., 52., 16., 8., p.soft);
}

fn panel_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    ui.rect(x, y, w, 132., 20., p.surface);
    ui.border(x, y, w, 132., 20., p.line);
    let inner = (w - 32.).max(40.);
    for i in 0..2 {
        let ry = y + 18. + i as f32 * 56.;
        ui.rect(x + 16., ry, (inner * 0.42).min(140.), 14., 6., p.soft);
        ui.rect(x + 16., ry + 26., inner, 6., 3., p.soft);
    }
    146.
}

fn routing_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    let cy = y + 6.;
    ui.rect(x + 3., cy, (w * 0.42).min(160.), 16., 6., p.soft);
    for i in 0..3 {
        let px = x + i as f32 * 96.;
        if px + 88. <= x + w {
            ui.rect(px, cy + 28., 88., 40., 20., p.soft);
        }
    }
    ui.rect(x, cy + 80., w, 40., 20., p.soft);
    132.
}

fn detail_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    ui.rect(x + 3., y + 4., (w * 0.46).min(180.), 18., 6., p.soft);
    ui.rect(x + 3., y + 30., (w * 0.34).min(130.), 12., 6., p.soft);
    ui.rect(x + w - 76., y + 4., 76., 40., 20., p.soft);
    ui.rect(x + 3., y + 58., (w * 0.52).min(210.), 12., 6., p.soft);
    let cy = y + 84.;
    let h = panel_skeleton(ui, x, cy, w);
    cy + h - y + 8.
}

fn pill(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, text: &str, action: Action, primary: bool) {
    let p = ui.p;
    let enabled = action != Action::None;
    let alpha = if enabled { 1. } else { 0.45 };
    let fade = |c: skia_safe::Color| c.with_a((c.a() as f32 * alpha).round() as u8);
    let rect = skia_safe::Rect::from_xywh(x, y, w, 40.);
    crate::components::pill(
        ui,
        rect,
        fade(if primary { p.cta } else { p.soft }),
        (!primary).then(|| fade(p.line)),
    );
    ui.center(
        text,
        x,
        y,
        w,
        40.,
        14.,
        true,
        fade(if primary { p.on_cta } else { p.ink }),
    );
    if enabled {
        ui.hit(x, y - 2., w, 44., action);
    }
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
    ui.rect(x, y, w, 68., 20., p.surface);
    ui.border(x, y, w, 68., 20., p.line);
    let [info_r, status_r, arrow_r] = crate::components::row(
        skia_safe::Rect::from_xywh(x + 16., y, (w - 32.).max(1.), 68.),
        [
            None,
            Some(if status.is_empty() { 0. } else { 76. }),
            Some(20.),
        ],
    );
    ui.text(
        title,
        info_r.left,
        y + 11.,
        (info_r.width() - 8.).max(1.),
        15.,
        true,
        p.ink,
        1,
    );
    ui.text(
        note,
        info_r.left,
        y + 37.,
        (info_r.width() - 8.).max(1.),
        12.,
        false,
        p.muted,
        1,
    );
    if !status.is_empty() {
        ui.center(
            status,
            status_r.left,
            y,
            status_r.width(),
            68.,
            12.,
            false,
            p.secondary,
        );
    }
    ui.icon(
        "chevron",
        arrow_r.center_x() - 9.,
        arrow_r.center_y() - 9.,
        18.,
        p.muted,
    );
    ui.hit(x, y, w, 68., action);
}

fn draw_panel(
    ui: &mut Ui<'_>,
    item: &Value,
    frame: &Frame,
    x: f32,
    y: f32,
    w: f32,
    ready: bool,
    mount: &str,
) {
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
        let mut action = match &hit.action {
            Interaction::Slider(index) => {
                let index = *index;
                if index < list(&item["parameters"]).len() {
                    let mut arg = target(item);
                    arg["mount"] = mount.into();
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
            Interaction::Message(data) => {
                let mut arg = target(item);
                arg["message"] = data.clone();
                Action::Run("extension.controller", arg)
            }
            Interaction::Cancel if item["running"] == true => {
                Action::Run("extension.cancel", target(item))
            }
            Interaction::Cancel => Action::None,
        };
        if let Action::Run(_, arg) = &mut action {
            arg["mount"] = mount.into();
        }
        if action != Action::None {
            ui.hit(x, y, width, height, action);
        }
    }
}
