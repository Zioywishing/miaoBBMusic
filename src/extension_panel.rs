//! Each installed author's panel owns a synchronous QuickJS context, LIM tree
//! and text store. The only outputs are a clipped picture and declarative hits.
//! No app engine, APK objects, I/O functions or media buffers cross this boundary.
use anyhow::{Context, Result, anyhow, ensure};
use lim_rquickjs::{
    EngineHandle, EnginePhase, LimJsRuntime, LimJsRuntimeConfig,
    rquickjs::{Array, Ctx, Function, Object, Persistent, qjs},
};
use lim_text_rquickjs::TextAdapterStore;
use lim_ui_core::{
    Background, NodeId, NodeShape, Reactive, RepaintRegion, ReplayRequest, UiEngine, ViewportId,
    taffy::{self, prelude::percent},
};
use serde_json::{Value, json};
use skia_safe::{self as sk, Rect};
use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
    time::{Duration, Instant},
};

const VP: ViewportId = ViewportId(1);
const MAX_SCRIPT: usize = 256 * 1024;
// Android admits up to 16K UTF-16 code units in task results. Leave room
// for their UTF-8 encoding along with the fixed state and parameters.
const MAX_STATE: usize = 64 * 1024;
const MAX_HITS: usize = 64;
const MAX_NODES: usize = 384;
const MAX_DEPTH: usize = 24;
const LOAD_TIME: Duration = Duration::from_millis(200);
const MOUNT_TIME: Duration = Duration::from_millis(160);
const UPDATE_TIME: Duration = Duration::from_millis(40);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Interaction {
    Set(usize, f32),
    Slider(usize),
    Task(String),
    Message(Value),
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hit {
    pub rect: [f32; 4],
    pub action: Interaction,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub picture: sk::Picture,
    pub height: f32,
    pub hits: Vec<Hit>,
}

pub(crate) struct Panel {
    session: Option<Session>,
}

struct Session {
    // Persistent JS values must drop before their owning runtime.
    render: Persistent<Function<'static>>,
    vm: LimJsRuntime,
    root: NodeId,
    deadline: Rc<Cell<Instant>>,
    first: bool,
}

impl Panel {
    pub(crate) fn new(script: &str) -> Result<Self> {
        ensure!(
            !script.is_empty() && script.len() <= MAX_SCRIPT,
            "invalid panel bundle size"
        );
        let session = catch_unwind(AssertUnwindSafe(|| Session::load(script)))
            .map_err(|_| anyhow!("panel initialization failed"))??;
        Ok(Self {
            session: Some(session),
        })
    }

    pub(crate) fn render(&mut self, state: &Value, w: f32, dpr: f32) -> Result<Frame> {
        ensure!(
            w > 0. && w <= 2048. && (0.5..=6.).contains(&dpr),
            "invalid panel viewport"
        );
        let (state, count) = snapshot(state)?;
        // Never reuse a partially mutated tree or run author cleanup after an
        // exception, exhausted budget or native error. Reopening creates a new VM.
        let mut session = self
            .session
            .take()
            .context("panel disabled after an error")?;
        let frame = catch_unwind(AssertUnwindSafe(|| session.update(state, count, w, dpr)))
            .map_err(|_| anyhow!("panel update failed"))??;
        self.session = Some(session);
        Ok(frame)
    }
}

// Project the public contract explicitly. Future fields on the host's DTO or
// player statistics must not silently become part of the panel API.
fn snapshot(input: &Value) -> Result<(Vec<u8>, usize)> {
    let values = input["values"].as_array().context("missing panel values")?;
    ensure!(
        values
            .iter()
            .all(|v| { v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)) }),
        "invalid panel parameters"
    );
    let stats = &input["stats"];
    let mut state = json!({
        "controller": input["controller"],
        "dark": input["dark"].as_bool().unwrap_or_default(),
        "playing": input["playing"].as_bool().unwrap_or_default(),
        "values": values,
        "running": input["running"].as_bool().unwrap_or_default(),
        "task": input["task"].as_object().unwrap_or(&Default::default()),
        "stats": {
            "frames": stats["frames"].as_u64().unwrap_or_default(),
            "changed": stats["changed"].as_u64().unwrap_or_default(),
            "errors": stats["errors"].as_u64().unwrap_or_default(),
            "ready": stats["ready"].as_bool().unwrap_or_default()
        },
    });
    // Only publish the host's aggregate window metrics. Do not expose
    // sample buffers, source locations, Binder identities or raw errors.
    if let Some(phase) = stats["windowState"].as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= 128
            && s.chars()
                .all(|c| c.is_alphanumeric() || " ，、".contains(c))
    }) {
        state["stats"]["windowState"] = json!(phase);
        for key in ["windowsReady", "processedFrames", "changedFrames"] {
            if let Some(n) = stats[key].as_u64() {
                state["stats"][key] = json!(n);
            }
        }
    }
    ensure!(
        crate::extension_controller::exact_integers(&state),
        "面板输入包含超出安全范围的整数"
    );
    let bytes = serde_json::to_vec(&state)?;
    ensure!(bytes.len() <= MAX_STATE, "panel state exceeds budget");
    Ok((bytes, values.len()))
}

