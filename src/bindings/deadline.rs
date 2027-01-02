//! One-shot monotonic UI deadlines. IDs are scoped to one runtime.
use lim_rquickjs::rquickjs::{self, Ctx, Function, Object};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(crate) struct Deadlines(Rc<RefCell<BTreeMap<u32, Instant>>>);
impl Deadlines {
    pub fn next(&self) -> Option<Instant> {
        self.0.borrow().values().copied().min()
    }
    pub fn take_due(&self, now: Instant) -> Option<u32> {
        let mut map = self.0.borrow_mut();
        let id = map
            .iter()
            .filter(|(_, at)| **at <= now)
            .min_by_key(|(_, at)| **at)
            .map(|(id, _)| *id)?;
        map.remove(&id);
        Some(id)
    }
    pub fn clear(&self) {
        self.0.borrow_mut().clear()
    }
    pub fn install(&self, ctx: &Ctx<'_>) -> rquickjs::Result<()> {
        let api = Object::new(ctx.clone())?;
        let deadlines = self.clone();
        api.set(
            "arm",
            Function::new(ctx.clone(), move |id: u32, ms: u32| {
                deadlines
                    .0
                    .borrow_mut()
                    .insert(id, crate::motion::now() + Duration::from_millis(ms.into()));
            })?,
        )?;
        let deadlines = self.clone();
        api.set(
            "cancel",
            Function::new(ctx.clone(), move |id: u32| {
                deadlines.0.borrow_mut().remove(&id);
            })?,
        )?;
        ctx.globals().set("__lim_deadline", api)
    }
}
