use super::*;

pub(super) fn paused_stage(w: f32, h: f32, dpr: f32, mode: &str) -> Bench {
    let mut b = Bench::new();
    b.resize(w, h, dpr);
    b.app.set_coarse(w <= 750.);
    b.app.set_reduced_motion(true);
    w6_set_glass_mode(&mut b, mode);
    b.settled();
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    // Freeze the fixture clock before installing a deterministic paused frame.
    // Otherwise a decoder update between two draws at the same timestamp moves the thumb.
    b.app.player.stop();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Measured stage".into(),
        cover: String::new(),
        start_ms: 5_000,
    });
    b.app.media.frame = Some(w6_synthetic_video_frame(0x28, 0x5c, 0x8e));
    let status = &mut b.app.player.status;
    status.video_ready = true;
    status.paused = true;
    status.ended = false;
    status.loading = false;
    status.audio_only = false;
    status.position_ms = 5000;
    status.duration_ms = 20000;
    b.app.invalidate();
    b.draw();
    b
}

#[test]
fn pause_filled_double_bars() {
    for (w, h, dpr) in [(390., 844., 3.), (1138., 711., 1.), (390., 844., 2.25)] {
        let mut b = paused_stage(w, h, dpr, "liquid");
        let (_, r) = find_ts_clickable_by_label(&mut b, "继续播放").unwrap();
        let [sx, sy, sw, sh] = b.app.media.rect.unwrap();
        assert!(
            (r.center_x() - sx - sw / 2.).abs() < 0.001
                && (r.center_y() - sy - sh / 2.).abs() < 0.001,
            "tap={r:?}, stage={:?}",
            b.app.media.rect
        );
        let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
        let bars: Vec<_> = nodes
            .iter()
            .copied()
            .filter(|n| {
                b.engine.layout(*n).is_ok_and(|l| {
                    (l.size.width - r.width() * 0.09).abs() < 0.001
                        && (l.size.height - r.height() * 0.36).abs() < 0.001
                })
            })
            .collect();
        assert_eq!(bars.len(), 2);
        assert_eq!(parents[&bars[0]], parents[&bars[1]]);
        for (n, side) in bars.into_iter().zip([-1., 1.]) {
            let bar = b.app.scene.bounds(&mut b.engine, n).unwrap();
            assert!((bar.center_x() - r.center_x() - side * 0.1 * r.width()).abs() < 0.001);
            assert!((bar.center_y() - r.center_y()).abs() < 0.001);
        }
        let buf = b.host.read_presented_rgba().unwrap();
        let stride = (w * dpr).round() as usize;
        let center = 4 * ((r.center_y() * dpr) as usize * stride + (r.center_x() * dpr) as usize);
        assert_ne!(buf[center..center + 4], [242, 243, 245, 255]);
        let mut max_diff = [0u8; 4];
        let mut pixels = 0usize;
        for side in [-1., 1.] {
            for dy in -4..=4 {
                let x = ((r.center_x() + side * r.width() * 0.1) * dpr).floor() as usize;
                let y = ((r.center_y() + r.height() * dy as f32 * 0.025) * dpr).floor() as usize;
                let off = (y * stride + x) * 4;
                for (i, expected) in [242, 243, 245, 255].into_iter().enumerate() {
                    max_diff[i] = max_diff[i].max(buf[off + i].abs_diff(expected));
                }
                pixels += 1;
            }
        }
        eprintln!("RGBA solid bars {w}@{dpr} samples={pixels} max={max_diff:?}");
        assert_eq!(max_diff, [0; 4], "solid double bars must be opaque ink");
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn glass_circle_group_opacity() {
    let mut b = paused_stage(390., 844., 2.25, "liquid");
    let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
    let grouped = nodes.into_iter().any(|n| {
        let v = b.engine.visual(n).unwrap();
        v.layer.as_ref().is_some_and(|l| {
            l.backdrop.is_some() && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
        }) && v.clip == lim_ui_core::ClipScope::Content
            && v.content
                .iter()
                .filter(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. }))
                .count()
                == 2
            && parents.get(&n).is_some_and(|p| {
                b.engine.visual(*p).unwrap().clip == lim_ui_core::ClipScope::Children
            })
    });
    assert!(
        grouped,
        "tint and centered rim must share the same clipped backdrop layer"
    );
    b.app.teardown(&mut b.engine);
}

