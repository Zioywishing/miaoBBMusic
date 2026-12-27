//! Platform host, multi-buffer swapchain damage history, exact 3-phase frame protocol driver,
//! headless multi-buffer parity harness, and 3-target GPU backends (macOS Metal, Android
//! GLES3/Vulkan, Web Emscripten WebGL2).

pub mod codec;
pub mod contract_tests;
pub mod damage;
pub mod driver;
pub mod gpu_scope;
pub mod headless;
pub mod io;
pub mod pump;
pub mod schedule;
pub mod types;

#[cfg(all(target_os = "macos", feature = "macos-metal"))]
pub mod macos;

#[cfg(all(
    target_os = "android",
    any(feature = "android-gl", feature = "android-vulkan")
))]
pub mod android;

#[cfg(all(target_os = "emscripten", feature = "web-gl"))]
pub mod web;

pub use codec::{json_escape, serialize_ime_commands_json, serialize_text_menu_commands_json};
pub use damage::{DamageHistory, RepaintRegionOwned};
pub use driver::HostDriver;
pub use gpu_scope::GpuImportContext;
pub use headless::HeadlessHost;
pub use io::HostIo;
pub use lim_input;
pub use pump::{FrameBudgetMonitor, FramePump, RenderSurface, SurfaceTarget};
pub use schedule::{HostScheduleHint, HostWakeup, HostWakeupController};
pub use types::{
    Brightness, EventResult, FrameTiming, HostApp, HostCursor, HostError, HostEvent,
    HostFrameStats, HostImeCommand, HostTextMenuCommand, HostWindowCommand, Insets,
    OrientationLock, PlatformSettings, PredictiveBackPhase, TextMenuAction, TextMenuActions,
    TextMenuEvent, TextMenuRequest, TextMenuToken, ViewMetrics, ViewToken, WindowCommandOutcome,
    WindowConfig, WindowStateSnapshot,
};

