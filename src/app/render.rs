//! The Signals shell owns the viewport, route layout, motion, chrome, drawers,
//! overlays, and every page body (24/24 routes). Native Rust drives retained
//! `StageSurface`, `GallerySurface`, `ExtensionPanelHost`, `MediaImageStore`,
//! and zero-JS-reentry transition/timeline slots directly into `UiEngine`.

use super::*;
use crate::{
    app::layout_metrics as chrome,
    bindings::{glass_motion::SearchFlightSample, stage_surface::StageSyncInput},
};
use lim_host::GpuImportContext;
use lim_ui_core::{
    BoundsPolicy, DrawOp, HitMode, NativeDraw, Prop, Reactive, SaveLayerSpec, UiEngine, VisualSpec,
};
use media::{CoverSource, Transition};
use std::{cell::RefCell, rc::Rc};

/// Dynamic `NativeDraw` wrapper for the softened search backdrop picture.
#[derive(Clone, Default)]
pub(super) struct PictureHandle(Rc<RefCell<Option<sk::Picture>>>);

impl PictureHandle {
    pub(super) fn set(&self, pic: Option<sk::Picture>) {
        *self.0.borrow_mut() = pic;
    }
}

impl NativeDraw for PictureHandle {
    fn draw(&self, canvas: &sk::Canvas) {
        if let Some(pic) = self.0.borrow().as_ref() {
            canvas.draw_picture(pic, None, None);
        }
    }
}

pub(super) enum OutgoingVisual {
    Picture(sk::Picture),
    Frozen { image: sk::Image, dpr: f32 },
}

/// Dynamic `NativeDraw` wrapper for outgoing page crossfade / frozen snapshot.
#[derive(Clone, Default)]
pub(super) struct OutgoingDraw(Rc<RefCell<Option<OutgoingVisual>>>);

impl OutgoingDraw {
    pub(super) fn set(&self, visual: Option<OutgoingVisual>) {
        *self.0.borrow_mut() = visual;
    }
}

impl NativeDraw for OutgoingDraw {
    fn draw(&self, canvas: &sk::Canvas) {
        let guard = self.0.borrow();
        match guard.as_ref() {
            Some(OutgoingVisual::Picture(pic)) => {
                canvas.draw_picture(pic, None, None);
            }
            Some(OutgoingVisual::Frozen { image, dpr }) => {
                canvas.save();
                canvas.scale((1. / (*dpr).max(f32::EPSILON), 1. / (*dpr).max(f32::EPSILON)));
                canvas.draw_image(image, (0., 0.), None);
                canvas.restore();
            }
            None => {}
        }
    }
}

pub(super) struct PendingSearchSoften {
    pub source: sk::Picture,
    pub w: f32,
    pub h: f32,
    pub bg: sk::Color,
    pub flat: bool,
    pub scale: f32,
}

pub(super) struct LeavingSearchOverlay {
    pub rect: Rect,
    pub mode: &'static str,
    pub draft: String,
    pub snapshot: Option<sk::Image>,
    pub bg_alpha_start: f32,
    pub body_alpha_start: f32,
    pub chrome_alpha_start: f32,
}

/// Stable transition playback between structural changes. Intermediate frames
/// sample motion and drive LIM `Slot`s directly in Rust without re-entering
/// QuickJS or reserializing shell state JSON.
pub(super) struct Animation {
    playback: super::transition_motion::TransitionPlayback,
    start_image: Option<sk::Image>,
    cover_image: Option<sk::Image>,
    pub(super) cover_image_is_fallback: bool,
    pub(super) cover_url: Option<String>,
    card_size: Option<[f32; 2]>,
    last_cover_sample: Option<super::transition_motion::CoverOverlaySample>,
    composite: Option<super::cover::CompositeDraw>,
    pub(super) start: Instant,
    pub(super) motion: crate::script::Motion,
}
impl Animation {
    /// Save the last presented sample, then unmask the detail page before
    /// freeze_page without JSON serialization. Never bake the flying poster
    /// or blended feed into a pop.
    pub(super) fn interrupt_cover(
        &mut self,
        engine: &mut UiEngine,
        scene: &mut Scene,
        live_frame: Option<&sk::Image>,
    ) -> Option<super::transition_motion::CoverResume> {
        let resume = self
            .last_cover_sample
            .as_ref()
            .and_then(|sample| {
                let start_img = if sample.live_handed_off {
                    live_frame.cloned().or_else(|| self.start_image.clone())
                } else {
                    self.start_image.clone()
                };
                super::transition_motion::CoverResume::from_motion_with_overlay_and_images(
                    &self.motion,
                    sample,
                    start_img,
                    self.cover_image.clone(),
                    sample.live_handed_off,
                )
            })
            .or_else(|| super::transition_motion::CoverResume::from_motion(&self.motion))?;
        scene.script.clear_transition_mask(engine).ok()?;
        if let Some(composite) = &self.composite {
            composite.set_frame(None);
        }
        Some(resume)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_overlay(
        &mut self,
        engine: &mut UiEngine,
        scene: &Scene,
        elapsed_ms: f64,
        hidden: bool,
        live_frame: Option<&sk::Image>,
        stage_aspect: &str,
        stage_mirror: bool,
    ) -> Result<()> {
        let Some(slots) = scene.script.cover_overlay_slots() else {
            return Ok(());
        };
        if hidden {
            super::transition_motion::TransitionPlayback::clear_cover_overlay_slots(
                engine, &slots,
            )?;
            self.last_cover_sample = None;
            return Ok(());
        }
        if matches!(self.motion.kind.as_str(), "cover-in" | "cover-out") {
            let start_img = if self.motion.kind == "cover-in" && self.motion.alpha < 1.0 {
                live_frame.or(self.start_image.as_ref())
            } else {
                self.start_image.as_ref()
            };
            let input = super::transition_motion::CoverOverlayFrameInput {
                start_image: start_img,
                cover_image: self.cover_image.as_ref(),
                card_size: self.card_size,
                stage_aspect,
                stage_mirror,
            };
            let sample = self.playback.apply_cover_overlay_slots(
                engine,
                &self.motion,
                &slots,
                elapsed_ms,
                input,
            )?;
            self.last_cover_sample = Some(sample);
        } else if matches!(
            self.motion.kind.as_str(),
            "fullscreen-in" | "fullscreen-out"
        ) {
            super::transition_motion::TransitionPlayback::clear_cover_overlay_slots(
                engine, &slots,
            )?;
            super::transition_motion::TransitionPlayback::apply_reading_alpha_slot(
                engine,
                &self.motion,
                slots.reading_alpha,
            )?;
            self.last_cover_sample = None;
        } else {
            super::transition_motion::TransitionPlayback::clear_cover_overlay_slots(
                engine, &slots,
            )?;
            self.last_cover_sample = None;
        }
        Ok(())
    }

    fn advance(&mut self, engine: &mut UiEngine, scene: &mut Scene) -> Result<()> {
        let elapsed_ms = crate::motion::elapsed(&self.start).as_secs_f64() * 1000.;
        self.motion = self.playback.sample(elapsed_ms);
        if let (Some(page_slots), Some(sheet_slots)) = (
            scene.script.page_transition_slots(),
            scene.script.sheet_slots(),
        ) {
            self.playback.apply_slots(
                engine,
                &self.motion,
                &page_slots,
                &sheet_slots,
                elapsed_ms,
            )?;
        }
        Ok(())
    }
}
pub(super) use crate::motion::RectFlight as SearchFlight;

impl App {
    pub(super) fn page_viewport(&self) -> Rect {
        let (bar_h, bottom) = chrome::metrics(self.w, self.h, &self.screen.route, &self.settings);
        let top = if bar_h > 0. {
            bar_h + self.safe[0]
        } else if self.screen.route.name == "following" && self.auth["status"] == "authenticated" {
            let mobile = self.w <= chrome::NARROW;
            let side = if mobile { 44. } else { 48. };
            let gap = if mobile { 16. } else { 18.390625 };
            let up_h = 8.78125 + side + 6.390625 + 24.;
            self.safe[0] + chrome::edge(self.w) + up_h + gap + 44.
        } else {
            0.
        };
        Rect::new(0., top, self.w, self.h - bottom)
    }

    pub(super) fn freeze_page(&mut self, engine: &mut UiEngine) {
        self.outgoing = None;
        if self.scene.layers.is_empty() || self.w <= 1. || self.fullscreen() || self.pip {
            return;
        }
        let mut recorder = sk::PictureRecorder::new();
        let c = recorder.begin_recording(Rect::from_wh(self.w, self.h), false);
        c.save();
        c.scale((1. / self.dpr, 1. / self.dpr));
        let result = if let Some((mut page, _)) = self.prepared_page.take() {
            c.draw_image(page.image_snapshot(), (0., 0.), None);
            Ok(())
        } else {
            self.scene.capture_page_offscreen(
                engine,
                c,
                self.retained
                    .map_or_else(|| canvas_bg(self.system_dark), |(bg, _, _)| bg),
            )
        };
        c.restore();
        if result.is_ok() {
            self.outgoing = recorder.finish_recording_as_picture(None)
        }
    }

