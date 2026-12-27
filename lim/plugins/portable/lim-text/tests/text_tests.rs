#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_text::textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextStyle};
use lim_text::{
    ParagraphCustomLayout, ParagraphLayout, TextAffinity, TextError, TextPosition,
    reactive_picture, sync_revision_slot,
};
use lim_ui_core::taffy::{self, Dimension, Style};
use lim_ui_core::{
    Background, BoundsPolicy, DrawOp, RepaintRegion, ReplayRequest, UiEngine, ViewportId,
    VisualSpec,
};
use skia_safe as sk;

fn system_font_collection() -> FontCollection {
    let mut collection = FontCollection::new();
    collection.set_default_font_manager(sk::FontMgr::new(), None);
    collection
}

fn build_paragraph(text: &str, font_size: f32, color: sk::Color) -> lim_text::textlayout::Paragraph {
    let fonts = system_font_collection();
    let p_style = ParagraphStyle::new();
    let mut builder = ParagraphBuilder::new(&p_style, fonts);
    let mut t_style = TextStyle::new();
    t_style.set_font_size(font_size);
    let mut paint = sk::Paint::default();
    paint.set_color(color);
    paint.set_anti_alias(true);
    t_style.set_foreground_paint(&paint);
    builder.push_style(&t_style);
    builder.add_text(text);
    builder.build()
}

fn render_viewport_pixels(engine: &mut UiEngine, vp: ViewportId, w: i32, h: i32) -> Vec<u8> {
    let mut surface = sk::surfaces::raster_n32_premul((w, h)).expect("raster surface");
    let prepared = engine.prepare_frame(vp).expect("prepare_frame");
    prepared
        .replay_frame(
            surface.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(sk::Color4f::new(1.0, 1.0, 1.0, 1.0)),
            },
        )
        .expect("replay_frame");
    prepared.commit_frame();

    let img = surface.image_snapshot();
    let info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        sk::ColorSpace::new_srgb(),
    );
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    assert!(img.read_pixels(
        &info,
        &mut pixels,
        (w * 4) as usize,
        (0, 0),
        sk::image::CachingHint::Disallow,
    ));
    pixels
}

#[test]
fn cjk_and_latin_measurement_wrapping_and_picture_caching() {
    let para = build_paragraph(
        "Hello LIM 引擎 — 跨端原生排版与混合 CJK/Latin 文本折行测试!",
        20.0,
        sk::Color::BLACK,
    );
    let mut layout = ParagraphLayout::new(para);
    assert_eq!(layout.revision(), 1);
    assert_eq!(layout.committed_width(), None);

    // Reject invalid widths explicitly.
    assert!(matches!(layout.measure(-1.0), Err(TextError::InvalidWidth(_))));
    assert!(matches!(
        layout.measure(f32::NAN),
        Err(TextError::InvalidWidth(_))
    ));
    assert!(matches!(
        layout.measure(f32::INFINITY),
        Err(TextError::InvalidWidth(_))
    ));

    let wide = layout.measure(1000.0).expect("wide measure");
    let narrow = layout.measure(120.0).expect("narrow measure");
    assert!(wide.width > 0.0 && wide.height > 0.0);
    assert!(wide.max_intrinsic_width >= wide.min_intrinsic_width);
    assert!(wide.alphabetic_baseline > 0.0);
    assert!(wide.line_count >= 1);
    assert!(
        narrow.line_count > wide.line_count && narrow.height > wide.height,
        "narrow width must wrap mixed CJK+Latin text into more lines (wide={wide:?}, narrow={narrow:?})"
    );
    // Speculative measure must NOT set committed_width.
    assert_eq!(layout.committed_width(), None);

    // layout_and_record commits width and caches Picture per (revision, width).
    let pic1 = layout.layout_and_record(240.0).expect("record 1");
    let pic2 = layout.layout_and_record(240.0).expect("record 2 cached");
    assert_eq!(pic1.unique_id(), pic2.unique_id(), "same (rev, width) must hit Picture cache");
    assert_eq!(layout.committed_width(), Some(240.0));

    // Different width produces a distinct Picture.
    let pic3 = layout.layout_and_record(120.0).expect("record 3 narrow");
    assert_ne!(pic1.unique_id(), pic3.unique_id());
    assert_eq!(layout.committed_width(), Some(120.0));

    // Replace paragraph increments revision and invalidates cached Picture even at same width.
    layout.replace_paragraph(build_paragraph("Updated text 内容已更新", 20.0, sk::Color::BLUE));
    assert_eq!(layout.revision(), 2);
    assert_eq!(layout.committed_width(), None);
    let pic4 = layout.layout_and_record(120.0).expect("record 4 after replace");
    assert_ne!(pic3.unique_id(), pic4.unique_id());
}

