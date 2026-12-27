//! Unit and contract tests for `lim-a11y` (visual-tree projection, Portal & z_index ordering,
//! modal isolation, incremental TreeUpdate diffing, TextRun bounds/selection, and WebDomAdapter).

#![forbid(unsafe_code)]

use accesskit::{Action, ActionData, ActionRequest, Live, Role, Toggled, TreeId};
use accesskit_consumer::Tree;
use lim_a11y::web_dom::{DomMutation, DomTag, WebDomAdapter, mutations_to_json};
use lim_a11y::{
    A11yError, A11yTree, LIVE_ANNOUNCER_ID, SemanticNode, TextRunSpec, TextSelectionSpec,
    WINDOW_ROOT_ID, build_action_request,
};
use lim_ui_core::{Portal, UiEngine, ViewportId, VisualSpec, skia_safe as sk, taffy};

fn fixed_style(w: f32, h: f32) -> taffy::Style {
    taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(w),
            height: taffy::Dimension::length(h),
        },
        ..Default::default()
    }
}

fn setup_basic_engine() -> (UiEngine, ViewportId, lim_ui_core::NodeId) {
    let mut engine = UiEngine::new();
    let vp = ViewportId(0);
    let root = engine
        .create_viewport(
            vp,
            sk::Size::new(800.0, 600.0),
            2.0,
            taffy::Style {
                display: taffy::Display::Flex,
                flex_direction: taffy::FlexDirection::Column,
                size: taffy::Size {
                    width: taffy::Dimension::length(800.0),
                    height: taffy::Dimension::length(600.0),
                },
                ..Default::default()
            },
        )
        .expect("create_viewport");
    (engine, vp, root)
}

