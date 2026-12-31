//! Scope-managed reactive picture adapter hosting isolated MBX 3 author panels
//! (`src/extension_panel.rs`) inside pure TS Signals views without exposing any
//! author JS objects, Skia pointers, or host handles to the app QuickJS VM.

#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
};

use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{self, Ctx, Exception, Function, Object, Value, function::Rest},
};
use lim_ui_core::{
    Dependency, EngineError, NodeId, Reactive, ResolveError, Slot,
    skia_safe::{self as sk, Rect},
};

const MAX_PLUGIN_ID_LEN: usize = 128;

type PictureCell = Rc<RefCell<Option<sk::Picture>>>;
type SharedPictureRef = Rc<RefCell<PictureCell>>;

struct ExtensionPanelBinding {
    #[allow(dead_code)]
    node: NodeId,
    plugin_id: String,
    picture_ref: SharedPictureRef,
}

/// Owner-thread store of latest recorded `sk::Picture` frames for sandboxed
/// MBX 3 extension panels and their mounted TS `ReactivePicture` bindings.
#[derive(Default)]
pub(crate) struct ExtensionPanelHostStore {
    pictures: HashMap<String, PictureCell>,
    bindings: HashMap<u32, ExtensionPanelBinding>,
    next_binding_id: u32,
}

impl ExtensionPanelHostStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Updates the latest clipped picture recorded by `src/extension_panel.rs`
    /// for `plugin_id`. Pass `None` when the panel is unloading or errored.
    pub(crate) fn set_picture(&mut self, plugin_id: &str, picture: Option<sk::Picture>) {
        if plugin_id.is_empty() {
            return;
        }
        let cell = self
            .pictures
            .entry(plugin_id.to_owned())
            .or_insert_with(|| Rc::new(RefCell::new(None)));
        *cell.borrow_mut() = picture;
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

    fn cell_for(&mut self, plugin_id: &str) -> PictureCell {
        Rc::clone(
            self.pictures
                .entry(plugin_id.to_owned())
                .or_insert_with(|| Rc::new(RefCell::new(None))),
        )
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

/// Installs `globalThis.__lim_extension_panel = { bind, update, unbind }`.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<ExtensionPanelHostStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bind(node, pluginId, versionSlot) -> { id, picture }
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
                    let cell = guard.cell_for(&plugin_id);
                    let picture_ref: SharedPictureRef = Rc::new(RefCell::new(cell));
                    let ref_for_factory = Rc::clone(&picture_ref);

                    let pic_handle = eng.register_reactive_picture(&ctx, move || {
                        build_reactive_picture(version_slot, Rc::clone(&ref_for_factory))
                    })?;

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
                            return Err(err);
                        }
                    };

                    guard.bindings.insert(
                        id,
                        ExtensionPanelBinding {
                            node,
                            plugin_id,
                            picture_ref,
                        },
                    );
                    Ok(out)
                },
            )?,
        )?;
    }

    // update(id, pluginId) -> boolean
    {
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

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ExtensionPanelHostStore"))?;
                    let cell = guard.cell_for(&plugin_id);
                    let Some(binding) = guard.bindings.get_mut(&id) else {
                        return Ok(false);
                    };
                    if binding.plugin_id != plugin_id {
                        binding.plugin_id = plugin_id;
                        *binding.picture_ref.borrow_mut() = cell;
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
                    Ok(guard.bindings.remove(&id).is_some())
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
    use lim_ui_core::{UiEngine, ViewportId};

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

        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(Rect::from_wh(320.0, 80.0), false);
        let mut paint = sk::Paint::default();
        paint.set_color(sk::Color::BLUE);
        canvas.draw_rect(Rect::from_wh(320.0, 80.0), &paint);
        let pic = recorder.finish_recording_as_picture(None).unwrap();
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
}
