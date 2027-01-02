use super::*;

#[test]
fn focus_ring_tracks_world_rect() {
    let mut b = transition_boundaries::home(390., 844., 1.);
    let focusable = b.app.focusable_nodes(&mut b.engine);
    let (id, origin) = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(id, r)| {
            focusable.contains(id) && r.top > 120. && r.bottom < 650. && r.width() > 100.
        })
        .expect("focusable visible card");
    b.app.focus = Some(id);
    b.draw();
    let slots = b.slot_view();
    let t = Instant::now().max(b.app.last_tick) + Duration::from_millis(200);
    w7_step_draw(&mut b, t);
    for (index, offset) in [0., 5., 10., 20., 30.].into_iter().enumerate() {
        b.ts_page_scroll_jump(offset);
        b.draw_at(t + Duration::from_secs_f64(index as f64 / 120.));
        let r = b.app.scene.bounds(&mut b.engine, id).unwrap();
        assert!((r.top - origin.top + offset).abs() < 0.001);
        assert_eq!(
            *b.engine.get_slot(slots.focus_rect).unwrap(),
            [r.left, r.top, r.width(), r.height()]
        );
        assert_eq!(
            *b.engine.get_slot(slots.focus_outline).unwrap(),
            [r.left - 3., r.top - 3., r.width() + 6., r.height() + 6.]
        );
    }
    b.app.teardown(&mut b.engine);
}

#[test]
fn ime_anchor_uses_active_editor() {
    let mut b = transition_boundaries::home(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    b.app.focus_search();
    b.draw();
    let target = b.app.active_ts_text_target().expect("mounted editor");
    let first = b
        .app
        .ts_ime_geometry(&mut b.engine, &target)
        .unwrap()
        .caret_rect;
    let r = b.app.scene.bounds(&mut b.engine, target.node_id).unwrap();
    assert!(first.x >= r.left && first.y >= r.top && first.y + first.height <= r.bottom + 0.001);
    assert!(first.width > 0. && first.width < r.width());
    b.app.text_with_engine(&mut b.engine, "输入AB");
    b.app.flush_pending_ts_text_events(&mut b.engine);
    b.draw();
    let next = b
        .app
        .ts_ime_geometry(&mut b.engine, &target)
        .unwrap()
        .caret_rect;
    assert!(
        next.x > first.x && next.x <= r.right && next.y == first.y,
        "{first:?} -> {next:?}"
    );
    let mut stale = target.clone();
    stale.page_generation = stale.page_generation.wrapping_sub(1);
    assert!(b.app.ts_ime_geometry(&mut b.engine, &stale).is_none());
    b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
    b.settled();
    assert!(b.app.ts_ime_geometry(&mut b.engine, &target).is_none());
    b.app.teardown(&mut b.engine);
}