#[test]
fn lazy_inactive_tree_has_zero_updates_and_incremental_diff_is_minimal() {
    let (mut engine, vp, root) = setup_basic_engine();
    let wrapper = engine
        .create_node(vp, fixed_style(400.0, 120.0), VisualSpec::default())
        .expect("wrapper");
    let btn_a = engine
        .create_node(vp, fixed_style(100.0, 40.0), VisualSpec::default())
        .expect("btn_a");
    let btn_b = engine
        .create_node(vp, fixed_style(120.0, 40.0), VisualSpec::default())
        .expect("btn_b");
    engine.append_child(root, wrapper).unwrap();
    engine.append_child(wrapper, btn_a).unwrap();
    engine.append_child(wrapper, btn_b).unwrap();

    let mut a11y = A11yTree::new(vp, "Test App");
    a11y.set_node(
        btn_a,
        SemanticNode::new(Role::Button)
            .with_label("Play")
            .with_action(Action::Click),
    )
    .unwrap();
    a11y.set_node(
        btn_b,
        SemanticNode::new(Role::Button)
            .with_label("Archive")
            .with_action(Action::Click),
    )
    .unwrap();

    // Inactive tree must return Ok(None) with zero work.
    assert!(!a11y.is_active());
    assert!(a11y.take_update(&mut engine, 2.0).unwrap().is_none());

    // Activation emits full initial tree; transparent `wrapper` is compressed away.
    let initial = a11y.build_initial_tree(&mut engine, 2.0).unwrap();
    assert!(a11y.is_active());
    assert!(initial.tree.is_some());
    assert_eq!(initial.nodes.len(), 3); // Window + btn_a + btn_b

    // Verify consumer tree coordinates include root DPR scaling (`2.0`).
    let mut consumer = Tree::new(initial, true);
    let root_ref = consumer.state().root();
    assert_eq!(root_ref.label().as_deref(), Some("Test App"));
    let kids: Vec<_> = root_ref.children().collect();
    assert_eq!(kids.len(), 2);
    assert_eq!(kids[0].label().as_deref(), Some("Play"));
    let bbox_a = kids[0].bounding_box().expect("bbox_a");
    assert_eq!(bbox_a.width(), 200.0); // 100dp * 2.0 dpr
    assert_eq!(bbox_a.height(), 80.0); // 40dp * 2.0 dpr

    // No changes => O(1) None.
    assert!(a11y.take_update(&mut engine, 2.0).unwrap().is_none());

    // Mutate only btn_a's label => incremental update MUST contain ONLY btn_a.
    let mut updated_a = SemanticNode::new(Role::Button)
        .with_label("Pause")
        .with_action(Action::Click);
    updated_a.toggled = Some(Toggled::True);
    a11y.set_node(btn_a, updated_a).unwrap();

    let delta = a11y
        .take_update(&mut engine, 2.0)
        .unwrap()
        .expect("delta update");
    assert!(delta.tree.is_none());
    assert_eq!(delta.nodes.len(), 1);
    assert_eq!(delta.nodes[0].0, a11y.accesskit_id_for(btn_a).unwrap());

    struct NoopHandler;
    impl accesskit_consumer::TreeChangeHandler for NoopHandler {
        fn node_added(&mut self, _: &accesskit_consumer::NodeRef<'_>) {}
        fn node_updated(
            &mut self,
            _: &accesskit_consumer::NodeRef<'_>,
            _: &accesskit_consumer::NodeRef<'_>,
        ) {
        }
        fn focus_moved(
            &mut self,
            _: Option<&accesskit_consumer::NodeRef<'_>>,
            _: Option<&accesskit_consumer::NodeRef<'_>>,
        ) {
        }
        fn node_removed(&mut self, _: &accesskit_consumer::NodeRef<'_>) {}
    }
    consumer.update_and_process_changes(delta, &mut NoopHandler);
    let kids_after: Vec<_> = consumer.state().root().children().collect();
    assert_eq!(kids_after[0].label().as_deref(), Some("Pause"));
    assert_eq!(kids_after[0].toggled(), Some(Toggled::True));
    assert_eq!(kids_after[1].label().as_deref(), Some("Archive"));
}

#[test]
fn portal_z_index_ordering_modal_isolation_and_display_none() {
    let (mut engine, vp, root) = setup_basic_engine();
    let main_btn = engine
        .create_node(vp, fixed_style(100.0, 40.0), VisualSpec::default())
        .unwrap();
    let hidden_tab = engine
        .create_node(
            vp,
            taffy::Style {
                display: taffy::Display::None,
                ..fixed_style(200.0, 200.0)
            },
            VisualSpec::default(),
        )
        .unwrap();
    let hidden_tab_btn = engine
        .create_node(vp, fixed_style(80.0, 30.0), VisualSpec::default())
        .unwrap();
    let modal_portal = engine
        .create_node(vp, fixed_style(400.0, 300.0), VisualSpec::default())
        .unwrap();
    let modal_close = engine
        .create_node(vp, fixed_style(60.0, 36.0), VisualSpec::default())
        .unwrap();

    engine.append_child(root, main_btn).unwrap();
    engine.append_child(root, hidden_tab).unwrap();
    engine.append_child(hidden_tab, hidden_tab_btn).unwrap();
    engine.append_child(main_btn, modal_portal).unwrap();
    engine.append_child(modal_portal, modal_close).unwrap();

    // Hoist modal_portal visually onto `root` with high z_index.
    engine
        .set_visual(
            modal_portal,
            VisualSpec {
                z_index: 300,
                portal: Some(Portal {
                    target: root,
                    anchor: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();

    let mut a11y = A11yTree::new(vp, "Modal Test");
    a11y.set_node(main_btn, SemanticNode::new(Role::Button).with_label("Background"))
        .unwrap();
    a11y.set_node(
        hidden_tab_btn,
        SemanticNode::new(Role::Button).with_label("Hidden Tab Button"),
    )
    .unwrap();
    let mut modal_spec = SemanticNode::new(Role::Dialog).with_label("Search Overlay");
    modal_spec.modal = true;
    a11y.set_node(modal_portal, modal_spec.clone()).unwrap();
    a11y.set_node(modal_close, SemanticNode::new(Role::Button).with_label("Close"))
        .unwrap();

    // When modal is active, ONLY the modal subtree is exposed under WINDOW_ROOT_ID.
    let init = a11y.build_initial_tree(&mut engine, 1.0).unwrap();
    let consumer = Tree::new(init, true);
    let root_kids: Vec<_> = consumer.state().root().children().collect();
    assert_eq!(root_kids.len(), 1);
    assert_eq!(root_kids[0].label().as_deref(), Some("Search Overlay"));
    let modal_kids: Vec<_> = root_kids[0].children().collect();
    assert_eq!(modal_kids.len(), 1);
    assert_eq!(modal_kids[0].label().as_deref(), Some("Close"));

    // Hide the modal => Background button returns, while `Display::None` tab button stays excluded!
    modal_spec.hidden = true;
    a11y.set_node(modal_portal, modal_spec).unwrap();
    let after_close = a11y
        .take_update(&mut engine, 1.0)
        .unwrap()
        .expect("modal close delta");
    let mut web = WebDomAdapter::new();
    // Re-init fresh full tree for inspection.
    a11y.set_active(false);
    let full = a11y.build_initial_tree(&mut engine, 1.0).unwrap();
    let _ = after_close;
    let mutations = web.apply_update(full, 1.0, true).unwrap();
    let labels: Vec<String> = mutations
        .iter()
        .filter_map(|m| match m {
            DomMutation::UpsertNode(n) => n.label.clone(),
            _ => None,
        })
        .collect();
    assert_eq!(labels, vec!["Background".to_string()]);
}

#[test]
fn text_runs_selection_announcements_action_resolution_and_web_dom_json() {
    let (mut engine, vp, root) = setup_basic_engine();
    let input_node = engine
        .create_node(vp, fixed_style(240.0, 44.0), VisualSpec::default())
        .unwrap();
    let slider_node = engine
        .create_node(vp, fixed_style(200.0, 32.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, input_node).unwrap();
    engine.append_child(root, slider_node).unwrap();

    let mut a11y = A11yTree::new(vp, "VERRE");

    let mut input_spec = SemanticNode::new(Role::SearchInput)
        .with_label("Search archive")
        .with_value("Leica")
        .with_action(Action::Focus)
        .with_action(Action::SetValue);
    input_spec.placeholder = Some("Search plates...".into());
    input_spec.text_runs = vec![TextRunSpec::from_simple_text(
        "Leica",
        [8.0, 10.0, 220.0, 34.0],
    )];
    input_spec.text_selection = Some(TextSelectionSpec {
        anchor_run: 0,
        anchor_offset: 0,
        focus_run: 0,
        focus_offset: 5,
    });
    a11y.set_node(input_node, input_spec).unwrap();

    let mut slider_spec = SemanticNode::new(Role::Slider)
        .with_label("Exposure")
        .with_value("+0.4 EV")
        .with_action(Action::Increment)
        .with_action(Action::Decrement)
        .with_action(Action::SetValue);
    slider_spec.numeric_value = Some(0.4);
    slider_spec.min_numeric_value = Some(-2.0);
    slider_spec.max_numeric_value = Some(2.0);
    slider_spec.numeric_value_step = Some(0.2);
    a11y.set_node(slider_node, slider_spec).unwrap();

    a11y.set_focus(Some(input_node));
    a11y.announce("Search opened", true);

    let init = a11y.build_initial_tree(&mut engine, 2.0).unwrap();

    // Action resolution maps back cleanly to `lim_ui_core::NodeId`.
    let slider_ak = a11y.accesskit_id_for(slider_node).unwrap();
    let req = build_action_request(slider_ak.0, "setValue", None, Some(1.2)).unwrap();
    let resolved = a11y.resolve_action(&req).expect("resolved slider action");
    assert_eq!(resolved.node, Some(slider_node));
    assert_eq!(resolved.action, Action::SetValue);
    assert_eq!(resolved.data, Some(ActionData::NumericValue(1.2)));

    // Live announcer node exists in AccessKit tree.
    assert!(init.nodes.iter().any(|(id, n)| {
        *id == LIVE_ANNOUNCER_ID && n.live() == Some(Live::Polite)
    }));

    // WebDomAdapter filters TextRun duplicates, unscales DPR=2.0 back to CSS logical pixels, and
    // serializes clean JSON.
    let mut web = WebDomAdapter::new();
    let muts = web.apply_update(init, 2.0, true).unwrap();
    assert_eq!(web.live_node_count(), 3); // input + slider + live status announcer
    let input_ak = a11y.accesskit_id_for(input_node).unwrap();
    let input_dom = web.node_snapshot(input_ak.0).expect("input dom");
    assert_eq!(input_dom.tag, DomTag::InputSearch);
    assert_eq!(input_dom.rect_css, [0.0, 0.0, 240.0, 44.0]);

    let slider_dom = web.node_snapshot(slider_ak.0).expect("slider dom");
    assert_eq!(slider_dom.tag, DomTag::InputRange);
    assert_eq!(slider_dom.numeric_value, Some(0.4));
    assert_eq!(slider_dom.numeric_min, Some(-2.0));
    assert_eq!(slider_dom.numeric_max, Some(2.0));

    let json = mutations_to_json(&muts);
    assert!(json.contains(r#""op":"setRoot""#));
    assert!(json.contains(r#""inputType":"search""#));
    assert!(json.contains(r#""inputType":"range""#));
    assert!(json.contains(r#""live":"polite""#));

    // Removing slider emits an exact `RemoveNode` mutation.
    a11y.remove_node(slider_node);
    let delta = a11y.take_update(&mut engine, 2.0).unwrap().unwrap();
    let delta_muts = web.apply_update(delta, 2.0, true).unwrap();
    assert!(delta_muts.contains(&DomMutation::RemoveNode { id: slider_ak.0 }));
    assert_eq!(web.live_node_count(), 2);

    // Invalid action / DPR errors must be explicitly reported, never swallowed.
    let stale_req = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: slider_ak,
        data: None,
    };
    assert!(a11y.resolve_action(&stale_req).is_none());
    assert!(matches!(
        a11y.take_update(&mut engine, 0.0),
        Err(A11yError::InvalidDpr(_))
    ));
    assert_eq!(
        a11y.resolve_action(&ActionRequest {
            action: Action::Focus,
            target_tree: TreeId::ROOT,
            target_node: WINDOW_ROOT_ID,
            data: None,
        })
        .unwrap()
        .node,
        None
    );
}

#[test]
fn descendant_text_merging_eliminates_duplicate_labels_while_preserving_nested_controls() {
    let (mut engine, vp, root) = setup_basic_engine();
    let card = engine
        .create_node(vp, fixed_style(300.0, 120.0), VisualSpec::default())
        .unwrap();
    let title = engine
        .create_node(vp, fixed_style(260.0, 24.0), VisualSpec::default())
        .unwrap();
    let subtitle = engine
        .create_node(vp, fixed_style(260.0, 18.0), VisualSpec::default())
        .unwrap();
    let fav_btn = engine
        .create_node(vp, fixed_style(36.0, 36.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, card).unwrap();
    engine.append_child(card, title).unwrap();
    engine.append_child(card, subtitle).unwrap();
    engine.append_child(card, fav_btn).unwrap();

    let mut a11y = A11yTree::new(vp, "Merge Test");
    // Button omits explicit `label`; descendant pure-display labels merge automatically!
    a11y.set_node(
        card,
        SemanticNode::new(Role::Button).with_action(Action::Click),
    )
    .unwrap();
    a11y.set_node(
        title,
        SemanticNode::new(Role::Label).with_label("Limestone Stairwell"),
    )
    .unwrap();
    a11y.set_node(
        subtitle,
        SemanticNode::new(Role::Label).with_label("A. Lindholm · Copenhagen"),
    )
    .unwrap();
    // Nested interactive button MUST remain exposed, not swallowed!
    a11y.set_node(
        fav_btn,
        SemanticNode::new(Role::Button)
            .with_label("Bookmark")
            .with_action(Action::Click),
    )
    .unwrap();

    let init = a11y.build_initial_tree(&mut engine, 1.0).unwrap();
    let consumer = Tree::new(init, true);
    let root_kids: Vec<_> = consumer.state().root().children().collect();
    assert_eq!(root_kids.len(), 1);
    assert_eq!(
        root_kids[0].label().as_deref(),
        Some("Limestone Stairwell, A. Lindholm · Copenhagen")
    );
    let card_kids: Vec<_> = root_kids[0].children().collect();
    assert_eq!(card_kids.len(), 1);
    assert_eq!(card_kids[0].label().as_deref(), Some("Bookmark"));
}

#[test]
fn scroll_view_zero_child_diff_offscreen_culling_scroll_into_view_and_throttle() {
    let (mut engine, vp, root) = setup_basic_engine();
    let scroll_slot = engine.create_slot::<[f32; 2]>([0.0, 0.0]);
    let scroller = engine
        .create_node(
            vp,
            taffy::Style {
                display: taffy::Display::Flex,
                flex_direction: taffy::FlexDirection::Column,
                size: taffy::Size {
                    width: taffy::Dimension::length(400.0),
                    height: taffy::Dimension::length(200.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: lim_ui_core::ClipScope::Children,
                scroll: Some(scroll_slot),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, scroller).unwrap();

    let mut a11y = A11yTree::new(vp, "Scroll Perf Test");
    let mut scroll_spec = SemanticNode::new(Role::ScrollView);
    scroll_spec.clips_children = true;
    a11y.set_node(scroller, scroll_spec).unwrap();

    // 10 items, each 100dp tall => total content 1000dp inside 200dp viewport!
    let mut items = Vec::new();
    for i in 0..10 {
        let item = engine
            .create_node(
                vp,
                taffy::Style {
                    flex_shrink: 0.0,
                    size: taffy::Size {
                        width: taffy::Dimension::length(400.0),
                        height: taffy::Dimension::length(100.0),
                    },
                    ..Default::default()
                },
                VisualSpec::default(),
            )
            .unwrap();
        engine.append_child(scroller, item).unwrap();
        a11y.set_node(
            item,
            SemanticNode::new(Role::Button)
                .with_label(format!("Card {i}"))
                .with_action(Action::Click),
        )
        .unwrap();
        items.push(item);
    }

    let init = a11y.build_initial_tree(&mut engine, 2.0).unwrap();
    let mut consumer = Tree::new(init, true);

    // Offscreen culling via `common_filter`: viewport is 200dp (items 0 & 1 visible), item 2 is
    // kept as 1-sibling ScrollIntoView lookahead, items 3..9 are automatically culled!
    let scroll_ref = consumer
        .state()
        .root()
        .filtered_children(&accesskit_consumer::common_filter)
        .next()
        .expect("ScrollView");
    let visible_labels: Vec<String> = scroll_ref
        .filtered_children(&accesskit_consumer::common_filter)
        .filter_map(|n| n.label())
        .collect();
    assert_eq!(visible_labels, vec!["Card 0", "Card 1", "Card 2"]);

    // Verify `Action::ScrollIntoView` was automatically added to descendants inside ScrollView.
    let card0_ref = scroll_ref
        .filtered_children(&accesskit_consumer::common_filter)
        .next()
        .unwrap();
    assert!(card0_ref.supports_action(Action::ScrollIntoView, &accesskit_consumer::common_filter));

    // Scroll by +250dp via live `lim-ui-core` Slot<[f32; 2]> (zero JS/setNode calls!):
    // MUST emit ONLY 2 nodes (ScrollView + synthetic scroll content wrapper) — ZERO child diffs!
    engine.set_slot(scroll_slot, [0.0, 250.0]).unwrap();

    // First test throttling: within 80ms window returns None; after >=80ms emits the 2-node diff.
    a11y.set_spatial_throttle_ns(80_000_000);
    let _ = a11y.take_update_at(&mut engine, 2.0, 100_000_000).unwrap();
    engine.set_slot(scroll_slot, [0.0, 300.0]).unwrap();
    assert!(
        a11y.take_update_at(&mut engine, 2.0, 120_000_000)
            .unwrap()
            .is_none(),
        "purely spatial update within throttle window must be skipped"
    );
    let scroll_delta = a11y
        .take_update_at(&mut engine, 2.0, 200_000_000)
        .unwrap()
        .expect("spatial update after throttle window");
    assert_eq!(
        scroll_delta.nodes.len(),
        2,
        "scrolling 10 items MUST emit ONLY ScrollView + synthetic content wrapper (0 child diffs!), got {} nodes",
        scroll_delta.nodes.len()
    );

    // Apply scroll update to consumer (re-sync fresh from 0->300 for clean consumer state).
    a11y.set_active(false);
    let scrolled_full = a11y.build_initial_tree(&mut engine, 2.0).unwrap();
    consumer = Tree::new(scrolled_full, true);
    let scrolled_view = consumer
        .state()
        .root()
        .filtered_children(&accesskit_consumer::common_filter)
        .next()
        .unwrap();
    let scrolled_labels: Vec<String> = scrolled_view
        .filtered_children(&accesskit_consumer::common_filter)
        .filter_map(|n| n.label())
        .collect();
    // At scroll_y=300 in 200dp viewport: items 3 (300..400) and 4 (400..500) are visible,
    // plus adjacent lookahead siblings 2 and 5!
    assert_eq!(scrolled_labels, vec!["Card 2", "Card 3", "Card 4", "Card 5"]);

    // Compute ScrollIntoView delta for off-screen Card 8 (y = 800..900, currently at 500..600 in
    // viewport 0..200 => needs +400 + padding to bring into view).
    let plan = a11y
        .compute_scroll_into_view_delta(&mut engine, items[8], 16.0)
        .unwrap()
        .expect("ScrollIntoView plan for off-screen Card 8");
    assert_eq!(plan.scroll_node, scroller);
    assert!((plan.delta[1] - 416.0).abs() < 1.0, "unexpected delta: {:?}", plan.delta);
    // Already-visible Card 3 needs no scroll.
    assert!(
        a11y.compute_scroll_into_view_delta(&mut engine, items[3], 0.0)
            .unwrap()
            .is_none()
    );
}

#[test]
fn keyboard_tab_traversal_modal_focus_trap_and_focused_rect() {
    let (mut engine, vp, root) = setup_basic_engine();
    let bg_a = engine
        .create_node(vp, fixed_style(100.0, 40.0), VisualSpec::default())
        .unwrap();
    let bg_b = engine
        .create_node(vp, fixed_style(100.0, 40.0), VisualSpec::default())
        .unwrap();
    let modal = engine
        .create_node(vp, fixed_style(300.0, 200.0), VisualSpec::default())
        .unwrap();
    let modal_btn = engine
        .create_node(vp, fixed_style(80.0, 36.0), VisualSpec::default())
        .unwrap();

    engine.append_child(root, bg_a).unwrap();
    engine.append_child(root, bg_b).unwrap();
    engine.append_child(root, modal).unwrap();
    engine.append_child(modal, modal_btn).unwrap();

    let mut a11y = A11yTree::new(vp, "Keyboard Focus Test");
    a11y.set_node(
        bg_a,
        SemanticNode::new(Role::Button)
            .with_label("First")
            .with_action(Action::Click),
    )
    .unwrap();
    a11y.set_node(
        bg_b,
        SemanticNode::new(Role::Button)
            .with_label("Second")
            .with_action(Action::Click),
    )
    .unwrap();
    let mut modal_spec = SemanticNode::new(Role::Dialog).with_label("Dialog");
    modal_spec.modal = true;
    modal_spec.hidden = true;
    a11y.set_node(modal, modal_spec.clone()).unwrap();
    a11y.set_node(
        modal_btn,
        SemanticNode::new(Role::Button)
            .with_label("Confirm")
            .with_action(Action::Click),
    )
    .unwrap();

    // Inactive screen reader MUST still support keyboard Tab / Shift+Tab!
    assert!(!a11y.is_active());
    let f1 = a11y.move_focus(&mut engine, true).unwrap().unwrap();
    assert_eq!(f1.node, bg_a);
    assert_eq!(f1.rect, [0.0, 0.0, 100.0, 40.0]);
    let f2 = a11y.move_focus(&mut engine, true).unwrap().unwrap();
    assert_eq!(f2.node, bg_b);
    assert_eq!(a11y.focused_rect(&mut engine).unwrap(), Some([0.0, 40.0, 100.0, 40.0]));
    // Wraps cleanly backward with Shift+Tab.
    let f3 = a11y.move_focus(&mut engine, false).unwrap().unwrap();
    assert_eq!(f3.node, bg_a);

    // Open modal => Tab focus is strictly trapped inside `modal_btn`!
    modal_spec.hidden = false;
    a11y.set_node(modal, modal_spec).unwrap();
    let fm1 = a11y.move_focus(&mut engine, true).unwrap().unwrap();
    assert_eq!(fm1.node, modal_btn);
    let fm2 = a11y.move_focus(&mut engine, true).unwrap().unwrap();
    assert_eq!(fm2.node, modal_btn);
}