fn panel_text_store() -> TextAdapterStore {
    let store = TextAdapterStore::new();
    // SkParagraph also resolves its default paragraph style before measuring
    // the first run. Linux Fontconfig expands "sans-serif" to hundreds of
    // faces per weight. Install a small alias in this collection only, keeping
    // system fallback for missing glyphs and Android's native font selection.
    #[cfg(target_os = "linux")]
    {
        use sk::font_style::{Slant, Weight, Width};
        let system = sk::FontMgr::new();
        for name in ["Noto Sans CJK SC", "Noto Sans", "DejaVu Sans"] {
            let mut family = system.match_family(name);
            if family.count() == 0 {
                continue;
            }
            let mut alias = sk::textlayout::TypefaceFontProvider::new();
            for weight in [400, 500, 600, 700] {
                let style = sk::FontStyle::new(Weight::from(weight), Width::NORMAL, Slant::Upright);
                if let Some(face) = family.match_style(style) {
                    alias.register_typeface(face, Some("sans-serif"));
                }
            }
            store
                .font_collection()
                .clone()
                .set_dynamic_font_manager(Some(alias.into()));
            break;
        }
    }
    store
}

impl Session {
    fn load(script: &str) -> Result<Self> {
        let mut engine = UiEngine::new();
        let root = engine.create_viewport(
            VP,
            sk::Size::new(1., 1.),
            1.,
            taffy::Style {
                size: taffy::Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                flex_direction: taffy::FlexDirection::Column,
                ..Default::default()
            },
        )?;
        let handle = EngineHandle::new(engine);
        let vm = LimJsRuntime::with_config(
            handle.clone(),
            LimJsRuntimeConfig {
                memory_limit: 12 * 1024 * 1024,
                max_stack_size: 256 * 1024,
            },
        )?;
        // Building a platform font collection can perform cold system I/O. Do it
        // before starting the untrusted script clock. Keep the entire JS budget
        // (including bridge installation and native callbacks) unchanged.
        let store = Rc::new(RefCell::new(panel_text_store()));
        // Check time both at QuickJS interrupt points and on native calls.
        // Even a short JS loop might otherwise request many paragraph layouts.
        let deadline = Rc::new(Cell::new(Instant::now() + LOAD_TIME));
        let clock = deadline.clone();
        vm.runtime()
            .set_interrupt_handler(Some(Box::new(move || Instant::now() >= clock.get())));
        let render = run(&vm, deadline.get(), |ctx| {
            lim_text_rquickjs::install(ctx, handle.clone(), store).context("安装文字接口失败")?;
            let install: Function = ctx.eval(BRIDGE).context("注册面板接口失败")?;
            let clock = deadline.clone();
            let in_time = Function::new(ctx.clone(), move || Instant::now() < clock.get())?;
            let driver: Function = install.call((MAX_NODES, MAX_HITS, in_time))?;
            ctx.eval::<(), _>(script).context("执行面板脚本失败")?;
            // Seal registration before the first frame. The driver itself is
            // retained only in Rust, so a bundle cannot reset its own limits.
            driver.call::<_, ()>((0,))?;
            Ok(Persistent::save(ctx, driver))
        })
        .context("初始化面板")?;
        Ok(Self {
            render,
            vm,
            root,
            deadline,
            first: true,
        })
    }

