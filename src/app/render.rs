//! The Signals shell owns the viewport, route layout, motion and z-order.
//! Native widgets attach to its persistent content, chrome and overlay nodes.
use super::*;
use crate::bindings::view::{Header, Mounted, Row, Surface};
use crate::{
    chrome,
    scene::{PosterOverlay, crop, fill},
    script::Layout,
    social_ui,
    ui::paragraph,
};
use lim_host::GpuImportContext;
use lim_ui_core::{
    BoundsPolicy, DrawOp, HitMode, NativeDraw, Prop, SaveLayerSpec, UiEngine, VisualSpec,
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
    pub parts: Vec<crate::search_ui::Widget>,
    pub page: std::rc::Rc<Page>,
    pub rect: Rect,
}

/// Stable Signals state between structural changes. Clock-only frames move
/// existing layers in LIM without rebuilding Taffy nodes, captions or hits.
pub(super) struct Animation {
    state: Value,
    decor: Option<Rc<crate::scene::CoverDecor>>,
    composite: Option<super::cover::CompositeDraw>,
    pub(super) start: Instant,
    pub(super) motion: crate::script::Motion,
}
impl Animation {
    /// Save the last presented sample, then unmask the detail page before
    /// freeze_page. Never bake the flying poster or blended feed into a pop.
    pub(super) fn interrupt_cover(
        &mut self,
        engine: &mut UiEngine,
        scene: &mut Scene,
    ) -> Option<Value> {
        if self.motion.kind != "cover-in" || self.motion.image.is_none() {
            return None;
        }
        self.state["transition"] = json!({"kind": "none", "elapsedMs": 0});
        scene
            .script
            .update(engine, scene.viewport, scene.root, &self.state)
            .ok()?;
        if let Some(composite) = &self.composite {
            composite.set_frame(None);
        }
        let m = &self.motion;
        Some(json!({
            "rect": m.rect, "image": m.image, "radius": m.radius, "alpha": m.alpha,
            "decorAlpha": m.decor_alpha, "decorScale": m.decor_scale,
            "back": m.back, "incomingAlpha": m.incoming_alpha, "outgoingAlpha": m.outgoing_alpha,
            "incomingFrameAlpha": m.incoming_frame_alpha, "outgoingFrameAlpha": m.outgoing_frame_alpha,
        }))
    }

    fn advance(&mut self, engine: &mut UiEngine, scene: &mut Scene) -> Result<()> {
        self.state["transition"]["elapsedMs"] =
            json!(crate::motion::elapsed(&self.start).as_secs_f64() * 1000.);
        self.motion = scene
            .script
            .update(engine, scene.viewport, scene.root, &self.state)?
            .motion;
        Ok(())
    }
}
pub(super) use crate::motion::RectFlight as SearchFlight;

fn is_ts_native_route(name: &str) -> bool {
    name == "me"
}

fn me_facts(
    auth: &Value,
    page: &Page,
    media_images: &mut crate::bindings::media_image::MediaImageStore,
) -> Value {
    let guest = auth["status"] != "authenticated";
    let user = &auth["user"];
    let name = if guest {
        String::new()
    } else {
        s(&user["name"]).to_owned()
    };
    let avatar_asset = if guest {
        String::new()
    } else {
        media_images.register_asset(s(&user["avatarResourceId"]))
    };
    let recent: Vec<Value> = crate::library::me_recent_items(page)
        .into_iter()
        .map(|item| {
            let cover_asset = media_images.register_asset(&item.cover_url);
            json!({
                "id": item.id,
                "title": item.title,
                "coverAsset": cover_asset,
                "positionMs": item.position_ms,
                "durationMs": item.duration_ms,
                "target": item.target,
            })
        })
        .collect();
    json!({
        "name": name,
        "avatarAsset": avatar_asset,
        "recent": recent,
    })
}