pub(super) fn assert_track_edges(b: &mut Bench, flight: [f32; 4], stride: usize, dpr: f32) {
    let (slider, bounds) = find_ts_clickable_by_label(b, "播放进度").unwrap();
    let y = bounds.center_y();
    let left = bounds.left;
    let right = flight[0] + flight[2] - (left - flight[0]);
    assert!(left >= flight[0] && right <= flight[0] + flight[2] && right > left);
    let rgba = b.host.read_presented_rgba().unwrap();
    let snap = b.engine.spatial_snapshot(VP).unwrap();
    let inside = |x| {
        snap.hit_test(sk::Point::new(x, y))
            .iter()
            .any(|hit| hit.node == slider)
    };
    let pixel = |x: f32| -> [u8; 4] {
        let index = (stride * (y * dpr) as usize + (x * dpr) as usize) * 4;
        rgba[index..index + 4].try_into().unwrap()
    };
    for (x, dir) in [(left, 1.), (right, -1.)] {
        assert!(
            inside(x + dir * 0.5) && !inside(x - dir * 0.5),
            "timeline hit edge x={x} y={y}, flight={flight:?}, box={bounds:?}"
        );
        let inner = pixel(x + dir * 3.);
        let outer = pixel(x - dir * 3.);
        assert!(
            inner[0] > outer[0] + 12
                && inner[1] > outer[1] + 12
                && inner[2] > outer[2] + 12
                && inner[3] == outer[3],
            "timeline rail edge x={x} y={y} inner={inner:?}, outer={outer:?} flight={flight:?}"
        );
    }
}