    fn update(&mut self, state: Vec<u8>, count: usize, width: f32, dpr: f32) -> Result<Frame> {
        let handle = self.vm.engine();
        let budget = if self.first { MOUNT_TIME } else { UPDATE_TIME };
        self.deadline.set(Instant::now() + budget);
        let (height, zones) = run(&self.vm, self.deadline.get(), |ctx| {
            let render = self.render.clone().restore(ctx)?;
            let result: Object = render.call((
                VP.0,
                handle.wrap_node_id(ctx, self.root)?,
                ctx.json_parse(state)?,
                width,
                dpr,
            ))?;
            let height: f64 = result.get("height")?;
            ensure!((1.0..=768.0).contains(&height), "invalid panel height");
            let hits: Array = result.get("hits")?;
            ensure!(hits.len() <= MAX_HITS, "too many panel interactions");
            let mut zones = Vec::with_capacity(hits.len());
            for hit in hits.iter::<Object>() {
                let hit = hit?;
                let node = handle.extract_node_id(&hit.get("node")?)?;
                ensure!(node != self.root, "invalid panel interaction node");
                zones.push((node, Interaction::read(&hit, count)?));
            }
            Ok((height as f32, zones))
        })?;
        ensure!(
            width * dpr <= 8192. && width * height * dpr * dpr <= 12_582_912.,
            "panel canvas exceeds budget"
        );
        let resources = handle.resource_stats()?;
        ensure!(
            resources.slots <= 384 && resources.pictures + resources.reactive_pictures <= 128,
            "panel resource budget exceeded"
        );
        let frame = handle.with_prepare_frame(|engine| {
            Ok(record(engine, self.root, width, height, dpr, zones))
        })??;
        ensure!(
            Instant::now() < self.deadline.get(),
            "panel recording timed out"
        );
        self.first = false;
        Ok(frame)
    }
}

// No job pump. A panel must finish synchronously, including during registration.
// In particular a recursive Promise chain cannot hold the rendering thread.
fn run<T>(
    vm: &LimJsRuntime,
    until: Instant,
    f: impl for<'js> FnOnce(&Ctx<'js>) -> Result<T>,
) -> Result<T> {
    let _phase = vm.engine().enter_phase(EnginePhase::Script)?;
    let result = vm.with_ctx(|ctx| {
        // A panel is created while polling extensions, then called from the
        // much deeper drawer layout. Non-parallel rquickjs keeps the stack
        // top from runtime creation. Start the same 256 KiB allowance at
        // each outer entry, never inside an author call or native callback.
        // SAFETY: with_ctx holds this runtime's lock and ctx is live for the
        // entire call. No JS is executing in this isolated runtime on entry.
        unsafe {
            qjs::JS_UpdateStackTop(qjs::JS_GetRuntime(ctx.as_raw().as_ptr()));
        }
        let result = f(&ctx);
        if result.is_err() {
            // Exception messages/stacks can themselves have author-defined getters.
            drop(ctx.catch());
        }
        result
    });
    ensure!(Instant::now() < until, "panel execution timed out");
    ensure!(
        !vm.is_job_pending(),
        "asynchronous panels are not supported"
    );
    result
}

impl Interaction {
    fn read(hit: &Object<'_>, count: usize) -> Result<Self> {
        let index = || -> Result<usize> {
            let n: f64 = hit.get("index")?;
            ensure!(
                n >= 0. && n < count as f64 && n.fract() == 0.,
                "invalid parameter index"
            );
            Ok(n as usize)
        };
        Ok(match hit.get::<_, String>("kind")?.as_str() {
            "set" => {
                let value: f64 = hit.get("value")?;
                ensure!((0.0..=1.0).contains(&value), "invalid parameter value");
                Self::Set(index()?, value as f32)
            }
            "slider" => Self::Slider(index()?),
            "task" => {
                let id: String = hit.get("id")?;
                ensure!(
                    (1..=40).contains(&id.len())
                        && id
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')),
                    "invalid task id"
                );
                Self::Task(id)
            }
            "message" => {
                let payload: String = hit.get("message")?;
                ensure!(payload.len() <= 4096, "message too large");
                Self::Message(serde_json::from_str(&payload)?)
            }
            "cancel" => Self::Cancel,
            _ => return Err(anyhow!("invalid panel interaction")),
        })
    }
}

