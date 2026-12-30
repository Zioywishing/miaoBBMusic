//! A single reply editor. Android owns its Editable, desktop paints the same
//! inline tokens in the paragraph used for measurement.
use super::*;
use crate::ui::LaneLayout;

fn action(key: &'static str) -> Action {
    Action::Run(key, Value::Null)
}

fn cell(ui: &mut Ui<'_>, item: &Value, x: f32, y: f32, width: f32, h: f32) {
    let url = s(&item["url"]);
    let text = s(&item["text"]);
    if !url.is_empty() && !ui.image_failed(url) {
        let side = if n(&item["size"]) > 1 { 40. } else { 30. };
        ui.emote_image(
            url,
            x + (width - side) / 2.,
            y + (h - side) / 2.,
            side,
            side,
            0.,
        );
    } else {
        ui.center(text, x + 1., y, width - 2., h, 12., false, ui.p.secondary);
    }
    ui.hit(x, y, width, h, Action::Run("watch.emote", item.clone()));
}

fn panel(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32) {
    let Some(d) = ui.discussion else { return };
    let e = &d.emotes;
    let p = ui.p;
    let pack = e.packages.get(e.selected);
    let items = pack.map(|pack| rows(&pack["emotes"])).unwrap_or_default();
    let large = items
        .iter()
        .any(|v| v["isText"] == true || n(&v["size"]) > 1);
    let row_height = if large { 58. } else { 48. };
    let grid = LaneLayout::ImageGrid { row_height };
    let bar = h - 52.;
    let cols = (w / 46.).floor().max(1.) as usize;
    let cw = w / cols as f32;
    ui.rect(x, y, w, 0.8, 0., p.line);
    crate::tabs::body(ui, Some(&d.panel), |ui| {
        ui.lane("comment.emotes", x, y + 1., w, bar - 2., grid, |ui| {
            let mut top = 8.;
            if e.selected == 0 && !e.shown.is_empty() {
                label(ui, "最近使用", 0., top, w, 22., 12., false, p.muted);
                top += 22.;
                for (i, item) in e.shown.iter().take(cols).enumerate() {
                    cell(ui, item, cw * i as f32, top, cw, 46.);
                }
                top += 52.;
            }
            let Some(pack) = pack else {
                if e.error {
                    ui.center(
                        "表情加载失败，点此重试",
                        0.,
                        top,
                        w,
                        48.,
                        14.,
                        false,
                        p.muted,
                    );
                    ui.hit(0., top, w, 48., action("watch.retryEmotes"));
                    return top + 48.;
                }
                ui.rect(0., top + 5., 68., 12., 6., p.soft);
                top += 26.;
                for row in 0..3 {
                    let dy = top + row as f32 * 48.;
                    for col in 0..cols {
                        let cx = col as f32 * cw + (cw - 30.) * 0.5;
                        ui.rect(cx, dy + 9., 30., 30., 10., p.soft);
                    }
                }
                return top + 3. * 48. + 8.;
            };
            label(ui, s(&pack["name"]), 0., top, w, 22., 12., false, p.muted);
            top += 24.;
            let cols = if large {
                (w / 74.).floor().max(1.) as usize
            } else {
                cols
            };
            let cw = w / cols as f32;
            for (i, chunk) in items.chunks(cols).enumerate() {
                let dy = top + i as f32 * row_height;
                if ui.visible_band(dy, row_height) {
                    for (j, item) in chunk.iter().enumerate() {
                        cell(ui, item, j as f32 * cw, dy, cw, row_height);
                    }
                }
            }
            top + items.len().div_ceil(cols) as f32 * row_height + 8.
        });
    });
    let by = y + bar;
    ui.rect(x, by, w, 0.8, 0., p.line);
    let strip = LaneLayout::IconStrip;
    ui.lane("comment.packs", x, by, w - 52., 52., strip, |ui| {
        if e.packages.is_empty() && !e.error {
            for i in 0..5 {
                let left = i as f32 * 48.;
                if i == 0 {
                    ui.rect(left + 3., 6., 42., 40., 12., p.soft);
                }
                ui.rect(left + 11., 13., 26., 26., 13., p.soft);
            }
            return 5. * 48.;
        }
        let total = e.packages.len() as f32 * 48.;
        for (i, pack) in e.packages.iter().enumerate() {
            let left = i as f32 * 48.;
            let selected = i == e.selected;
            if selected {
                ui.rect(left + 3., 6., 42., 40., 12., p.soft);
            }
            let url = s(&pack["iconUrl"]);
            if !url.is_empty() && !ui.image_failed(url) {
                ui.emote_image(url, left + 11., 13., 26., 26., 0.);
            } else {
                ui.center(
                    s(&pack["name"]),
                    left + 2.,
                    0.,
                    44.,
                    52.,
                    12.,
                    selected,
                    if selected { p.ink } else { p.secondary },
                );
            }
            crate::tabs::TabItem::new(Rect::from_xywh(left, 0., 48., 52.), selected)
                .hit(ui, || Action::Run("watch.package", json!(i)));
        }
        if !e.packages.is_empty() {
            let sel = e.selected.min(e.packages.len() - 1) as f32;
            crate::tabs::route_line(
                ui,
                "watch.emote.packs",
                0.,
                47.,
                total,
                [sel * 48. + 12., 24.],
            );
        }
        total
    });
    ui.rect(x + w - 49., by + 14., 1., 24., 0., p.line);
    crate::components::icon_action(
        ui,
        Rect::from_xywh(x + w - 46., by, 48., 52.),
        22.,
        action("watch.erase"),
        |ui, gx, gy| glyph(ui, Glyph::Erase, gx, gy, 22., p.secondary, false),
    );
}

