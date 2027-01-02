//! QuickJS owns the mounted Signals tree. The native renderer borrows its
//! full-viewport parents between calls, using the same UiEngine.
#![forbid(unsafe_code)]

use anyhow::{Result, anyhow, ensure};
use lim_a11y::ResolvedA11yAction;
use lim_a11y_rquickjs::A11yAdapterStore;
use lim_app_interaction::{InteractionIntent, InteractionRegistry};
use lim_liquid_glass_rquickjs::LiquidGlassAdapterStore;
use lim_motion_rquickjs::MotionAdapterStore;
use lim_rquickjs::rquickjs::{self, Array, CatchResultExt, Ctx, Exception, Function, Object};
use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};
use lim_scroll_store::ScrollStore;
use lim_text_input_rquickjs::TextInputAdapterStore;
use lim_text_rquickjs::TextAdapterStore;
use lim_ui_core::{NodeId, Slot, UiEngine, ViewportId, skia_safe::Matrix};
use serde_json::Value;
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashSet,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub(crate) struct NavInspect {
    pub tracking: bool,
    pub selection: usize,
    pub position: f32,
    pub lift: f32,
    pub shown: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TsOverlayKind {
    Menu,
    Confirm,
    Input,
    Composer,
    Palette,
    Help,
}

impl TsOverlayKind {
    fn from_str(raw: &str) -> Option<Self> {
        match raw {
            "menu" => Some(Self::Menu),
            "confirm" => Some(Self::Confirm),
            "input" => Some(Self::Input),
            "composer" => Some(Self::Composer),
            "palette" => Some(Self::Palette),
            "help" => Some(Self::Help),
            _ => None,
        }
    }

    pub(crate) fn is_text_input(self) -> bool {
        matches!(self, Self::Input | Self::Composer | Self::Palette)
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TsResourceStats {
    pub layout_observers: usize,
    pub scroll_observers: usize,
    pub primary_scroll_depth: usize,
    pub pending_disposals: usize,
    pub failed_disposals: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct ShellMotionSnapshot {
    nav_inspect: NavInspect,
    nav_active: bool,
    mini_visible: bool,
    update_active: bool,
    update_closing: bool,
    ts_overlay_open: bool,
    ts_overlay_kind: Option<TsOverlayKind>,
    ts_overlay_active: bool,
    ts_overlay_closing: bool,
    ts_overlay_root: Option<NodeId>,
    drawer_open: bool,
    drawer_split: bool,
    drawer_scroll_id: Option<u32>,
    toast_active: bool,
    toast_closing: bool,
}

impl ShellMotionSnapshot {
    fn read_from_bridge(bridge: &Object<'_>, handle: &EngineHandle) -> Option<Self> {
        let obj = bridge
            .get::<_, Function<'_>>("readShellMotionState")
            .ok()
            .and_then(|f| f.call::<_, Option<Object<'_>>>(()).ok().flatten())?;
        let nav_obj: Object<'_> = obj.get("navInspect").ok()?;
        let ts_overlay_kind = obj
            .get::<_, Option<String>>("tsOverlayKind")
            .ok()
            .flatten()
            .and_then(|raw| TsOverlayKind::from_str(&raw));
        let ts_overlay_root = bridge
            .get::<_, Function<'_>>("readTsOverlayRoot")
            .ok()
            .and_then(|f| f.call::<_, rquickjs::Value<'_>>(()).ok())
            .filter(|v| !v.is_null() && !v.is_undefined())
            .and_then(|v| handle.extract_node_id(&v).ok());
        Some(Self {
            nav_inspect: NavInspect {
                tracking: nav_obj.get("tracking").ok()?,
                selection: nav_obj.get("selection").ok()?,
                position: nav_obj.get("position").ok()?,
                lift: nav_obj.get("lift").ok()?,
                shown: nav_obj.get("shown").ok()?,
            },
            nav_active: obj.get("navActive").ok()?,
            mini_visible: obj.get("miniVisible").ok()?,
            update_active: obj.get("updateActive").ok()?,
            update_closing: obj.get("updateClosing").ok()?,
            ts_overlay_open: obj.get("tsOverlayOpen").unwrap_or(false),
            ts_overlay_kind,
            ts_overlay_active: obj.get("tsOverlayActive").unwrap_or(false),
            ts_overlay_closing: obj.get("tsOverlayClosing").unwrap_or(false),
            ts_overlay_root,
            drawer_open: obj.get("drawerOpen").unwrap_or(false),
            drawer_split: obj.get("drawerSplit").unwrap_or(false),
            drawer_scroll_id: obj.get::<_, Option<u32>>("drawerScrollId").ok().flatten(),
            toast_active: obj.get("toastActive").unwrap_or(false),
            toast_closing: obj.get("toastClosing").unwrap_or(false),
        })
    }
}
use crate::bindings::deadline::Deadlines;
type Vec4Slot = Slot<[f32; 4]>;
#[derive(Clone, Copy)]
pub(crate) struct CoverOverlaySlots {
    pub start_image: Slot<Option<skia_safe::Image>>,
    pub cover_image: Slot<Option<skia_safe::Image>>,
    pub start_alpha: Slot<f32>,
    pub cover_alpha: Slot<f32>,
    #[cfg(test)]
    pub frame_alpha: Slot<f32>,
    #[cfg(test)]
    pub decor_alpha: Slot<f32>,
    #[cfg(test)]
    pub reading_alpha: Slot<f32>,
}
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct SheetSlots {
    pub enter_matrix: Slot<Matrix>,
    pub enter_opacity: Slot<f32>,
    pub leave_matrix: Slot<Matrix>,
    pub leave_opacity: Slot<f32>,
}
#[derive(Clone, Copy)]
pub(crate) struct PageTransitionSlots {
    pub incoming_translation: Slot<Matrix>,
    pub outgoing_translation: Slot<Matrix>,
    #[cfg(test)]
    pub incoming_opacity: Slot<f32>,
    #[cfg(test)]
    pub outgoing_opacity: Slot<f32>,
}
#[derive(Clone, Copy)]
pub(crate) struct PresentationSlots {
    pub elapsed: Slot<[f32; 2]>,
    pub page: Slot<f32>,
    pub sheet: Slot<f32>,
    pub fullscreen_rect: Vec4Slot,
    pub fullscreen_state: Vec4Slot,
    pub rect: Vec4Slot,
    pub image: Vec4Slot,
    pub clip: Vec4Slot,
    pub weights: Vec4Slot,
    pub detail: Vec4Slot,
    pub composite: Slot<[f32; 2]>,
    pub search_dest: Vec4Slot,
    pub search_visual: Vec4Slot,
    pub search_clock: Slot<f32>,
    #[cfg(test)]
    pub search_overlay_hide: Slot<Matrix>,
    pub search_body_shift: Slot<Matrix>,
    pub search_body_alpha: Slot<f32>,
    #[cfg(test)]
    pub search_rect: Vec4Slot,
    #[cfg(test)]
    pub search_initial: Vec4Slot,
    #[cfg(test)]
    pub search_progress: Slot<f32>,
    #[cfg(test)]
    pub search_text_shift: Slot<Matrix>,
    #[cfg(test)]
    pub search_chrome_shift: Slot<Matrix>,
    #[cfg(test)]
    pub search_alpha: Vec4Slot,
    pub background: Slot<f32>,
    #[cfg(any(test, target_os = "android"))]
    pub text_alpha: Slot<f32>,
    pub focus_rect: Vec4Slot,
    #[cfg(test)]
    pub focus_outline: Vec4Slot,
}

#[derive(Debug)]
pub struct Layout {
    pub body: NodeId,
    pub chrome: NodeId,
    pub overlay: NodeId,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub dark: bool,
    pub panel_width: f32,
    #[cfg(test)]
    pub view: String,
    /// Native picture of the previous page, without chrome. Signals owns
    /// both pages' transforms, stacking order, opacity and static cover masks.
    pub outgoing: NodeId,
    pub motion: Motion,
}

/// All rectangles are absolute logical [x, y, width, height] in the viewport.
/// The host supplies transition.elapsedMs and matching endpoint rectangles
/// on update. Drop the previous picture when outgoing_alpha reaches zero.
#[derive(Debug, Clone, Default)]
pub struct Motion {
    pub kind: String,
    pub back: bool,
    pub composite: [f32; 2],
    pub incoming_dx: f32,
    pub outgoing_dx: f32,
    pub outgoing_alpha: f32,
    pub incoming_alpha: f32,
    pub incoming_frame_alpha: f32,
    pub outgoing_frame_alpha: f32,
    /// Round this card using radius. In fullscreen transitions this is
    /// the player surface itself, so use the existing player at this rect.
    pub rect: Option<[f32; 4]>,
    pub(crate) fullscreen_progress: Option<f32>,
    /// Draw the poster here, clipped by both the rounded card and clip.
    pub image: Option<[f32; 4]>,
    pub clip: Option<[f32; 4]>,
    pub radius: f32,
    pub alpha: f32,
    pub decor_alpha: f32,
    pub decor_scale: f32,
}

/// Video, glass and transport controls use the same sample. The easing
/// progress is available even when a rect dimension stays constant.
#[derive(Clone, Copy)]
pub(crate) struct FullscreenFrame {
    pub rect: [f32; 4],
    #[cfg(test)]
    pub radius: f32,
    #[cfg(test)]
    pub progress: f32,
}

impl Motion {
    pub(crate) fn fullscreen_frame(&self) -> Option<FullscreenFrame> {
        #[cfg(not(test))]
        self.fullscreen_progress?;
        #[cfg(test)]
        let progress = self.fullscreen_progress?;
        Some(FullscreenFrame {
            rect: self.rect?,
            #[cfg(test)]
            radius: self.radius,
            #[cfg(test)]
            progress,
        })
    }

    fn read(value: Object<'_>) -> rquickjs::Result<Self> {
        Ok(Self {
            kind: value.get("kind")?,
            back: value.get("back")?,
            ..Default::default()
        })
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn install_linux_sans_serif_alias_on(fonts: &mut skia_safe::textlayout::FontCollection) {
    use skia_safe::{
        FontMgr, FontStyle,
        font_style::{Slant, Weight, Width},
        textlayout::TypefaceFontProvider,
    };
    // SkParagraph resolves its default paragraph style ("sans-serif") before
    // measuring the first run. Linux Fontconfig expands "sans-serif" to
    // hundreds of faces per weight. Alias it locally to the primary installed
    // CJK/Latin sans family while keeping system fallback for missing glyphs.
    let system = fonts.fallback_manager().unwrap_or_else(FontMgr::new);
    for name in ["Noto Sans CJK SC", "Noto Sans", "DejaVu Sans"] {
        let mut family = system.match_family(name);
        if family.count() == 0 {
            continue;
        }
        let mut alias = TypefaceFontProvider::new();
        for weight in [400, 500, 600, 700] {
            let style = FontStyle::new(Weight::from(weight), Width::NORMAL, Slant::Upright);
            if let Some(face) = family.match_style(style) {
                alias.register_typeface(face, Some("sans-serif"));
            }
        }
        fonts.set_dynamic_font_manager(Some(alias.into()));
        break;
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn install_linux_sans_serif_alias_on(_fonts: &mut skia_safe::textlayout::FontCollection) {}

fn install_linux_sans_serif_alias(store: &TextAdapterStore) {
    let mut fc = store.font_collection().clone();
    install_linux_sans_serif_alias_on(&mut fc);
}

pub struct Script {
    vm: Rc<LimJsRuntime>,
    pub(crate) port: crate::bindings::Port,
    #[cfg_attr(not(test), allow(dead_code))]
    glass_store: Rc<RefCell<LiquidGlassAdapterStore>>,
    interaction_registry: Rc<RefCell<InteractionRegistry>>,
    scroll_store: Rc<RefCell<ScrollStore>>,
    primary_scroll_id: Rc<Cell<Option<u32>>>,
    motion_store: Rc<RefCell<MotionAdapterStore>>,
    callbacks: Rc<RefCell<std::collections::HashMap<u32, u64>>>,
    a11y_store: Rc<RefCell<A11yAdapterStore>>,
    text_input_store: Rc<RefCell<TextInputAdapterStore>>,
    text_input_bridge: Rc<RefCell<crate::bindings::text_input::ActiveTextFieldBridge>>,
    media_images: Rc<RefCell<crate::bindings::media_image::MediaImageStore>>,
    gallery_surface: Rc<RefCell<crate::bindings::gallery_surface::GallerySurfaceStore>>,
    stage_surface: Rc<RefCell<crate::bindings::stage_surface::StageSurfaceStore>>,
    pub(crate) deadlines: Deadlines,
    pub(crate) presentation: Option<PresentationSlots>,
    pub(crate) narrow: bool,
    pub(crate) focus_bounds: [f32; 2],
    pub(crate) preload_distance: f32,
    pub(crate) canvas: skia_safe::Color,
    pub(crate) focused: Option<NodeId>,
    extension_panel_host:
        Rc<RefCell<crate::bindings::extension_panel_host::ExtensionPanelHostStore>>,
    ui_intents: Rc<RefCell<crate::bindings::ui_intents::UiIntentStore>>,
    clock: Instant,
    animating: bool,
    #[cfg(test)]
    update_calls: u64,
    nav_inspect: NavInspect,
    nav_active: bool,
    mini_visible: bool,
    nav_shift_slot: Option<Slot<Matrix>>,
    mini_shift_slot: Option<Slot<Matrix>>,
    mini_matrix_slot: Option<Slot<Matrix>>,
    mini_playback_slot: Option<Slot<[f32; 4]>>,
    capture_hide_slot: Option<Slot<Matrix>>,
    search_header_hide_slot: Option<Slot<Matrix>>,
    page_backdrop_hide_slot: Option<Slot<Matrix>>,
    cover_overlay_slots: Option<CoverOverlaySlots>,
    search_leaving_snapshot_slot: Option<Slot<Option<lim_ui_core::skia_safe::Image>>>,
    update_active: bool,
    update_closing: bool,
    ts_overlay_open: bool,
    ts_overlay_kind: Option<TsOverlayKind>,
    ts_overlay_active: bool,
    ts_overlay_closing: bool,
    ts_overlay_root: Option<NodeId>,
    drawer_open: bool,
    drawer_split: bool,
    drawer_scroll_id: Option<u32>,
    action_banner_active: bool,
    action_banner_closing: bool,
    toast_active: bool,
    toast_closing: bool,
    pending_toast: RefCell<Option<String>>,
    page_transition_slots: Option<PageTransitionSlots>,
    #[cfg(test)]
    sheet_slots: Option<SheetSlots>,
    last_page_scrollable: Option<bool>,
}

impl Script {
    #[cfg(test)]
    pub fn new() -> Result<Self> {
        Self::new_at(Instant::now())
    }

    pub fn new_at(clock: Instant) -> Result<Self> {
        let handle = EngineHandle::new(UiEngine::new());
        let vm = Rc::new(LimJsRuntime::new(handle.clone())?);
        // Load the immutable application module and mount the first tree without
        // repeated cycle scans. The runtime's 64 MiB allocation limit still applies.
        vm.runtime().set_gc_threshold(16 * 1024 * 1024);
        let port = crate::bindings::install(&vm)?;
        let glass_store = Rc::new(RefCell::new(LiquidGlassAdapterStore::new()));
        let interaction_registry = Rc::new(RefCell::new(InteractionRegistry::new()));
        let scroll_store = Rc::new(RefCell::new(ScrollStore::new()));
        let primary_scroll_id = Rc::new(Cell::new(None));
        let callbacks = Rc::new(RefCell::new(std::collections::HashMap::new()));
        let motion_store = Rc::new(RefCell::new(MotionAdapterStore::new()));
        let a11y_store = Rc::new(RefCell::new(A11yAdapterStore::new(
            ViewportId(0),
            "MiaoBili",
        )));
        let text_input_store = Rc::new(RefCell::new(TextInputAdapterStore::new()));
        let text_input_bridge = Rc::new(RefCell::new(
            crate::bindings::text_input::ActiveTextFieldBridge::new(),
        ));
        let media_images = Rc::new(RefCell::new(
            crate::bindings::media_image::MediaImageStore::new(),
        ));
        let gallery_surface = Rc::new(RefCell::new(
            crate::bindings::gallery_surface::GallerySurfaceStore::new(),
        ));
        let texts = Rc::new(RefCell::new(TextAdapterStore::new()));
        let stage_surface = Rc::new(RefCell::new(
            crate::bindings::stage_surface::StageSurfaceStore::with_fonts(
                texts.borrow().font_collection().clone(),
            ),
        ));
        let deadlines = Deadlines::default();
        let extension_panel_host = Rc::new(RefCell::new(
            crate::bindings::extension_panel_host::ExtensionPanelHostStore::new(),
        ));
        let ui_intents = Rc::new(RefCell::new(
            crate::bindings::ui_intents::UiIntentStore::new(),
        ));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| {
                let texts_for_fonts = Rc::clone(&texts);
                let fonts_aliased = Rc::new(std::cell::Cell::new(false));
                let ensure_fonts = Function::new(ctx.clone(), move || {
                    if !fonts_aliased.replace(true) {
                        install_linux_sans_serif_alias(&texts_for_fonts.borrow());
                    }
                })
                .catch(&ctx)
                .map_err(|e| anyhow!("create __limEnsureTextFonts: {e}"))?;
                ctx.globals()
                    .set("__limEnsureTextFonts", ensure_fonts)
                    .catch(&ctx)
                    .map_err(|e| anyhow!("set __limEnsureTextFonts: {e}"))?;
                let primary_scroll_slot = Rc::clone(&primary_scroll_id);
                let set_primary_scroll =
                    Function::new(ctx.clone(), move |val: rquickjs::Value<'_>| {
                        let next = if val.is_null() || val.is_undefined() {
                            None
                        } else if let Some(i) = val.as_int()
                            && i >= 0
                        {
                            Some(i as u32)
                        } else if let Some(f) = val.as_float()
                            && f.is_finite()
                            && f.fract() == 0.0
                            && f >= 0.0
                            && f <= f64::from(u32::MAX)
                        {
                            Some(f as u32)
                        } else {
                            None
                        };
                        primary_scroll_slot.set(next);
                    })
                    .catch(&ctx)
                    .map_err(|e| anyhow!("create __limSetPrimaryScroll: {e}"))?;
                ctx.globals()
                    .set("__limSetPrimaryScroll", set_primary_scroll)
                    .catch(&ctx)
                    .map_err(|e| anyhow!("set __limSetPrimaryScroll: {e}"))?;
                lim_text_rquickjs::install(&ctx, handle.clone(), texts)
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install LIM text: {e}"))?;
                crate::bindings::text_input::install(
                    &ctx,
                    handle.clone(),
                    Rc::clone(&text_input_store),
                    Rc::clone(&text_input_bridge),
                )
                .catch(&ctx)
                .map_err(|e| anyhow!("install LIM text input: {e}"))?;
                lim_liquid_glass_rquickjs::install(&ctx, handle.clone(), Rc::clone(&glass_store))
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install LIM liquid glass: {e}"))?;
                lim_app_interaction_rquickjs::install(
                    &ctx,
                    handle.clone(),
                    Rc::clone(&interaction_registry),
                )
                .catch(&ctx)
                .map_err(|e| anyhow!("install LIM interaction: {e}"))?;
                lim_scroll_rquickjs::install(&ctx, handle.clone(), Rc::clone(&scroll_store))
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install LIM scroll: {e}"))?;
                lim_motion_rquickjs::install(&ctx, handle.clone(), Rc::clone(&motion_store))
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install LIM motion: {e}"))?;
                let subscribed = callbacks.clone();
                let api = ctx.globals().get::<_, Object>("__lim_motion")?;
                api.set(
                    "setCompletion",
                    Function::new(ctx.clone(), move |id: u32, run: u64| {
                        if run == 0 {
                            subscribed.borrow_mut().remove(&id);
                        } else {
                            subscribed.borrow_mut().insert(id, run);
                        }
                    })?,
                )?;
                lim_a11y_rquickjs::install(&ctx, handle.clone(), Rc::clone(&a11y_store))
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install LIM a11y: {e}"))?;
                crate::bindings::media_image::install(
                    &ctx,
                    handle.clone(),
                    Rc::clone(&media_images),
                )
                .catch(&ctx)
                .map_err(|e| anyhow!("install LIM media image: {e}"))?;
                crate::bindings::gallery_surface::install(
                    &ctx,
                    handle.clone(),
                    Rc::clone(&gallery_surface),
                )
                .catch(&ctx)
                .map_err(|e| anyhow!("install LIM gallery surface: {e}"))?;
                crate::bindings::stage_surface::install(
                    &ctx,
                    handle.clone(),
                    Rc::clone(&stage_surface),
                )
                .catch(&ctx)
                .map_err(|e| anyhow!("install LIM stage surface: {e}"))?;
                deadlines
                    .install(&ctx)
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install deadlines: {e}"))?;
                crate::bindings::extension_panel_host::install(
                    &ctx,
                    handle.clone(),
                    Rc::clone(&extension_panel_host),
                )
                .catch(&ctx)
                .map_err(|e| anyhow!("install LIM extension panel host: {e}"))?;
                crate::bindings::ui_intents::install(&ctx, Rc::clone(&ui_intents))
                    .catch(&ctx)
                    .map_err(|e| anyhow!("install LIM UI intents: {e}"))
            })?;
        }
        {
            use rquickjs::loader::{Loader, bundle::Bundle};
            // Only the application built into this executable is trusted bytecode.
            // No module resolver is installed and MBX scripts never take this path.
            const APP: &[(&str, &[u8])] = &[(
                "app.js",
                include_bytes!(concat!(env!("OUT_DIR"), "/app.qbc")),
            )];
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| {
                Bundle(APP)
                    .load(&ctx, "app.js", None)
                    .and_then(|module| module.eval())
                    .and_then(|(_, ready)| ready.finish::<()>())
                    .catch(&ctx)
                    .map_err(|e| anyhow!("load MiaoBili Signals bundle: {e}"))
            })?;
        }
        vm.drain_jobs()?;
        Ok(Self {
            vm,
            port,
            glass_store,
            interaction_registry,
            scroll_store,
            primary_scroll_id,
            motion_store,
            callbacks,
            a11y_store,
            text_input_store,
            text_input_bridge,
            media_images,
            gallery_surface,
            stage_surface,
            deadlines,
            presentation: None,
            narrow: false,
            focus_bounds: [0.; 2],
            preload_distance: 0.,
            canvas: skia_safe::Color::TRANSPARENT,
            focused: None,
            extension_panel_host,
            ui_intents,
            clock,
            animating: false,
            #[cfg(test)]
            update_calls: 0,
            nav_inspect: NavInspect::default(),
            nav_active: false,
            mini_visible: false,
            nav_shift_slot: None,
            mini_shift_slot: None,
            mini_matrix_slot: None,
            mini_playback_slot: None,
            capture_hide_slot: None,
            search_header_hide_slot: None,
            page_backdrop_hide_slot: None,
            cover_overlay_slots: None,
            search_leaving_snapshot_slot: None,
            update_active: false,
            update_closing: false,
            ts_overlay_open: false,
            ts_overlay_kind: None,
            ts_overlay_active: false,
            ts_overlay_closing: false,
            ts_overlay_root: None,
            drawer_open: false,
            drawer_split: false,
            drawer_scroll_id: None,
            action_banner_active: false,
            action_banner_closing: false,
            toast_active: false,
            toast_closing: false,
            pending_toast: RefCell::new(None),
            page_transition_slots: None,
            #[cfg(test)]
            sheet_slots: None,
            last_page_scrollable: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn inspect_presentation(&self, engine: &mut UiEngine) -> Value {
        let json: String = self
            .call(engine, |ctx, app| {
                let v: rquickjs::Value = app.get::<_, Function>("inspectPresentation")?.call(())?;
                ctx.json_stringify(v)?.unwrap().to_string()
            })
            .unwrap();
        serde_json::from_str(&json).unwrap()
    }
    pub(crate) fn scroll_store(&self) -> &Rc<RefCell<ScrollStore>> {
        &self.scroll_store
    }

    pub(crate) fn primary_scroll_id(&self) -> Option<u32> {
        self.primary_scroll_id.get()
    }

    pub(crate) fn motion_store(&self) -> &Rc<RefCell<MotionAdapterStore>> {
        &self.motion_store
    }

    pub(crate) fn a11y_store(&self) -> &Rc<RefCell<A11yAdapterStore>> {
        &self.a11y_store
    }

    #[cfg(test)]
    pub(crate) fn update_calls(&self) -> u64 {
        self.update_calls
    }

    #[cfg(test)]
    pub(crate) fn resource_stats(&self) -> lim_rquickjs::EngineResourceStats {
        self.vm
            .engine()
            .resource_stats()
            .expect("read EngineResourceStats")
    }

    #[cfg(test)]
    pub(crate) fn eval_ui_intent_status_for_test(
        &self,
        engine: &mut UiEngine,
        ok_keyword: &str,
        too_long_keyword: &str,
    ) -> String {
        let ok_kw = ok_keyword.to_owned();
        let long_kw = too_long_keyword.to_owned();
        self.call(engine, |ctx, _| {
            let bridge: Object<'_> = ctx.globals().get("__lim_ui_intents")?;
            let emit: Function<'_> = bridge.get("emit")?;
            let p1 = Object::new(ctx.clone())?;
            p1.set("kind", "searchAction")?;
            p1.set("op", "selectKeyword")?;
            p1.set("keyword", ok_kw)?;
            let r1: Object<'_> = emit.call((p1,))?;
            let ok1: bool = r1.get("ok")?;
            let p2 = Object::new(ctx.clone())?;
            p2.set("kind", "searchAction")?;
            p2.set("op", "selectKeyword")?;
            p2.set("keyword", long_kw)?;
            let r2: Object<'_> = emit.call((p2,))?;
            let ok2: bool = r2.get("ok")?;
            let code2: String = r2.get("code").unwrap_or_default();
            Ok(format!(
                "{}:{}",
                if ok1 { "ok" } else { "err" },
                if !ok2 { code2 } else { "unexpected_ok".into() }
            ))
        })
        .expect("eval __lim_ui_intents must not throw")
    }

    fn apply_shell_motion_snapshot(&mut self, snap: ShellMotionSnapshot) {
        self.nav_inspect = snap.nav_inspect;
        self.nav_active = snap.nav_active;
        self.mini_visible = snap.mini_visible;
        self.update_active = snap.update_active;
        self.update_closing = snap.update_closing;
        self.ts_overlay_open = snap.ts_overlay_open;
        self.ts_overlay_kind = snap.ts_overlay_kind;
        self.ts_overlay_active = snap.ts_overlay_active;
        self.ts_overlay_closing = snap.ts_overlay_closing;
        self.ts_overlay_root = if snap.ts_overlay_open {
            snap.ts_overlay_root
        } else {
            None
        };
        self.drawer_open = snap.drawer_open;
        self.drawer_split = snap.drawer_split;
        self.drawer_scroll_id = snap.drawer_scroll_id;
        self.toast_active = snap.toast_active;
        self.toast_closing = snap.toast_closing;
    }

    pub(crate) fn open_command_palette(
        &mut self,
        engine: &mut UiEngine,
        facts: &Value,
    ) -> Result<bool> {
        let handle = self.vm.engine();
        #[cfg(test)]
        crate::bindings::ENCODINGS.set(crate::bindings::ENCODINGS.get() + 1);
        let data = serde_json::to_vec(facts)?;
        let (opened, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("openCommandPalette") else {
                return Ok((false, None));
            };
            let opened: bool = handler.call((ctx.json_parse(data)?,))?;
            let shell = ShellMotionSnapshot::read_from_bridge(&bridge, &handle);
            Ok((opened, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(opened)
    }

    pub(crate) fn open_shortcut_help(&mut self, engine: &mut UiEngine) -> Result<bool> {
        let handle = self.vm.engine();
        let (opened, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("openShortcutHelp") else {
                return Ok((false, None));
            };
            let opened: bool = handler.call(())?;
            let shell = ShellMotionSnapshot::read_from_bridge(&bridge, &handle);
            Ok((opened, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(opened)
    }

    #[cfg(all(feature = "fixtures", not(target_os = "android")))]
    pub(crate) fn open_comment_composer_fixture(
        &mut self,
        engine: &mut UiEngine,
        name: &str,
        payload: &Value,
    ) -> Result<bool> {
        let handle = self.vm.engine();
        let name = name.to_owned();
        #[cfg(test)]
        crate::bindings::ENCODINGS.set(crate::bindings::ENCODINGS.get() + 1);
        let data = serde_json::to_vec(payload)?;
        let (opened, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("openCommentComposerFixture") else {
                return Ok((false, None));
            };
            let opened: bool = handler.call((name, ctx.json_parse(data)?))?;
            let shell = ShellMotionSnapshot::read_from_bridge(&bridge, &handle);
            Ok((opened, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(opened)
    }

    #[cfg(all(feature = "fixtures", not(target_os = "android")))]
    pub(crate) fn insert_composer_emote(
        &mut self,
        engine: &mut UiEngine,
        text: &str,
    ) -> Result<bool> {
        let text = text.to_owned();
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(false);
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("insertComposerEmote") else {
                return Ok(false);
            };
            handler.call((text,))
        })
    }

    #[cfg(all(feature = "fixtures", not(target_os = "android")))]
    pub(crate) fn erase_composer_emote(&mut self, engine: &mut UiEngine) -> Result<bool> {
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(false);
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("eraseComposerEmote") else {
                return Ok(false);
            };
            handler.call(())
        })
    }

    pub(crate) fn ts_overlay_open(&self) -> bool {
        self.ts_overlay_open
    }

    pub(crate) fn ts_overlay_kind(&self) -> Option<TsOverlayKind> {
        self.ts_overlay_open
            .then_some(self.ts_overlay_kind)
            .flatten()
    }

    pub(crate) fn ts_overlay_modal_root(&self) -> Option<NodeId> {
        self.ts_overlay_open
            .then_some(self.ts_overlay_root)
            .flatten()
    }

    /// Re-reads shell/overlay snapshot from QuickJS after `present()` so overlays
    /// opened synchronously during page sync (e.g. message auto-reply composer)
    /// are visible to `has_active_modal()` and `ts_overlay_kind()` on the same frame.
    pub(crate) fn refresh_shell_motion_state(&mut self, engine: &mut UiEngine) {
        let handle = self.vm.engine();
        let snap = self
            .call(engine, |ctx, _| {
                let bridge: Object<'_> = ctx.globals().get("__lim_interactions")?;
                Ok(ShellMotionSnapshot::read_from_bridge(&bridge, &handle))
            })
            .ok()
            .flatten();
        if let Some(snap) = snap {
            self.apply_shell_motion_snapshot(snap);
        }
    }

    pub(crate) fn dismiss_ts_overlay(
        &mut self,
        engine: &mut UiEngine,
        immediate: bool,
    ) -> Result<bool> {
        let handle = self.vm.engine();
        let (dismissed, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("dismissTsOverlay") else {
                return Ok((false, None));
            };
            let dismissed: bool = handler.call((immediate,))?;
            let shell = ShellMotionSnapshot::read_from_bridge(&bridge, &handle);
            Ok((dismissed, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        } else if dismissed || immediate {
            self.ts_overlay_open = false;
            self.ts_overlay_kind = None;
            self.ts_overlay_root = None;
            if immediate {
                self.ts_overlay_active = false;
                self.ts_overlay_closing = false;
            }
        }
        Ok(dismissed)
    }

    pub(crate) fn submit_ts_overlay(&mut self, engine: &mut UiEngine) -> Result<bool> {
        let handle = self.vm.engine();
        let (submitted, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("submitTsOverlay") else {
                return Ok((false, None));
            };
            let submitted: bool = handler.call(())?;
            let shell = ShellMotionSnapshot::read_from_bridge(&bridge, &handle);
            Ok((submitted, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(submitted)
    }

    #[cfg(test)]
    pub(crate) fn ts_resource_stats(&self, engine: &mut UiEngine) -> TsResourceStats {
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(TsResourceStats::default());
            };
            let Ok(reader) = bridge.get::<_, Function<'_>>("readTsResourceStats") else {
                return Ok(TsResourceStats::default());
            };
            let obj: Object<'_> = reader.call(())?;
            Ok(TsResourceStats {
                layout_observers: obj.get("layoutObservers").unwrap_or(0),
                scroll_observers: obj.get("scrollObservers").unwrap_or(0),
                primary_scroll_depth: obj.get("primaryScrollDepth").unwrap_or(0),
                pending_disposals: obj.get("pendingDisposals").unwrap_or(0),
                failed_disposals: obj.get("failedDisposals").unwrap_or(0),
            })
        })
        .unwrap_or_default()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn read_live_nav_inspect(&self, engine: &mut UiEngine) -> NavInspect {
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(None);
            };
            let nav = bridge
                .get::<_, Function<'_>>("readNavInspect")
                .ok()
                .and_then(|f| f.call::<_, Option<Object<'_>>>(()).ok().flatten())
                .and_then(|obj| {
                    Some(NavInspect {
                        tracking: obj.get("tracking").ok()?,
                        selection: obj.get("selection").ok()?,
                        position: obj.get("position").ok()?,
                        lift: obj.get("lift").ok()?,
                        shown: obj.get("shown").ok()?,
                    })
                });
            Ok(nav)
        })
        .ok()
        .flatten()
        .unwrap_or(self.nav_inspect)
    }

    pub(crate) fn dispatch_motion_settled(&mut self, engine: &mut UiEngine) -> Result<bool> {
        let mut events = self.motion_store.borrow_mut().drain_settled();
        // Draining an unobserved native completion must never enter the JS runtime.
        events.retain(|event| {
            let mut callbacks = self.callbacks.borrow_mut();
            if callbacks.get(&event.controller_id) != Some(&event.run_id) {
                return false;
            }
            callbacks.remove(&event.controller_id);
            true
        });
        if events.is_empty() {
            return Ok(false);
        }
        let handle = self.vm.engine();
        let (dispatched, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let dispatched = lim_motion_rquickjs::dispatch_settled_in_ctx(ctx, &bridge, &events)?;
            let shell = ShellMotionSnapshot::read_from_bridge(&bridge, &handle);
            Ok((dispatched, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(dispatched || shell.is_some())
    }

    pub(crate) fn dispatch_a11y_action(
        &mut self,
        engine: &mut UiEngine,
        resolved: &ResolvedA11yAction,
    ) -> Result<bool> {
        let handle = self.vm.engine();
        let (handled, shell) = self.call(engine, |ctx, _| {
            let handled =
                lim_a11y_rquickjs::dispatch_resolved_action_in_ctx(ctx, &handle, resolved)
                    .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?;
            let shell = if handled {
                ctx.globals()
                    .get::<_, Object<'_>>("__lim_interactions")
                    .ok()
                    .and_then(|bridge| ShellMotionSnapshot::read_from_bridge(&bridge, &handle))
            } else {
                None
            };
            Ok((handled, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(handled)
    }

    pub(crate) fn text_input_store(&self) -> &Rc<RefCell<TextInputAdapterStore>> {
        &self.text_input_store
    }

    pub(crate) fn text_input_bridge(
        &self,
    ) -> &Rc<RefCell<crate::bindings::text_input::ActiveTextFieldBridge>> {
        &self.text_input_bridge
    }

    pub(crate) fn interaction_registry(&self) -> &Rc<RefCell<InteractionRegistry>> {
        &self.interaction_registry
    }

    pub(crate) fn media_images(
        &self,
    ) -> &Rc<RefCell<crate::bindings::media_image::MediaImageStore>> {
        &self.media_images
    }

    pub(crate) fn gallery_surface(
        &self,
    ) -> &Rc<RefCell<crate::bindings::gallery_surface::GallerySurfaceStore>> {
        &self.gallery_surface
    }

    pub(crate) fn stage_surface(
        &self,
    ) -> &Rc<RefCell<crate::bindings::stage_surface::StageSurfaceStore>> {
        &self.stage_surface
    }

    pub(crate) fn sample(&self, engine: &UiEngine, m: &mut Motion) -> Result<()> {
        let (Some(s), Some(p)) = (self.presentation, self.page_transition_slots) else {
            return Ok(());
        };
        m.incoming_dx = engine.get_slot(p.incoming_translation)?.translate_x();
        m.outgoing_dx = engine.get_slot(p.outgoing_translation)?.translate_x();
        [
            m.incoming_alpha,
            m.outgoing_alpha,
            m.incoming_frame_alpha,
            m.outgoing_frame_alpha,
        ] = *engine.get_slot(s.weights)?;
        [m.radius, m.alpha, m.decor_alpha, m.decor_scale] = *engine.get_slot(s.detail)?;
        m.composite = *engine.get_slot(s.composite)?;
        let [progress, radius, active, _] = *engine.get_slot(s.fullscreen_state)?;
        if active > 0. {
            m.rect = Some(*engine.get_slot(s.fullscreen_rect)?);
            m.fullscreen_progress = Some(progress);
            m.radius = radius;
        } else if matches!(m.kind.as_str(), "cover-in" | "cover-out") {
            m.rect = Some(*engine.get_slot(s.rect)?);
            m.image = Some(*engine.get_slot(s.image)?);
            m.clip = Some(*engine.get_slot(s.clip)?);
        }
        Ok(())
    }
    pub(crate) fn begin_viewport_change(&self, engine: &mut UiEngine) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("beginViewportChange")?.call(())
        })
    }
    pub(crate) fn detach_stage(&self, engine: &mut UiEngine) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("detachStage")?.call(())
        })
    }
    pub(crate) fn capture_editor(&self, engine: &mut UiEngine) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("captureEditor")?.call(())
        })
    }
    pub(crate) fn start_texture(
        &self,
        engine: &mut UiEngine,
        img: &skia_safe::Image,
        aspect: &str,
        mirror: bool,
        poster: bool,
    ) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("startTexture")?.call((
                img.width(),
                img.height(),
                aspect,
                mirror,
                poster,
            ))
        })
    }
    pub(crate) fn sync_focus(
        &mut self,
        engine: &mut UiEngine,
        focus: Option<(NodeId, skia_safe::Rect)>,
    ) -> Result<()> {
        let Some(slots) = self.presentation else {
            return Ok(());
        };
        let node = focus.map(|f| f.0);
        if let Some((_, r)) = focus {
            engine.set_slot(slots.focus_rect, [r.left, r.top, r.width(), r.height()])?;
        }
        if self.focused != node {
            self.call(engine, |_, app| {
                app.get::<_, Function>("focusChanged")?
                    .call::<_, ()>((node.is_some(),))
            })?;
            self.focused = node;
        }
        Ok(())
    }
    pub(crate) fn viewer_transition(
        &self,
        engine: &mut UiEngine,
        open: bool,
        anchor: Option<[f32; 4]>,
        animate: bool,
    ) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("viewerTransition")?
                .call((open, anchor.map(Vec::from), animate))
        })
    }
    pub(crate) fn viewer_gesture(
        &self,
        engine: &mut UiEngine,
        kind: &str,
        [x, y, span, _]: [f32; 4],
        count: usize,
        time: f64,
        edge: bool,
    ) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("viewerGesture")?
                .call((kind, x, y, span, count, time, edge))
        })
    }
    pub(crate) fn run_deadlines(&self, engine: &mut UiEngine, now: Instant) -> Result<bool> {
        let mut ran = false;
        for _ in 0..64 {
            let Some(id) = self.deadlines.take_due(now) else {
                break;
            };
            self.call(engine, |_, app| {
                app.get::<_, Function>("fireDeadline")?.call::<_, ()>((id,))
            })?;
            ran = true;
        }
        Ok(ran)
    }
    pub(crate) fn extension_panel_host(
        &self,
    ) -> &Rc<RefCell<crate::bindings::extension_panel_host::ExtensionPanelHostStore>> {
        &self.extension_panel_host
    }

    #[cfg(test)]
    pub(crate) fn glass_store(&self) -> &Rc<RefCell<LiquidGlassAdapterStore>> {
        &self.glass_store
    }

    #[cfg(test)]
    pub(crate) fn nav_inspect(&self) -> NavInspect {
        self.nav_inspect
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn nav_active(&self) -> bool {
        self.nav_active
    }

    pub(crate) fn mini_visible(&self) -> bool {
        self.mini_visible
    }

    pub(crate) fn nav_shift_slot(&self) -> Option<Slot<Matrix>> {
        self.nav_shift_slot
    }

    #[cfg(test)]
    pub(crate) fn mini_shift_slot(&self) -> Option<Slot<Matrix>> {
        self.mini_shift_slot
    }

    pub(crate) fn mini_matrix_slot(&self) -> Option<Slot<Matrix>> {
        self.mini_matrix_slot
    }

    pub(crate) fn mini_playback_slot(&self) -> Option<Slot<[f32; 4]>> {
        self.mini_playback_slot
    }

    pub(crate) fn capture_hide_slot(&self) -> Option<Slot<Matrix>> {
        self.capture_hide_slot
    }

    pub(crate) fn search_header_hide_slot(&self) -> Option<Slot<Matrix>> {
        self.search_header_hide_slot
    }

    pub(crate) fn cover_overlay_slots(&self) -> Option<CoverOverlaySlots> {
        self.cover_overlay_slots
    }

    /// Snaps transient card hover/press scales and hover-only buttons to resting
    /// state during offscreen page capture, then restores them afterwards.
    pub(crate) fn set_capture_clean(&self, engine: &mut UiEngine, active: bool) -> Result<()> {
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(());
            };
            if let Ok(f) = bridge.get::<_, Function<'_>>("setCaptureClean") {
                let _: rquickjs::Value<'_> = f.call((active,))?;
            }
            Ok(())
        })
    }

    /// Loads or clears the pure-TS `<CoverTransitionOverlay>` decoration payload
    /// from the TS decor registry (`[instanceKey, mediaKey, assetKey]`).
    pub(crate) fn set_cover_overlay_payload(
        &self,
        engine: &mut UiEngine,
        keys: Option<&[&str]>,
        fallback_size: Option<[f32; 3]>,
    ) -> Result<bool> {
        let owned_keys: Option<Vec<String>> = keys.map(|list| {
            list.iter()
                .filter(|k| !k.is_empty())
                .map(|k| (*k).to_owned())
                .collect()
        });
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(false);
            };
            let Ok(f) = bridge.get::<_, Function<'_>>("setCoverOverlayPayload") else {
                return Ok(false);
            };
            let js_keys: rquickjs::Value<'_> = match owned_keys {
                Some(ref list) => {
                    let arr = Array::new(ctx.clone())?;
                    for (idx, k) in list.iter().enumerate() {
                        arr.set(idx, k.as_str())?;
                    }
                    arr.into_value()
                }
                None => rquickjs::Value::new_null(ctx.clone()),
            };
            let js_fallback: rquickjs::Value<'_> = match fallback_size {
                Some([w, h, r]) => {
                    let obj = Object::new(ctx.clone())?;
                    obj.set("width", w)?;
                    obj.set("height", h)?;
                    obj.set("radius", r)?;
                    obj.into_value()
                }
                None => rquickjs::Value::new_null(ctx.clone()),
            };
            f.call((js_keys, js_fallback))
        })
    }

    pub(crate) fn page_backdrop_hide_slot(&self) -> Option<Slot<Matrix>> {
        self.page_backdrop_hide_slot
    }

    pub(crate) fn search_leaving_snapshot_slot(
        &self,
    ) -> Option<Slot<Option<lim_ui_core::skia_safe::Image>>> {
        self.search_leaving_snapshot_slot
    }

    pub(crate) fn take_pending_toast(&self) -> Option<String> {
        self.pending_toast.borrow_mut().take()
    }

    pub(crate) fn overlay_active(&self) -> bool {
        self.update_active
            || self.ts_overlay_active
            || self.action_banner_active
            || self.toast_active
    }

    #[cfg(test)]
    pub(crate) fn overlay_closing(&self) -> bool {
        self.update_closing
            || self.ts_overlay_closing
            || self.action_banner_closing
            || self.toast_closing
    }

    #[cfg(test)]
    pub(crate) fn toast_closing(&self) -> bool {
        self.toast_closing
    }

    #[cfg(test)]
    pub(crate) fn drawer_open(&self) -> bool {
        self.drawer_open
    }

    pub(crate) fn drawer_split(&self) -> bool {
        self.drawer_split
    }

    pub(crate) fn drawer_scroll_id(&self) -> Option<u32> {
        self.drawer_scroll_id
    }

    #[cfg(test)]
    pub(crate) fn update_closing(&self) -> bool {
        self.update_closing
    }

    #[cfg(test)]
    pub(crate) fn page_transition_slots(&self) -> Option<PageTransitionSlots> {
        self.page_transition_slots
    }

    #[cfg(test)]
    pub(crate) fn sheet_slots(&self) -> Option<SheetSlots> {
        self.sheet_slots
    }

    pub(crate) fn clear_transition_mask(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(());
            };
            if let Ok(f) = bridge.get::<_, Function<'_>>("clearTransitionMask") {
                let _: rquickjs::Value<'_> = f.call(())?;
            }
            Ok(())
        })?;
        self.animating = false;
        Ok(())
    }

    pub(crate) fn take_ui_intents(&self) -> Vec<crate::bindings::ui_intents::UiIntent> {
        self.ui_intents.borrow_mut().take_all()
    }

    pub(crate) fn take_drawer_anchor(&self, section: &str) -> Option<[f32; 4]> {
        self.ui_intents.borrow_mut().take_drawer_anchor(section)
    }

    #[cfg(test)]
    pub(crate) fn push_ui_intent_for_test(&self, intent: crate::bindings::ui_intents::UiIntent) {
        self.ui_intents.borrow_mut().push_for_test(intent);
    }

    /// Synchronously pushes post-layout `pageScrollable` into `ChromeStore` only
    /// when the laid-out scroll bounds disagree with the last dispatched value.
    pub(crate) fn dispatch_page_scrollable(
        &mut self,
        engine: &mut UiEngine,
        scrollable: bool,
    ) -> Result<bool> {
        if self.last_page_scrollable == Some(scrollable) {
            return Ok(false);
        }
        let handle = self.vm.engine();
        let shell = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(None);
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("syncPageScrollable") else {
                return Ok(None);
            };
            let _: rquickjs::Value<'_> = handler.call((scrollable,))?;
            Ok(ShellMotionSnapshot::read_from_bridge(&bridge, &handle))
        })?;
        self.last_page_scrollable = Some(scrollable);
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(true)
    }

    pub(crate) fn dispatch_scroll_events(
        &self,
        engine: &mut UiEngine,
        events: &[lim_scroll_store::ScrollStateEvent],
    ) -> Result<bool> {
        if events.is_empty() {
            return Ok(false);
        }
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(false);
            };
            lim_scroll_rquickjs::dispatch_scroll_events_in_ctx(ctx, &bridge, events)
        })
    }

    pub(crate) fn dispatch_text_input_host_event(
        &self,
        engine: &mut UiEngine,
        kind: &str,
        controller_id: u32,
    ) -> Result<bool> {
        let kind = kind.to_owned();
        self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok(false);
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("dispatchTextInputHostEvent") else {
                return Ok(false);
            };
            let event = Object::new(ctx.clone())?;
            event.set("kind", kind)?;
            event.set("controllerId", controller_id)?;
            handler.call((event,))
        })
    }

    pub(crate) fn dispatch_menu_key(&mut self, engine: &mut UiEngine, key: &str) -> Result<bool> {
        let handle = self.vm.engine();
        let (handled, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let Ok(handler) = bridge.get::<_, Function<'_>>("dispatchMenuKey") else {
                return Ok((false, None));
            };
            let handled: bool = handler.call((key,))?;
            let shell = if handled {
                ShellMotionSnapshot::read_from_bridge(&bridge, &handle)
            } else {
                None
            };
            Ok((handled, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(handled)
    }

    pub(crate) fn dispatch_interaction(
        &mut self,
        engine: &mut UiEngine,
        intent: &InteractionIntent<'_>,
    ) -> Result<bool> {
        let handle = self.vm.engine();
        let (handled, shell) = self.call(engine, |ctx, _| {
            let Ok(bridge) = ctx.globals().get::<_, Object<'_>>("__lim_interactions") else {
                return Ok((false, None));
            };
            let outcome = lim_app_interaction_rquickjs::dispatch_standard_intent_in_ctx(
                ctx, &bridge, &handle, intent,
            )?;
            let handled = outcome.is_some_and(|o| o.handled);
            let shell = if handled {
                ShellMotionSnapshot::read_from_bridge(&bridge, &handle)
            } else {
                None
            };
            Ok((handled, shell))
        })?;
        if let Some(snap) = shell {
            self.apply_shell_motion_snapshot(snap);
        }
        Ok(handled)
    }

    pub(crate) fn program(&self) -> crate::bindings::Program {
        crate::bindings::Program::for_owner(self.vm.clone())
    }

    fn call<T>(
        &self,
        engine: &mut UiEngine,
        f: impl for<'js> FnOnce(&Ctx<'js>, Object<'js>) -> rquickjs::Result<T>,
    ) -> Result<T> {
        enum Outcome<T> {
            Done(Result<T>),
            Panic(Box<dyn Any + Send>),
        }
        let handle = self.vm.engine();
        // Reuse the standard `lim-host-rquickjs` engine swap adapter while
        // also catching Rust unwinds so the external `UiEngine` is always
        // swapped back even if a panic occurs inside QuickJS bindings.
        let outcome = lim_host_rquickjs::with_swapped_engine(handle, engine, || {
            Ok::<_, std::convert::Infallible>(
                match catch_unwind(AssertUnwindSafe(|| -> Result<T> {
                    let value = {
                        let _phase = handle.enter_phase(EnginePhase::Script)?;
                        #[cfg(test)]
                        crate::bindings::JS_ENTRIES.set(crate::bindings::JS_ENTRIES.get() + 1);
                        self.vm.with_ctx(|ctx| {
                            ctx.globals()
                                .get("__app")
                                .and_then(|app| f(&ctx, app))
                                .catch(&ctx)
                                .map_err(|e| anyhow!("MiaoBili Signals: {e}"))
                        })?
                    };
                    self.vm.drain_jobs()?;
                    Ok(value)
                })) {
                    Ok(res) => Outcome::Done(res),
                    Err(panic) => Outcome::Panic(panic),
                },
            )
        })
        .map_err(|e| anyhow!("{e}"))?;
        self.motion_store
            .borrow_mut()
            .anchor_runs(crate::motion::now());
        match outcome {
            Outcome::Done(res) => res,
            Outcome::Panic(panic) => resume_unwind(panic),
        }
    }

    /// Update the committed tree without serializing any engine handles.
    pub(crate) fn present(
        &self,
        engine: &mut UiEngine,
        input: &Value,
    ) -> Result<crate::bindings::view::Mounted> {
        use crate::bindings::view::Mounted;
        let handle = self.vm.engine();
        #[cfg(test)]
        crate::bindings::ENCODINGS.set(crate::bindings::ENCODINGS.get() + 1);
        let data = serde_json::to_vec(input)?;
        self.call(engine, |ctx, app| {
            let output: Object = app
                .get::<_, Function>("present")?
                .call((ctx.json_parse(data)?,))?;
            let read = |value| {
                handle
                    .extract_node_id(&value)
                    .map_err(|e| Exception::throw_message(ctx, &e.to_string()))
            };
            let json = ctx
                .json_stringify(output.get::<_, Object>("view")?)?
                .ok_or(rquickjs::Error::Unknown)?
                .to_string()?;
            let view: crate::bindings::view::Composition =
                serde_json::from_str(&json).map_err(|e| {
                    Exception::throw_message(ctx, &format!("invalid widget props: {e}"))
                })?;
            if let Ok(Some(msg)) = output.get::<_, Option<String>>("pendingToast")
                && !msg.is_empty()
            {
                *self.pending_toast.borrow_mut() = Some(msg);
            }
            Ok(Mounted {
                view,
                backdrop: read(output.get("backdrop")?)?,
                foreground: read(output.get("foreground")?)?,
            })
        })
    }

    pub fn update(
        &mut self,
        engine: &mut UiEngine,
        viewport: ViewportId,
        root: NodeId,
        state: &Value,
    ) -> Result<Layout> {
        let _scope = lim_ui_core::profile::scope("Signals");
        ensure!(
            engine.viewport_root(viewport)? == root,
            "expected LIM viewport {} root",
            viewport.0
        );
        let handle = self.vm.engine();
        #[cfg(test)]
        crate::bindings::ENCODINGS.set(crate::bindings::ENCODINGS.get() + 1);
        let json = serde_json::to_vec(state)?;
        let now = crate::motion::elapsed(&self.clock).as_secs_f64() * 1000.0;
        struct ShellSync {
            layout: Layout,
            animating: bool,
            nav_inspect: NavInspect,
            nav_active: bool,
            mini_visible: bool,
            nav_shift_slot: Slot<Matrix>,
            mini_shift_slot: Slot<Matrix>,
            mini_matrix_slot: Slot<Matrix>,
            mini_playback_slot: Option<Slot<[f32; 4]>>,
            capture_hide_slot: Option<Slot<Matrix>>,
            search_header_hide_slot: Option<Slot<Matrix>>,
            page_backdrop_hide_slot: Option<Slot<Matrix>>,
            cover_overlay_slots: Option<CoverOverlaySlots>,
            search_leaving_snapshot_slot: Option<Slot<Option<lim_ui_core::skia_safe::Image>>>,
            update_active: bool,
            update_closing: bool,
            ts_overlay_open: bool,
            ts_overlay_kind: Option<TsOverlayKind>,
            ts_overlay_active: bool,
            ts_overlay_closing: bool,
            ts_overlay_root: Option<NodeId>,
            drawer_open: bool,
            drawer_split: bool,
            drawer_scroll_id: Option<u32>,
            action_banner_active: bool,
            action_banner_closing: bool,
            toast_active: bool,
            toast_closing: bool,
            pending_toast: Option<String>,
            presentation: PresentationSlots,
            page_transition_slots: PageTransitionSlots,
            #[cfg(test)]
            sheet_slots: SheetSlots,
        }
        let sync = self.call(engine, |ctx, app| {
            let update: Function = app.get("update")?;
            let result: Object = update.call((
                viewport.0,
                handle.wrap_node_id(ctx, root)?,
                ctx.json_parse(json)?,
                now,
                cfg!(target_os = "android"),
            ))?;
            let mount = |name: &str| {
                handle
                    .extract_node_id(&result.get(name)?)
                    .map_err(|e| Exception::throw_message(ctx, &e.to_string()))
            };
            let rect: Object = result.get("rect")?;
            let nav_obj: Object = result.get("navInspect")?;
            let nav_inspect = NavInspect {
                tracking: nav_obj.get("tracking")?,
                selection: nav_obj.get("selection")?,
                position: nav_obj.get("position")?,
                lift: nav_obj.get("lift")?,
                shown: nav_obj.get("shown")?,
            };
            let nav_shift_slot = handle
                .extract_slot_matrix(&result.get("navShiftSlot")?)
                .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?;
            let mini_shift_slot = handle
                .extract_slot_matrix(&result.get("miniShiftSlot")?)
                .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?;
            let mini_matrix_slot = handle
                .extract_slot_matrix(&result.get("miniMatrixSlot")?)
                .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?;
            let mini_playback_slot = result
                .get::<_, Option<rquickjs::Value>>("miniPlaybackSlot")
                .ok()
                .flatten()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .and_then(|v| handle.extract_slot_vec4(&v).ok());
            let capture_hide_slot = result
                .get::<_, Option<rquickjs::Value>>("captureHideSlot")
                .ok()
                .flatten()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .and_then(|v| handle.extract_slot_matrix(&v).ok());
            let search_header_hide_slot = result
                .get::<_, Option<rquickjs::Value>>("searchHeaderHideSlot")
                .ok()
                .flatten()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .and_then(|v| handle.extract_slot_matrix(&v).ok());
            let page_backdrop_hide_slot = result
                .get::<_, Option<rquickjs::Value>>("pageBackdropHideSlot")
                .ok()
                .flatten()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .and_then(|v| handle.extract_slot_matrix(&v).ok());
            let cover_overlay_slots = result
                .get::<_, Option<Object>>("coverOverlaySlots")
                .ok()
                .flatten()
                .and_then(|c| {
                    Some(CoverOverlaySlots {
                        #[cfg(test)]
                        frame_alpha: handle
                            .extract_slot_scalar(&c.get("frameAlphaSlot").ok()?)
                            .ok()?,
                        start_image: handle
                            .extract_slot_image(&c.get("startImageSlot").ok()?)
                            .ok()?,
                        start_alpha: handle
                            .extract_slot_scalar(&c.get("startAlphaSlot").ok()?)
                            .ok()?,
                        cover_image: handle
                            .extract_slot_image(&c.get("coverImageSlot").ok()?)
                            .ok()?,
                        cover_alpha: handle
                            .extract_slot_scalar(&c.get("coverAlphaSlot").ok()?)
                            .ok()?,
                        #[cfg(test)]
                        decor_alpha: handle
                            .extract_slot_scalar(&c.get("decorAlphaSlot").ok()?)
                            .ok()?,
                        #[cfg(test)]
                        reading_alpha: handle
                            .extract_slot_scalar(&c.get("readingAlphaSlot").ok()?)
                            .ok()?,
                    })
                });
            let search_leaving_snapshot_slot = result
                .get::<_, Option<rquickjs::Value>>("searchLeavingSnapshotSlot")
                .ok()
                .flatten()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .and_then(|v| handle.extract_slot_image(&v).ok());
            let page_transition_slots = {
                let p_obj: Object = result.get("pageTransitionSlots")?;
                PageTransitionSlots {
                    #[cfg(test)]
                    incoming_opacity: handle
                        .extract_slot_scalar(&p_obj.get("incomingOpacity")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                    incoming_translation: handle
                        .extract_slot_matrix(&p_obj.get("incomingTranslation")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                    #[cfg(test)]
                    outgoing_opacity: handle
                        .extract_slot_scalar(&p_obj.get("outgoingOpacity")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                    outgoing_translation: handle
                        .extract_slot_matrix(&p_obj.get("outgoingTranslation")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                }
            };
            #[cfg(test)]
            let sheet_slots = {
                let s_obj: Object = result.get("sheetSlots")?;
                SheetSlots {
                    enter_matrix: handle
                        .extract_slot_matrix(&s_obj.get("enterMatrix")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                    enter_opacity: handle
                        .extract_slot_scalar(&s_obj.get("enterOpacity")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                    leave_matrix: handle
                        .extract_slot_matrix(&s_obj.get("leaveMatrix")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                    leave_opacity: handle
                        .extract_slot_scalar(&s_obj.get("leaveOpacity")?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?,
                }
            };
            let t: Object = result.get("transitionInputs")?;
            let m: Object = result.get("motionSlots")?;
            let q: Object = result.get("searchSlots")?;
            macro_rules! slot {
                ($o:ident,$k:literal,$f:ident) => {
                    handle
                        .$f(&$o.get($k)?)
                        .map_err(|e| Exception::throw_message(ctx, &e.to_string()))?
                };
            }
            let presentation = PresentationSlots {
                elapsed: slot!(t, "elapsed", extract_slot_vec2),
                page: slot!(t, "page", extract_slot_scalar),
                sheet: slot!(t, "sheet", extract_slot_scalar),
                fullscreen_rect: slot!(t, "fullscreenRect", extract_slot_vec4),
                fullscreen_state: slot!(t, "fullscreenState", extract_slot_vec4),
                rect: slot!(m, "rect", extract_slot_vec4),
                image: slot!(m, "image", extract_slot_vec4),
                clip: slot!(m, "clip", extract_slot_vec4),
                weights: slot!(m, "weights", extract_slot_vec4),
                detail: slot!(m, "detail", extract_slot_vec4),
                composite: slot!(m, "composite", extract_slot_vec2),
                #[cfg(test)]
                search_rect: slot!(q, "rect", extract_slot_vec4),
                #[cfg(test)]
                search_initial: slot!(q, "initial", extract_slot_vec4),
                #[cfg(test)]
                search_progress: slot!(q, "progress", extract_slot_scalar),
                #[cfg(test)]
                search_text_shift: slot!(q, "textShift", extract_slot_matrix),
                #[cfg(test)]
                search_chrome_shift: slot!(q, "chromeShift", extract_slot_matrix),
                search_dest: slot!(q, "dest", extract_slot_vec4),
                search_visual: slot!(q, "visual", extract_slot_vec4),
                search_clock: slot!(q, "clock", extract_slot_scalar),
                #[cfg(test)]
                search_overlay_hide: slot!(q, "overlayHide", extract_slot_matrix),
                search_body_shift: slot!(q, "bodyShift", extract_slot_matrix),
                search_body_alpha: slot!(q, "bodyAlpha", extract_slot_scalar),
                #[cfg(test)]
                search_alpha: slot!(q, "alpha", extract_slot_vec4),
                background: slot!(q, "background", extract_slot_scalar),
                #[cfg(any(test, target_os = "android"))]
                text_alpha: slot!(q, "textAlpha", extract_slot_scalar),
                focus_rect: slot!(result, "focusRect", extract_slot_vec4),
                #[cfg(test)]
                focus_outline: slot!(result, "focusOutline", extract_slot_vec4),
            };
            let layout = Layout {
                body: mount("body")?,
                outgoing: mount("outgoing")?,
                motion: Motion::read(result.get("motion")?)?,
                chrome: mount("chrome")?,
                overlay: mount("overlay")?,
                x: rect.get("x")?,
                y: rect.get("y")?,
                w: rect.get("width")?,
                h: rect.get("height")?,
                dark: result.get("dark")?,
                panel_width: result.get("panelWidth")?,
                #[cfg(test)]
                view: result.get("view")?,
            };
            Ok(ShellSync {
                layout,
                animating: result.get("animating")?,
                nav_inspect,
                nav_active: result.get("navActive")?,
                mini_visible: result.get("miniVisible")?,
                nav_shift_slot,
                mini_shift_slot,
                mini_matrix_slot,
                mini_playback_slot,
                capture_hide_slot,
                search_header_hide_slot,
                page_backdrop_hide_slot,
                cover_overlay_slots,
                search_leaving_snapshot_slot,
                update_active: result.get("updateActive")?,
                update_closing: result.get("updateClosing")?,
                ts_overlay_open: result.get("tsOverlayOpen").unwrap_or(false),
                ts_overlay_kind: result
                    .get::<_, Option<String>>("tsOverlayKind")
                    .ok()
                    .flatten()
                    .and_then(|raw| TsOverlayKind::from_str(&raw)),
                ts_overlay_active: result.get("tsOverlayActive").unwrap_or(false),
                ts_overlay_closing: result.get("tsOverlayClosing").unwrap_or(false),
                ts_overlay_root: result
                    .get::<_, Option<rquickjs::Value>>("tsOverlayRoot")
                    .ok()
                    .flatten()
                    .filter(|v| !v.is_null() && !v.is_undefined())
                    .and_then(|v| handle.extract_node_id(&v).ok()),
                drawer_open: result.get("drawerOpen").unwrap_or(false),
                drawer_split: result.get("drawerSplit").unwrap_or(false),
                drawer_scroll_id: result.get::<_, Option<u32>>("drawerScrollId").ok().flatten(),
                action_banner_active: result.get("actionBannerActive").unwrap_or(false),
                action_banner_closing: result.get("actionBannerClosing").unwrap_or(false),
                toast_active: result.get("toastActive").unwrap_or(false),
                toast_closing: result.get("toastClosing").unwrap_or(false),
                pending_toast: result
                    .get::<_, Option<String>>("pendingToast")
                    .ok()
                    .flatten()
                    .filter(|s| !s.is_empty()),
                presentation,
                page_transition_slots,
                #[cfg(test)]
                sheet_slots,
            })
        })?;
        #[cfg(test)]
        {
            self.update_calls = self.update_calls.saturating_add(1);
        }
        self.animating = sync.animating || sync.layout.motion.kind != "none";
        self.nav_inspect = sync.nav_inspect;
        self.nav_active = sync.nav_active;
        self.mini_visible = sync.mini_visible;
        self.nav_shift_slot = Some(sync.nav_shift_slot);
        self.mini_shift_slot = Some(sync.mini_shift_slot);
        self.mini_matrix_slot = Some(sync.mini_matrix_slot);
        self.mini_playback_slot = sync.mini_playback_slot;
        self.capture_hide_slot = sync.capture_hide_slot;
        self.search_header_hide_slot = sync.search_header_hide_slot;
        self.page_backdrop_hide_slot = sync.page_backdrop_hide_slot;
        self.cover_overlay_slots = sync.cover_overlay_slots;
        self.search_leaving_snapshot_slot = sync.search_leaving_snapshot_slot;
        self.update_active = sync.update_active;
        self.update_closing = sync.update_closing;
        self.ts_overlay_open = sync.ts_overlay_open;
        self.ts_overlay_kind = sync.ts_overlay_kind;
        self.ts_overlay_active = sync.ts_overlay_active;
        self.ts_overlay_closing = sync.ts_overlay_closing;
        self.ts_overlay_root = if sync.ts_overlay_open {
            sync.ts_overlay_root
        } else {
            None
        };
        self.drawer_open = sync.drawer_open;
        self.drawer_split = sync.drawer_split;
        self.drawer_scroll_id = sync.drawer_scroll_id;
        self.action_banner_active = sync.action_banner_active;
        self.action_banner_closing = sync.action_banner_closing;
        self.toast_active = sync.toast_active;
        self.toast_closing = sync.toast_closing;
        if let Some(msg) = sync.pending_toast {
            *self.pending_toast.borrow_mut() = Some(msg);
        }
        self.page_transition_slots = Some(sync.page_transition_slots);
        #[cfg(test)]
        {
            self.sheet_slots = Some(sync.sheet_slots);
        }
        self.presentation = Some(sync.presentation);
        if let Some(scrollable) = state["chrome"]["pageScrollable"].as_bool() {
            self.last_page_scrollable = Some(scrollable);
        }
        self.motion_store.borrow_mut().sync_mappings(engine)?;
        let mut layout = sync.layout;
        self.sample(engine, &mut layout.motion)?;
        Ok(layout)
    }

    /// Request another frame while the shell is moving or shows activity.
    pub(crate) fn animating(&self) -> bool {
        self.animating
    }

    pub fn unmount(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.call(engine, |_, app| {
            app.get::<_, Function>("unmount")?.call::<_, ()>(())
        })?;
        self.ui_intents.borrow_mut().clear();
        self.text_input_bridge.borrow_mut().clear();
        self.media_images
            .borrow_mut()
            .retain_lease_scopes(&HashSet::new());
        self.gallery_surface.borrow_mut().clear_bindings();
        self.stage_surface.borrow_mut().clear_bindings();
        self.callbacks.borrow_mut().clear();
        self.deadlines.clear();
        self.presentation = None;
        self.focused = None;
        self.extension_panel_host.borrow_mut().clear_pictures();
        self.a11y_store.borrow_mut().tree_mut().set_focus(None);
        self.primary_scroll_id.set(None);
        self.animating = false;
        self.nav_inspect = NavInspect::default();
        self.nav_active = false;
        self.mini_visible = false;
        self.nav_shift_slot = None;
        self.mini_shift_slot = None;
        self.mini_matrix_slot = None;
        self.mini_playback_slot = None;
        self.capture_hide_slot = None;
        self.search_header_hide_slot = None;
        self.page_backdrop_hide_slot = None;
        self.cover_overlay_slots = None;
        self.search_leaving_snapshot_slot = None;
        self.update_active = false;
        self.update_closing = false;
        self.ts_overlay_open = false;
        self.ts_overlay_kind = None;
        self.ts_overlay_active = false;
        self.ts_overlay_closing = false;
        self.ts_overlay_root = None;
        self.drawer_open = false;
        self.drawer_split = false;
        self.drawer_scroll_id = None;
        self.action_banner_active = false;
        self.action_banner_closing = false;
        self.toast_active = false;
        self.toast_closing = false;
        *self.pending_toast.borrow_mut() = None;
        self.page_transition_slots = None;
        #[cfg(test)]
        {
            self.sheet_slots = None;
        }
        self.last_page_scrollable = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_ui_core::{Background, RepaintRegion, ReplayRequest, skia_safe as sk};
    use serde_json::json;

    const TEST_VP: ViewportId = ViewportId(0);

    fn scene() -> Result<(Script, UiEngine, NodeId, Value)> {
        let mut engine = UiEngine::new();
        let root =
            engine.create_viewport(TEST_VP, sk::Size::new(390., 844.), 1., Default::default())?;
        Ok((
            Script::new()?,
            engine,
            root,
            json!({
                "w":390, "h":844, "dpr":1, "top":51, "bottom":56, "mini":0,
                "route":"home", "params":null, "settings":{"themeMode":"system"},
                "systemDark":false, "fullscreen":false, "reduced":false, "loading":false
            }),
        ))
    }

    #[test]
    fn presentation_lifecycle_returns_to_baseline() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        let initial = engine.slot_count();
        let resources = script.resource_stats();
        for cycle in 0..100 {
            for (route, kind, elapsed) in [
                ("home", "none", 0),
                ("search", "none", 0),
                ("home", "none", 0),
                ("search", "none", 0),
                ("home", "none", 0),
                ("detail", "cover-in", 0),
                ("detail", "cover-in", 160),
                ("home", "cover-out", 0),
                ("detail", "fullscreen-in", 64),
                ("detail", "fullscreen-out", 0),
                ("home", "none", 0),
            ] {
                state["route"] = json!(route);
                state["fullscreen"] = json!(kind == "fullscreen-in");
                state["transition"] = json!({"kind":kind,"from":[24,64,128,72],"to":[0,0,390,220],"elapsedMs":elapsed,"coverImageSize":[160,90],"image":[160,90]});
                script.update(&mut engine, TEST_VP, root, &state)?;
            }
            script.unmount(&mut engine)?;
            let motion = script.motion_store.borrow();
            assert_eq!(
                (
                    motion.total_controllers(),
                    motion.mapping_count(),
                    motion.clock_count(),
                    motion.pending_settled_count()
                ),
                (0, 0, 0, 0),
                "cycle {cycle}"
            );
            assert_eq!(engine.slot_count(), initial, "cycle {cycle}");
            assert_eq!(script.resource_stats(), resources, "cycle {cycle}");
            assert!(script.callbacks.borrow().is_empty() && script.deadlines.next().is_none());
            assert!(
                script.scroll_store.borrow().is_empty()
                    && !script.scroll_store.borrow().has_pending_events()
            );
            assert!(engine.children(root)?.is_empty());
        }
        eprintln!(
            "LIFETIME cycles=100 controllers=0 mappings=0 clocks=0 events=0 deadlines=0 slot_delta=0 resource_delta=0"
        );
        Ok(())
    }

    #[test]
    fn native_children_survive_navigation_and_resize() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        let home = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(home.view, "home");
        assert_eq!([home.x, home.y, home.w, home.h], [16., 67., 358., 721.]);
        let parents = [home.body, home.chrome, home.overlay];
        let mut widgets = Vec::new();
        for parent in parents {
            assert!(engine.children(parent)?.is_empty());
            let widget = engine.create_node(TEST_VP, Default::default(), Default::default())?;
            engine.append_child(parent, widget)?;
            widgets.push(widget);
        }

        state["w"] = json!(1280);
        state["h"] = json!(800);
        state["dpr"] = json!(2);
        state["top"] = json!(61);
        state["bottom"] = json!(0);
        state["mini"] = json!(70);
        state["systemDark"] = json!(true);
        state["route"] = json!("history");
        let history = script.update(&mut engine, TEST_VP, root, &state)?;
        assert!(history.dark);
        assert_eq!(history.view, "library");
        assert_eq!(
            [history.x, history.y, history.w, history.h],
            [32., 93., 1216., 707.]
        );
        assert_eq!([history.body, history.chrome, history.overlay], parents);
        for (parent, widget) in parents.into_iter().zip(widgets) {
            let l = engine.layout(parent)?;
            assert_eq!(
                [l.location.x, l.location.y, l.size.width, l.size.height],
                [0., 0., 1280., 800.]
            );
            assert_eq!(engine.children(parent)?, &[widget]);
            engine.remove_node(widget)?;
        }
        state["route"] = json!("detail");
        state["mini"] = json!(0);
        let watch = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(watch.view, "watch");
        assert_eq!([watch.x, watch.y, watch.w, watch.h], [0., 61., 1280., 739.]);
        assert!(script.animating());
        state["reduced"] = json!(true);
        script.update(&mut engine, TEST_VP, root, &state)?;
        assert!(!script.animating());
        script.unmount(&mut engine)?;
        assert!(engine.children(root)?.is_empty());
        assert_eq!(engine.slot_count(), 0);
        Ok(())
    }

    #[test]
    fn search_and_retry_are_live_sections_with_scoped_handles() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        state["route"] = json!("search");
        script.update(&mut engine, TEST_VP, root, &state)?;
        let search_data = |idle: bool, suggest: bool| {
            json!({
                "idle": idle, "linkPage": false, "fallback": false, "discovery": idle && !suggest,
                "query": if idle { "" } else { "词" }, "draft": if suggest { "词" } else { "" },
                "editing": suggest, "composing": false, "activeTab": "video",
                "tabs": [{"id": "video", "label": "视频", "active": true}],
                "filtersOpen": false, "hasActiveFilters": false, "filterRows": [],
                "resetLabel": "重置筛选", "resetEmptyLabel": "重置筛选条件",
                "statusText": "", "emptyText": "没有找到相关视频",
                "loading": false, "pending": false, "hasMore": false,
                "historyEnabled": true, "showDiscovery": true,
                "history": ["历史词"], "hot": [{"rank": 1, "keyword": "热搜", "showName": "热搜"}],
                "suggestions": if suggest { json!(["词条"]) } else { json!([]) },
                "activeSuggestion": null, "showSuggestions": suggest,
                "directJump": null, "linkFallback": null, "issues": [],
                "videos": [], "users": [], "pgc": [], "live": [],
                "imeHeight": 0, "coarse": false, "initialScrollY": 0
            })
        };
        let mut p = json!({"w":390,"h":844,"route":"search","viewportHeight":844,"generation":"1","loading":false,
          "failed":false,"snapshot":{"frame":{"x":16,"y":0,"width":358,"height":844,"top":0,"bottom":0},"searchData":search_data(true, false)}});
        let history = script.present(&mut engine, &p)?;
        assert_eq!(history.view.surface, crate::bindings::view::Surface::Scroll);
        let owner = script.program();
        let event = |e: Value| -> Result<Value> {
            owner.dispatch_batch::<()>(&e)?;
            owner.take_effects(&())
        };
        assert_eq!(
            event(json!({"type":"edit","page":1,"text":"词","direct":false,"composing":false}))?["delayMs"],
            200
        );
        event(json!({"type":"due","focused":true,"page":1,"text":"词"}))?;
        let suggestions = event(
            json!({"type":"complete","results":[{"id":1,"Ok":{"term":"词","items":["词条"]}}]}),
        )?;
        assert_eq!(suggestions["suggestions"]["items"], json!(["词条"]));
        p["snapshot"]["searchData"] = search_data(true, true);
        let _suggest = script.present(&mut engine, &p)?;
        p["snapshot"]["searchData"] = search_data(false, false);
        let _results = script.present(&mut engine, &p)?;

        // Live & Detail routes mount purely in TS Signals with zero legacy rows.
        p["route"] = json!("live");
        let live = script.present(&mut engine, &p)?;
        assert_eq!(live.view.surface, crate::bindings::view::Surface::Scroll);

        p["route"] = json!("detail");
        let watch = script.present(&mut engine, &p)?;
        assert_eq!(watch.view.surface, crate::bindings::view::Surface::Stage);
        script.unmount(&mut engine)?;
        assert!(engine.children(root)?.is_empty());
        assert_eq!(engine.slot_count(), 0);
        Ok(())
    }

    #[test]
    fn pure_ts_route_sheets_mount_nested_relations_and_lightbox_cleanly() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        state["sheets"] = json!([]);
        let _warm = script.update(&mut engine, TEST_VP, root, &state)?;
        let base_stats = script.resource_stats();
        let mut parent = json!({
            "widget": "relations",
            "id": "18446744073709551611",
            "phase": "current",
            "own": true,
            "spaceData": {
                "mid": 10001,
                "isSelf": true,
                "isAuthenticated": true,
                "activeTab": "following",
                "profile": {
                    "mid": 10001,
                    "name": "Tester",
                    "sign": "",
                    "avatarAsset": null,
                    "bannerAsset": null,
                    "followingCount": 2,
                    "followerCount": 1,
                    "isFollowed": false,
                    "isBlocked": false,
                    "isSelf": true
                },
                "profileBlocked": false,
                "profileError": false,
                "feedError": false,
                "privacyHidden": false,
                "limitedByPrivacy": false,
                "standalone": false,
                "relationsKind": "following",
                "searchQuery": "",
                "clips": [],
                "dynamics": [],
                "folders": [],
                "relations": [{
                    "mid": 20002,
                    "name": "Friend",
                    "sign": "hi",
                    "avatarAsset": null,
                    "isFollowed": true,
                    "isMutual": false
                }],
                "hasMore": false,
                "loading": false,
                "pending": false,
                "appending": false,
                "coarse": false,
                "initialScrollY": 0,
                "scrollResetToken": 0,
                "loadFailure": null
            }
        });
        state["sheets"] = json!([parent]);
        let _first = script.update(&mut engine, TEST_VP, root, &state)?;
        let with_relations = script.resource_stats();
        assert_eq!(script.scroll_store().borrow().len(), 1);
        assert!(with_relations.pictures > base_stats.pictures);

        parent["phase"] = json!("parent");
        let mut photo = json!({
            "widget": "lightbox",
            "id": "18446744073709551612",
            "phase": "enter",
            "own": false,
            "imageViewerData": {
                "index": 0,
                "count": 1,
                "slides": [{
                    "index": 0,
                    "assetKey": "k0",
                    "width": 800,
                    "height": 600,
                    "caption": "pic"
                }],
                "anchored": false,
                "originalFailed": false,
                "hasDownloadUrl": true,
                "hasPostTarget": false,
                "coarse": false
            }
        });
        state["sheets"] = json!([parent, photo]);
        let _nested = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(script.gallery_surface().borrow().len(), 1);

        parent["phase"] = json!("current");
        photo["phase"] = json!("leave");
        state["sheets"] = json!([parent, photo]);
        let _back = script.update(&mut engine, TEST_VP, root, &state)?;

        state["sheets"] = json!([parent]);
        let _done = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(script.gallery_surface().borrow().len(), 0);

        state["sheets"] = json!([]);
        let _empty = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(script.scroll_store().borrow().len(), 0);
        assert_eq!(script.resource_stats(), base_stats);

        script.unmount(&mut engine)?;
        assert_eq!(engine.slot_count(), 0);
        Ok(())
    }

    #[test]
    fn actual_taffy_frame_and_idle_updates() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        state["bottom"] = json!(0);
        for (w, h, top, coarse, expected) in [
            (1280, 800, 61, false, [124., 93., 1124., 707.]),
            (1138, 711, 57, true, [108., 81., 1006., 630.]),
            (1600, 900, 61, false, [222., 93., 1248., 807.]),
            (390, 44, 51, true, [16., 44., 358., 0.]),
        ] {
            state["w"] = json!(w);
            state["h"] = json!(h);
            state["top"] = json!(top);
            state["coarse"] = json!(coarse);
            let page = script.update(&mut engine, TEST_VP, root, &state)?;
            assert_eq!([page.x, page.y, page.w, page.h], expected);
        }
        state["h"] = json!(844);
        state["route"] = json!("player");
        state["fullscreen"] = json!(true);
        state["top"] = json!(0);
        let full = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!([full.x, full.y, full.w, full.h], [0., 0., 390., 844.]);

        let before = engine.viewport_stats(TEST_VP)?;
        for position in 0..8 {
            state["params"] = json!({"position":position});
            let updated = script.update(&mut engine, TEST_VP, root, &state)?;
            assert_eq!(updated.body, full.body);
            engine.spatial_snapshot(TEST_VP)?;
        }
        let after = engine.viewport_stats(TEST_VP)?;
        assert_eq!(before.total_layout_passes, after.total_layout_passes);
        assert_eq!(before.total_plan_compiles, after.total_plan_compiles);
        script.unmount(&mut engine)?;
        Ok(())
    }

    #[test]
    fn raster_toast_activity_and_disposal() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        state["toast"] = json!("已添加到稍后再看 · Saved");
        state["loading"] = json!(true);
        state["reduced"] = json!(true);
        let layout = script.update(&mut engine, TEST_VP, root, &state)?;
        assert!(!script.animating());
        let mut surface = sk::surfaces::raster_n32_premul((390, 844)).unwrap();
        let frame = engine.prepare_frame(TEST_VP)?;
        frame.replay_frame(
            surface.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(sk::Color4f::new(0., 0., 0., 0.)),
            },
        )?;
        frame.commit_frame();
        let pix = surface.peek_pixels().unwrap();
        assert_eq!(pix.get_color((0, 0)), sk::Color::from_rgb(240, 240, 231));
        assert_eq!(pix.get_color((100, 51)), sk::Color::from_rgb(24, 26, 31));
        let text = (734..763).flat_map(|y| (100..290).map(move |x| (x, y)));
        assert!(text.clone().any(|pt| pix.get_color(pt).r() < 40));
        assert!(text.clone().any(|pt| pix.get_color(pt).r() == 255));
        state["toast"] = json!("更新成功");
        script.update(&mut engine, TEST_VP, root, &state)?;
        state["toast"] = json!("");
        state["loading"] = json!(false);
        let after = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(layout.overlay, after.overlay);
        assert!(engine.children(layout.overlay)?.is_empty());
        script.unmount(&mut engine)?;
        script.unmount(&mut engine)?;
        assert_eq!(engine.slot_count(), 0);
        assert_eq!(script.vm.engine().resource_stats()?, Default::default());
        assert_ne!(
            script.update(&mut engine, TEST_VP, root, &state)?.body,
            layout.body
        );
        script.unmount(&mut engine)?;
        Ok(())
    }

    #[test]
    fn outgoing_picture_is_inert_and_both_pages_animate() -> Result<()> {
        use lim_ui_core::{BoundsPolicy, DrawOp, Reactive, VisualSpec};
        fn sample(engine: &mut UiEngine) -> Result<sk::Color> {
            let mut surface = sk::surfaces::raster_n32_premul((390, 844)).unwrap();
            let frame = engine.prepare_frame(TEST_VP)?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color::BLACK.into()),
                },
            )?;
            frame.commit_frame();
            let result = surface.peek_pixels().unwrap().get_color((190, 200));
            Ok(result)
        }
        let (mut script, mut engine, root, mut state) = scene()?;
        let first = script.update(&mut engine, TEST_VP, root, &state)?;
        let mut pages = Vec::new();
        for (parent, color) in [
            (first.outgoing, sk::Color::RED),
            (first.body, sk::Color::BLUE),
        ] {
            let mut paint = sk::Paint::default();
            paint.set_color(color);
            let page = engine.create_node(
                TEST_VP,
                engine.style(parent)?.clone(),
                VisualSpec {
                    content: vec![DrawOp::Shape {
                        geometry: None,
                        paint: Reactive::Static(paint),
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            )?;
            engine.append_child(parent, page)?;
            pages.push(page);
        }
        state["route"] = json!("search");
        state["transition"] = json!({"kind":"page","elapsedMs":0});
        let start = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(start.outgoing, first.outgoing);
        assert_eq!(start.motion.outgoing_alpha, 1.);
        assert_eq!(sample(&mut engine)?, sk::Color::RED);
        state["transition"]["elapsedMs"] = json!(20);
        let page = script.update(&mut engine, TEST_VP, root, &state)?;
        let point = sk::Point::new(190., 200.);
        let snapshot = engine.spatial_snapshot(TEST_VP)?;
        for (id, expected) in [(page.outgoing, -5.8029), (page.body, 9.2957)] {
            let at = snapshot.map_point(Some(id), None, point)?;
            assert!((at.x - point.x - expected).abs() < 0.001);
        }
        let hits = snapshot.hit_test(point);
        assert!(hits.iter().any(|hit| hit.node == pages[1]));
        assert!(!hits.iter().any(|hit| hit.node == pages[0]));
        let mixed = sample(&mut engine)?;
        assert!(mixed.r() > 0 && mixed.b() > 0);
        state["transition"]["elapsedMs"] = json!(160);
        let end = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(end.motion.kind, "none");
        assert_eq!(sample(&mut engine)?, sk::Color::BLUE);

        state["route"] = json!("home");
        state["transition"] = json!({"kind":"page","elapsedMs":20,"back":true});
        let reverse = script.update(&mut engine, TEST_VP, root, &state)?;
        assert!(
            reverse.motion.back
                && reverse.motion.outgoing_dx > 0.
                && reverse.motion.incoming_dx < 0.
        );
        // No shared poster is supplied in this test. At the anchor's
        // position we should therefore see the page canvas during flight.
        state["route"] = json!("detail");
        state["transition"] = json!({
            "kind":"cover-in","from":[140,170,100,60],"to":[0,106,390,219],
            "image":[640,360],"elapsedMs":0
        });
        let canvas = sk::Color::from_rgb(240, 240, 231);
        script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(sample(&mut engine)?, canvas);
        state["transition"]["elapsedMs"] = json!(240);
        script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(sample(&mut engine)?, canvas);
        state["transition"]["elapsedMs"] = json!(320);
        script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(sample(&mut engine)?, sk::Color::BLUE);
        script.unmount(&mut engine)?;
        assert_eq!(engine.slot_count(), 0);
        Ok(())
    }

    #[test]
    fn motion_rectangles_cross_quickjs_in_logical_units() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        let initial = script.update(&mut engine, TEST_VP, root, &state)?;
        state["route"] = json!("detail");
        state["bottom"] = json!(0);
        state["transition"] = json!({
            "kind":"cover-in","elapsedMs":40,
            "from":[14,422.5,120,67.5],"to":[0,106.1875,390,219.375],"image":[640,360]
        });
        let cover = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(cover.motion.kind, "cover-in");
        assert_eq!(cover.motion.fullscreen_progress, None);
        assert_eq!(cover.motion.clip, Some([0., 51., 390., 793.]));
        let rect = cover.motion.rect.unwrap();
        assert!((rect[1] - 270.1586).abs() < 0.001);
        assert!((cover.motion.image.unwrap()[2] - 250.0365).abs() < 0.001);
        assert!(script.animating());

        state["fullscreen"] = json!(true);
        state["top"] = json!(0);
        state["transition"] = json!({"kind":"fullscreen-in","elapsedMs":40,
            "from":[0,106.1875,390,218.375],"to":[0,0,390,844]});
        let stage = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(stage.body, initial.body);
        assert_eq!(stage.motion.rect, Some([0., 54.828125, 390., 520.90625]));
        let progress = stage.motion.fullscreen_progress.unwrap();
        assert!((progress - 0.4835725).abs() < 0.00001);
        assert!(stage.motion.image.is_none());
        state["reduced"] = json!(true);
        let instant = script.update(&mut engine, TEST_VP, root, &state)?;
        assert_eq!(instant.motion.rect, None);
        assert_eq!(instant.motion.fullscreen_progress, None);
        assert!(!script.animating());
        script.unmount(&mut engine)?;
        Ok(())
    }

    #[test]
    fn exception_returns_the_same_engine() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        let before = script.update(&mut engine, TEST_VP, root, &state)?;
        state["dpr"] = json!(-1);
        let err = script
            .update(&mut engine, TEST_VP, root, &state)
            .unwrap_err();
        assert!(err.to_string().contains("dpr"), "{err:#}");
        assert_eq!(engine.viewport_root(TEST_VP)?, root);
        assert!(engine.contains_node(before.body));
        state["dpr"] = json!(1);
        assert_eq!(
            script.update(&mut engine, TEST_VP, root, &state)?.body,
            before.body
        );
        script.unmount(&mut engine)?;
        Ok(())
    }

    #[test]
    fn me_recent_shelf_skeleton_matches_loaded_height_for_zero_jump_and_cleans_up() -> Result<()> {
        let (mut script, mut engine, root, mut state) = scene()?;
        state["route"] = json!("me");
        state["top"] = json!(0);
        state["bottom"] = json!(0);
        state["mini"] = json!(0);
        let mut shell_controllers = None;

        for width in [390.0_f32, 1024.0, 1360.0] {
            state["w"] = json!(width);
            state["h"] = json!(844);
            let layout = script.update(&mut engine, TEST_VP, root, &state)?;
            let baseline = *shell_controllers
                .get_or_insert_with(|| script.motion_store().borrow().total_controllers());
            assert!(baseline >= 2);
            let frame = json!({
                "x": layout.x,
                "y": layout.y,
                "width": layout.w,
                "height": layout.h,
                "top": 0,
                "bottom": 0
            });
            let present_me = |script: &Script,
                              engine: &mut UiEngine,
                              loading: bool,
                              recent: Value|
             -> Result<f32> {
                let empty = !recent.as_array().is_some_and(|a| !a.is_empty());
                let input = json!({
                    "w": width,
                    "h": 844,
                    "dpr": 1,
                    "top": 0,
                    "bottom": 0,
                    "mini": 0,
                    "route": "me",
                    "params": null,
                    "settings": {"themeMode": "light"},
                    "systemDark": false,
                    "fullscreen": false,
                    "reduced": false,
                    "loading": loading,
                    "viewportHeight": 844,
                    "generation": "1",
                    "failed": false,
                    "snapshot": {
                        "bar": false,
                        "frame": frame,
                        "me": {
                            "name": "喵春",
                            "avatarAsset": "",
                            "recent": recent
                        },
                        "empty": empty,
                        "hasGrid": false,
                        "next": false,
                        "pending": loading,
                        "authenticated": true,
                        "userId": "1"
                    }
                });
                let mounted = script.present(engine, &input)?;
                assert_eq!(mounted.view.surface, crate::bindings::view::Surface::Scroll);
                let snapshot = engine.spatial_snapshot(TEST_VP)?;
                // Find the outer vertical TS ScrollView registered in ScrollStore.
                let hits = snapshot.hit_test(sk::Point::new(width * 0.5, 422.0));
                let scroll_node = {
                    let store = script.scroll_store().borrow();
                    hits.iter()
                        .rev()
                        .find_map(|h| {
                            let id = store.find_by_node(h.node)?;
                            let b = store.get(id)?;
                            (b.state.config().axes == lim_scroll::ScrollAxes::Vertical)
                                .then_some(h.node)
                        })
                        .expect("vertical Me ScrollView must be mounted")
                };
                let content_node = engine.children(scroll_node)?[0];
                Ok(engine.layout(content_node)?.size.height)
            };

            let loading_h = present_me(&script, &mut engine, true, json!([]))?;
            assert!(loading_h > 300.0);
            let loaded_h = present_me(
                &script,
                &mut engine,
                false,
                json!([{
                    "id": "r1",
                    "title": "最近观看测试",
                    "coverAsset": "",
                    "positionMs": 10000,
                    "durationMs": 60000,
                    "target": {"kind": "detail", "videoId": "BV1", "startMs": 0}
                }]),
            )?;
            assert!(
                (loading_h - loaded_h).abs() < 0.01,
                "Me hub height jumped at width {width}: loading={loading_h}, loaded={loaded_h}"
            );
            assert!(script.scroll_store().borrow().len() >= 2);
            assert!(script.motion_store().borrow().total_controllers() >= 1);
            assert!(script.media_images().borrow().len() >= 1);
            assert!(
                script
                    .interaction_registry()
                    .borrow()
                    .has_any_node_capabilities()
            );
        }

        // Navigate away from Me and verify its Scope disposes every native resource cleanly.
        let away = json!({
            "w": 390,
            "h": 844,
            "dpr": 1,
            "top": 0,
            "bottom": 0,
            "mini": 0,
            "route": "settings",
            "params": null,
            "settings": {"themeMode": "light"},
            "systemDark": false,
            "fullscreen": false,
            "reduced": false,
            "loading": false,
            "viewportHeight": 844,
            "generation": "2",
            "failed": false,
            "snapshot": {
                "bar": true,
                "frame": {"x": 16, "y": 68, "width": 358, "height": 776, "top": 0, "bottom": 0},
                "empty": true,
                "hasGrid": false,
                "next": false,
                "pending": false,
                "authenticated": true,
                "userId": "1"
            }
        });
        script.present(&mut engine, &away)?;
        assert_eq!(script.media_images().borrow().len(), 0);
        // Settings is also a pure TS Signals native page with its own ScrollView (1 active scroll).
        assert_eq!(script.scroll_store().borrow().len(), 1);
        // Navigating to Pure TS Live directory replaces Settings cleanly.
        let mut live = away.clone();
        live["route"] = json!("live");
        live["generation"] = json!("3");
        script.present(&mut engine, &live)?;
        assert_eq!(script.glass_store().borrow().live_effects_count(), 0);
        let _ = shell_controllers;

        script.unmount(&mut engine)?;
        assert_eq!(script.motion_store().borrow().total_controllers(), 0);
        assert!(
            !script
                .interaction_registry()
                .borrow()
                .has_any_node_capabilities()
        );
        assert_eq!(script.text_input_store().borrow().len(), 0);
        assert!(engine.children(root)?.is_empty());
        assert_eq!(engine.slot_count(), 0);
        Ok(())
    }
}