#[test]
fn live_options_follow_world_anchor_with_asymmetric_safe_area() {
    for (width, coarse) in [(600., false), (601., true), (1280., false)] {
        let mut b = Bench::new();
        b.resize(width, 800., 1.);
        b.app.set_safe_area(&mut b.engine, 37., 23., 25., 17.);
        b.app.set_reduced_motion(true);
        b.app.set_coarse(coarse);
        b.settled();
        b.app.navigate(
            &mut b.engine,
            Route::new("live", json!({"roomId":7734200})),
            true,
        );
        b.settled();
        b.app.stop_media();
        b.app.screen.edit().extra["room"]["liveStatus"] = json!(1);
        b.app.screen.edit().extra["room"]["isLive"] = json!(true);
        b.app.media.current = Some(Action::Live {
            room_id: 7734200,
            title: "Live".into(),
            cover: String::new(),
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x18, 0x32, 0x48));
        let st = &mut b.app.player.status;
        st.live = true;
        st.offline = false;
        st.video_ready = true;
        st.paused = false;
        st.lines = vec!["主线".into(), "备线".into()];
        st.line = 0;
        st.qualities = vec![10000, 400, 250, 150];
        st.quality = 10000;
        st.stream_info =
            json!({"qualityLabels":{"10000":"原画","400":"蓝光","250":"超清","150":"高清"}});
        b.app.media.visible = true;
        b.app.invalidate();
        b.draw();
        let stage = b.app.media.rect.unwrap();
        let (_, trigger) =
            find_ts_clickable_by_label(&mut b, "切换直播线路").expect("line trigger");
        let base = b.host.read_presented_rgba().unwrap();
        b.tap(trigger.center_x(), trigger.center_y());
        b.draw();
        let (_, first) = b
            .ts_clickable_nodes()
            .into_iter()
            .find(|(id, _)| {
                b.app
                    .scene
                    .script
                    .a11y_store()
                    .borrow()
                    .tree()
                    .get_node(*id)
                    .is_some_and(|sem| sem.label.as_deref() == Some("主线"))
            })
            .expect("first option");
        let (_, second) = find_ts_clickable_by_label(&mut b, "备线").expect("second option");
        assert_eq!(
            stage,
            b.app.media.rect.unwrap(),
            "selectors must not reserve a side panel"
        );
        let opened = b.host.read_presented_rgba().unwrap();
        let diff = w7_diff_rgba_region(
            &base,
            &opened,
            width as usize,
            800,
            [first.left, first.top, first.width(), first.height()],
            1.,
        );
        eprintln!(
            "RGBA live width={width} trigger={trigger:?} options={first:?} {second:?} changed>12={} max={}",
            diff.changed_pixels_gt12, diff.max_channel_diff
        );
        assert!(diff.changed_pixels_gt12 > 80);
        assert!(
            first.top >= 37.
                && first.left >= 17.
                && first.right <= width - 23.
                && second.bottom <= 775.
        );
        if width > 600. {
            let row = if coarse { 44. } else { 36. };
            let above = trigger.top - 8. - (row + 2.) * 3. - 8.;
            let panel_y = if above >= 45. {
                above
            } else {
                trigger.bottom + 8.
            };
            assert!(
                (first.top - panel_y - 5.).abs() <= 0.5,
                "expected panel y={panel_y}"
            );
            assert!((first.right + 5. - trigger.right).abs() <= 0.5);
            assert!((first.height() - row).abs() <= 0.5);
        } else {
            assert!(first.top > 400. && first.width() > 300.);
        }
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn viewer_zoom_survives_rebuild_and_inset_changes() {
    use lim_input::PointerPhase::{Down, Up};
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.app.set_safe_area(&mut b.engine, 42., 15., 27., 18.);
    b.app.images.clear_fixture_covers_for_test();
    b.settled();
    let url = "http://127.0.0.1:1/media/0123456789abcdef0123456789abcdef";
    b.app.images.insert_cached_for_test(
        url,
        crate::image_view::ImageTier::Original,
        w7_synthetic_split_portrait(240, 400, [200, 30, 30], [30, 200, 30]),
    );
    b.app.navigate(
        &mut b.engine,
        Route::new("image", json!({"url":url,"urls":[url],"index":0})),
        false,
    );
    b.settled();
    let stage = b
        .app
        .scene
        .script
        .gallery_surface()
        .borrow()
        .stage(&b.engine)
        .unwrap();
    assert!(
        stage.left >= 18. && stage.right <= 375. && stage.top >= 42. && stage.bottom <= 817.,
        "{stage:?}"
    );
    let mut events = lim_input::PointerNormalizer::new();
    let initial = b.host.read_presented_rgba().unwrap();
    for (ms, phase) in [(10, Down), (40, Up), (140, Down), (170, Up)] {
        b.touch(&mut events, ms * 1_000_000, 0, phase, [163., 405.]);
    }
    b.settled();
    let pose = b
        .app
        .scene
        .script
        .gallery_surface()
        .borrow()
        .pose(&b.engine)
        .unwrap();
    assert_eq!(pose[0], 2.);
    let zoomed = b.host.read_presented_rgba().unwrap();
    let roi = [stage.left, stage.top, stage.width(), stage.height()];
    let zoom = w7_diff_rgba_region(&initial, &zoomed, 390, 844, roi, 1.);
    assert!(zoom.changed_pixels_gt12 > 1000);
    for _ in 0..3 {
        b.app.invalidate();
        b.app.scan = true;
        b.draw();
        assert_eq!(
            pose,
            b.app
                .scene
                .script
                .gallery_surface()
                .borrow()
                .pose(&b.engine)
                .unwrap()
        );
        assert_eq!(
            stage,
            b.app
                .scene
                .script
                .gallery_surface()
                .borrow()
                .stage(&b.engine)
                .unwrap()
        );
        let redraw = b.host.read_presented_rgba().unwrap();
        let delta = w7_diff_rgba_region(&zoomed, &redraw, 390, 844, roi, 1.);
        eprintln!(
            "RGBA gallery zoom changed>12={} stable pixels={} max={}",
            zoom.changed_pixels_gt12, delta.total_pixels, delta.max_channel_diff
        );
        assert_eq!(delta.max_channel_diff, 0);
    }
    b.app.set_safe_area(&mut b.engine, 57., 28., 42., 31.);
    b.settled();
    assert_ne!(
        stage,
        b.app
            .scene
            .script
            .gallery_surface()
            .borrow()
            .stage(&b.engine)
            .unwrap()
    );
    assert_eq!(
        2.,
        b.app
            .scene
            .script
            .gallery_surface()
            .borrow()
            .pose(&b.engine)
            .unwrap()[0]
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn fullscreen_timeline_stays_round_at_native_cadence() {
    let dpr = 2.;
    let stride = 2560;
    let mut b = paused_stage(1280., 800., dpr, "blur");
    b.app.set_coarse(true);
    b.app.invalidate();
    b.settled();
    b.app.set_reduced_motion(false);
    let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
    for entering in [true, false] {
        let _f = crate::motion::Frame::at(t);
        b.app.set_fullscreen(entering);
        b.app.media.visible = true;
        b.draw_at(t);
        let (slider, _) = find_ts_clickable_by_label(&mut b, "播放进度").unwrap();
        let (nodes, _) = w6_collect_tree_with_parents(&b.engine, slider);
        let thumb = nodes
            .into_iter()
            .find(|id| {
                b.engine
                    .layout(*id)
                    .is_ok_and(|l| l.size.width == 12. && l.size.height == 12.)
                    && b.engine.visual(*id).is_ok_and(|v| v.layer.is_some())
            })
            .unwrap();
        let mut max = [0u8; 4];
        let mut seen = 0;
        let updates = b.app.scene.script.update_calls();
        let layouts = b.engine.viewport_stats(VP).unwrap().total_layout_passes;
        let mut widths = Vec::new();
        for i in 0..=18 {
            let frame = t + Duration::from_secs_f64(i as f64 / 120.);
            let pixels = w7_step_draw(&mut b, frame);
            let motion = b
                .app
                .animation
                .as_ref()
                .and_then(|a| a.motion.fullscreen_frame())
                .unwrap();
            let rect = b.app.scene.bounds(&mut b.engine, thumb).unwrap();
            assert!(
                (rect.width() - 12.).abs() < 0.001 && (rect.height() - 12.).abs() < 0.001,
                "thumb {rect:?}"
            );
            assert_track_edges(&mut b, motion.rect, stride, dpr);
            widths.push(motion.rect[2]);
            let cx = rect.center_x() * dpr;
            let cy = rect.center_y() * dpr;
            let radius = 6. * dpr;
            for y in (cy - radius - 2.) as usize..(cy + radius + 2.) as usize {
                for x in (cx - radius - 2.) as usize..(cx + radius + 2.) as usize {
                    let dist = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                    let offset = (y * stride + x) * 4;
                    let rgba = &pixels[offset..offset + 4];
                    if dist <= radius - 1. {
                        seen += 1;
                        for k in 0..4 {
                            max[k] = max[k].max(rgba[k].abs_diff(255));
                        }
                    } else if dist >= radius + 1. {
                        assert_ne!(rgba, [255; 4], "stretched thumb, {i}, {rect:?}, ({x},{y})");
                    }
                }
            }
        }
        eprintln!(
            "RGBA timeline enter={entering} widths={:?}..{:?} pixels={seen} max={max:?} updates={} layouts={}",
            widths.first(),
            widths.last(),
            b.app.scene.script.update_calls() - updates,
            b.engine.viewport_stats(VP).unwrap().total_layout_passes - layouts
        );
        assert!(seen > 1000 && (widths[0] - widths[18]).abs() > 50.);
        assert_eq!(max, [0; 4]);
        assert_eq!(updates, b.app.scene.script.update_calls());
        assert_eq!(
            layouts,
            b.engine.viewport_stats(VP).unwrap().total_layout_passes
        );
        t += Duration::from_millis(450);
        w7_step_draw(&mut b, t);
        t += Duration::from_millis(16);
    }
    b.app.teardown(&mut b.engine);
}

#[test]
fn fallback_circle_blends_the_poster_only_inside_the_badge() {
    let dpr = 3.;
    let stride = 1170;
    let mut b = paused_stage(390., 844., dpr, "liquid");
    b.app.media.poster = b.app.media.frame.take();
    b.app.player.status.video_ready = false;
    b.app.invalidate();
    b.draw();
    let (hit, rect) = find_ts_clickable_by_label(&mut b, "继续播放").unwrap();
    let (_, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
    let plate = b
        .engine
        .children(parents[&hit])
        .unwrap()
        .iter()
        .copied()
        .find(|n| {
            let visual = b.engine.visual(*n).unwrap();
            visual.content.len() == 2 && visual.layer.as_ref().is_some_and(|l| l.backdrop.is_none())
        })
        .expect("unfiltered fallback");
    let with = b.host.read_presented_rgba().unwrap();
    // Remove just the fallback paint. Its theme shadow, the foreground bars and the
    // underlying poster stay in both captures, in exactly the same spatial plan.
    b.engine
        .set_visual(plate, lim_ui_core::VisualSpec::default())
        .unwrap();
    b.host
        .draw_frame(&mut b.engine, b.app.background_color())
        .unwrap();
    let without = b.host.read_presented_rgba().unwrap();
    let mut max = [0u8; 4];
    let mut outside = 0;
    let mut samples = 0;
    for y in (rect.top * dpr - 4.) as usize..(rect.bottom * dpr + 4.) as usize {
        for x in (rect.left * dpr - 4.) as usize..(rect.right * dpr + 4.) as usize {
            let dx = x as f32 + 0.5 - rect.center_x() * dpr;
            let dy = y as f32 + 0.5 - rect.center_y() * dpr;
            let d = dx.hypot(dy) - rect.width() * 0.5 * dpr;
            let i = (y * stride + x) * 4;
            if d >= 1. {
                outside += 1;
                assert_eq!(
                    with[i..i + 4],
                    without[i..i + 4],
                    "escaped fallback at {x},{y}"
                );
            } else if dx.abs() < dpr && (d <= -dpr - 1. || (1. - dpr..=-1.).contains(&d)) {
                for (k, base) in [14., 15., 18., 255.].into_iter().enumerate() {
                    let fill = base * 0.42 + without[i + k] as f32 * 0.58;
                    let expected = if d > -dpr {
                        255. * 0.35 + fill * 0.65
                    } else {
                        fill
                    };
                    max[k] = max[k].max(with[i + k].abs_diff(expected.round() as u8));
                }
                samples += 1;
            }
        }
    }
    eprintln!(
        "RGBA fallback center + rim samples={samples} max={max:?} exterior={outside} changed=0"
    );
    assert!(samples > 500 && outside > 1000 && max.iter().all(|v| *v <= 2));
    b.app.teardown(&mut b.engine);
}