fn mount_content(
    ui: &mut Ui<'_>,
    layout: &Layout,
    page: &Page,
    tracks: Option<&crate::tracks::TrackView>,
    queue: crate::queue::ReadingQueue<'_>,
    plan: &Mounted,
    bottom: f32,
    error: Option<(&str, Action)>,
    extensions: &mut crate::extensions::Extensions,
    dpr: f32,
    audible: bool,
) -> Option<[f32; 4]> {
    let _scope = lim_ui_core::profile::scope("Body");
    let Layout { x, y, w, h, .. } = *layout;
    if plan.surface != Surface::Scroll {
        if w <= 0. || h <= 0. {
            return None;
        }
        let video = plan
            .media
            .as_ref()
            .map(|value| crate::watch::Watch::from_page(page, tracks, queue, value.clone()));
        if plan.surface == Surface::Stage && video.is_none() {
            ui.scene.error = Some(anyhow::anyhow!("missing playback layout"));
            return None;
        }
        let mut stage = None;
        for (row, &node) in plan.rows.iter().zip(&plan.children) {
            ui.parent = ui.scene.layer(ui.engine, node, ui.w, ui.h);
            match row {
                Row::VideoAnchor { rect, safe, back } => {
                    video
                        .as_ref()
                        .expect("stage model")
                        .anchor(ui, *rect, *safe, *back);
                    stage = Some(*rect);
                }
                Row::Reading(spec) => video
                    .as_ref()
                    .expect("stage model")
                    .measure_reading(ui, spec, plan),
                Row::VideoReply {
                    rect,
                    pad,
                    skeleton,
                } => video
                    .as_ref()
                    .expect("stage model")
                    .reply_widget(ui, *rect, *pad, *skeleton),
                Row::VideoThread { rect, pad, bottom } => video
                    .as_ref()
                    .expect("stage model")
                    .thread_widget(ui, *rect, *pad, *bottom),
                Row::VideoError => video
                    .as_ref()
                    .expect("stage model")
                    .error_panel(ui, [x, y, w, h]),
                Row::RoomStage {
                    rect,
                    online,
                    back,
                    safe,
                    offline,
                    refresh,
                    author,
                } => {
                    social_ui::room_stage(
                        ui,
                        page,
                        *rect,
                        *safe,
                        *online,
                        *back,
                        [offline, refresh, author],
                    );
                    stage = Some(*rect);
                }
                Row::RoomChat { rect, panel } => social_ui::room_chat(ui, page, *rect, panel),
                Row::DiscussionRail { rect, side, pad } => {
                    social_ui::comment_rail(ui, page, *rect, *side, *pad, bottom)
                }
                Row::DiscussionBar { rect, title, menu } => {
                    social_ui::discussion_bar(ui, page, *rect, title, *menu)
                }
                Row::ArticleBody {
                    rect,
                    offset,
                    edge,
                    max_width,
                } => social_ui::article_body(ui, page, *rect, *offset, *edge, *max_width, bottom),
                Row::MobileFlow { rect, pad, footer } => {
                    social_ui::mobile_flow(ui, page, *rect, *pad, *footer, bottom)
                }
                Row::MobileThread {
                    rect: [x, y, w, h],
                    pad,
                } => {
                    ui.rect(*x, 0., *w, ui.h, 0., ui.p.bg);
                    crate::watch::render_discussion_thread(ui, page, *x, *y, *w, *h, *pad, bottom)
                }
                Row::ReplyBar {
                    rect: [x, y, w, _],
                    pad,
                } => crate::watch::render_discussion_composer(ui, page, *x, *y, *w, *pad, bottom),
                _ => {
                    ui.scene.error = Some(anyhow::anyhow!("scroll widget outside list"));
                    break;
                }
            }
        }
        return stage;
    }
    // Keep initial content below the status bar / top bar while letting
    // scrolled rows pass smoothly underneath the top fade mask.
    let window_height = ui.h;
    let mut bottom = bottom;
    if plan.keyboard {
        // Keep the full-size canvas. Only the scroll lane and the field's
        // resting anchor depend on the keyboard. A modal owns its own IME.
        let ime = ui.settings["searchImeHeight"].as_f64().unwrap_or_default() as f32;
        if ime > 0. {
            let inset = ui.settings["safeAreaInsetBottom"]
                .as_f64()
                .unwrap_or_default() as f32;
            ui.h = (window_height - ime.max(inset)).max(1.);
            bottom = (bottom - inset).max(0.);
        }
    }
    let height = ui.h.max(1.);
    let fixed_following = if plan.pinned == Some(Header::Creators) {
        plan.header_height
    } else {
        0.
    };
    let fixed_messages = if plan.pinned == Some(Header::Messages) {
        plan.header_height
    } else {
        0.
    };
    let mut shelf = crate::library_ui::ShelfData::default();
    if !is_ts_native_route(ui.route.name) {
        ui.mounted_lane(plan, height, |ui| {
            let mut range = y;
            let mut field = crate::search_ui::Field::default();
            let mut feed = crate::tiles::GridState::default();
            if error.is_none() || page.has_projection() {
                for (row, &node) in plan.rows.iter().zip(&plan.children) {
                    if !matches!(
                        row,
                        Row::SettingsLinks { .. }
                            | Row::AccountLinks { .. }
                            | Row::MessageGate(_)
                            | Row::Gap { .. }
                    ) {
                        ui.parent = ui.scene.layer(ui.engine, node, ui.w, ui.h);
                    }
                    let y = range;
                    let area = social_ui::Area { x, y, w };
                    range += match row {
                        Row::Gap { height } => *height,
                        Row::Tiles(style) => feed.header(ui, page, x, y, w, style),
                        Row::RankingSummary => feed.issues(ui, page, x, y, w),
                        Row::TileGrid => feed.cells(ui, page, x, y, w),
                        Row::FeedEnd { label } => feed.footer(ui, label, x, y, w),
                        Row::Search { widget } => field.draw(ui, page, plan, widget, x, y, w),
                        Row::MessageGate(view) => view.place(ui, plan, x, y, w),
                        Row::MessageNotice { text } => {
                            crate::library_ui::message_notice(ui, text, x, y, w)
                        }
                        Row::Inbox(view) => {
                            crate::library_ui::messages_content(ui, page, view, x, y, w)
                        }
                        Row::Shelf(style) => shelf.draw(ui, page, style, x, y, w),
                        Row::Extensions { width } => {
                            let width = w.min(*width);
                            let mut top = y;
                            for part in &plan.catalog {
                                let Some(&parent) = plan.outlets.get(part.slot()) else {
                                    ui.scene.error =
                                        Some(anyhow::anyhow!("catalog component detached"));
                                    break;
                                };
                                ui.parent = ui.scene.layer(ui.engine, parent, ui.w, ui.h);
                                top += extensions.package_widget(
                                    ui,
                                    part,
                                    x + (w - width) * 0.5,
                                    top,
                                    width,
                                    false,
                                );
                            }
                            top - y + 4.
                        }
                        Row::PackageSection { width, part } => {
                            let width = w.min(*width);
                            extensions.package_part(
                                ui,
                                s(&ui.route.params["id"]),
                                part,
                                [x + (w - width) * 0.5, y, width],
                                dpr,
                                audible,
                            )
                        }
                        Row::SettingControls { controls, keys } => {
                            if controls.len() != keys.len() {
                                ui.scene.error = Some(anyhow::anyhow!("settings binding mismatch"));
                                0.
                            } else {
                                crate::settings_ui::preference_group(
                                    Some((keys, plan)),
                                    ui,
                                    controls,
                                    x,
                                    y,
                                    w,
                                )
                            }
                        }
                        Row::AppearanceChooser { choices } => {
                            crate::settings_ui::appearance(ui, choices, x, y, w)
                        }
                        Row::KeyboardHelp { shortcuts } => {
                            crate::settings_ui::shortcuts(ui, shortcuts, x, y, w, true)
                        }
                        Row::Diagnostics => {
                            crate::settings_ui::diagnostics(ui, page, x, y, w, true)
                        }
                        Row::Blocklist => crate::settings_ui::blocklist(
                            ui,
                            &page.extra["blocklist"],
                            x,
                            y,
                            w,
                            true,
                        ),
                        Row::SettingsAccount { account } => {
                            crate::settings_ui::account_card(ui, page, account, x, y, w)
                        }
                        Row::SettingsLinks {
                            group,
                            height,
                            items,
                        } => {
                            crate::settings_ui::bind_links(ui, plan, group, items, [x, y, w]);
                            *height
                        }
                        Row::QrCard(card) => {
                            crate::settings_ui::qr_card(ui, page, Some(plan), card, [x, y, w])
                        }
                        Row::AccountBadge(badge) => {
                            crate::settings_ui::account_badge(ui, page, badge, [x, y, w])
                        }
                        Row::AccountLinks {
                            links,
                            width,
                            row_height,
                        } => {
                            crate::settings_ui::bind_account_links(
                                ui,
                                plan,
                                links,
                                [x, y, w],
                                *width,
                                *row_height,
                            );
                            links.len() as f32 * row_height
                        }
                        Row::AccountLogout(button) => {
                            crate::settings_ui::account_logout(ui, page, button, [x, y, w])
                        }
                        Row::Activity => {
                            let dy = fixed_following + plan.spacing;
                            dy + social_ui::following_content(ui, page, x, y + dy, w)
                        }
                        Row::ProfileHeader { moderation } => {
                            social_ui::profile_header(ui, page, area, moderation.as_ref())
                        }
                        Row::ProfileTabs => social_ui::profile_tabs(ui, area),
                        Row::ProfileNotice {
                            field,
                            title,
                            retry,
                        } => social_ui::profile_notice(ui, page, area, *field, title, retry),
                        Row::ProfileLogin => social_ui::profile_login(ui, area),
                        Row::ProfileOrder { placeholder, label } => {
                            social_ui::profile_order(ui, area, placeholder, label)
                        }
                        Row::ProfilePrivacy { title, hint } => {
                            social_ui::profile_privacy(ui, area, title, hint)
                        }
                        Row::ProfilePosts { empty } => {
                            social_ui::profile_posts(ui, page, area, empty)
                        }
                        Row::ProfileFolders {
                            favorites,
                            empty,
                            pending,
                            footer,
                        } => social_ui::profile_folders(
                            ui, page, area, *favorites, empty, *pending, footer,
                        ),
                        Row::ProfileClips {
                            order,
                            placeholders,
                            empty,
                            footer,
                            gap,
                        } => social_ui::profile_clips(
                            ui,
                            page,
                            area,
                            *order,
                            *placeholders,
                            empty,
                            footer,
                            *gap,
                        ),
                        Row::CollectionVideos => social_ui::collection_videos(ui, page, area),
                        Row::Relations => social_ui::relations(ui, page, area),
                        Row::Errors => social_ui::error_blocks(ui, page, area),
                        Row::GroupList { widget, width } => {
                            social_ui::group_widget(ui, page, area, *width, widget, Some(plan))
                        }
                        Row::FeedGate => social_ui::login_prompt(ui, area, false),
                        Row::LiveTabs => social_ui::live_tabs(ui, area),
                        Row::LiveRooms => social_ui::live_rooms(ui, page, area),
                        Row::LiveAreas { strip } => {
                            let mut height = 0.;
                            crate::tabs::route_body(ui, "live.tabs", |ui| {
                                height = social_ui::areas(ui, page, area, strip)
                            });
                            height
                        }
                        Row::LiveGate => {
                            let mut height = 0.;
                            crate::tabs::route_body(ui, "live.tabs", |ui| {
                                height = social_ui::login_prompt(ui, area, true)
                            });
                            height
                        }
                        Row::Lightbox { controls } => social_ui::lightbox(ui, area, controls),
                        _ => {
                            ui.scene.error = Some(anyhow::anyhow!("viewport widget in list"));
                            0.
                        }
                    };
                }
            }
            if let Some((message, action)) = error
                && let Some(card) = &plan.failure
            {
                let bw = w.min(448.);
                let left = x + (w - bw) * 0.5;
                let by = if range > y {
                    range + 12.
                } else {
                    y + (height * 0.22).min(128.)
                };
                if let Err(e) = ui
                    .engine
                    .set_slot(card.offset, sk::Matrix::translate((left, by)))
                {
                    ui.scene.error = Some(e.into());
                }
                ui.parent = ui
                    .scene
                    .layer(ui.engine, card.message, (bw - 36.).max(1.), 44.);
                ui.text(message, 0., 0., bw - 36., 13., false, ui.p.muted, 2);
                ui.scene.actions.insert(card.button, action);
                ui.scene.order.push(card.button);
                range = by + 148.;
            }
            range + bottom + chrome::edge(ui.w)
        });
    }
    if let Some(node) = plan.header {
        let dependencies = json!([
            ui.w,
            ui.h,
            x,
            ui.p.dark,
            plan.title,
            plan.back.map(|n| format!("{n:?}")),
            plan.fade,
            ui.settings["safeLeft"],
            ui.settings["safeRight"],
            ui.settings["safeAreaInsetTop"]
        ]);
        ui.static_widget(node, dependencies, |ui| {
            chrome::fixed_header(ui, x, plan);
            0.
        });
    }
    if let Some(&parent) = plan
        .outlets
        .get("creators")
        .or_else(|| plan.outlets.get("messages"))
    {
        ui.parent = ui.scene.layer(ui.engine, parent, ui.w, ui.h);
    }
    if fixed_following > 0. {
        let solid = y + fixed_following;
        chrome::fade_mask(ui, 0., 0., ui.w, solid, 6., ui.p.bg);
        ui.hit(0., 0., ui.w, solid, Action::None);
        social_ui::following_header(ui, x, y, w);
    } else if fixed_messages > 0. {
        let solid = y + fixed_messages;
        chrome::fade_mask(ui, 0., 0., ui.w, solid, 6., ui.p.bg);
        ui.hit(0., 0., ui.w, solid, Action::None);
        if let Some(Row::Inbox(view)) = plan.rows.iter().find(|r| matches!(r, Row::Inbox(_))) {
            crate::library_ui::messages_header(ui, view, x, y, w);
        }
    }
    ui.h = window_height;
    None
}

