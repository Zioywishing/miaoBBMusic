//! Shared behavioral contract tests for `lim-input`.
//!
//! Verifies all pointer, hardware keyboard, UTF-16 IME, Android, Web, and macOS invariants.

#[cfg(test)]
mod tests {
    use crate::android_bridge::{
        AndroidMotionSample, android_ime_action, android_ime_action_to_ime_action,
        android_keycode_to_key_event, android_keycode_to_physical, android_meta_to_modifiers,
        android_motion_action, android_motion_to_pointer_data, android_reconcile_editable,
        android_reconcile_editable_for_connection, android_tool_type,
    };
    use crate::ime::{
        ImeAction, ImeCloseReason, ImeConfig, ImeEvent, ImeGeometry, ImeKind,
        ImeSelection, ImeSession, ImeState, TextAffinity, TextEditingDelta, Utf16Range,
        clamp_utf16_ceil, clamp_utf16_floor, next_char_utf16, next_word_utf16, prev_char_utf16,
        prev_word_utf16, slice_utf16, utf8_to_utf16, utf16_len, utf16_range_to_utf8, utf16_to_utf8,
        word_range_at_utf16,
    };
    use crate::keyboard::{
        KeyEvent, KeyPhase, KeyboardState, LockModes, LogicalKey, Modifiers, PhysicalKey,
    };
    use crate::pointer::{
        PanZoom, PointerData, PointerKind, PointerNormalizer, PointerPhase, PointerSignal,
        Pressure, ScrollUnit, pointer_buttons,
    };
    use crate::types::{IDENTITY_TRANSFORM_4X4, InputError, InputRect, InputViewToken};
    use crate::web_bridge::{
        WebPointerSample, web_code_to_physical, web_delta_mode, web_ime_attrs,
        web_key_to_key_event, web_key_to_logical, web_pointer_to_pointer_data,
        web_reconcile_textarea, web_wheel_to_pointer_data,
    };

    // -------------------------------------------------------------------------
    // Types & Geometry
    // -------------------------------------------------------------------------

    #[test]
    fn input_rect_validation_and_transform() {
        let r = InputRect::new(10.0, 20.0, 30.0, 40.0);
        assert!(r.is_valid());
        assert!(!InputRect::new(0.0, 0.0, -1.0, 10.0).is_valid());
        assert!(!InputRect::new(f32::NAN, 0.0, 1.0, 1.0).is_valid());

        assert_eq!(r.transform_4x4(&IDENTITY_TRANSFORM_4X4).unwrap(), r);

        // Scale by (2, 3) + translate by (5, 7) in column-major order.
        let m = [
            2.0, 0.0, 0.0, 0.0, // col 0
            0.0, 3.0, 0.0, 0.0, // col 1
            0.0, 0.0, 1.0, 0.0, // col 2
            5.0, 7.0, 0.0, 1.0, // col 3
        ];
        assert_eq!(
            r.transform_4x4(&m).unwrap(),
            InputRect::new(25.0, 67.0, 60.0, 120.0)
        );

        // Singular perspective matrix (w = 0).
        let singular = [0.0; 16];
        assert_eq!(
            r.transform_4x4(&singular),
            Err(InputError::InvalidGeometry)
        );
    }

    // -------------------------------------------------------------------------
    // PointerNormalizer
    // -------------------------------------------------------------------------

    #[test]
    fn pointer_multi_button_chord_and_monotonic_ids() {
        let view = InputViewToken::new(1, 1);
        let mut norm = PointerNormalizer::new();

        let samples = [
            // First button pressed without prior Add -> synthesizes Add then Down (pointer 1).
            PointerData::new(
                10,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Down,
                [200.0, 100.0],
                pointer_buttons::PRIMARY,
            ),
            // Second button pressed while primary held -> normalized to Move with SAME pointer 1.
            PointerData::new(
                20,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Down,
                [220.0, 100.0],
                pointer_buttons::PRIMARY | pointer_buttons::SECONDARY,
            ),
            // Primary released while secondary still held -> Move with pointer 1.
            PointerData::new(
                30,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Up,
                [220.0, 120.0],
                pointer_buttons::SECONDARY,
            ),
            // Secondary released (buttons == 0) -> Up with pointer 1.
            PointerData::new(
                40,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Up,
                [220.0, 120.0],
                0,
            ),
            // Next interaction allocates pointer 2.
            PointerData::new(
                50,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Down,
                [240.0, 120.0],
                pointer_buttons::PRIMARY,
            ),
        ];

        let evs = norm.push_slice(view, 2.0, &samples).unwrap();
        assert_eq!(evs.len(), 6);

        assert_eq!(evs[0].phase, PointerPhase::Add);
        assert!(evs[0].synthesized);
        assert_eq!(evs[0].pointer, 0);
        assert_eq!(evs[0].position, [100.0, 50.0]);

        assert_eq!(evs[1].phase, PointerPhase::Down);
        assert_eq!(evs[1].pointer, 1);
        assert_eq!(evs[1].buttons, pointer_buttons::PRIMARY);

        assert_eq!(evs[2].phase, PointerPhase::Move);
        assert_eq!(evs[2].pointer, 1);
        assert_eq!(evs[2].delta, [10.0, 0.0]);
        assert_eq!(
            evs[2].buttons,
            pointer_buttons::PRIMARY | pointer_buttons::SECONDARY
        );

        assert_eq!(evs[3].phase, PointerPhase::Move);
        assert_eq!(evs[3].pointer, 1);
        assert_eq!(evs[3].delta, [0.0, 10.0]);
        assert_eq!(evs[3].buttons, pointer_buttons::SECONDARY);

        assert_eq!(evs[4].phase, PointerPhase::Up);
        assert_eq!(evs[4].pointer, 1);
        assert_eq!(evs[4].buttons, 0);

        assert_eq!(evs[5].phase, PointerPhase::Down);
        assert_eq!(evs[5].pointer, 2);
    }