fn record(
    engine: &mut UiEngine,
    root: NodeId,
    width: f32,
    height: f32,
    dpr: f32,
    zones: Vec<(NodeId, Interaction)>,
) -> Result<Frame> {
    // Check the depth before Taffy's recursive layout, even for hidden nodes.
    let mut stack = vec![(root, 0)];
    let mut nodes = Vec::new();
    let mut ops = 0;
    while let Some((id, depth)) = stack.pop() {
        nodes.push(id);
        let v = engine.visual(id)?;
        ops += v.underlay.len() + v.content.len() + v.overlay.len();
        ensure!(
            depth <= MAX_DEPTH && nodes.len() <= MAX_NODES && ops <= 768,
            "panel tree exceeds budget"
        );
        stack.extend(engine.children(id)?.iter().map(|&child| (child, depth + 1)));
    }
    engine.set_viewport_size(VP, sk::Size::new(width, height), dpr)?;
    let spatial = engine.spatial_snapshot(VP)?;
    // Local transforms multiply down the tree. Check the combined result
    // before accepting a picture for later replay on the host canvas.
    for id in nodes {
        if !spatial.contains(id) {
            continue;
        }
        let m = spatial.world_matrix(id)?;
        ensure!(
            m.is_finite()
                && !m.has_perspective()
                && [m.scale_x(), m.skew_x(), m.scale_y(), m.skew_y()]
                    .iter()
                    .all(|x| x.abs() <= 64.)
                && m.translate_x().abs() <= 32768.
                && m.translate_y().abs() <= 32768.,
            "panel transform exceeds budget"
        );
    }
    let bounds = Rect::from_wh(width, height);
    let mut hits = Vec::with_capacity(zones.len());
    for (id, action) in zones {
        if let Some(r) = hot_rect(engine, root, id, bounds)? {
            hits.push(Hit {
                rect: [r.left, r.top, r.width(), r.height()],
                action,
            });
        }
    }

    let mut recorder = sk::PictureRecorder::new();
    let canvas = recorder.begin_recording(bounds, false);
    canvas.save();
    canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
    // LIM replays in device pixels. Ui::paint composites pictures in logical
    // coordinates and applies the host DPR once when the main scene replays.
    canvas.scale((1. / dpr, 1. / dpr));
    let prepared = engine.prepare_frame(VP)?;
    prepared.replay_frame(
        canvas,
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Restored,
        },
    )?;
    canvas.restore();
    let picture = recorder
        .finish_recording_as_picture(None)
        .context("panel recording failed")?;
    ensure!(
        picture.approximate_op_count_nested(true) <= 4096
            && picture.approximate_bytes_used() <= 4 * 1024 * 1024,
        "panel picture exceeds budget"
    );
    prepared.commit_frame();
    Ok(Frame {
        picture,
        height,
        hits,
    })
}

// SDK attachments name actual LIM nodes, never arbitrary host coordinates.
// Parent clipping and translations are evaluated after this update's layout.
fn hot_rect(
    engine: &mut UiEngine,
    root: NodeId,
    node: NodeId,
    mut bounds: Rect,
) -> Result<Option<Rect>> {
    let mut current = node;
    loop {
        if engine.style(current)?.display == taffy::Display::None {
            return Ok(None);
        }
        let v = engine.visual(current)?;
        if current == node || v.clip.clips_children() {
            let size = engine.layout(current)?.size;
            let rect = match &v.shape {
                Reactive::Static(NodeShape::Rect(r)) => *r,
                Reactive::Static(NodeShape::RRect(r)) => *r.bounds(),
                Reactive::Static(NodeShape::Path(p)) => *p.bounds(),
                _ => Rect::from_wh(size.width, size.height),
            };
            let world = engine
                .spatial_snapshot(VP)?
                .map_rect(Some(current), None, rect)?;
            if !world.is_finite() || !bounds.intersect(world) {
                return Ok(None);
            }
        }
        if current == root {
            break;
        }
        current = engine.parent(current)?.context("detached panel node")?;
    }
    Ok(Some(bounds))
}

