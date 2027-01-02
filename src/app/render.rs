//! The Signals shell owns the viewport, route layout, motion, chrome, drawers,
//! overlays, and every page body (24/24 routes). Native Rust drives retained
//! `StageSurface`, `GallerySurface`, `ExtensionPanelHost`, `MediaImageStore`,
//! and zero-JS-reentry transition/timeline slots directly into `UiEngine`.

use super::*;
use crate::bindings::stage_surface::StageSyncInput;
use anyhow::Context;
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
    pub idle: bool,
    pub snapshot: Option<sk::Image>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Viewport {
    bar: bool,
    resume: bool,
    mini: bool,
    narrow: bool,
    top: f32,
    padding: f32,
    sample_scale: f32,
    flat_backdrop: bool,
    extension_panel_width: f32,
    focus_bounds: [f32; 2],
    preload_distance: f32,
    ime: f32,
    light_canvas: u32,
    dark_canvas: u32,
    filter: super::cover::Filter,
}

/// Discrete inputs to the mounted stage. Position and decoded frame identity
/// are deliberately excluded because they travel through native slots.
#[derive(PartialEq)]
struct StageProjectionKey {
    attached: bool,
    visible: bool,
    paused: bool,
    loading: bool,
    video_ready: bool,
    audio_only: bool,
    epoch: u64,
}

/// A lease on source textures and the last values published by the retained graph.
pub(super) struct Animation {
    pub(super) presented_at: Option<u64>,
    start_image: Option<sk::Image>,
    cover_image: Option<sk::Image>,
    live_texture: bool,
    decoded_video: bool,
    stage_key: StageProjectionKey,
    pub(super) cover_image_is_fallback: bool,
    pub(super) cover_url: Option<String>,
    composite: Option<super::cover::CompositeDraw>,
    pub(super) start: Instant,
    pub(super) motion: crate::script::Motion,
}
impl Animation {
    pub(super) fn interrupt_cover(
        &mut self,
        engine: &mut UiEngine,
        scene: &mut Scene,
    ) -> Option<media::CoverResume> {
        let slots = scene.script.cover_overlay_slots()?;
        let m = &self.motion;
        let values = json!({"rect":m.rect?,"image":m.image?,"clip":m.clip,"radius":m.radius,"alpha":m.alpha,
 "decorAlpha":m.decor_alpha,"decorScale":m.decor_scale,"back":m.back,
 "incomingAlpha":m.incoming_alpha,"outgoingAlpha":m.outgoing_alpha,"incomingFrameAlpha":m.incoming_frame_alpha,
 "outgoingFrameAlpha":m.outgoing_frame_alpha,"liveHandedOff":self.live_texture,
 "startAlpha":*engine.get_slot(slots.start_alpha).ok()?,"coverAlpha":*engine.get_slot(slots.cover_alpha).ok()?});
        let start_image = self.start_image.clone();
        let cover_image = self.cover_image.clone();
        scene.script.clear_transition_mask(engine).ok()?;

        Some(media::CoverResume {
            values,
            start_image,
            cover_image,
        })
    }
    fn sync_images(&self, engine: &mut UiEngine, scene: &Scene) -> Result<()> {
        let Some(slots) = scene.script.cover_overlay_slots() else {
            return Ok(());
        };
        let (start, cover) = if self.live_texture {
            (self.cover_image.as_ref(), self.start_image.as_ref())
        } else {
            (self.start_image.as_ref(), self.cover_image.as_ref())
        };
        for (slot, img) in [(slots.start_image, start), (slots.cover_image, cover)] {
            if engine.get_slot(slot)?.as_ref().map(sk::Image::unique_id)
                != img.map(sk::Image::unique_id)
            {
                engine.set_slot(slot, img.cloned())?;
            }
        }
        Ok(())
    }
}
impl App {
    pub(super) fn page_viewport(&self) -> Rect {
        self.scroll_bounds
            .unwrap_or_else(|| Rect::from_wh(self.w, self.h))
    }
    pub(super) fn freeze_page(&mut self, engine: &mut UiEngine) {
        self.outgoing = None;
        if self.scene.layers.is_empty() || self.w <= 1. || self.fullscreen() || self.pip {
            return;
        }
        #[cfg(test)]
        crate::bindings::RECORDINGS.set(crate::bindings::RECORDINGS.get() + 1);
        let mut recorder = sk::PictureRecorder::new();
        let c = recorder.begin_recording(Rect::from_wh(self.w, self.h), false);
        c.save();
        c.scale((1. / self.dpr, 1. / self.dpr));
        let result = if let Some((mut page, _)) = self.prepared_page.take() {
            c.draw_image(page.image_snapshot(), (0., 0.), None);
            Ok(())
        } else {
            let slot = self.scene.backdrop_capture_hide;
            let before = engine.get_slot(slot).copied().ok();
            if self.opening_search {
                let _ = engine.set_slot(slot, crate::scene::hidden_shift());
            }
            let result = self.scene.capture_page_offscreen(
                engine,
                c,
                self.retained
                    .map_or_else(|| self.scene.script.canvas, |(bg, _, _)| bg),
            );
            if let Some(matrix) = before {
                let _ = engine.set_slot(slot, matrix);
            }
            result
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
        let scrub_thumb_url = s(&self.media.gesture["thumbUrl"]);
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
            controls_visible: self.media.visible,
            drawer_open: self.active_drawer.is_some(),
            drawer_section: self.active_drawer.as_deref().unwrap_or_default(),
            boost_active: self.media.boost,
            gestures_enabled: self.settings["enablePlayerGestures"] != false,
            scrub_ms: self.media.scrub,
            scrub_thumb_url,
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
            auto_next_title,
            auto_next_seconds,
            live_online,
            live_notice: None,
            coarse: self.coarse,
            reduced: self.reduced,
            safe: self.safe,
        };
        let mut stage = crate::projections::player::player_stage_projection(&input, media_images);
        let pos = self.player.status.position_ms;
        let surface = self.scene.script.stage_surface().borrow();
        stage["tracksWindow"] = self.tracks.window(pos, &surface);
        stage["liveWindow"] = self.live_chat.window(&self.settings);
        stage["controllerOverlays"] =
            json!(self.controllers.overlays(self.media.controller_epoch, pos));
        stage["gestureKind"] = json!(surface.gesture_kind());
        stage["foreground"] = json!(self.foreground);
        stage["controlsEpoch"] = json!(self.media.controls_epoch);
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
        self.prepare_layers(engine)?;
        // The endpoint belongs to the mounted graph. Release resources only
        // after this sample has been presented successfully.
        if self.media.transition.is_some()
            && let Some(animation) = &mut self.animation
            && let Some(slots) = self.scene.script.presentation
            && *engine.get_slot(slots.page)? == 1.
        {
            animation
                .presented_at
                .get_or_insert(engine.committed_frames(self.scene.viewport)?);
        }
        Ok(())
    }

