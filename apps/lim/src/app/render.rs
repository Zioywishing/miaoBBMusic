//! The Signals shell owns the viewport, route layout, motion and z-order.
//! Native widgets attach to its persistent content, chrome and overlay nodes.
use super::*;
use crate::{
    chrome,
    scene::{crop, fill},
    script::Layout,
    social_ui,
    ui::paragraph,
};
use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, NativeDraw, VisualSpec};
use media::Transition;

/// Stable Signals state between structural changes. Clock-only frames move
/// existing layers in LIM without rebuilding Taffy nodes, captions or hits.
pub(super) struct Animation {
    state: Value,
    raster: Option<super::cover::Composite>,
    pub(super) start: Instant,
    pub(super) motion: crate::script::Motion,
}
impl Animation {
    fn advance(&mut self, scene: &mut Scene) -> Result<()> {
        self.state["transition"]["elapsedMs"] = json!(self.start.elapsed().as_secs_f64() * 1000.);
        self.motion = scene
            .script
            .update(&mut scene.engine, scene.root, &self.state)?
            .motion;
        Ok(())
    }
}
fn draw_poster(canvas: &sk::Canvas, img: &sk::Image, motion: &crate::script::Motion) {
    let _scope = lim_ui_core::profile::scope("Cover");
    if let Some([x, y, cw, ch]) = motion.rect
        && let Some([ix, iy, iw, ih]) = motion.image
    {
        canvas.save();
        if let Some([a, b, l, t]) = motion.clip {
            canvas.clip_rect(Rect::from_xywh(a, b, l, t), sk::ClipOp::Intersect, false);
        }
        canvas.clip_rrect(
            sk::RRect::new_rect_xy(Rect::from_xywh(x, y, cw, ch), motion.radius, motion.radius),
            sk::ClipOp::Intersect,
            true,
        );
        blit(canvas, img, Rect::from_xywh(ix, iy, iw, ih), motion.alpha);
        canvas.restore();
    }
}

fn screen(
    ui: &mut Ui<'_>,
    layout: &Layout,
    page: &Page,
    top: f32,
    bottom: f32,
    error: Option<(&str, Action)>,
    playing: bool,
    #[cfg(target_os = "android")] extensions: &mut crate::extensions::Extensions,
    #[cfg(target_os = "android")] dpr: f32,
    #[cfg(target_os = "android")] audible: bool,
) -> Option<[f32; 4]> {
    let _scope = lim_ui_core::profile::scope("Body");
    let Layout { x, y, w, h, .. } = *layout;
    if layout.view == "watch" {
        return crate::watch::render(ui, page, x, y, w, h, playing).1;
    }
    let height = (ui.h - top - bottom).max(1.);
    let live = ui.route.name == "live" && ui.route.params["roomId"].as_u64().is_some_and(|n| n > 0);
    if live {
        let stage = social_ui::live_stage(ui, x, y, w);
        social_ui::render(ui, page, x, y, w);
        return Some(stage);
    }
    ui.scroll("page", 0., top, ui.w, height, |ui| {
        let y = y - top;
        let mut range = y;
        if error.is_none() || page.blocks.iter().any(|b| !matches!(b, Block::Text(_))) {
            range += match layout.view.as_str() {
                "home" => crate::tiles::home(ui, page, x, y, w),
                "ranking" => crate::tiles::ranking(ui, page, x, y, w),
                "search" => crate::search_ui::render(ui, page, x, y, w),
                "library" => crate::library_ui::render(ui, page, x, y, w),
                #[cfg(target_os = "android")]
                "settings"
                    if ui.route.name == "plugins"
                        || ui.route.name == "plugin" && ui.route.params["extension"] == true =>
                {
                    extensions.page(ui, x, y, w, dpr, audible)
                }
                "settings" => crate::settings_ui::render(ui, page, x, y, w),
                "social" => social_ui::render(ui, page, x, y, w),
                _ => {
                    let mut py = y;
                    for b in &page.blocks {
                        py += ui.block(b, x, py, w)
                    }
                    py - y
                }
            };
        }
        if let Some((message, action)) = error {
            let bw = w.min(448.);
            let left = x + (w - bw) * 0.5;
            let by = if range > y {
                range + 12.
            } else {
                y + (height * 0.22).min(128.)
            };
            ui.rect(left, by, bw, 148., 16., ui.p.surface);
            ui.center("加载失败", left, by + 12., bw, 32., 16., true, ui.p.ink);
            ui.text(
                message,
                left + 18.,
                by + 44.,
                bw - 36.,
                13.,
                false,
                ui.p.muted,
                2,
            );
            ui.rect(left + (bw - 88.) / 2., by + 94., 88., 38., 19., ui.p.cta);
            ui.center(
                "重试",
                left + (bw - 88.) / 2.,
                by + 94.,
                88.,
                38.,
                14.,
                true,
                ui.p.on_cta,
            );
            ui.hit(left + (bw - 88.) / 2., by + 94., 88., 38., action);
            range = by + 148.;
        }
        range + if ui.w <= 750. { 32. } else { 56. }
    });
    None
}