// Install before evaluating any author code. Keep the viewport, native resource
// tables, spatial queries, font loading, filters and shader compiler private.
// Only the returned driver (retained in Rust) opens an update and resets its
// quotas. Copy specs before native parsing to bound sparse arrays, cyclic input
// and getters that would otherwise change the data after validation.
const BRIDGE: &str = r#"
((maxNodes, maxHits, inTime) => {
  'use strict';
  const {engine: native, skia: art, taffy} = globalThis.__lim_core;
  const text = globalThis.__lim_text;
  const {freeze, keys, create, defineProperty, getPrototypeOf} = Object;
  const array = Array.isArray, integer = Number.isInteger, finite = Number.isFinite;
  const issued = new WeakSet(), add = issued.add.bind(issued), known = issued.has.bind(issued);
  freeze(Object.prototype);
  freeze(Array.prototype);
  let render, root, active = false, failed = false, sealed = false;
  let nodes = 1, paragraphs = 0, calls = 0, fields = 0;
  function check(ok) {
    if (!ok) { failed = true; throw 'Invalid panel operation or exhausted budget'; }
  }
  function charge() { check(active && !failed && ++calls <= 4096 && inTime()); }
  function opaque(h) {
    freeze(getPrototypeOf(h));
    add(h);
    return freeze(h);
  }
  function length(a, limit) {
    check(array(a));
    const n = a.length;
    check(integer(n) && n >= 0 && n <= limit);
    return n;
  }
  function copy(v, depth = 0) {
    check(++fields <= 65536 && depth <= 12);
    if (v == null || typeof v === 'boolean') return v;
    if (typeof v === 'number') { check(finite(v) && v >= -8192 && v <= 8192); return v; }
    if (typeof v === 'string') { check(v.length <= 1024); return v; }
    check(typeof v === 'object');
    if (known(v)) return v;
    if (array(v)) {
      const n = length(v, 256), out = [];
      for (let i = 0; i < n; i++) out[i] = copy(v[i], depth+1);
      return out;
    }
    const names = keys(v), out = create(null);
    check(names.length <= 64);
    for (let i = 0; i < names.length; i++) {
      const key = names[i];
      check(key.length <= 64);
      out[key] = copy(v[key], depth+1);
    }
    check(out.kind !== 'repeat' && out.op !== 'backdrop' && out.op !== 'drawText');
    check(out.blendMode == null || out.blendMode === 'srcOver' || out.blendMode === 'SrcOver');
    if (out.kind === 'span' || out.kind === 'line') check(out.value >= -32 && out.value <= 32);
    return out;
  }
  function child(node) { check(!native.sameNode(node,root)); return node; }
  function paragraph(input) {
    const p = copy(input);
    check(typeof p.text === 'string' && p.fontSize > 0 && p.fontSize <= 128);
    check(p.maxLines == null || p.maxLines <= 64);
    check(p.lineHeight == null || (p.lineHeight > 0 && p.lineHeight <= 8));
    check(p.fontFamily == null || p.fontFamily.length <= 120);
    return p;
  }
  function picture(result) { opaque(result.picture); return result; }
  const engine = freeze({
    createNode(vp) {
      charge(); check(vp === 1 && nodes < maxNodes);
      const id = native.createNode(vp);
      ++nodes;
      return opaque(id);
    },
    insertBefore(parent, node, anchor) {
      charge(); native.insertBefore(parent, child(node), anchor);
    },
    removeNode(node) {
      charge();
      const removed = native.removeNode(child(node));
      nodes -= removed.length;
      return removed;
    },
    sameNode: native.sameNode,
    nodeKey: native.nodeKey,
    setStyle(node, style) {
      charge(); native.setStyle(child(node), copy(style));
    },
    setVisual(node, visual) {
      charge();
      const spec = copy(visual);
      check(spec.layer == null && spec.portal == null);
      native.setVisual(child(node), spec);
    },
    createSlot(kind, initial) {
      charge(); check(typeof kind === 'string' && kind.length < 16 && native.slotCount() < 384);
      return opaque(native.createSlot(kind, copy(initial)));
    },
    setSlot(slot, value) { charge(); return native.setSlot(slot, copy(value)); },
    getSlot(slot) { charge(); return native.getSlot(slot); },
    destroySlot(slot) { charge(); native.destroySlot(slot); },
  });
  const skia = freeze({
    Matrix: art.Matrix, Color4f: art.Color4f,
    recordPicture(commands, bounds) {
      charge(); check(native.resourceStats().pictures < 64);
      return opaque(art.recordPicture(copy(commands), copy(bounds)));
    },
    destroyPicture(handle) { charge(); art.destroyPicture(handle); },
  });
  const paragraphsApi = freeze({
    bindParagraph(node, input, slot) {
      charge(); check(paragraphs < 64);
      const result = text.bindParagraph(child(node), paragraph(input), slot);
      ++paragraphs;
      return picture(result);
    },
    updateParagraph(id, node, input, slot) {
      charge(); return picture(text.updateParagraph(id, child(node), paragraph(input), slot));
    },
    destroyParagraph(id, node) {
      charge(); text.destroyParagraph(id, child(node)); --paragraphs;
    },
  });
  function expose(name, value) {
    defineProperty(globalThis, name, {value, writable: false, configurable: false});
  }
  expose('__lim_core', freeze({engine, taffy, skia}));
  expose('__lim_text', paragraphsApi);
  expose('__mbxMountPanel', fn => {
    check(!sealed && !render && typeof fn === 'function');
    render = fn;
  });
  return (vp, parent, state, width, dpr) => {
    check(!failed && !active && typeof render === 'function');
    if (!vp) { sealed = true; return; }
    check(sealed);
    root = opaque(parent);
    calls = fields = 0;
    active = true;
    const result = render(vp, root, state, width, dpr);
    const height = result.height, list = result.hits, hits = [];
    const n = length(list, maxHits);
    for (let i = 0; i < n; i++) {
      const item = list[i], a = item.action;
      const node = item.node, kind = a.kind, id = a.id;
      check(known(node) && typeof kind === 'string' && kind.length <= 8);
      check(id == null || (typeof id === 'string' && id.length <= 40));
      const message = kind === "message" ? JSON.stringify(a.message) : undefined;
      check(message === undefined || message.length <= 4096);
      hits[i] = {node, kind, id, index: a.index, value: a.value, message};
    }
    active = false;
    check(!failed);
    return {height, hits};
  };
})
"#;

