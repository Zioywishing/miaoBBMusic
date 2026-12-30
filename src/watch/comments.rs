use super::*;

fn quote(item: &Value) -> String {
    let text = s(&item["message"]).replace(['\n', '\r'], " ");
    if text.is_empty() && !rows(&item["pictures"]).is_empty() {
        "[图片]".into()
    } else {
        text
    }
}
fn link(p: crate::ui::Palette) -> Color {
    Color::from(if p.dark { 0xffa5c5db } else { 0xff43657d })
}
impl Watch<'_> {
    fn compose_target(&self, item: &Value, root: u64) -> Value {
        let mut payload = self.comment_target();
        let parent = n(&item["rpid"]);
        if parent > 0 {
            payload["root"] = json!(if root == 0 { parent } else { root });
            payload["parent"] = json!(parent);
        }
        json!({"name":item["memberName"],"quote":quote(item),"payload":payload})
    }
    pub(super) fn composer_placeholder(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        y: f32,
        w: f32,
        pad: f32,
    ) -> f32 {
        let p = ui.p;
        let cy = y + 24.;
        ui.rect(x - pad, y - 8., w + 2. * pad, 0.7, 0., p.line);
        let fill = Color::from(if p.dark { 0xff292a2e } else { 0xfff4f4f1 });
        crate::components::pill(ui, Rect::from_xywh(x, cy - 21., w, 42.), fill, None);
        ui.rect(x + 14., cy - 8., 16., 16., 8., p.soft);
        ui.rect(
            x + 38.,
            cy - 6.,
            (w - 96.).clamp(48., 120.),
            12.,
            6.,
            p.soft,
        );
        ui.rect(x + w - 34., cy - 11., 22., 22., 11., p.soft);
        y + 48.
    }
    pub(super) fn composer(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32, pad: f32) -> f32 {
        let p = ui.p;
        let cy = y + 24.;
        ui.rect(x - pad, y - 8., w + 2. * pad, 0.7, 0., p.line);
        if !self.authenticated(ui) {
            label(
                ui,
                "登录后即可发表评论",
                x,
                y,
                w - 84.,
                48.,
                14.,
                false,
                p.muted,
            );
            crate::components::pill(
                ui,
                Rect::from_xywh(x + w - 72., cy - 17., 72., 34.),
                p.cta,
                None,
            );
            ui.center(
                "去登录",
                x + w - 72.,
                cy - 17.,
                72.,
                34.,
                14.,
                true,
                p.on_cta,
            );
            ui.hit(x + w - 76., y, 76., 48., Action::Go(Route::root("login")));
            return y + 48.;
        }
        let draft = ui.discussion.and_then(|d| d.draft());
        let root = ui
            .discussion
            .and_then(|d| d.thread.as_ref())
            .map_or(&Value::Null, |t| t.root());
        let mut target = draft.map_or_else(|| self.compose_target(root, 0), |v| v.target.clone());
        let mut hint = if s(&target["name"]).is_empty() {
            String::new()
        } else {
            format!("回复 {}  ", s(&target["name"]))
        };
        if let Some(d) = draft {
            hint = format!("草稿  {hint}{}", d.text.replace('\n', " "));
        } else {
            hint.push_str(if hint.is_empty() {
                "说点什么…"
            } else {
                "…"
            });
        }
        let fill = Color::from(if p.dark { 0xff292a2e } else { 0xfff4f4f1 });
        crate::components::pill(ui, Rect::from_xywh(x, cy - 21., w, 42.), fill, None);
        ui.icon("edit", x + 14., cy - 8., 16., p.muted);
        line_label(
            ui,
            &hint,
            x + 38.,
            y,
            w - 90.,
            48.,
            14.,
            1.4,
            false,
            if draft.is_some() {
                p.secondary
            } else {
                p.muted
            },
        );
        ui.icon("smile", x + w - 34., cy - 11., 22., p.secondary);
        if !self.loading
            && !ui.pending
            && (ui.discussion.is_none_or(|v| v.thread.is_none()) || root.is_object())
        {
            ui.hit(
                x,
                y,
                w - 48.,
                48.,
                Action::Run("watch.compose", target.clone()),
            );
            target["grid"] = json!(true);
            ui.hit(
                x + w - 48.,
                y,
                48.,
                48.,
                Action::Run("watch.compose", target),
            );
        }
        y + 48.
    }

    pub(super) fn comment_footer(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        y: f32,
        w: f32,
        item: &Value,
        root: u64,
        band: &RowBand,
    ) -> f32 {
        if !band.visible(ui, y, 44.) {
            return y + 44.;
        }
        let p = ui.p;
        let rpid = n(&item["rpid"]);
        let time = date(n(&item["ctime"]), true);
        let loc = s(&item["location"])
            .trim_start_matches("IP属地")
            .trim_start_matches(['：', ':', ' ']);
        let stamp = if !loc.is_empty() && ui.settings["showCommentBadges"] == true {
            format!("{time} · {loc}")
        } else {
            time.clone()
        };
        let liked = item["liked"] == true;
        let likes = n(&item["likeCount"]);
        let num = if likes == 0 {
            String::new()
        } else {
            count(likes, false)
        };
        let right = x + w;
        let tw = list_advance(ui, &num, 12., false);
        let like = right - 88. - (tw + 34.).max(44.);
        let space = (like - x).max(0.);
        let text = if list_advance(ui, &stamp, 12., false) > space {
            &time
        } else {
            &stamp
        };
        line_label(ui, text, x, y, space, 44., 12., 1.4, false, p.tertiary);
        let pending = ui.pending;
        let dim = |c: Color| {
            if pending {
                c.with_a((c.a() as f32 * 0.6).round() as u8)
            } else {
                c
            }
        };
        let color = dim(if liked { p.ink } else { p.muted });
        if liked {
            glyph(ui, Glyph::Like, like + 6., y + 13., 18., color, true);
        } else {
            ui.icon("thumb-up", like + 6., y + 13., 18., color);
        }
        if tw > 0. {
            label(ui, &num, like + 29., y, tw + 1., 44., 12., false, color);
        }
        ui.icon("message-circle", right - 69., y + 13., 18., dim(p.muted));
        if !ui.pending {
            let mut payload = self.comment_target();
            payload["rpid"] = json!(rpid);
            payload["liked"] = json!(!liked);
            ui.hit(
                like,
                y,
                right - 82. - like,
                44.,
                self.login_or(ui, Action::Run("comments.like", payload)),
            );
            let target = self.compose_target(item, root);
            ui.hit(
                right - 82.,
                y,
                44.,
                44.,
                self.login_or(ui, Action::Run("watch.compose", target)),
            );
        }
        let mut items = vec![Button::new(
            "复制评论",
            copy(item["message"].as_str().unwrap_or_default()),
        )];
        let user = n(&ui.auth["user"]["id"]);
        if user > 0 && user == n(&item["memberMid"]) {
            let mut target = self.comment_target();
            target["rpid"] = json!(rpid);
            items.push(Button::new(
                "删除评论",
                Action::Confirm(
                    "确定删除这条评论？".into(),
                    Box::new(Action::Run("comments.delete", target)),
                ),
            ));
        }
        crate::components::icon_button(
            ui,
            Rect::from_xywh(right - 38., y, 44., 44.),
            "more",
            18.,
            p.muted,
            Action::Menu(items),
        );
        y + 44.
    }

    pub(super) fn previews(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        item: &Value,
        band: &mut RowBand,
    ) -> f32 {
        let replies = rows(&item["repliesPreview"]);
        let total = n(&item["replyCount"]).max(replies.len() as u64);
        if total == 0 {
            return y;
        }
        let start = y;
        let p = ui.p;
        let left = x + 12.;
        let width = (w - 12.).max(1.);
        for reply in replies.iter().take(2) {
            let mut key = DefaultHasher::new();
            (
                "preview",
                width.to_bits(),
                s(&reply["memberName"]),
                s(&reply["message"]),
                !rows(&reply["pictures"]).is_empty(),
            )
                .hash(&mut key);
            let (height, text) = band.measure(ui, band.index, key.finish(), y, || {
                let mut builder = text_builder(ui, 13., 1.54, false, p.secondary, Some(2));
                let mut name = builder.peek_style();
                name.set_color(link(p));
                let mut text = builder
                    .push_style(&name)
                    .add_text(s(&reply["memberName"]))
                    .pop()
                    .add_text("  ")
                    .add_text(quote(reply))
                    .build();
                text.layout(width);
                (text.height(), text)
            });
            band.index += 1;
            if let Some(text) = text {
                paint_text(ui, &text, left, y, width);
            }
            y += height + 4.;
        }
        if total > replies.len().min(2) as u64 {
            if band.visible(ui, y, 30.) {
                label(
                    ui,
                    &format!("查看全部 {total} 条回复  ›"),
                    left,
                    y,
                    width,
                    30.,
                    13.,
                    false,
                    link(p),
                );
            }
            y += 30.;
        }
        if band.visible(ui, start, y - start) {
            ui.rect(x, start + 2., 2., y - start - 5., 1., p.strong);
            let mut target = self.comment_target();
            target["root"] = json!(n(&item["rpid"]));
            let mut original = item.clone();
            if let Some(map) = original.as_object_mut() {
                map.remove("repliesPreview");
            }
            ui.hit(
                x,
                start,
                w,
                (y - start).max(44.),
                Action::Run(
                    "watch.thread",
                    json!({"payload":target,"original":original}),
                ),
            );
        }
        y + 8.
    }

    pub(super) fn thread_panel(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pad: f32,
        bottom: f32,
    ) {
        let Some(state) = ui.discussion else { return };
        let Some(t) = &state.thread else { return };
        let root = t.root();
        let root_id = n(&t.target["root"]);
        let total = if t.page["total"].is_number() {
            n(&t.page["total"])
        } else {
            n(&root["replyCount"])
        };
        let p = ui.p;
        ui.rect(x, y, w, h + bottom, 0., p.surface);
        let foot = if h > 168. { 64. } else { 0. };
        let inner = w - pad * 2.;
        crate::tabs::body(ui, Some(&state.tabs), |ui| {
            crate::components::icon_button(
                ui,
                Rect::from_xywh(x + pad - 14., y + 4., 44., 44.),
                "back",
                20.,
                p.ink,
                Action::Run("watch.threadBack", Value::Null),
            );
            label(
                ui,
                &format!("{total} 条回复"),
                x + pad + 32.,
                y,
                inner - 32.,
                52.,
                16.,
                true,
                p.ink,
            );
            ui.hit(
                x + pad + 30.,
                y,
                110.,
                52.,
                Action::Run("watch.threadBack", Value::Null),
            );
            ui.rect(x, y + 51., w, 1., 0., p.line);
            ui.scroll("watch-thread", x, y + 52., w, h - foot - 52., |ui| {
                let items = rows(&t.page["items"]);
                let mut end = windowed_rows(ui, |ui, band| {
                    let mut dy = 0.;
                    if root.is_object() {
                        dy = self.comment(ui, pad, dy, inner, root, 0, band);
                        ui.rect(pad, dy, inner, 1., 0., p.line);
                        dy += 5.;
                    }
                    let target_rpid = ui
                        .discussion
                        .and_then(|d| d.focused.as_ref())
                        .filter(|f| f.target_rpid > 0 && f.target_rpid != f.root_rpid)
                        .map(|f| f.target_rpid);
                    for r in items {
                        let rid = n(&r["rpid"]);
                        if rid == root_id {
                            continue;
                        }
                        let highlighted = target_rpid == Some(rid);
                        let row_start = dy;
                        dy = self.comment(
                            ui,
                            if highlighted { pad + 8. } else { pad },
                            dy,
                            if highlighted { inner - 8. } else { inner },
                            r,
                            root_id,
                            band,
                        );
                        if highlighted && band.visible(ui, row_start, dy - row_start) {
                            let color = if p.dark {
                                p.accent
                            } else {
                                Color::from_rgb(189, 51, 93)
                            };
                            ui.rect(
                                pad,
                                row_start + 12.,
                                3.,
                                (dy - row_start - 20.).max(16.),
                                1.5,
                                color,
                            );
                        }
                        if band.visible(ui, dy, 1.) {
                            ui.rect(pad + 44., dy, inner - 44., 0.7, 0., p.line);
                        }
                        dy += 1.;
                    }
                    dy
                });
                if !t.loading && t.error.is_some() {
                    ui.center(
                        "回复加载失败，点此重试",
                        pad,
                        end,
                        inner,
                        48.,
                        14.,
                        false,
                        p.muted,
                    );
                    ui.hit(
                        pad,
                        end,
                        inner,
                        48.,
                        Action::Run("watch.replies", json!(t.page["hasMore"] == true)),
                    );
                    end += 48.;
                } else if t.loading || t.page["hasMore"] == true {
                    let count = if items.is_empty() { 3 } else { 1 };
                    end = comment_skeleton_rows(ui, pad, end, inner, count);
                }
                end + 16.
            });
            if foot > 0. {
                self.composer(ui, x + pad, y + h - foot + 8., inner, pad);
            }
        });
    }
}