// Placeholders keep the caret, fallback text and images on the same baseline.
fn paragraph(ui: &Ui<'_>, width: f32) -> (Paragraph, Vec<Option<String>>) {
    let d = ui.discussion.unwrap();
    let mut builder = text_builder(ui, 16., 1.5, false, ui.p.ink, None);
    let mut slots = vec![];
    let cursor = ui.cursor.min(ui.draft.len());
    for (i, part) in [
        ui.draft.get(..cursor).unwrap_or_default(),
        ui.draft.get(cursor..).unwrap_or_default(),
    ]
    .iter()
    .enumerate()
    {
        if i == 1 {
            builder.add_text(ui.preedit);
            builder.add_placeholder(&PlaceholderStyle::new(
                1.5,
                19.,
                PlaceholderAlignment::Middle,
                TextBaseline::Alphabetic,
                0.,
            ));
            slots.push(None);
        }
        let mut start = 0;
        for (at, _) in part.match_indices('[') {
            if at < start {
                continue;
            }
            let Some(end) = part[at..].find(']').map(|n| at + n + 1) else {
                break;
            };
            let Some(item) = d.emotes.used.get(&part[at..end]) else {
                continue;
            };
            let url = s(&item["url"]);
            if url.is_empty() || ui.image_failed(url) {
                continue;
            }
            builder.add_text(&part[start..at]);
            builder.add_placeholder(&PlaceholderStyle::new(
                22.,
                21.,
                PlaceholderAlignment::Middle,
                TextBaseline::Alphabetic,
                0.,
            ));
            slots.push(Some(url.to_string()));
            start = end;
        }
        builder.add_text(&part[start..]);
    }
    let mut para = builder.build();
    para.layout(width.max(1.));
    (para, slots)
}

