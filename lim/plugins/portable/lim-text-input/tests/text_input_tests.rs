use lim_text_input::{
    SelectionHandle, TextAffinity, TextDocumentConfig, TextEditAction, TextEditingController,
    TextEditingDelta, TextEditingValue, TextInputError, TextPosition, TextRange, TextSelection,
    clamp_utf16_ceil, clamp_utf16_floor, line_end_utf16, line_start_utf16, next_char_utf16,
    next_word_utf16, prev_char_utf16, prev_word_utf16, slice_utf16, truncate_utf16, utf8_to_utf16,
    utf16_len, utf16_range_to_utf8, utf16_to_utf8, word_range_at_utf16,
};

#[test]
fn utf16_helpers_affinity_and_surrogate_safety() {
    // "a😀世界!\n第二行"
    // 'a': 0..1, '😀': 1..3, '世': 3..4, '界': 4..5, '!': 5..6, '\n': 6..7, '第': 7..8, '二': 8..9, '行': 9..10
    let s = "a😀世界!\n第二行";
    assert_eq!(utf16_len(s), 10);

    assert_eq!(utf16_to_utf8(s, 0), Ok(0));
    assert_eq!(utf16_to_utf8(s, 1), Ok(1));
    assert_eq!(utf16_to_utf8(s, 2), Err(TextInputError::InvalidUtf16Offset));
    assert_eq!(utf16_to_utf8(s, 3), Ok(5));
    assert_eq!(utf16_to_utf8(s, 6), Ok(12));
    assert_eq!(utf16_to_utf8(s, 10), Ok(s.len()));
    assert_eq!(utf16_to_utf8(s, 11), Err(TextInputError::InvalidUtf16Offset));

    assert_eq!(utf8_to_utf16(s, 0), Ok(0));
    assert_eq!(utf8_to_utf16(s, 2), Err(TextInputError::InvalidUtf16Offset));
    assert_eq!(utf8_to_utf16(s, 5), Ok(3));

    assert_eq!(utf16_range_to_utf8(s, TextRange::new(1, 3)), Ok(1..5));
    assert_eq!(slice_utf16(s, TextRange::new(1, 3)), Ok("😀"));
    assert_eq!(slice_utf16(s, TextRange::new(3, 5)), Ok("世界"));
    assert_eq!(
        utf16_range_to_utf8(s, TextRange::new(3, 1)),
        Err(TextInputError::InvalidUtf16Range)
    );
    assert_eq!(
        utf16_range_to_utf8(s, TextRange::new(1, 2)),
        Err(TextInputError::InvalidUtf16Range)
    );

    assert_eq!(clamp_utf16_floor(s, 2), 1);
    assert_eq!(clamp_utf16_ceil(s, 2), 3);
    assert_eq!(clamp_utf16_floor(s, 99), 10);
    assert_eq!(clamp_utf16_ceil(s, 99), 10);
    assert_eq!(truncate_utf16(s, 2), "a");
    assert_eq!(truncate_utf16(s, 3), "a😀");

    assert_eq!(line_start_utf16(s, 3), 0);
    assert_eq!(line_end_utf16(s, 3), 6);
    assert_eq!(line_start_utf16(s, 8), 7);
    assert_eq!(line_end_utf16(s, 8), 10);

    assert_eq!(next_char_utf16(s, 1), 3);
    assert_eq!(prev_char_utf16(s, 3), 1);
    assert_eq!(prev_char_utf16(s, 2), 1);

    // TextPosition & TextSelection affinity API
    let up = TextPosition::upstream(5);
    assert_eq!(up, TextPosition::new(5, TextAffinity::Upstream));
    let down = TextPosition::downstream(5);
    assert_eq!(down.affinity, TextAffinity::Downstream);

    let sel_default = TextSelection::new(1, 3);
    assert_eq!(sel_default.affinity, TextAffinity::Downstream);
    assert_eq!(sel_default.extent_position(), TextPosition::downstream(3));

    let sel_up = TextSelection::collapsed_with_affinity(up);
    assert!(sel_up.is_collapsed());
    assert_eq!(sel_up.extent_position(), up);

    let sel_aff = TextSelection::with_affinity(2, 6, TextAffinity::Upstream);
    assert_eq!(sel_aff.extent_position(), TextPosition::upstream(6));
}