fn modal(ui: &mut Ui<'_>, dialog: &Modal, popup: &mut popup::Popup, layout: &Layout) {
    use crate::script::EditorPlacement;
    let p = ui.p;
    let (w, h) = (ui.w, ui.h);
    ui.hit(0., 0., w, h, run("ui.dismiss"));
    if matches!(dialog, Modal::Update(u) if u.view.as_ref().is_some_and(|v|v.block_dismiss)) {
        // Prevent accidental backdrop taps from cancelling an active APK download.
        ui.hit(0., 0., w, h, Action::None);
    }
    if let Some(EditorPlacement::Comment { sheet }) = layout.editor.as_ref() {
        let Some(d) = ui.discussion else {
            ui.scene.error = Some(anyhow::anyhow!("missing editor resource"));
            return;
        };
        popup.scrim(ui, p.scrim);
        if !sheet {
            popup.group(ui, true, (0., 0.));
        } else {
            let grid_h = if d.grid {
                let last = ui.settings["lastImeHeight"].as_f64().unwrap_or_default() as f32;
                if last > 0. {
                    last
                } else {
                    (h * 0.38).min(320.)
                }
            } else {
                0.
            };
            let sheet_h = 116. + grid_h;
            popup.drawer(ui, [0., (h - sheet_h).max(0.), w, sheet_h], true);
        }
        crate::watch::comment_editor(ui);
        return;
    }
    if let Some(EditorPlacement::Inline {
        placeholder,
        label,
        enabled,
    }) = layout.editor.as_ref()
    {
        popup.scrim(ui, p.scrim);
        let ime = ui.settings["imeHeight"].as_f64().unwrap_or_default() as f32;
        let safe = ui.settings["safeAreaInsetBottom"]
            .as_f64()
            .unwrap_or_default() as f32;
        let sheet_h = 62. + ime.max(safe);
        popup.drawer(ui, [0., (h - sheet_h).max(0.), w, sheet_h], true);
        crate::watch::inline_send_editor(ui, placeholder, label, *enabled);
        return;
    }
    let dialog_window = matches!(
        dialog,
        Modal::Input(..) | Modal::Confirm(..) | Modal::Update(..)
    );
    if dialog_window {
        popup.scrim(ui, p.scrim);
    }
    let origin = match dialog {
        Modal::Menu(_, point) => ui
            .scene
            .menu_anchor
            .or_else(|| {
                if point.0 < 0. || point.1 < 0. {
                    popup.last_anchor()
                } else {
                    None
                }
            })
            .unwrap_or(*point),
        _ => (w - 28., 24.),
    };
    popup.group(ui, dialog_window, origin);
    match dialog {
        Modal::Menu(items, mouse) => {
            crate::menu_ui::render(ui, items, *mouse);
            if let Some(anchor) = ui.scene.menu_anchor {
                popup.set_menu_anchor(anchor);
            } else if let Some(lane) = ui.scene.lanes.get("action.menu")
                && let Ok(st) = ui.engine.style(lane.node)
            {
                let px = match st.inset.left.into_raw().tag() {
                    taffy::CompactLength::LENGTH_TAG => st.inset.left.into_raw().value(),
                    _ => origin.0,
                };
                let py = match st.inset.top.into_raw().tag() {
                    taffy::CompactLength::LENGTH_TAG => st.inset.top.into_raw().value(),
                    _ => origin.1,
                };
                let pw = match st.size.width.into_raw().tag() {
                    taffy::CompactLength::LENGTH_TAG => st.size.width.into_raw().value(),
                    _ => 0.,
                };
                let ph = match st.size.height.into_raw().tag() {
                    taffy::CompactLength::LENGTH_TAG => st.size.height.into_raw().value(),
                    _ => 0.,
                };
                if pw > 0. && ph > 0. {
                    let ax = if origin.0 >= px + pw * 0.5 {
                        px + pw
                    } else {
                        px
                    };
                    let ay = if origin.1 >= py + ph * 0.5 {
                        py + ph
                    } else {
                        py
                    };
                    popup.set_menu_anchor((ax, ay));
                }
            }
        }
        Modal::Confirm(label, _) | Modal::Input(label, _) => {
            let Some(card) = layout.dialog.as_ref() else {
                ui.scene.error = Some(anyhow::anyhow!("missing dialog attachment"));
                return;
            };
            let interactive = popup.closing().is_none();
            let [x, y, width, lines] = card.heading;
            ui.parent = ui.scene.layer(ui.engine, card.content, w, h);
            ui.text(label, x, y, width, 16., true, p.ink, lines as usize);
            if interactive {
                ui.scene.actions.insert(card.card, Action::None);
            }
            if let Some([x, y, width]) = card.input {
                ui.rect(x, y, width, 44., 10., p.soft);
                ui.border(x, y, width, 44., 10., p.strong);
                if interactive {
                    ui.hit(x, y, width, 44., run("ui.focus"));
                }
                ui.field(
                    x + 12.,
                    y,
                    (width - 24.).max(1.),
                    44.,
                    &card.placeholder,
                    15.,
                );
            }
            if interactive {
                for (id, action) in [(card.cancel, "ui.dismiss"), (card.submit, "ui.submit")] {
                    ui.scene.actions.insert(id, run(action));
                    ui.scene.order.push(id);
                }
            }
        }
        Modal::Update(dialog) => {
            render_update_modal(ui, dialog);
        }
        Modal::Drawer(_) => {}
    }
}