pub(crate) fn comment_editor(ui: &mut Ui<'_>) {
    let Some(d) = ui.discussion else { return };
    let target = if let Some(t) = d.composer.as_ref() {
        t
    } else if let Some(exit) = &d.closing {
        ui.draft = &exit.text;
        ui.cursor = exit.caret;
        &exit.target
    } else {
        return;
    };
    let p = ui.p;
    let wide = ui.w > DESKTOP;
    let safe_area = crate::components::window(ui, false);
    let width = if wide {
        (if touch(ui) { 492f32 } else { 532. }).min(safe_area.width())
    } else {
        ui.w
    };
    let x = if wide {
        safe_area.center_x() - width * 0.5
    } else {
        0.
    };
    let pad = if wide { 24. } else { 16. };
    let left = x + pad + if wide { 0. } else { safe_area.left };
    let w = ((if wide { width } else { safe_area.width() }) - 2. * pad).max(1.);
    let name = s(&target["name"]);
    let replying = !name.is_empty();
    let safe = ui.h - safe_area.bottom;
    let top = safe_area.top;
    let last = ui.settings["lastImeHeight"].as_f64().unwrap_or_default() as f32;
    let reserve = if d.grid || d.waiting_ime.is_some() {
        if wide {
            0.
        } else if last > 0. {
            last
        } else {
            (ui.h * 0.38).min(320.)
        }
    } else {
        ui.settings["imeHeight"].as_f64().unwrap_or_default() as f32
    };
    let available = crate::components::available(
        Rect::new(safe_area.left, top, safe_area.right, ui.h),
        safe,
        reserve,
    )
    .height();
    let grid = if !d.grid {
        0.
    } else if wide {
        (available - 270.).clamp(110., if touch(ui) { 304. } else { 338. })
    } else {
        (reserve - safe).max(100.)
    };
    let header = if wide { 56. } else { 8. };
    let quote = if replying { 34. } else { 0. };
    let tools = if wide { 66. } else { 52. };
    let (para, slots) = paragraph(ui, w);
    let max_text =
        (available - header - quote - tools - if wide { grid + 24. } else { 0. }).max(32.);
    let text_h = if wide {
        96f32.min(max_text)
    } else {
        (para.height() + 12.).clamp(38., 108.).min(max_text)
    };
    let body = header + quote + text_h + tools;
    let height = body
        + if wide {
            grid
        } else {
            (ui.h - top - available).max(0.)
        };
    let y = if wide {
        top + ((available - height) / 2.).max(0.)
    } else {
        ui.h - height
    };
    ui.rect(x, y, width, height, if wide { 28. } else { 0. }, p.surface);
    ui.hit(x, y, width, height, Action::None);
    if wide {
        let title = if replying {
            format!("回复 {name}")
        } else {
            "发表评论".into()
        };
        let [title_slot, close] = crate::components::row(
            Rect::from_xywh(left, y + 6., w + 10., 44.),
            [None, Some(44.)],
        );
        label(
            ui,
            &title,
            title_slot.left,
            y + 2.,
            (title_slot.width() - 10.).max(1.),
            header,
            17.,
            true,
            p.ink,
        );
        crate::components::icon_button(ui, close, "close", 18., p.muted, action("ui.dismiss"));
    } else {
        ui.rect(x, y, width, 0.8, 0., p.line);
    }
    let [_, context, field, tools_area] = crate::components::column(
        Rect::from_xywh(left, y, w, body),
        [Some(header), Some(quote), None, Some(tools)],
    );
    let ty = context.top;
    if replying {
        let dx = if wide {
            0.
        } else {
            let label_text = format!("回复 {name}");
            let len = advance(ui, &label_text, 13., false).min(w * 0.5);
            let link = Color::from(if p.dark { 0xffa5c5db } else { 0xff43657d });
            label(ui, &label_text, left, ty, len + 1., 28., 13., false, link);
            crate::components::icon_button(
                ui,
                Rect::from_xywh(left + w - 34., ty - 8., 44., 40.),
                "close",
                16.,
                p.muted,
                action("ui.dismiss"),
            );
            len + 10.
        };
        ui.rect(left + dx, ty + 6., 2., 16., 1., p.strong);
        line_label(
            ui,
            s(&target["quote"]),
            left + dx + 11.,
            ty,
            w - dx - if wide { 12. } else { 48. },
            28.,
            13.,
            1.4,
            false,
            p.muted,
        );
    }
    let fy = field.top;
    let tx = field.left;
    let tw = field.width();
    let vpad = if wide { 5. } else { 7. };
    let fh = text_h - 2. * vpad;
    let mut field_y = fy + vpad;
    let placeholder = if replying {
        "写下你的回复…"
    } else {
        "说点什么…"
    };
    ui.hit(
        left,
        fy,
        w,
        text_h,
        action(if d.grid { "watch.grid" } else { "ui.focus" }),
    );
    if cfg!(target_os = "android") && d.composer.is_some() {
        ui.field(tx, field_y, tw, fh, placeholder, 16.);
    } else {
        let rects = para.get_rects_for_placeholders();
        let cursor = rects
            .iter()
            .zip(&slots)
            .find(|(_, s)| s.is_none())
            .map(|(r, _)| r.rect)
            .unwrap_or_default();
        let dy = (cursor.bottom + 2. - fh).max(0.);
        if !wide && para.height() < fh {
            field_y += (fh - para.height()) / 2.;
        }
        if ui.select_all {
            ui.rect(tx, field_y, tw, fh, 3., p.strong);
        }
        if ui.draft.is_empty() && ui.preedit.is_empty() {
            label(
                ui,
                placeholder,
                tx + 2.,
                field_y,
                tw - 2.,
                24.,
                16.,
                false,
                p.tertiary,
            );
        } else {
            ui.paint(tx, field_y, tw, fh, |canvas| {
                canvas.clip_rect(Rect::from_wh(tw, fh), skia_safe::ClipOp::Intersect, false);
                para.paint(canvas, (0., -dy));
            });
        }
        for (r, url) in rects.iter().zip(slots) {
            let b = r.rect;
            if b.top + 1. < dy || b.bottom > fh + dy + 1. {
                continue;
            }
            if let Some(url) = url {
                ui.emote_image(&url, tx + b.left, field_y + b.top - dy, 21., 21., 0.);
            } else if ui.editing {
                ui.rect(tx + b.left, field_y + b.top - dy, 1.5, 19., 0., p.ink);
            }
        }
    }
    let cy = tools_area.center_y();
    let [smile, notice, submit] = crate::components::row(
        Rect::from_xywh(left - 8., cy - 22., w + 12., 44.),
        [Some(48.), None, Some(80.)],
    );
    crate::components::icon_button(
        ui,
        smile,
        if d.grid { "keyboard" } else { "smile" },
        24.,
        p.secondary,
        action("watch.grid"),
    );
    if d.failed {
        label(
            ui,
            "发送失败，草稿已保留",
            notice.left + 2.,
            cy - 20.,
            (notice.width() - 6.).max(1.),
            40.,
            12.,
            false,
            p.danger,
        );
    }
    let send = !ui.draft.trim().is_empty() && !d.sending;
    crate::components::pill(
        ui,
        Rect::from_xywh(submit.left + 4., cy - 18., 72., 36.),
        if send { p.cta } else { p.strong },
        None,
    );
    ui.center(
        if d.sending {
            "发送中"
        } else if d.failed {
            "重试"
        } else {
            "发送"
        },
        submit.left + 4.,
        cy - 18.,
        72.,
        36.,
        14.,
        true,
        if send { p.on_cta } else { p.muted },
    );
    if send {
        ui.hit(
            submit.left,
            submit.top,
            submit.width(),
            submit.height(),
            action("watch.send"),
        );
    }
    if d.grid {
        panel(ui, left, y + body, w, grid);
    }
}