/// Shared comment sort header used by dynamic detail and standalone comments pages.
fn comment_sort_header(
    ui: &mut Ui<'_>,
    watch: &Watch<'_>,
    x: f32,
    y: f32,
    w: f32,
    pad: f32,
) -> f32 {
    let p = ui.p;
    let total = watch.total();
    let heading = if total > 0 {
        format!("评论  {}", count(total, true))
    } else {
        "评论".into()
    };
    let h = 52.;
    ui.rect(x, y, w, h, 0., p.surface);
    label(
        ui,
        &heading,
        x + pad,
        y,
        (w - 2. * pad - 72.).max(1.),
        h,
        16.,
        true,
        p.ink,
    );
    if !watch.loading {
        let is_comments_route = ui.route.name == "comments";
        let time = ui.route.params["commentSort"] == "time" || ui.route.params["sort"] == "time";
        let right = x + w - pad;
        label(
            ui,
            if time { "最新" } else { "最热" },
            right - 44.,
            y,
            30.,
            h,
            13.,
            false,
            p.secondary,
        );
        ui.icon("down", right - 15., y + 19., 14., p.secondary);
        let options = [("hot", "最热"), ("time", "最新")]
            .iter()
            .map(|&(key, name)| {
                let action = if is_comments_route {
                    let mut next = ui.route.params.clone();
                    if let Some(map) = next.as_object_mut() {
                        map.insert("sort".into(), json!(key));
                        map.insert("commentSort".into(), json!(key));
                        map.remove("next");
                        map.remove("offset");
                        map.remove("page");
                    }
                    Action::Replace(Route::new("comments", next))
                } else {
                    local(json!({"kind":"sortComments","order":key}))
                };
                Button::new(name, action).active(time == (key == "time"))
            })
            .collect();
        ui.hit(right - 56., y, 64., h, Action::Menu(options));
    }
    ui.rect(x, y + h - 0.75, w, 0.75, 0., p.line);
    h
}