    #[test]
    fn pointer_dpr_single_division_and_scroll_units() {
        let view = InputViewToken::new(0, 1);
        let mut norm = PointerNormalizer::new();

        let mut phys_scroll = PointerData::new(
            1,
            0,
            0,
            PointerKind::Mouse,
            PointerPhase::Hover,
            [300.0, 150.0],
            0,
        );
        phys_scroll.radius = Some([12.0, 6.0]);
        phys_scroll.signal = PointerSignal::Scroll {
            delta: [30.0, -60.0],
            unit: ScrollUnit::PhysicalPixel,
        };

        let mut line_scroll = phys_scroll;
        line_scroll.timestamp_ns = 2;
        line_scroll.signal = PointerSignal::Scroll {
            delta: [0.0, 3.0],
            unit: ScrollUnit::Line,
        };

        let mut page_scroll = phys_scroll;
        page_scroll.timestamp_ns = 3;
        page_scroll.signal = PointerSignal::Scroll {
            delta: [0.0, 1.0],
            unit: ScrollUnit::Page,
        };

        let evs = norm
            .push_slice(view, 3.0, &[phys_scroll, line_scroll, page_scroll])
            .unwrap();
        // Add + 3 Hover signals
        assert_eq!(evs.len(), 4);
        assert_eq!(evs[1].position, [100.0, 50.0]);
        assert_eq!(evs[1].radius, Some([4.0, 2.0]));
        assert_eq!(
            evs[1].signal,
            PointerSignal::Scroll {
                delta: [10.0, -20.0],
                unit: ScrollUnit::LogicalPixel,
            }
        );
        // Line and Page units are NEVER fabricated into pixels.
        assert_eq!(
            evs[2].signal,
            PointerSignal::Scroll {
                delta: [0.0, 3.0],
                unit: ScrollUnit::Line,
            }
        );
        assert_eq!(
            evs[3].signal,
            PointerSignal::Scroll {
                delta: [0.0, 1.0],
                unit: ScrollUnit::Page,
            }
        );

        // Atomic validation rejects invalid DPR or NaN without mutating state.
        assert_eq!(
            norm.push_slice(view, 0.0, &[phys_scroll]),
            Err(InputError::InvalidMetrics)
        );
        let mut bad = phys_scroll;
        bad.physical_position[0] = f64::NAN;
        assert_eq!(
            norm.push_slice(view, 2.0, &[phys_scroll, bad]),
            Err(InputError::InvalidMetrics)
        );
    }