fn render_update_modal(ui: &mut Ui<'_>, dialog: &update::UpdateDialog) {
    let p = ui.p;
    let safe = crate::components::window(ui, true);
    let width = 416f32.min((safe.width() - 32.).max(1.));
    let pad = if width < 340. { 18. } else { 24. };
    let inner = (width - pad * 2.).max(1.);
    let Some(view) = dialog.view.as_ref() else {
        return;
    };
    let has_status = view.status.is_some();
    let status_h = view
        .status
        .as_ref()
        .map_or(0., |status| f32::from(status.height));
    let notes_h = ((safe.height() - 230. - status_h).clamp(84., 156.)).max(64.);
    let footer_h = 44.;
    let height = (pad
        + 28.
        + 22.
        + 14.
        + notes_h
        + if has_status { 12. + status_h } else { 0. }
        + 16.
        + footer_h
        + pad)
        .min((safe.height() - 24.).max(220.));
    let x = safe.center_x() - width * 0.5;
    let y = safe.center_y() - height * 0.5;

    ui.rect(x, y, width, height, 28., p.surface);
    ui.border(x, y, width, height, 28., p.line);
    ui.hit(x, y, width, height, Action::None);

    let m = &dialog.manifest;
    let (title, meta) = (&view.title, &view.meta);
    let mut top = y + pad;
    ui.text(title, x + pad, top, inner, 18., true, p.ink, 1);
    top += 28.;
    ui.text(meta, x + pad, top, inner, 13., false, p.muted, 1);
    top += 22. + 14.;

    let notes_text = if m.notes.is_empty() {
        view.fallback.as_str()
    } else {
        m.notes.as_str()
    };
    let avail_notes_h =
        (y + height - pad - footer_h - 16. - if has_status { 12. + status_h } else { 0. } - top)
            .max(48.);
    ui.rect(x + pad, top, inner, avail_notes_h, 12., p.soft);
    ui.scroll("update.notes", x + pad, top, inner, avail_notes_h, |ui| {
        let th = ui.text(
            notes_text,
            12.,
            10.,
            (inner - 24.).max(1.),
            13.,
            false,
            p.ink,
            0,
        );
        th + 20.
    });
    top += avail_notes_h;

    if let Some(status) = &view.status {
        top += 12.;
        match status.kind {
            update::StatusKind::Meter => {
                let (downloaded, total) = &dialog.progress;
                let denom = (*total).max(*downloaded).max(1);
                let frac = (*downloaded as f32 / denom as f32).clamp(0., 1.);
                let pct = (frac * 100.0).round() as u32;
                let progress_label = format!(
                    "{} / {} ({pct}%)",
                    crate::updater::format_bytes(*downloaded),
                    crate::updater::format_bytes(denom)
                );
                let right_w = ui.measure(&progress_label, 12., false).min(inner * 0.65);
                ui.text(
                    &status.text,
                    x + pad,
                    top,
                    (inner - right_w - 8.).max(1.),
                    12.,
                    false,
                    p.muted,
                    1,
                );
                ui.text(
                    &progress_label,
                    x + pad + inner - right_w,
                    top,
                    right_w,
                    12.,
                    false,
                    p.ink,
                    1,
                );
                let bar_y = top + 24.;
                ui.rect(x + pad, bar_y, inner, 6., 3., p.soft);
                let fill_w = (inner * frac).max(if *downloaded > 0 { 6. } else { 0. });
                if fill_w > 0. {
                    ui.rect(x + pad, bar_y, fill_w, 6., 3., p.cta);
                }
            }
            update::StatusKind::Hint | update::StatusKind::Error => {
                let failed = status.kind == update::StatusKind::Error;
                let text = dialog.hint.as_deref().unwrap_or(&status.text);
                ui.text(
                    text,
                    x + pad,
                    top + f32::from(status.offset),
                    inner,
                    13.,
                    false,
                    if failed { p.danger } else { p.muted },
                    2,
                );
            }
        }
    }
    let by = y + height - pad - 40.;
    let primary_label = view.primary.as_deref();
    let cancel_label = view.secondary.as_str();
    let cancel_w = (ui.measure(cancel_label, 14., true) + 32.).clamp(72., 96.);
    let primary_w = primary_label
        .map(|l| (ui.measure(l, 14., true) + 36.).clamp(88., 116.))
        .unwrap_or(0.);

    if let Some(link_label) = view.browser.as_deref() {
        let link_w = ui.measure(link_label, 13., false) + 12.;
        let max_link_w = inner - cancel_w - if primary_w > 0. { primary_w + 8. } else { 0. } - 8.;
        if max_link_w >= link_w {
            ui.center(link_label, x + pad, by, link_w, 40., 13., false, p.muted);
            ui.hit(
                x + pad,
                by - 2.,
                link_w.max(44.),
                44.,
                run("ui.update.browser"),
            );
        }
    }

    if let Some(label) = primary_label {
        let px = x + pad + inner - primary_w;
        let cx = px - 8. - cancel_w;
        crate::components::pill(ui, Rect::from_xywh(cx, by, cancel_w, 40.), p.soft, None);
        ui.center(cancel_label, cx, by, cancel_w, 40., 14., true, p.ink);
        ui.hit(cx, by - 2., cancel_w, 44., run("ui.update.cancel"));

        crate::components::pill(ui, Rect::from_xywh(px, by, primary_w, 40.), p.cta, None);
        ui.center(label, px, by, primary_w, 40., 14., true, p.on_cta);
        ui.hit(px, by - 2., primary_w, 44., run("ui.update.start"));
    } else {
        let cx = x + pad + inner - cancel_w;
        crate::components::pill(ui, Rect::from_xywh(cx, by, cancel_w, 40.), p.soft, None);
        ui.center(cancel_label, cx, by, cancel_w, 40., 14., true, p.ink);
        ui.hit(cx, by - 2., cancel_w, 44., run("ui.update.cancel"));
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
/// Content signature for [`Stage`] picture deduplication so paused/idle frames
/// never re-record or falsely invalidate `video_node` on unrelated UI updates.
#[derive(PartialEq)]
pub(super) struct StageSignature {
    node: NodeId,
    viewport: [u32; 2],
    size: [u32; 2],
    radius: u32,
    moving: Option<[u32; 4]>,
    video_ready: bool,
    frame_id: Option<u32>,
    poster_id: Option<u32>,
    aspect: String,
    mirror: bool,
    color_matrix: Option<[u32; 20]>,
    bars_alpha_q: u16,
    subtitle: String,
    danmaku_size: u32,
    danmaku: Vec<(String, u32, u32, u32)>,
    overlays: Vec<Value>,
    live_paused_overlay: bool,
    reduced: bool,
}

/// Frame content changes at video cadence. The node and its hit geometry
/// stay mounted. The shell explicitly requests a replay for new content.
#[derive(Clone, Default)]
pub(super) struct Stage(pub(super) std::rc::Rc<std::cell::RefCell<Option<sk::Picture>>>);
impl NativeDraw for Stage {
    fn draw(&self, canvas: &sk::Canvas) {
        if let Some(pic) = self.0.borrow().as_ref() {
            canvas.draw_picture(pic, None, None);
        }
    }
}
fn stage_picture(
    app: &App,
    w: f32,
    h: f32,
    radius: f32,
    moving: Option<[f32; 4]>,
) -> Result<sk::Picture> {
    let _scope = lim_ui_core::profile::scope("Playback");
    let mut recorder = sk::PictureRecorder::new();
    // The flying stage node spans the viewport. Record its translation here
    // so every animation sample only needs one picture and one replay.
    let bounds = if moving.is_some() {
        Rect::from_wh(app.w, app.h)
    } else {
        Rect::from_wh(w, h)
    };
    let c = recorder.begin_recording(bounds, false);
    c.save();
    if let Some([x, y, _, _]) = moving {
        c.translate((x, y));
    }
    c.clip_rrect(
        sk::RRect::new_rect_xy(Rect::from_wh(w, h), radius, radius),
        sk::ClipOp::Intersect,
        true,
    );
    let status = &app.player.status;
    if status.video_ready
        && let Some(frame) = &app.media.frame
    {
        c.draw_rect(Rect::from_wh(w, h), &fill(sk::Color::BLACK));
        let mut dst = crop(w, h, frame, true);
        match s(&app.tray_view["aspectRatio"]) {
            "fill" => dst = crop(w, h, frame, false),
            "16:9" | "4:3" => {
                let ratio = if app.tray_view["aspectRatio"] == "16:9" {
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
        if app.tray_view["mirrorHorizontal"] == true {
            c.translate((w, 0.));
            c.scale((-1., 1.));
        }
        let mut paint = fill(sk::Color::WHITE);
        if let Some(mut matrix) = app.media.color_matrix {
            // Android ColorMatrix stores translation terms (5th column) in [0, 255];
            // Skia matrix_row_major expects normalized [0, 1] offsets.
            matrix[4] /= 255.0;
            matrix[9] /= 255.0;
            matrix[14] /= 255.0;
            matrix[19] /= 255.0;
            paint.set_color_filter(sk::color_filters::matrix_row_major(&matrix, None));
        }
        c.draw_image_rect_with_sampling_options(
            frame,
            None,
            dst,
            sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
            &paint,
        );
        c.restore();
    } else if let Some(image) = &app.media.poster {
        c.draw_rect(Rect::from_wh(w, h), &fill(sk::Color::BLACK));
        blit(c, image, crop(w, h, image, true), 1.);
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
    for overlay in app.controllers.overlays(app.media.controller_epoch, pos) {
        let text = s(&overlay["text"]);
        let color = overlay["color"].as_u64().unwrap_or(0xffffffff) as u32;
        let at = |key: &str, default: f32| {
            overlay[key]
                .as_f64()
                .map(|f| f as f32)
                .unwrap_or(default)
                .clamp(0., 1.)
        };
        let width = (w * 0.92).ceil();
        let mut row = paragraph(
            fonts,
            text,
            (w / 45.).clamp(14., 24.),
            true,
            sk::Color::from(color),
            3,
            true,
        );
        if let Ok(pic) = row.layout_and_record(width) {
            let height = row.paragraph().height();
            let size = (row.paragraph().longest_line() + 14.).min(w);
            let x = (at("x", 0.5) * w).clamp(size / 2., (w - size / 2.).max(size / 2.));
            let y = (at("y", 0.72) * h - height / 2.).clamp(0., (h - height).max(0.));
            if overlay["kind"] != "danmaku" {
                c.draw_round_rect(
                    Rect::from_xywh(x - size / 2., y - 2., size, height + 4.),
                    4.,
                    4.,
                    &fill(sk::Color::from(0x99000000)),
                );
            }
            c.draw_picture(pic, Some(&sk::Matrix::translate((x - width / 2., y))), None);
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
            let low = h * 0.06;
            let high = (h * 0.22).clamp(42., 90.);
            let lift = low + (high - low) * app.overlays.bars_alpha_value();
            let y = (h - text_h - lift).max(0.);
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
        // page_viewport excludes occluded covers for hit/anchor selection.
        // An outgoing page must include its fixed header and safe-area mask.
        c.scale((1. / self.dpr, 1. / self.dpr));
        // An idle Ganesh pass may already have frozen the exact physical
        // pixels. Reuse those pixels for every exit frame. A shared cover
        // consumes its own snapshot (with the old poster removed) earlier.
        let result = if let Some((mut page, _)) = self.prepared_page.take() {
            c.draw_image(page.image_snapshot(), (0., 0.), None);
            Ok(())
        } else {
            self.scene.capture_page_offscreen(
                engine,
                c,
                self.retained
                    .map_or_else(|| Palette::new(self.system_dark).bg, |v| v.0.bg),
            )
        };
        c.restore();
        if result.is_ok() {
            self.outgoing = recorder.finish_recording_as_picture(None)
        }
    }

    pub(super) fn prepare_scene(
        &mut self,
        engine: &mut UiEngine,
        check_bounds: bool,
    ) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("PrepareScene");
        // Scroll offsets and decoded image/video slots already drive LIM.
        // Reusing the mounted tree also avoids reserializing large DTOs for
        // QuickJS when none of the shell signals have changed.
        // Network replies and Media3 readiness can change the watch model
        // several times within the 320 ms morph. Keep decoding immediately,
        // then present the newest model in one rebuild at the endpoint.
        let keep_cover = matches!((&self.media.transition, &self.animation),
            (Some(Transition::Cover { start, .. }), Some(a)) if a.start == *start && a.motion.image.is_some())
            && self.pointer.is_none()
            && self.modal.is_none()
            && !self.reduced
            && self.offsets.is_none()
            && !self.scene.needs_window();
        if keep_cover && self.in_stage() {
            self.media.rect = self.media.stage;
            // Media readiness need not remount the watch page. Hand off
            // through the existing overlay only when a texture can be drawn.
            if let Some(a) = &mut self.animation
                && a.motion.kind == "cover-in"
            {
                a.state["transition"]["toLive"] = (self.player.status.video_ready
                    && !self.player.status.paused
                    && self.media.frame.is_some())
                .into();
            }
        }
        if (!self.rebuild || keep_cover)
            && let Some((palette, top)) = self.retained
        {
            if let Some(animation) = &mut self.animation {
                animation.advance(engine, &mut self.scene)?;
                if let Some(frame) = animation.motion.fullscreen_frame() {
                    self.media.rect = Some(frame.rect);
                }
                return self.sync_slots(engine, palette, top);
            }
            if !self.scene.script.animating()
                && (self.previous.is_none() || self.search_flight.is_some())
                && self.media.transition.is_none()
            {
                return self.sync_slots(engine, palette, top);
            }
        }
        let (w, h) = (self.w, self.h);
        let physical_size = self.physical_size();
        let full = self.fullscreen() || self.pip;
        self.popup
            .sync(self.modal.as_ref(), self.menu_id, self.reduced);
        let drawer = social_ui::is_drawer(&self.screen.route);
        let mut settings = self.settings.clone();
        if self.override_dark {
            settings["themeMode"] = json!("dark");
        }
        let [st, sr, sb, sl] = self.safe;
        let search_ime_height = if self.modal.is_some() {
            0.
        } else if self.platform.uses_native_editor()
            && self.screen.route.name == "search"
            && s(&self.screen.route.params["query"]).is_empty()
            && self.editor.active
            && self.search_flight.is_some()
            && self.keyboard.last > 0.
        {
            // Keep the opening search bar aimed at the known soft-keyboard
            // resting height throughout flight so it never jumps in two stages
            // when Android's WindowInsetsAnimation kicks in ~100 ms later.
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
        let backing_index = if drawer {
            self.retained_pages
                .values()
                .rposition(|screen| !social_ui::is_drawer(&screen.route))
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
                    .map(
                        |p| json!({"name":p["name"],"version":p["version"],"enabled":p["enabled"]}),
                    )
                    .collect(),
            );
            settings["updateChecking"] = json!(self.updater.checking());
            settings["buildInfo"] = self.build_info.to_json();
        }
        let mut route = self.search_projection(current.projection());
        if self.tray_view.is_object() {
            merge(&mut route.params, self.tray_view.clone());
        }
        let active_drawer = drawer.then(|| self.screen.projection());
        let parent_routes: Vec<_> = if drawer {
            self.retained_pages
                .values()
                .skip(backing_index.map_or(0, |i| i + 1))
                .map(Screen::projection)
                .collect()
        } else {
            vec![]
        };
        let leaving_route = self.leaving_dialog.as_ref().map(Screen::projection);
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
                data["danmakuEnabled"] = self.live_chat.enabled().into()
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
                data["authorName"] = author.into()
            }
            if matches!(
                self.modal.as_ref().or(self.popup.closing()),
                Some(Modal::Drawer(_))
            ) {
                let meta = &current.page.extra;
                let names = self
                    .extensions
                    .active_nodes()
                    .iter()
                    .map(|node| {
                        self.extensions
                            .items()
                            .iter()
                            .find(|i| i["id"] == node["pluginId"])
                            .map(|i| s(&i["name"]))
                            .unwrap_or_else(|| s(&node["pluginId"]))
                    })
                    .collect::<Vec<_>>();
                merge(
                    &mut data,
                    json!({
                        "detail": meta["detail"],
                        "partId": meta["partId"],
                        "videoId": meta["videoId"],
                        "audioScenes": self.media.scenes,
                        "activeNodes": self.extensions.active_nodes(),
                        "streamInfo": self.player.status.stream_info,
                        "activePluginNames": names,
                        "pluginsBypassed": !self.media.bypassed.is_empty(),
                        "danmakuCount": meta["detail"]["danmakuCount"],
                        "audioFocusMode": self.player.status.audio_only,
                        "fullscreen": full,
                        "sidebar": self.modal.as_ref().or(self.popup.closing()).is_some_and(|m| m.split(full, w, self.player.status.live)),
                        "sleepMode": self.media.stop_at
                    }),
                );
                if let Some(Action::Play {
                    video_id, part_id, ..
                }) = &self.media.current
                {
                    data["videoId"] = json!(video_id);
                    data["partId"] = json!(part_id);
                }
                if matches!(
                    self.modal.as_ref().or(self.popup.closing()),
                    Some(Modal::Drawer(section)) if section == "download"
                ) {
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
        if !full && frame.inset {
            top += st
        }
        let mini = (playing || dormant.is_some())
            && !in_stage
            && frame.mini
            && self.playback_policy.mini
            && !full;
        let primary = chrome::primary(&route);
        let from_primary = self
            .previous
            .as_ref()
            .is_some_and(|(from, _)| chrome::primary(from));
        let dock = self.navigation.dock(w, h, self.safe, primary);
        let reserve = if primary && dock.phone { 92. } else { 0. };
        let mini_h = if mini { 84. } else { 0. };
        let prompt = self.modal.as_ref().or(self.popup.closing());
        let prompt = match prompt {
            Some(Modal::Confirm(..)) => Some((false,"")),
            Some(Modal::Input(_,action)) => Some((true, match action {
                Action::Run(method, _) => *method,
                _ => "",
            })),
            _ => None,
        }.map(|(edit,method)|{
            let bounds=crate::components::available(Rect::new(sl,st,(w-sr).max(sl+1.),h),sb,self.keyboard.height);
            json!({"edit":edit, "method":method,
              "hasInput":!self.editor.text.trim().is_empty(),
              "composer":self.discussion.composer.is_some()||self.discussion.closing.is_some(),
              "closing":self.modal.is_none(),"left":bounds.left,"top":bounds.top,"right":bounds.right,"bottom":bounds.bottom})
        });
        let mut sheets = Vec::new();
        let mut retain = |screen: &Screen, phase: &str| {
            let mid = screen.route.params["mid"]
                .as_u64()
                .or_else(|| s(&screen.route.params["mid"]).parse().ok())
                .unwrap_or_default();
            let user = &self.auth["user"]["id"];
            let own = mid != 0 && Some(mid) == user.as_u64().or_else(|| s(user).parse().ok());
            sheets.push(json!({"id":screen.page.projection.0.to_string(),"widget":social_ui::sheet_widget(&screen.route),"own":own,"phase":phase}));
        };
        if drawer {
            for parent in self
                .retained_pages
                .values()
                .skip(backing_index.map_or(0, |i| i + 1))
            {
                retain(parent, "parent");
            }
            retain(
                &self.screen,
                if self.previous.is_some() && self.leaving_dialog.is_none() {
                    "enter"
                } else {
                    "current"
                },
            );
        }
        if let Some(screen) = &self.leaving_dialog {
            retain(screen, "leave");
        }
        let mut state = json!({
            "sheets":sheets,
            "prompt":prompt,
            "retainingBanner":self.scene.session_banner_visible(),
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
        // Fullscreen entry already knows both endpoints. Shrinking needs
        // the live layout, so it still supplies its destination in pass two.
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
            // The search glass samples the composited page. An extra page
            // opacity layer isolates its backdrop in a transparent surface.
            let crossfade = self.media.transition.is_none()
                && self.outgoing.is_some()
                && !drawer
                && self.search_flight.is_none();
            state["transition"] = json!({
                "kind": if crossfade { "page" } else { "none" },
                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
            })
        } else {
            // Same-view filter edits, reduced motion and interrupted navigation
            // are final states. Never let the shell start another automatic flight.
            state["transition"] = json!({"kind": "none", "elapsedMs": 0})
        }
        let scene = &mut self.scene;
        // Save the outgoing geometry and release native children before a
        // reactive scope can unmount its attachment. Sampling-only frames
        // reuse the committed tree and keep their native children.
        let offsets = if self.rebuild {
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
            self.images.retain_for_remount(engine, scene);
            scene.begin_update(engine, self.generation)?;
            if full {
                scene.release_widgets(engine)?;
            }
            self.search_bg_node = None;
            self.outgoing_node = None;
            self.pending_search_soften = None;
            self.pending_freeze_outgoing = None;
            self.pending_composite = None;
            self.search_bg_draw.set(None);
            self.outgoing_draw.set(None);
            scene.reduced = self.reduced;
            if full {
                scene.watch.remember(&offsets);
            }
            Some(offsets)
        } else {
            None
        };
        let layout = scene
            .script
            .update(engine, scene.viewport, scene.root, &state)?;
        self.popup.slots = layout.dialog.as_ref().map(|d| (d.transform, d.opacity));
        let p = Palette::new(layout.dark);
        if let Some(mut offsets) = offsets {
            scene.show_field = self.platform.uses_native_editor()
                && !drawer
                && self.modal.is_none()
                && (self.previous.is_none() || self.editor.active);
            scene.search_plate.origin = self.search_flight.as_ref().map(|f| f.current);
            let parent = layout.body;
            let fonts = scene.fonts.clone();
            let editor = &self.editor;
            let mut ui = Ui {
                window: None,
                images: &self.images,
                mouse: (!self.coarse && self.modal.is_none()).then_some(self.mouse),
                engine,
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
                following: Some(&self.following),
                discussion: Some(&self.discussion),
                loading: self.loading && backing.is_none(),
                pending: self.mutation.is_some() && self.optimistic.is_none(),
                appending: self.appending,
                draft: &editor.text,
                position_ms: self.player.status.position_ms,
                editing: editor.active && self.modal.is_none(),
                preedit: &editor.preedit,
                select_all: editor.all,
                cursor: editor.cursor,
            };
            let mut page = std::borrow::Cow::Borrowed(current.page.as_ref());
            // Fullscreen has no watch body. Avoid cloning the page and
            // building queue and track DTOs for invisible content.
            let ime = settings["searchImeHeight"].as_f64().unwrap_or_default() as f32;
            let queue = self.queue.reading();
            let video = if !full && matches!(route.name, "detail" | "player") {
                crate::watch::video_input(&ui, &page, in_stage, queue)
            } else {
                Value::Null
            };
            let me = (route.name == "me").then(|| {
                let mut store = ui.scene.script.media_images().borrow_mut();
                me_facts(ui.auth, &page, &mut store)
            });
            let view = json!({
                "loading":ui.loading,"forceDark":self.override_dark,
                "video":video,"safeLeft":sl,"safeRight":sr,"generation":self.generation.to_string(),"failed":self.error.is_some()&&self.retry.is_some(),
                "viewportHeight":if ime>0.{(h-ime.max(sb)).max(1.)}else{h},"h":h,
                "route":route.name,"params":{"roomId":route.params["roomId"],"extension":route.params["extension"],
                    "section":route.params["section"],"tab":route.params["tab"],"pick":!s(&route.params["pick"]).is_empty(),"readOnly":route.params["readOnly"]==true,"subscribed":route.params["subscribed"]==true,
                    "standalone":route.params["standalone"],"searchResults":!s(&route.params["query"]).trim().is_empty()},
                "w":w,"snapshot":{
                    "bar":chrome::metrics(w,h,&route,&settings).0>0.,"frame":{"x":layout.x,"y":layout.y,"width":layout.w,"height":layout.h,"top":st,"bottom":bottom+mini_h+reserve+sb},
                    "me":me,
                    "extension":(route.name=="plugin").then(||self.extensions.package_facts(s(&route.params["id"]),playing&&!self.player.status.paused&&!self.player.status.ended)),
                    "catalog":(route.name=="plugins"||route.name=="plugin").then(||self.extensions.catalog_facts(playing&&!self.player.status.ended)),
                    "feed":matches!(route.name,"home"|"ranking").then(||crate::catalog::feed_input(&route,&settings)),
                    "community":social_ui::facts(&ui,&page),
                    "stage":crate::watch::stage_facts(&ui),"attached":in_stage,
                    "search":crate::search_ui::facts(&ui,&page),
                    "library":crate::library_ui::facts(&ui,&page),
                    "login":crate::settings_ui::login_facts(&ui,&page),"account":crate::settings_ui::account_facts(&ui,&page),"pluginId":!s(&route.params["id"]).is_empty(),
                    "empty":!page.has_projection() && page.failure.is_none() && !page.extra["recent"].as_array().is_some_and(|a|!a.is_empty()),
                    "hasGrid":!page.cards().is_empty(),
                    "next":page.next.is_some(),"pending":ui.loading,
                    "authenticated":ui.auth["status"]=="authenticated",
                    "userId":writes::decimal(&ui.auth["user"]["id"])
                }
            });
            if ui
                .scene
                .composition
                .peek()
                .and_then(|old| old.media.as_deref())
                .is_some_and(crate::watch::refresh_deadline)
            {
                ui.scene.composition.invalidate();
            }
            let plan = ui.scene.composition.read(view, |input| {
                crate::watch::present(&ui.scene.script, ui.engine, input)
            })?;
            // Do not allocate cues, chapter rows or lyric edit actions when
            // the active reading tab has no mounted caption lane.
            let mut controls = (in_stage && !full && plan.outlets.contains_key("subtitles"))
                .then(|| self.tracks.view());
            ui.parent = ui.scene.layer(ui.engine, plan.backdrop, w, h);
            if route.name == "plugin" {
                let page = page.to_mut();
                page.extra["activeNodes"] = json!(self.extensions.active_nodes());
                page.extra["hasSource"] = playing.into();
            }
            if route.name == "settings" && page.extra["diagnostics"].is_object() {
                // Do not put service state or the author's task results in diagnostics.
                page.to_mut().extra["diagnostics"]["plugins"] = Value::Array(
                    self.extensions
                        .items()
                        .iter()
                        .map(|item| json!({"name":item["name"],"version":item["version"],"enabled":item["enabled"]}))
                        .collect(),
                );
            }
            let error = self.error.as_deref().zip(self.retry.clone());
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
                |ui: &mut Ui<'_>,
                 background: &sk::Picture,
                 ready: bool,
                 search_bg_draw: &PictureHandle,
                 search_bg_node: &mut Option<NodeId>,
                 pending_search_soften: &mut Option<PendingSearchSoften>| {
                    let bg_node = ui.scene.add(
                        ui.engine,
                        ui.parent,
                        Rect::from_wh(w, h),
                        VisualSpec {
                            hit: HitMode::IgnoreSubtree,
                            layer: Some(SaveLayerSpec {
                                opacity: Prop::Slot(ui.scene.search_bg_alpha),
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
                            bg: p.bg,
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
                // Paint the frozen sharp source page directly beneath the
                // fading blurred backdrop so opening search crossfades cleanly
                // from sharp Home -> frosted blur instead of flashing empty bg.
                ui.scene.add(
                    ui.engine,
                    ui.parent,
                    Rect::from_wh(w, h),
                    VisualSpec {
                        hit: HitMode::IgnoreSubtree,
                        content: vec![DrawOp::Picture {
                            picture: lim_ui_core::Reactive::Static(sharp.clone()),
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
                    &mut ui,
                    background,
                    *ready,
                    &self.search_bg_draw,
                    &mut self.search_bg_node,
                    &mut self.pending_search_soften,
                );
            }
            let slot = if full {
                Some([0., 0., w, h])
            } else if drawer && backing.is_none() {
                None
            } else {
                mount_content(
                    &mut ui,
                    &layout,
                    &page,
                    controls.as_ref(),
                    queue,
                    &plan,
                    bottom + mini_h + reserve + sb,
                    if drawer { None } else { error },
                    &mut self.extensions,
                    self.dpr,
                    playing && !self.player.status.paused && !self.player.status.ended,
                )
            };
            ui.scene.finish_widgets(ui.engine)?;
            ui.parent = ui.scene.layer(ui.engine, plan.foreground, w, h);
            // When exiting idle search back to a primary tab, fade out the
            // blurred backdrop smoothly over the returning primary page and
            // underneath the floating chrome/search bar.
            if route.name != "search"
                && self.previous.is_some()
                && let Some((background, ready)) = &self.leaving_search_bg
            {
                mount_search_bg(
                    &mut ui,
                    background,
                    *ready,
                    &self.search_bg_draw,
                    &mut self.search_bg_node,
                    &mut self.pending_search_soften,
                );
                if let Some(leaving) = &self.leaving_search_overlay {
                    crate::search_ui::render_leaving_idle(
                        &mut ui,
                        &leaving.page,
                        leaving.rect,
                        &leaving.parts,
                    );
                }
            }
            if route.name == "search" {
                let scroll = ui
                    .scene
                    .lanes
                    .get("page")
                    .map_or(0., |l| l.state.offset()[1]);
                ui.scene.search_rect = ui.scene.search_rect.map(|r| r.with_offset((0., -scroll)));
            }
            let stage = slot;
            if !in_stage {
                self.overlays.clear_pause();
            }
            self.overlays
                .sync(in_stage && self.media.visible, mini, self.reduced);
            let mut motion = layout.motion.clone();
            let mut composite_handle: Option<super::cover::CompositeDraw> = None;
            let mut decor = None;
            let mut pending_composite: Option<(sk::Picture, CoverAnchor, Option<sk::Image>)> = None;
            let mut fallback = false;
            let mut live_source = None;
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
                                decor: card_decor,
                            } => {
                                decor = card_decor.clone();
                                (*scale, snapshot.clone(), false, None)
                            }
                            CoverSource::Stage { live, resume } => {
                                (1., None, *live, resume.as_ref())
                            }
                        };
                        let bar_h = chrome::metrics(w, h, &route, &settings).0;
                        let to = if reverse {
                            ui.engine.spatial_snapshot(ui.scene.viewport)?;
                            ui.scene
                                .visible_media(
                                    ui.engine,
                                    key,
                                    Rect::new(0., if bar_h > 0. { top } else { 0. }, w, h - bottom),
                                )
                                .map(|hit| {
                                    decor = hit.decor;
                                    hit.anchor
                                })
                        } else {
                            slot.map(CoverAnchor::stage)
                        };
                        fallback = to.is_none();
                        if reverse
                            && let Some(target) = to
                            && let Some(cache) = &self.return_page
                            && cache.background == p.bg
                            && cache.anchor == target
                            && cache.page.ptr_eq(&std::rc::Rc::downgrade(&current.page))
                            && self.pointer.is_none()
                            && !current.stale
                            && !ui.scene.needs_window()
                        {
                            let _scope = lim_ui_core::profile::scope("ReturnTexture");
                            // Keep the complete hit tree, but let the renderer skip
                            // its pixels. The mini bar, chrome and poster stay live.
                            ui.engine.set_visual(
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
                            ui.scene.finish_widgets(ui.engine)?;
                            ui.parent = ui.scene.layer(ui.engine, plan.foreground, w, h);
                            ui.paint(0., 0., w, h, |canvas| {
                                canvas.clip_rect(
                                    Rect::new(0., if bar_h > 0. { top } else { 0. }, w, h - bottom),
                                    sk::ClipOp::Intersect,
                                    false,
                                );
                                canvas.scale((1. / self.dpr, 1. / self.dpr));
                                canvas.draw_image(&cache.image, (0., 0.), None);
                            });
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
                            && !self.overlays.mini_visible()
                            && w > 750.
                            && self.modal.is_none()
                            && !drawer
                            && self.toast.is_none()
                            && i64::from(pw) * i64::from(ph) <= super::cover::MAX_PIXELS
                            && let Some(pic) = self.outgoing.as_ref()
                        {
                            composite_handle = Some(super::cover::CompositeDraw::default());
                            pending_composite = Some((pic.clone(), *from, snapshot));
                            state["compositeCover"] = true.into();
                        }
                        if fallback {
                            // Resolve the destination once. If it has scrolled away,
                            // do not allocate either surface or run a 320 ms timer.
                            clock = self.previous.as_ref().map(|(_, at)| *at);
                            json!({
                                "kind": if self.outgoing.is_some() { "page" } else { "none" },
                                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.
                            })
                        } else {
                            json!({
                                "kind": if reverse { "cover-out" } else { "cover-in" },
                                "key": key,
                                "fromLive": from_live,
                                "toLive": live_target,
                                "elapsedMs": crate::motion::elapsed(start).as_secs_f64() * 1000.,
                                "from": xywh(from.rect),
                                "fromScale": scale,
                                "fromRadius": from.radius,
                                "to": to.map(|a| xywh(a.rect)),
                                "toRadius": to.map(|a| a.radius),
                                "resume": resume,
                                "image": [img.width(), img.height()]
                            })
                        }
                    }
                };
                state["transition"] = event;
                motion = ui
                    .scene
                    .script
                    .update(ui.engine, ui.scene.viewport, ui.scene.root, &state)?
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
                    bg: p.bg,
                    snapshot,
                    physical_size,
                    motion: motion.clone(),
                    handle: handle.clone(),
                });
            }
            self.animation = clock.map(|start| Animation {
                decor,
                state,
                start,
                motion: motion.clone(),
                composite: composite_handle.clone(),
            });
            if !flat
                && motion.outgoing_alpha > 0.
                && let Some(pic) = &self.outgoing
            {
                ui.parent = ui.scene.layer(ui.engine, layout.outgoing, w, h);
                self.outgoing_draw
                    .set(Some(OutgoingVisual::Picture(pic.clone())));
                let out_node = ui.scene.add(
                    ui.engine,
                    ui.parent,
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
            self.media.video_node = None;
            self.media.stage_sig = None;
            self.media.rect = live_source;
            ui.parent = ui.scene.layer(ui.engine, layout.chrome, w, h);
            self.navigation.sync(
                &mut ui,
                layout.chrome,
                self.previous.as_ref().map(|v| &v.0),
                self.inbox.counts["total"].as_u64().unwrap_or(0),
                full,
            )?;
            let rail = if flat && (primary || from_primary) {
                self.navigation.snapshot()
            } else {
                None
            };
            if !full && !flat {
                chrome::bind_session(&mut ui, layout.banner);
            }
            ui.parent = ui.scene.layer(ui.engine, layout.underlay, w, h);
            let split = self
                .modal
                .as_ref()
                .or(self.popup.closing())
                .is_some_and(|m| m.split(full, w, self.player.status.live));
            if let Some(stage) = stage.filter(|_| in_stage) {
                let flight = motion.fullscreen_frame();
                let rect = flight.map_or(stage, |frame| frame.rect);
                let [x, y, rw, rh] = rect;
                if full {
                    ui.rect(0., 0., w, h, 0., sk::Color::BLACK)
                }
                if rw > 0. && rh > 0. {
                    self.media.rect = Some(rect);
                    // Avoid flashing a static stage layer beneath a moving cover.
                    if motion.image.is_none() {
                        let bounds = if flight.is_some() {
                            Rect::from_wh(w, h)
                        } else {
                            Rect::from_xywh(x, y, rw, rh)
                        };
                        let node = ui.scene.add(
                            ui.engine,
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
                        self.overlays.controls(
                            &mut ui,
                            stage,
                            flight.is_some(),
                            &self.player.status,
                            &self.media.title,
                            full,
                            self.media.visible,
                        );
                    }
                }
            } else if mini {
                let rect = dock.mini;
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
            // Every sheet has a dedicated LIM parent. Ancestors and the
            // outgoing layer remain painted without registering input.
            if drawer {
                let parent_start = backing_index.map_or(0, |i| i + 1);
                for (idx, ancestor) in self.retained_pages.values().skip(parent_start).enumerate() {
                    let sheet = &layout.sheets[idx];
                    ui.parent = ui.scene.layer(ui.engine, sheet.node, w, h);
                    let saved_route = ui.route;
                    let saved_loading = ui.loading;
                    ui.route = &parent_routes[idx];
                    ui.loading = false;
                    for (&id, &pos) in &ancestor.offsets {
                        ui.offsets.entry(id).or_insert(pos);
                    }
                    let saved_order = std::mem::take(&mut ui.scene.order);
                    crate::controls::layer(&mut ui, None, None, false, |ui| {
                        social_ui::sheet_widget_content(ui, &ancestor.page, sheet, false);
                    });
                    ui.scene.order = saved_order;
                    ui.route = saved_route;
                    ui.loading = saved_loading;
                }
                let active = &layout.sheets[parent_routes.len()];
                ui.parent = ui.scene.layer(ui.engine, active.node, w, h);
                ui.route = active_drawer.as_ref().unwrap_or(&self.screen.route);
                ui.loading = self.loading;
                if self.previous.is_some() && self.leaving_dialog.is_none() {
                    self.dialog_motion
                        .draw_entering(&mut ui, &self.screen.page, active);
                } else {
                    social_ui::sheet_widget_content(&mut ui, &self.screen.page, active, false);
                }
            }
            if let Some(leaving) = &self.leaving_dialog {
                let sheet = layout
                    .sheets
                    .last()
                    .ok_or_else(|| anyhow::anyhow!("missing outgoing sheet"))?;
                ui.parent = ui.scene.layer(ui.engine, sheet.node, w, h);
                let route = ui.route;
                let loading = ui.loading;
                ui.route = leaving_route.as_ref().unwrap_or(&leaving.route);
                ui.loading = false;
                for (&id, &pos) in &leaving.offsets {
                    ui.offsets.entry(id).or_insert(pos);
                }
                self.dialog_motion
                    .draw_leaving(&mut ui, &leaving.page, sheet);
                ui.route = route;
                ui.loading = loading;
            }
            ui.parent = ui.scene.layer(ui.engine, layout.overlay, w, h);
            let notice_active = self.notice.is_some();
            if let Some(notice) = self.notice.as_ref().or(self.closing_notice.as_ref())
                && self.modal.is_none()
                && (notice_active || ui.scene.notice_visible())
            {
                let (notice_shift, notice_alpha) = (ui.scene.notice_shift, ui.scene.notice_alpha);
                crate::controls::layer(
                    &mut ui,
                    Some(notice_shift),
                    Some(notice_alpha),
                    notice_active,
                    |ui| {
                        let bw = ui.measure(notice.label, 12., true) + 22.4;
                        let width = (ui.measure(&notice.text, 13., false) + bw + 36.).min(w - 32.);
                        let height = if self.coarse { 56. } else { 42. };
                        let left = (w - width) / 2.;
                        let y = (h - bottom - mini_h - reserve - sb - height - 16.).max(top);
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
                    },
                );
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
                        controls.get_or_insert_with(|| self.tracks.view()),
                        &self.queue.panel(),
                        if split {
                            [0., 0., w, h]
                        } else {
                            self.media.rect.unwrap_or([0., 0., w, h])
                        },
                        &mut self.popup,
                        &mut self.extensions,
                        self.dpr,
                    );
                } else {
                    ui.editing = editor.active && matches!(self.modal, Some(Modal::Input(..)));
                    ui.scene.show_field = self.platform.uses_native_editor()
                        && matches!(self.modal, Some(Modal::Input(..)));
                    modal(&mut ui, dialog, &mut self.popup, &layout)
                }
            }
            if self.modal.is_some()
                && !split
                && let Some(idx) = ui.scene.order.iter().position(|node| {
                    matches!(
                        ui.scene.actions.get(node),
                        Some(Action::Run("ui.dismiss", _))
                    )
                })
            {
                ui.scene.order.drain(..idx);
            }
            // Mount the 6 retained overlay nodes (composite, cover poster, rail
            // snapshot, focus ring, hover "more", pull indicator) inside UiEngine
            // so 100% of pixels go through the standard 3-phase FramePump.
            let has_poster = matches!(self.media.transition, Some(Transition::Cover { .. }));
            ui.scene.mount_overlays(
                ui.engine,
                crate::scene::OverlayMount {
                    parent: layout.overlay,
                    w,
                    h,
                    composite: composite_handle.map(|c| Box::new(c) as Box<dyn NativeDraw>),
                    has_poster,
                    rail,
                },
            );
            // A filter or deletion can shorten a list while scrolled to its
            // previous end. Bounds are known only after measuring the rows.
            // Remount at the clamped offset before presenting the first frame.
            if check_bounds && self.scene.needs_window() {
                self.rebuild = true;
                return self.prepare_scene(engine, false);
            }
            self.rebuild = false;
            self.scan = true;
        }
        self.retained = Some((p, top));
        self.sync_slots(engine, p, top)
    }

    fn update_stage_picture(&mut self, engine: &mut UiEngine) -> Result<()> {
        #[cfg(not(target_os = "android"))]
        if self.media.rect.is_some()
            && let Some(frame) = &self.player.frame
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
        let (Some(id), Some([_, _, rw, rh])) = (self.media.video_node, self.media.rect) else {
            return Ok(());
        };
        if self.media.frame.is_none()
            && self.media.poster.is_none()
            && !self.media.cover.is_empty()
            && let Some(img) = self.images.request(&self.media.cover, false)
        {
            self.media.poster = Some(img);
        }
        let flight = self
            .animation
            .as_ref()
            .and_then(|a| a.motion.fullscreen_frame());
        let radius = flight.map_or(0., |frame| frame.radius);
        let moving = flight.map(|frame| frame.rect);
        let status = &self.player.status;
        let live_moving = status.live
            && !status.paused
            && self.scene.preferences.comments
            && self.live_chat.is_enabled();
        let sig = (!live_moving).then(|| {
            let pos = status.position_ms;
            let subtitle = self.tracks.subtitle(pos);
            let bars_alpha_q = if subtitle.is_empty() {
                0
            } else {
                (self.overlays.bars_alpha_value() * 1000.).round() as u16
            };
            let danmaku = self
                .tracks
                .danmaku(pos)
                .into_iter()
                .map(|(text, x, y, argb)| (text, x.to_bits(), y.to_bits(), argb))
                .collect();
            StageSignature {
                node: id,
                viewport: if moving.is_some() {
                    [self.w.to_bits(), self.h.to_bits()]
                } else {
                    [0, 0]
                },
                size: [rw.to_bits(), rh.to_bits()],
                radius: radius.to_bits(),
                moving: moving.map(|r| r.map(f32::to_bits)),
                video_ready: status.video_ready,
                frame_id: self.media.frame.as_ref().map(sk::Image::unique_id),
                poster_id: self.media.poster.as_ref().map(sk::Image::unique_id),
                aspect: s(&self.tray_view["aspectRatio"]).to_owned(),
                mirror: self.tray_view["mirrorHorizontal"] == true,
                color_matrix: self.media.color_matrix.map(|m| m.map(f32::to_bits)),
                bars_alpha_q,
                subtitle,
                danmaku_size: self.tracks.danmaku_font_size().to_bits(),
                danmaku,
                overlays: self.controllers.overlays(self.media.controller_epoch, pos),
                live_paused_overlay: status.live
                    && self.scene.preferences.comments
                    && self.live_chat.is_enabled(),
                reduced: self.reduced,
            }
        });
        if sig.is_some() && self.media.stage_sig == sig {
            return Ok(());
        }
        let visual = stage_picture(self, rw, rh, radius, moving)?;
        *self.media.surface.0.borrow_mut() = Some(visual);
        self.media.stage_sig = sig;
        engine.invalidate_node_visual(id, false)?;
        Ok(())
    }

    fn sync_slots(&mut self, engine: &mut UiEngine, p: Palette, top: f32) -> Result<()> {
        let _scope = lim_ui_core::profile::scope("SyncSlots");
        let (w, h) = (self.w, self.h);
        self.popup.sample(engine)?;
        let flight = self
            .animation
            .as_ref()
            .and_then(|a| a.motion.fullscreen_frame());
        self.overlays.sample(engine, flight)?;
        if let Some((_, start)) = &self.previous {
            // A clock tick only changes the two small ink layers. The page,
            // including any scrollers and the editor, stays mounted.
            let t = chrome::ease(crate::motion::elapsed(start).as_secs_f32() * 1000.);
            let enter_gallery = social_ui::is_gallery(&self.screen.route);
            if social_ui::is_drawer(&self.screen.route) && self.leaving_dialog.is_none() {
                self.dialog_motion.sample_entering(
                    engine,
                    w,
                    h,
                    if enter_gallery && self.scene.viewer.anchored() {
                        1.
                    } else {
                        t
                    },
                    enter_gallery,
                )?;
            } else {
                self.dialog_motion
                    .sample_entering(engine, w, h, 1., enter_gallery)?;
            }
            if let Some(leaving) = &self.leaving_dialog {
                let leave_gallery = social_ui::is_gallery(&leaving.route);
                self.dialog_motion.sample_leaving(
                    engine,
                    w,
                    h,
                    if leave_gallery && self.scene.viewer.anchored() {
                        1.
                    } else {
                        1. - t
                    },
                    leave_gallery,
                )?;
            }
        }
        self.navigation
            .sample(engine, &mut self.scene, w, self.safe)?;
        self.scene.sample_ui_motions(engine, self.reduced)?;
        self.following.transition.sample(engine, self.reduced)?;
        self.discussion.tabs.sample(engine, self.reduced)?;
        self.discussion.panel.sample(engine, self.reduced)?;
        self.scene.sync_watch_header(engine)?;
        let mut icon_motion = sk::Matrix::new_identity();
        let mut body_motion = sk::Matrix::new_identity();
        let mut text_motion = sk::Matrix::new_identity();
        let mut search_chrome_alpha = 1.;
        let mut search_chrome_shift = sk::Matrix::new_identity();
        let mut search_body_alpha = 1.;
        let idle_search =
            self.screen.route.name == "search" && s(&self.screen.route.params["query"]).is_empty();
        let mut search_bg_alpha = if idle_search { 1. } else { 0. };
        let field_motion = if let (Some((_, start)), Some(flight), Some(dest)) = (
            &self.previous,
            &mut self.search_flight,
            self.scene.search_rect,
        ) {
            let _ = start;
            let (origin, t) = flight.sample(dest, crate::motion::now());
            let p = flight.progress();
            let tp = flight.time_progress();
            if chrome::primary(&self.screen.route) {
                // The glass contracts to a circle. Translate the magnifier by
                // its center so its stroke never stretches to the field width.
                icon_motion = sk::Matrix::translate((
                    flight.current.left - dest.left + (26. - dest.width() * 0.5) * (1. - p),
                    flight.current.center_y() - dest.center_y(),
                ));
                search_bg_alpha = if self.leaving_search_bg.is_some() {
                    crate::motion::smooth(1. - tp)
                } else {
                    0.
                };
                search_chrome_alpha = crate::motion::smooth((1. - tp / 0.70).clamp(0., 1.));
                search_body_alpha = crate::motion::smooth((1. - tp / 0.60).clamp(0., 1.));
                body_motion = sk::Matrix::translate((0., 16. * p));
                if let Some(leaving) = &self.leaving_search_overlay {
                    let lr = leaving.rect;
                    let pivot_x = lr.right + 12. + lr.height() * 0.5;
                    let pivot_y = lr.center_y();
                    let dx = (flight.current.right - lr.right).clamp(-14., 14.);
                    let dy = (flight.current.center_y() - lr.center_y()).clamp(-14., 14.);
                    let s = 0.82 + 0.18 * search_chrome_alpha;
                    search_chrome_shift.set_scale_translate(
                        (s, s),
                        (pivot_x * (1. - s) + dx, pivot_y * (1. - s) + dy),
                    );
                }
            }
            let (origin, dest) = if self.screen.route.name == "search" {
                // Keep the glyph round and use pure translation for the text
                // box so desktop text is never squashed horizontally from 1px.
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
                body_motion = crate::search_ui::body_transform(flight.initial, field, dest, p);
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
                let dest_local = dest.with_offset((0., -top));
                let (pivot_x, dx) = if idle_search {
                    (
                        dest_local.right + 12. + dest_local.height() * 0.5,
                        (field.right - dest.right).clamp(-14., 14.),
                    )
                } else {
                    (
                        dest_local.left - 22.,
                        (field.left - dest.left).clamp(-14., 14.),
                    )
                };
                let pivot_y = dest_local.center_y();
                let dy = (field.center_y() - dest.center_y()).clamp(-14., 14.);
                let s = 0.82 + 0.18 * search_chrome_alpha;
                search_chrome_shift.set_scale_translate(
                    (s, s),
                    (pivot_x * (1. - s) + dx, pivot_y * (1. - s) + dy),
                );
                (origin.with_offset((0., -top)), dest.with_offset((0., -top)))
            } else {
                (origin, dest)
            };
            crate::search_ui::transform(origin, dest, t)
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
        if let Some(dest) = self.scene.search_rect {
            let field = if self.previous.is_some() {
                self.search_flight
                    .as_ref()
                    .map_or(dest, |flight| flight.current)
            } else {
                dest
            };
            self.scene.search_plate.sample(engine, dest, field)?;
        }
        engine.set_slot(self.scene.search_shift, field_motion)?;
        engine.set_slot(self.scene.search_icon_shift, icon_motion)?;
        engine.set_slot(self.scene.search_text_shift, text_motion)?;
        engine.set_slot(self.scene.search_body_shift, body_motion)?;
        engine.set_slot(self.scene.search_bg_alpha, search_bg_alpha)?;
        engine.set_slot(self.scene.search_chrome_alpha, search_chrome_alpha)?;
        engine.set_slot(self.scene.search_chrome_shift, search_chrome_shift)?;
        engine.set_slot(self.scene.search_body_alpha, search_body_alpha)?;
        if !self.scene.script.scroll_store().borrow().is_empty() {
            let _ = engine.spatial_snapshot(self.scene.viewport)?;
            if let Err(e) = self
                .scene
                .script
                .scroll_store()
                .borrow_mut()
                .sync_all_bounds(engine)
            {
                self.scene.error = Some(e.into());
            }
        }
        if self.scan {
            let legacy_scan = self
                .scene
                .visible_images(engine, &mut self.images, w, h, self.dpr);
            let ts_scan = self.scene.script.media_images().borrow_mut().scan_visible(
                engine,
                self.scene.viewport,
                &mut self.images,
                w,
                h,
                self.dpr,
                self.reduced,
            );
            self.images.finish_remount();
            legacy_scan?;
            ts_scan?;
            self.scan = false;
        }
        if self.media.transition.is_none() {
            self.composite_failed = false;
        }
        if self.pending_external_video.is_none() {
            self.update_stage_picture(engine)?;
        }
        let menu = if let Some(Modal::Menu(items, _)) = &self.modal {
            let hover = self
                .hover
                .as_ref()
                .filter(|_| !self.coarse && self.pointer.is_none())
                .map(|t| t.binding_id);
            let focus = self.focus.and_then(|i| self.scene.order.get(i).copied());
            crate::menu_ui::highlight(engine, &mut self.scene, items, p, hover, focus);
            true
        } else {
            false
        };
        let is_composite = self
            .animation
            .as_ref()
            .is_some_and(|a| a.composite.is_some());
        if let Some(a) = &self.animation
            && let Some(composite) = &a.composite
        {
            if composite.update_motion(&a.motion)
                && let Some(node) = self.scene.composite_node
            {
                engine.invalidate_node_visual(node, false)?;
            }
        } else {
            let focused = self
                .focus
                .and_then(|index| self.scene.order.get(index))
                .and_then(|id| self.scene.actions.get(id));
            let hover = self.hover.as_ref().and_then(|h| self.scene.bound(h));
            let card = hover.filter(|_| {
                !self.reduced && self.modal.is_none() && (!self.coarse || self.pointer.is_some())
            });
            // Avoid holding a reference into the action map while changing slots.
            let card = card
                .filter(|a| matches!(a, Action::Go(_) | Action::Replace(_)))
                .cloned();
            let over_scrub = !self.coarse
                && self.modal.is_none()
                && [hover, focused]
                    .into_iter()
                    .flatten()
                    .any(|action| matches!(action, Action::Run("player.scrub", _)));
            self.scene.feedback(
                engine,
                card.as_ref(),
                if self.pointer.is_some() { 0.984 } else { 1.009 },
            )?;
            self.scene.clock.timeline_hover(over_scrub);
            self.scene
                .clock
                .advance(self.player.status.position_ms, engine)?;
            self.scene.update_previews(
                engine,
                [self.w, self.h],
                self.dpr,
                if self.renderer_is_gpu {
                    None
                } else {
                    self.raster_color_type
                },
            )?;
        }
        if menu {
            self.scene.update_overlays(engine, None, None, None, None)?;
            self.dirty = false;
            return Ok(());
        }
        let poster = if self.modal.is_none()
            && let Some(Transition::Cover { img, .. }) = &self.media.transition
            && let Some(a) = &self.animation
        {
            // Use the normal video renderer, including its aspect and color
            // settings. Only the shared poster node owns the moving clip.
            let live = if a.motion.alpha < 1.
                && self.player.status.video_ready
                && self.media.frame.is_some()
                && let Some([_, _, w, h]) = a.motion.rect
            {
                Some(stage_picture(self, w, h, 0., None)?)
            } else {
                None
            };
            Some(PosterOverlay {
                decor: a.decor.clone(),
                live,
                image: img.clone(),
                motion: a.motion.clone(),
            })
        } else {
            None
        };
        let focus = if !is_composite
            && let Some(id) = self.focus.and_then(|i| self.scene.order.get(i)).copied()
            && let Some(rect) = self.scene.bounds(engine, id)
        {
            Some((rect, p.ink))
        } else {
            None
        };
        let hover_more = if !is_composite
            && let Some(t) = &self.hover
            && (!self.coarse || self.pointer.is_some())
            && !self.coarse
            && !matches!(
                self.screen.route.name,
                "history" | "favorites" | "downloads" | "later" | "messages"
            )
            && matches!(self.scene.bound(t), Some(Action::Menu(_)))
            && t.rect.width() <= 44.
            && t.rect.height() <= 44.
        {
            Some((t.rect.center_x(), t.rect.center_y(), p.muted))
        } else {
            None
        };
        let pull = if !is_composite
            && let Some((offset, armed)) = self.pointer.as_ref().and_then(Pointer::pull_indicator)
        {
            Some((
                w / 2.,
                top + offset - 22.,
                (offset / 54.).clamp(0., 1.),
                armed,
                p.surface,
                p.muted,
                p.accent,
            ))
        } else {
            None
        };
        self.scene
            .update_overlays(engine, poster, focus, hover_more, pull)?;
        self.dirty = false;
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
            self.update_stage_picture(engine)?;
        }
        #[cfg(target_os = "android")]
        self.capture_pending_screenshot(gpu.direct_context_mut());
        if let Some(req) = self.pending_search_soften.take() {
            let (pic, softened) = match crate::search_ui::soften_with_context(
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
                // Offscreen composite surface allocation failed; fall back to
                // normal layered transition so neither page nor chrome goes blank.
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
                if let Err(_) = std::fs::rename(&tmp, &path) {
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
        self.previous = None;
        self.leaving_dialog = None;
        self.pending_search_soften = None;
        self.pending_freeze_outgoing = None;
        self.pending_composite = None;
        self.composite_failed = false;
        self.pending_external_video = None;
        self.media.stage_sig = None;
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
        // Keep a raster cover poster ready so resuming from onPause shows the
        // poster instead of a solid black frame until the first decoded video frame arrives.
        if self.media.poster.is_none()
            && !self.media.cover.is_empty()
            && let Some(img) = self.images.request(&self.media.cover, false)
        {
            self.media.poster = Some(img);
        }
        self.invalidate();
    }
}