#[test]
fn utf16_word_navigation_and_ranges_across_scripts_and_emoji() {
    let s = "hello, 世界 😀!";
    assert_eq!(utf16_len(s), 13);

    assert_eq!(word_range_at_utf16(s, 2), TextRange::new(0, 5));
    assert_eq!(word_range_at_utf16(s, 5), TextRange::new(5, 6));
    assert_eq!(word_range_at_utf16(s, 7), TextRange::new(7, 9));
    assert_eq!(word_range_at_utf16(s, 10), TextRange::new(10, 12));
    assert_eq!(word_range_at_utf16(s, 11), TextRange::new(10, 12));
    assert_eq!(word_range_at_utf16("", 0), TextRange::collapsed(0));

    assert_eq!(next_word_utf16(s, 0), 5);
    assert_eq!(next_word_utf16(s, 6), 9);
    assert_eq!(next_word_utf16(s, 9), 12);
    assert_eq!(prev_word_utf16(s, 12), 10);
    assert_eq!(prev_word_utf16(s, 10), 7);
    assert_eq!(prev_word_utf16(s, 5), 0);
}

#[test]
fn single_line_sanitization_max_len_surrogate_safety_and_undo_redo() {
    let mut ctrl = TextEditingController::new(TextDocumentConfig {
        multiline: false,
        max_utf16_len: Some(4),
        ..TextDocumentConfig::default()
    });
    let fx = ctrl
        .apply_action(TextEditAction::InsertText("a\nb\r\n😀x".into()))
        .unwrap();
    assert!(fx.text_changed && fx.selection_changed && fx.sync_to_ime);
    assert_eq!(ctrl.value().text, "ab😀");
    assert_eq!(ctrl.value().selection, TextSelection::collapsed(4));

    // max_utf16_len = 3 must not split 2-unit emoji surrogate pair
    let mut ctrl3 = TextEditingController::new(TextDocumentConfig {
        max_utf16_len: Some(3),
        ..TextDocumentConfig::default()
    });
    ctrl3
        .apply_action(TextEditAction::InsertText("ab😀".into()))
        .unwrap();
    assert_eq!(ctrl3.value().text, "ab");
    assert_eq!(utf16_len(&ctrl3.value().text), 2);

    // Multiline editing, navigation, clipboard, obscure, and bounded undo/redo
    let mut ed = TextEditingController::new(TextDocumentConfig {
        multiline: true,
        max_undo_steps: 3,
        ..TextDocumentConfig::default()
    });
    ed.apply_action(TextEditAction::InsertText("hello world\nsecond line".into()))
        .unwrap();
    ed.apply_action(TextEditAction::MoveLineStart { select: false })
        .unwrap();
    assert_eq!(ed.value().selection, TextSelection::collapsed(12));
    ed.apply_action(TextEditAction::MoveLineEnd { select: true })
        .unwrap();
    assert_eq!(ed.value().selection, TextSelection::new(12, 23));

    let copy_fx = ed.apply_action(TextEditAction::Copy).unwrap();
    assert_eq!(copy_fx.clipboard_write.as_deref(), Some("second line"));

    ed.apply_action(TextEditAction::MoveLeft { select: false })
        .unwrap();
    assert_eq!(ed.value().selection, TextSelection::collapsed(12));
    ed.apply_action(TextEditAction::MoveWordRight { select: true })
        .unwrap();
    assert_eq!(ed.value().selection, TextSelection::new(12, 18));
    ed.apply_action(TextEditAction::MoveRight { select: false })
        .unwrap();
    assert_eq!(ed.value().selection, TextSelection::collapsed(18));

    ed.apply_action(TextEditAction::DeleteWordBackward).unwrap();
    assert_eq!(ed.value().text, "hello world\n line");
    ed.apply_action(TextEditAction::DeleteToLineEnd).unwrap();
    assert_eq!(ed.value().text, "hello world\n");
    ed.apply_action(TextEditAction::DeleteBackward).unwrap();
    assert_eq!(ed.value().text, "hello world");
    ed.apply_action(TextEditAction::DeleteToLineStart).unwrap();
    assert_eq!(ed.value().text, "");

    assert!(ed.can_undo());
    ed.apply_action(TextEditAction::Undo).unwrap();
    assert_eq!(ed.value().text, "hello world");
    ed.apply_action(TextEditAction::Undo).unwrap();
    assert_eq!(ed.value().text, "hello world\n");
    ed.apply_action(TextEditAction::Undo).unwrap();
    assert_eq!(ed.value().text, "hello world\n line");
    assert!(!ed.can_undo());

    assert!(ed.can_redo());
    ed.apply_action(TextEditAction::Redo).unwrap();
    assert_eq!(ed.value().text, "hello world\n");

    ed.apply_action(TextEditAction::SelectAll).unwrap();
    let cut_fx = ed.apply_action(TextEditAction::Cut).unwrap();
    assert_eq!(cut_fx.clipboard_write.as_deref(), Some("hello world\n"));
    assert_eq!(ed.value().text, "");
    ed.apply_action(TextEditAction::Paste("restored".into()))
        .unwrap();
    assert_eq!(ed.value().text, "restored");

    // Obscure blocks Copy & Cut without mutating
    let mut pw = TextEditingController::new(TextDocumentConfig {
        obscure: true,
        ..TextDocumentConfig::default()
    });
    pw.set_text("secret");
    pw.apply_action(TextEditAction::SelectAll).unwrap();
    assert_eq!(
        pw.apply_action(TextEditAction::Copy).unwrap().clipboard_write,
        None
    );
    assert_eq!(
        pw.apply_action(TextEditAction::Cut).unwrap().clipboard_write,
        None
    );
    assert_eq!(pw.value().text, "secret");
}

