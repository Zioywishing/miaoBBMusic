//! Scope-managed reactive picture adapter hosting isolated MBX 3 author panels
//! (`src/extension_panel.rs`) inside pure TS Signals views without exposing any
//! author JS objects, Skia pointers, or host handles to the app QuickJS VM.

#![forbid(unsafe_code)]

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{self, Ctx, Exception, Function, Object, Value, function::Rest},
};
use lim_ui_core::{
    Dependency, EngineError, NodeId, Reactive, ResolveError, Slot, UiEngine,
    skia_safe::{self as sk, Rect},
};

const MAX_PLUGIN_ID_LEN: usize = 128;
const MAX_EXACT_F32_TOKEN: u64 = 16_000_000;

type PictureCell = Rc<RefCell<Option<sk::Picture>>>;
type SharedPictureRef = Rc<RefCell<PictureCell>>;

#[derive(Default)]
struct CachedPanelFrame {
    cell: PictureCell,
    mount: String,
    revision: u64,
    generation: u64,
}

struct ExtensionPanelBinding {
    #[allow(dead_code)]
    node: NodeId,
    plugin_id: String,
    version_slot: Slot<f32>,
    mount: String,
    revision: u64,
    last_generation: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    last_token: u64,
    picture_ref: SharedPictureRef,
}

/// Owner-thread store of latest recorded `sk::Picture` frames for sandboxed
/// MBX 3 extension panels and their mounted TS `ReactivePicture` bindings.
#[derive(Default)]
pub(crate) struct ExtensionPanelHostStore {
    pictures: HashMap<String, CachedPanelFrame>,
    bindings: HashMap<u32, ExtensionPanelBinding>,
    next_binding_id: u32,
    frame_generation: u64,
    next_token: u64,
}