/// Full-height standalone / right-rail discussion panel (comments + inline reply
/// thread + unified emoji composer) shared by dynamic detail and comments pages.
pub(crate) fn render_discussion_rail(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad: f32,
    bottom: f32,
    lane_id: &'static str,
) {
    let watch = Watch::new_discussion(ui, page);
    let p = ui.p;
    let room = (h - bottom).max(1.);
    if ui.discussion.is_some_and(|v| v.thread.is_some()) {
        watch.thread_panel(ui, x, y, w, room, pad, bottom);
        return;
    }
    let closed = s(&watch.extra["commentsError"]).contains("关闭评论区")
        || s(&watch.extra["commentsError"]).contains("评论区已不存在");
    let compose = !closed && room > 168.;
    let foot = if compose { 64. } else { 0. };
    ui.rect(x, y, w, room + bottom, 0., p.surface);
    let header_h = comment_sort_header(ui, &watch, x, y, w, pad);
    let inner = (w - 2. * pad).max(1.);
    let list_h = (room - header_h - foot).max(1.);
    ui.scroll(lane_id, x, y + header_h, w, list_h, |ui| {
        let end = watch.comment_list(ui, pad, 0., inner);
        end + 24.
    });
    if compose {
        let cy = y + room - foot;
        ui.rect(x, cy, w, foot + bottom, 0., p.surface);
        if watch.loading {
            watch.composer_placeholder(ui, x + pad, cy + 8., inner, pad);
        } else {
            watch.composer(ui, x + pad, cy + 8., inner, pad);
        }
    }
}