#[test]
fn delta_diff_apply_surrogate_safety_and_ime_zero_echo() {
    // 1. Insertion delta
    let v0 = TextEditingValue::from_text_end("hi ");
    let v1 = TextEditingValue::from_text_end("hi 世界");
    let d_ins = TextEditingDelta::diff(&v0, &v1);
    assert_eq!(
        d_ins,
        TextEditingDelta::Insertion {
            old_text: "hi ".into(),
            text_inserted: "世界".into(),
            insertion_offset: 3,
            selection: TextSelection::collapsed(5),
            composing: None,
        }
    );
    let mut cur = v0.clone();
    d_ins.apply(&mut cur).unwrap();
    assert_eq!(cur, v1);

    // 2. Deletion delta
    let v2 = TextEditingValue {
        text: "hi 界".into(),
        selection: TextSelection::collapsed(3),
        composing: None,
    };
    let d_del = TextEditingDelta::diff(&v1, &v2);
    assert_eq!(
        d_del,
        TextEditingDelta::Deletion {
            old_text: "hi 世界".into(),
            text_deleted: "世".into(),
            deleted_range: TextRange::new(3, 4),
            selection: TextSelection::collapsed(3),
            composing: None,
        }
    );
    d_del.apply(&mut cur).unwrap();
    assert_eq!(cur, v2);

    // 3. Replacement delta across two 4-byte emojis sharing high surrogate 0xD83D (MUST NOT split!)
    let e0 = TextEditingValue::from_text_end("a😀b");
    let e1 = TextEditingValue::from_text_end("a😁b");
    let d_rep = TextEditingDelta::diff(&e0, &e1);
    assert_eq!(
        d_rep,
        TextEditingDelta::Replacement {
            old_text: "a😀b".into(),
            text_replaced: "😀".into(),
            replacement_text: "😁".into(),
            replaced_range: TextRange::new(1, 3),
            selection: TextSelection::collapsed(4),
            composing: None,
        }
    );
    let mut e_cur = e0.clone();
    d_rep.apply(&mut e_cur).unwrap();
    assert_eq!(e_cur, e1);

    // 4. NonTextUpdate delta
    let e2 = TextEditingValue {
        text: "a😁b".into(),
        selection: TextSelection::with_affinity(1, 3, TextAffinity::Upstream),
        composing: Some(TextRange::new(1, 3)),
    };
    let d_non = TextEditingDelta::diff(&e1, &e2);
    assert!(matches!(d_non, TextEditingDelta::NonTextUpdate { .. }));
    d_non.apply(&mut e_cur).unwrap();
    assert_eq!(e_cur, e2);

    // 5. Invalid delta leaves value untouched (atomic failure)
    let bad_delta = TextEditingDelta::Insertion {
        old_text: "a😁b".into(),
        text_inserted: "x".into(),
        insertion_offset: 2, // mid-surrogate!
        selection: TextSelection::collapsed(2),
        composing: None,
    };
    assert_eq!(
        bad_delta.apply(&mut e_cur),
        Err(TextInputError::InvalidUtf16Offset)
    );
    assert_eq!(e_cur, e2);

    // 6. Zero echo loop on clean IME updates + composing undo grouping
    let mut ctrl = TextEditingController::new(TextDocumentConfig {
        multiline: false,
        max_utf16_len: Some(10),
        ..TextDocumentConfig::default()
    });
    let set_fx = ctrl.set_text("hi ");
    assert!(set_fx.sync_to_ime);

    // Composing step 1: "hi n" (composing 3..4) -> sync_to_ime MUST be false!
    let c1 = ctrl
        .apply_ime_value(TextEditingValue {
            text: "hi n".into(),
            selection: TextSelection::collapsed(4),
            composing: Some(TextRange::new(3, 4)),
        })
        .unwrap();
    assert!(c1.text_changed && c1.composing_changed && !c1.sync_to_ime);

    // Composing step 2 via delta: "hi ni" (composing 3..5) -> sync_to_ime MUST be false!
    let c2_delta = TextEditingDelta::Insertion {
        old_text: "hi n".into(),
        text_inserted: "i".into(),
        insertion_offset: 4,
        selection: TextSelection::collapsed(5),
        composing: Some(TextRange::new(3, 5)),
    };
    let c2 = ctrl.apply_ime_delta(&c2_delta).unwrap();
    assert!(c2.text_changed && c2.composing_changed && !c2.sync_to_ime);

    // Commit "hi 你" (composing None) -> sync_to_ime MUST be false, pushes single undo to "hi "
    let commit_delta = TextEditingDelta::Replacement {
        old_text: "hi ni".into(),
        text_replaced: "ni".into(),
        replacement_text: "你".into(),
        replaced_range: TextRange::new(3, 5),
        selection: TextSelection::collapsed(4),
        composing: None,
    };
    let c3 = ctrl.apply_ime_delta(&commit_delta).unwrap();
    assert!(c3.text_changed && c3.composing_changed && !c3.sync_to_ime);
    assert_eq!(ctrl.value().text, "hi 你");
    assert!(ctrl.can_undo());

    // Undo rolls back directly to pre-composing "hi " and sets sync_to_ime = true
    let undo_fx = ctrl.apply_action(TextEditAction::Undo).unwrap();
    assert!(undo_fx.text_changed && undo_fx.sync_to_ime);
    assert_eq!(ctrl.value().text, "hi ");

    // Config sanitization during apply_ime_value (newline stripped & truncated) sets sync_to_ime = true
    let san_fx = ctrl
        .apply_ime_value(TextEditingValue {
            text: "12345\n67890😀".into(),
            selection: TextSelection::collapsed(13),
            composing: None,
        })
        .unwrap();
    assert!(san_fx.text_changed && san_fx.sync_to_ime);
    assert_eq!(ctrl.value().text, "1234567890");
    assert_eq!(ctrl.value().selection, TextSelection::collapsed(10));
}

