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
    for expr in [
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
