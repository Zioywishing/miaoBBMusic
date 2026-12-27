use lim_router::{NavigationStack, RouteError, TabNavigation, TransitionId};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Route {
    Home,
    Gallery,
    Detail(u32),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Tab {
    Explore,
    Library,
    Profile,
}

#[test]
fn basic_stack_operations_and_root_guard() {
    assert!(matches!(
        NavigationStack::<Route>::from_entries(vec![]),
        Err(RouteError::EmptyStack)
    ));

    let mut stack = NavigationStack::new(Route::Home);
    assert_eq!(stack.depth(), 1);
    assert_eq!(stack.current(), &Route::Home);
    assert_eq!(stack.entries(), &[Route::Home]);
    assert!(!stack.can_pop());
    assert_eq!(stack.pop(), Err(RouteError::RootCannotPop));
    assert_eq!(stack.begin_interactive_pop(), Err(RouteError::RootCannotPop));

    stack.push(Route::Gallery).unwrap();
    assert_eq!(stack.depth(), 2);
    assert_eq!(stack.current(), &Route::Gallery);
    assert!(stack.can_pop());

    let prev = stack.replace(Route::Detail(7)).unwrap();
    assert_eq!(prev, Route::Gallery);
    assert_eq!(stack.current(), &Route::Detail(7));
    assert_eq!(stack.depth(), 2);

    let popped = stack.pop().unwrap();
    assert_eq!(popped, Route::Detail(7));
    assert_eq!(stack.current(), &Route::Home);
    assert_eq!(stack.pop(), Err(RouteError::RootCannotPop));
}

#[test]
fn interactive_pop_lifecycle_and_validation() {
    let mut stack = NavigationStack::new(Route::Home);
    stack.push(Route::Detail(1)).unwrap();

    let id = stack.begin_interactive_pop().unwrap();
    assert!(!stack.can_pop());
    let tx = stack.active_transition().expect("active transition");
    assert_eq!(tx.id, id);
    assert_eq!(tx.from, Route::Detail(1));
    assert_eq!(tx.to, Route::Home);
    assert_eq!(tx.progress, 0.0);

    // Structural mutations are rejected while transition is active.
    assert_eq!(stack.push(Route::Settings), Err(RouteError::TransitionInProgress));
    assert_eq!(stack.pop(), Err(RouteError::TransitionInProgress));
    assert_eq!(stack.replace(Route::Settings), Err(RouteError::TransitionInProgress));
    assert_eq!(stack.pop_to_root(), Err(RouteError::TransitionInProgress));
    assert_eq!(stack.begin_interactive_pop(), Err(RouteError::TransitionInProgress));

    // Invalid progress rejected without corrupting existing progress.
    stack.update_interactive_pop(id, 0.45).unwrap();
    assert_eq!(stack.active_transition().unwrap().progress, 0.45);
    assert!(matches!(
        stack.update_interactive_pop(id, -0.01),
        Err(RouteError::InvalidProgress(_))
    ));
    assert!(matches!(
        stack.update_interactive_pop(id, 1.01),
        Err(RouteError::InvalidProgress(_))
    ));
    assert!(matches!(
        stack.update_interactive_pop(id, f32::NAN),
        Err(RouteError::InvalidProgress(_))
    ));
    assert!(matches!(
        stack.update_interactive_pop(id, f32::INFINITY),
        Err(RouteError::InvalidProgress(_))
    ));
    assert_eq!(stack.active_transition().unwrap().progress, 0.45);

    // Unknown transition ID rejected cleanly.
    let bogus = TransitionId(id.0 + 999);
    assert_eq!(
        stack.update_interactive_pop(bogus, 0.5),
        Err(RouteError::UnknownTransition(bogus))
    );
    assert_eq!(stack.commit(bogus), Err(RouteError::UnknownTransition(bogus)));
    assert_eq!(stack.cancel(bogus), Err(RouteError::UnknownTransition(bogus)));

    // Commit pops top and clears transition.
    let popped = stack.commit(id).unwrap();
    assert_eq!(popped, Route::Detail(1));
    assert_eq!(stack.current(), &Route::Home);
    assert_eq!(stack.depth(), 1);
    assert!(stack.active_transition().is_none());

    // Stale TransitionId is rejected after commit.
    assert_eq!(stack.commit(id), Err(RouteError::UnknownTransition(id)));
    assert_eq!(stack.cancel(id), Err(RouteError::UnknownTransition(id)));
    assert_eq!(
        stack.update_interactive_pop(id, 0.5),
        Err(RouteError::UnknownTransition(id))
    );
}

#[test]
fn fifty_consecutive_interrupted_transitions_with_monotonic_ids() {
    let mut stack = NavigationStack::new(Route::Home);
    let mut seen_ids = Vec::new();

    for i in 0..50u32 {
        stack.push(Route::Detail(i)).unwrap();
        assert_eq!(stack.depth(), 2);

        // First attempt: interactive pop -> partial progress -> cancel (interrupted).
        let cancel_id = stack.begin_interactive_pop().unwrap();
        if let Some(&prev) = seen_ids.last() {
            assert!(cancel_id > prev, "TransitionId must be strictly monotonic");
        }
        seen_ids.push(cancel_id);

        stack.update_interactive_pop(cancel_id, 0.25).unwrap();
        stack.update_interactive_pop(cancel_id, 0.10).unwrap();
        stack.cancel(cancel_id).unwrap();

        // Stack restored atomically; stale cancel_id cannot be reused.
        assert_eq!(stack.depth(), 2);
        assert_eq!(stack.current(), &Route::Detail(i));
        assert!(stack.active_transition().is_none());
        assert_eq!(
            stack.commit(cancel_id),
            Err(RouteError::UnknownTransition(cancel_id))
        );

        // Second attempt: interactive pop -> commit.
        let commit_id = stack.begin_interactive_pop().unwrap();
        assert!(commit_id > cancel_id);
        seen_ids.push(commit_id);

        // Using previous cancel_id while a new transition is active must fail!
        assert_eq!(
            stack.update_interactive_pop(cancel_id, 0.5),
            Err(RouteError::UnknownTransition(cancel_id))
        );
        assert_eq!(
            stack.cancel(cancel_id),
            Err(RouteError::UnknownTransition(cancel_id))
        );

        stack.update_interactive_pop(commit_id, 0.8).unwrap();
        stack.update_interactive_pop(commit_id, 1.0).unwrap();
        let popped = stack.commit(commit_id).unwrap();
        assert_eq!(popped, Route::Detail(i));
        assert_eq!(stack.depth(), 1);
        assert_eq!(stack.current(), &Route::Home);
    }

    assert_eq!(seen_ids.len(), 100);
    assert_eq!(stack.entries(), &[Route::Home]);
}

#[test]
fn tab_navigation_maintains_independent_histories() {
    let mut tabs = TabNavigation::new(Tab::Explore, Route::Home);
    tabs.add_tab(Tab::Library, Route::Gallery).unwrap();
    tabs.add_tab(Tab::Profile, Route::Settings).unwrap();
    assert_eq!(tabs.add_tab(Tab::Library, Route::Home), Err(RouteError::DuplicateTab));
    assert_eq!(tabs.tab_count(), 3);
    assert_eq!(tabs.tabs(), &[Tab::Explore, Tab::Library, Tab::Profile]);
    assert_eq!(tabs.active_tab(), &Tab::Explore);

    // Push routes onto Explore tab
    tabs.active_stack_mut().push(Route::Detail(10)).unwrap();
    tabs.active_stack_mut().push(Route::Detail(20)).unwrap();
    assert_eq!(tabs.active_stack().depth(), 3);

    // Switch to Library tab and verify completely independent stack
    tabs.select_tab(&Tab::Library).unwrap();
    assert_eq!(tabs.active_tab(), &Tab::Library);
    assert_eq!(tabs.active_stack().depth(), 1);
    assert_eq!(tabs.active_stack().current(), &Route::Gallery);
    tabs.active_stack_mut().push(Route::Detail(99)).unwrap();

    // Start interactive pop on Library tab, switch to Explore, operate independently, switch back
    let lib_tx = tabs.active_stack_mut().begin_interactive_pop().unwrap();
    tabs.active_stack_mut()
        .update_interactive_pop(lib_tx, 0.6)
        .unwrap();

    tabs.select_tab(&Tab::Explore).unwrap();
    assert!(tabs.active_stack().active_transition().is_none());
    assert_eq!(tabs.active_stack_mut().pop().unwrap(), Route::Detail(20));
    assert_eq!(tabs.active_stack().current(), &Route::Detail(10));

    tabs.select_tab(&Tab::Library).unwrap();
    assert_eq!(tabs.active_stack().active_transition().unwrap().id, lib_tx);
    assert_eq!(tabs.active_stack_mut().commit(lib_tx).unwrap(), Route::Detail(99));
    assert_eq!(tabs.active_stack().current(), &Route::Gallery);

    // Profile tab untouched
    tabs.select_tab(&Tab::Profile).unwrap();
    assert_eq!(tabs.active_stack().entries(), &[Route::Settings]);
}