#[test]
fn read_only_selectable_text_mode_allows_selection_and_rejects_mutations() {
    let mut ro = TextEditingController::new(TextDocumentConfig {
        read_only: true,
        ..TextDocumentConfig::default()
    });
    let init_fx = ro.set_text("alpha beta gamma");
    assert!(init_fx.text_changed && !init_fx.sync_to_ime);

    // select_position + extend
    let sp1 = ro.select_position(TextPosition::upstream(6), false);
    assert!(sp1.selection_changed && !sp1.sync_to_ime);
    assert_eq!(
        ro.value().selection,
        TextSelection::collapsed_with_affinity(TextPosition::upstream(6))
    );
    let sp2 = ro.select_position(TextPosition::downstream(10), true);
    assert!(sp2.selection_changed && !sp2.sync_to_ime);
    assert_eq!(ro.value().selection, TextSelection::new(6, 10));

    // Copy succeeds in read-only mode
    let cp = ro.apply_action(TextEditAction::Copy).unwrap();
    assert_eq!(cp.clipboard_write.as_deref(), Some("beta"));

    // select_word, word drag, handle drag crossover, SelectAll, CollapseSelection all succeed
    let sw = ro.select_word(TextRange::new(0, 5));
    assert!(sw.selection_changed && !sw.sync_to_ime);
    assert_eq!(ro.value().selection, TextSelection::new(0, 5));

    ro.begin_word_selection_drag(TextRange::new(6, 10));
    let wd = ro.update_selection_drag(TextPosition::downstream(13), None);
    assert!(wd.selection_changed && !wd.sync_to_ime);
    assert_eq!(ro.value().selection, TextSelection::new(6, 16));
    ro.end_selection_drag();

    ro.begin_handle_drag(SelectionHandle::Start);
    let hd = ro.update_handle_drag(TextPosition::downstream(2));
    assert!(hd.selection_changed && !hd.sync_to_ime);
    assert_eq!(ro.value().selection.start(), 2);
    assert_eq!(ro.value().selection.end(), 16);
    let he = ro.end_handle_drag();
    assert!(he.selection_changed && !he.sync_to_ime);
    assert_eq!(ro.value().selection, TextSelection::new(2, 16));

    let sa = ro.apply_action(TextEditAction::SelectAll).unwrap();
    assert!(sa.selection_changed && !sa.sync_to_ime);
    assert_eq!(ro.value().selection, TextSelection::new(0, 16));

    let col = ro
        .apply_action(TextEditAction::CollapseSelection { to_end: false })
        .unwrap();
    assert!(col.selection_changed && !col.sync_to_ime);
    assert_eq!(ro.value().selection, TextSelection::collapsed(0));

    // All mutating actions & IME updates MUST return ReadOnly
    ro.apply_action(TextEditAction::SelectAll).unwrap();
    assert_eq!(
        ro.apply_action(TextEditAction::InsertText("x".into())),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::Paste("x".into())),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::Cut),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::DeleteBackward),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::DeleteForward),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::DeleteWordBackward),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::Undo),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_action(TextEditAction::Redo),
        Err(TextInputError::ReadOnly)
    );
    assert_eq!(
        ro.apply_ime_value(TextEditingValue::from_text_end("hack")),
        Err(TextInputError::ReadOnly)
    );
    let delta = TextEditingDelta::Insertion {
        old_text: "alpha beta gamma".into(),
        text_inserted: "!".into(),
        insertion_offset: 16,
        selection: TextSelection::collapsed(17),
        composing: None,
    };
    assert_eq!(ro.apply_ime_delta(&delta), Err(TextInputError::ReadOnly));
    assert_eq!(ro.value().text, "alpha beta gamma");
}