#[test]
fn compute_size_probe_never_corrupts_committed_draw_layout() {
    let para = build_paragraph(
        "Speculative ComputeSize probes must never overwrite committed PerformLayout width.",
        18.0,
        sk::Color::BLACK,
    );
    let mut layout = ParagraphLayout::new(para);

    // Commit at 300px and capture committed paragraph state.
    let committed_pic = layout.layout_and_record(300.0).expect("commit 300px");
    assert_eq!(layout.committed_width(), Some(300.0));
    assert_eq!(layout.paragraph().max_width(), 300.0);
    let committed_lines = layout.paragraph().line_number();

    // Run multiple speculative probes at very narrow & very wide widths.
    let narrow_probe = layout.measure(60.0).expect("narrow probe");
    assert!(narrow_probe.line_count > committed_lines);
    assert_eq!(
        layout.committed_width(),
        Some(300.0),
        "committed_width must remain unchanged after speculative measure"
    );
    assert_eq!(
        layout.paragraph().max_width(),
        300.0,
        "underlying SkParagraph must be restored to committed width after measure"
    );
    assert_eq!(layout.paragraph().line_number(), committed_lines);

    // Cached picture for committed width must still be valid & identical.
    let pic_after_probe = layout.layout_and_record(300.0).expect("cached picture");
    assert_eq!(committed_pic.unique_id(), pic_after_probe.unique_id());
}