#[cfg(test)]
mod tests {
    use super::*;

    // Exercise the ABI without bundling a specific author's layout into the app.
    const PANEL: &str = r#"
      const { engine: e, taffy: t, skia } = __lim_core;
      if (globalThis.__app || globalThis.fetch || globalThis.process || globalThis.require ||
          globalThis.WebSocket || e.createViewport || e.withSpatial ||
          __lim_text.registerFontData || skia.compileRuntimeShader) throw 'unexpected capability';
      const px = t.Dimension.length, inset = t.LengthPercentageAuto.length;
      const place = (x,y,w,h) => ({
        position: t.Position.Absolute, inset: {left:inset(x), top:inset(y)},
        size: {width:px(w), height:px(h)}
      });
      let track, button, container;
      __mbxMountPanel((vp, root, s, w, dpr) => {
        if ('secret' in s || 'samples' in s.stats || s.stats.frames !== 5000) throw 'state';
        if (!container) {
          container = e.createNode(vp);
          e.setVisual(container, {clip:'Children'});
          e.insertBefore(root, container, null);
          track = e.createNode(vp);
          button = e.createNode(vp);
          e.insertBefore(container,track,null);
          e.insertBefore(root,button,null);
        }
        e.setStyle(container,place(10,2,w-20,32));
        e.setStyle(track,place(-6,4,w,18));
        e.setStyle(button,place(w-60,40,100,40));
        e.setVisual(track, {content:[{op:'shape',paint:{color:s.dark?[0,0,1,1]:[1,0,0,1]}}]});
        return {height:w>400?64:60,hits:[
          {node:track,action:{kind:'slider',index:0}},
          {node:button,action:s.running ? {kind:'cancel'} : {kind:'task',id:'measure.A-1_test'}},
          {node:track,action:{kind:'set',index:1,value:s.values[0]}}
        ]};
      });
    "#;

    fn state() -> Value {
        json!({"values":[0.65,0.8], "secret":42, "stats":{"frames":5000,"samples":[42]}})
    }

