use lim_motion_rquickjs::MotionAdapterStore;
use lim_rquickjs::{EngineHandle, LimJsRuntime, lim_ui_core::UiEngine};
use std::{cell::RefCell, rc::Rc};

#[test]
fn native_fanout_retarget_and_teardown() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).unwrap();
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));
    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), store.clone()))
        .unwrap();
    rt.eval::<()>(r#"
      const e=__lim_core.engine,m=__lim_motion;
      const x=e.createSlot('scalar',0), y=e.createSlot('scalar',1), z=e.createSlot('vec4',[0,0,0,0]);
      const a=e.createSlot('matrix',[1,0,0,0,1,0,0,0,1]);
      const base={inputs:[[x,0]],ops:[['read',0],['constant',10],['mul',0,1]],outputs:[[y,2]]};
      const downstream=m.bindMapping({inputs:[[y,0]],ops:[['read',0],['constant',0],['constant',1]],
        outputs:[[z,1,0,0,1],[a,2,1,0,1,2,0]]});
      const upstream=m.bindMapping(base);
      const tween=m.createScalarTween(x,{curve:'linear',durationSecs:1});
      m.startScalarTween(tween,1,{durationSecs:1,curve:'linear'});
    "#)
    .unwrap();
    let step = |dt| {
        engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, dt).unwrap()))
            .unwrap()
    };
    step(0.5);
    let vals: Vec<f64> = rt.eval("[...e.getSlot(z), ...e.getSlot(a)]").unwrap();
    assert_eq!(vals, [0., 5., 5., 0., 1., 0., 5., 0., 1., 5., 0., 0., 1.]);
    rt.eval::<()>("const expired=e.createSlot('scalar',0);e.destroySlot(expired)")
        .unwrap();
    for expr in [
        "m.replaceMapping(upstream,{...base,inputs:[[expired,0]]})",
        "m.replaceMapping(upstream,{...base,outputs:[[expired,0]]})",
        "m.bindMapping(base)",
        "m.createScalarTween(y,{})",
        "m.bindMapping({...base,outputs:[[x,0]]})",
        "m.replaceMapping(upstream,{...base,inputs:[[z,0]]})",
        "m.replaceMapping(upstream,{...base,ops:[['constant',1],['constant',0],['div',0,1]]})",
        "m.replaceMapping(upstream,{...base,outputs:[[z,0]]})",
        "m.replaceMapping(upstream,{...base,outputs:[[y,0],[y,0]]})",
    ] {
        assert!(rt.eval::<()>(expr).is_err(), "{expr}");
    }
    step(0.25);
    assert_eq!(rt.eval::<f64>("e.getSlot(z)[1]").unwrap(), 7.5);
    rt.eval::<()>("m.replaceMapping(upstream,{...base,outputs:[[y,0]]})")
        .unwrap();
    step(0.);
    assert_eq!(rt.eval::<f64>("e.getSlot(z)[1]").unwrap(), 0.75);
    assert_eq!(store.borrow().mapping_count(), 2);
    rt.eval::<()>(
        "m.unbindMapping(downstream); m.unbindMapping(upstream);
         m.destroyTween(tween); for(const s of [a,z,y,x])e.destroySlot(s)",
    )
    .unwrap();
    assert_eq!(store.borrow().mapping_count(), 0);
    assert_eq!(engine.with_engine(|e| Ok(e.slot_count())).unwrap(), 0);
}

#[test]
fn mapping_atomic_retarget() {
    use std::time::{Duration, Instant};
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).unwrap();
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));
    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), store.clone()))
        .unwrap();
    rt.eval::<()>(
        r#"
      const e=__lim_core.engine,m=__lim_motion;
      const x=e.createSlot('scalar',0), y=e.createSlot('scalar',0);
      const base={inputs:[[x,0]],ops:[['read',0]],outputs:[[y,0]]};
      const graph=m.bindMapping(base);
      const id=m.createScalarTween(x,{initial:0,curve:'linear',durationSecs:.5});
      m.startScalarTween(id,8,{delaySecs:.125});
    "#,
    )
    .unwrap();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let step = |ms| {
        engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_at(e, at(ms), 0.032).unwrap()))
            .unwrap();
        rt.eval::<f64>("e.getSlot(y)").unwrap()
    };
    store.borrow_mut().anchor_runs(start);
    assert_eq!(step(125), 0.);
    assert_eq!(step(375), 4.);
    assert_eq!(step(375), 4.);
    assert!(
        rt.eval::<()>("m.replaceMapping(graph,{...base,inputs:[[y,0]]})")
            .is_err()
    );
    rt.eval::<()>("m.startScalarTween(id,0,{durationSecs:.25,curve:'linear'})")
        .unwrap();
    store.borrow_mut().anchor_runs(at(375));
    assert_eq!(step(350), 4.);
    assert_eq!(step(500), 2.);
    assert_eq!(step(625), 0.);
    assert_eq!(step(625), 0.);
    assert_eq!(store.borrow_mut().drain_settled().len(), 1);
    rt.eval::<()>("m.startScalarTween(id,10);m.cancelTween(id)")
        .unwrap();
    store.borrow_mut().anchor_runs(at(625));
    assert_eq!(step(1200), 0.);
    assert_eq!(store.borrow().pending_settled_count(), 0);
}

#[test]
fn revisions_detect_external_changes_and_expiration() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).unwrap();
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));
    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), store.clone()))
        .unwrap();
    rt.eval::<()>(
        r#"
        const e=__lim_core.engine, m=__lim_motion;
        const x=e.createSlot('scalar', 1), y=e.createSlot('scalar', 0);
        m.bindMapping({inputs:[[x,0]], ops:[['read',0]], outputs:[[y,0]]});
    "#,
    )
    .unwrap();
    let sync = || {
        engine
            .with_engine(|e| Ok(store.borrow_mut().sync_mappings(e)))
            .unwrap()
    };
    assert!(!sync().unwrap());
    assert!(!sync().unwrap());
    rt.eval::<()>("e.setSlot(x, 42)").unwrap();
    assert!(sync().unwrap());
    assert_eq!(rt.eval::<f64>("e.getSlot(y)").unwrap(), 42.);
    assert!(!sync().unwrap());
    rt.eval::<()>("e.destroySlot(x)").unwrap();
    assert!(sync().is_err());
    assert!(sync().is_err());
    let mut a = UiEngine::new();
    assert_ne!(a.slot_revision(), UiEngine::new().slot_revision());
    let before = a.slot_revision();
    let slot = a.create_slot(3_f32);
    let version = a.slot_revision();
    assert_ne!(before, version);
    assert!(!a.set_slot(slot, 3.).unwrap());
    assert_eq!(a.slot_revision(), version);
    a.destroy_slot(slot).unwrap();
    assert_ne!(a.slot_revision(), version);
}