impl ExtensionPanelHostStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Updates the latest clipped picture and `(mount, revision)` frame identity
    /// recorded by `src/extension_panel.rs` for `plugin_id`. Pass `None` when
    /// the panel is unloading, loading, or errored.
    pub(crate) fn set_frame(
        &mut self,
        plugin_id: &str,
        mount: &str,
        revision: u64,
        picture: Option<sk::Picture>,
    ) {
        if plugin_id.is_empty() {
            return;
        }
        match picture {
            Some(pic) => {
                let generation = self.allocate_generation();
                let entry = self.pictures.entry(plugin_id.to_owned()).or_default();
                *entry.cell.borrow_mut() = Some(pic);
                entry.mount.clear();
                entry.mount.push_str(mount);
                entry.revision = revision;
                entry.generation = generation;
            }
            None => {
                self.remove_picture(plugin_id);
            }
        }
    }

    /// Updates the latest clipped picture recorded by `src/extension_panel.rs`
    /// for `plugin_id`. Pass `None` when the panel is unloading or errored.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn set_picture(&mut self, plugin_id: &str, picture: Option<sk::Picture>) {
        if plugin_id.is_empty() {
            return;
        }
        match picture {
            Some(pic) => {
                let generation = self.allocate_generation();
                let entry = self.pictures.entry(plugin_id.to_owned()).or_default();
                *entry.cell.borrow_mut() = Some(pic);
                entry.generation = generation;
            }
            None => {
                self.remove_picture(plugin_id);
            }
        }
    }

    /// Clears `plugin_id`'s cached picture cell, forces a frame generation bump,
    /// and removes the map entry when no active bindings still reference it.
    pub(crate) fn remove_picture(&mut self, plugin_id: &str) {
        if plugin_id.is_empty() {
            return;
        }
        let generation = self.allocate_generation();
        if self.has_active_binding(plugin_id) {
            if let Some(entry) = self.pictures.get_mut(plugin_id) {
                *entry.cell.borrow_mut() = None;
                entry.mount.clear();
                entry.revision = 0;
                entry.generation = generation;
            }
        } else if let Some(entry) = self.pictures.remove(plugin_id) {
            *entry.cell.borrow_mut() = None;
        }
    }

    /// Evicts cached pictures for all plugins other than `active_plugin_id`
    /// (clearing any still-bound plugin's cell to `None` until it unbinds).
    pub(crate) fn retain_only(&mut self, active_plugin_id: Option<&str>) {
        let active = active_plugin_id.filter(|id| !id.is_empty());
        let stale_ids: Vec<String> = self
            .pictures
            .keys()
            .filter(|id| active != Some(id.as_str()))
            .cloned()
            .collect();
        for id in stale_ids {
            self.remove_picture(&id);
        }
    }

    /// Clears all cached pictures across all plugins (e.g. when leaving the
    /// plugin surface or dropping the panel session).
    pub(crate) fn clear_pictures(&mut self) {
        self.retain_only(None);
    }

    /// Number of entries currently retained in the host `pictures` cache table.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn cached_picture_count(&self) -> usize {
        self.pictures.len()
    }

    /// Synchronizes any mounted binding whose cached `(mount, revision, generation)`
    /// advanced since its last slot update, guaranteeing `Reactive<sk::Picture>`
    /// re-records even when two frames share the same `revision` number.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn sync_bindings(&mut self, engine: &mut UiEngine) -> Result<bool, EngineError> {
        let mut changed = false;
        let binding_ids: Vec<u32> = self.bindings.keys().copied().collect();
        for id in binding_ids {
            let (slot, next_state) = {
                let Some(binding) = self.bindings.get(&id) else {
                    continue;
                };
                let (mount, revision, generation) = match self.pictures.get(&binding.plugin_id) {
                    Some(entry) => (entry.mount.as_str(), entry.revision, entry.generation),
                    None => ("", 0, 0),
                };
                let dirty = binding.last_generation != generation
                    || binding.mount != mount
                    || binding.revision != revision;
                if !dirty {
                    continue;
                }
                (binding.version_slot, (mount.to_owned(), revision, generation))
            };
            let token = self.bump_version_slot(engine, slot)?;
            if let Some(binding) = self.bindings.get_mut(&id) {
                binding.mount = next_state.0;
                binding.revision = next_state.1;
                binding.last_generation = next_state.2;
                binding.last_token = token;
            }
            changed = true;
        }
        Ok(changed)
    }

    /// Number of currently mounted panel surface bindings.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.bindings.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    fn has_active_binding(&self, plugin_id: &str) -> bool {
        self.bindings.values().any(|b| b.plugin_id == plugin_id)
    }

    fn prune_if_empty(&mut self, plugin_id: &str) {
        if self.has_active_binding(plugin_id) {
            return;
        }
        let is_empty = self
            .pictures
            .get(plugin_id)
            .is_some_and(|entry| entry.cell.borrow().is_none());
        if is_empty {
            self.pictures.remove(plugin_id);
        }
    }

    fn entry_for_binding(&mut self, plugin_id: &str) -> (PictureCell, String, u64, u64) {
        let entry = self.pictures.entry(plugin_id.to_owned()).or_default();
        (
            Rc::clone(&entry.cell),
            entry.mount.clone(),
            entry.revision,
            entry.generation,
        )
    }

    fn allocate_generation(&mut self) -> u64 {
        self.frame_generation = self.frame_generation.wrapping_add(1);
        if self.frame_generation == 0 {
            self.frame_generation = 1;
        }
        self.frame_generation
    }

    fn allocate_version_token(&mut self) -> u64 {
        self.next_token = self.next_token.wrapping_add(1);
        if self.next_token == 0 || self.next_token > MAX_EXACT_F32_TOKEN {
            self.next_token = 1;
        }
        self.next_token
    }

    fn bump_version_slot(
        &mut self,
        engine: &mut UiEngine,
        slot: Slot<f32>,
    ) -> Result<u64, EngineError> {
        let current = *engine.get_slot(slot)?;
        let mut token = self.allocate_version_token();
        if (token as f32 - current).abs() < 0.5 {
            token = self.allocate_version_token();
        }
        engine.set_slot(slot, token as f32)?;
        Ok(token)
    }

    fn allocate_binding_id(&mut self) -> Result<u32, String> {
        let id = self
            .next_binding_id
            .checked_add(1)
            .ok_or_else(|| "extension panel binding id space exhausted".to_string())?;
        self.next_binding_id = id;
        Ok(id)
    }
}

