//! Retained numeric bindings. Validation, allocation and sorting happen at registration.
use super::*;
use MotionError::InvalidState as Invalid;
use lim_motion::{Mapping, MappingOp};
use lim_rquickjs::{TypedSlot, lim_ui_core::ErasedSlot, rquickjs::Result as JsResult};
use std::collections::HashSet;

#[derive(Debug)]
pub(super) struct Binding {
    id: u32,
    sources: Vec<(TypedSlot, usize)>,
    targets: Vec<TypedSlot>,
    transform: Mapping,
    inputs: Vec<f64>,
    scratch: Vec<f64>,
    results: Vec<f64>,
    initialized: bool,
}

fn width(slot: TypedSlot) -> usize {
    match slot {
        TypedSlot::Scalar(_) => 1,
        TypedSlot::Vec2(_) => 2,
        TypedSlot::Vec4(_) => 4,
        TypedSlot::Matrix(_) => 6,
        TypedSlot::Image(_) => 0,
    }
}

impl Binding {
    fn sync(&mut self, e: &mut UiEngine) -> Result<bool, MotionError> {
        let mut dirty = !self.initialized;
        for (&(s, c), x) in self.sources.iter().zip(&mut self.inputs) {
            let v = match s {
                TypedSlot::Scalar(s) => e.get_slot(s).copied(),
                TypedSlot::Vec2(s) => e.get_slot(s).map(|v| v[c]),
                TypedSlot::Vec4(s) => e.get_slot(s).map(|v| v[c]),
                _ => return Err(Invalid("invalid input type")),
            }
            .map_err(|_| Invalid("expired input"))?;
            dirty |= *x != f64::from(v);
            *x = f64::from(v);
        }
        if !dirty {
            return Ok(false);
        }
        self.initialized = false;
        self.transform
            .eval(&self.inputs, &mut self.scratch, &mut self.results)?;
        if self.results.iter().any(|v| !(*v as f32).is_finite()) {
            return Err(Invalid("output overflow"));
        }
        // No setter can fail for a valid typed slot while we own this engine exclusively.
        for &s in &self.targets {
            match s {
                TypedSlot::Scalar(s) => e.get_slot(s).map(|_| ()),
                TypedSlot::Vec2(s) => e.get_slot(s).map(|_| ()),
                TypedSlot::Vec4(s) => e.get_slot(s).map(|_| ()),
                TypedSlot::Matrix(s) => e.get_slot(s).map(|_| ()),
                _ => return Err(Invalid("invalid output type")),
            }
            .map_err(|_| Invalid("expired output"))?;
        }
        let mut out = self.results.as_slice();
        let mut changed = false;
        for &s in &self.targets {
            let f = |i: usize| out[i] as f32;
            changed |= match s {
                TypedSlot::Scalar(s) => e.set_slot(s, f(0)),
                TypedSlot::Vec2(s) => e.set_slot(s, [f(0), f(1)]),
                TypedSlot::Vec4(s) => e.set_slot(s, [f(0), f(1), f(2), f(3)]),
                TypedSlot::Matrix(s) => e.set_slot(
                    s,
                    sk::Matrix::new_all(f(0), f(1), f(2), f(3), f(4), f(5), 0., 0., 1.),
                ),
                _ => return Err(Invalid("invalid output type")),
            }
            .map_err(|_| Invalid("failed to publish mapping"))?;
            out = &out[width(s)..];
        }
        self.initialized = true;
        Ok(changed)
    }
}

impl MotionAdapterStore {
    /// Synchronize external numeric inputs without advancing any clock.
    pub fn sync_mappings(&mut self, engine: &mut UiEngine) -> Result<bool, MotionError> {
        if self.mapped_at == Some(engine.slot_revision()) {
            return Ok(false);
        }
        let mut changed = false;
        for m in &mut self.mappings {
            changed |= m.sync(engine)?;
        }
        // All consumers have seen their upstream writes in topological order.
        self.mapped_at = Some(engine.slot_revision());
        Ok(changed)
    }

    /// Number of retained transforms, independent of active clocks.
    pub fn mapping_count(&self) -> usize {
        self.mappings.len()
    }

