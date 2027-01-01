//! Cache only static page layers at the destination resolution. The Signals timeline,
//! moving cover, clipping geometry and hit tree stay live at every frame.
//!
//! Offscreen surface allocation happens strictly inside `HostApp::on_gpu_import`
//! using `GpuImportContext`, and target page capture uses `Scene::capture_page_offscreen`
//! (`abort_frame()`) so the primary `FramePump` damage baseline is never corrupted.
use super::*;
use crate::script::Motion;
use lim_ui_core::NativeDraw;
use std::{cell::RefCell, rc::Rc};

// 32 MiB for the two temporary 32-bit layers, dropped at the end of the
// 320 ms flight. Larger displays use the normal layered LIM replay.
pub(super) const MAX_PIXELS: i64 = 4 * 1024 * 1024;

fn alloc_surface(
    direct_context: &mut Option<&mut sk::gpu::DirectContext>,
    info: &sk::ImageInfo,
) -> Option<sk::Surface> {
    let props = crate::surface_props();
    if let Some(ctx) = direct_context.as_deref_mut() {
        sk::gpu::surfaces::render_target(
            ctx,
            sk::gpu::Budgeted::Yes,
            info,
            None,
            None,
            Some(&props),
            None,
            None,
        )
    } else {
        sk::surfaces::raster(info, None, Some(&props))
    }
}

/// Only the outgoing picture is static during a paused return. Keep the
/// controls, incoming page and mini player in their original live layers.
pub(super) fn frozen_picture_with_context(
    mut direct_context: Option<&mut sk::gpu::DirectContext>,
    picture: &sk::Picture,
    physical_size: [u32; 2],
    dpr: f32,
) -> Option<sk::Image> {
    direct_context.as_ref()?;
    let w = i32::try_from(physical_size[0]).ok()?;
    let h = i32::try_from(physical_size[1]).ok()?;
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > MAX_PIXELS {
        return None;
    }
    let info = sk::ImageInfo::new_n32_premul((w, h), None);
    let mut surface = alloc_surface(&mut direct_context, &info)?;
    let c = surface.canvas();
    c.clear(sk::Color::TRANSPARENT);
    c.scale((dpr, dpr));
    c.draw_picture(picture, None, None);
    Some(surface.image_snapshot())
}

/// At most one shared copy of the already masked GPU texture. Only reuse it
/// for the same unmodified feed and anchor. Resizing or losing GPU context drops it.
pub(super) struct ReturnPage {
    pub page: std::rc::Weak<Page>,
    pub anchor: CoverAnchor,
    pub image: sk::Image,
    pub background: sk::Color,
}

/// Immutable per-frame payload rendered inside `UiEngine` via [`CompositeDraw`].
#[derive(Clone)]
pub(super) struct CompositeFrame {
    pub old: sk::Image,
    pub target: sk::Image,
    pub bg: sk::Color,
    pub dpr: f32,
    pub motion: Motion,
}

/// Deferred offscreen capture queued during `on_frame` and executed in `on_gpu_import`.
pub(super) struct PendingComposite {
    pub pic: sk::Picture,
    pub anchor: CoverAnchor,
    pub dpr: f32,
    pub bg: sk::Color,
    pub snapshot: Option<sk::Image>,
    pub physical_size: [u32; 2],
    pub motion: Motion,
    pub handle: CompositeDraw,
}

#[derive(Clone, Default)]
pub(super) struct CompositeDraw(pub(super) Rc<RefCell<Option<CompositeFrame>>>);

impl CompositeDraw {
    pub(super) fn set_frame(&self, frame: Option<CompositeFrame>) {
        *self.0.borrow_mut() = frame;
    }

    pub(super) fn update_motion(&self, motion: &Motion) -> bool {
        let mut guard = self.0.borrow_mut();
        if let Some(frame) = guard.as_mut() {
            frame.motion = motion.clone();
            true
        } else {
            false
        }
    }
}

impl NativeDraw for CompositeDraw {
    fn draw(&self, c: &sk::Canvas) {
        let guard = self.0.borrow();
        let Some(frame) = guard.as_ref() else {
            return;
        };
        let inv_dpr = 1. / frame.dpr.max(f32::EPSILON);
        // The snapshots are already at physical resolution; draw in logical space
        // under UiEngine's DPR transform so 1:1 device pixels are preserved.
        c.save();
        c.scale((inv_dpr, inv_dpr));
        c.draw_image(&frame.target, (0., 0.), None);
        c.restore();

        let Some([x, y, w, h]) = frame.motion.clip else {
            return;
        };
        let (old, bg) = weights(&frame.motion);
        c.save();
        c.clip_rect(Rect::from_xywh(x, y, w, h), sk::ClipOp::Intersect, false);
        if bg > 0. {
            let mut p = sk::Paint::default();
            p.set_color(frame.bg).set_alpha_f(bg);
            c.draw_paint(&p);
        }
        if old > 0. {
            let mut p = sk::Paint::default();
            p.set_alpha_f(old);
            c.save();
            c.scale((inv_dpr, inv_dpr));
            c.draw_image(&frame.old, (0., 0.), Some(&p));
            c.restore();
        }
        c.restore();
    }
}

