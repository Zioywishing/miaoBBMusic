//! Cache only static page layers at the destination resolution. The Signals timeline,
//! moving cover, clipping geometry and hit tree stay live at every frame.
use super::*;
use crate::script::Motion;

// 32 MiB for the two temporary 32-bit layers, dropped at the end of the
// 320 ms flight. Recording canvases, transformed canvases, color-managed
// destinations and larger displays use the normal layered LIM replay.
pub(super) const MAX_PIXELS: i64 = 4 * 1024 * 1024;

/// Only the outgoing picture is static during a paused return. Keep the
/// controls, incoming page and mini player in their original live layers.
pub(super) fn frozen_picture(
    canvas: &sk::Canvas,
    picture: &sk::Picture,
    dpr: f32,
) -> Option<sk::Image> {
    let info = canvas.image_info();
    if !canvas.local_to_device_as_3x3().is_identity()
        || canvas.recording_context().is_none()
        || info.color_space().is_some()
        || !matches!(
            info.color_type(),
            sk::ColorType::RGBA8888 | sk::ColorType::BGRA8888
        )
        || i64::from(info.width()) * i64::from(info.height()) > MAX_PIXELS
    {
        return None;
    }
    let mut surface = canvas.new_surface(&info, Some(&crate::surface_props()))?;
    let c = surface.canvas();
    c.clear(sk::Color::TRANSPARENT);
    c.scale((dpr, dpr));
    c.draw_picture(picture, None, None);
    Some(surface.image_snapshot())
}

/// At most one shared copy of the already masked GPU texture. Only reuse it
/// for the same unmodified feed and anchor. Resizing or losing EGL drops it.
pub(super) struct ReturnPage {
    pub page: std::rc::Weak<Page>,
    pub anchor: Rect,
    pub image: sk::Image,
    pub background: sk::Color,
}
pub(super) struct Composite {
    old: sk::Image,
    target: sk::Surface,
    image: Option<sk::Image>,
    bg: sk::Color,
    dpr: f32,
}
impl Composite {
    pub fn new(
        canvas: &sk::Canvas,
        pic: &sk::Picture,
        anchor: Rect,
        dpr: f32,
        bg: sk::Color,
        snapshot: Option<&sk::Image>,
    ) -> Option<Self> {
        if !canvas.local_to_device_as_3x3().is_identity() {
            return None;
        }
        let info = canvas.image_info();
        if !matches!(
            info.color_type(),
            sk::ColorType::RGBA8888 | sk::ColorType::BGRA8888
        ) || info.color_space().is_some()
            || i64::from(info.width()) * i64::from(info.height()) > MAX_PIXELS
        {
            return None;
        }
        let props = crate::surface_props();
        let gpu = canvas.recording_context().is_some();
        if !gpu && canvas.peek_pixels().is_none() {
            return None;
        }
        let surface = || {
            if gpu {
                canvas.new_surface(&info, Some(&props))
            } else {
                sk::surfaces::raster(&info, None, Some(&props))
            }
        };
        let target = surface()?;
        let old = if let Some(img) = snapshot.filter(|i| gpu && i.dimensions() == info.dimensions())
        {
            img.clone()
        } else {
            let mut previous = surface()?;
            let c = previous.canvas();
            c.clear(bg);
            c.scale((dpr, dpr));
            c.draw_picture(pic, None, None);
            c.draw_rect(anchor, &crate::scene::fill(bg));
            previous.image_snapshot()
        };
        Some(Self {
            old,
            target,
            image: None,
            bg,
            dpr,
        })
    }

    pub fn draw(&mut self, scene: &mut Scene, c: &sk::Canvas, m: &Motion) -> Result<()> {
        if self.image.is_none() {
            scene.render_page(self.target.canvas(), self.bg)?;
            self.image = Some(self.target.image_snapshot());
        }
        // The snapshots are already at the target scale. No filtering, no
        // readback from a GPU and no reliance on the previous window buffer.
        c.draw_image(self.image.as_ref().unwrap(), (0., 0.), None);
        let Some([x, y, w, h]) = m.clip else {
            return Ok(());
        };
        let (old, bg) = weights(m);
        c.save();
        c.clip_rect(
            Rect::from_xywh(x * self.dpr, y * self.dpr, w * self.dpr, h * self.dpr),
            sk::ClipOp::Intersect,
            false,
        );
        if bg > 0. {
            let mut p = sk::Paint::default();
            p.set_color(self.bg).set_alpha_f(bg);
            c.draw_paint(&p);
        }
        if old > 0. {
            let mut p = sk::Paint::default();
            p.set_alpha_f(old);
            c.draw_image(&self.old, (0., 0.), Some(&p));
        }
        c.restore();
        Ok(())
    }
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