#[test]
fn taffy_custom_layout_compute_size_isolation_and_same_size_revision_invalidation() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root_style = Style {
        display: taffy::Display::Flex,
        size: taffy::Size {
            width: Dimension::length(320.0),
            height: Dimension::length(120.0),
        },
        ..Default::default()
    };
    let root = engine
        .create_viewport(vp, sk::Size::new(320.0, 120.0), 1.0, root_style)
        .expect("viewport");

    // Fixed-size box so editing text from "AAAA" -> "WWWW" keeps SelfSize identical (200x60)!
    let text_style = Style {
        size: taffy::Size {
            width: Dimension::length(200.0),
            height: Dimension::length(60.0),
        },
        ..Default::default()
    };
    let text_node = engine
        .create_node(vp, text_style, VisualSpec::default())
        .expect("text node");
    engine.append_child(root, text_node).expect("append");

    let layout = Rc::new(RefCell::new(ParagraphLayout::new(build_paragraph(
        "AAAA 初始",
        24.0,
        sk::Color::BLACK,
    ))));
    let rev_slot = engine.create_slot::<f32>(layout.borrow().revision() as f32);

    engine
        .set_custom_layout(
            text_node,
            Some(Box::new(ParagraphCustomLayout::new(Rc::clone(&layout)))),
        )
        .expect("set_custom_layout");

    engine
        .set_visual(
            text_node,
            VisualSpec {
                content: vec![DrawOp::Picture {
                    picture: reactive_picture(Rc::clone(&layout), Some(rev_slot)),
                    matrix: None,
                    paint: None,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .expect("set_visual");

    let pixels_before = render_viewport_pixels(&mut engine, vp, 320, 120);
    assert_eq!(layout.borrow().committed_width(), Some(200.0));
    assert!(
        pixels_before.chunks_exact(4).any(|px| px[0] < 200 || px[1] < 200 || px[2] < 200),
        "rendered text must produce non-white glyph pixels"
    );

    // Mutate text content while keeping node dimensions IDENTICAL (200x60), then bump revision slot.
    layout
        .borrow_mut()
        .replace_paragraph(build_paragraph("WWWW 更新", 24.0, sk::Color::RED));
    assert!(sync_revision_slot(&mut engine, rev_slot, &layout.borrow()).unwrap());
    engine.invalidate_node_layout(text_node).expect("invalidate layout");

    let pixels_after = render_viewport_pixels(&mut engine, vp, 320, 120);
    assert_ne!(
        pixels_before, pixels_after,
        "same-size text edit with revision slot must invalidate cached Picture and repaint"
    );
    assert!(
        pixels_after.chunks_exact(4).any(|px| px[0] > 180 && px[1] < 80 && px[2] < 80),
        "updated red text must render red glyph pixels"
    );
}

#[test]
fn taffy_flex_auto_sizing_with_cjk_latin_paragraph() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(2);
    let root_style = Style {
        display: taffy::Display::Flex,
        flex_direction: taffy::FlexDirection::Column,
        size: taffy::Size {
            width: Dimension::length(160.0),
            height: Dimension::length(300.0),
        },
        ..Default::default()
    };
    let root = engine
        .create_viewport(vp, sk::Size::new(160.0, 300.0), 1.0, root_style)
        .expect("viewport");

    let text_node = engine
        .create_node(vp, Style::default(), VisualSpec::default())
        .expect("text node");
    engine.append_child(root, text_node).expect("append");

    let layout = Rc::new(RefCell::new(ParagraphLayout::new(build_paragraph(
        "LIM Engine 跨端排版 Flex 自动换行与测量测试",
        18.0,
        sk::Color::BLACK,
    ))));
    engine
        .set_custom_layout(
            text_node,
            Some(Box::new(ParagraphCustomLayout::new(Rc::clone(&layout)))),
        )
        .expect("set_custom_layout");

    let prepared = engine.prepare_frame(vp).expect("prepare");
    prepared.commit_frame();

    let node_layout = engine.layout(text_node).expect("layout");
    assert!(node_layout.size.width > 0.0 && node_layout.size.width <= 160.0);
    assert!(node_layout.size.height > 20.0, "multi-line CJK+Latin text should wrap vertically");
    assert_eq!(layout.borrow().committed_width(), Some(node_layout.size.width));
}

#[test]
fn geometry_queries_ascii_cjk_emoji_and_utf16_indexing() {
    // 1. Mixed ASCII + CJK + 4-byte Emoji ("A棱😀B"):
    // UTF-8 len = 9 bytes; UTF-16 len = 5 code units:
    // 'A' = [0,1), '棱' = [1,2), '😀' = [2,4), 'B' = [4,5).
    let mixed = "A棱😀B";
    let mut mixed_layout = ParagraphLayout::new(build_paragraph(mixed, 24.0, sk::Color::BLACK));
    // Lazy layout on geometry query must NOT set committed_width.
    let c0 = mixed_layout.caret_rect_utf16(mixed, 0);
    assert_eq!(mixed_layout.committed_width(), None);

    let c1 = mixed_layout.caret_rect_utf16(mixed, 1);
    let c2 = mixed_layout.caret_rect_utf16(mixed, 2);
    // Mid-surrogate offset 3 must clamp cleanly to offset 2 without splitting '😀'.
    let c3_clamped = mixed_layout.caret_rect_utf16(mixed, 3);
    let c4 = mixed_layout.caret_rect_utf16(mixed, 4);
    let c5 = mixed_layout.caret_rect_utf16(mixed, 5);

    assert_eq!(c2, c3_clamped, "mid-surrogate offset 3 must snap to boundary 2");
    for c in [c0, c1, c2, c4, c5] {
        assert_eq!(c[2], 2.0, "caret width must be 2.0");
        assert!(c[3] > 0.0, "caret height must be > 0");
    }
    assert!(
        c0[0] < c1[0] && c1[0] < c2[0] && c2[0] < c4[0] && c4[0] < c5[0],
        "caret X must strictly increase across A -> 棱 -> 😀 -> B: {:?}",
        [c0[0], c1[0], c2[0], c4[0], c5[0]]
    );

    let total_w = mixed_layout.content_width();
    assert!(total_w >= c5[0] - 1.0 && total_w > 0.0);

    // Sweep x across the line and verify hit_test_utf16 is monotonic and never returns 3 (mid-surrogate).
    let mut prev_hit = 0u32;
    let steps = 40;
    for i in 0..=steps {
        let x = -5.0 + (total_w + 15.0) * (i as f32 / steps as f32);
        let hit = mixed_layout.hit_test_utf16(mixed, x, c0[1] + c0[3] * 0.5);
        assert!(hit <= 5, "hit_test_utf16 must stay within UTF-16 len 5, got {hit}");
        assert_ne!(hit, 3, "hit_test_utf16 must never split emoji surrogate pair");
        assert!(
            hit >= prev_hit,
            "hit_test_utf16 must be monotonic as x sweeps right: prev={prev_hit}, hit={hit} at x={x}"
        );
        prev_hit = hit;
    }
    assert_eq!(
        mixed_layout.hit_test_utf16(mixed, -10.0, 5.0),
        0,
        "left of line must hit offset 0"
    );
    assert_eq!(
        mixed_layout.hit_test_utf16(mixed, total_w + 100.0, 5.0),
        5,
        "right of line must hit UTF-16 end 5 (not UTF-8 len 9)"
    );

    // Selection rects for emoji [2, 4) and reversed [4, 1) must be valid with right > left.
    let emoji_rects = mixed_layout.selection_rects_utf16(mixed, 2, 4);
    assert!(!emoji_rects.is_empty());
    assert!(emoji_rects[0][2] > emoji_rects[0][0]);
    assert!(emoji_rects[0][3] > emoji_rects[0][1]);

    let rev_rects = mixed_layout.selection_rects_utf16(mixed, 4, 1);
    let fwd_rects = mixed_layout.selection_rects_utf16(mixed, 1, 4);
    assert_eq!(rev_rects, fwd_rects, "selection_rects_utf16 must order reversed ranges");
    assert!(mixed_layout.selection_rects_utf16(mixed, 2, 2).is_empty());

    // 2. ASCII ("Limestone Stairwell"): word boundaries, caret, selection, monotonic hit test.
    let ascii = "Limestone Stairwell";
    let mut ascii_layout = ParagraphLayout::new(build_paragraph(ascii, 20.0, sk::Color::BLACK));
    ascii_layout.commit_layout(800.0).expect("commit ascii");
    assert_eq!(ascii_layout.word_boundary_utf16(ascii, 2), [0, 9]); // 'm' in "Limestone"
    assert_eq!(ascii_layout.word_boundary_utf16(ascii, 15), [10, 19]); // 'w' in "Stairwell"
    let ascii_w = ascii_layout.content_width();
    assert!(ascii_w > 0.0);
    assert_eq!(ascii_layout.hit_test_utf16(ascii, -2.0, 5.0), 0);
    assert_eq!(ascii_layout.hit_test_utf16(ascii, ascii_w + 50.0, 5.0), 19);

    let sel_word = ascii_layout.selection_rects_utf16(ascii, 0, 9);
    assert_eq!(sel_word.len(), 1);
    assert!(sel_word[0][2] > sel_word[0][0]);

    // 3. CJK ("镜鉴棱镜"): monotonic caret & hit test, non-empty word boundary & selection rects.
    let cjk = "镜鉴棱镜";
    let mut cjk_layout = ParagraphLayout::new(build_paragraph(cjk, 22.0, sk::Color::BLACK));
    let mut prev_x = -1.0f32;
    for off in 0..=4 {
        let r = cjk_layout.caret_rect_utf16(cjk, off);
        assert!(r[0] > prev_x, "CJK caret X must strictly increase at offset {off}: {r:?}");
        prev_x = r[0];
    }
    let cjk_w = cjk_layout.content_width();
    let mut prev_cjk_hit = 0u32;
    for i in 0..=20 {
        let x = (cjk_w + 10.0) * (i as f32 / 20.0);
        let h = cjk_layout.hit_test_utf16(cjk, x, 10.0);
        assert!(h <= 4 && h >= prev_cjk_hit);
        prev_cjk_hit = h;
    }
    assert_eq!(cjk_layout.hit_test_utf16(cjk, cjk_w + 50.0, 10.0), 4);
    let cjk_wb = cjk_layout.word_boundary_utf16(cjk, 1);
    assert!(cjk_wb[0] < cjk_wb[1] && cjk_wb[1] <= 4, "CJK word boundary must be non-empty: {cjk_wb:?}");
    let cjk_sel = cjk_layout.selection_rects_utf16(cjk, 1, 3);
    assert!(!cjk_sel.is_empty() && cjk_sel[0][2] > cjk_sel[0][0]);

    // 4. Empty string & whitespace fallback.
    let mut empty_layout = ParagraphLayout::new(build_paragraph("", 20.0, sk::Color::BLACK));
    let empty_caret = empty_layout.caret_rect_utf16("", 0);
    assert_eq!(empty_caret[0], 0.0);
    assert_eq!(empty_caret[1], 0.0);
    assert_eq!(empty_caret[2], 2.0);
    assert!(empty_caret[3] >= 16.0);
    assert_eq!(empty_layout.hit_test_utf16("", 10.0, 5.0), 0);
    assert!(empty_layout.selection_rects_utf16("", 0, 1).is_empty());
    assert_eq!(empty_layout.word_boundary_utf16("", 0), [0, 0]);

    let ws = "   ";
    let mut ws_layout = ParagraphLayout::new(build_paragraph(ws, 20.0, sk::Color::BLACK));
    let ws_wb = ws_layout.word_boundary_utf16(ws, 1);
    assert_eq!(ws_wb, [0, 3]);
}

#[test]
fn soft_wrap_affinity_caret_and_hit_test_position_and_selection_endpoints() {
    // 1. Multiline soft-wrap boundary: verify Upstream stays at end of line 0 while Downstream
    // sits at start of line 1.
    let wrapped = "Limestone Stairwell Architecture";
    let mut layout = ParagraphLayout::new(build_paragraph(wrapped, 20.0, sk::Color::BLACK));
    let metrics = layout.commit_layout(120.0).expect("commit narrow width");
    assert!(
        metrics.line_count >= 2,
        "expected soft wrap into >= 2 lines, got {metrics:?}"
    );

    let line0_caret = layout.caret_rect_for_position(wrapped, TextPosition::downstream(0));
    let line0_y = line0_caret[1];
    let total_u16 = wrapped.encode_utf16().count() as u32;

    // Locate the first UTF-16 boundary whose downstream caret starts on line 1.
    let wrap_offset = (1..total_u16)
        .find(|&off| {
            let r = layout.caret_rect_for_position(wrapped, TextPosition::downstream(off));
            r[1] > line0_y + 1.0
        })
        .expect("must find a soft-wrap boundary onto line 1");

    let upstream = layout.caret_rect_for_position(
        wrapped,
        TextPosition::new(wrap_offset, TextAffinity::Upstream),
    );
    let downstream = layout.caret_rect_for_position(
        wrapped,
        TextPosition::new(wrap_offset, TextAffinity::Downstream),
    );

    assert!(
        upstream[0] > 0.0 && (upstream[1] - line0_y).abs() < 1e-3,
        "Upstream caret at soft wrap must stay at end of line 0: upstream={upstream:?}, line0_y={line0_y}"
    );
    assert!(
        downstream[0].abs() < 2.0 && downstream[1] > line0_y,
        "Downstream caret at soft wrap must move to start of line 1: downstream={downstream:?}, line0_y={line0_y}"
    );
    assert_eq!(
        layout.caret_rect_utf16(wrapped, wrap_offset),
        downstream,
        "caret_rect_utf16 must delegate to Downstream affinity"
    );

    // Hit-testing far right of line 0 vs start of line 1 must preserve SkParagraph affinity.
    let hit_line0_end = layout.hit_test_position_utf16(wrapped, 500.0, line0_y + line0_caret[3] * 0.5);
    let hit_line1_start =
        layout.hit_test_position_utf16(wrapped, 0.0, downstream[1] + downstream[3] * 0.5);
    assert_eq!(hit_line0_end.offset, wrap_offset);
    assert_eq!(hit_line0_end.affinity, TextAffinity::Upstream);
    assert_eq!(hit_line1_start.offset, wrap_offset);
    assert_eq!(hit_line1_start.affinity, TextAffinity::Downstream);
    assert_eq!(
        layout.hit_test_utf16(wrapped, 500.0, line0_y + line0_caret[3] * 0.5),
        hit_line0_end.offset
    );

    // Multiline selection_endpoints_utf16 spans from line 0 to line 1+.
    let (first_box, last_box) = layout
        .selection_endpoints_utf16(wrapped, 0, total_u16)
        .expect("non-empty multiline endpoints");
    assert!(first_box[2] > first_box[0] && first_box[3] > first_box[1]);
    assert!(last_box[2] > last_box[0] && last_box[3] > last_box[1]);
    assert!(
        last_box[1] > first_box[1],
        "multiline selection endpoints must span distinct visual lines: first={first_box:?}, last={last_box:?}"
    );
    assert_eq!(layout.selection_endpoints_utf16(wrapped, 3, 3), None);

    // 2. ASCII, CJK, and 4-byte emoji ("A棱😀B"): hit_test_position_utf16 & selection_endpoints_utf16.
    let mixed = "A棱😀B";
    let mut mixed_layout = ParagraphLayout::new(build_paragraph(mixed, 24.0, sk::Color::BLACK));
    let c0 = mixed_layout.caret_rect_utf16(mixed, 0);
    let total_w = mixed_layout.content_width();

    let hit_start = mixed_layout.hit_test_position_utf16(mixed, -5.0, c0[1] + c0[3] * 0.5);
    assert_eq!(hit_start.offset, 0);
    assert_eq!(hit_start.affinity, TextAffinity::Downstream);

    let hit_end = mixed_layout.hit_test_position_utf16(mixed, total_w + 50.0, c0[1] + c0[3] * 0.5);
    assert_eq!(hit_end.offset, 5);
    assert_eq!(hit_end.affinity, TextAffinity::Upstream);

    // Never split the surrogate pair of '😀' ([2, 4)) across a sweep.
    for i in 0..=20 {
        let x = (total_w + 10.0) * (i as f32 / 20.0);
        let pos = mixed_layout.hit_test_position_utf16(mixed, x, c0[1] + c0[3] * 0.5);
        assert!(pos.offset <= 5 && pos.offset != 3);
    }

    let (ep_first, ep_last) = mixed_layout
        .selection_endpoints_utf16(mixed, 2, 4)
        .expect("emoji selection endpoints");
    assert_eq!(ep_first, ep_last);
    assert!(ep_first[2] > ep_first[0] && ep_first[3] > ep_first[1]);
    assert_eq!(
        mixed_layout.selection_endpoints_utf16(mixed, 4, 1),
        mixed_layout.selection_endpoints_utf16(mixed, 1, 4)
    );
    assert_eq!(mixed_layout.selection_endpoints_utf16(mixed, 2, 2), None);

    // 3. CJK ("镜鉴棱镜") soft-wrap upstream vs downstream + endpoints.
    let cjk = "镜鉴棱镜光影";
    let mut cjk_layout = ParagraphLayout::new(build_paragraph(cjk, 22.0, sk::Color::BLACK));
    let cjk_metrics = cjk_layout.commit_layout(60.0).expect("commit narrow CJK");
    assert!(cjk_metrics.line_count >= 2);
    let cjk_l0 = cjk_layout.caret_rect_utf16(cjk, 0);
    let cjk_wrap = (1..6u32)
        .find(|&off| cjk_layout.caret_rect_utf16(cjk, off)[1] > cjk_l0[1] + 1.0)
        .expect("CJK soft-wrap boundary");
    let cjk_up = cjk_layout.caret_rect_for_position(cjk, TextPosition::new(cjk_wrap, TextAffinity::Upstream));
    let cjk_dn = cjk_layout.caret_rect_for_position(cjk, TextPosition::new(cjk_wrap, TextAffinity::Downstream));
    assert!(cjk_up[0] > 0.0 && (cjk_up[1] - cjk_l0[1]).abs() < 1e-3);
    assert!(cjk_dn[0].abs() < 2.0 && cjk_dn[1] > cjk_l0[1]);
    let (cjk_first, cjk_last) = cjk_layout
        .selection_endpoints_utf16(cjk, 0, 6)
        .expect("CJK multiline endpoints");
    assert!(cjk_last[1] > cjk_first[1]);
}

#[test]
fn multiline_wrapped_prose_selection_rects_and_endpoints() {
    let prose = "Limestone galleries reveal crisp typography across multiple wrapped prose lines when constrained to a narrow editorial column.";
    let mut layout = ParagraphLayout::new(build_paragraph(prose, 18.0, sk::Color::BLACK));
    let metrics = layout.commit_layout(160.0).expect("commit narrow prose");
    assert!(
        metrics.line_count >= 3,
        "expected wrapped prose to span >= 3 lines, got {metrics:?}"
    );

    let total_u16 = prose.encode_utf16().count() as u32;
    let start_u16 = 4;
    let end_u16 = total_u16 - 6;

    let rects = layout.selection_rects_utf16(prose, start_u16, end_u16);
    assert!(
        rects.len() >= 3,
        "multiline prose selection must return multiple line rects, got {}",
        rects.len()
    );
    for rect in &rects {
        assert!(
            rect[2] > rect[0] && rect[3] > rect[1],
            "each selection rect must have positive width and height: {rect:?}"
        );
    }
    let first_rect = rects.first().copied().expect("first line rect");
    let last_rect = rects.last().copied().expect("last line rect");
    assert!(
        last_rect[1] > first_rect[1],
        "last selection line must sit below first selection line: first={first_rect:?}, last={last_rect:?}"
    );

    let (top_start, bottom_end) = layout
        .selection_endpoints_utf16(prose, start_u16, end_u16)
        .expect("multiline selection endpoints");
    assert_eq!(top_start, first_rect);
    assert_eq!(bottom_end, last_rect);
    assert!(
        bottom_end[1] > top_start[1],
        "selection endpoints must have distinct top-line start and bottom-line end: start={top_start:?}, end={bottom_end:?}"
    );

    // Replacing paragraph AND probing measure(10_000.0) (e.g. updateParagraph during theme
    // switch while text is selected) MUST still restore the previous container wrap width for
    // geometry queries before the next Taffy layout pass.
    layout.replace_paragraph(build_paragraph(prose, 16.0, sk::Color::BLACK));
    layout.measure(10_000.0).expect("probe after replace");
    assert_eq!(layout.committed_width(), None);
    let rects_after_replace = layout.selection_rects_utf16(prose, start_u16, end_u16);
    // A smaller font can wrap differently. Compare with the replacement
    // paragraph laid out at the last committed width, not the old font.
    let mut expected = ParagraphLayout::new(build_paragraph(prose, 16.0, sk::Color::BLACK));
    expected.commit_layout(160.0).expect("commit replacement at the original width");
    assert_eq!(
        rects_after_replace,
        expected.selection_rects_utf16(prose, start_u16, end_u16),
        "a probe must not change the selection geometry at the previous width"
    );
    assert!(
        rects_after_replace.iter().all(|r| r[2] <= 245.0),
        "selection rects after replace_paragraph must stay wrapped within previous width: {rects_after_replace:?}"
    );
}