fn modal(ui: &mut Ui<'_>, dialog: &Modal, unread: u64, popup: &mut popup::Popup) {
    let p = ui.p;
    let (w, h) = (ui.w, ui.h);
    ui.hit(0., 0., w, h, run("ui.dismiss"));
    let dialog_window = matches!(dialog, Modal::Input(..) | Modal::Confirm(..));
    if dialog_window {
        popup.scrim(ui, p.scrim);
    }
    let origin = match dialog {
        Modal::Menu(_, point) => *point,
        _ => (w - 28., 24.),
    };
    popup.group(ui, dialog_window, origin);
    match dialog {
        Modal::More => chrome::render_more(ui, unread),
        Modal::Menu(items, mouse) => crate::menu_ui::render(ui, items, *mouse),
        Modal::Confirm(label, _) | Modal::Input(label, _) => {
            let edit = matches!(dialog, Modal::Input(..));
            let width = 416f32.min(w - 32.);
            let height = if edit { 188. } else { 158. };
            let x = (w - width) / 2.;
            let y = ((h - height) / 2.).max(0.);
            ui.rect(x, y, width, height, 16., p.surface);
            ui.hit(x, y, width, height, Action::None);
            ui.text(
                label,
                x + 22.,
                y + 20.,
                width - 44.,
                16.,
                true,
                p.ink,
                if edit { 2 } else { 3 },
            );
            if edit {
                ui.rect(x + 20., y + 66., width - 40., 44., 10., p.soft);
                ui.border(x + 20., y + 66., width - 40., 44., 10., p.strong);
                ui.hit(x + 20., y + 66., width - 40., 44., run("ui.focus"));
                ui.field(x + 32., y + 66., width - 64., 44., "请输入", 15.);
            }
            for (i, (text, action)) in [("取消", "ui.dismiss"), ("确定", "ui.submit")]
                .into_iter()
                .enumerate()
            {
                let bx = x + width - 188. + 88. * i as f32;
                let by = y + height - 58.;
                ui.rect(bx, by, 80., 38., 19., if i == 0 { p.soft } else { p.cta });
                ui.center(
                    text,
                    bx,
                    by,
                    80.,
                    38.,
                    14.,
                    true,
                    if i == 0 { p.ink } else { p.on_cta },
                );
                ui.hit(bx, by, 80., 38., run(action));
            }
        }
        Modal::Drawer(_) => {}
    }
}

fn blit(canvas: &sk::Canvas, image: &sk::Image, dst: Rect, alpha: f32) {
    let mut paint = fill(sk::Color::WHITE);
    paint.set_alpha_f(alpha.clamp(0., 1.));
    canvas.draw_image_rect_with_sampling_options(
        image,
        None,
        dst,
        sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
        &paint,
    );
}
/// Frame content changes at video cadence. The node and its hit geometry
/// stay mounted. The shell explicitly requests a replay for new content.
#[derive(Clone, Default)]
pub(super) struct Stage(std::rc::Rc<std::cell::RefCell<Option<sk::Picture>>>);
impl NativeDraw for Stage {
    fn draw(&self, canvas: &sk::Canvas) {
        if let Some(pic) = self.0.borrow().as_ref() {
            canvas.draw_picture(pic, None, None);
        }
    }
}
fn stage_picture(app: &App, w: f32, h: f32, radius: f32) -> Result<sk::Picture> {
    let _scope = lim_ui_core::profile::scope("Playback");
    let mut recorder = sk::PictureRecorder::new();
    let c = recorder.begin_recording(Rect::from_wh(w, h), false);
    c.save();
    c.clip_rrect(
        sk::RRect::new_rect_xy(Rect::from_wh(w, h), radius, radius),
        sk::ClipOp::Intersect,
        true,
    );
    let status = &app.player.status;
    if status.video_ready {
        #[cfg(target_os = "android")]
        {
            let mut paint = sk::Paint::default();
            paint.set_blend_mode(sk::BlendMode::Clear);
            c.draw_rect(Rect::from_wh(w, h), &paint);
        }
        #[cfg(not(target_os = "android"))]
        if let Some(frame) = &app.media.frame {
            c.draw_rect(Rect::from_wh(w, h), &fill(sk::Color::BLACK));
            let mut dst = crop(w, h, frame, true);
            match s(&app.screen.route.params["aspectRatio"]) {
                "fill" => dst = crop(w, h, frame, false),
                "16:9" | "4:3" => {
                    let ratio = if app.screen.route.params["aspectRatio"] == "16:9" {
                        16. / 9.
                    } else {
                        4. / 3.
                    };
                    let width = w.min(h * ratio);
                    let height = width / ratio;
                    dst = Rect::from_xywh((w - width) / 2., (h - height) / 2., width, height);
                }
                _ => {}
            }
            c.save();
            if app.screen.route.params["mirrorHorizontal"] == true {
                c.translate((w, 0.));
                c.scale((-1., 1.));
            }
            blit(c, frame, dst, 1.);
            c.restore();
        }
    } else if let Some(image) = &app.media.poster {
        blit(c, image, crop(w, h, image, false), 1.);
    }
    let pos = status.position_ms;
    let fonts = &app.scene.fonts;
    if status.live {
        app.live_chat
            .paint(c, fonts, w, h, &app.settings, status.paused, app.reduced)
    }
    for (text, x, y, argb) in app.tracks.danmaku(pos) {
        let mut row = paragraph(
            fonts,
            &text,
            app.tracks.danmaku_font_size(),
            true,
            sk::Color::from(argb),
            1,
            false,
        );
        if let Ok(pic) = row.layout_and_record(16384.) {
            let line = row.paragraph();
            let at = (x * w - line.longest_line() / 2., y * h - line.height() / 2.);
            c.draw_picture(pic, Some(&sk::Matrix::translate(at)), None);
        }
    }
    let cue = app.tracks.subtitle(pos);
    if !cue.is_empty() {
        let width = w * 0.91;
        let mut p = paragraph(
            fonts,
            &cue,
            (w / 43.).clamp(15., 26.),
            true,
            sk::Color::WHITE,
            0,
            true,
        );
        if let Ok(pic) = p.layout_and_record(width.ceil()) {
            let text_h = p.paragraph().height();
            let y = (h
                - text_h
                - if app.media.visible {
                    (h * 0.22).clamp(42., 90.)
                } else {
                    h * 0.06
                })
            .max(0.);
            let bw = (p.paragraph().longest_line() + 16.).min(w);
            c.draw_round_rect(
                Rect::from_xywh((w - bw) / 2., y - 2., bw, text_h + 4.),
                5.,
                5.,
                &fill(sk::Color::from(0xa8000000)),
            );
            c.draw_picture(
                pic,
                Some(&sk::Matrix::translate(((w - width) / 2., y))),
                None,
            );
        }
    }
    c.restore();
    let picture = recorder
        .finish_recording_as_picture(None)
        .ok_or_else(|| anyhow::anyhow!("stage picture unavailable"))?;
    Ok(picture)
}