/// Lightweight bottom keyboard-anchored inline text composer used for live chat
/// and video danmaku sending on narrow/touch viewports so sending a message
/// never covers the video with a centered modal dialog.
pub(crate) fn inline_send_editor(ui: &mut Ui<'_>, placeholder: &'static str) {
    let p = ui.p;
    let safe_area = crate::components::window(ui, false);
    let safe = ui.h - safe_area.bottom;
    let ime = ui.settings["imeHeight"].as_f64().unwrap_or_default() as f32;
    let reserve = ime.max(safe);
    let pad = 16.;
    let left = safe_area.left + pad;
    let w = (safe_area.width() - 2. * pad).max(1.);
    let body = 62.;
    let height = body + reserve;
    let y = (ui.h - height).max(safe_area.top);
    ui.rect(0., y, ui.w, height, 0., p.surface);
    ui.rect(0., y, ui.w, 0.8, 0., p.line);
    ui.hit(0., y, ui.w, height, Action::None);
    let send_w = 68.;
    let gap = 10.;
    let field_w = (w - send_w - gap).max(1.);
    let fy = y + 9.;
    let fh = 44.;
    ui.rect(left, fy, field_w, fh, 22., p.soft);
    ui.border(left, fy, field_w, fh, 22., p.line);
    ui.hit(left, fy, field_w, fh, action("ui.focus"));
    ui.field(
        left + 16.,
        fy,
        (field_w - 32.).max(1.),
        fh,
        placeholder,
        15.,
    );
    let send = !ui.draft.trim().is_empty();
    let sx = left + field_w + gap;
    crate::components::pill(
        ui,
        Rect::from_xywh(sx, fy + 4., send_w, 36.),
        if send { p.cta } else { p.strong },
        None,
    );
    ui.center(
        "发送",
        sx,
        fy + 4.,
        send_w,
        36.,
        14.,
        true,
        if send { p.on_cta } else { p.muted },
    );
    if send {
        ui.hit(sx, fy, send_w, fh, action("ui.submit"));
    }
}