fn build_reactive_picture(
    version_slot: Slot<f32>,
    picture_ref: SharedPictureRef,
) -> Reactive<sk::Picture> {
    Reactive::dynamic(
        [Dependency::SelfSize, version_slot.into()],
        move |ctx| {
            let size = ctx.self_size();
            // Read the revision scalar so slot bumps trigger deterministic picture re-recording.
            let _version = *ctx.read(version_slot)?;
            let valid_size = size.width.is_finite()
                && size.height.is_finite()
                && size.width > 0.0
                && size.height > 0.0;
            let bounds = if valid_size {
                Rect::from_wh(size.width, size.height)
            } else {
                Rect::from_wh(
                    if size.width.is_finite() {
                        size.width.max(1.0)
                    } else {
                        1.0
                    },
                    if size.height.is_finite() {
                        size.height.max(1.0)
                    } else {
                        1.0
                    },
                )
            };

            #[cfg(test)]
            crate::bindings::RECORDINGS.set(crate::bindings::RECORDINGS.get() + 1);
            let mut recorder = sk::PictureRecorder::new();
            let canvas = recorder.begin_recording(bounds, false);
            if valid_size {
                let cell = Rc::clone(&picture_ref.borrow());
                if let Some(pic) = cell.borrow().as_ref() {
                    canvas.save();
                    canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
                    canvas.draw_picture(pic, None, None);
                    canvas.restore();
                }
            }
            recorder
                .finish_recording_as_picture(None)
                .ok_or(ResolveError::InvalidSkiaObject("extension_panel"))
        },
    )
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(ctx: &Ctx<'js>, res: Result<T, BindingError>) -> rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn req_arg<'a, 'js>(
    args: &'a [Value<'js>],
    index: usize,
    name: &str,
) -> Result<&'a Value<'js>, String> {
    args.get(index)
        .ok_or_else(|| format!("TypeMismatch: missing required argument '{name}'"))
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_plugin_id(val: &Value<'_>) -> Result<String, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for 'pluginId', got {:?}",
            val.type_of()
        ));
    };
    let id = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    if id.is_empty() || id.len() > MAX_PLUGIN_ID_LEN {
        return Err(format!(
            "InvalidSpec: pluginId length must be 1..={MAX_PLUGIN_ID_LEN}"
        ));
    }
    Ok(id)
}

fn parse_opt_mount(val: Option<&Value<'_>>) -> Result<Option<String>, String> {
    let Some(val) = val else {
        return Ok(None);
    };
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for 'mount', got {:?}",
            val.type_of()
        ));
    };
    let mount = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    if mount.len() > MAX_PLUGIN_ID_LEN {
        return Err(format!(
            "InvalidSpec: mount length must be <= {MAX_PLUGIN_ID_LEN}"
        ));
    }
    Ok(Some(mount))
}