    fn sleep_remaining_minutes(&self) -> Option<u64> {
        self.media.timer.map(|end| {
            end.saturating_duration_since(crate::motion::now())
                .as_secs()
                .div_ceil(60)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn build_stage_projection(
        &self,
        route: &Route,
        page: &Page,
        in_stage: bool,
        full: bool,
        w: f32,
        media_images: &mut crate::bindings::media_image::MediaImageStore,
    ) -> Value {
        let player_ui = self.queue.player_ui();
        let detail = &page.extra["detail"];
        let room = &page.extra["room"];
        let is_live_route = route.name == "live" && (room.is_object() || route.params["roomId"].as_u64().unwrap_or(0) > 0);
        let title = if in_stage && !self.media.title.is_empty() {
            self.media.title.as_str()
        } else if is_live_route {
            s(&room["title"])
        } else {
            s(&detail["title"])
        };
        let poster_url = if in_stage && !self.media.cover.is_empty() {
            self.media.cover.as_str()
        } else if is_live_route {
            room["coverResourceId"]
                .as_str()
                .or_else(|| room["coverUrl"].as_str())
                .or_else(|| room["keyframeUrl"].as_str())
                .or_else(|| room["cover"].as_str())
                .unwrap_or_default()
        } else {
            detail["coverResourceId"]
                .as_str()
                .or_else(|| detail["coverUrl"].as_str())
                .or_else(|| detail["cover"].as_str())
                .or_else(|| page.poster.as_ref().map(|c| c.cover.as_str()))
                .unwrap_or_default()
        };
        let drawer_split = self.active_drawer.as_deref().is_some_and(|sec| {
            full && w >= 960. && !crate::projections::drawer::is_live_selector(self.player.status.live, sec)
        });
        let sleep_remaining_minutes = self.sleep_remaining_minutes();
        let chapters_from_tracks: Vec<Value> = self
            .tracks
            .chapters_list()
            .iter()
            .map(|ch| {
                json!({
                    "fromMs": ch.from_ms,
                    "toMs": ch.to_ms,
                    "title": ch.title,
                    "imgUrl": ch.img_url,
                })
            })
            .collect();
        let chapters: &[Value] = if !chapters_from_tracks.is_empty() {
            &chapters_from_tracks
        } else {
            page.extra["chapters"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
        };
        let matched_scrub_chapter = self.media.scrub.and_then(|ms| {
            let mut matched: Option<&Value> = None;
            for ch in chapters {
                let from_ms = ch["fromMs"]
                    .as_u64()
                    .or_else(|| ch["from_ms"].as_u64())
                    .unwrap_or(0);
                if from_ms <= ms {
                    matched = Some(ch);
                } else {
                    break;
                }
            }
            matched
        });
        let scrub_chapter_title = matched_scrub_chapter
            .and_then(|ch| ch["title"].as_str())
            .unwrap_or_default();
        let scrub_thumb_url = if self.media.scrub.is_some() {
            self.media.gesture["thumbUrl"]
                .as_str()
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    matched_scrub_chapter.and_then(|ch| {
                        ch["imgUrl"]
                            .as_str()
                            .or_else(|| ch["coverResourceId"].as_str())
                            .or_else(|| ch["coverUrl"].as_str())
                            .or_else(|| ch["cover"].as_str())
                            .filter(|v| !v.is_empty())
                    })
                })
                .unwrap_or_default()
        } else {
            ""
        };
        let auto_next_title = s(&player_ui["autoNextTarget"]["title"]);
        let auto_next_seconds = player_ui["autoNextSeconds"].as_u64().filter(|&v| v > 0);
        let live_online = if is_live_route {
            room["liveStatus"].as_u64().unwrap_or(0) == 1 || room["isLive"] == true
        } else {
            true
        };
        let input = crate::projections::player::PlayerStageInput {
            active: in_stage,
            is_live_route,
            status: &self.player.status,
            title,
            poster_url,
            aspect_ratio: s(&self.tray_view["aspectRatio"]),
            mirror_horizontal: self.tray_view["mirrorHorizontal"] == true,
            fullscreen: self.fullscreen(),
            pip: self.pip,
            pip_supported: self.platform.supports_pip() && !self.player.status.live && !is_live_route,
            locked: self.media.locked,
            controls_visible: self.media.visible || self.keep_video_controls(),
            drawer_open: self.active_drawer.is_some(),
            drawer_split,
            boost_active: self.media.boost,
            gestures_enabled: self.settings["enablePlayerGestures"] != false,
            scrub_ms: self.media.scrub,
            scrub_thumb_url,
            scrub_chapter_title,
            can_next: self.queue.can_next(),
            can_prev: self.queue.can_prev(),
            show_danmaku: self.scene.preferences.comments,
            danmaku_enabled: if self.player.status.live || is_live_route {
                self.live_chat.is_enabled()
            } else {
                self.tracks.danmaku_enabled()
            },
            show_subtitles: self.scene.preferences.subtitles,
            subtitles_enabled: self.tracks.subtitles_enabled(),
            sleep_remaining_minutes,
            sleep_end_of_track: self.media.stop_at.as_deref() == Some("end-of-track"),
            loop_a: player_ui["loopA"].as_u64(),
            loop_b: player_ui["loopB"].as_u64(),
            loop_count: player_ui["loopCount"].as_u64().unwrap_or(0),
            chapters,
            gesture_hud: &self.media.gesture,
            auto_next_title,
            auto_next_seconds,
            live_online,
            live_notice: None,
            coarse: self.coarse,
            reduced: self.reduced,
            safe: self.safe,
        };
        let mut stage = crate::projections::player::player_stage_projection(&input, media_images);
        let media_key = if is_live_route {
            String::new()
        } else {
            let vid = s(&route.params["videoId"]);
            if !vid.is_empty() {
                vid.to_owned()
            } else {
                s(&detail["videoId"]).to_owned()
            }
        };
        if let Some(obj) = stage.as_object_mut() {
            obj.insert("mediaKey".into(), json!(media_key));
        }
        stage
    }

    pub(super) fn prepare_scene(
        &mut self,
        engine: &mut UiEngine,
        _check_bounds: bool,
    ) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("PrepareScene");
        if self.pending_ts_overlay_dismiss {
            self.dismiss_ts_overlay(engine, true);
        }
        let keep_cover = matches!((&self.media.transition, &self.animation),
            (Some(Transition::Cover { start, .. }), Some(a)) if a.start == *start && a.motion.image.is_some())
            && self.pointer.is_none()
            && !self.has_active_modal()
            && !self.reduced
            && self.offsets.is_none();
        if keep_cover && self.in_stage() {
            self.media.rect = self.media.stage;
            if let Some(a) = &mut self.animation
                && a.motion.kind == "cover-in"
            {
                a.playback.set_to_live(
                    self.player.status.video_ready
                        && !self.player.status.paused
                        && self.media.frame.is_some(),
                );
            }
        }
        if (!self.rebuild || keep_cover)
            && let Some((bg, dark, top)) = self.retained
        {
            if let Some(animation) = &mut self.animation {
                animation.advance(engine, &mut self.scene)?;
                if let Some(frame) = animation.motion.fullscreen_frame() {
                    self.media.rect = Some(frame.rect);
                }
                return self.sync_slots(engine, bg, dark, top);
            }
            if !self.scene.script.animating()
                && (self.previous.is_none() || self.search_flight.is_some())
                && self.media.transition.is_none()
            {
                return self.sync_slots(engine, bg, dark, top);
            }
        }
        let (w, h) = (self.w, self.h);
        let physical_size = self.physical_size();
        let full = self.fullscreen() || self.pip;
        let drawer_route = router::is_drawer(&self.screen.route);
        let mut settings = self.settings.clone();
        if self.override_dark {
            settings["themeMode"] = json!("dark");
        }
        let [st, sr, sb, sl] = self.safe;
        let search_ime_height = if self.has_active_modal() {
            0.
        } else if self.platform.uses_native_editor()
            && self.screen.route.name == "search"
            && s(&self.screen.route.params["query"]).is_empty()
            && self.wants_text()
            && self.search_flight.is_some()
            && self.keyboard.last > 0.
        {
            self.keyboard.height.max(self.keyboard.last)
        } else {
            self.keyboard.height
        };
        merge(
            &mut settings,
            json!({
                "imeHeight": self.keyboard.height,
                "searchImeHeight": search_ime_height,
                "lastImeHeight": self.keyboard.last,
                "immersive": full,
                "coarsePointer": self.coarse,
                "reducedMotion": self.reduced,
                "safeAreaInsetBottom": sb,
                "safeAreaInsetTop": st,
                "safeLeft": sl,
                "safeRight": sr,
                "dpr": self.dpr,
                "gpu": self.renderer_is_gpu
            }),
        );
        let backing_index = if drawer_route {
            self.retained_pages
                .values()
                .rposition(|screen| !router::is_drawer(&screen.route))
        } else {
            None
        };
        let backing = backing_index.and_then(|idx| self.retained_pages.values().nth(idx));
        let current = backing.unwrap_or(&self.screen);
        if current.route.name == "settings" {
            settings["installedMbx"] = Value::Array(
                self.extensions
                    .items()
                    .iter()
                    .map(|p| json!({"name":p["name"],"version":p["version"],"enabled":p["enabled"]}))
                    .collect(),
            );
            settings["updateChecking"] = json!(self.updater.checking());
            settings["buildInfo"] = self.build_info.to_json();
        }
        let mut route = self.search_projection(current.projection());
        if self.tray_view.is_object() {
            merge(&mut route.params, self.tray_view.clone());
        }
        let in_stage = self.stage_matches(current);
        let playing = self.media.playing();
        let frame = chrome::frame(&route);
        let dormant = if !playing
            && !self.media.dormant_dismissed
            && frame.resume
            && self.playback_policy.mini
        {
            self.queue.dormant_item()
        } else {
            None
        };
        if playing || dormant.is_some() {
            let mut data = self.media.ui(&self.queue, &self.tracks, self.coarse);
            if self.player.status.live {
                data["danmakuEnabled"] = self.live_chat.enabled().into();
            }
            merge(
                &mut data,
                json!({
                    "safeBottom": sb,
                    "safeTop": st,
                    "safeLeft": sl,
                    "safeRight": sr,
                    "desktopMini": self.pip,
                    "pipSupported": self.platform.supports_pip() && !self.player.status.live,
                    "activePluginCount": self.extensions.active_nodes().len(),
                    "reducedMotion": self.reduced
                }),
            );
            if self.extensions.connected() {
                data["activePluginCount"] = (self.extensions.active_audio_count()).into();
                data["externalEffect"] = true.into();
            }
            if let Some(author) = current.page.extra["detail"]["authorName"]
                .as_str()
                .filter(|name| !name.is_empty())
            {
                data["authorName"] = author.into();
            }
            if !current.page.extra["chapters"].is_null() {
                data["chapters"] = current.page.extra["chapters"].clone();
            }
            route.params["playerUi"] = data;
        }
        let (mut top, bottom) = chrome::metrics(w, h, &route, &settings);
        if !full && frame.inset {
            top += st;
        }
        let mini = (playing || dormant.is_some())
            && !in_stage
            && frame.mini
            && self.playback_policy.mini
            && !full;
        let primary = chrome::primary(&route);
        let dock = chrome::Dock::at(w, h, self.safe, primary);
        let reserve = if primary && dock.phone { 92. } else { 0. };
        let mini_h = if mini { 84. } else { 0. };

        let update_modal_payload = self
            .updater_modal
            .as_ref()
            .and_then(overlays::update_modal_payload);
        let action_banner_payload = overlays::action_banner_payload(self.notice.as_ref());
        let retry_confirm_payload = overlays::retry_confirm_payload(self.retry_confirm.as_ref());
        let pending_input_payload = overlays::pending_input_payload(self.pending_input.as_ref());

        let dark_resolved = {
            let mode = settings["themeMode"]
                .as_str()
                .unwrap_or(if settings["followSystem"] == true {
                    "system"
                } else {
                    "light"
                });
            mode == "dark" || (mode == "system" && self.system_dark)
        };

        let drawer_data = if let Some(section) = self.active_drawer.as_deref() {
            let active_nodes = self.extensions.active_nodes().to_vec();
            let active_plugin_names: Vec<String> = active_nodes
                .iter()
                .map(|node| {
                    self.extensions
                        .items()
                        .iter()
                        .find(|i| i["id"] == node["pluginId"])
                        .map(|i| s(&i["name"]).to_owned())
                        .unwrap_or_else(|| s(&node["pluginId"]).to_owned())
                })
                .collect();
            let active_plugin_count = if self.extensions.connected() {
                self.extensions.active_audio_count()
            } else {
                active_nodes.len()
            };
            let selected_ext_id = s(&self.tray_view["extensionId"]).to_owned();
            let catalog_json = (section == "plugins").then(|| {
                self.extensions
                    .catalog_projection(playing && !self.player.status.ended)
            });
            let extension_detail_json =
                if section == "extension" && !selected_ext_id.is_empty() {
                    let mut panel_host = self.scene.script.extension_panel_host().borrow_mut();
                    let panel_w = (w - 32.).clamp(280., 360.);
                    Some(self.extensions.detail_projection(
                        &selected_ext_id,
                        panel_w,
                        self.dpr,
                        dark_resolved,
                        playing && !self.player.status.paused && !self.player.status.ended,
                        &mut panel_host,
                    ))
                } else {
                    None
                };
            let sleep_remaining_minutes = self.sleep_remaining_minutes();
            let sleep_mode = self
                .media
                .stop_at
                .as_deref()
                .unwrap_or(if self.media.timer.is_some() {
                    "timer"
                } else {
                    "off"
                });
            let mut store = self.scene.script.media_images().borrow_mut();
            store.begin_lease_scope("drawer");
            let proj = crate::projections::drawer::drawer_projection(
                &crate::projections::drawer::DrawerProjectionInput {
                    open: true,
                    section,
                    from_hub: self.drawer_from_hub,
                    route: &route,
                    page: current.page.as_ref(),
                    auth: &self.auth,
                    settings: &settings,
                    status: &self.player.status,
                    tracks: &self.tracks,
                    queue: &self.queue,
                    fullscreen: full,
                    viewport_w: w,
                    viewport_h: h,
                    stage_rect: self.media.rect.unwrap_or([0., 0., w, h]),
                    anchor_rect: self.drawer_anchor,
                    pending: self.mutation.is_some() && self.optimistic.is_none(),
                    coarse: self.coarse,
                    aspect_ratio: s(&self.tray_view["aspectRatio"]),
                    mirror_horizontal: self.tray_view["mirrorHorizontal"] == true,
                    sleep_remaining_minutes,
                    sleep_mode,
                    sleep_fading: route.params["playerUi"]["sleepFading"] == true,
                    downloads_state: &self.media.downloads,
                    download_pending: matches!(
                        self.mutation,
                        Some(("player.downloadBatch" | "downloads.start", _))
                    ),
                    scenes_state: &self.media.scenes,
                    active_nodes: &active_nodes,
                    active_plugin_names: &active_plugin_names,
                    plugins_bypassed: !self.media.bypassed.is_empty(),
                    external_effect: self.extensions.connected(),
                    active_plugin_count,
                    catalog_json,
                    selected_extension_id: &selected_ext_id,
                    extension_detail_json,
                },
                &mut store,
            );
            store.end_lease_scope();
            proj
        } else {
            self.scene
                .script
                .media_images()
                .borrow_mut()
                .clear_lease_scope("drawer");
            Value::Null
        };

        let primary_scroll_id = self.primary_ts_scroll_id(engine);
        let page_scrollable = primary_scroll_id.is_some_and(|id| {
            self.scene
                .script
                .scroll_store()
                .borrow()
                .get(id)
                .is_some_and(|c| c.state.max_offset()[1] > 0.5)
        });
        let mini_payload = if mini {
            let player_ui = &route.params["playerUi"];
            let (title, cover_raw, paused, ended, loading_m, error_m, pos_ms, dur_ms) =
                if let Some(item) = &dormant {
                    (
                        s(&item["title"]).to_owned(),
                        s(&item["coverId"]).to_owned(),
                        true,
                        false,
                        false,
                        false,
                        0u64,
                        item["durationMs"].as_u64().unwrap_or_default(),
                    )
                } else {
                    (
                        self.media.title.clone(),
                        self.media.cover.clone(),
                        self.player.status.paused,
                        self.player.status.ended,
                        self.player.status.loading,
                        self.player
                            .status
                            .error
                            .as_ref()
                            .is_some_and(|e| !e.is_empty()),
                        self.player.status.position_ms,
                        self.player.status.duration_ms,
                    )
                };
            let cover_asset = if cover_raw.is_empty() {
                self.scene
                    .script
                    .media_images()
                    .borrow_mut()
                    .clear_lease_scope("chrome");
                String::new()
            } else {
                let mut store = self.scene.script.media_images().borrow_mut();
                store.begin_lease_scope("chrome");
                let key = store.register_asset(&cover_raw);
                store.end_lease_scope();
                key
            };
            Some(json!({
                "visible": true,
                "dormant": dormant.is_some() || player_ui["dormant"] == true,
                "title": title,
                "author": s(&player_ui["authorName"]),
                "coverAsset": cover_asset,
                "paused": paused,
                "ended": ended,
                "loading": loading_m,
                "error": error_m,
                "canNext": player_ui["canNext"] == true,
                "canPrev": self.queue.can_prev(),
                "queue": self.scene.preferences.queue,
                "sleepMode": player_ui["sleepMode"].as_str().is_some_and(|m| m != "off"),
                "sleepRemainingMinutes": player_ui["sleepRemainingMinutes"],
                "sleepFading": player_ui["sleepFading"] == true,
                "positionMs": pos_ms,
                "durationMs": dur_ms,
                "coarse": self.coarse,
            }))
        } else {
            self.scene
                .script
                .media_images()
                .borrow_mut()
                .clear_lease_scope("chrome");
            None
        };
        let chrome_payload = json!({
            "gpu": self.renderer_is_gpu,
            "glassMode": settings["glassMode"],
            "fromRoute": self.previous.as_ref().map(|(from, _)| from.name),
            "unread": self.inbox.counts["total"].as_u64().unwrap_or(0),
            "pageScrollable": page_scrollable,
            "safeTop": st,
            "safeBottom": sb,
            "mini": mini_payload,
        });
        let sheet_elapsed_ms = self
            .previous
            .as_ref()
            .map(|(_, at)| crate::motion::elapsed(at).as_secs_f64() * 1000.);
        let viewer_anchored = self.scene.viewer.anchored();
        let mut sheets = Vec::new();
        let gallery_stage = {
            let top_in = st.max(14.0);
            let bottom_in = sb.max(16.0);
            let toolbar = top_in + 44.0 + 8.0;
            Rect::from_xywh(0.0, toolbar, w.max(1.0), (h - toolbar - bottom_in).max(1.0))
        };
        let mut active_gallery_mount: Option<(usize, usize)> = None;
        self.scene
            .script
            .media_images()
            .borrow_mut()
            .begin_lease_scope("sheets");
        let mut retain = |screen: &Screen, phase: &str, sheet_loading: bool| {
            let projected_route = screen.projection();
            let widget = router::sheet_widget(&projected_route);
            let mid = projected_route.params["mid"]
                .as_u64()
                .or_else(|| s(&projected_route.params["mid"]).parse().ok())
                .unwrap_or_default();
            let user = &self.auth["user"]["id"];
            let own = mid != 0 && Some(mid) == user.as_u64().or_else(|| s(user).parse().ok());
            let mut entry = json!({
                "id": screen.page.projection.0.to_string(),
                "widget": widget,
                "own": own,
                "phase": phase,
            });
            if widget == Some("relations") {
                let mut store = self.scene.script.media_images().borrow_mut();
                entry["spaceData"] = crate::projections::space::space_projection(
                    &projected_route,
                    &screen.page,
                    &self.auth,
                    sheet_loading,
                    self.mutation.is_some() || self.operation.is_some(),
                    self.appending && phase != "parent" && phase != "leave",
                    self.coarse,
                    screen.offsets.get("space.relations").map_or(0.0, |o| o[1]),
                    self.scroll_reset_token,
                    &mut store,
                );
            } else if widget == Some("lightbox") {
                let mount_info =
                    crate::projections::image_viewer::viewer_mount_info(&projected_route);
                let orig_failed = mount_info
                    .as_ref()
                    .is_some_and(|(_, _, url)| self.images.original_failed(url));
                if let Some((idx, cnt, _)) = &mount_info
                    && matches!(phase, "current" | "enter")
                {
                    active_gallery_mount = Some((*idx, *cnt));
                }
                let mut store = self.scene.script.media_images().borrow_mut();
                entry["imageViewerData"] =
                    crate::projections::image_viewer::image_viewer_projection(
                        &projected_route,
                        viewer_anchored,
                        orig_failed,
                        self.coarse,
                        &mut store,
                    );
            }
            sheets.push(entry);
        };
        let relations_sheet_only =
            drawer_route && backing.is_none() && router::sheet_widget(&self.screen.route) == Some("relations");
        if drawer_route && (backing.is_some() || relations_sheet_only) {
            if let Some(backing_idx) = backing_index {
                for parent in self.retained_pages.values().skip(backing_idx + 1) {
                    retain(parent, "parent", false);
                }
            }
            retain(
                &self.screen,
                if self.previous.is_some() && self.leaving_dialog.is_none() {
                    "enter"
                } else {
                    "current"
                },
                self.loading,
            );
        }
        if let Some(screen) = &self.leaving_dialog {
            retain(screen, "leave", false);
        }
        self.scene
            .script
            .media_images()
            .borrow_mut()
            .end_lease_scope();
        if let Some((idx, cnt)) = active_gallery_mount {
            self.scene
                .viewer
                .mount(gallery_stage, idx, cnt, self.reduced);
        }
        let returning_search = primary
            && !full
            && self
                .previous
                .as_ref()
                .is_some_and(|(from, _)| from.name == "search");
        let returning_search_payload = {
            let button = dock.search;
            let light = !dark_resolved && (!dock.phone || !page_scrollable);
            let query = if returning_search {
                self.previous
                    .as_ref()
                    .map(|(from, _)| s(&from.params["query"]))
                    .unwrap_or_default()
            } else {
                ""
            };
            let leaving = returning_search
                .then_some(self.leaving_search_overlay.as_ref())
                .flatten();
            let leaving_rect =
                leaving.map(|l| [l.rect.left, l.rect.top, l.rect.width(), l.rect.height()]);
            json!({
                "active": returning_search,
                "rect": [button.left, button.top, button.width(), button.height()],
                "leavingRect": leaving_rect,
                "light": light,
                "query": query,
                "mode": leaving.map(|l| l.mode),
                "draft": leaving.map(|l| l.draft.as_str()),
            })
        };
        let mut state = json!({
            "sheets": sheets,
            "sheetElapsedMs": sheet_elapsed_ms,
            "viewerAnchored": viewer_anchored,
            "chrome": chrome_payload,
            "returningSearch": returning_search_payload,
            "updateModal": update_modal_payload,
            "actionBanner": action_banner_payload,
            "retryConfirm": retry_confirm_payload,
            "pendingInput": pending_input_payload,
            "drawerData": drawer_data,
            "drawerDownloadsData": if route.name != "downloads" && self.active_drawer.as_deref() == Some("download") {
                self.downloads_snapshot.as_ref().map(|snap| {
                    let mut synth = Page::default();
                    synth.extra = snap.clone();
                    let mut store = self.scene.script.media_images().borrow_mut();
                    store.begin_lease_scope("drawer");
                    let p = crate::projections::downloads::downloads_projection(
                        &Route::root("downloads"),
                        &synth,
                        false,
                        self.coarse,
                        &mut store,
                    );
                    store.end_lease_scope();
                    p
                })
            } else {
                None
            },
            "w": w, "h": h, "dpr": self.dpr, "top": top, "bottom": bottom,
            "mini": mini_h + reserve + sb, "safeLeft": sl, "safeRight": sr, "route": route.name,
            "params": {
                "folder": !route.params["folderId"].is_null(),
                "section": route.params["section"],
                "searchResults": !s(&route.params["query"]).is_empty(),
                "tab": route.params["tab"],
                "roomId": route.params["roomId"],
                "videoId": route.params["videoId"],
                "dynamicId": route.params["dynamicId"],
                "mid": route.params["mid"],
                "pluginId": route.params["pluginId"],
                "id": route.params["id"]
            },
            "settings": {"themeMode": settings["themeMode"], "followSystem": settings["followSystem"]},
            "systemDark": self.system_dark, "fullscreen": full, "reduced": self.reduced,
            "loading": self.loading || self.appending || (self.mutation.is_some() && self.optimistic.is_none()),
            "coarse": self.coarse, "toast": self.toast.as_ref().map(|t| &t.0)
        });
        let mut clock = self.previous.as_ref().map(|(_, at)| *at);
        let mut transition = self.media.transition.as_ref();
        if full && let Some(Transition::Full { from, start }) = transition {
            state["transition"] = json!({
                "kind": "fullscreen-in", "from": from, "to": [0., 0., w, h],
                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
            });
            clock = Some(*start);
            transition = None;
        } else if let Some((_, start)) = &self.previous {
            let crossfade = self.media.transition.is_none()
                && self.outgoing.is_some()
                && !drawer_route
                && self.search_flight.is_none();
            state["transition"] = json!({
                "kind": if crossfade { "page" } else { "none" },
                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
            })
        } else {
            state["transition"] = json!({"kind": "none", "elapsedMs": 0})
        }
        let pre_rebuild_offsets = if self.rebuild {
            Some(
                self.offsets
                    .take()
                    .unwrap_or_else(|| self.collect_page_offsets(engine)),
            )
        } else {
            None
        };
        let load_failure = self.current_load_failure(backing.unwrap_or(&self.screen).page.as_ref());
        let active_ts_input_text = self.active_input_text();
        let active_wants_text = self.wants_text();
        let active_composing = self.is_composing();

        let offsets = if let Some(mut offsets) = pre_rebuild_offsets {
            if let Some(base) = backing {
                for (&key, &value) in &base.offsets {
                    offsets.entry(key).or_insert(value);
                }
            }
            self.images.retain_for_remount(engine, &self.scene);
            self.scene.begin_update(engine, self.generation)?;
            self.search_bg_node = None;
            self.outgoing_node = None;
            self.pending_search_soften = None;
            self.pending_freeze_outgoing = None;
            self.pending_composite = None;
            self.search_bg_draw.set(None);
            self.outgoing_draw.set(None);
            self.scene.reduced = self.reduced;
            Some(offsets)
        } else {
            None
        };

        let layout = self
            .scene
            .script
            .update(engine, self.scene.viewport, self.scene.root, &state)?;
        let has_active_modal = self.has_active_modal();
        let bg = canvas_bg(layout.dark);
        let dark = layout.dark;

        if let Some(offsets) = offsets {
            let ui_loading = self.loading && backing.is_none();
            let ui_pending = self.mutation.is_some() && self.optimistic.is_none();
            let ui_appending = self.appending;
            let mut page = std::borrow::Cow::Borrowed(current.page.as_ref());
            let ime = settings["searchImeHeight"].as_f64().unwrap_or_default() as f32;
            let initial_scroll_y = offsets.get("page").map_or(0.0, |o| o[1]);
            let tile_menu_facts = self
                .tile_menu_facts
                .as_ref()
                .filter(|(page_gen, _)| *page_gen == self.generation)
                .map(|(_, state)| state);
            let frame_json = json!({
                "x": layout.x,
                "y": layout.y,
                "width": layout.w,
                "height": layout.h,
                "top": st,
                "bottom": bottom + mini_h + reserve + sb
            });

            self.scene
                .script
                .media_images()
                .borrow_mut()
                .begin_lease_scope("page");

            let me = (route.name == "me").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::me::me_projection(&self.auth, &page, &mut store)
            });
            if route.name == "settings" && page.extra["diagnostics"].is_object() {
                page.to_mut().extra["diagnostics"]["plugins"] = Value::Array(
                    self.extensions
                        .items()
                        .iter()
                        .map(|item| {
                            json!({"name":item["name"],"version":item["version"],"enabled":item["enabled"]})
                        })
                        .collect(),
                );
            }
            let settings_data = (route.name == "settings").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                let installed = if settings["installedMbx"].is_array() {
                    settings["installedMbx"]
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                } else {
                    self.extensions.items()
                };
                crate::projections::settings::settings_projection(
                    &route,
                    &self.auth,
                    &settings,
                    &page,
                    ui_pending,
                    self.coarse,
                    self.override_dark,
                    installed,
                    &mut store,
                )
            });
            let login_data = (route.name == "login").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::account::login_projection(
                    &self.auth,
                    &settings,
                    &page,
                    ui_loading,
                    ui_pending,
                    &mut store,
                )
            });
            let messages_data = (route.name == "messages").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::messages::messages_projection(
                    &route,
                    &self.auth,
                    &page,
                    &self.inbox.counts,
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    &mut store,
                )
            });
            let downloads_data = (route.name == "downloads").then(|| {
                if page.extra["items"].is_array() || page.extra["quotaBytes"].is_u64() {
                    self.downloads_snapshot = Some(page.extra.clone());
                }
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::downloads::downloads_projection(
                    &route,
                    &page,
                    ui_loading,
                    self.coarse,
                    &mut store,
                )
            });
            let has_plugin_id = !s(&route.params["id"]).is_empty();
            let plugins_data = (route.name == "plugins"
                || (route.name == "plugin" && !has_plugin_id))
                .then(|| {
                    self.extensions
                        .catalog_projection(playing && !self.player.status.ended)
                });
            let plugin_detail_data = if route.name == "plugin" && has_plugin_id {
                let mut panel_host = self.scene.script.extension_panel_host().borrow_mut();
                let panel_width = layout.w.min(640.0);
                Some(self.extensions.detail_projection(
                    s(&route.params["id"]),
                    panel_width,
                    self.dpr,
                    dark,
                    playing && !self.player.status.paused && !self.player.status.ended,
                    &mut panel_host,
                ))
            } else {
                if self.active_drawer.as_deref() != Some("extension") {
                    self.scene
                        .script
                        .extension_panel_host()
                        .borrow_mut()
                        .clear_pictures();
                }
                None
            };
            let home_data = (route.name == "home").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::feed::home_projection(
                    &self.scene.script.program(),
                    &route,
                    &page,
                    &settings,
                    ui_loading,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let ranking_data = (route.name == "ranking").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::feed::ranking_projection(
                    &self.scene.script.program(),
                    &route,
                    &page,
                    &settings,
                    ui_loading,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let search_data = if route.name == "search" {
                let mut store = self.scene.script.media_images().borrow_mut();
                let search_draft = active_ts_input_text.as_deref().unwrap_or("");
                let search_editing =
                    (active_wants_text || self.search_focus_pending) && !has_active_modal;
                self.search_focus_pending = false;
                Some(crate::projections::search::search_page_projection(
                    &self.scene.script.program(),
                    &route,
                    &page,
                    search_draft,
                    search_editing,
                    active_composing,
                    ui_loading,
                    ui_pending,
                    self.scene.preferences.history,
                    settings["showSearchDiscovery"] == true,
                    ime,
                    self.coarse,
                    initial_scroll_y,
                    &mut store,
                ))
            } else {
                self.search_focus_pending = false;
                None
            };
            let favorites_data = (route.name == "favorites").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::favorites::favorites_projection(
                    &self.scene.script.program(),
                    &route,
                    &page,
                    ui_loading,
                    ui_pending,
                    self.coarse,
                    initial_scroll_y,
                    &mut store,
                )
            });
            let history_data = (route.name == "history").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::history::history_projection(
                    &self.scene.script.program(),
                    &route,
                    &page,
                    ui_loading,
                    ui_pending,
                    self.coarse,
                    initial_scroll_y,
                    &mut store,
                )
            });
            let watch_later_data = (route.name == "later").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::watch_later::watch_later_projection(
                    &self.scene.script.program(),
                    &route,
                    &page,
                    ui_loading,
                    ui_pending,
                    self.coarse,
                    initial_scroll_y,
                    &mut store,
                )
            });
            let following_data = (route.name == "following").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::following::following_projection(
                    &route,
                    &page,
                    &self.auth,
                    Some(&self.following),
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let space_data = (route.name == "space").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                let mut proj = crate::projections::space::space_projection(
                    &route,
                    &page,
                    &self.auth,
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                );
                if matches!(proj["tab"].as_str(), Some("followings" | "followers")) {
                    proj["standalone"] = json!(true);
                }
                proj
            });
            let collection_data = (route.name == "collection").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::collection::collection_projection(
                    &route,
                    &page,
                    &self.auth,
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let groups_data = (route.name == "groups").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::groups::groups_projection(
                    &route,
                    &page,
                    &self.auth,
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let dynamic_data = matches!(route.name, "dynamic" | "article").then(|| {
                let disc_input = self.discussion.ts_snapshot_input();
                let mut store = self.scene.script.media_images().borrow_mut();
                let disc_json = crate::projections::discussion::discussion_projection(
                    &route,
                    &page,
                    &self.auth,
                    &settings,
                    &disc_input,
                    ui_loading,
                    ui_pending,
                    self.extras.is_some(),
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                );
                crate::projections::dynamic::dynamic_detail_projection(
                    &route,
                    &page,
                    &self.auth,
                    disc_json,
                    ui_loading,
                    ui_pending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let comments_data = (route.name == "comments").then(|| {
                let disc_input = self.discussion.ts_snapshot_input();
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::discussion::discussion_projection(
                    &route,
                    &page,
                    &self.auth,
                    &settings,
                    &disc_input,
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let image_viewer_data = (route.name == "image").then(|| {
                let mount_info = crate::projections::image_viewer::viewer_mount_info(&route);
                let orig_failed = mount_info
                    .as_ref()
                    .is_some_and(|(_, _, url)| self.images.original_failed(url));
                if let Some((idx, cnt, _)) = &mount_info {
                    self.scene
                        .viewer
                        .mount(gallery_stage, *idx, *cnt, self.reduced);
                }
                let mut store = self.scene.script.media_images().borrow_mut();
                crate::projections::image_viewer::image_viewer_projection(
                    &route,
                    viewer_anchored,
                    orig_failed,
                    self.coarse,
                    &mut store,
                )
            });
            let fullscreen_transitioning =
                matches!(self.media.transition, Some(Transition::Full { .. }));
            let watch_data = matches!(route.name, "detail" | "player").then(|| {
                let mut store = self.scene.script.media_images().borrow_mut();
                let stage_json =
                    self.build_stage_projection(&route, &page, in_stage, full, w, &mut store);
                let keep_reading = !full || fullscreen_transitioning;
                let disc_json = keep_reading.then(|| {
                    let disc_input = self.discussion.ts_snapshot_input();
                    crate::projections::discussion::discussion_projection(
                        &route,
                        &page,
                        &self.auth,
                        &settings,
                        &disc_input,
                        ui_loading,
                        ui_pending,
                        self.extras.is_some(),
                        self.coarse,
                        initial_scroll_y,
                        self.scroll_reset_token,
                        &mut store,
                    )
                });
                let tracks_json = keep_reading
                    .then(|| crate::projections::drawer::tracks_panel_projection(&self.tracks));
                crate::projections::watch::watch_projection(
                    &route,
                    &page,
                    &self.auth,
                    &settings,
                    stage_json,
                    disc_json,
                    tracks_json,
                    &self.queue,
                    tile_menu_facts,
                    in_stage,
                    self.fullscreen(),
                    self.pip,
                    ui_loading,
                    ui_pending,
                    self.coarse,
                    self.player.status.position_ms,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                )
            });
            let live_data = (route.name == "live").then(|| {
                let room_mode = route.params["roomId"].as_u64().unwrap_or(0) > 0
                    || page.extra["room"].is_object();
                let mut store = self.scene.script.media_images().borrow_mut();
                let stage_json = room_mode
                    .then(|| self.build_stage_projection(&route, &page, in_stage, full, w, &mut store));
                let mut proj = crate::projections::live::live_projection(
                    &route,
                    &page,
                    &self.auth,
                    stage_json,
                    self.fullscreen(),
                    ui_loading,
                    ui_pending,
                    ui_appending,
                    self.coarse,
                    initial_scroll_y,
                    self.scroll_reset_token,
                    &mut store,
                );
                proj["frame"] = frame_json.clone();
                proj
            });
            self.scene
                .script
                .media_images()
                .borrow_mut()
                .end_lease_scope();

            let mut snapshot = json!({
                "bar": chrome::metrics(w, h, &route, &settings).0 > 0.,
                "frame": frame_json,
                "authenticated": self.auth["status"] == "authenticated",
                "tileMenuFacts": tile_menu_facts,
                "attached": in_stage,
                "pluginId": has_plugin_id,
                "empty": !page.has_projection() && page.failure.is_none() && !page.extra["recent"].as_array().is_some_and(|a| !a.is_empty()),
                "hasGrid": !page.cards().is_empty(),
                "next": page.next.is_some(),
                "pending": ui_loading,
                "userId": writes::decimal(&self.auth["user"]["id"]),
            });
            if let Some(obj) = snapshot.as_object_mut() {
                for (key, val) in [
                    ("me", me),
                    ("homeData", home_data),
                    ("rankingData", ranking_data),
                    ("searchData", search_data),
                    ("favoritesData", favorites_data),
                    ("historyData", history_data),
                    ("watchLaterData", watch_later_data),
                    ("followingData", following_data),
                    ("spaceData", space_data),
                    ("collectionData", collection_data),
                    ("groupsData", groups_data),
                    ("dynamicData", dynamic_data),
                    ("commentsData", comments_data),
                    ("imageViewerData", image_viewer_data),
                    ("settingsData", settings_data),
                    ("loginData", login_data),
                    ("messagesData", messages_data),
                    ("downloadsData", downloads_data),
                    ("pluginsData", plugins_data),
                    ("pluginDetailData", plugin_detail_data),
                    ("watchData", watch_data),
                    ("liveData", live_data),
                ] {
                    obj.insert(key.to_owned(), val.unwrap_or(Value::Null));
                }
            }
            let view = json!({
                "loading": ui_loading,
                "forceDark": self.override_dark,
                "dpr": self.dpr,
                "coarse": self.coarse,
                "fullscreen": full,
                "fullscreenTransitioning": fullscreen_transitioning,
                "pip": self.pip,
                "reduced": self.reduced,
                "top": top,
                "bottom": bottom,
                "safeLeft": sl,
                "safeRight": sr,
                "safeInsets": {
                    "top": st,
                    "right": sr,
                    "bottom": sb,
                    "left": sl,
                },
                "chrome": {
                    "glassMode": settings["glassMode"],
                    "gpu": self.renderer_is_gpu,
                },
                "generation": self.generation.to_string(),
                "failed": self.error.is_some() && self.retry.is_some(),
                "loadFailure": &load_failure,
                "viewportHeight": if route.name == "search" && ime > 0. { (h - ime.max(sb)).max(1.) } else { h },
                "h": h,
                "route": route.name,
                "params": {
                    "roomId": route.params["roomId"],
                    "extension": route.params["extension"],
                    "section": route.params["section"],
                    "tab": route.params["tab"],
                    "pick": !s(&route.params["pick"]).is_empty(),
                    "readOnly": route.params["readOnly"] == true,
                    "subscribed": route.params["subscribed"] == true,
                    "standalone": route.params["standalone"],
                    "searchResults": !s(&route.params["query"]).trim().is_empty()
                },
                "w": w,
                "snapshot": snapshot,
            });
            let plan = {
                let script = &self.scene.script;
                self.scene
                    .composition
                    .read(view, |input| script.present(engine, input))?
            };

            let backdrop_layer = self.scene.layer(engine, plan.backdrop, w, h);
            let search_backdrop_parent = if route.name == "search" {
                self.scene.add(
                    engine,
                    backdrop_layer,
                    Rect::from_wh(w, h),
                    VisualSpec {
                        hit: HitMode::PassThroughSelf,
                        transform: Prop::Slot(self.scene.backdrop_capture_hide),
                        ..Default::default()
                    },
                )
            } else {
                backdrop_layer
            };
            let active_search_bg = if route.name == "search" {
                self.search_background.as_ref().or_else(|| {
                    self.previous
                        .is_some()
                        .then_some(self.leaving_search_bg.as_ref())
                        .flatten()
                })
            } else {
                None
            };
            let mount_search_bg =
                |scene: &mut Scene,
                 engine: &mut UiEngine,
                 parent: NodeId,
                 background: &sk::Picture,
                 ready: bool,
                 search_bg_draw: &PictureHandle,
                 search_bg_node: &mut Option<NodeId>,
                 pending_search_soften: &mut Option<PendingSearchSoften>| {
                    let bg_node = scene.add(
                        engine,
                        parent,
                        Rect::from_wh(w, h),
                        VisualSpec {
                            hit: HitMode::IgnoreSubtree,
                            layer: Some(SaveLayerSpec {
                                opacity: Prop::Slot(scene.search_bg_alpha),
                                ..Default::default()
                            }),
                            content: vec![DrawOp::Custom {
                                draw: Box::new(search_bg_draw.clone()),
                                bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
                            }],
                            ..Default::default()
                        },
                    );
                    *search_bg_node = Some(bg_node);
                    if ready {
                        search_bg_draw.set(Some(background.clone()));
                    } else {
                        let scale = if matches!(
                            crate::glass::mode(
                                settings["glassMode"].as_str(),
                                self.renderer_is_gpu,
                                w * h * self.dpr * self.dpr,
                            ),
                            crate::glass::Mode::Liquid
                        ) {
                            self.dpr
                        } else {
                            0.2
                        };
                        *pending_search_soften = Some(PendingSearchSoften {
                            source: background.clone(),
                            w,
                            h,
                            bg,
                            flat: settings["glassMode"] == "tint",
                            scale,
                        });
                    }
                };
            let opening_idle_search = route.name == "search"
                && s(&route.params["query"]).is_empty()
                && self.previous.is_some()
                && self.search_flight.is_some();
            if opening_idle_search && let Some(sharp) = &self.outgoing {
                self.scene.add(
                    engine,
                    search_backdrop_parent,
                    Rect::from_wh(w, h),
                    VisualSpec {
                        hit: HitMode::IgnoreSubtree,
                        content: vec![DrawOp::Picture {
                            picture: Reactive::Static(sharp.clone()),
                            matrix: None,
                            paint: None,
                            bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
                        }],
                        ..Default::default()
                    },
                );
            }
            if let Some((background, ready)) = active_search_bg {
                mount_search_bg(
                    &mut self.scene,
                    engine,
                    search_backdrop_parent,
                    background,
                    *ready,
                    &self.search_bg_draw,
                    &mut self.search_bg_node,
                    &mut self.pending_search_soften,
                );
            }

            let fg_layer = self.scene.layer(engine, plan.foreground, w, h);
            if route.name != "search"
                && self.previous.is_some()
                && let Some((background, ready)) = &self.leaving_search_bg
            {
                mount_search_bg(
                    &mut self.scene,
                    engine,
                    fg_layer,
                    background,
                    *ready,
                    &self.search_bg_draw,
                    &mut self.search_bg_node,
                    &mut self.pending_search_soften,
                );
            }
            if route.name == "search" {
                let idle = s(&route.params["query"]).is_empty()
                    || (route.params["literal"] != true && page.extra["link"] == true);
                let base = crate::projections::search::search_bar_rect(
                    layout.x, layout.y, layout.w, h, ime, sb, idle,
                );
                self.scene.search_rect = Some(base);
            }

            let stage = if full {
                Some([0., 0., w, h])
            } else {
                self.scene
                    .script
                    .stage_surface()
                    .borrow()
                    .active_stage_rect(engine, self.scene.viewport)
            };

            let mut motion = layout.motion.clone();
            let mut composite_handle: Option<super::cover::CompositeDraw> = None;
            let mut cover_start_image: Option<sk::Image> = None;
            let mut cover_target_image: Option<sk::Image> = None;
            let mut cover_image_is_fallback = false;
            let mut cover_target_url: Option<String> = None;
            let mut cover_card_size: Option<[f32; 2]> = None;
            let mut cover_overlay_keys: Option<Vec<String>> = None;
            let mut cover_overlay_fallback: Option<[f32; 3]> = None;
            let mut pending_composite: Option<(sk::Picture, CoverAnchor, Option<sk::Image>)> = None;
            let mut fallback = false;
            let mut live_source = None;
            let mut cover_params: Option<(
                bool,
                [f32; 4],
                [f32; 4],
                [f32; 2],
                f32,
                f32,
                f32,
                bool,
                bool,
                Option<super::transition_motion::CoverResume>,
            )> = None;
            if let Some(transition) = transition {
                clock = Some(match transition {
                    Transition::Full { start, .. } | Transition::Cover { start, .. } => *start,
                });
                let xywh = |v: Rect| [v.left, v.top, v.width(), v.height()];
                let event = match transition {
                    Transition::Full { from, start } => {
                        json!({
                            "kind": "fullscreen-out",
                            "from": from,
                            "to": stage,
                            "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
                        })
                    }
                    Transition::Cover {
                        key,
                        from,
                        img,
                        source,
                        start,
                    } => {
                        let reverse = matches!(source, CoverSource::Stage { .. });
                        let (scale, snapshot, from_live, resume) = match source {
                            CoverSource::Card {
                                scale,
                                snapshot,
                                instance_key,
                                asset_key,
                                card_size,
                                card_radius,
                            } => {
                                cover_target_image = Some(img.clone());
                                cover_card_size = Some(*card_size);
                                let mut keys = Vec::with_capacity(3);
                                if let Some(inst) = instance_key
                                    && !inst.is_empty()
                                {
                                    keys.push(inst.clone());
                                }
                                if !key.is_empty() {
                                    keys.push(key.clone());
                                }
                                if !asset_key.is_empty() {
                                    keys.push(asset_key.clone());
                                }
                                cover_overlay_keys = Some(keys);
                                cover_overlay_fallback =
                                    Some([card_size[0], card_size[1], *card_radius]);
                                (*scale, snapshot.clone(), false, None)
                            }
                            CoverSource::Stage {
                                live,
                                resume,
                                stage_snapshot,
                            } => {
                                cover_start_image = stage_snapshot.clone().or_else(|| {
                                    resume.as_ref().and_then(|r| r.start_image.clone())
                                });
                                (1., None, *live, resume.clone())
                            }
                        };
                        let bar_h = chrome::metrics(w, h, &route, &settings).0;
                        let to = if reverse {
                            if !self.scene.script.scroll_store().borrow().is_empty() {
                                let _ = engine.spatial_snapshot(self.scene.viewport)?;
                                let _ = self
                                    .scene
                                    .script
                                    .scroll_store()
                                    .borrow_mut()
                                    .sync_all_bounds(engine);
                                let scroll_events = self
                                    .scene
                                    .script
                                    .scroll_store()
                                    .borrow_mut()
                                    .drain_events();
                                if !scroll_events.is_empty() {
                                    let _ = self
                                        .scene
                                        .script
                                        .dispatch_scroll_events(engine, &scroll_events);
                                }
                            }
                            engine.spatial_snapshot(self.scene.viewport)?;
                            self.scene
                                .visible_media_with_instance(
                                    engine,
                                    key,
                                    Rect::new(0., if bar_h > 0. { top } else { 0. }, w, h - bottom),
                                    None,
                                    self.media.clicked_media_instance.as_deref(),
                                )
                                .map(|hit| {
                                    let real_target_cover = hit.image.clone().or_else(|| {
                                        (!hit.card.cover.is_empty())
                                            .then(|| self.images.request(&hit.card.cover, false))
                                            .flatten()
                                    });
                                    cover_image_is_fallback = real_target_cover.is_none();
                                    let target_cover = real_target_cover
                                        .or_else(|| self.media.poster.clone())
                                        .or_else(|| Some(img.clone()));
                                    cover_target_image = target_cover;
                                    if !hit.card.cover.is_empty() {
                                        cover_target_url = Some(hit.card.cover.clone());
                                    }
                                    cover_card_size =
                                        Some([hit.anchor.rect.width(), hit.anchor.rect.height()]);
                                    let mut keys = Vec::with_capacity(3);
                                    if let Some(inst) = &hit.instance_key
                                        && !inst.is_empty()
                                    {
                                        keys.push(inst.clone());
                                    }
                                    if !key.is_empty() {
                                        keys.push(key.clone());
                                    }
                                    if !hit.asset_key.is_empty() {
                                        keys.push(hit.asset_key.clone());
                                    }
                                    cover_overlay_keys = Some(keys);
                                    cover_overlay_fallback = Some([
                                        hit.anchor.rect.width(),
                                        hit.anchor.rect.height(),
                                        hit.anchor.radius,
                                    ]);
                                    hit.anchor
                                })
                        } else {
                            stage.map(CoverAnchor::stage)
                        };
                        fallback = to.is_none();
                        if reverse
                            && let Some(target) = to
                            && let Some(cache) = &self.return_page
                            && cache.background == bg
                            && cache.anchor == target
                            && cache.page.ptr_eq(&std::rc::Rc::downgrade(&current.page))
                            && self.pointer.is_none()
                            && !current.stale
                        {
                            let _scope = lim_ui_core::profile::scope("ReturnTexture");
                            engine.set_visual(
                                layout.body,
                                VisualSpec {
                                    hit: HitMode::PassThroughSelf,
                                    layer: Some(SaveLayerSpec {
                                        opacity: Prop::Slot(self.scene.occluded),
                                        ..Default::default()
                                    }),
                                    ..Default::default()
                                },
                            )?;
                            let ret_img = cache.image.clone();
                            let ret_dpr = self.dpr;
                            let clip_rect = Rect::new(
                                0.,
                                if bar_h > 0. { top } else { 0. },
                                w,
                                h - bottom,
                            );
                            let mut rec = sk::PictureRecorder::new();
                            let c = rec.begin_recording(Rect::from_wh(w, h), false);
                            c.clip_rect(clip_rect, sk::ClipOp::Intersect, false);
                            c.scale((1. / ret_dpr, 1. / ret_dpr));
                            c.draw_image(&ret_img, (0., 0.), None);
                            if let Some(pic) = rec.finish_recording_as_picture(None) {
                                self.scene.add(
                                    engine,
                                    fg_layer,
                                    Rect::from_wh(w, h),
                                    VisualSpec {
                                        hit: HitMode::IgnoreSubtree,
                                        content: vec![DrawOp::Picture {
                                            picture: Reactive::Static(pic),
                                            matrix: None,
                                            paint: None,
                                            bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
                                        }],
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                        let live_target = !reverse
                            && in_stage
                            && self.player.status.video_ready
                            && !self.player.status.paused;
                        if from_live && !fallback {
                            live_source = Some(xywh(from.rect));
                        }
                        let [pw, ph] = physical_size;
                        if !self.composite_failed
                            && !fallback
                            && !live_target
                            && !from_live
                            && !mini
                            && !self.scene.script.mini_visible()
                            && w > 750.
                            && !has_active_modal
                            && self.active_drawer.is_none()
                            && !drawer_route
                            && self.toast.is_none()
                            && i64::from(pw) * i64::from(ph) <= super::cover::MAX_PIXELS
                            && let Some(pic) = self.outgoing.as_ref()
                        {
                            composite_handle = Some(super::cover::CompositeDraw::default());
                            pending_composite = Some((pic.clone(), *from, snapshot));
                            state["compositeCover"] = true.into();
                        }
                        if fallback {
                            clock = self.previous.as_ref().map(|(_, at)| *at);
                            json!({
                                "kind": if self.outgoing.is_some() { "page" } else { "none" },
                                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
                            })
                        } else {
                            let to_anchor = to.expect("checked non-fallback");
                            let from_player = self
                                .previous
                                .as_ref()
                                .map_or(reverse && route.name == "player", |(prev, _)| {
                                    prev.name == "player"
                                });
                            let to_player = !reverse && route.name == "player";
                            let cover_dim_img = cover_target_image.as_ref().unwrap_or(img);
                            cover_params = Some((
                                reverse,
                                xywh(from.rect),
                                xywh(to_anchor.rect),
                                [cover_dim_img.width() as f32, cover_dim_img.height() as f32],
                                scale,
                                from.radius,
                                to_anchor.radius,
                                from_player || from_live,
                                to_player || live_target,
                                resume.clone(),
                            ));
                            json!({
                                "kind": if reverse { "cover-out" } else { "cover-in" },
                                "key": key,
                                "fromLive": from_live,
                                "toLive": live_target,
                                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.,
                                "from": xywh(from.rect),
                                "fromScale": scale,
                                "fromRadius": from.radius,
                                "to": xywh(to_anchor.rect),
                                "toRadius": to_anchor.radius,
                                "resume": resume.as_ref().map(super::transition_motion::CoverResume::to_json),
                                "image": [cover_dim_img.width(), cover_dim_img.height()]
                            })
                        }
                    }
                };
                state["transition"] = event;
                motion = self
                    .scene
                    .script
                    .update(engine, self.scene.viewport, self.scene.root, &state)?
                    .motion;
            }
            if fallback {
                self.media.transition = None;
                self.return_page = None;
            }
            if motion.image.is_none() {
                composite_handle = None;
                pending_composite = None;
            }
            let flat = composite_handle.is_some();
            if let (Some(handle), Some((pic, anchor, snapshot))) =
                (composite_handle.as_ref(), pending_composite)
            {
                self.pending_composite = Some(super::cover::PendingComposite {
                    pic,
                    anchor,
                    dpr: self.dpr,
                    bg,
                    snapshot,
                    physical_size,
                    motion: motion.clone(),
                    handle: handle.clone(),
                });
            }
            let transition_spec = match motion.kind.as_str() {
                "fullscreen-in" => match self.media.transition.as_ref() {
                    Some(Transition::Full { from, .. }) => {
                        super::transition_motion::TransitionKindSpec::fullscreen(
                            false,
                            *from,
                            [0., 0., w, h],
                            w,
                            h,
                        )
                    }
                    _ => super::transition_motion::TransitionKindSpec::None,
                },
                "fullscreen-out" => match (self.media.transition.as_ref(), stage) {
                    (Some(Transition::Full { from, .. }), Some(to)) => {
                        super::transition_motion::TransitionKindSpec::fullscreen(
                            true, *from, to, w, h,
                        )
                    }
                    _ => super::transition_motion::TransitionKindSpec::None,
                },
                "cover-in" | "cover-out" => match cover_params {
                    Some((
                        reverse,
                        from,
                        to,
                        image,
                        from_scale,
                        from_radius,
                        to_radius,
                        from_live,
                        to_live,
                        resume,
                    )) => super::transition_motion::TransitionKindSpec::Cover {
                        reverse,
                        back: motion.back,
                        from,
                        to,
                        image,
                        from_scale,
                        from_radius,
                        to_radius,
                        from_live,
                        to_live,
                        clip_top: self.scene.script.transition_clip_top(),
                        w,
                        h,
                        resume,
                    },
                    None => super::transition_motion::TransitionKindSpec::None,
                },
                "page" => super::transition_motion::TransitionKindSpec::Page {
                    back: motion.back,
                    direction: self.scene.script.transition_direction(),
                },
                _ => super::transition_motion::TransitionKindSpec::None,
            };
            let sheet_meta = self
                .scene
                .script
                .sheet_motion_meta()
                .filter(|s| s.has_enter || s.has_leave);
            let playback = super::transition_motion::TransitionPlayback {
                spec: transition_spec,
                composite_cover: flat,
                sheets: sheet_meta,
            };
            if motion.kind == "cover-out"
                && let Some(keys) = &cover_overlay_keys
            {
                let key_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
                let _ = self.scene.script.set_cover_overlay_payload(
                    engine,
                    Some(&key_refs),
                    cover_overlay_fallback,
                );
            } else if motion.kind != "cover-in" {
                let _ = self.scene.script.set_cover_overlay_payload(engine, None, None);
            }
            self.animation = clock.map(|start| Animation {
                playback,
                start_image: cover_start_image,
                cover_image: cover_target_image,
                cover_image_is_fallback,
                cover_url: cover_target_url,
                card_size: cover_card_size,
                last_cover_sample: None,
                start,
                motion: motion.clone(),
                composite: composite_handle.clone(),
            });
            if !flat
                && motion.outgoing_alpha > 0.
                && let Some(pic) = &self.outgoing
            {
                let out_layer = self.scene.layer(engine, layout.outgoing, w, h);
                self.outgoing_draw
                    .set(Some(OutgoingVisual::Picture(pic.clone())));
                let out_node = self.scene.add(
                    engine,
                    out_layer,
                    Rect::from_wh(w, h),
                    VisualSpec {
                        hit: HitMode::IgnoreSubtree,
                        content: vec![DrawOp::Custom {
                            draw: Box::new(self.outgoing_draw.clone()),
                            bounds: BoundsPolicy::Envelope(Rect::from_wh(w, h)),
                        }],
                        ..Default::default()
                    },
                );
                self.outgoing_node = Some(out_node);
                if motion.kind == "cover-out"
                    && live_source.is_none()
                    && mini
                    && self.renderer_is_gpu
                {
                    self.pending_freeze_outgoing = Some((pic.clone(), self.dpr));
                }
            }

            self.media.stage = stage;
            self.media.rect = live_source.or(stage);

            if returning_search {
                self.scene.search_rect = Some(dock.search);
            }

            self.scene.mount_overlays(
                engine,
                crate::scene::OverlayMount {
                    parent: layout.overlay,
                    composite_parent: layout.chrome,
                    w,
                    h,
                    composite: composite_handle.map(|c| Box::new(c) as Box<dyn NativeDraw>),
                },
            );
            self.rebuild = false;
            self.scan = true;
            self.last_mini_progress_ratio = -1.0;
            self.scene.script.refresh_shell_motion_state(engine);
        }
        self.retained = Some((bg, dark, top));
        self.sync_slots(engine, bg, dark, top)
    }

    fn sync_stage_surface(&mut self, engine: &mut UiEngine) -> Result<()> {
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
        if self.media.frame.is_none()
            && self.media.poster.is_none()
            && !self.media.cover.is_empty()
            && let Some(img) = self.images.request(&self.media.cover, false)
        {
            self.media.poster = Some(img);
        }
        let stage_store = self.scene.script.stage_surface().clone();
        if stage_store.borrow().is_empty() {
            return Ok(());
        }
        let resting = stage_store
            .borrow()
            .active_stage_rect(engine, self.scene.viewport);
        let flight = self
            .animation
            .as_ref()
            .and_then(|a| a.motion.fullscreen_frame());
        self.media.stage = resting;
        self.media.rect = flight.map(|f| f.rect).or(resting);

        let stage_active = self.in_stage();
        let status = &self.player.status;
        let pos = status.position_ms;
        let buffered_ms = status.stream_info["bufferedMs"]
            .as_u64()
            .or_else(|| status.stream_info["buffered_ms"].as_u64())
            .unwrap_or(0);
        let active_poster_asset = stage_store
            .borrow()
            .active_poster_asset()
            .map(str::to_owned);
        if let Some(asset_key) = active_poster_asset {
            let resolved_url = self
                .scene
                .script
                .media_images()
                .borrow()
                .resolve_asset(&asset_key)
                .map(str::to_owned);
            let resolved_img = resolved_url
                .as_deref()
                .and_then(|url| self.images.request(url, false));
            stage_store
                .borrow_mut()
                .set_resolved_poster(&asset_key, resolved_img);
        }
        let overlays = self.controllers.overlays(self.media.controller_epoch, pos);
        let mut store = stage_store.borrow_mut();
        store.sync_stage(
            engine,
            self.scene.viewport,
            StageSyncInput {
                fonts: &self.scene.fonts,
                settings: &self.settings,
                stage_active,
                video_ready: status.video_ready,
                live: status.live,
                paused: status.paused,
                audio_only: status.audio_only,
                position_ms: pos,
                reduced: self.reduced,
                frame: self.media.frame.as_ref(),
                poster: self.media.poster.as_ref(),
                aspect: s(&self.tray_view["aspectRatio"]),
                mirror: self.tray_view["mirrorHorizontal"] == true,
                brightness: self.media.brightness,
                color_matrix: self.media.color_matrix,
                flight_rect: flight.map(|f| f.rect),
                flight_radius: flight.map(|f| f.radius),
                flight_progress: flight.map(|f| f.progress),
                tracks: &self.tracks,
                live_chat: &self.live_chat,
                controller_overlays: overlays,
                show_live_danmaku: self.scene.preferences.comments,
            },
        )?;
        if stage_active {
            store.sync_timeline(engine, pos, status.duration_ms, buffered_ms)?;
        }
        Ok(())
    }

    fn sync_slots(
        &mut self,
        engine: &mut UiEngine,
        _bg: sk::Color,
        dark: bool,
        _top: f32,
    ) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("SyncSlots");
        let (w, h) = (self.w, self.h);
        self.scene.sample_ui_motions(engine, self.reduced)?;
        if !self.scene.script.gallery_surface().borrow().is_empty() {
            let _ = self
                .scene
                .script
                .gallery_surface()
                .borrow_mut()
                .sync_viewer(engine, &self.scene.viewer);
        }
        let mut icon_motion = sk::Matrix::new_identity();
        let mut body_motion = sk::Matrix::new_identity();
        let mut text_motion = sk::Matrix::new_identity();
        let mut search_chrome_alpha = 1.;
        let mut search_chrome_shift = sk::Matrix::new_identity();
        let mut search_body_alpha = 1.;
        let idle_search =
            self.screen.route.name == "search" && s(&self.screen.route.params["query"]).is_empty();
        let mut search_bg_alpha = if idle_search { 1. } else { 0. };
        let mut flight_field = self.scene.search_rect.unwrap_or_else(Rect::new_empty);
        let mut flight_dest = flight_field;
        let mut flight_active = false;
        let mut flight_finished = true;
        let field_motion = if let (Some((_, _start)), Some(flight), Some(dest)) = (
            &self.previous,
            &mut self.search_flight,
            self.scene.search_rect,
        ) {
            let (origin, t) = flight.sample(dest, crate::motion::now());
            flight_field = flight.current;
            flight_dest = dest;
            flight_active = true;
            flight_finished = flight.finished();
            let p = flight.progress();
            let tp = flight.time_progress();
            if chrome::primary(&self.screen.route) {
                icon_motion = sk::Matrix::translate((
                    flight.current.left - dest.left + (26. - dest.width() * 0.5) * (1. - p),
                    flight.current.center_y() - dest.center_y(),
                ));
                text_motion = sk::Matrix::translate((
                    flight.current.left - dest.left,
                    flight.current.center_y() - dest.center_y(),
                ));
                let has_leaving_results_bg = self
                    .leaving_search_overlay
                    .as_ref()
                    .is_some_and(|l| l.mode == "results" && l.snapshot.is_some());
                let (bg_start, body_start, chrome_start) = self
                    .leaving_search_overlay
                    .as_ref()
                    .map_or((1.0, 1.0, 1.0), |l| {
                        (l.bg_alpha_start, l.body_alpha_start, l.chrome_alpha_start)
                    });
                search_bg_alpha = if self.leaving_search_bg.is_some() || has_leaving_results_bg {
                    bg_start * crate::motion::smooth(1. - tp)
                } else {
                    0.
                };
                search_chrome_alpha =
                    chrome_start * crate::motion::smooth((1. - tp / 0.70).clamp(0., 1.));
                search_body_alpha =
                    body_start * crate::motion::smooth((1. - tp / 0.60).clamp(0., 1.));
                body_motion = sk::Matrix::translate((0., 16. * p));
                if let Some(leaving) = &self.leaving_search_overlay {
                    let lr = leaving.rect;
                    let (pivot_x, dx) = if leaving.mode == "results" {
                        (lr.left - 28., (flight.current.left - lr.left).clamp(-14., 14.))
                    } else {
                        (
                            lr.right + 12. + lr.height() * 0.5,
                            (flight.current.right - lr.right).clamp(-14., 14.),
                        )
                    };
                    let pivot_y = lr.center_y();
                    let dy = (flight.current.center_y() - lr.center_y()).clamp(-14., 14.);
                    let s = 0.82 + 0.18 * search_chrome_alpha;
                    search_chrome_shift.set_scale_translate(
                        (s, s),
                        (pivot_x * (1. - s) + dx, pivot_y * (1. - s) + dy),
                    );
                }
            }
            let (origin, dest) = if self.screen.route.name == "search" {
                let field = flight.current;
                let inset = if flight.initial.width() <= 60. {
                    flight.initial.width() * 0.5 - 26.
                } else {
                    0.
                };
                icon_motion = sk::Matrix::translate((
                    field.left - dest.left + inset * (1. - p),
                    field.center_y() - dest.center_y(),
                ));
                text_motion = sk::Matrix::translate((
                    field.left - dest.left,
                    field.center_y() - dest.center_y(),
                ));
                body_motion = crate::motion::body_transform(flight.initial, field, dest, p);
                search_bg_alpha = if self.leaving_search_bg.is_some() {
                    crate::motion::smooth(1. - tp)
                } else if idle_search {
                    crate::motion::smooth(tp)
                } else {
                    0.
                };
                search_chrome_alpha = crate::motion::smooth(((tp - 0.18) / 0.82).clamp(0., 1.));
                search_body_alpha = if flight.initial.width() <= 60. {
                    crate::motion::smooth(((tp - 0.12) / 0.88).clamp(0., 1.))
                } else {
                    crate::motion::smooth(tp)
                };
                let (pivot_x, dx) = if idle_search {
                    (
                        dest.right + 12. + dest.height() * 0.5,
                        (field.right - dest.right).clamp(-14., 14.),
                    )
                } else {
                    (dest.left - 28., (field.left - dest.left).clamp(-14., 14.))
                };
                let pivot_y = dest.center_y();
                let dy = (field.center_y() - dest.center_y()).clamp(-14., 14.);
                let s = 0.82 + 0.18 * search_chrome_alpha;
                search_chrome_shift.set_scale_translate(
                    (s, s),
                    (pivot_x * (1. - s) + dx, pivot_y * (1. - s) + dy),
                );
                (origin, dest)
            } else {
                (origin, dest)
            };
            crate::motion::transform(origin, dest, t)
        } else {
            if let Some((_, start)) = &self.previous
                && self.leaving_search_bg.is_some()
            {
                let t = (crate::motion::elapsed(start).as_secs_f32() / crate::motion::STANDARD)
                    .clamp(0., 1.);
                search_bg_alpha = crate::motion::smooth(1. - t);
            }
            sk::Matrix::new_identity()
        };
        engine.set_slot(self.scene.search_shift, field_motion)?;
        engine.set_slot(self.scene.search_icon_shift, icon_motion)?;
        engine.set_slot(self.scene.search_text_shift, text_motion)?;
        engine.set_slot(self.scene.search_body_shift, body_motion)?;
        engine.set_slot(self.scene.search_bg_alpha, search_bg_alpha)?;
        engine.set_slot(self.scene.search_chrome_alpha, search_chrome_alpha)?;
        engine.set_slot(self.scene.search_chrome_shift, search_chrome_shift)?;
        engine.set_slot(self.scene.search_body_alpha, search_body_alpha)?;
        self.last_search_alphas = [search_bg_alpha, search_body_alpha, search_chrome_alpha];
        {
            let returning = chrome::primary(&self.screen.route)
                && self
                    .previous
                    .as_ref()
                    .is_some_and(|(from, _)| from.name == "search")
                && flight_active;
            if let Some(slot) = self.scene.script.search_leaving_snapshot_slot() {
                let desired = if returning {
                    self.leaving_search_overlay
                        .as_ref()
                        .and_then(|l| l.snapshot.as_ref())
                } else {
                    None
                };
                let desired_id = desired.map(sk::Image::unique_id);
                if self.last_search_snapshot_id != desired_id {
                    engine.set_slot(slot, desired.cloned())?;
                    self.last_search_snapshot_id = desired_id;
                }
            }
            let active = self.screen.route.name == "search" && flight_active;
            let search_sample = SearchFlightSample {
                active,
                returning,
                finished: flight_finished,
                field: flight_field,
                dest: flight_dest,
                field_motion,
                icon_motion,
                text_motion,
                body_motion,
                search_body_alpha,
                search_bg_alpha,
                search_chrome_shift,
                search_chrome_alpha,
            };
            self.scene
                .script
                .glass_motion()
                .borrow_mut()
                .sync_search_flight(engine, &search_sample)?;
        }
        if !self.scene.script.scroll_store().borrow().is_empty() {
            let _ = engine.spatial_snapshot(self.scene.viewport)?;
            match self
                .scene
                .script
                .scroll_store()
                .borrow_mut()
                .sync_all_bounds(engine)
            {
                Ok(true) => self.dirty = true,
                Ok(false) => {}
                Err(e) => self.scene.error = Some(e.into()),
            }
            self.flush_ts_scroll_events(engine);
        }
        if chrome::primary(&self.screen.route) && !self.fullscreen() {
            let actual_scrollable = self.primary_ts_scroll_id(engine).is_some_and(|id| {
                self.scene
                    .script
                    .scroll_store()
                    .borrow()
                    .get(id)
                    .is_some_and(|c| c.state.max_offset()[1] > 0.5)
            });
            if self
                .scene
                .script
                .dispatch_page_scrollable(engine, actual_scrollable)?
            {
                self.dirty = true;
            }
        }
        if !self.scene.script.extension_panel_host().borrow().is_empty() {
            self.scene
                .script
                .extension_panel_host()
                .borrow_mut()
                .sync_bindings(engine)?;
        }
        if self.scan {
            let ts_scan = self.scene.script.media_images().borrow_mut().scan_visible(
                engine,
                self.scene.viewport,
                &mut self.images,
                w,
                h,
                self.dpr,
                self.reduced,
            );
            let gallery_scan = {
                let media_images = self.scene.script.media_images().borrow();
                self.scene
                    .script
                    .gallery_surface()
                    .borrow_mut()
                    .scan_slides(
                        engine,
                        &media_images,
                        &mut self.images,
                        &mut self.scene.viewer,
                        self.dpr,
                        self.reduced,
                    )
            };
            self.images.finish_remount();
            ts_scan?;
            gallery_scan?;
            self.scan = false;
        }
        if self.media.transition.is_none() {
            self.composite_failed = false;
        }
        if self.pending_external_video.is_none() {
            self.sync_stage_surface(engine)?;
        }
        {
            let stage_origin = self
                .media
                .stage
                .map_or((0.0, 0.0), |[sx, sy, _, _]| (sx, sy));
            let flight = self
                .animation
                .as_ref()
                .and_then(|a| a.motion.fullscreen_frame());
            self.scene.script.glass_motion().borrow_mut().sync_lenses(
                engine,
                crate::motion::now(),
                stage_origin,
                flight,
            )?;
        }
        if self.scene.script.mini_visible()
            && self.media.playing()
            && !self.in_stage()
            && let Some(slot) = self.scene.script.mini_progress_slot()
        {
            let dur = self.player.status.duration_ms;
            let ratio = if dur > 0 {
                (self.player.status.position_ms as f64 / dur as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            if (self.last_mini_progress_ratio - ratio).abs() > 1e-5 {
                self.last_mini_progress_ratio = ratio;
                engine.set_slot(slot, sk::Matrix::scale((ratio.max(0.0001), 1.0)))?;
            }
        }
        let is_composite = self
            .animation
            .as_ref()
            .is_some_and(|a| a.composite.is_some());
        if let Some(a) = &self.animation
            && let Some(composite) = &a.composite
            && composite.update_motion(&a.motion)
            && let Some(node) = self.scene.composite_node
        {
            engine.invalidate_node_visual(node, false)?;
        }
        let has_modal = self.has_active_modal();
        let live_frame = (self.player.status.video_ready && !self.player.status.audio_only)
            .then_some(self.media.frame.as_ref())
            .flatten();
        let stage_aspect = s(&self.tray_view["aspectRatio"]).to_owned();
        let stage_mirror = self.tray_view["mirrorHorizontal"] == true;
        if let Some(a) = self.animation.as_mut() {
            if (a.cover_image.is_none() || a.cover_image_is_fallback)
                && let Some(url) = a.cover_url.as_deref()
                && let Some(img) = self.images.request(url, false)
            {
                a.cover_image = Some(img);
                a.cover_image_is_fallback = false;
            }
            let elapsed_ms = crate::motion::elapsed(&a.start).as_secs_f64() * 1000.;
            a.apply_overlay(
                engine,
                &self.scene,
                elapsed_ms,
                has_modal,
                live_frame,
                &stage_aspect,
                stage_mirror,
            )?;
        } else if let Some(slots) = self.scene.script.cover_overlay_slots() {
            super::transition_motion::TransitionPlayback::clear_cover_overlay_slots(
                engine, &slots,
            )?;
        }
        let focus_id = if !is_composite {
            self.focus
                .filter(|id| self.focusable_nodes(engine).contains(id))
        } else {
            None
        };
        let focus = if let Some(id) = focus_id
            && let Some(rect) = self.scene.bounds(engine, id)
        {
            Some((rect, focus_ring_color(dark)))
        } else {
            None
        };
        self.scene.update_overlays(engine, focus)?;
        self.dirty = false;
        if self
            .scene
            .script
            .media_images()
            .borrow_mut()
            .take_status_invalidation()
        {
            self.invalidate();
        }
        if let Some(msg) = self.scene.script.take_pending_toast() {
            self.notify(msg);
        }
        self.acknowledge_visible_messages();
        Ok(())
    }

    pub(super) fn run_gpu_import(
        &mut self,
        engine: &mut UiEngine,
        gpu: &mut GpuImportContext<'_>,
    ) -> Result<()> {
        let is_hw = gpu.is_hardware();
        if self.renderer_is_gpu != is_hw {
            self.renderer_is_gpu = is_hw;
            self.invalidate();
        }
        if let Some(frame) = self.pending_external_video.take() {
            self.media.frame = Some(frame);
            self.sync_stage_surface(engine)?;
            if matches!(self.media.transition, Some(Transition::Cover { .. })) {
                let has_modal = self.has_active_modal();
                let live_frame = (self.player.status.video_ready && !self.player.status.audio_only)
                    .then_some(self.media.frame.as_ref())
                    .flatten();
                if let Some(a) = self.animation.as_mut() {
                    if a.motion.kind == "cover-in"
                        && self.player.status.video_ready
                        && !self.player.status.paused
                    {
                        a.playback.set_to_live(true);
                    }
                    let elapsed_ms = crate::motion::elapsed(&a.start).as_secs_f64() * 1000.;
                    let stage_aspect = s(&self.tray_view["aspectRatio"]).to_owned();
                    let stage_mirror = self.tray_view["mirrorHorizontal"] == true;
                    a.apply_overlay(
                        engine,
                        &self.scene,
                        elapsed_ms,
                        has_modal,
                        live_frame,
                        &stage_aspect,
                        stage_mirror,
                    )?;
                }
            }
        }
        #[cfg(target_os = "android")]
        self.capture_pending_screenshot(gpu.direct_context_mut());
        if let Some(req) = self.pending_search_soften.take() {
            let (pic, softened) = match super::cover::soften_with_context(
                gpu.direct_context_mut(),
                &req.source,
                req.w,
                req.h,
                req.bg,
                req.flat,
                req.scale,
            ) {
                Some(pic) => (pic, true),
                None => (req.source, false),
            };
            if self.search_background.is_some() {
                self.search_background = Some((pic.clone(), softened));
            } else if self.leaving_search_bg.is_some() {
                self.leaving_search_bg = Some((pic.clone(), softened));
            }
            self.search_bg_draw.set(Some(pic));
            if let Some(node) = self.search_bg_node {
                engine.invalidate_node_visual(node, false)?;
            }
        }
        if let Some((pic, dpr)) = self.pending_freeze_outgoing.take()
            && let Some(image) = super::cover::frozen_picture_with_context(
                gpu.direct_context_mut(),
                &pic,
                self.physical_size(),
                dpr,
            )
        {
            self.outgoing_draw
                .set(Some(OutgoingVisual::Frozen { image, dpr }));
            if let Some(node) = self.outgoing_node {
                engine.invalidate_node_visual(node, false)?;
            }
        }
        if let Some(pending) = self.pending_composite.take() {
            if super::cover::build_and_capture(
                pending,
                gpu.direct_context_mut(),
                &mut self.scene,
                engine,
            )? {
                if let Some(node) = self.scene.composite_node {
                    engine.invalidate_node_visual(node, false)?;
                }
            } else {
                self.composite_failed = true;
                if let Some(anim) = self.animation.as_mut() {
                    anim.composite = None;
                    anim.playback.composite_cover = false;
                }
                self.invalidate();
            }
        }
        if let Some(ctx) = gpu.direct_context_mut() {
            self.step_gpu_warmup(engine, ctx);
        }
        Ok(())
    }

    #[cfg(target_os = "android")]
    fn capture_pending_screenshot(&mut self, direct_context: Option<&mut sk::gpu::DirectContext>) {
        let Some(path) = self.media.pending_screenshot.take() else {
            return;
        };
        let Some(frame) = &self.media.frame else {
            self.notify("当前没有可截取的视频画面");
            return;
        };
        let (w, h) = (frame.width(), frame.height());
        if w <= 0 || h <= 0 {
            self.notify("当前没有可截取的视频画面");
            return;
        }
        let info = sk::ImageInfo::new((w, h), sk::ColorType::RGBA8888, sk::AlphaType::Premul, None);
        let row_bytes = info.min_row_bytes();
        let total = info.compute_byte_size(row_bytes);
        if total == 0 || total > 128 * 1024 * 1024 {
            self.notify("截图所需内存不足");
            return;
        }
        let mut pixels = vec![0u8; total];
        if !frame.read_pixels_with_context(
            direct_context,
            &info,
            &mut pixels,
            row_bytes,
            (0, 0),
            sk::image::CachingHint::Disallow,
        ) {
            self.notify("无法读取视频画面，请重试");
            return;
        }
        let tx = self.tx.clone();
        self.runtime.spawn_blocking(move || {
            let outcome = (|| -> crate::model::Result<()> {
                let info = sk::ImageInfo::new(
                    (w, h),
                    sk::ColorType::RGBA8888,
                    sk::AlphaType::Premul,
                    None,
                );
                let img =
                    sk::images::raster_from_data(&info, sk::Data::new_copy(&pixels), row_bytes)
                        .ok_or_else(|| "无法读取视频画面，请重试".to_owned())?;
                let png = img
                    .encode(None, sk::EncodedImageFormat::PNG, 100)
                    .ok_or_else(|| "截图编码失败，请重试".to_owned())?;
                let tmp = path.with_extension("png.tmp");
                std::fs::write(&tmp, png.as_bytes())
                    .map_err(|_| "无法保存截图，请检查剩余空间后重试".to_owned())?;
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return Err("无法保存截图，请检查剩余空间后重试".into());
                }
                Ok(())
            })();
            let _ = tx.send(Event::ScreenshotSaved(path, outcome));
        });
    }

    pub(super) fn on_gpu_context_lost(&mut self) {
        self.gpu_warmup.reset();
        self.prepared_page = None;
        self.media.pending_screenshot = None;
        self.return_page = None;
        self.animation = None;
        self.media.transition = None;
        self.outgoing = None;
        self.search_background = None;
        self.leaving_search_bg = None;
        self.leaving_search_overlay = None;
        self.last_search_snapshot_id = None;
        self.interrupted_search_rect = None;
        self.previous = None;
        self.leaving_dialog = None;
        self.pending_search_soften = None;
        self.pending_freeze_outgoing = None;
        self.pending_composite = None;
        self.composite_failed = false;
        self.pending_external_video = None;
        self.search_bg_draw.set(None);
        self.outgoing_draw.set(None);
        self.search_bg_node = None;
        self.outgoing_node = None;
        if self
            .media
            .frame
            .as_ref()
            .is_some_and(sk::Image::is_texture_backed)
        {
            self.media.frame = None;
            self.media.serial = None;
        }
        if self
            .media
            .poster
            .as_ref()
            .is_some_and(sk::Image::is_texture_backed)
        {
            self.media.poster = None;
        }
        self.images.evict_gpu_backed();
        if self.media.poster.is_none()
            && !self.media.cover.is_empty()
            && let Some(img) = self.images.request(&self.media.cover, false)
        {
            self.media.poster = Some(img);
        }
        self.invalidate();
    }
}