#[test]
fn handle_crossover_word_drag_and_viewport_scroll_helpers() {
    let mut ctrl = TextEditingController::default();
    ctrl.set_text("alpha beta gamma");

    // 1. Character-granularity selection drag forward & backward
    ctrl.begin_selection_drag(TextPosition::downstream(6));
    let mv_fwd = ctrl.update_selection_drag(TextPosition::downstream(10), None);
    assert!(mv_fwd.selection_changed && mv_fwd.sync_to_ime);
    assert_eq!(ctrl.value().selection, TextSelection::new(6, 10));
    let mv_bwd = ctrl.update_selection_drag(TextPosition::upstream(2), None);
    assert!(mv_bwd.selection_changed);
    assert_eq!(
        ctrl.value().selection,
        TextSelection::with_affinity(6, 2, TextAffinity::Upstream)
    );
    ctrl.end_selection_drag();

    // 2. Flutter double-tap-drag word-granularity selection across anchor word "beta" (6..10)
    ctrl.begin_word_selection_drag(TextRange::new(6, 10));
    assert_eq!(ctrl.value().selection, TextSelection::new(6, 10));
    // Drag forward into "gamma" (11..16)
    ctrl.update_selection_drag(TextPosition::downstream(13), None);
    assert_eq!(ctrl.value().selection, TextSelection::new(6, 16));
    // Drag backward across anchor into "alpha" (0..5)
    ctrl.update_selection_drag(TextPosition::downstream(2), None);
    assert_eq!(ctrl.value().selection, TextSelection::new(10, 0));
    assert_eq!(ctrl.value().selection.start(), 0);
    assert_eq!(ctrl.value().selection.end(), 10);
    // Drag back onto anchor word "beta" (6..10)
    ctrl.update_selection_drag(TextPosition::downstream(8), Some(TextRange::new(6, 10)));
    assert_eq!(ctrl.value().selection, TextSelection::new(6, 10));
    ctrl.end_selection_drag();

    // 3. Handle crossover: Start dragged past End (10) to 15, then End dragged past Start (10) to 3
    ctrl.begin_handle_drag(SelectionHandle::Start);
    let c1 = ctrl.update_handle_drag(TextPosition::downstream(15));
    assert!(c1.selection_changed && c1.sync_to_ime);
    assert_eq!(ctrl.value().selection, TextSelection::new(10, 15));
    ctrl.end_handle_drag();
    assert_eq!(ctrl.value().selection, TextSelection::new(10, 15));

    ctrl.begin_handle_drag(SelectionHandle::End);
    let c2 = ctrl.update_handle_drag(TextPosition::downstream(3));
    assert!(c2.selection_changed);
    assert!(ctrl.value().selection.is_reversed());
    assert_eq!(ctrl.value().selection.start(), 3);
    assert_eq!(ctrl.value().selection.end(), 10);
    // end_handle_drag normalizes base <= extent
    let norm = ctrl.end_handle_drag();
    assert!(norm.selection_changed);
    assert_eq!(ctrl.value().selection, TextSelection::new(3, 10));

    // Caret handle drag moves collapsed caret
    ctrl.begin_handle_drag(SelectionHandle::Caret);
    ctrl.update_handle_drag(TextPosition::upstream(8));
    ctrl.end_handle_drag();
    assert_eq!(
        ctrl.value().selection,
        TextSelection::collapsed_with_affinity(TextPosition::upstream(8))
    );

    // 4. Horizontal viewport scroll clamping, panning, and edge auto-scroll
    let (changed, sx) = ctrl.clamp_viewport_scroll(100.0, 300.0, 150.0, 2.0);
    assert!(changed);
    assert!((sx - 56.0).abs() < 1e-3);
    let (changed2, sx2) = ctrl.clamp_viewport_scroll(100.0, 300.0, 150.0, 2.0);
    assert!(!changed2);
    assert!((sx2 - 56.0).abs() < 1e-3);

    // Pan forward and clamp at max_scroll = 200.0
    let (p_ch, p_sx) = ctrl.pan_viewport_scroll(500.0, 100.0, 300.0);
    assert!(p_ch);
    assert!((p_sx - 200.0).abs() < 1e-3);
    // Pan backward and clamp at 0.0
    let (p_ch2, p_sx2) = ctrl.pan_viewport_scroll(-500.0, 100.0, 300.0);
    assert!(p_ch2);
    assert!(p_sx2.abs() < 1e-3);

    // Pure auto_scroll_velocity + step_auto_scroll
    assert_eq!(TextEditingController::auto_scroll_velocity(50.0, 200.0), 0.0);
    let vel_right = TextEditingController::auto_scroll_velocity(195.0, 200.0);
    assert!(vel_right > 0.0);
    let vel_left = TextEditingController::auto_scroll_velocity(5.0, 200.0);
    assert!(vel_left < 0.0);

    let (as_ch, as_sx) = ctrl.step_auto_scroll(0.25, vel_right, 200.0, 500.0);
    assert!(as_ch && as_sx > 0.0);
    assert!((ctrl.scroll_x() - as_sx).abs() < 1e-4);
}