pub(super) fn build_and_capture(
    pending: PendingComposite,
    mut direct_context: Option<&mut sk::gpu::DirectContext>,
    scene: &mut Scene,
    engine: &mut UiEngine,
) -> Result<bool> {
    let w = i32::try_from(pending.physical_size[0]).unwrap_or(0);
    let h = i32::try_from(pending.physical_size[1]).unwrap_or(0);
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > MAX_PIXELS {
        return Ok(false);
    }
    let info = sk::ImageInfo::new_n32_premul((w, h), None);
    let Some(mut target) = alloc_surface(&mut direct_context, &info) else {
        return Ok(false);
    };
    let gpu = direct_context.is_some();
    let old = if let Some(img) = pending
        .snapshot
        .filter(|i| gpu && i.dimensions() == info.dimensions())
    {
        img
    } else {
        let Some(mut previous) = alloc_surface(&mut direct_context, &info) else {
            return Ok(false);
        };
        let c = previous.canvas();
        c.clear(pending.bg);
        c.scale((pending.dpr, pending.dpr));
        c.draw_picture(&pending.pic, None, None);
        pending.anchor.erase(c, pending.bg, pending.dpr);
        previous.image_snapshot()
    };

    // Ensure composite draw payload is empty during capture so target captures the live scene.
    pending.handle.set_frame(None);
    scene.capture_page_offscreen(engine, target.canvas(), pending.bg)?;
    let frame = CompositeFrame {
        old,
        target: target.image_snapshot(),
        bg: pending.bg,
        dpr: pending.dpr,
        motion: pending.motion,
    };
    pending.handle.set_frame(Some(frame));
    Ok(true)
}

// Flatten the two nested source-over groups to the same three opaque
// contributions. Paint incoming, then background, then outgoing. Navigation
// chrome lives outside the clip, and the shared artwork is drawn last.
fn weights(m: &Motion) -> (f32, f32) {
    let (old, new) = if m.back {
        (
            m.outgoing_alpha * m.outgoing_frame_alpha,
            m.incoming_alpha * (1. - m.outgoing_frame_alpha),
        )
    } else {
        (
            m.outgoing_alpha * (1. - m.incoming_frame_alpha),
            m.incoming_alpha * m.incoming_frame_alpha,
        )
    };
    let old = old.clamp(0., 1.);
    (
        old,
        if old == 1. {
            0.
        } else {
            (1. - new / (1. - old)).clamp(0., 1.)
        },
    )
}

/// Retain a softened search backdrop (70% visible, 4 dp blur radius, or flat
/// themed veil in `tint` mode). Quality mode samples at device pixels.
pub(crate) fn soften_with_context(
    mut direct_context: Option<&mut sk::gpu::DirectContext>,
    source: &sk::Picture,
    w: f32,
    h: f32,
    bg: sk::Color,
    flat: bool,
    scale: f32,
) -> Option<sk::Picture> {
    let mut recorder = sk::PictureRecorder::new();
    let dest = recorder.begin_recording(Rect::from_wh(w, h), false);
    if flat {
        let mut base = sk::Paint::default();
        base.set_color(bg);
        dest.draw_rect(Rect::from_wh(w, h), &base);
        let mut paint = sk::Paint::default();
        paint.set_alpha(50);
        dest.draw_picture(source, None, Some(&paint));
    } else {
        let dim = (
            (w * scale).ceil().max(1.) as i32,
            (h * scale).ceil().max(1.) as i32,
        );
        let info = sk::ImageInfo::new_n32_premul(dim, None);
        let mut small = alloc_surface(&mut direct_context, &info)?;
        let c = small.canvas();
        c.clear(sk::Color::TRANSPARENT);
        c.scale((scale, scale));
        c.draw_picture(source, None, None);
        return soften_image_with_context(direct_context, small.image_snapshot(), bg, scale);
    }
    recorder.finish_recording_as_picture(None)
}

pub(crate) fn soften_image_with_context(
    mut direct_context: Option<&mut sk::gpu::DirectContext>,
    source: sk::Image,
    bg: sk::Color,
    scale: f32,
) -> Option<sk::Picture> {
    let dim = (source.width(), source.height());
    let info = sk::ImageInfo::new_n32_premul(dim, None);
    let mut filtered = alloc_surface(&mut direct_context, &info)?;
    let f = filtered.canvas();
    f.clear(sk::Color::TRANSPARENT);
    let mut paint = sk::Paint::default();
    paint.set_image_filter(sk::image_filters::blur(
        (4. * scale, 4. * scale),
        sk::TileMode::Clamp,
        None,
        None,
    )?);
    f.draw_image(source, (0., 0.), Some(&paint));
    let bounds = Rect::from_wh(dim.0 as f32 / scale, dim.1 as f32 / scale);
    let mut recorder = sk::PictureRecorder::new();
    let dest = recorder.begin_recording(bounds, false);
    let mut base = sk::Paint::default();
    base.set_color(bg);
    dest.draw_rect(bounds, &base);
    dest.scale((1. / scale, 1. / scale));
    let mut overlay = sk::Paint::default();
    overlay.set_alpha_f(0.70);
    dest.draw_image_with_sampling_options(
        filtered.image_snapshot(),
        (0., 0.),
        sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
        Some(&overlay),
    );
    recorder.finish_recording_as_picture(None)
}