    #[test]
    fn pointer_remove_while_down_and_cancel_all_multitouch() {
        let view = InputViewToken::new(2, 5);
        let mut norm = PointerNormalizer::new();
        assert!(PointerKind::Mouse.supports_hover());
        assert!(!PointerKind::Touch.supports_hover());

        // Two simultaneous touch contacts.
        let mut out = Vec::new();
        norm.push(
            view,
            2.0,
            PointerData::new(
                1,
                10,
                1,
                PointerKind::Touch,
                PointerPhase::Down,
                [20.0, 40.0],
                pointer_buttons::PRIMARY,
            ),
            &mut out,
        )
        .unwrap();
        norm.push(
            view,
            2.0,
            PointerData::new(
                2,
                10,
                2,
                PointerKind::Touch,
                PointerPhase::Down,
                [80.0, 100.0],
                pointer_buttons::PRIMARY,
            ),
            &mut out,
        )
        .unwrap();
        assert_eq!(norm.active_contact_count(), 2);

        // Removing contact 1 while down synthesizes Cancel before Remove.
        out.clear();
        norm.push(
            view,
            2.0,
            PointerData::new(
                3,
                10,
                1,
                PointerKind::Touch,
                PointerPhase::Remove,
                [20.0, 40.0],
                0,
            ),
            &mut out,
        )
        .unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].phase, PointerPhase::Cancel);
        assert!(out[0].synthesized);
        assert_eq!(out[0].pointer, 1);
        assert_eq!(out[1].phase, PointerPhase::Remove);

        // cancel_all detaches remaining contact 2 cleanly.
        let cancelled = norm.cancel_all(view, 99);
        assert_eq!(cancelled.len(), 2);
        assert_eq!(cancelled[0].phase, PointerPhase::Cancel);
        assert_eq!(cancelled[0].contact, 2);
        assert_eq!(cancelled[0].pointer, 2);
        assert_eq!(cancelled[1].phase, PointerPhase::Remove);
        assert_eq!(norm.active_contact_count(), 0);

        // PanZoom normalization divides pan/pan_delta by DPR once.
        let mut pz = PointerData::new(
            100,
            1,
            0,
            PointerKind::Trackpad,
            PointerPhase::PanZoomUpdate,
            [100.0, 200.0],
            0,
        );
        pz.pan_zoom = Some(PanZoom {
            pan: [40.0, -20.0],
            pan_delta: [10.0, -4.0],
            scale: 1.5,
            rotation: 0.25,
        });
        let pz_evs = norm.push_slice(view, 2.0, &[pz]).unwrap();
        assert_eq!(pz_evs[0].phase, PointerPhase::Add);
        assert_eq!(pz_evs[1].phase, PointerPhase::PanZoomStart);
        assert!(pz_evs[1].synthesized);
        assert_eq!(pz_evs[2].phase, PointerPhase::PanZoomUpdate);
        assert_eq!(
            pz_evs[2].pan_zoom,
            Some(PanZoom {
                pan: [20.0, -10.0],
                pan_delta: [5.0, -2.0],
                scale: 1.5,
                rotation: 0.25,
            })
        );
        norm.reset();
        assert_eq!(norm.active_contact_count(), 0);
    }

    // -------------------------------------------------------------------------
    // KeyboardState
    // -------------------------------------------------------------------------

    #[test]
    fn keyboard_state_invariants_modifiers_and_focus_loss() {
        let mut kb = KeyboardState::new();

        assert_eq!(LogicalKey::from_char('é').as_char(), Some('é'));
        assert_eq!(LogicalKey::ENTER.as_char(), None);
        assert!(PhysicalKey::from_macos_unknown(0xFF).is_vendor_unknown());
        assert_ne!(
            PhysicalKey::from_macos_unknown(1),
            PhysicalKey::from_android_unknown(1)
        );
        assert_ne!(
            PhysicalKey::from_android_unknown(1),
            PhysicalKey::from_web_unknown("Custom1")
        );

        // Orphan Up is ignored cleanly.
        let orphan = kb
            .process(KeyEvent::new(
                1,
                0,
                PhysicalKey::KEY_A,
                LogicalKey::KEY_A,
                KeyPhase::Up,
                Modifiers::empty(),
                None,
            ))
            .unwrap();
        assert!(orphan.is_empty());

        // Repeat on unpressed key returns InvalidKeySequence.
        assert_eq!(
            kb.process(KeyEvent::new(
                2,
                0,
                PhysicalKey::KEY_A,
                LogicalKey::KEY_A,
                KeyPhase::Repeat,
                Modifiers::empty(),
                None,
            )),
            Err(InputError::InvalidKeySequence)
        );

        // Press ShiftLeft + ShiftRight chord; releasing only ShiftLeft keeps Modifiers::SHIFT.
        kb.process(KeyEvent::new(
            10,
            0,
            PhysicalKey::SHIFT_LEFT,
            LogicalKey::SHIFT_LEFT,
            KeyPhase::Down,
            Modifiers::empty(),
            None,
        ))
        .unwrap();
        kb.process(KeyEvent::new(
            11,
            0,
            PhysicalKey::SHIFT_RIGHT,
            LogicalKey::SHIFT_RIGHT,
            KeyPhase::Down,
            Modifiers::SHIFT,
            None,
        ))
        .unwrap();
        assert!(kb.modifiers().shift());
        assert!(kb.is_physical_pressed(PhysicalKey::SHIFT_LEFT));
        assert!(kb.is_logical_pressed(LogicalKey::SHIFT_RIGHT));

        kb.process(KeyEvent::new(
            12,
            0,
            PhysicalKey::SHIFT_LEFT,
            LogicalKey::SHIFT_LEFT,
            KeyPhase::Up,
            Modifiers::empty(),
            None,
        ))
        .unwrap();
        assert!(kb.modifiers().shift());

        // Press KEY_A as 'a', then simulate layout switch on Repeat ('ф') -> inherits 'a'.
        kb.process(KeyEvent::new(
            20,
            0,
            PhysicalKey::KEY_A,
            LogicalKey::KEY_A,
            KeyPhase::Down,
            Modifiers::SHIFT,
            Some("A".into()),
        ))
        .unwrap();
        let rep = kb
            .process(KeyEvent::new(
                21,
                0,
                PhysicalKey::KEY_A,
                LogicalKey::from_char('ф'),
                KeyPhase::Repeat,
                Modifiers::SHIFT,
                Some("Ф".into()),
            ))
            .unwrap();
        assert_eq!(rep.len(), 1);
        assert_eq!(rep[0].logical, LogicalKey::KEY_A);

        // Re-pressing already-pressed KEY_A with a new logical key synthesizes Up first.
        let repress = kb
            .process(KeyEvent::new(
                22,
                0,
                PhysicalKey::KEY_A,
                LogicalKey::from_char('ф'),
                KeyPhase::Down,
                Modifiers::SHIFT,
                Some("Ф".into()),
            ))
            .unwrap();
        assert_eq!(repress.len(), 2);
        assert_eq!(repress[0].phase, KeyPhase::Up);
        assert!(repress[0].synthesized);
        assert_eq!(repress[0].logical, LogicalKey::KEY_A);
        assert_eq!(repress[1].phase, KeyPhase::Down);
        assert_eq!(repress[1].logical, LogicalKey::from_char('ф'));

        // Lock modes.
        kb.set_locks(LockModes::CAPS_LOCK);
        assert!(kb.locks().contains(LockModes::CAPS_LOCK));

        // Focus loss releases all pressed keys deterministically and clears modifiers.
        assert_eq!(kb.pressed_count(), 2);
        let released = kb.release_all(100);
        assert_eq!(released.len(), 2);
        assert!(released.iter().all(|e| e.phase == KeyPhase::Up && e.synthesized));
        assert_eq!(kb.pressed_count(), 0);
        assert!(kb.modifiers().is_empty());
    }

    // -------------------------------------------------------------------------
    // IME Session & UTF-16 Surrogate Safety
    // -------------------------------------------------------------------------

    #[test]
    fn utf16_helpers_and_surrogate_rejection() {
        let s = "a你😀b";
        // 'a' (1), '你' (1), '😀' (2), 'b' (1) => 5 UTF-16 units
        assert_eq!(utf16_len(s), 5);
        assert_eq!(utf16_to_utf8(s, 0).unwrap(), 0);
        assert_eq!(utf16_to_utf8(s, 1).unwrap(), 1);
        assert_eq!(utf16_to_utf8(s, 2).unwrap(), 4);
        assert_eq!(utf16_to_utf8(s, 3), Err(InputError::InvalidUtf16Range));
        assert_eq!(utf16_to_utf8(s, 4).unwrap(), 8);
        assert_eq!(utf16_to_utf8(s, 5).unwrap(), 9);
        assert_eq!(utf16_to_utf8(s, 6), Err(InputError::InvalidUtf16Range));

        assert_eq!(utf8_to_utf16(s, 4).unwrap(), 2);
        assert_eq!(utf8_to_utf16(s, 5), Err(InputError::InvalidUtf16Range));

        assert_eq!(slice_utf16(s, Utf16Range::new(1, 4)).unwrap(), "你😀");
        assert_eq!(
            utf16_range_to_utf8(s, Utf16Range::new(2, 3)),
            Err(InputError::InvalidUtf16Range)
        );
        assert_eq!(clamp_utf16_floor(s, 3), (2, 4));
        assert_eq!(clamp_utf16_ceil(s, 3), (4, 8));
    }

    #[test]
    fn utf16_char_and_word_navigation_helpers() {
        // Surrogate-safe character stepping across ASCII, CJK, and 4-byte Emoji ("a你😀b": len 5)
        let s = "a你😀b";
        assert_eq!(prev_char_utf16(s, 0), 0);
        assert_eq!(prev_char_utf16(s, 1), 0);
        assert_eq!(prev_char_utf16(s, 2), 1);
        assert_eq!(prev_char_utf16(s, 3), 2); // mid-surrogate snaps to start of '😀'
        assert_eq!(prev_char_utf16(s, 4), 2); // skips full surrogate pair
        assert_eq!(prev_char_utf16(s, 5), 4);
        assert_eq!(prev_char_utf16(s, 99), 4);

        assert_eq!(next_char_utf16(s, 0), 1);
        assert_eq!(next_char_utf16(s, 1), 2);
        assert_eq!(next_char_utf16(s, 2), 4); // skips full surrogate pair
        assert_eq!(next_char_utf16(s, 3), 4); // mid-surrogate snaps to end of '😀'
        assert_eq!(next_char_utf16(s, 4), 5);
        assert_eq!(next_char_utf16(s, 5), 5);
        assert_eq!(next_char_utf16("", 0), 0);
        assert_eq!(prev_char_utf16("", 0), 0);

        // ASCII words & whitespace runs
        let words = "hello   world";
        assert_eq!(next_word_utf16(words, 0), 5);
        assert_eq!(next_word_utf16(words, 2), 5);
        assert_eq!(next_word_utf16(words, 5), 13);
        assert_eq!(next_word_utf16(words, 13), 13);
        assert_eq!(prev_word_utf16(words, 13), 8);
        assert_eq!(prev_word_utf16(words, 10), 8);
        assert_eq!(prev_word_utf16(words, 8), 0);
        assert_eq!(prev_word_utf16(words, 0), 0);

        assert_eq!(word_range_at_utf16(words, 1), Utf16Range::new(0, 5));
        assert_eq!(word_range_at_utf16(words, 6), Utf16Range::new(5, 8));
        assert_eq!(word_range_at_utf16(words, 10), Utf16Range::new(8, 13));

        // Punctuation separation ("foo.bar()")
        let punct = "foo.bar()";
        assert_eq!(next_word_utf16(punct, 0), 3);
        assert_eq!(next_word_utf16(punct, 3), 4);
        assert_eq!(next_word_utf16(punct, 4), 7);
        assert_eq!(next_word_utf16(punct, 7), 9);
        assert_eq!(prev_word_utf16(punct, 9), 7);
        assert_eq!(prev_word_utf16(punct, 7), 4);
        assert_eq!(prev_word_utf16(punct, 4), 3);
        assert_eq!(prev_word_utf16(punct, 3), 0);
        assert_eq!(word_range_at_utf16(punct, 7), Utf16Range::new(7, 9));

        // Mixed ASCII + CJK + 4-byte Emoji ("A 棱镜 😀 B", len = 9)
        let mixed = "A 棱镜 😀 B";
        assert_eq!(utf16_len(mixed), 9);
        assert_eq!(next_word_utf16(mixed, 0), 1);
        assert_eq!(next_word_utf16(mixed, 1), 4);
        assert_eq!(next_word_utf16(mixed, 4), 7);
        assert_eq!(next_word_utf16(mixed, 7), 9);
        assert_eq!(prev_word_utf16(mixed, 9), 8);
        assert_eq!(prev_word_utf16(mixed, 8), 5);
        assert_eq!(prev_word_utf16(mixed, 5), 2);
        assert_eq!(prev_word_utf16(mixed, 2), 0);

        assert_eq!(word_range_at_utf16(mixed, 2), Utf16Range::new(2, 4));
        assert_eq!(word_range_at_utf16(mixed, 5), Utf16Range::new(5, 7));
        assert_eq!(word_range_at_utf16(mixed, 6), Utf16Range::new(5, 7)); // mid-surrogate
        assert_eq!(word_range_at_utf16("", 0), Utf16Range::collapsed(0));

        // Whitespace-only edge cases
        assert_eq!(prev_word_utf16("   ", 3), 0);
        assert_eq!(next_word_utf16("   ", 0), 3);
        assert_eq!(word_range_at_utf16("   ", 1), Utf16Range::new(0, 3));
    }

    #[test]
    fn ime_session_lifecycle_stale_rejection_and_cjk_emoji_mirror() {
        let view = InputViewToken::new(0, 1);
        let mut session = ImeSession::new(view);
        assert!(!session.is_open());
        assert_eq!(
            session.apply_insert_text("a", None),
            Err(InputError::NoActiveConnection)
        );

        let c1 = session
            .open(ImeConfig::default(), ImeState::from_text_end("hi 😀"))
            .unwrap();
        assert_eq!(session.active_connection(), Some(c1));
        assert_eq!(session.selected_range(), Some(Utf16Range::collapsed(5)));

        // Surrogate split in set_state is rejected atomically.
        assert_eq!(
            session.set_state(
                c1,
                ImeState {
                    text: "😀".into(),
                    selection: Some(ImeSelection::collapsed(1)),
                    composing: None,
                },
            ),
            Err(InputError::InvalidUtf16Range)
        );
        assert_eq!(session.state().unwrap().text, "hi 😀");

        // Marked text (pinyin "ni") -> update ("nihao") -> commit ("你好").
        let ev1 = session
            .apply_marked_text("ni", Utf16Range::collapsed(2), None)
            .unwrap();
        assert!(session.has_marked_text());
        assert_eq!(session.marked_range(), Some(Utf16Range::new(5, 7)));
        assert!(matches!(ev1, ImeEvent::StateChanged { connection, .. } if connection == c1));

        session
            .apply_marked_text("nihao", Utf16Range::collapsed(5), None)
            .unwrap();
        assert_eq!(session.state().unwrap().text, "hi 😀nihao");
        assert_eq!(session.marked_range(), Some(Utf16Range::new(5, 10)));

        let commit = session.apply_insert_text("你好", None).unwrap();
        assert!(!session.has_marked_text());
        assert_eq!(session.marked_range(), None);
        assert_eq!(session.selected_range(), Some(Utf16Range::collapsed(7)));
        if let ImeEvent::StateChanged { state, .. } = commit {
            assert_eq!(state.text, "hi 😀你好");
        } else {
            panic!("expected StateChanged");
        }

        // Clamped substring around surrogate pair never panics or splits.
        let (sub, actual) = session
            .clamped_substring_utf16(Utf16Range::new(4, 6))
            .unwrap();
        assert_eq!(sub, "😀你");
        assert_eq!(actual, Utf16Range::new(3, 6));

        // Geometry validation + anchor.
        let mut geom = ImeGeometry::new(InputRect::new(10.0, 20.0, 2.0, 18.0));
        geom.composing_rect = Some(InputRect::new(10.0, 20.0, 40.0, 18.0));
        session.set_geometry(c1, geom).unwrap();
        assert_eq!(
            session.geometry().unwrap().candidate_anchor_in_view().unwrap(),
            Some(InputRect::new(10.0, 20.0, 40.0, 18.0))
        );

        // Superseding open() invalidates c1 with StaleConnection.
        let c2 = session.open(ImeConfig::default(), ImeState::empty()).unwrap();
        assert_ne!(c1, c2);
        assert_eq!(
            session.set_state(c1, ImeState::empty()),
            Err(InputError::StaleConnection)
        );
        assert_eq!(
            session.set_geometry(c1, geom),
            Err(InputError::StaleConnection)
        );

        // Reconcile snapshot deduplicates no-op updates and preserves reverse selection.
        assert_eq!(session.reconcile_snapshot("".into(), 0, 0, None).unwrap(), None);
        let rev = session
            .reconcile_snapshot("hello".into(), 5, 2, None)
            .unwrap()
            .unwrap();
        if let ImeEvent::StateChanged { state, .. } = rev {
            let sel = state.selection.unwrap();
            assert!(sel.is_reversed());
            assert_eq!(sel.start(), 2);
            assert_eq!(sel.end(), 5);
        } else {
            panic!("expected StateChanged");
        }

        // Close emits Closed and resets session.
        let closed = session.close(ImeCloseReason::FocusLost).unwrap();
        assert_eq!(
            closed,
            ImeEvent::Closed {
                connection: c2,
                reason: ImeCloseReason::FocusLost,
            }
        );
        assert_eq!(session.close(ImeCloseReason::AppClosed), None);
    }

    #[test]
    fn text_affinity_and_ime_selection_constructors() {
        assert_eq!(TextAffinity::default(), TextAffinity::Downstream);
        assert_eq!(
            ImeSelection::default(),
            ImeSelection {
                base: 0,
                extent: 0,
                affinity: TextAffinity::Downstream,
            }
        );
        let s_new = ImeSelection::new(2, 5);
        assert_eq!(s_new.affinity, TextAffinity::Downstream);
        let s_col = ImeSelection::collapsed(3);
        assert_eq!(s_col.affinity, TextAffinity::Downstream);
        assert!(s_col.is_collapsed());

        let s_up = ImeSelection::with_affinity(5, 2, TextAffinity::Upstream);
        assert_eq!(s_up.base, 5);
        assert_eq!(s_up.extent, 2);
        assert_eq!(s_up.affinity, TextAffinity::Upstream);
        assert!(s_up.is_reversed());

        let s_col_up = ImeSelection::collapsed_with_affinity(4, TextAffinity::Upstream);
        assert_eq!(s_col_up.base, 4);
        assert_eq!(s_col_up.extent, 4);
        assert_eq!(s_col_up.affinity, TextAffinity::Upstream);
    }

    #[test]
    fn text_editing_delta_diff_and_apply_ascii_cjk_emoji_and_rollback() {
        // 1. ASCII insertion in the middle ("ac" -> "abc")
        let s0 = ImeState {
            text: "ac".into(),
            selection: Some(ImeSelection::collapsed(1)),
            composing: None,
        };
        let s1 = ImeState {
            text: "abc".into(),
            selection: Some(ImeSelection::collapsed(2)),
            composing: None,
        };
        let d_ins = TextEditingDelta::diff(&s0, &s1);
        assert_eq!(
            d_ins,
            TextEditingDelta::Insertion {
                old_text: "ac".into(),
                text_inserted: "b".into(),
                insertion_offset: 1,
                selection: ImeSelection::collapsed(2),
                composing: None,
            }
        );
        assert_eq!(d_ins.selection(), ImeSelection::collapsed(2));
        assert_eq!(d_ins.composing(), None);
        let mut applied = s0.clone();
        d_ins.apply(&mut applied).unwrap();
        assert_eq!(applied, s1);

        // 2. Surrogate-pair emoji replacement ("棱镜😀" -> "棱镜🚀"):
        //    '😀' (U+1F600: D83D DE00) and '🚀' (U+1F680: D83D DE80) share high surrogate 0xD83D,
        //    so diff MUST stop on scalar boundary at UTF-16 offset 2, never 3!
        let e0 = ImeState::from_text_end("棱镜😀");
        let e1 = ImeState {
            text: "棱镜🚀".into(),
            selection: Some(ImeSelection::collapsed_with_affinity(
                4,
                TextAffinity::Upstream,
            )),
            composing: Some(Utf16Range::new(2, 4)),
        };
        let d_rep = TextEditingDelta::diff(&e0, &e1);
        assert_eq!(
            d_rep,
            TextEditingDelta::Replacement {
                old_text: "棱镜😀".into(),
                text_replaced: "😀".into(),
                replacement_text: "🚀".into(),
                replaced_range: Utf16Range::new(2, 4),
                selection: ImeSelection::collapsed_with_affinity(4, TextAffinity::Upstream),
                composing: Some(Utf16Range::new(2, 4)),
            }
        );
        assert_eq!(
            d_rep.selection(),
            ImeSelection::collapsed_with_affinity(4, TextAffinity::Upstream)
        );
        assert_eq!(d_rep.composing(), Some(Utf16Range::new(2, 4)));
        let mut cur = e0.clone();
        d_rep.apply(&mut cur).unwrap();
        assert_eq!(cur, e1);

        // 3. Emoji deletion ("棱镜🚀" -> "棱镜")
        let e2 = ImeState::from_text_end("棱镜");
        let d_del = TextEditingDelta::diff(&e1, &e2);
        assert_eq!(
            d_del,
            TextEditingDelta::Deletion {
                old_text: "棱镜🚀".into(),
                text_deleted: "🚀".into(),
                deleted_range: Utf16Range::new(2, 4),
                selection: ImeSelection::collapsed(2),
                composing: None,
            }
        );
        d_del.apply(&mut cur).unwrap();
        assert_eq!(cur, e2);

        // 4. Emoji insertion ("棱镜" -> "棱镜😀")
        let d_emoji_ins = TextEditingDelta::diff(&e2, &e0);
        assert_eq!(
            d_emoji_ins,
            TextEditingDelta::Insertion {
                old_text: "棱镜".into(),
                text_inserted: "😀".into(),
                insertion_offset: 2,
                selection: ImeSelection::collapsed(4),
                composing: None,
            }
        );
        d_emoji_ins.apply(&mut cur).unwrap();
        assert_eq!(cur, e0);

        // 5. Non-text update (selection + affinity + composing change only)
        let e3 = ImeState {
            text: "棱镜😀".into(),
            selection: Some(ImeSelection::with_affinity(4, 2, TextAffinity::Upstream)),
            composing: Some(Utf16Range::new(0, 2)),
        };
        let d_non = TextEditingDelta::diff(&e0, &e3);
        assert_eq!(
            d_non,
            TextEditingDelta::NonTextUpdate {
                old_text: "棱镜😀".into(),
                selection: ImeSelection::with_affinity(4, 2, TextAffinity::Upstream),
                composing: Some(Utf16Range::new(0, 2)),
            }
        );
        d_non.apply(&mut cur).unwrap();
        assert_eq!(cur, e3);

        // 6. OutOfSync rollback (atomic: state must remain completely unchanged)
        let before_err = cur.clone();
        let stale_delta = TextEditingDelta::Insertion {
            old_text: "stale".into(),
            text_inserted: "x".into(),
            insertion_offset: 5,
            selection: ImeSelection::collapsed(6),
            composing: None,
        };
        assert_eq!(stale_delta.apply(&mut cur), Err(InputError::OutOfSync));
        assert_eq!(cur, before_err);

        // 7. Surrogate-split selection in delta is rejected atomically without mutating state
        let bad_sel_delta = TextEditingDelta::Insertion {
            old_text: "棱镜😀".into(),
            text_inserted: "!".into(),
            insertion_offset: 4,
            selection: ImeSelection::collapsed(3), // splits '😀'
            composing: None,
        };
        assert_eq!(
            bad_sel_delta.apply(&mut cur),
            Err(InputError::InvalidUtf16Range)
        );
        assert_eq!(cur, before_err);

        // 8. Surrogate-split insertion_offset is rejected atomically
        let bad_off_delta = TextEditingDelta::Insertion {
            old_text: "棱镜😀".into(),
            text_inserted: "!".into(),
            insertion_offset: 3, // splits '😀'
            selection: ImeSelection::collapsed(4),
            composing: None,
        };
        assert_eq!(
            bad_off_delta.apply(&mut cur),
            Err(InputError::InvalidUtf16Range)
        );
        assert_eq!(cur, before_err);
    }

    #[test]
    fn ime_session_reconcile_for_connection_apply_delta_and_geometry_transform() {
        let mut session = ImeSession::new(InputViewToken::new(1, 1));
        let c0 = crate::ime::ImeConnectionId(99);
        assert_eq!(
            session.reconcile_snapshot_for_connection(c0, "hi".into(), 2, 2, None),
            Err(InputError::NoActiveConnection)
        );

        let c1 = session
            .open(ImeConfig::default(), ImeState::from_text_end("棱镜😀"))
            .unwrap();

        // Echo suppression returns Ok(None) when state is identical (including empty composing collapse)
        assert_eq!(
            session
                .reconcile_snapshot_for_connection(
                    c1,
                    "棱镜😀".into(),
                    4,
                    4,
                    Some(Utf16Range::collapsed(4))
                )
                .unwrap(),
            None
        );

        // Valid reconciliation returns both StateChanged event and surrogate-safe delta
        let (ev, delta) = session
            .reconcile_snapshot_for_connection(
                c1,
                "棱镜🚀".into(),
                4,
                4,
                Some(Utf16Range::new(2, 4)),
            )
            .unwrap()
            .unwrap();
        assert!(matches!(
            ev,
            ImeEvent::StateChanged { connection, ref state }
                if connection == c1
                    && state.text == "棱镜🚀"
                    && state.composing == Some(Utf16Range::new(2, 4))
        ));
        assert_eq!(
            delta,
            TextEditingDelta::Replacement {
                old_text: "棱镜😀".into(),
                text_replaced: "😀".into(),
                replacement_text: "🚀".into(),
                replaced_range: Utf16Range::new(2, 4),
                selection: ImeSelection::collapsed(4),
                composing: Some(Utf16Range::new(2, 4)),
            }
        );

        // apply_delta updates active connection state and rejects OutOfSync atomically
        let del_delta = TextEditingDelta::Deletion {
            old_text: "棱镜🚀".into(),
            text_deleted: "🚀".into(),
            deleted_range: Utf16Range::new(2, 4),
            selection: ImeSelection::collapsed(2),
            composing: None,
        };
        let ev2 = session.apply_delta(c1, &del_delta).unwrap();
        assert!(matches!(
            ev2,
            ImeEvent::StateChanged { connection, ref state }
                if connection == c1 && state.text == "棱镜"
        ));
        assert_eq!(
            session.apply_delta(c1, &del_delta),
            Err(InputError::OutOfSync)
        );

        // Superseding open() invalidates c1 for reconcile_snapshot_for_connection and apply_delta
        let c2 = session
            .open(ImeConfig::default(), ImeState::empty())
            .unwrap();
        assert_eq!(
            session.reconcile_snapshot_for_connection(c1, "late".into(), 4, 4, None),
            Err(InputError::StaleConnection)
        );
        assert_eq!(
            session.apply_delta(c1, &del_delta),
            Err(InputError::StaleConnection)
        );

        // Android connection-scoped reconciliation helper
        let (and_ev, and_delta) = android_reconcile_editable_for_connection(
            &mut session,
            c2,
            "你好😀".into(),
            -1,
            -1,
            0,
            2,
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            and_ev,
            ImeEvent::StateChanged { connection, ref state }
                if connection == c2
                    && state.selection == Some(ImeSelection::collapsed(4))
                    && state.composing == Some(Utf16Range::new(0, 2))
        ));
        assert_eq!(
            and_delta,
            TextEditingDelta::Insertion {
                old_text: String::new(),
                text_inserted: "你好😀".into(),
                insertion_offset: 0,
                selection: ImeSelection::collapsed(4),
                composing: Some(Utf16Range::new(0, 2)),
            }
        );
        // Android echo suppression & stale connection rejection
        assert_eq!(
            android_reconcile_editable_for_connection(
                &mut session,
                c2,
                "你好😀".into(),
                4,
                4,
                0,
                2
            )
            .unwrap(),
            None
        );
        assert_eq!(
            android_reconcile_editable_for_connection(
                &mut session,
                c1,
                "stale".into(),
                -1,
                -1,
                -1,
                -1
            ),
            Err(InputError::StaleConnection)
        );

        // ImeGeometry::with_transform candidate anchor projection under scale + translation
        let scale_translate = [
            2.0, 0.0, 0.0, 0.0, // col 0: scale x = 2
            0.0, 3.0, 0.0, 0.0, // col 1: scale y = 3
            0.0, 0.0, 1.0, 0.0, // col 2
            10.0, 20.0, 0.0, 1.0, // col 3: translate (10, 20)
        ];
        let geom_caret_only = ImeGeometry::with_transform(
            InputRect::new(5.0, 4.0, 2.0, 16.0),
            None,
            scale_translate,
        );
        assert_eq!(
            geom_caret_only.candidate_anchor_in_view().unwrap(),
            Some(InputRect::new(20.0, 32.0, 4.0, 48.0))
        );

        let geom_with_comp = ImeGeometry::with_transform(
            InputRect::new(5.0, 4.0, 2.0, 16.0),
            Some(InputRect::new(1.0, 2.0, 10.0, 12.0)),
            scale_translate,
        );
        assert_eq!(
            geom_with_comp.candidate_anchor_in_view().unwrap(),
            Some(InputRect::new(12.0, 26.0, 20.0, 36.0))
        );
    }

    // -------------------------------------------------------------------------
    // Android Bridge
    // -------------------------------------------------------------------------

    #[test]
    fn android_bridge_motion_keyboard_and_editable_reconcile() {
        let sample = AndroidMotionSample {
            timestamp_ns: 1_000,
            device_id: 3,
            pointer_id: 7,
            action_masked: android_motion_action::SCROLL,
            tool_type: android_tool_type::MOUSE,
            x: 100.0,
            y: 200.0,
            button_state: 0,
            pressure: 0.0,
            tilt: None,
            orientation: None,
            radius: None,
            scroll_axes: Some([1.0, -2.0]),
        };
        let datum = android_motion_to_pointer_data(&sample).unwrap();
        assert_eq!(datum.kind, PointerKind::Mouse);
        assert_eq!(datum.phase, PointerPhase::Hover);
        assert_eq!(
            datum.signal,
            PointerSignal::Scroll {
                delta: [-1.0, 2.0],
                unit: ScrollUnit::Line,
            }
        );
        assert_eq!(datum.pressure, Some(Pressure::new(0.0, 0.0, 1.0)));

        // Keyboard & modifiers.
        assert_eq!(android_keycode_to_physical(29), PhysicalKey::KEY_A);
        let mods = android_meta_to_modifiers(0x01 | 0x1000);
        assert!(mods.shift() && mods.control() && !mods.alt() && !mods.meta());
        let ev = android_keycode_to_key_event(29, 'A' as i32, 0x01, 0, 0, 500).unwrap();
        assert_eq!(ev.physical, PhysicalKey::KEY_A);
        assert_eq!(ev.logical, LogicalKey::KEY_A);
        assert_eq!(ev.phase, KeyPhase::Down);
        assert_eq!(ev.text.as_deref(), Some("A"));
        assert!(ev.modifiers.shift());

        assert_eq!(
            android_ime_action_to_ime_action(android_ime_action::SEARCH),
            ImeAction::Search
        );

        // Authoritative Editable reconciliation.
        let mut session = ImeSession::new(InputViewToken::new(0, 1));
        session.open(ImeConfig::default(), ImeState::empty()).unwrap();
        let ev = android_reconcile_editable(&mut session, "你好😀".into(), 4, 4, 0, 2)
            .unwrap()
            .unwrap();
        assert!(matches!(ev, ImeEvent::StateChanged { .. }));
        assert_eq!(session.marked_range(), Some(Utf16Range::new(0, 2)));
        assert_eq!(session.selected_range(), Some(Utf16Range::collapsed(4)));
        // No-op snapshot returns None.
        assert_eq!(
            android_reconcile_editable(&mut session, "你好😀".into(), 4, 4, 0, 2).unwrap(),
            None
        );
        // Surrogate-splitting selection is rejected.
        assert_eq!(
            android_reconcile_editable(&mut session, "你好😀".into(), 3, 3, -1, -1),
            Err(InputError::InvalidUtf16Range)
        );
    }

    #[test]
    fn android_unset_endpoint_does_not_hide_an_invalid_offset() {
        let mut session = ImeSession::new(InputViewToken::new(0, 1));
        let initial = ImeState::from_text_end("甲😀乙");
        let id = session.open(ImeConfig::default(), initial.clone()).unwrap();
        for [a, b, c, d] in [
            [-1, -2, 0, 1],
            [-2, -1, 0, 1],
            [3, 1, -1, -2],
            [3, 1, -2, -1],
        ] {
            assert_eq!(
                android_reconcile_editable_for_connection(
                    &mut session, id, "甲😀乙".into(), a, b, c, d,
                ),
                Err(InputError::InvalidUtf16Range),
            );
            assert_eq!(session.state(), Some(&initial));
        }
        assert_eq!(
            android_reconcile_editable(&mut session, "甲😀乙".into(), -1, -1, -1, -1),
            Ok(None),
        );
    }

    // -------------------------------------------------------------------------
    // Web Bridge
    // -------------------------------------------------------------------------

    #[test]
    fn web_bridge_attrs_pointer_keyboard_and_textarea_reconcile() {
        let attrs = web_ime_attrs(&ImeConfig {
            kind: ImeKind::Decimal,
            action: ImeAction::Send,
            obscure: true,
            multiline: false,
            autocorrect: true,
        });
        assert_eq!(attrs.inputmode, "decimal");
        assert_eq!(attrs.enterkeyhint, "send");
        assert_eq!(attrs.autocorrect, "off"); // disabled when obscure
        assert!(attrs.is_password);
        assert!(!attrs.multiline);

        let ptr = web_pointer_to_pointer_data(&WebPointerSample {
            timestamp_ns: 42,
            pointer_id: 5,
            pointer_type: "pen",
            phase: PointerPhase::Down,
            physical_x: 30.0,
            physical_y: 60.0,
            buttons: pointer_buttons::PRIMARY,
            pressure: Some(0.5),
            tilt_deg: Some([30.0, -15.0]),
            physical_contact_size: Some([10.0, 8.0]),
        });
        assert_eq!(ptr.kind, PointerKind::Stylus);
        assert_eq!(ptr.radius, Some([5.0, 4.0]));

        let wheel = web_wheel_to_pointer_data(50, [10.0, 20.0], 0, 0.0, 2.0, web_delta_mode::PAGE);
        assert_eq!(
            wheel.signal,
            PointerSignal::Scroll {
                delta: [0.0, 2.0],
                unit: ScrollUnit::Page,
            }
        );

        let phys = web_code_to_physical("ShiftRight");
        assert_eq!(phys, PhysicalKey::SHIFT_RIGHT);
        assert_eq!(web_key_to_logical("Shift", phys), LogicalKey::SHIFT_RIGHT);

        let ke = web_key_to_key_event("KeyA", "A", KeyPhase::Down, Modifiers::SHIFT, 77);
        assert_eq!(ke.physical, PhysicalKey::KEY_A);
        assert_eq!(ke.logical, LogicalKey::KEY_A);
        assert_eq!(ke.text.as_deref(), Some("A"));

        // Textarea CJK composition lifecycle.
        let mut session = ImeSession::new(InputViewToken::new(0, 1));
        session
            .open(ImeConfig::default(), ImeState::from_text_end("hi "))
            .unwrap();
        web_reconcile_textarea(&mut session, "hi ni".into(), 5, 5, true).unwrap();
        assert_eq!(session.marked_range(), Some(Utf16Range::new(3, 5)));

        web_reconcile_textarea(&mut session, "hi nihao".into(), 8, 8, true).unwrap();
        assert_eq!(session.marked_range(), Some(Utf16Range::new(3, 8)));

        web_reconcile_textarea(&mut session, "hi 你好".into(), 5, 5, false).unwrap();
        assert_eq!(session.marked_range(), None);
        assert_eq!(session.state().unwrap().text, "hi 你好");
    }

    // -------------------------------------------------------------------------
    // macOS Native Bridge
    // -------------------------------------------------------------------------

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_ime_bridge_nstextinputclient_and_keycodes() {
        use crate::ime::EditCommand;
        use objc2::runtime::AnyObject;
        use objc2::sel;
        use objc2_app_kit::NSEventModifierFlags;
        use objc2_foundation::{NSAttributedString, NSPoint, NSRange, NSString};

        use crate::macos::{
            MacImeBridge, MacViewFrame, NS_NOT_FOUND_USIZE, macos_keycode_to_physical,
            macos_logical_key, macos_modifier_flags_to_locks, macos_modifier_flags_to_modifiers,
            ns_not_found_range,
        };

        assert_eq!(macos_keycode_to_physical(0x00), PhysicalKey::KEY_A);
        assert_eq!(macos_logical_key(0x00, Some("A")), LogicalKey::KEY_A);
        let mods = macos_modifier_flags_to_modifiers(
            NSEventModifierFlags::NSEventModifierFlagCommand
                | NSEventModifierFlags::NSEventModifierFlagShift,
        );
        assert!(mods.meta() && mods.shift() && !mods.alt() && !mods.control());
        let locks = macos_modifier_flags_to_locks(NSEventModifierFlags::NSEventModifierFlagCapsLock);
        assert!(locks.contains(LockModes::CAPS_LOCK));

        let mut bridge = MacImeBridge::new(InputViewToken::new(1, 1));
        let conn = bridge
            .session_mut()
            .open(
                ImeConfig {
                    action: ImeAction::Search,
                    ..ImeConfig::default()
                },
                ImeState::from_text_end("a😀"),
            )
            .unwrap();

        // Marked text via real NSAttributedString + replacementRange = {NSNotFound, 0}.
        let marked_ns = NSString::from_str("zhong");
        let marked_attr = NSAttributedString::from_nsstring(&marked_ns);
        unsafe {
            bridge
                .set_marked_text_selected_range_replacement_range(
                    &*(&*marked_attr as *const NSAttributedString as *const AnyObject),
                    NSRange::new(5, 0),
                    ns_not_found_range(),
                )
                .unwrap();
        }
        assert!(bridge.has_marked_text());
        assert_eq!(bridge.marked_range(), NSRange::new(3, 5));
        assert_eq!(bridge.selected_range(), NSRange::new(8, 0));

        // attributedSubstringForProposedRange clamps surrogate split safely.
        let (attr_sub, actual_range) =
            bridge.attributed_substring_for_proposed_range(NSRange::new(2, 4));
        assert_eq!(attr_sub.unwrap().string().to_string(), "😀zho");
        assert_eq!(actual_range, NSRange::new(1, 5));

        // Commit CJK via real NSString.
        let commit_ns = NSString::from_str("中文");
        unsafe {
            bridge
                .insert_text_replacement_range(
                    &*(&*commit_ns as *const NSString as *const AnyObject),
                    ns_not_found_range(),
                )
                .unwrap();
        }
        assert!(!bridge.has_marked_text());
        assert_eq!(bridge.marked_range(), ns_not_found_range());
        assert_eq!(bridge.session().state().unwrap().text, "a😀中文");
        assert_eq!(bridge.valid_attributes_for_marked_text().count(), 0);
        assert_eq!(
            bridge.character_index_for_point(NSPoint::new(0.0, 0.0)),
            NS_NOT_FOUND_USIZE
        );

        // Screen-rect conversion (top-left view y=20, height=18 in 400pt view at screen y=100 -> 100 + (400 - 38) = 462).
        bridge
            .session_mut()
            .set_geometry(conn, ImeGeometry::new(InputRect::new(15.0, 20.0, 2.0, 18.0)))
            .unwrap();
        let (screen_rect, _) = bridge.first_rect_for_character_range(
            NSRange::new(3, 2),
            None,
            Some(MacViewFrame {
                view_height_pt: 400.0,
                is_flipped: false,
                view_origin_on_screen: [50.0, 100.0],
            }),
        );
        assert_eq!(screen_rect.origin.x, 65.0);
        assert_eq!(screen_rect.origin.y, 462.0);
        assert_eq!(screen_rect.size.width, 2.0);
        assert_eq!(screen_rect.size.height, 18.0);

        // doCommandBySelector queues Action for insertNewline: and Command for deleteBackward:.
        assert_eq!(
            bridge.do_command_by_selector(sel!(insertNewline:)),
            EditCommand::Action(ImeAction::Search)
        );
        assert_eq!(
            bridge.do_command_by_selector(sel!(deleteBackward:)),
            EditCommand::DeleteBackward
        );

        let drained = bridge.drain_events();
        assert_eq!(drained.len(), 4);
        assert!(matches!(
            drained[2],
            ImeEvent::Action {
                connection,
                action: ImeAction::Search
            } if connection == conn
        ));
        assert!(matches!(
            drained[3],
            ImeEvent::Command {
                connection,
                command: EditCommand::DeleteBackward
            } if connection == conn
        ));
        assert!(bridge.drain_events().is_empty());

        // Extended desktop word, selection, line-delete, and clipboard AppKit selectors.
        let selector_expectations = [
            (sel!(moveWordLeft:), EditCommand::MoveWordLeft),
            (sel!(moveWordBackward:), EditCommand::MoveWordLeft),
            (sel!(moveWordRight:), EditCommand::MoveWordRight),
            (sel!(moveWordForward:), EditCommand::MoveWordRight),
            (
                sel!(moveWordLeftAndModifySelection:),
                EditCommand::MoveWordLeftSelect,
            ),
            (
                sel!(moveWordBackwardAndModifySelection:),
                EditCommand::MoveWordLeftSelect,
            ),
            (
                sel!(moveWordRightAndModifySelection:),
                EditCommand::MoveWordRightSelect,
            ),
            (
                sel!(moveWordForwardAndModifySelection:),
                EditCommand::MoveWordRightSelect,
            ),
            (
                sel!(moveToBeginningOfLineAndModifySelection:),
                EditCommand::MoveLineStartSelect,
            ),
            (
                sel!(moveToLeftEndOfLineAndModifySelection:),
                EditCommand::MoveLineStartSelect,
            ),
            (
                sel!(moveToEndOfLineAndModifySelection:),
                EditCommand::MoveLineEndSelect,
            ),
            (
                sel!(moveToRightEndOfLineAndModifySelection:),
                EditCommand::MoveLineEndSelect,
            ),
            (
                sel!(moveToBeginningOfDocumentAndModifySelection:),
                EditCommand::MoveDocStartSelect,
            ),
            (
                sel!(moveToEndOfDocumentAndModifySelection:),
                EditCommand::MoveDocEndSelect,
            ),
            (sel!(deleteToBeginningOfLine:), EditCommand::DeleteToLineStart),
            (sel!(deleteToEndOfLine:), EditCommand::DeleteToLineEnd),
            (sel!(copy:), EditCommand::Copy),
            (sel!(cut:), EditCommand::Cut),
            (sel!(paste:), EditCommand::Paste),
        ];
        for (selector, expected) in &selector_expectations {
            assert_eq!(bridge.do_command_by_selector(*selector), *expected);
        }
        assert_eq!(bridge.drain_events().len(), selector_expectations.len());
    }
}