    fn stage_key(&self, attached: bool) -> StageProjectionKey {
        let status = &self.player.status;
        StageProjectionKey {
            attached,
            visible: self.media.visible,
            paused: status.paused,
            loading: status.loading,
            video_ready: status.video_ready,
            audio_only: status.audio_only,
            epoch: self.media.controller_epoch,
        }
    }

    fn prepare_layers(&mut self, engine: &mut UiEngine) -> Result<()> {
        if self.pending_ts_overlay_dismiss {
            self.dismiss_ts_overlay(engine, true);
        }
        let keep_cover = matches!((&self.media.transition, &self.animation),
            (Some(Transition::Cover { start, .. }), Some(a)) if a.start == *start
                    && a.motion.image.is_some() && a.stage_key == self.stage_key(self.in_stage()))
            && self.pointer.is_none()
            && !self.has_active_modal()
            && !self.reduced
            && self.offsets.is_none();
        if keep_cover && self.in_stage() {
            self.media.rect = self.media.stage;
        }
        // Queue or subtitle invalidations can wait for the end of a flight.
        // A changed stage attachment must still publish its new layout.
        if (!self.rebuild || keep_cover)
            && let Some((bg, dark, top)) = self.retained
        {
            if self.animation.is_some() {
                return self.sync_slots(engine, bg, dark, top);
            }
            if !self.scene.script.animating()
                && (self.previous.is_none() || self.search_resources)
                && self.media.transition.is_none()
            {
                return self.sync_slots(engine, bg, dark, top);
            }
        }
        if let Some((slot, opacity)) = self.scene.hidden_target.take()
            && engine.get_slot(slot).is_ok()
        {
            engine.set_slot(slot, opacity)?;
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
        merge(
            &mut settings,
            json!({
                "imeHeight": self.keyboard.height,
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
        let frame:Viewport=self.scene.script.program().viewport(&json!({
 "route":route.name,"room":!route.params["roomId"].is_null(),"safe":self.safe,"width":w,"height":h,"dpr":self.dpr,
 "gpu":self.renderer_is_gpu,"glass":settings["glassMode"],"immersive":settings["immersive"]==true,"fullscreen":full,
 "session":playing,"dormant":!playing&&!self.media.dormant_dismissed&&self.playback_policy.mini&&self.queue.dormant_item().is_some(),
 "ime":self.keyboard.height,"lastIme":self.keyboard.last,"nativeEditing": self.platform.uses_native_editor() && self.wants_text(),
 "modal":self.has_active_modal(),"results":!s(&route.params["query"]).is_empty(),"inFlight":self.search_resources,
 "mini":!in_stage&&self.playback_policy.mini
 }))?;
        self.scene.script.narrow = frame.narrow;
        self.scene.script.focus_bounds = frame.focus_bounds;
        self.scene.script.preload_distance = frame.preload_distance;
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
        let top = frame.top;
        let bottom = 0.;
        let mini = frame.mini;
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
            let extension_detail_json = if section == "extension" && !selected_ext_id.is_empty() {
                let mut panel_host = self.scene.script.extension_panel_host().borrow_mut();
                let panel_w = frame.extension_panel_width;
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
                    stage_rect: self.media.rect.unwrap_or([0.; 4]),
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
        let viewer_anchored = self.viewer_anchored;
        let mut sheets = Vec::new();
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
        let mut state = json!({
            "sheets": sheets,
            "sheetElapsedMs": sheet_elapsed_ms,
            "viewerAnchored": viewer_anchored,
            "chrome": chrome_payload,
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
            "mini": frame.padding, "safeLeft": sl, "safeRight": sr, "route": route.name,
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
            "surfaceCovered":matches!(self.media.transition,Some(Transition::Cover{source:CoverSource::Card{..},..})),
            "searchCommitted": !self.search_resources && self.search_presented.is_some(),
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
                && !self.search_resources;
            state["transition"] = json!({
                "kind": if crossfade { "page" } else { "none" },
                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
            })
        } else {
            state["transition"] = json!({"kind": "none", "elapsedMs": 0})
        }
        state["measuringDestination"] = json!(transition.is_some());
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
            self.search_bg_draw = PictureHandle::default();
            self.outgoing_draw = OutgoingDraw::default();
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
        let bg = sk::Color::from(
            0xff000000
                | if layout.dark {
                    frame.dark_canvas
                } else {
                    frame.light_canvas
                },
        );
        self.scene.script.canvas = bg;
        self.backdrop_filter = Some(frame.filter);
        let dark = layout.dark;

        if let Some(offsets) = offsets {
            let ui_loading = self.loading && backing.is_none();
            let ui_pending = self.mutation.is_some() && self.optimistic.is_none();
            let ui_appending = self.appending;
            let mut page = std::borrow::Cow::Borrowed(current.page.as_ref());
            let ime = frame.ime;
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
                "bottom": bottom + frame.padding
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
                let panel_width = layout.panel_width;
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
                let stage_json = self.build_stage_projection(&route, &page, in_stage, &mut store);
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
                    .then(|| self.build_stage_projection(&route, &page, in_stage, &mut store));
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
                "bar": frame.bar,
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
                "viewportHeight": h,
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
                            transform: Prop::Slot(scene.backdrop_capture_hide),
                            layer: Some(SaveLayerSpec {
                                opacity: Prop::Slot(
                                    scene.script.presentation.expect("mounted shell").background,
                                ),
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
                        let scale = frame.sample_scale;
                        *pending_search_soften = Some(PendingSearchSoften {
                            source: background.clone(),
                            w,
                            h,
                            bg,
                            flat: frame.flat_backdrop,
                            scale,
                        });
                    }
                };
            let opening_idle_search = route.name == "search"
                && s(&route.params["query"]).is_empty()
                && self.previous.is_some()
                && self.search_resources;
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
            self.scroll_bounds = self
                .primary_ts_scroll_id(engine)
                .and_then(|id| self.scene.script.scroll_store().borrow().get(id)?.node)
                .and_then(|node| self.scene.bounds(engine, node));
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
            let mut pending_composite: Option<(sk::Picture, Option<sk::Image>)> = None;
            let mut fallback = false;
            let mut live_source = None;
            let mut live_texture = false;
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
                        let has_bar = frame.bar;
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
                                    Rect::new(0., if has_bar { top } else { 0. }, w, h - bottom),
                                    None,
                                    self.media.clicked_media_instance.as_deref(),
                                )
                                .map(|hit| {
                                    if let Some(slot) = hit.visibility
                                        && let Ok(&opacity) = engine.get_slot(slot)
                                    {
                                        self.scene.hidden_target = Some((slot, opacity));
                                    }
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
                            let clip_rect =
                                Rect::new(0., if has_bar { top } else { 0. }, w, h - bottom);
                            #[cfg(test)]
                            crate::bindings::RECORDINGS.set(crate::bindings::RECORDINGS.get() + 1);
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
                            && !frame.narrow
                            && !has_active_modal
                            && self.active_drawer.is_none()
                            && !drawer_route
                            && self.toast.is_none()
                            && i64::from(pw) * i64::from(ph) <= super::cover::MAX_PIXELS
                            && let Some(pic) = self.outgoing.as_ref()
                        {
                            composite_handle = Some(super::cover::CompositeDraw::default());
                            pending_composite = Some((pic.clone(), snapshot));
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
                            if live_target {
                                cover_start_image = self.media.frame.clone();
                            }
                            if let Some(r) = &resume
                                && let Some(image) = &r.cover_image
                            {
                                cover_target_image = Some(image.clone());
                            }
                            live_texture = (live_target && cover_start_image.is_some())
                                || resume
                                    .as_ref()
                                    .is_some_and(|r| r.values["liveHandedOff"] == true);
                            let dimensions = |image: &sk::Image| [image.width(), image.height()];
                            let cover_dim_img = cover_target_image.as_ref().unwrap_or(img);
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
                                "resume": resume.as_ref().map(|r| &r.values),
                                "rasterDpr": self.dpr,
                                "startImageSize": cover_start_image.as_ref().map(dimensions),
                                "coverImageSize": cover_target_image.as_ref().map(dimensions),
                                "cardSize": cover_card_size,
                                "stageAspect": s(&self.tray_view["aspectRatio"]),
                                "stageMirror": self.tray_view["mirrorHorizontal"] == true,
                                "image": [cover_dim_img.width(), cover_dim_img.height()]
                            })
                        }
                    }
                };
                // Resolve cache hits requested by the new tree before the same
                // update consumes their revision and fixes the incoming layout.
                // A deferred rebuild would otherwise move inline glyphs at handoff.
                {
                    let mut images = self.scene.script.media_images().borrow_mut();
                    images.sync_watched_statuses(&mut self.images);
                    let _ = images.take_status_invalidation();
                }
                state["measuringDestination"] = false.into();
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
            if let (Some(handle), Some((pic, snapshot))) =
                (composite_handle.as_ref(), pending_composite)
            {
                self.pending_composite = Some(super::cover::PendingComposite {
                    pic,
                    dpr: self.dpr,
                    bg,
                    snapshot,
                    physical_size,
                    clip: motion.clip.unwrap_or_default(),
                    opacity: motion.composite,
                    handle: handle.clone(),
                });
            }
            if motion.kind == "cover-out"
                && let Some(keys) = &cover_overlay_keys
            {
                let key_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
                self.scene.script.set_cover_overlay_payload(
                    engine,
                    Some(&key_refs),
                    cover_overlay_fallback,
                )?;
            } else if motion.kind != "cover-in" {
                let _ = self
                    .scene
                    .script
                    .set_cover_overlay_payload(engine, None, None);
            }
            if motion.kind == "cover-out"
                && let Some((slot, _)) = self.scene.hidden_target
            {
                engine.set_slot(slot, 0.)?;
            }
            self.animation = clock.map(|start| Animation {
                presented_at: None,
                live_texture,
                stage_key: self.stage_key(in_stage),
                decoded_video: live_texture
                    && self.player.status.video_ready
                    && !self.player.status.audio_only,
                start_image: cover_start_image,
                cover_image: cover_target_image,
                cover_image_is_fallback,
                cover_url: cover_target_url,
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
        let mut store = stage_store.borrow_mut();
        store.sync_stage(
            engine,
            self.scene.viewport,
            StageSyncInput {
                duration_ms: status.duration_ms,
                buffered_ms,
                stage_active,
                video_ready: status.video_ready,
                audio_only: status.audio_only,
                position_ms: pos,
                frame: self.media.frame.as_ref(),
                poster: self.media.poster.as_ref(),
                aspect: s(&self.tray_view["aspectRatio"]),
                mirror: self.tray_view["mirrorHorizontal"] == true,
                brightness: self.media.brightness,
                color_matrix: self.media.color_matrix,
                flight_rect: flight.map(|f| f.rect),
            },
        )?;
        // A poster and the first decoder frame may have equal dimensions. Publish
        // a new source descriptor only when the sampling geometry can change.
        if let Some(a) = self.animation.as_mut()
            && a.motion.kind == "cover-in"
            && let Some(img) = (stage_active && status.video_ready && !status.audio_only)
                .then(|| self.media.frame.clone())
                .flatten()
                .or_else(|| store.active_texture(engine))
        {
            drop(store);
            let decoded = status.video_ready
                && !status.audio_only
                && self
                    .media
                    .frame
                    .as_ref()
                    .is_some_and(|frame| frame.unique_id() == img.unique_id());
            if !a.live_texture
                || a.decoded_video != decoded
                || a.start_image
                    .as_ref()
                    .is_none_or(|old| old.dimensions() != img.dimensions())
            {
                self.scene.script.start_texture(
                    engine,
                    &img,
                    if decoded {
                        s(&self.tray_view["aspectRatio"])
                    } else {
                        "fit"
                    },
                    decoded && self.tray_view["mirrorHorizontal"] == true,
                    !decoded,
                )?;
                a.live_texture = true;
                a.decoded_video = decoded;
            }
            a.start_image = Some(img);
        }
        Ok(())
    }

    fn sync_slots(
        &mut self,
        engine: &mut UiEngine,
        _bg: sk::Color,
        _dark: bool,
        _top: f32,
    ) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("SyncSlots");
        let (w, h) = (self.w, self.h);
        // Bind the selected texture before reading the transition mapping and
        // scanning the image nodes it may attach. Both belong to this commit.
        let attach_surface = self.pending_external_video.is_none()
            && self
                .animation
                .as_ref()
                .is_some_and(|a| a.motion.kind == "cover-in");
        if attach_surface {
            self.sync_stage_surface(engine)?;
        }
        if let Some(slots) = self.scene.script.presentation {
            let elapsed = |t: &Instant| crate::motion::elapsed(t).as_secs_f64() as f32 * 1000.;
            if let Some(a) = &self.animation {
                engine.set_slot(
                    slots.elapsed,
                    [
                        elapsed(&a.start),
                        self.previous.as_ref().map_or(0., |(_, at)| elapsed(at)),
                    ],
                )?;
            }
            self.scene
                .script
                .motion_store()
                .borrow_mut()
                .sync_mappings(engine)?;
            if let Some(a) = &mut self.animation {
                self.scene.script.sample(engine, &mut a.motion)?;
            }
            let [x, y, rw, rh] = *engine.get_slot(slots.search_dest)?;
            self.scene.search_rect = (rw > 0. && rh > 0.).then(|| Rect::from_xywh(x, y, rw, rh));
            let visual = *engine.get_slot(slots.search_visual)?;
            if self.search_resources && *engine.get_slot(slots.search_clock)? == 1. {
                self.search_presented
                    .get_or_insert(engine.committed_frames(self.scene.viewport)?);
            } else {
                self.search_presented = None;
            }
            let returning = visual[3] > 0.;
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
        if crate::bindings::routes::TABS.contains(&self.screen.route.name) && !self.fullscreen() {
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
        if self.pending_external_video.is_none() && !attach_surface {
            self.sync_stage_surface(engine)?;
        }
        if self.scene.script.mini_visible()
            && !self.in_stage()
            && let Some(slot) = self.scene.script.mini_playback_slot()
        {
            // A dormant queue entry has no live position. Never carry a previous
            // session's fraction across the persistent chrome binding.
            let playback = if self.media.playing() {
                let status = &self.player.status;
                let buffered = status.stream_info["bufferedMs"]
                    .as_u64()
                    .or_else(|| status.stream_info["buffered_ms"].as_u64())
                    .unwrap_or(0);
                [
                    status.position_ms as f32,
                    status.duration_ms as f32,
                    buffered as f32,
                    1.,
                ]
            } else {
                [0.; 4]
            };
            engine.set_slot(slot, playback)?;
        }
        self.scene
            .script
            .motion_store()
            .borrow_mut()
            .sync_mappings(engine)?;
        let is_composite = self
            .animation
            .as_ref()
            .is_some_and(|a| a.composite.is_some());
        if let Some(a) = &self.animation
            && let Some(composite) = &a.composite
            && composite.update_layers(a.motion.clip.unwrap_or_default(), a.motion.composite)
            && let Some(node) = self.scene.composite_node
        {
            engine.invalidate_node_visual(node, false)?;
        }
        self.scene
            .script
            .stage_surface()
            .borrow_mut()
            .capture_positions(engine);
        if let Some(a) = self.animation.as_mut() {
            if (a.cover_image.is_none() || a.cover_image_is_fallback)
                && let Some(url) = a.cover_url.as_deref()
                && let Some(img) = self.images.request(url, false)
            {
                a.cover_image = Some(img);
                a.cover_image_is_fallback = false;
            }
            a.sync_images(engine, &self.scene)?;
        } else if let Some(slots) = self.scene.script.cover_overlay_slots() {
            for slot in [slots.start_image, slots.cover_image] {
                if engine.get_slot(slot)?.is_some() {
                    engine.set_slot(slot, None)?;
                }
            }
        }
        let focus_id = if !is_composite {
            self.focus
                .filter(|id| self.focusable_nodes(engine).contains(id))
        } else {
            None
        };
        let focus = focus_id.and_then(|id| self.scene.bounds(engine, id).map(|r| (id, r)));
        self.scene.script.sync_focus(engine, focus)?;
        self.scene
            .script
            .motion_store()
            .borrow_mut()
            .sync_mappings(engine)?;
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
            self.scene
                .script
                .motion_store()
                .borrow_mut()
                .sync_mappings(engine)?;
            self.scene
                .script
                .stage_surface()
                .borrow_mut()
                .capture_positions(engine);
            if let Some(a) = &self.animation {
                a.sync_images(engine, &self.scene)?;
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
                self.backdrop_filter.context("missing filter")?,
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
            self.notify_event("noVideoFrame", "");
            return;
        };
        let (w, h) = (frame.width(), frame.height());
        if w <= 0 || h <= 0 {
            self.notify_event("noVideoFrame", "");
            return;
        }
        let info = sk::ImageInfo::new((w, h), sk::ColorType::RGBA8888, sk::AlphaType::Premul, None);
        let row_bytes = info.min_row_bytes();
        let total = info.compute_byte_size(row_bytes);
        if total == 0 || total > 128 * 1024 * 1024 {
            self.notify_event("screenshotMemory", "");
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
            self.notify_event("screenshotRead", "");
            return;
        }
        let tx = self.tx.clone();
        self.runtime.spawn_blocking(move || {
            let outcome = (|| -> Result<(), &'static str> {
                let info = sk::ImageInfo::new(
                    (w, h),
                    sk::ColorType::RGBA8888,
                    sk::AlphaType::Premul,
                    None,
                );
                let img =
                    sk::images::raster_from_data(&info, sk::Data::new_copy(&pixels), row_bytes)
                        .ok_or("screenshotRead")?;
                let png = img
                    .encode(None, sk::EncodedImageFormat::PNG, 100)
                    .ok_or("screenshotEncode")?;
                let tmp = path.with_extension("png.tmp");
                std::fs::write(&tmp, png.as_bytes()).map_err(|_| "screenshotSave")?;
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return Err("screenshotSave");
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
        self.search_resources = false;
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