fn parse_opt_u64(val: Option<&Value<'_>>, field: &str) -> Result<Option<u64>, String> {
    let Some(val) = val else {
        return Ok(None);
    };
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(Some(i as u64));
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= 9_007_199_254_740_991.0
    {
        return Ok(Some(f as u64));
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

/// Installs `globalThis.__lim_extension_panel = { bind, update, unbind }`.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<ExtensionPanelHostStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bind(node, pluginId, versionSlot, mount?, revision?) -> { id, picture }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bind",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> rquickjs::Result<Object<'js>> {
                    let node_val = req_arg(&args.0, 0, "node").map_err(|m| throw_js(&ctx, m))?;
                    let plugin_id_val =
                        req_arg(&args.0, 1, "pluginId").map_err(|m| throw_js(&ctx, m))?;
                    let slot_val =
                        req_arg(&args.0, 2, "versionSlot").map_err(|m| throw_js(&ctx, m))?;
                    let opt_mount =
                        parse_opt_mount(args.0.get(3)).map_err(|m| throw_js(&ctx, m))?;
                    let opt_revision =
                        parse_opt_u64(args.0.get(4), "revision").map_err(|m| throw_js(&ctx, m))?;

                    let node = to_js_binding(&ctx, eng.extract_node_id(node_val))?;
                    let plugin_id = parse_plugin_id(plugin_id_val).map_err(|m| throw_js(&ctx, m))?;
                    let version_slot = to_js_binding(&ctx, eng.extract_slot_scalar(slot_val))?;

                    to_js_binding(
                        &ctx,
                        eng.with_engine_ref(|e| {
                            if !e.contains_node(node) {
                                Err(EngineError::InvalidNode(node))
                            } else {
                                Ok(())
                            }
                        }),
                    )?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ExtensionPanelHostStore"))?;
                    let id = guard.allocate_binding_id().map_err(|m| throw_js(&ctx, m))?;
                    let (cell, cached_mount, cached_rev, cached_gen) =
                        guard.entry_for_binding(&plugin_id);
                    let picture_ref: SharedPictureRef = Rc::new(RefCell::new(cell));
                    let ref_for_factory = Rc::clone(&picture_ref);

                    let pic_handle = match eng.register_reactive_picture(&ctx, move || {
                        build_reactive_picture(version_slot, Rc::clone(&ref_for_factory))
                    }) {
                        Ok(h) => h,
                        Err(err) => {
                            guard.prune_if_empty(&plugin_id);
                            return Err(err);
                        }
                    };

                    let build_out = (|| -> rquickjs::Result<Object<'js>> {
                        let out = Object::new(ctx.clone())?;
                        out.set("id", id)?;
                        out.set("picture", pic_handle.clone())?;
                        Ok(out)
                    })();
                    let out = match build_out {
                        Ok(obj) => obj,
                        Err(err) => {
                            let _ = eng.unregister_reactive_picture(&pic_handle);
                            guard.prune_if_empty(&plugin_id);
                            return Err(err);
                        }
                    };

                    guard.bindings.insert(
                        id,
                        ExtensionPanelBinding {
                            node,
                            plugin_id,
                            version_slot,
                            mount: opt_mount.unwrap_or(cached_mount),
                            revision: opt_revision.unwrap_or(cached_rev),
                            last_generation: cached_gen,
                            last_token: 0,
                            picture_ref,
                        },
                    );
                    Ok(out)
                },
            )?,
        )?;
    }

    // update(id, pluginId, mount?, revision?) -> boolean
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "update",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> rquickjs::Result<bool> {
                    let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                    let plugin_id_val =
                        req_arg(&args.0, 1, "pluginId").map_err(|m| throw_js(&ctx, m))?;
                    let id = parse_u32(id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let plugin_id = parse_plugin_id(plugin_id_val).map_err(|m| throw_js(&ctx, m))?;
                    let opt_mount =
                        parse_opt_mount(args.0.get(2)).map_err(|m| throw_js(&ctx, m))?;
                    let opt_revision =
                        parse_opt_u64(args.0.get(3), "revision").map_err(|m| throw_js(&ctx, m))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ExtensionPanelHostStore"))?;
                    let (old_plugin_id, old_mount, old_rev, old_gen, version_slot) = {
                        let Some(binding) = guard.bindings.get(&id) else {
                            return Ok(false);
                        };
                        (
                            binding.plugin_id.clone(),
                            binding.mount.clone(),
                            binding.revision,
                            binding.last_generation,
                            binding.version_slot,
                        )
                    };

                    let plugin_changed = old_plugin_id != plugin_id;
                    if plugin_changed {
                        let (cell, _, _, _) = guard.entry_for_binding(&plugin_id);
                        if let Some(binding) = guard.bindings.get_mut(&id) {
                            binding.plugin_id = plugin_id.clone();
                            *binding.picture_ref.borrow_mut() = cell;
                        }
                        guard.prune_if_empty(&old_plugin_id);
                    }

                    let (cached_mount, cached_rev, cached_gen) = match guard.pictures.get(&plugin_id)
                    {
                        Some(entry) => (entry.mount.clone(), entry.revision, entry.generation),
                        None => (String::new(), 0, 0),
                    };
                    let next_mount = opt_mount.unwrap_or(cached_mount);
                    let next_rev = opt_revision.unwrap_or(cached_rev);
                    let identity_changed = plugin_changed
                        || old_mount != next_mount
                        || old_rev != next_rev
                        || old_gen != cached_gen;

                    if identity_changed {
                        let token = to_js_binding(
                            &ctx,
                            eng.with_engine(|e| guard.bump_version_slot(e, version_slot)),
                        )?;
                        if let Some(binding) = guard.bindings.get_mut(&id) {
                            binding.mount = next_mount;
                            binding.revision = next_rev;
                            binding.last_generation = cached_gen;
                            binding.last_token = token;
                        }
                    }
                    Ok(true)
                },
            )?,
        )?;
    }

    // unbind(id) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "unbind",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> rquickjs::Result<bool> {
                    let id_val = req_arg(&args.0, 0, "id").map_err(|m| throw_js(&ctx, m))?;
                    let id = parse_u32(id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ExtensionPanelHostStore"))?;
                    if let Some(binding) = guard.bindings.remove(&id) {
                        guard.prune_if_empty(&binding.plugin_id);
                        Ok(true)
                    } else {
                        Ok(false)
                    }
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_extension_panel", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use lim_rquickjs::{EnginePhase, LimJsRuntime};
    use lim_ui_core::{Background, RepaintRegion, ReplayRequest, UiEngine, ViewportId};

    fn solid_picture(color: sk::Color, w: f32, h: f32) -> sk::Picture {
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(Rect::from_wh(w, h), false);
        let mut paint = sk::Paint::default();
        paint.set_color(color);
        canvas.draw_rect(Rect::from_wh(w, h), &paint);
        recorder.finish_recording_as_picture(None).unwrap()
    }

    #[test]
    fn binds_updates_and_unbinds_panel_picture_cleanly() -> Result<()> {
        let mut engine = UiEngine::new();
        let _root = engine.create_viewport(
            ViewportId(0),
            sk::Size::new(640.0, 480.0),
            1.0,
            Default::default(),
        )?;
        let handle = EngineHandle::new(engine);
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(ExtensionPanelHostStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, handle.clone(), Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install extension_panel_host failed: {e}"))?;
        }

        let keys: String =
            vm.eval("JSON.stringify(Object.keys(globalThis.__lim_extension_panel))")?;
        assert_eq!(keys, r#"["bind","update","unbind"]"#);

        let pic = solid_picture(sk::Color::BLUE, 320.0, 80.0);
        store.borrow_mut().set_picture("demo.plugin", Some(pic));

        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.eval::<()>(
                r#"
                const { engine, skia } = globalThis.__lim_core;
                const node = engine.createNode(0);
                const slot = engine.createSlot('scalar', 1);
                const res = __lim_extension_panel.bind(node, 'demo.plugin', slot);
                if (!res || typeof res.id !== 'number' || !res.picture) {
                  throw new Error('invalid bind result');
                }
                if (!__lim_extension_panel.update(res.id, 'other.plugin')) {
                  throw new Error('update failed');
                }
                if (!__lim_extension_panel.unbind(res.id)) {
                  throw new Error('unbind failed');
                }
                if (__lim_extension_panel.unbind(res.id)) {
                  throw new Error('double unbind should return false');
                }
                skia.destroyPicture(res.picture);
                engine.destroySlot(slot);
                "#,
            )?;
        }
        assert!(store.borrow().is_empty());
        Ok(())
    }

    #[test]
    fn picture_cache_truly_evicts_stale_and_unloaded_entries() -> Result<()> {
        let mut engine = UiEngine::new();
        let _root = engine.create_viewport(
            ViewportId(0),
            sk::Size::new(320.0, 120.0),
            1.0,
            Default::default(),
        )?;
        let handle = EngineHandle::new(engine);
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(ExtensionPanelHostStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, handle.clone(), Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install extension_panel_host failed: {e}"))?;
        }

        {
            let mut guard = store.borrow_mut();
            guard.set_frame(
                "plugin.a",
                "1",
                1,
                Some(solid_picture(sk::Color::RED, 160.0, 80.0)),
            );
            guard.set_frame(
                "plugin.b",
                "2",
                1,
                Some(solid_picture(sk::Color::BLUE, 160.0, 80.0)),
            );
            guard.set_frame(
                "plugin.c",
                "3",
                1,
                Some(solid_picture(sk::Color::GREEN, 160.0, 80.0)),
            );
            assert_eq!(guard.cached_picture_count(), 3);

            guard.retain_only(Some("plugin.b"));
            assert_eq!(guard.cached_picture_count(), 1);

            guard.set_picture("plugin.b", None);
            assert_eq!(guard.cached_picture_count(), 0);
        }

        // Removing while actively bound clears the Skia picture immediately and
        // deletes the map key as soon as the binding unbinds.
        store.borrow_mut().set_frame(
            "plugin.live",
            "4",
            1,
            Some(solid_picture(sk::Color::RED, 160.0, 80.0)),
        );
        vm.eval::<()>(
            r#"(() => {
            const { engine } = globalThis.__lim_core;
            const node = engine.createNode(0);
            const slot = engine.createSlot('scalar', 1);
            globalThis.__livePanel = { node, slot, bound: __lim_extension_panel.bind(node, 'plugin.live', slot, '4', 1) };
            })()"#,
        )?;
        assert_eq!(store.borrow().cached_picture_count(), 1);

        store.borrow_mut().remove_picture("plugin.live");
        assert!(
            store.borrow().pictures["plugin.live"]
                .cell
                .borrow()
                .is_none()
        );

        vm.eval::<()>(
            r#"(() => {
            const { engine, skia } = globalThis.__lim_core;
            const p = globalThis.__livePanel;
            __lim_extension_panel.unbind(p.bound.id);
            skia.destroyPicture(p.bound.picture);
            engine.destroySlot(p.slot);
            })()"#,
        )?;
        assert_eq!(store.borrow().cached_picture_count(), 0);
        assert!(store.borrow().is_empty());

        store.borrow_mut().set_frame(
            "plugin.z",
            "5",
            1,
            Some(solid_picture(sk::Color::GREEN, 160.0, 80.0)),
        );
        assert_eq!(store.borrow().cached_picture_count(), 1);
        store.borrow_mut().clear_pictures();
        assert_eq!(store.borrow().cached_picture_count(), 0);
        Ok(())
    }

    #[test]
    fn switching_plugins_or_remounting_with_same_revision_forces_redraw() -> Result<()> {
        let mut engine = UiEngine::new();
        let _root = engine.create_viewport(
            ViewportId(0),
            sk::Size::new(160.0, 80.0),
            1.0,
            Default::default(),
        )?;
        let handle = EngineHandle::new(engine);
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(ExtensionPanelHostStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, handle.clone(), Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install extension_panel_host failed: {e}"))?;
        }

        store.borrow_mut().set_frame(
            "plugin.a",
            "1",
            1,
            Some(solid_picture(sk::Color::RED, 160.0, 80.0)),
        );
        vm.eval::<()>(
            r#"(() => {
            const { engine: e, taffy: t } = globalThis.__lim_core;
            const root = e.viewportRoot(0);
            const st = t.Style.default();
            st.size = { width: t.Dimension.length(160), height: t.Dimension.length(80) };
            const node = e.createNode(0, st);
            e.appendChild(root, node);
            const slot = e.createSlot('scalar', 1);
            const bound = __lim_extension_panel.bind(node, 'plugin.a', slot, '1', 1);
            e.setVisual(node, {
                content: [{ op: 'picture', handle: bound.picture, bounds: { kind: 'Auto' } }],
            });
            globalThis.__panelSwitch = { node, slot, bound };
            })()"#,
        )?;

        let mut surface = sk::surfaces::raster_n32_premul((160, 80)).unwrap();
        let mut sample_pixel = || -> Result<sk::Color> {
            handle.with_prepare_frame(|engine| {
                let frame = engine.prepare_frame(ViewportId(0))?;
                frame.replay_frame(
                    surface.canvas(),
                    ReplayRequest {
                        repaint: RepaintRegion::Full,
                        background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 0.0)),
                    },
                )?;
                frame.commit_frame();
                Ok(())
            })?;
            Ok(surface
                .image_snapshot()
                .peek_pixels()
                .unwrap()
                .get_color((20, 20)))
        };

        assert_eq!(sample_pixel()?, sk::Color::RED);

        // Switch from plugin.a (mount="1", revision=1) to plugin.b (mount="2", revision=1).
        // Revision stays 1 -> 1, yet versionSlot must advance and render plugin.b's BLUE frame.
        {
            let mut guard = store.borrow_mut();
            guard.retain_only(Some("plugin.b"));
            guard.set_frame(
                "plugin.b",
                "2",
                1,
                Some(solid_picture(sk::Color::BLUE, 160.0, 80.0)),
            );
        }
        let slot_before: f64 = vm.eval("__lim_core.engine.getSlot(globalThis.__panelSwitch.slot)")?;
        let updated: bool = vm.eval(
            "__lim_extension_panel.update(globalThis.__panelSwitch.bound.id, 'plugin.b', '2', 1)",
        )?;
        assert!(updated);
        let slot_after: f64 = vm.eval("__lim_core.engine.getSlot(globalThis.__panelSwitch.slot)")?;
        assert_ne!(slot_after, slot_before);
        assert_eq!(store.borrow().cached_picture_count(), 1);
        assert_eq!(sample_pixel()?, sk::Color::BLUE);

        // Remount same plugin.b with new mount="3" and same revision=1 -> must redraw GREEN.
        store.borrow_mut().set_frame(
            "plugin.b",
            "3",
            1,
            Some(solid_picture(sk::Color::GREEN, 160.0, 80.0)),
        );
        let slot_before_remount: f64 =
            vm.eval("__lim_core.engine.getSlot(globalThis.__panelSwitch.slot)")?;
        assert!(vm.eval::<bool>(
            "__lim_extension_panel.update(globalThis.__panelSwitch.bound.id, 'plugin.b', '3', 1)"
        )?);
        let slot_after_remount: f64 =
            vm.eval("__lim_core.engine.getSlot(globalThis.__panelSwitch.slot)")?;
        assert_ne!(slot_after_remount, slot_before_remount);
        assert_eq!(sample_pixel()?, sk::Color::GREEN);

        vm.eval::<()>(
            r#"(() => {
            const { engine: e, skia } = globalThis.__lim_core;
            const p = globalThis.__panelSwitch;
            __lim_extension_panel.unbind(p.bound.id);
            e.removeNode(p.node);
            skia.destroyPicture(p.bound.picture);
            e.destroySlot(p.slot);
            })()"#,
        )?;
        store.borrow_mut().clear_pictures();
        assert_eq!(store.borrow().cached_picture_count(), 0);
        assert!(store.borrow().is_empty());
        let stats = handle.resource_stats()?;
        assert_eq!(stats.slots, 0);
        assert_eq!(stats.reactive_pictures, 0);
        Ok(())
    }
}