    // poll_extensions creates the VM outside the nested drawer/layout callbacks.
    // Keep a larger native frame alive across both entry and return so this also
    // exercises optimized builds, regardless of the platform's Rust frame sizes.
    #[inline(never)]
    fn render_in_drawer(panel: &mut Panel, state: &Value) -> Result<Frame> {
        let mut native_frames = [0u8; 320 * 1024];
        std::hint::black_box(&mut native_frames);
        let result = panel.render(state, 320., 2.25);
        std::hint::black_box(&native_frames);
        result
    }

    #[test]
    fn panel_budget_is_independent_of_drawer_stack_depth() -> Result<()> {
        let mut panel = Panel::new(PANEL)?;
        let first = render_in_drawer(&mut panel, &state())?;
        assert_eq!(first.hits.len(), 3);
        assert_eq!(panel.render(&state(), 320., 2.25)?.hits, first.hits);
        let mut running = state();
        running["running"] = true.into();
        let updated = render_in_drawer(&mut panel, &running)?;
        assert_eq!(updated.hits[1].action, Interaction::Cancel);
        Ok(())
    }

    #[test]
    fn recursive_panel_still_fails_closed_in_drawer() -> Result<()> {
        let mut panel = Panel::new("__mbxMountPanel(function recurse(){return 1 + recurse()})")?;
        assert!(render_in_drawer(&mut panel, &state()).is_err());
        assert!(panel.session.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "Set DRAWER_PANEL to the independently bundled panel.js"]
    fn independent_drawer_panel() -> Result<()> {
        let mut panel = Panel::new(&std::fs::read_to_string(std::env::var("DRAWER_PANEL")?)?)?;
        let mut input =
            json!({"values":[0,1,0],"dark":true,"playing":false,"stats":{"ready":true}});
        let frame = render_in_drawer(&mut panel, &input)?;
        assert!(
            frame
                .hits
                .iter()
                .any(|h| h.action == Interaction::Slider(0))
        );
        input["running"] = true.into();
        let frame = render_in_drawer(&mut panel, &input)?;
        assert!(frame.hits.iter().any(|h| h.action == Interaction::Cancel));
        Ok(())
    }

    #[test]
    fn private_trees_resize_clip_and_leave_standalone_logical_pictures() -> Result<()> {
        let mut a = Panel::new(PANEL)?;
        let mut b = Panel::new(PANEL)?;
        let first = a.render(&state(), 640., 2.25)?;
        assert_eq!(first.height, 64.);
        assert_eq!(
            first.hits[0],
            Hit {
                rect: [10., 6., 620., 18.],
                action: Interaction::Slider(0)
            }
        );
        assert_eq!(
            first.hits[1],
            Hit {
                rect: [580., 40., 60., 24.],
                action: Interaction::Task("measure.A-1_test".into())
            }
        );
        assert_eq!(first.hits[2].action, Interaction::Set(1, 0.65));
        let mut next = state();
        next["running"] = true.into();
        next["dark"] = true.into();
        let resized = a.render(&next, 320., 3.)?;
        assert_eq!(resized.height, 60.);
        assert_eq!(
            resized.hits[1],
            Hit {
                rect: [260., 40., 60., 20.],
                action: Interaction::Cancel
            }
        );
        assert_eq!(first.hits, b.render(&state(), 640., 1.)?.hits);
        drop((a, b));
        for (frame, right, color) in [
            (first, 630, sk::Color::RED),
            (resized, 310, sk::Color::BLUE),
        ] {
            let mut surface = sk::surfaces::raster_n32_premul((680, 100)).unwrap();
            let canvas = surface.canvas();
            canvas.clear(sk::Color::GREEN);
            canvas.draw_picture(&frame.picture, None, None);
            let pixels = surface.peek_pixels().unwrap();
            assert_eq!(pixels.get_color((11, 7)), color);
            assert_eq!(pixels.get_color((right - 1, 22)), color);
            assert_eq!(pixels.get_color((right + 1, 12)), sk::Color::GREEN);
            assert_eq!(pixels.get_color((12, 30)), sk::Color::GREEN);
        }
        Ok(())
    }

    #[test]
    fn window_counters_are_optional_and_do_not_forward_private_values() -> Result<()> {
        let mut data = state();
        let projected = |input: &Value| -> Result<Value> {
            let (bytes, _) = snapshot(input)?;
            Ok(serde_json::from_slice::<Value>(&bytes)?["stats"].clone())
        };
        assert!(projected(&data)?.get("windowState").is_none());
        data["stats"] = json!({"ready":true,"windowState":"已分离 2 段","windowsReady":2,
            "processedFrames":9000,"changedFrames":8900,"private":"anything","pcm":[0.2]});
        let stats = projected(&data)?;
        assert_eq!(stats["windowState"], "已分离 2 段");
        assert_eq!(stats["processedFrames"], 9000);
        assert_eq!(stats["changedFrames"], 8900);
        assert_eq!(stats["windowsReady"], 2);
        assert!(stats.get("private").is_none() && stats.get("pcm").is_none());
        data["stats"]["windowState"] = json!("http://localhost/");
        assert!(projected(&data)?.get("windowState").is_none());
        Ok(())
    }

    #[test]
    fn malformed_inputs_and_undeclared_indices_fail_closed() -> Result<()> {
        let mut panel = Panel::new(PANEL)?;
        assert!(panel.render(&state(), f32::NAN, 1.).is_err());
        assert!(panel.render(&state(), 800., 0.).is_err());
        assert!(panel.render(&json!({"values":[-0.1]}), 800., 1.).is_err());
        assert!(
            panel
                .render(&json!({"values":vec![0;17]}), 800., 1.)
                .is_err()
        );
        let mut result = state();
        result["stats"]["frames"] = json!(u64::MAX);
        assert!(snapshot(&result).is_err());
        result["stats"]["frames"] = json!(1);
        result["task"] = json!({"report": "曲".repeat(16_000)});
        assert!(snapshot(&result).is_ok());
        result["task"] = json!({"report": "x".repeat(MAX_STATE)});
        assert!(snapshot(&result).is_err());
        let mut one = state();
        one["values"] = json!([0.5]);
        assert!(panel.render(&one, 300., 2.).is_err());
        assert!(panel.session.is_none());
        for bad in [
            "{kind:'task',id:'../example'}",
            "{kind:'set',index:0.5,value:0.2}",
            "{kind:'set',index:0,value:1.001}",
            "{kind:'navigation'}",
        ] {
            let script = PANEL.replace("{kind:'slider',index:0}", bad);
            let mut p = Panel::new(&script)?;
            assert!(p.render(&state(), 300., 2.).is_err());
        }
        Ok(())
    }

    #[test]
    fn bounded_registration_and_synchronous_updates() -> Result<()> {
        assert!(Panel::new(&" ".repeat(MAX_SCRIPT + 1)).is_err());
        assert!(Panel::new("void 0").is_err());
        assert!(Panel::new("new ArrayBuffer(32*1024*1024); __mbxMountPanel(()=>({}))").is_err());
        assert!(Panel::new("Promise.resolve().then(()=>{}); __mbxMountPanel(()=>({}))").is_err());
        let mut p = Panel::new(
            "__mbxMountPanel((v,r,state)=>{if(state.running)for(;;){} return {height:32,hits:[]}})",
        )?;
        p.render(&state(), 320., 1.)?;
        let mut stalled = state();
        stalled["running"] = true.into();
        let result = p.render(&stalled, 320., 1.);
        assert!(result.is_err_and(|e| e.to_string().contains("timed out")));
        assert!(p.session.is_none());
        assert!(p.render(&state(), 320., 1.).is_err());
        Ok(())
    }

    #[test]
    fn canvas_tree_and_interaction_limits_precede_replay() -> Result<()> {
        for body in [
            "return {height:769,hits:[]}",
            "return {height:32,hits:Array(65)}",
            "e.setVisual(node,{content:Array(1000000)})",
            "e.setVisual(node,{transform:__lim_core.skia.Matrix.scale(512,512)})",
            "for(let i=0;i<400;i++) e.createNode(vp)",
            "for(let i=0;i<30;i++){let child=e.createNode(vp); e.insertBefore(node,child,null); node=child}",
        ] {
            let js = format!(
                "__mbxMountPanel((vp,root)=>{{let e=__lim_core.engine,node=e.createNode(vp);e.insertBefore(root,node,null);{body};return {{height:30,hits:[]}}}})"
            );
            let mut panel = Panel::new(&js)?;
            assert!(panel.render(&state(), 400., 1.).is_err(), "{body}");
            assert!(panel.session.is_none());
        }
        Ok(())
    }
}