    fn controlled(&self, key: ErasedSlot) -> bool {
        self.springs.values().any(|s| s.slot.erase() == key)
            || self.clocks.values().any(|s| s.slot.erase() == key)
            || self.lenses.values().any(|s| {
                s.geom_slot.erase() == key || s.deform_slot.is_some_and(|v| v.erase() == key)
            })
            || self.elastics.values().any(|s| {
                s.matrix_slot.erase() == key || s.energy_slot.is_some_and(|v| v.erase() == key)
            })
            || self.heroes.values().any(|s| {
                s.matrix_slot.erase() == key || s.alpha_slot.is_some_and(|v| v.erase() == key)
            })
            || self.tweens.values().any(|s| match s.payload {
                TweenPayload::Scalar { slot, .. } => slot.erase() == key,
                TweenPayload::Vec4 { slot, .. } => slot.erase() == key,
                TweenPayload::Matrix { slot, .. } => slot.erase() == key,
            })
    }

    fn register(&mut self, e: &mut UiEngine, mut next: Binding) -> Result<u32, MotionError> {
        if next.id == 0 {
            next.id = self
                .allocate_id()
                .map_err(|_| Invalid("mapping id overflow"))?;
        } else if !self.mappings.iter().any(|m| m.id == next.id) {
            return Err(Invalid("unknown mapping"));
        }
        let id = next.id;
        let mut pending: Vec<_> = self
            .mappings
            .iter()
            .filter(|m| m.id != id)
            .chain([&next])
            .collect();
        let mut produced = HashSet::new();
        for m in &pending {
            for &s in &m.targets {
                if !produced.insert(s) || self.controlled(s.erase()) {
                    return Err(Invalid("multiple writers for a slot"));
                }
            }
        }
        let mut order = HashMap::new();
        while !pending.is_empty() {
            let Some(i) = pending
                .iter()
                .position(|m| m.sources.iter().all(|(s, _)| !produced.contains(s)))
            else {
                return Err(Invalid("cyclic mapping"));
            };
            let m = pending.remove(i);
            order.insert(m.id, order.len());
            for s in &m.targets {
                produced.remove(s);
            }
        }
        // Keep the previous binding intact until the replacement has a valid first sample.
        next.sync(e)?;
        self.mapped_at = None;
        self.mappings.retain(|m| m.id != id);
        self.mappings.push(next);
        self.mappings.sort_unstable_by_key(|m| order[&m.id]);
        Ok(id)
    }
}

pub(super) fn check_target(
    ctx: &Ctx<'_>,
    store: &RefCell<MotionAdapterStore>,
    slot: ErasedSlot,
) -> JsResult<()> {
    let s = store
        .try_borrow()
        .map_err(|_| throw_js(ctx, "busy motion store"))?;
    if s.mappings
        .iter()
        .any(|m| m.targets.iter().any(|v| v.erase() == slot))
    {
        return Err(throw_js(ctx, "multiple writers for a slot"));
    }
    Ok(())
}

fn op(ctx: &Ctx<'_>, a: Array<'_>) -> JsResult<MappingOp> {
    use MappingOp::*;
    let err = || throw_js(ctx, "invalid mapping operation");
    let name: String = a.get(0)?;
    let reg = |i: usize| {
        parse_u32(&a.get(i)?, "register")
            .map(|v| v as usize)
            .map_err(|_| err())
    };
    let number = |i: usize| a.get::<Value<'_>>(i)?.as_number().ok_or_else(err);
    Ok(match (name.as_str(), a.len()) {
        ("read", 2) => Input(reg(1)?),
        ("constant", 2) => Constant(number(1)?),
        ("abs", 2) => Abs(reg(1)?),
        ("floor", 2) => Floor(reg(1)?),
        ("round", 2) => Round(reg(1)?),
        ("trunc", 2) => Trunc(reg(1)?),
        ("linear" | "ease" | "smooth" | "cover", 2) => {
            Curve(reg(1)?, parse_curve_spec(&a.get(0)?).map_err(|_| err())?)
        }
        ("add", 3) => Add(reg(1)?, reg(2)?),
        ("sub", 3) => Sub(reg(1)?, reg(2)?),
        ("mul", 3) => Mul(reg(1)?, reg(2)?),
        ("div", 3) => Div(reg(1)?, reg(2)?),
        ("min", 3) => Min(reg(1)?, reg(2)?),
        ("max", 3) => Max(reg(1)?, reg(2)?),
        ("lerp", 4) => Lerp(reg(1)?, reg(2)?, reg(3)?),
        ("clamp", 4) => Clamp(reg(1)?, reg(2)?, reg(3)?),
        ("select", 4) => Select(reg(1)?, reg(2)?, reg(3)?),
        ("stops", len) if len >= 6 && len % 2 == 0 => {
            let points = (2..len)
                .step_by(2)
                .map(|i| Ok([number(i)?, number(i + 1)?]))
                .collect::<JsResult<_>>()?;
            Stops(reg(1)?, points)
        }
        _ => return Err(err()),
    })
}