/// Inline discussion section rendered inside a parent vertical scroll lane
/// (e.g., narrow/phone dynamic detail page). Returns the total height consumed.
pub(crate) fn render_discussion_inline(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    pad: f32,
) -> f32 {
    let watch = Watch::new_discussion(ui, page);
    let inner = (w - 2. * pad).max(1.);
    let header_h = comment_sort_header(ui, &watch, x, y, w, pad);
    let body_start = y + header_h;
    // Background fill is handled by the caller's continuous surface card/sheet,
    // and we paint a subtle surface strip behind comments so narrow dynamic matches watch.
    let end = watch.comment_list(ui, x + pad, body_start, inner);
    (end - y).max(header_h) + 24.
}

/// Fixed bottom composer bar paired with `render_discussion_inline`.
pub(crate) fn render_discussion_composer(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    pad: f32,
    bottom: f32,
) {
    let watch = Watch::new_discussion(ui, page);
    let closed = s(&watch.extra["commentsError"]).contains("关闭评论区")
        || s(&watch.extra["commentsError"]).contains("评论区已不存在");
    if closed {
        return;
    }
    let foot = 64.;
    let inner = (w - 2. * pad).max(1.);
    ui.rect(x, y, w, foot + bottom, 0., ui.p.surface);
    if watch.loading {
        watch.composer_placeholder(ui, x + pad, y + 8., inner, pad);
    } else {
        watch.composer(ui, x + pad, y + 8., inner, pad);
    }
}

/// Inline reply thread panel overlay paired with `render_discussion_inline`.
pub(crate) fn render_discussion_thread(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad: f32,
    bottom: f32,
) {
    let watch = Watch::new_discussion(ui, page);
    watch.thread_panel(ui, x, y, w, (h - bottom).max(1.), pad, bottom);
}
