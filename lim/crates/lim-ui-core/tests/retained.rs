use lim_ui_core::{skia_safe as sk, *};

#[test]
fn retained_commands_survive_slot_removal_and_aborted_replay() {
    let mut e = UiEngine::new();
    let vp = ViewportId(1);
    let root = e
        .create_viewport(vp, sk::Size::new(8., 8.), 1., Default::default())
        .unwrap();
    e.set_style(
        root,
        taffy::Style {
            size: taffy::Size {
                width: taffy::prelude::length(8.),
                height: taffy::prelude::length(8.),
            },
            ..Default::default()
        },
    )
    .unwrap();
    let alpha = e.create_slot(1f32);
    let fill = VisualSpec {
        layer: Some(SaveLayerSpec {
            opacity: Prop::Slot(alpha),
            ..Default::default()
        }),
        content: vec![DrawOp::Shape {
            geometry: None,
            paint: Reactive::Static(sk::Paint::new(sk::Color4f::new(1., 0., 0., 1.), None)),
            bounds: BoundsPolicy::Auto,
        }],
        ..Default::default()
    };
    e.set_visual(root, fill).unwrap();
    let paint = |e: &mut UiEngine, commit: bool| {
        let mut s = sk::surfaces::raster_n32_premul((8, 8)).unwrap();
        let f = e.prepare_frame(vp).unwrap();
        f.replay_frame(
            s.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(sk::Color::BLUE.into()),
            },
        )
        .unwrap();
        if commit {
            f.commit_frame();
        } else {
            f.abort_frame();
        }
        s.peek_pixels().unwrap().get_color((4, 4))
    };
    assert_eq!(paint(&mut e, true), sk::Color::RED);
    e.retain_frame(vp).unwrap();
    e.set_slot(alpha, 0.).unwrap();
    e.set_visual(root, Default::default()).unwrap();
    e.destroy_slot(alpha).unwrap();
    e.select_retained_frame(vp, true).unwrap();
    assert_eq!(paint(&mut e, false), sk::Color::RED);
    assert_eq!(e.committed_frames(vp).unwrap(), 1);
    assert_eq!(paint(&mut e, true), sk::Color::RED);
    e.retain_frame(vp).unwrap();
    e.select_retained_frame(vp, true).unwrap();
    assert_eq!(paint(&mut e, true), sk::Color::RED);
    assert_eq!(paint(&mut e, true), sk::Color::BLUE);
    assert_eq!(e.committed_frames(vp).unwrap(), 4);
    assert_eq!(e.slot_count(), 0);
}