fn parse<'js>(ctx: &Ctx<'js>, eng: &EngineHandle, spec: Object<'js>, id: u32) -> JsResult<Binding> {
    let mut sources = Vec::new();
    for src in spec.get::<_, Array>("inputs")?.iter::<Array>() {
        let src = src?;
        let s = to_js_binding(ctx, eng.extract_slot(&src.get(0)?))?;
        let c = parse_u32(&src.get(1)?, "channel").map_err(|m| throw_js(ctx, m))? as usize;
        if src.len() != 2 || c >= width(s) || matches!(s, TypedSlot::Matrix(_)) {
            return Err(throw_js(ctx, "invalid input channel"));
        }
        sources.push((s, c));
    }
    let ops = spec
        .get::<_, Array>("ops")?
        .iter::<Array>()
        .map(|a| op(ctx, a?))
        .collect::<JsResult<Box<[_]>>>()?;
    let mut targets = Vec::new();
    let mut refs = Vec::new();
    for dst in spec.get::<_, Array>("outputs")?.iter::<Array>() {
        let dst = dst?;
        let s = to_js_binding(ctx, eng.extract_slot(&dst.get(0)?))?;
        if width(s) == 0 || dst.len() != 1 + width(s) {
            return Err(throw_js(ctx, "invalid mapping width"));
        }
        for i in 1..dst.len() {
            refs.push(parse_u32(&dst.get(i)?, "output").map_err(|m| throw_js(ctx, m))? as usize);
        }
        targets.push(s);
    }
    let results = vec![0.; refs.len()];
    let transform = Mapping::new(sources.len(), ops, refs.into_boxed_slice())
        .map_err(|m| throw_js(ctx, m.to_string()))?;
    Ok(Binding {
        id,
        inputs: vec![0.; sources.len()],
        scratch: vec![0.; transform.scratch_len()],
        transform,
        results,
        sources,
        targets,
        initialized: false,
    })
}

pub(super) fn install<'js>(
    ctx: &Ctx<'js>,
    ns: &Object<'js>,
    eng: EngineHandle,
    store: Rc<RefCell<MotionAdapterStore>>,
) -> JsResult<()> {
    let st = Rc::clone(&store);
    let bind = move |ctx: Ctx<'js>, id: u32, spec: Object<'js>| -> JsResult<u32> {
        let next = parse(&ctx, &eng, spec, id)?;
        let mut state = st
            .try_borrow_mut()
            .map_err(|_| throw_js(&ctx, "busy motion store"))?;
        to_js_binding(&ctx, eng.with_engine(|e| Ok(state.register(e, next))))?
            .map_err(|m| throw_js(&ctx, m.to_string()))
    };
    let create = bind.clone();
    ns.set(
        "bindMapping",
        Function::new(ctx.clone(), move |ctx: Ctx<'js>, spec: Object<'js>| {
            create(ctx, 0, spec)
        })?,
    )?;
    ns.set(
        "replaceMapping",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, id: Value<'js>, spec: Object<'js>| {
                let id = parse_u32(&id, "id").map_err(|m| throw_js(&ctx, m))?;
                if id == 0 {
                    return Err(throw_js(&ctx, "invalid id"));
                }
                bind(ctx, id, spec).map(|_| ())
            },
        )?,
    )?;
    ns.set(
        "unbindMapping",
        Function::new(ctx.clone(), move |ctx: Ctx<'js>, id: Value<'js>| {
            let id = parse_u32(&id, "id").map_err(|m| throw_js(&ctx, m))?;
            let mut st = store
                .try_borrow_mut()
                .map_err(|_| throw_js(&ctx, "busy motion store"))?;
            let i = st
                .mappings
                .iter()
                .position(|m| m.id == id)
                .ok_or_else(|| throw_js(&ctx, "unknown mapping"))?;
            st.mappings.remove(i);
            st.mapped_at = None;
            Ok::<_, lim_rquickjs::rquickjs::Error>(())
        })?,
    )?;
    Ok(())
}