#[cfg(test)]
mod tests {
    use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk, taffy};

    use super::*;

    #[test]
    fn contract_damage_history() {
        contract_tests::verify_damage_history_contract();
    }

    #[test]
    fn contract_multibuffer_headless_parity() {
        contract_tests::verify_multibuffer_headless_parity();
    }

    #[test]
    fn insets_effective_padding_and_metrics_validation() {
        let view_padding = Insets::new(47.0, 0.0, 34.0, 0.0);
        let view_insets = Insets::new(0.0, 0.0, 300.0, 0.0); // soft keyboard covers bottom safe area
        let eff = Insets::effective_padding(view_padding, view_insets);
        assert_eq!(eff, Insets::new(47.0, 0.0, 0.0, 0.0));

        let mut metrics = ViewMetrics::new([800, 600], 2.0);
        metrics.view_padding = view_padding;
        metrics.view_insets = view_insets;
        assert!(metrics.validate().is_ok());
        assert_eq!(metrics.logical_size(), [400.0, 300.0]);
        assert_eq!(metrics.effective_padding(), eff);

        // Invalid dimensions / DPR / negative insets rejected explicitly
        assert!(matches!(
            ViewMetrics::new([0, 600], 2.0).validate(),
            Err(HostError::InvalidConfig(_))
        ));
        assert!(matches!(
            ViewMetrics::new([800, 600], 0.0).validate(),
            Err(HostError::InvalidConfig(_))
        ));
        assert!(matches!(
            ViewMetrics::new([800, 600], f32::NAN).validate(),
            Err(HostError::InvalidConfig(_))
        ));
        let mut neg = metrics;
        neg.view_insets.bottom = -1.0;
        assert!(matches!(neg.validate(), Err(HostError::InvalidConfig(_))));
    }

    #[test]
    fn platform_settings_defaults_to_none_never_fake_false() {
        let settings = PlatformSettings::default();
        assert_eq!(settings.brightness, None);
        assert_eq!(settings.reduced_transparency, None);
        assert_eq!(settings.reduced_motion, None);
        assert_eq!(settings.high_contrast, None);
        assert_eq!(settings.font_scale, None);
    }

    #[test]
    fn view_token_rejects_stale_callbacks_after_recreate() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(7);
        let metrics = ViewMetrics::new([128, 128], 1.0);
        engine
            .create_viewport(vp, metrics.logical_sk_size(), 1.0, taffy::Style::default())
            .expect("create_viewport");

        let mut host = HeadlessHost::new(vp, metrics, 2).expect("headless");
        let old_token = host.view_token();
        let new_token = host.recreate_view(metrics).expect("recreate_view");
        assert_ne!(old_token, new_token);

        let bg = sk::Color4f::new(0.0, 0.0, 0.0, 1.0);
        assert_eq!(
            host.draw_frame_for_token(&mut engine, old_token, bg),
            Err(HostError::StaleView(old_token))
        );
        assert!(
            host.draw_frame_for_token(&mut engine, new_token, bg)
                .is_ok()
        );
    }

    #[test]
    fn frame_budget_monitor_12_frame_downgrade_streak() {
        let mut monitor = FrameBudgetMonitor::new(8.333_333);
        let over = monitor.threshold_ms() + 0.5;
        let under = monitor.target_ms() * 0.8;

        for _ in 0..11 {
            monitor.record_frame_ms(over);
            assert!(!monitor.should_downgrade());
        }
        assert_eq!(monitor.consecutive_over_budget(), 11);

        // 12th consecutive over-budget frame triggers automatic downgrade signal
        monitor.record_frame_ms(over);
        assert_eq!(monitor.consecutive_over_budget(), 12);
        assert!(monitor.should_downgrade());
        assert!(monitor.rolling_average_ms() > monitor.threshold_ms());

        // Single within-budget frame resets streak
        monitor.record_frame_ms(under);
        assert_eq!(monitor.consecutive_over_budget(), 0);
        assert!(!monitor.should_downgrade());
    }

    #[test]
    fn headless_buffer_counts_one_through_four_and_bounds() {
        let metrics = ViewMetrics::new([64, 64], 1.0);
        assert!(matches!(
            HeadlessHost::new(ViewportId(0), metrics, 0),
            Err(HostError::InvalidConfig(_))
        ));
        assert!(matches!(
            HeadlessHost::new(ViewportId(0), metrics, 5),
            Err(HostError::InvalidConfig(_))
        ));

        for count in 1..=4 {
            let mut engine = UiEngine::new();
            let vp = ViewportId(count as u32);
            engine
                .create_viewport(vp, metrics.logical_sk_size(), 1.0, taffy::Style::default())
                .expect("vp");
            let mut host = HeadlessHost::new(vp, metrics, count).expect("host");
            assert_eq!(host.buffer_count(), count);
            let bg = sk::Color4f::new(0.1, 0.2, 0.3, 1.0);
            let stats = host.draw_frame(&mut engine, bg).expect("draw");
            assert!(stats.repaint_full);
            assert_eq!(host.last_buffer_age(), Some(0));
        }
    }

    #[test]
    fn unified_host_event_and_ime_commands_use_lim_input_primitives() {
        let token = ViewToken::new(ViewportId(3), 5);
        let input_view = token.to_input_view_token();
        assert_eq!(input_view, lim_input::InputViewToken::new(3, 5));

        const {
            assert!(!EventResult::IGNORED.handled && !EventResult::IGNORED.needs_redraw);
            assert!(!EventResult::REDRAW.handled && EventResult::REDRAW.needs_redraw);
            assert!(EventResult::HANDLED.handled && !EventResult::HANDLED.needs_redraw);
            assert!(EventResult::HANDLED_REDRAW.handled && EventResult::HANDLED_REDRAW.needs_redraw);
        }

        let key = lim_input::KeyEvent::new(
            100,
            0,
            lim_input::PhysicalKey::KEY_A,
            lim_input::LogicalKey::KEY_A,
            lim_input::KeyPhase::Down,
            lim_input::Modifiers::META,
            Some("a".into()),
        );
        let ev_key = HostEvent::Key(key.clone());
        assert!(matches!(ev_key, HostEvent::Key(ref k) if k == &key));

        let mut normalizer = lim_input::PointerNormalizer::new();
        let sample = lim_input::PointerData::new(
            200,
            0,
            0,
            lim_input::PointerKind::Mouse,
            lim_input::PointerPhase::Down,
            [100.0, 200.0],
            lim_input::pointer_buttons::PRIMARY,
        );
        let events = normalizer
            .push_slice(input_view, 2.0, &[sample])
            .expect("push_slice");
        let ev_ptr = HostEvent::Pointer(events[0]);
        assert!(matches!(ev_ptr, HostEvent::Pointer(p) if p.position == [50.0, 100.0]));

        let conn = lim_input::ImeConnectionId(42);
        let geom = lim_input::ImeGeometry::new(lim_input::InputRect::new(10.0, 20.0, 2.0, 18.0));
        let cmd_open = HostImeCommand::Open {
            connection: conn,
            config: lim_input::ImeConfig::default(),
            state: lim_input::ImeState::from_text_end("hello"),
            geometry: Some(geom),
        };
        let cmd_state = HostImeCommand::SetState {
            connection: conn,
            state: lim_input::ImeState::from_text_end("hello!"),
        };
        let cmd_geom = HostImeCommand::SetGeometry {
            connection: conn,
            geometry: geom,
        };
        let cmd_close = HostImeCommand::Close { connection: conn };
        assert_eq!(cmd_open.connection(), conn);
        assert_eq!(cmd_state.connection(), conn);
        assert_eq!(cmd_geom.connection(), conn);
        assert_eq!(cmd_close.connection(), conn);

        // Verify HostCursor defaults and HostApp::cursor() default implementation.
        struct DummyApp;
        impl HostApp for DummyApp {
            fn on_init(
                &mut self,
                _engine: &mut UiEngine,
                _view: ViewToken,
                _metrics: &ViewMetrics,
                _settings: &PlatformSettings,
            ) -> Result<(), HostError> {
                Ok(())
            }
        }
        assert_eq!(HostCursor::default(), HostCursor::Default);
        assert_eq!(DummyApp.cursor(), HostCursor::Default);
        assert_ne!(HostCursor::IBeam, HostCursor::Pointer);
        assert!(DummyApp.take_text_menu_commands().is_empty());
    }

    #[test]
    fn text_menu_actions_bitflags_and_request_validation() {
        assert!(TextMenuActions::NONE.is_empty());
        assert_eq!(TextMenuActions::default(), TextMenuActions::NONE);
        assert!(TextMenuActions::NONE.contains(TextMenuActions::NONE));
        assert!(!TextMenuActions::NONE.contains(TextMenuActions::COPY));

        let read_only = TextMenuActions::COPY
            .union(TextMenuActions::SELECT_ALL)
            .union(TextMenuActions::SHARE)
            .union(TextMenuActions::PROCESS_TEXT);
        assert!(!read_only.is_empty());
        assert!(read_only.contains(TextMenuActions::COPY));
        assert!(read_only.contains(TextMenuActions::SELECT_ALL));
        assert!(read_only.contains(TextMenuActions::SHARE));
        assert!(read_only.contains(TextMenuActions::PROCESS_TEXT));
        assert!(read_only.contains(TextMenuActions::COPY.union(TextMenuActions::SHARE)));
        assert!(!read_only.contains(TextMenuActions::CUT));
        assert!(!read_only.contains(TextMenuActions::PASTE));
        assert!(!read_only.contains(TextMenuActions::COPY.union(TextMenuActions::CUT)));

        let editable_all = read_only
            .union(TextMenuActions::CUT)
            .union(TextMenuActions::PASTE);
        assert!(editable_all.contains(TextMenuActions::CUT));
        assert!(editable_all.contains(TextMenuActions::PASTE));

        // Valid request
        let valid_req = TextMenuRequest {
            token: TextMenuToken(1),
            anchor_rect: lim_input::InputRect::new(10.0, 20.0, 100.0, 24.0),
            selected_text: "hello".into(),
            editable: true,
            actions: editable_all,
        };
        assert!(valid_req.validate().is_ok());

        // Zero-width / zero-height caret anchor is valid (e.g. Paste on empty caret)
        let caret_req = TextMenuRequest {
            token: TextMenuToken(2),
            anchor_rect: lim_input::InputRect::new(0.0, 0.0, 0.0, 0.0),
            selected_text: String::new(),
            editable: true,
            actions: TextMenuActions::PASTE,
        };
        assert!(caret_req.validate().is_ok());

        // Zero token rejected explicitly
        let mut zero_token = valid_req.clone();
        zero_token.token = TextMenuToken(0);
        assert!(matches!(
            zero_token.validate(),
            Err(HostError::InvalidConfig(_))
        ));

        // NaN / Inf / negative anchor_rect rejected explicitly
        for bad_rect in [
            lim_input::InputRect::new(f32::NAN, 10.0, 20.0, 20.0),
            lim_input::InputRect::new(10.0, f32::INFINITY, 20.0, 20.0),
            lim_input::InputRect::new(10.0, 10.0, f32::NEG_INFINITY, 20.0),
            lim_input::InputRect::new(10.0, 10.0, 20.0, f32::NAN),
            lim_input::InputRect::new(10.0, 10.0, -1.0, 20.0),
            lim_input::InputRect::new(10.0, 10.0, 20.0, -0.5),
        ] {
            let mut bad_req = valid_req.clone();
            bad_req.anchor_rect = bad_rect;
            assert!(
                matches!(bad_req.validate(), Err(HostError::InvalidConfig(_))),
                "expected InvalidConfig for rect {bad_rect:?}"
            );
        }

        // HostTextMenuCommand::token() & HostEvent::TextMenu variants
        let cmd_show = HostTextMenuCommand::Show(valid_req.clone());
        let cmd_update = HostTextMenuCommand::UpdateAnchor {
            token: TextMenuToken(7),
            anchor_rect: lim_input::InputRect::new(5.0, 6.0, 40.0, 18.0),
        };
        let cmd_hide = HostTextMenuCommand::Hide {
            token: TextMenuToken(9),
        };
        assert_eq!(cmd_show.token(), TextMenuToken(1));
        assert_eq!(cmd_update.token(), TextMenuToken(7));
        assert_eq!(cmd_hide.token(), TextMenuToken(9));

        let ev_action = HostEvent::TextMenu(TextMenuEvent::Action {
            token: TextMenuToken(1),
            action: TextMenuAction::Copy,
        });
        assert!(matches!(
            ev_action,
            HostEvent::TextMenu(TextMenuEvent::Action {
                token: TextMenuToken(1),
                action: TextMenuAction::Copy
            })
        ));
        let ev_replace = HostEvent::TextMenu(TextMenuEvent::ReplaceSelection {
            token: TextMenuToken(1),
            text: "translated".into(),
        });
        assert!(matches!(
            ev_replace,
            HostEvent::TextMenu(TextMenuEvent::ReplaceSelection {
                token: TextMenuToken(1),
                ref text
            }) if text == "translated"
        ));
        let ev_dismissed = HostEvent::TextMenu(TextMenuEvent::Dismissed {
            token: TextMenuToken(1),
        });
        assert!(matches!(
            ev_dismissed,
            HostEvent::TextMenu(TextMenuEvent::Dismissed {
                token: TextMenuToken(1)
            })
        ));
    }

    #[cfg(all(target_os = "macos", feature = "macos-metal"))]
    #[test]
    fn macos_metal_offscreen_driver_and_settings_smoke() {
        let settings = macos::query_platform_settings(None);
        // NSWorkspace accessibility flags are real on macOS
        assert!(settings.reduced_transparency.is_some());
        assert!(settings.reduced_motion.is_some());

        let metrics = ViewMetrics::new([128, 96], 2.0);
        let mut engine = UiEngine::new();
        let vp = ViewportId(99);
        engine
            .create_viewport(
                vp,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
                taffy::Style::default(),
            )
            .expect("create_viewport");

        let mut driver = macos::MetalSurfaceDriver::new_offscreen(metrics.physical_size)
            .expect("MetalSurfaceDriver::new_offscreen");
        let mut pump = FramePump::new();
        let bg = sk::Color4f::new(0.2, 0.4, 0.6, 1.0);

        // First frame -> age 0 -> Full
        let s1 = pump
            .draw_frame(&mut engine, vp, &mut driver, bg)
            .expect("metal frame 1");
        assert!(s1.repaint_full);
        assert!(!s1.skipped_empty);

        // Second frame with no changes -> Empty damage skipped without advancing present_serial
        let s2 = pump
            .draw_frame(&mut engine, vp, &mut driver, bg)
            .expect("metal frame 2");
        assert!(s2.skipped_empty);
        assert_eq!(s2.present_serial, s1.present_serial);

        let rgba = driver.read_offscreen_rgba().expect("read metal rgba");
        assert_eq!(rgba.len(), 128 * 96 * 4);
        assert_eq!(rgba[3], 255);
    }

    #[cfg(all(target_os = "macos", feature = "macos-metal"))]
    #[test]
    fn macos_lim_mac_view_conforms_to_nstextinputclient_and_selectors() {
        use objc2::runtime::AnyProtocol;
        use objc2::{ClassType, sel};
        use objc2_foundation::{NSRange, NSString};

        let cls = macos::LimMacView::class();
        let proto = AnyProtocol::get("NSTextInputClient")
            .expect("AppKit NSTextInputClient protocol must be loaded");
        assert!(
            cls.conforms_to(proto),
            "LimMacView must conform to AppKit NSTextInputClient protocol"
        );

        // All 11 required NSTextInputClient selectors
        let ime_selectors = [
            sel!(insertText:replacementRange:),
            sel!(setMarkedText:selectedRange:replacementRange:),
            sel!(unmarkText),
            sel!(hasMarkedText),
            sel!(markedRange),
            sel!(selectedRange),
            sel!(attributedSubstringForProposedRange:actualRange:),
            sel!(validAttributesForMarkedText),
            sel!(firstRectForCharacterRange:actualRange:),
            sel!(characterIndexForPoint:),
            sel!(doCommandBySelector:),
        ];
        for s in ime_selectors {
            assert!(
                cls.instance_method(s).is_some(),
                "LimMacView missing required NSTextInputClient selector: {s:?}"
            );
        }

        // Core NSView / NSResponder pointer, keyboard, and appearance overrides
        let responder_selectors = [
            sel!(isFlipped),
            sel!(acceptsFirstResponder),
            sel!(updateTrackingAreas),
            sel!(viewDidChangeEffectiveAppearance),
            sel!(mouseDown:),
            sel!(mouseDragged:),
            sel!(mouseUp:),
            sel!(rightMouseDown:),
            sel!(rightMouseDragged:),
            sel!(rightMouseUp:),
            sel!(otherMouseDown:),
            sel!(otherMouseDragged:),
            sel!(otherMouseUp:),
            sel!(mouseMoved:),
            sel!(mouseEntered:),
            sel!(mouseExited:),
            sel!(scrollWheel:),
            sel!(magnifyWithEvent:),
            sel!(rotateWithEvent:),
            sel!(beginGestureWithEvent:),
            sel!(endGestureWithEvent:),
            sel!(keyDown:),
            sel!(keyUp:),
            sel!(flagsChanged:),
        ];
        for s in responder_selectors {
            assert!(
                cls.instance_method(s).is_some(),
                "LimMacView missing NSResponder/NSView override: {s:?}"
            );
        }

        #[cfg(feature = "macos-a11y")]
        {
            let a11y_selectors = [
                sel!(isAccessibilityElement),
                sel!(accessibilityChildren),
                sel!(accessibilityFocusedUIElement),
                sel!(accessibilityHitTest:),
                sel!(limDrainA11yActions:),
            ];
            for s in a11y_selectors {
                assert!(
                    cls.instance_method(s).is_some(),
                    "LimMacView missing NSAccessibility / AccessKit selector: {s:?}"
                );
            }
        }

        // Verify LimMacWindowDelegate conforms to NSWindowDelegate and registers all lifecycle hooks
        let del_cls = macos::window_delegate_class();
        let win_del_proto = AnyProtocol::get("NSWindowDelegate")
            .expect("AppKit NSWindowDelegate protocol must be loaded");
        assert!(
            del_cls.conforms_to(win_del_proto),
            "LimMacWindowDelegate must conform to NSWindowDelegate protocol"
        );
        for s in [
            sel!(windowDidResize:),
            sel!(windowDidChangeBackingProperties:),
            sel!(windowDidBecomeKey:),
            sel!(windowDidResignKey:),
            sel!(windowDidChangeOcclusionState:),
            sel!(windowWillClose:),
        ] {
            assert!(
                del_cls.instance_method(s).is_some(),
                "LimMacWindowDelegate missing selector: {s:?}"
            );
        }

        // Verify MacImeBridge Objective-C NSString/NSRange roundtrip directly
        let mut bridge = lim_input::macos::MacImeBridge::new(lim_input::InputViewToken::new(0, 1));
        let conn = bridge
            .session_mut()
            .open(lim_input::ImeConfig::default(), lim_input::ImeState::empty())
            .expect("open ime");
        bridge
            .session_mut()
            .set_geometry(
                conn,
                lim_input::ImeGeometry::new(lim_input::InputRect::new(24.0, 40.0, 2.0, 20.0)),
            )
            .expect("set geometry");

        let marked = NSString::from_str("nihao");
        unsafe {
            bridge
                .set_marked_text_selected_range_replacement_range(
                    &marked,
                    NSRange::new(5, 0),
                    lim_input::macos::ns_not_found_range(),
                )
                .expect("setMarkedText");
        }
        assert!(bridge.has_marked_text());
        assert_eq!(bridge.marked_range(), NSRange::new(0, 5));

        let committed = NSString::from_str("你好");
        unsafe {
            bridge
                .insert_text_replacement_range(&committed, lim_input::macos::ns_not_found_range())
                .expect("insertText");
        }
        assert!(!bridge.has_marked_text());
        assert_eq!(bridge.selected_range(), NSRange::new(2, 0));

        let (sub, actual) = bridge.attributed_substring_for_proposed_range(NSRange::new(0, 2));
        assert_eq!(actual, NSRange::new(0, 2));
        assert_eq!(sub.expect("substring").string().to_string(), "你好");

        let cmd = bridge.do_command_by_selector(sel!(insertNewline:));
        assert_eq!(
            cmd,
            lim_input::EditCommand::Action(lim_input::ImeAction::Done)
        );
        let events = bridge.drain_events();
        assert_eq!(events.len(), 3);
        assert!(matches!(
            events.last(),
            Some(lim_input::ImeEvent::Action {
                action: lim_input::ImeAction::Done,
                ..
            })
        ));
    }

    #[cfg(all(target_os = "macos", feature = "macos-metal"))]
    #[test]
    fn macos_apply_ime_commands_rejects_stale_connection() {
        let mut bridge = lim_input::macos::MacImeBridge::new(lim_input::InputViewToken::new(0, 1));
        let mut active_ime_conn = None;
        let mut host_ime_connection = None;

        let c1 = lim_input::ImeConnectionId(10);
        let c2 = lim_input::ImeConnectionId(11);
        let stale = lim_input::ImeConnectionId(999);
        let g1 = lim_input::ImeGeometry::new(lim_input::InputRect::new(10.0, 20.0, 2.0, 18.0));
        let g2 = lim_input::ImeGeometry::new(lim_input::InputRect::new(50.0, 60.0, 2.0, 18.0));

        // Open connection c1.
        let (discard, inval) = macos::apply_ime_command_batch(
            &mut bridge,
            &mut active_ime_conn,
            &mut host_ime_connection,
            [HostImeCommand::Open {
                connection: c1,
                config: lim_input::ImeConfig::default(),
                state: lim_input::ImeState::from_text_end("hello"),
                geometry: Some(g1),
            }],
        )
        .expect("open c1");
        assert!(!discard);
        assert!(inval);
        assert_eq!(host_ime_connection, Some(c1));
        assert!(bridge.session().is_open());
        assert_eq!(bridge.session().state().unwrap().text, "hello");
        assert_eq!(bridge.session().geometry(), Some(&g1));

        // Stale SetState / SetGeometry / Close for an unrelated connection are ignored cleanly.
        let (discard, inval) = macos::apply_ime_command_batch(
            &mut bridge,
            &mut active_ime_conn,
            &mut host_ime_connection,
            [
                HostImeCommand::SetState {
                    connection: stale,
                    state: lim_input::ImeState::from_text_end("corrupted"),
                },
                HostImeCommand::SetGeometry {
                    connection: stale,
                    geometry: g2,
                },
                HostImeCommand::Close { connection: stale },
            ],
        )
        .expect("ignore stale batch");
        assert!(!discard);
        assert!(!inval);
        assert_eq!(host_ime_connection, Some(c1));
        assert!(bridge.session().is_open());
        assert_eq!(bridge.session().state().unwrap().text, "hello");
        assert_eq!(bridge.session().geometry(), Some(&g1));

        // Matching c1 SetState & SetGeometry succeed.
        let (discard, inval) = macos::apply_ime_command_batch(
            &mut bridge,
            &mut active_ime_conn,
            &mut host_ime_connection,
            [
                HostImeCommand::SetState {
                    connection: c1,
                    state: lim_input::ImeState::from_text_end("hello world"),
                },
                HostImeCommand::SetGeometry {
                    connection: c1,
                    geometry: g2,
                },
            ],
        )
        .expect("update c1");
        assert!(!discard);
        assert!(inval);
        assert_eq!(bridge.session().state().unwrap().text, "hello world");
        assert_eq!(bridge.session().geometry(), Some(&g2));

        // Superseding Open for c2 invalidates c1; late commands for c1 are ignored.
        let (_, _) = macos::apply_ime_command_batch(
            &mut bridge,
            &mut active_ime_conn,
            &mut host_ime_connection,
            [
                HostImeCommand::Open {
                    connection: c2,
                    config: lim_input::ImeConfig::default(),
                    state: lim_input::ImeState::from_text_end("next"),
                    geometry: None,
                },
                HostImeCommand::SetState {
                    connection: c1,
                    state: lim_input::ImeState::from_text_end("late c1"),
                },
                HostImeCommand::SetGeometry {
                    connection: c1,
                    geometry: g1,
                },
                HostImeCommand::Close { connection: c1 },
            ],
        )
        .expect("supersede with c2 and drop c1");
        assert_eq!(host_ime_connection, Some(c2));
        assert!(bridge.session().is_open());
        assert_eq!(bridge.session().state().unwrap().text, "next");
        assert_eq!(bridge.session().geometry(), None);

        // Matching Close for c2 closes session cleanly; subsequent c2 commands are ignored.
        let (discard, inval) = macos::apply_ime_command_batch(
            &mut bridge,
            &mut active_ime_conn,
            &mut host_ime_connection,
            [HostImeCommand::Close { connection: c2 }],
        )
        .expect("close c2");
        assert!(discard);
        assert!(!inval);
        assert_eq!(host_ime_connection, None);
        assert_eq!(active_ime_conn, None);
        assert!(!bridge.session().is_open());

        let (discard, inval) = macos::apply_ime_command_batch(
            &mut bridge,
            &mut active_ime_conn,
            &mut host_ime_connection,
            [
                HostImeCommand::SetState {
                    connection: c2,
                    state: lim_input::ImeState::from_text_end("after close"),
                },
                HostImeCommand::Close { connection: c2 },
            ],
        )
        .expect("post-close commands ignored");
        assert!(!discard);
        assert!(!inval);
        assert!(!bridge.session().is_open());
    }

    #[cfg(all(target_os = "macos", feature = "macos-metal"))]
    #[test]
    fn macos_text_menu_coordinate_flip_item_spec_and_objc_selectors() {
        use objc2::sel;

        // 1. Coordinate flip from LIM top-left logical coordinates to AppKit bottom-left coordinates.
        let rect = lim_input::InputRect::new(120.0, 50.0, 80.0, 20.0);
        assert_eq!(macos::flip_anchor_to_appkit(rect, 600.0), (120.0, 530.0));

        // Clamped below bottom edge and above top edge / negative X.
        let below = lim_input::InputRect::new(40.0, 610.0, 50.0, 20.0);
        assert_eq!(macos::flip_anchor_to_appkit(below, 600.0), (40.0, 0.0));
        let above = lim_input::InputRect::new(-12.0, -40.0, 50.0, 10.0);
        assert_eq!(macos::flip_anchor_to_appkit(above, 600.0), (0.0, 600.0));

        // 2. Menu item gating: editable target with full permissions includes Look Up, Cut, Copy,
        // Paste, Select All, Share in native order with separators.
        let all_flags = TextMenuActions::CUT
            .union(TextMenuActions::COPY)
            .union(TextMenuActions::PASTE)
            .union(TextMenuActions::SELECT_ALL)
            .union(TextMenuActions::SHARE)
            .union(TextMenuActions::PROCESS_TEXT);

        let editable_req = TextMenuRequest {
            token: TextMenuToken(1),
            anchor_rect: rect,
            selected_text: "  Hello\n  world  ".into(),
            editable: true,
            actions: all_flags,
        };
        let editable_specs = macos::build_menu_items_spec(&editable_req);
        assert_eq!(
            editable_specs,
            vec![
                macos::MacTextMenuItemSpec::LookUp {
                    title: "Look Up \"Hello world\"".into(),
                },
                macos::MacTextMenuItemSpec::Separator,
                macos::MacTextMenuItemSpec::Standard {
                    title: "Cut",
                    action: TextMenuAction::Cut,
                },
                macos::MacTextMenuItemSpec::Standard {
                    title: "Copy",
                    action: TextMenuAction::Copy,
                },
                macos::MacTextMenuItemSpec::Standard {
                    title: "Paste",
                    action: TextMenuAction::Paste,
                },
                macos::MacTextMenuItemSpec::Standard {
                    title: "Select All",
                    action: TextMenuAction::SelectAll,
                },
                macos::MacTextMenuItemSpec::Separator,
                macos::MacTextMenuItemSpec::Share { title: "Share..." },
            ]
        );

        // 3. Read-only target MUST NEVER include Cut or Paste even if CUT|PASTE bits are set!
        let readonly_req = TextMenuRequest {
            token: TextMenuToken(2),
            anchor_rect: rect,
            selected_text: "ABCDEFGHIJKLMNOPQRSTUVWXYZ123456".into(),
            editable: false,
            actions: all_flags,
        };
        let readonly_specs = macos::build_menu_items_spec(&readonly_req);
        assert!(!readonly_specs.iter().any(|item| matches!(
            item,
            macos::MacTextMenuItemSpec::Standard {
                action: TextMenuAction::Cut | TextMenuAction::Paste,
                ..
            }
        )));
        assert_eq!(
            readonly_specs,
            vec![
                macos::MacTextMenuItemSpec::LookUp {
                    title: "Look Up \"ABCDEFGHIJKLMNOPQRSTUVWX…\"".into(),
                },
                macos::MacTextMenuItemSpec::Separator,
                macos::MacTextMenuItemSpec::Standard {
                    title: "Copy",
                    action: TextMenuAction::Copy,
                },
                macos::MacTextMenuItemSpec::Standard {
                    title: "Select All",
                    action: TextMenuAction::SelectAll,
                },
                macos::MacTextMenuItemSpec::Separator,
                macos::MacTextMenuItemSpec::Share { title: "Share..." },
            ]
        );

        // 4. Empty/whitespace selection suppresses Look Up and Share cleanly.
        let empty_sel_req = TextMenuRequest {
            token: TextMenuToken(3),
            anchor_rect: rect,
            selected_text: "   ".into(),
            editable: true,
            actions: TextMenuActions::PASTE
                .union(TextMenuActions::SELECT_ALL)
                .union(TextMenuActions::PROCESS_TEXT),
        };
        assert_eq!(
            macos::build_menu_items_spec(&empty_sel_req),
            vec![
                macos::MacTextMenuItemSpec::Standard {
                    title: "Paste",
                    action: TextMenuAction::Paste,
                },
                macos::MacTextMenuItemSpec::Standard {
                    title: "Select All",
                    action: TextMenuAction::SelectAll,
                },
            ]
        );

        // 5. Read-only with ONLY Cut/Paste produces an empty menu spec.
        let empty_readonly = TextMenuRequest {
            token: TextMenuToken(4),
            anchor_rect: rect,
            selected_text: String::new(),
            editable: false,
            actions: TextMenuActions::CUT.union(TextMenuActions::PASTE),
        };
        assert!(macos::build_menu_items_spec(&empty_readonly).is_empty());

        // 6. Verify LimMacTextMenuTarget ObjC class registers all action selectors.
        let target_cls = macos::text_menu_target_class();
        for s in [
            sel!(limTextMenuCut:),
            sel!(limTextMenuCopy:),
            sel!(limTextMenuPaste:),
            sel!(limTextMenuSelectAll:),
            sel!(limTextMenuLookUp:),
            sel!(limTextMenuShare:),
        ] {
            assert!(
                target_cls.instance_method(s).is_some(),
                "LimMacTextMenuTarget missing selector: {s:?}"
            );
        }
    }
}