impl App {
    pub(super) fn page_viewport(&self) -> Rect {
        let (top, bottom) = chrome::metrics(self.w, self.h, &self.screen.route, &self.settings);
        Rect::new(0., top + self.safe[0], self.w, self.h - bottom)
    }
    pub(super) fn freeze_page(&mut self) {
        self.outgoing = None;
        if self.scene.layers.is_empty()
            || self.reduced
            || self.w <= 1.
            || self.fullscreen()
            || self.pip
        {
            return;
        }
        let (top, mut bottom) = chrome::metrics(self.w, self.h, &self.screen.route, &self.settings);
        // The mini bar has its own exit layer. Never bake a second, stationary
        // copy into the leaving page.
        if self.overlays.mini_visible() {
            bottom += if self.w <= 750. {
                57. + self.safe[2]
            } else {
                70.
            };
        }
        let mut recorder = sk::PictureRecorder::new();
        let c = recorder.begin_recording(Rect::from_wh(self.w, self.h), false);
        c.save();
        c.clip_rect(
            Rect::new(0., top + self.safe[0], self.w, self.h - bottom),
            sk::ClipOp::Intersect,
            false,
        );

        c.scale((1. / self.dpr, 1. / self.dpr));
        // An idle Ganesh pass may already have frozen the exact physical
        // pixels. Reuse those pixels for every exit frame. A shared cover
        // consumes its own snapshot (with the old poster removed) earlier.
        let result = if let Some(mut page) = self.prepared_page.take() {
            c.draw_image(&page.image_snapshot(), (0., 0.), None);
            Ok(())
        } else {
            self.scene.render(c, Palette::new(self.system_dark).bg)
        };
        c.restore();
        if result.is_ok() {
            self.outgoing = recorder.finish_recording_as_picture(None)
        }
    }
    pub fn draw(&mut self, canvas: &sk::Canvas) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("Draw");
        self.draw_pass(canvas, true)
    }
    fn draw_pass(&mut self, canvas: &sk::Canvas, check_bounds: bool) -> Result<()> {
        // Scroll offsets and decoded image/video slots already drive LIM.
        // Reusing the mounted tree also avoids reserializing large DTOs for
        // QuickJS when none of the shell signals have changed.
        // Network replies and Media3 readiness can change the watch model
        // several times within the 320 ms morph. Keep decoding immediately,
        // then present the newest model in one rebuild at the endpoint.
        let keep_cover = matches!((&self.media.transition,&self.animation),
            (Some(Transition::Cover{start,..}),Some(a)) if a.start==*start && a.motion.image.is_some())
            && self.pointer.is_none()
            && self.modal.is_none()
            && !self.reduced
            && self.offsets.is_none()
            && !self.scene.needs_window();
        if keep_cover && self.in_stage() {
            self.media.rect = self.media.stage;
        }
        if (!self.rebuild || keep_cover)
            && let Some((palette, top)) = self.retained
        {
            if let Some(animation) = &mut self.animation {
                animation.advance(&mut self.scene)?;
                if animation.motion.kind.starts_with("fullscreen-") {
                    self.media.rect = animation.motion.rect;
                }
                return self.replay(canvas, palette, top);
            }
            if !self.scene.script.animating()
                && self.previous.is_none()
                && self.media.transition.is_none()
            {
                return self.replay(canvas, palette, top);
            }
        }
        let (w, h) = (self.w, self.h);
        let full = self.fullscreen() || self.pip;
        self.popup.sync(self.modal.as_ref(), self.reduced);
        let drawer = social_ui::is_drawer(&self.screen.route);
        let mut settings = self.settings.clone();
        if self.override_dark {
            settings["themeMode"] = json!("dark");
        }
        let [st, sr, sb, sl] = self.safe;
        merge(
            &mut settings,
            json!({"immersive":full,"coarsePointer":self.coarse,"reducedMotion":self.reduced,"safeAreaInsetBottom":sb,"safeAreaInsetTop":st,"moreMenuOpen":matches!(self.modal,Some(Modal::More))}),
        );
        let backing = if drawer {
            self.stack
                .iter()
                .rev()
                .find(|screen| !social_ui::is_drawer(&screen.route))
        } else {
            None
        };
        let current = backing.unwrap_or(&self.screen);
        let mut route = current.route.clone();
        let in_stage = self.stage_matches(current);
        let playing = self.media.playing();
        let dormant = if !playing
            && !self.media.dormant_dismissed
            && !matches!(route.name, "detail" | "player" | "login")
            && settings["restoreQueueOnLaunch"] == true
            && settings["enableMiniPlayer"] != false
        {
            self.queue.dormant_item()
        } else {
            None
        };
        if playing || dormant.is_some() {
            let mut data = self.media.ui(&self.queue, &self.tracks, self.coarse);
            if self.player.status.live {
                data["danmakuEnabled"] = self.live_chat.enabled().into()
            }
            merge(
                &mut data,
                json!({"safeBottom":sb,"safeTop":st,"safeLeft":sl,"safeRight":sr,"desktopMini":self.pip,
                "pipSupported":cfg!(not(target_os="android"))&&!self.player.status.live,
                "activePluginCount":self.player.active_nodes().len(),
                "reducedMotion":self.reduced}),
            );
            #[cfg(target_os = "android")]
            if self.extensions.connected() {
                data["activePluginCount"] = (self.player.active_nodes().len() + 1).into();
                data["externalEffect"] = true.into();
            }
            if let Some(author) = current.page.extra["detail"]["authorName"]
                .as_str()
                .filter(|name| !name.is_empty())
            {
                data["authorName"] = author.into()
            }
            if matches!(
                self.modal.as_ref().or(self.popup.closing()),
                Some(Modal::Drawer(_))
            ) {
                let meta = &current.page.extra;
                let names = self
                    .player
                    .active_nodes()
                    .iter()
                    .map(|v| match s(&v["pluginId"]) {
                        "org.miaobb.pitch" => "变调",
                        "org.miaobb.equalizer" => "均衡器",
                        "org.miaobb.reverb" => "混响",
                        "org.miaobb.dynamics" => "动态处理",
                        other => other,
                    })
                    .collect::<Vec<_>>();
                merge(
                    &mut data,
                    json!({"detail":meta["detail"],"partId":meta["partId"],"videoId":meta["videoId"],
                  "audioScenes":self.media.scenes,"activeNodes":self.player.active_nodes(),"streamInfo":self.player.status.stream_info,"activePluginNames":names,"pluginsBypassed":!self.media.bypassed.is_empty(),
                  "danmakuCount":meta["detail"]["danmakuCount"],"audioFocusMode":self.player.status.audio_only,
                  "fullscreen":full,"sidebar":full&&w>=960.,"sleepMode":self.media.stop_at}),
                );
                if let Some(Action::Play {
                    video_id, part_id, ..
                }) = &self.media.current
                {
                    data["videoId"] = json!(video_id);
                    data["partId"] = json!(part_id);
                }
                if matches!(&self.modal,Some(Modal::Drawer(section)) if section=="download") {
                    merge(&mut data, self.media.downloads.clone());
                    data["downloadPending"] = json!(matches!(
                        self.mutation,
                        Some(("player.downloadBatch" | "downloads.start", _))
                    ));
                }
            }
            if !current.page.extra["chapters"].is_null() {
                data["chapters"] = current.page.extra["chapters"].clone()
            }
            route.params["playerUi"] = data;
        }
        let (mut top, bottom) = chrome::metrics(w, h, &route, &settings);
        if !full {
            top += st
        }
        let mini = (playing || dormant.is_some())
            && !in_stage
            && route.name != "login"
            && route.params["roomId"].is_null()
            && settings["enableMiniPlayer"] != false
            && !full;
        let mini_h = if mini {
            if w <= 750. { 57. + sb } else { 70. }
        } else {
            0.
        };
        let mut state = json!({"w":w,"h":h,"dpr":self.dpr,"top":top,"bottom":bottom,"mini":mini_h,"route":route.name,
            "params":{"tab":route.params["tab"],"roomId":route.params["roomId"],"videoId":route.params["videoId"],
                       "dynamicId":route.params["dynamicId"],"mid":route.params["mid"],"pluginId":route.params["pluginId"],"id":route.params["id"]},
            "settings":{"themeMode":settings["themeMode"],"followSystem":settings["followSystem"]},"systemDark":self.system_dark,"fullscreen":full,"reduced":self.reduced,
            "loading":self.loading||self.appending||self.mutation.is_some(),"coarse":self.coarse,"toast":self.toast.as_ref().map(|t|&t.0)});
        if let Some((_, start)) = &self.previous {
            state["transition"] = json!({"kind":if self.media.transition.is_some()||self.outgoing.is_none()||drawer{"none"}else{"page"},"elapsedMs":start.elapsed().as_secs_f64()*1000.})
        } else {
            // Same-view filter edits, reduced motion and interrupted navigation
            // are final states. Never let the shell start another automatic flight.
            state["transition"] = json!({"kind":"none","elapsedMs":0})
        }
        let scene = &mut self.scene;
        let layout = scene.script.update(&mut scene.engine, scene.root, &state)?;
        let p = Palette::new(layout.dark);
        if self.rebuild {
            self.last_draw = Instant::now();
            scene.momentum.clear();
            if self.offsets.is_none() {
                for (&key, lane) in &scene.lanes {
                    if lane.state.is_dragging() || lane.state.is_animating() {
                        scene.momentum.insert(key, lane.state.clone());
                    }
                }
            }
            let mut offsets = self.offsets.take().unwrap_or_else(|| scene.offsets());
            if let Some(base) = backing {
                for (&key, &value) in &base.offsets {
                    offsets.entry(key).or_insert(value);
                }
            }
            scene.clear()?;
            #[cfg(target_os = "android")]
            {
                scene.show_field = !drawer
                    && self.modal.is_none()
                    && (self.previous.is_none() || self.editor.active);
            }
            let parent = scene.layer(layout.body, w, h);
            let fonts = scene.fonts.clone();
            let editor = &self.editor;
            let mut ui = Ui {
                window: None,
                images: &self.images,
                mouse: (!self.coarse && self.modal.is_none()).then_some(self.mouse),
                scene,
                parent,
                offsets: &mut offsets,
                fonts,
                p,
                w,
                h,
                route: &route,
                settings: &settings,
                auth: &self.auth,
                loading: self.loading && backing.is_none(),
                pending: self.mutation.is_some() || self.appending,
                draft: &editor.text,
                position_ms: self.player.status.position_ms,
                editing: editor.active && self.modal.is_none(),
                preedit: &editor.preedit,
                select_all: editor.all,
                cursor: editor.cursor,
            };
            let mut page = std::borrow::Cow::Borrowed(current.page.as_ref());
            if layout.view == "watch" {
                let page = page.to_mut();
                page.extra["queue"] = self.queue.extra();
                if in_stage {
                    page.blocks.extend(self.tracks.blocks())
                }
            } else if route.name == "plugin" {
                let page = page.to_mut();
                page.extra["pluginSettings"] = self.media.effects.clone();
                page.extra["activeNodes"] = json!(self.player.active_nodes());
                page.extra["hasSource"] = playing.into();
            }
            #[cfg(target_os = "android")]
            if route.name == "settings" && page.extra["diagnostics"].is_object() {
                // Do not put service state or the author's task results in diagnostics.
                page.to_mut().extra["diagnostics"]["plugins"]=Value::Array(self.extensions.items().iter()
                    .map(|item|json!({"name":item["name"],"version":item["version"],"enabled":item["enabled"]})).collect());
            }
            let error = self.error.as_deref().zip(self.retry.clone());
            let slot = if full {
                Some([0., 0., w, h])
            } else if drawer && backing.is_none() {
                None
            } else {
                screen(
                    &mut ui,
                    &layout,
                    &page,
                    top,
                    bottom + mini_h,
                    if drawer { None } else { error },
                    in_stage,
                    #[cfg(target_os = "android")]
                    &mut self.extensions,
                    #[cfg(target_os = "android")]
                    self.dpr,
                    #[cfg(target_os = "android")]
                    (playing && !self.player.status.paused && !self.player.status.ended),
                )
            };
            let stage = slot.map(|mut r| {
                if layout.view == "watch" && !full && w <= 750. {
                    r[3] = (r[3] - 1.).max(0.);
                }
                r
            });
            self.overlays
                .sync(in_stage && self.media.visible, mini, self.reduced);
            let mut motion = layout.motion.clone();
            let mut raster = None;
            let mut fallback = false;
            let mut live_target = false;
            let mut live_source = None;
            let mut clock = self.previous.as_ref().map(|(_, at)| *at);
            if let Some(transition) = &self.media.transition {
                clock = Some(match transition {
                    Transition::Full { start, .. } | Transition::Cover { start, .. } => *start,
                });
                let xywh = |v: Rect| [v.left, v.top, v.width(), v.height()];
                let event = match transition {
                    Transition::Full { from, start } => {
                        json!({"kind":if full{"fullscreen-in"}else{"fullscreen-out"},"from":from,"to":stage,"elapsedMs":start.elapsed().as_secs_f64()*1000.})
                    }
                    Transition::Cover {
                        key,
                        from,
                        img,
                        reverse,
                        from_live,
                        start,
                        snapshot,
                    } => {
                        let to = if *reverse {
                            ui.scene.engine.spatial_snapshot(VP)?;
                            ui.scene
                                .visible_media(key, Rect::new(0., top, w, h - bottom - mini_h))
                                .map(|(rect, _, _)| xywh(rect))
                        } else {
                            slot
                        };
                        fallback = to.is_none();
                        if *reverse
                            && let Some(target) = to
                            && let Some(cache) = &self.return_page
                            && cache.background == p.bg
                            && xywh(cache.anchor) == target
                            && cache.page.ptr_eq(&std::rc::Rc::downgrade(&current.page))
                            && self.pointer.is_none()
                            && !current.stale
                            && !ui.scene.needs_window()
                        {
                            let _scope = lim_ui_core::profile::scope("ReturnTexture");
                            // Keep the complete hit tree, but let the renderer skip
                            // its pixels. The mini bar, chrome and poster stay live.
                            ui.scene.engine.set_visual(
                                parent,
                                VisualSpec {
                                    hit: HitMode::PassThroughSelf,
                                    layer: Some(lim_ui_core::SaveLayerSpec {
                                        opacity: lim_ui_core::Prop::Slot(ui.scene.occluded),
                                        ..Default::default()
                                    }),
                                    ..Default::default()
                                },
                            )?;
                            ui.parent = ui.scene.layer(layout.body, w, h);
                            ui.paint(0., 0., w, h, |canvas| {
                                canvas.clip_rect(
                                    Rect::new(0., top, w, h - bottom),
                                    sk::ClipOp::Intersect,
                                    false,
                                );
                                canvas.scale((1. / self.dpr, 1. / self.dpr));
                                canvas.draw_image(&cache.image, (0., 0.), None);
                            });
                        }
                        live_target = !*reverse
                            && in_stage
                            && self.player.status.video_ready
                            && !self.player.status.paused;
                        if *from_live && !fallback {
                            live_source = Some(xywh(*from));
                        }
                        if !fallback
                            && !live_target
                            && !*from_live
                            && !mini
                            && !self.overlays.mini_visible()
                            && w > 750.
                            && self.modal.is_none()
                            && !drawer
                            && self.toast.is_none()
                            && let Some(pic) = self.outgoing.as_ref()
                        {
                            raster = super::cover::Composite::new(
                                canvas,
                                pic,
                                *from,
                                self.dpr,
                                p.bg,
                                snapshot.as_ref(),
                            );
                            if raster.is_some() {
                                state["compositeCover"] = true.into()
                            }
                        }
                        if fallback {
                            // Resolve the destination once. If it has scrolled away,
                            // do not allocate either surface or run a 320 ms timer.
                            clock = self.previous.as_ref().map(|(_, at)| *at);
                            json!({"kind":if self.outgoing.is_some(){"page"}else{"none"},"elapsedMs":start.elapsed().as_secs_f64()*1000.})
                        } else {
                            json!({"kind":if *reverse{"cover-out"}else{"cover-in"},"key":key,"fromLive":from_live,"toLive":live_target,
                                "elapsedMs":start.elapsed().as_secs_f64()*1000.,"from":xywh(*from),"to":to,"image":[img.width(),img.height()]})
                        }
                    }
                };
                state["transition"] = event;
                let scene = &mut *ui.scene;
                motion = scene
                    .script
                    .update(&mut scene.engine, scene.root, &state)?
                    .motion;
            }
            if fallback {
                self.media.transition = None;
                self.return_page = None;
            }
            if motion.image.is_none() {
                raster = None;
            }
            let flat = raster.is_some();
            self.animation = clock.map(|start| Animation {
                state,
                start,
                motion: motion.clone(),
                raster,
            });
            if !flat
                && motion.outgoing_alpha > 0.
                && let Some(pic) = &self.outgoing
            {
                ui.parent = ui.scene.layer(layout.outgoing, w, h);
                ui.paint(0., 0., w, h, |c| {
                    c.draw_picture(pic, None, None);
                });
            }
            self.media.stage = stage;
            self.media.video_node = None;
            self.media.rect = live_source;
            ui.parent = ui.scene.layer(layout.chrome, w, h);
            if !full {
                if let Some((from, start)) = &self.previous
                    && !flat
                {
                    chrome::render_transition(
                        &mut ui,
                        playing && !mini && !in_stage,
                        self.unread,
                        from,
                        start.elapsed().as_secs_f32() * 1000.,
                    );
                } else {
                    chrome::render(&mut ui, playing && !mini && !in_stage, self.unread)
                }
            }
            ui.parent = ui.scene.layer(layout.overlay, w, h);
            let split = matches!(
                self.modal.as_ref().or(self.popup.closing()),
                Some(Modal::Drawer(_))
            ) && full
                && w >= 960.;
            if let Some(mut rect) = stage.filter(|_| in_stage) {
                if motion.kind.starts_with("fullscreen-")
                    && let Some(animated) = motion.rect
                {
                    rect = animated
                }
                if split {
                    rect[2] = (rect[2] - 360.).max(1.);
                }
                let [x, y, rw, rh] = rect;
                if full {
                    ui.rect(0., 0., w, h, 0., sk::Color::BLACK)
                }
                if rw > 0. && rh > 0. {
                    self.media.rect = Some(rect);
                    // Media3 needs its final underlay dimensions early, but a
                    // static video hole behind a moving cover would flash.
                    if motion.image.is_none() || live_target {
                        let flying = motion.kind.starts_with("fullscreen-");
                        let bounds = if flying {
                            Rect::from_wh(w, h)
                        } else {
                            Rect::from_xywh(x, y, rw, rh)
                        };
                        let node = ui.scene.add(
                            ui.parent,
                            bounds,
                            VisualSpec {
                                hit: HitMode::IgnoreSubtree,
                                content: vec![DrawOp::Custom {
                                    draw: Box::new(self.media.surface.clone()),
                                    bounds: BoundsPolicy::Envelope(Rect::from_wh(
                                        bounds.width(),
                                        bounds.height(),
                                    )),
                                }],
                                ..Default::default()
                            },
                        );
                        self.media.video_node = Some(node);
                        {
                            self.overlays.controls(
                                &mut ui,
                                if flying { stage.unwrap_or(rect) } else { rect },
                                &self.player.status,
                                &self.media.title,
                                full,
                                self.media.visible,
                            );
                        }
                    }
                }
            } else if mini {
                let mw = if w <= 750. { w } else { (w - 32.).min(1184.) };
                let mh = if w <= 750. { 57. + sb } else { 58. };
                let rect = [(w - mw) / 2., h - bottom - mini_h, mw, mh];
                if let Some(item) = &dormant {
                    let status = crate::playback::Status {
                        paused: true,
                        duration_ms: item["durationMs"].as_u64().unwrap_or_default(),
                        ..Default::default()
                    };
                    self.overlays.mini(
                        &mut ui,
                        rect,
                        &status,
                        s(&item["title"]),
                        s(&item["coverId"]),
                    );
                } else {
                    self.overlays.mini(
                        &mut ui,
                        rect,
                        &self.player.status,
                        &self.media.title,
                        &self.media.cover,
                    )
                }
            }
            if !mini {
                self.overlays.mini_exit(&mut ui);
            }
            if drawer {
                ui.route = &self.screen.route;
                ui.loading = self.loading;
                if self.previous.is_some() {
                    self.dialog_motion.draw(&mut ui, &self.screen.page, false);
                } else {
                    social_ui::render(&mut ui, &self.screen.page, 0., 0., w);
                }
            }
            if let Some(leaving) = &self.leaving_dialog {
                let route = ui.route;
                let loading = ui.loading;
                ui.route = &leaving.route;
                ui.loading = false;
                for (&id, &pos) in &leaving.offsets {
                    ui.offsets.entry(id).or_insert(pos);
                }
                self.dialog_motion.draw(&mut ui, &leaving.page, true);
                ui.route = route;
                ui.loading = loading;
            }
            if let Some(notice) = &self.notice
                && self.modal.is_none()
            {
                let bw = ui.measure(notice.label, 12., true) + 22.4;
                let width = (ui.measure(&notice.text, 13., false) + bw + 36.).min(w - 32.);
                let height = if self.coarse { 56. } else { 42. };
                let left = (w - width) / 2.;
                let y = (h - bottom - mini_h - height - 16.).max(top);
                let bx = left + width - bw - 9.;
                ui.rect(left, y, width, height, height / 2., p.surface);
                ui.border(left, y, width, height, height / 2., p.strong);
                ui.center(
                    &notice.text,
                    left + 17.,
                    y,
                    width - bw - 36.,
                    height,
                    13.,
                    false,
                    p.ink,
                );
                ui.rect(bx, y + 5., bw, height - 10., height / 2. - 5., p.soft);
                ui.center(notice.label, bx, y, bw, height, 12., true, p.ink);
                ui.hit(left, y, width, height, Action::None);
                ui.hit(bx - 4., y, bw + 8., height, run("ui.notice"));
            }
            let closing = self.popup.closing().cloned();
            if let Some(dialog) = self.modal.as_ref().or(closing.as_ref()) {
                if let Modal::Drawer(section) = dialog {
                    if !split {
                        ui.hit(0., 0., w, h, run("ui.dismiss"));
                    }
                    crate::drawer::render(
                        &mut ui,
                        section,
                        &self.player.status,
                        &self.tracks.blocks(),
                        &self.queue.page(),
                        &self.media.plugins,
                        if split {
                            [0., 0., w, h]
                        } else {
                            self.media.rect.unwrap_or([0., 0., w, h])
                        },
                        &mut self.popup,
                        #[cfg(target_os = "android")]
                        &mut self.extensions,
                        #[cfg(target_os = "android")]
                        self.dpr,
                    );
                } else {
                    ui.editing = editor.active && matches!(self.modal, Some(Modal::Input(..)));
                    #[cfg(target_os = "android")]
                    {
                        ui.scene.show_field = matches!(self.modal, Some(Modal::Input(..)));
                    }
                    modal(&mut ui, dialog, self.unread, &mut self.popup)
                }
            }
            if self.modal.is_some() && !split {
                if let Some(idx) = ui.scene.order.iter().position(|node| {
                    matches!(
                        ui.scene.actions.get(node),
                        Some(Action::Run("ui.dismiss", _))
                    )
                }) {
                    ui.scene.order.drain(..idx);
                }
            }
            // A filter or deletion can shorten a list while scrolled to its
            // previous end. Bounds are known only after measuring the rows.
            // Remount at the clamped offset before presenting the first frame.
            if check_bounds && self.scene.needs_window() {
                self.rebuild = true;
                return self.draw_pass(canvas, false);
            }
            self.rebuild = false;
            self.scan = true;
        }
        self.retained = Some((p, top));
        self.replay(canvas, p, top)
    }
    fn replay(&mut self, canvas: &sk::Canvas, p: Palette, top: f32) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("Present");
        let (w, h) = (self.w, self.h);
        let full = self.fullscreen() || self.pip;
        self.popup.sample(&mut self.scene.engine)?;
        let flying = self
            .animation
            .as_ref()
            .filter(|a| a.motion.kind.starts_with("fullscreen-"))
            .and_then(|a| a.motion.rect);
        self.overlays.sample(&mut self.scene.engine, flying)?;
        if let Some((from, start)) = &self.previous {
            // A clock tick only changes the two small ink layers. The page,
            // including any scrollers and the editor, stays mounted.
            let t = chrome::ease(start.elapsed().as_secs_f32() * 1000.);
            if self.leaving_dialog.is_some() || social_ui::is_drawer(&self.screen.route) {
                self.dialog_motion.sample(
                    &mut self.scene.engine,
                    w,
                    h,
                    if self.leaving_dialog.is_some() {
                        1. - t
                    } else {
                        t
                    },
                )?;
            }
            let [leaving, entering] = self.scene.nav_fade;
            self.scene.engine.set_slot(leaving, 1. - t)?;
            self.scene.engine.set_slot(entering, t)?;
            if w <= 750. {
                let dy = chrome::bottom_offset(from, &self.screen.route, &self.settings, t);
                self.scene
                    .engine
                    .set_slot(self.scene.bottom_shift, sk::Matrix::translate((0., dy)))?;
            }
        }
        if self.scan {
            self.scene.visible_images(&mut self.images, w, h)?;
            self.scan = false;
        }
        if let (Some(id), Some([_, _, rw, rh])) = (self.media.video_node, self.media.rect) {
            #[cfg(not(target_os = "android"))]
            if let Some(frame) = &self.player.frame
                && self.media.serial != Some(frame.serial)
            {
                self.media.frame = Some(lim_image::image_from_rgba8888(
                    frame.width,
                    frame.height,
                    false,
                    &frame.rgba,
                )?);
                self.media.serial = Some(frame.serial);
            }
            let flying = self
                .animation
                .as_ref()
                .map(|a| &a.motion)
                .filter(|m| m.kind.starts_with("fullscreen-"));
            let mut visual = stage_picture(
                self,
                rw,
                rh,
                flying.map_or(if full || w <= 750. { 0. } else { 12. }, |m| m.radius),
            )?;
            if let Some([x, y, _, _]) = flying.and_then(|m| m.rect) {
                let mut recorder = sk::PictureRecorder::new();
                let canvas = recorder.begin_recording(Rect::from_wh(w, h), false);
                canvas.draw_picture(&visual, Some(&sk::Matrix::translate((x, y))), None);
                if let Some(pic) = recorder.finish_recording_as_picture(None) {
                    visual = pic
                }
            }
            *self.media.surface.0.borrow_mut() = Some(visual);
            self.scene.engine.invalidate_node_visual(id, false)?;
        }
        let menu = if let Some(Modal::Menu(items, _)) = &self.modal {
            let hover = self
                .hover
                .as_ref()
                .filter(|_| !self.coarse || self.pointer.is_some())
                .map(|t| t.node);
            let focus = self.focus.and_then(|i| self.scene.order.get(i).copied());
            crate::menu_ui::highlight(&mut self.scene, items, p, hover, focus);
            true
        } else {
            false
        };
        if let Some(a) = &mut self.animation
            && let Some(cache) = &mut a.raster
        {
            cache.draw(&mut self.scene, canvas, &a.motion)?;
        } else {
            let focused = self
                .focus
                .and_then(|index| self.scene.order.get(index))
                .and_then(|id| self.scene.actions.get(id));
            let hover = self
                .hover
                .as_ref()
                .filter(|h| self.scene.actions.contains_key(&h.node))
                .map(|h| &h.action);
            let over_scrub = !self.coarse
                && self.modal.is_none()
                && [hover, focused]
                    .into_iter()
                    .flatten()
                    .any(|action| matches!(action, Action::Run("player.scrub", _)));
            self.scene.clock.timeline_hover(over_scrub);
            self.scene
                .clock
                .advance(self.player.status.position_ms, &mut self.scene.engine)?;
            self.scene.render(canvas, p.bg)?;
        }
        if menu {
            self.dirty = false;
            return Ok(());
        }
        canvas.save();
        canvas.scale((self.dpr, self.dpr));
        if self.modal.is_none()
            && let Some(Transition::Cover { img, .. }) = &self.media.transition
            && let Some(a) = &self.animation
        {
            #[cfg(target_os = "android")]
            if matches!(
                &self.media.transition,
                Some(Transition::Cover {
                    from_live: true,
                    ..
                })
            ) && let Some([x, y, width, height]) = self.media.rect
                && a.motion.image.is_some()
                && a.motion.alpha < 1.
            {
                // The underlay cannot be captured in a SkPicture. Expose it until
                // the flying poster has faded in, then leave only the destination.
                let mut paint = sk::Paint::default();
                paint
                    .set_blend_mode(sk::BlendMode::DstOut)
                    .set_anti_alias(true)
                    .set_alpha_f(1. - a.motion.alpha);
                let radius = if w <= 750. { 0. } else { 12. };
                canvas.draw_round_rect(
                    Rect::from_xywh(x, y, width, height),
                    radius,
                    radius,
                    &paint,
                );
            }
            draw_poster(canvas, img, &a.motion);
        }
        if let Some(id) = self.focus.and_then(|i| self.scene.order.get(i).copied())
            && let Some(rect) = self.scene.bounds(id)
        {
            let mut paint = fill(p.accent);
            paint.set_stroke(true).set_stroke_width(2.);
            canvas.draw_round_rect(rect, 9., 9., &paint);
        }
        if let Some(t) = &self.hover
            && (!self.coarse || self.pointer.is_some())
            && self.scene.actions.contains_key(&t.node)
            && t.action != Action::None
        {
            let rect = t.rect;
            if !matches!(t.action, Action::Run("player.controls" | "player.scrub", _)) {
                let mut paint = fill(p.ink);
                paint.set_alpha(if self.pointer.is_some() { 22 } else { 12 });
                canvas.draw_round_rect(rect, 10., 10., &paint);
            }
            if !self.coarse
                && !matches!(
                    self.screen.route.name,
                    "history" | "favorites" | "downloads" | "later" | "messages"
                )
                && matches!(t.action, Action::Menu(_))
                && rect.width() <= 44.
                && rect.height() <= 44.
            {
                crate::icons::draw(
                    canvas,
                    "more",
                    rect.center_x() - 8.,
                    rect.center_y() - 8.,
                    16.,
                    p.muted,
                );
            }
        }
        if self.pull > 0. {
            let y = top + self.pull - 22.;
            canvas.draw_circle((w / 2., y), 18., &fill(p.surface));
            crate::icons::draw(
                canvas,
                "refresh",
                w / 2. - 9.,
                y - 9.,
                18.,
                if self.pull > 48. { p.accent } else { p.muted },
            );
        }
        canvas.restore();
        self.dirty = false;
        Ok(())
    }
}
