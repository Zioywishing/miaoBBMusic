//! Device-sized previews for scrolling covers on CPU rasters.
//!
//! Both image draws are prebound. The visible slot contains either a linearly
//! sampled original or a 1:1 raster with baked-in edge coverage.
//! Switching leaves the visual, Taffy geometry and scroll physics intact.
use crate::scene::{ImageRef, Lane, VP, crop};
use anyhow::Result;
use lim_ui_core::{
    BoundsPolicy, DrawOp, ImageSource, NodeShape, Reactive, Slot, UiEngine, VisualSpec,
};
use skia_safe::{self as sk, Rect};
use std::{
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

const CACHE_BYTES: usize = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;
const MAX_PIXELS: usize = 192 * 1024;
const MAX_PER_FRAME: usize = 2;
const BUILD_BUDGET: Duration = Duration::from_micros(800);

// Zero width selects the original image. A preview extends to the rounded-out
// device rectangle so fractional edges include their antialiasing coverage.
type Placement = Slot<[f32; 4]>;
const ORIGINAL: [f32; 4] = [0.; 4];

pub(crate) struct Binding {
    placement: Placement,
    raster: Slot<Option<sk::Image>>,
    radius: f32,
    source: Option<sk::Image>,
    active: Option<Rc<Preview>>,
}

impl Binding {
    pub fn attach(
        engine: &mut UiEngine,
        visual: &mut VisualSpec,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Self {
        let placement = engine.create_slot(ORIGINAL);
        let raster = engine.create_slot(None::<sk::Image>);
        let bounds = Rect::from_wh(w, h);
        let rounded = sk::RRect::new_rect_xy(bounds, radius, radius);
        visual.shape = Reactive::dynamic([placement.into()], move |ctx| {
            let [x, y, width, height] = *ctx.read(placement)?;
            Ok(if width > 0. {
                NodeShape::Rect(Rect::from_xywh(x, y, width, height))
            } else {
                NodeShape::RRect(rounded)
            })
        });
        // Never filter the 1:1 image a second time due to fractional DPR.
        let dst = Reactive::dynamic([placement.into()], move |ctx| {
            let [x, y, width, height] = *ctx.read(placement)?;
            Ok(Rect::from_xywh(x, y, width, height))
        });
        visual.content.push(DrawOp::Image {
            image: ImageSource::Slot(raster),
            src: None,
            dst: Some(dst),
            sampling: sk::SamplingOptions::new(sk::FilterMode::Nearest, sk::MipmapMode::None),
            paint: None,
            bounds: BoundsPolicy::Envelope(bounds.with_outset((1., 1.))),
        });
        Self {
            placement,
            raster,
            radius,
            source: None,
            active: None,
        }
    }

    pub fn original(&self) -> Option<&sk::Image> {
        self.source.as_ref()
    }

    pub fn destroy(self, engine: &mut UiEngine) -> Result<()> {
        engine.destroy_slot(self.placement)?;
        engine.destroy_slot(self.raster)?;
        Ok(())
    }

    fn show(
        &mut self,
        engine: &mut UiEngine,
        slot: Slot<Option<sk::Image>>,
        preview: Option<Rc<Preview>>,
    ) -> Result<()> {
        if let Some(next) = &preview {
            if self
                .active
                .as_ref()
                .is_some_and(|old| Rc::ptr_eq(old, next))
            {
                return Ok(());
            }
            if self.source.is_none() {
                self.source = engine.get_slot(slot)?.clone();
                engine.set_slot(slot, None)?;
            }
            engine.set_slot(self.raster, Some(next.image.clone()))?;
            engine.set_slot(self.placement, next.placement)?;
        } else if let Some(original) = &self.source {
            engine.set_slot(self.raster, None)?;
            engine.set_slot(slot, Some(original.clone()))?;
            engine.set_slot(self.placement, ORIGINAL)?;
            self.source = None;
        }
        self.active = preview;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    image: u32,
    size: [u32; 3],
    phase: [u8; 2],
    dpr: u32,
    format: sk::ColorType,
}

struct Job {
    key: Key,
    width: i32,
    height: i32,
    offset: [f32; 2],
    dpr: f32,
    logical: [f32; 3],
}

impl Job {
    fn new(
        image: &sk::Image,
        origin: [f32; 2],
        logical: [f32; 3],
        dpr: f32,
        format: sk::ColorType,
    ) -> Option<Self> {
        if image.is_texture_backed()
            || !(1.0..=4.0).contains(&dpr)
            || !origin.iter().all(|v| v.is_finite())
        {
            return None;
        }
        let [w, h, radius] = logical.map(|v| v * dpr);
        if !(80.0..=768.0).contains(&w) || !(44.0..=512.0).contains(&h) {
            return None;
        }
        // Ignore small Taffy/transform noise. Quantize the subpixel origin
        // independently of scroll distance so whole pixels share an entry.
        let offset = origin.map(|v| (v * dpr).rem_euclid(1.0));
        let phase = offset.map(|v| (v * 64.).round() as u8 % 64);
        let size = [w, h, radius].map(|v| (v * 64.).round() as u32);
        let width = (offset[0] + w).ceil() as i32;
        let height = (offset[1] + h).ceil() as i32;
        if (width * height) as usize > MAX_PIXELS {
            return None;
        }
        let key = Key {
            image: image.unique_id(),
            size,
            phase,
            dpr: (dpr * 1024.).round() as u32,
            format,
        };
        Some(Self {
            key,
            width,
            height,
            offset,
            dpr,
            logical,
        })
    }

    fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    fn build(&self, original: &sk::Image) -> Option<Preview> {
        let [w, h, radius] = self.logical;
        let info = sk::ImageInfo::new(
            (self.width, self.height),
            self.key.format,
            sk::AlphaType::Premul,
            None,
        );
        let mut surface = sk::surfaces::raster(&info, None, None)?;
        let [x, y] = self.offset;
        let dpr = self.dpr;
        let c = surface.canvas();
        c.clear(sk::Color::TRANSPARENT);
        c.translate((x, y));
        c.scale((dpr, dpr));
        c.clip_rrect(
            sk::RRect::new_rect_xy(Rect::from_wh(w, h), radius, radius),
            sk::ClipOp::Intersect,
            true,
        );
        c.draw_image_rect_with_sampling_options(
            original,
            None,
            crop(w, h, original, false),
            sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
            &sk::Paint::default(),
        );
        Some(Preview {
            key: self.key,
            bytes: self.bytes(),
            image: surface.image_snapshot(),
            placement: [
                -x / dpr,
                -y / dpr,
                self.width as f32 / dpr,
                self.height as f32 / dpr,
            ],
        })
    }
}

struct Preview {
    key: Key,
    image: sk::Image,
    bytes: usize,
    placement: [f32; 4],
}

struct Target {
    format: sk::ColorType,
    dpr: f32,
    scroll: [f32; 2],
    origin: [f32; 2],
    clip: Rect,
}

impl Target {
    fn for_lane(engine: &mut UiEngine, lane: &Lane, canvas: &sk::Canvas) -> Result<Option<Self>> {
        let Some(format) = raster_format(canvas) else {
            return Ok(None);
        };
        // Borrow the real viewport metrics. Dropping this prepared frame
        // leaves the previous presentation's damage baseline intact.
        let frame = engine.prepare_frame(VP)?;
        let dpr = frame.dpr();
        let mut scroll = lane.state.offset();
        let Some(y) = snap(scroll[1], dpr) else {
            return Ok(None);
        };
        scroll[1] = y;
        let Ok(matrix) = frame.spatial().world_matrix(lane.node) else {
            return Ok(None);
        };
        if !matrix.is_translate() {
            return Ok(None);
        }
        let origin = [matrix.translate_x(), matrix.translate_y()];
        let [w, h] = lane.state.viewport_size();
        let mut clip = Rect::from_xywh(origin[0], origin[1], w, h);
        let view = frame.viewport_size();
        if !clip.intersect(Rect::from_wh(view.width, view.height)) {
            return Ok(None);
        }
        Ok(Some(Self {
            format,
            dpr,
            scroll,
            origin,
            clip,
        }))
    }
}

#[derive(Default)]
struct Budget {
    started: Option<Instant>,
    count: usize,
}

impl Budget {
    fn take(&mut self) -> bool {
        if self.count >= MAX_PER_FRAME || self.started.is_some_and(|t| t.elapsed() >= BUILD_BUDGET)
        {
            return false;
        }
        self.started.get_or_insert_with(Instant::now);
        self.count += 1;
        true
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    entries: VecDeque<Rc<Preview>>,
    bytes: usize,
    active: bool,
}

impl Cache {
    fn find(&mut self, key: Key) -> Option<Rc<Preview>> {
        let pos = self.entries.iter().position(|p| p.key == key)?;
        let entry = self.entries.remove(pos)?;
        self.entries.push_back(entry.clone());
        Some(entry)
    }

    // A mounted node can still hold a cache entry in its image slot. Keep
    // such bytes charged until the slot is restored or the layer is cleared.
    fn reserve(&mut self, bytes: usize) -> bool {
        while self.bytes + bytes > CACHE_BYTES || self.entries.len() >= MAX_ENTRIES {
            let Some(pos) = self.entries.iter().position(|p| Rc::strong_count(p) == 1) else {
                return false;
            };
            let old = self.entries.remove(pos).unwrap();
            self.bytes -= old.bytes;
        }
        true
    }

    fn lookup(
        &mut self,
        engine: &UiEngine,
        image: &ImageRef,
        target: &Target,
        budget: &mut Budget,
    ) -> Result<Option<Rc<Preview>>> {
        let Some(binding) = &image.preview else {
            return Ok(None);
        };
        // Absolute children of the lane have stable, unscrolled positions.
        // Do not recover these by subtracting large fractional world offsets.
        let pos = engine.layout(image.node)?.location;
        let [x, y] = [target.origin[0] + pos.x, target.origin[1] + pos.y];
        if !target
            .clip
            .intersects(Rect::from_xywh(x, y - target.scroll[1], image.w, image.h))
        {
            return Ok(None);
        }
        let Some(source) = binding.original().or(engine.get_slot(image.slot)?.as_ref()) else {
            return Ok(None);
        };
        let Some(job) = Job::new(
            source,
            [x, y],
            [image.w, image.h, binding.radius],
            target.dpr,
            target.format,
        ) else {
            return Ok(None);
        };
        if let Some(hit) = self.find(job.key) {
            return Ok(Some(hit));
        }
        if !budget.take() || !self.reserve(job.bytes()) {
            return Ok(None);
        }
        let Some(preview) = job.build(source).map(Rc::new) else {
            return Ok(None);
        };
        self.bytes += preview.bytes;
        self.entries.push_back(preview.clone());
        Ok(Some(preview))
    }

    pub fn update(
        &mut self,
        engine: &mut UiEngine,
        images: &mut [ImageRef],
        feed: Option<&Lane>,
        canvas: &sk::Canvas,
        animating_shell: bool,
    ) -> Result<()> {
        let Some(lane) = feed else {
            self.active = false;
            return Ok(());
        };
        let target = if lane.card_feed
            && !lane.horizontal
            && !lane.state.is_idle()
            && lane.state.max_offset()[1] > 0.
            && !animating_shell
        {
            Target::for_lane(engine, lane, canvas)?
        } else {
            None
        };
        if target.is_none() && !self.active {
            return Ok(());
        }
        let mut budget = Budget::default();
        let mut active = false;
        for image in images {
            let preview = match &target {
                Some(target) if image.bound => self.lookup(engine, image, target, &mut budget)?,
                _ => None,
            };
            if let Some(binding) = &mut image.preview {
                active |= preview.is_some();
                binding.show(engine, image.slot, preview)?;
            }
        }
        // Share LIM's existing scroll slot with hit testing. Only snap frames
        // that actually display previews. ScrollState and saved offsets stay exact.
        let scroll = target
            .filter(|_| active)
            .map_or_else(|| lane.state.offset(), |t| t.scroll);
        engine.set_slot(lane.slot, scroll)?;
        self.active = active;
        Ok(())
    }
}

fn raster_format(canvas: &sk::Canvas) -> Option<sk::ColorType> {
    if !canvas.local_to_device_as_3x3().is_identity() {
        return None;
    }
    let pixels = canvas.peek_pixels()?;
    let info = pixels.info();
    let format = info.color_type();
    (matches!(format, sk::ColorType::RGBA8888 | sk::ColorType::BGRA8888)
        && info.color_space().is_none())
    .then_some(format)
}

fn snap(y: f32, dpr: f32) -> Option<f32> {
    if !(1.0..=4.0).contains(&dpr) {
        return None;
    }
    let scale = f64::from(dpr);
    let pixel = (f64::from(y) * scale).round();
    let mut snapped = (pixel / scale) as f32;
    // Push ties inward if the f32 cast crossed the half-pixel limit.
    if (f64::from(snapped) - f64::from(y)).abs() * scale > 0.5 {
        snapped = if snapped > y {
            snapped.next_down()
        } else {
            snapped.next_up()
        };
    }
    // Very long lists may exceed f32 precision for an aligned destination.
    ((f64::from(snapped) * scale - pixel).abs() < 1. / 64.).then_some(snapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Action, Card, Route},
        scene::{Scene, new_scroll},
        ui::image_visual,
    };
    use lim_ui_core::ClipScope;
    use serde_json::json;

    const DPR: f32 = 2.25;
    const TOP: f32 = 124.25;
    const FORMAT: sk::ColorType = sk::ColorType::RGBA8888;

    fn raster() -> sk::Surface {
        let info = sk::ImageInfo::new((540, 585), FORMAT, sk::AlphaType::Premul, None);
        sk::surfaces::raster(&info, None, None).unwrap()
    }

    fn source() -> sk::Image {
        let mut original = sk::surfaces::raster_n32_premul((640, 360)).unwrap();
        original.canvas().clear(sk::Color::RED);
        original
            .canvas()
            .draw_circle((145.5, 98.), 86., &crate::scene::fill(sk::Color::BLUE));
        original.image_snapshot()
    }

    fn scrolling_scene() -> Result<(Scene, usize)> {
        let mut scene = Scene::new()?;
        let layout = scene.script.update(
            &mut scene.engine,
            scene.root,
            &json!({
                "w":240, "h":260, "dpr":DPR, "top":0, "bottom":0, "mini":0,
                "route":"home", "params":null, "settings":{}, "systemDark":false,
                "fullscreen":false, "reduced":false, "loading":false
            }),
        )?;
        let slots = scene.engine.slot_count();
        let layer = scene.layer(layout.body, 240., 260.);
        let slot = scene.engine.create_slot([0f32; 2]);
        let node = scene.add(
            layer,
            Rect::from_xywh(0., 8., 240., 246.),
            VisualSpec {
                scroll: Some(slot),
                clip: ClipScope::Children,
                ..Default::default()
            },
        );
        let mut state = new_scroll(false);
        state.set_bounds([240., 246.], [240., 2048.])?;
        scene.lanes.insert(
            "page",
            Lane {
                node,
                slot,
                state,
                horizontal: false,
                card_feed: true,
            },
        );

        let rect = Rect::from_xywh(18.25, TOP - 8., 120., 67.5);
        let (w, h) = (rect.width(), rect.height());
        let image = scene.engine.create_slot(Some(source()));
        let mut visual = image_visual(image, w, h, 8., false, false);
        let preview = Binding::attach(&mut scene.engine, &mut visual, w, h, 8.);
        let cover = scene.add(node, rect, visual);
        let action = Action::Go(Route::new("detail", json!({"videoId":"BV1"})));
        let hit = scene.add(node, rect, VisualSpec::default());
        scene.actions.insert(hit, action.clone());
        scene.images.push(ImageRef {
            node: cover,
            slot: image,
            preview: Some(preview),
            w,
            h,
            bound: true,
            qr: false,
            url: "fixture".into(),
            card: Some(Card {
                title: String::new(),
                meta: String::new(),
                cover: "fixture".into(),
                badge: String::new(),
                action,
            }),
        });
        scene.scroll("page", |l| {
            l.begin_drag();
            l.drag_by([0., 13.375], 1. / 60.)?;
            Ok(())
        });
        Ok((scene, slots))
    }

    #[test]
    fn fractional_fling_preserves_motion_hit_geometry_and_shared_cover() -> Result<()> {
        let (mut scene, slots) = scrolling_scene()?;
        scene.scroll("page", |l| {
            l.end_drag_with_velocity([0., 312.75])?;
            Ok(())
        });
        let mut expected = scene.lanes["page"].state.clone();
        let scroll = scene.lanes["page"].slot;
        let image = scene.images[0].slot;
        let original = scene.engine.get_slot(image)?.as_ref().unwrap().unique_id();
        let mut surface = raster();
        scene.engine.spatial_snapshot(VP)?;
        let stats = scene.engine.viewport_stats(VP)?;
        let mut raster_id = None;
        let mut frames = 0;
        while expected.is_animating() {
            expected.step(1. / 60.)?;
            assert!(scene.animate(1. / 60.));
            scene.render(surface.canvas(), sk::Color::WHITE)?;
            let logical = expected.offset()[1];
            let presented = scene.engine.get_slot(scroll)?[1];
            assert_eq!(scene.offsets()["page"], expected.offset());
            assert!((f64::from(presented) - f64::from(logical)).abs() * f64::from(DPR) <= 0.5);
            let (endpoint, poster, _) = scene.media("BV1").unwrap();
            assert_eq!(poster.unwrap().unique_id(), original);
            assert_eq!(scene.engine.get_slot(scroll)?[1], presented);
            assert!((endpoint.top - (TOP - logical)).abs() < 0.0001);
            let hit = scene.hit(50., TOP - presented + 0.001).unwrap();
            assert!((hit.rect.top - (TOP - presented)).abs() < 0.0001);
            assert!(scene.hit(50., TOP - presented - 0.001).is_none());
            let binding = scene.images[0].preview.as_ref().unwrap();
            if expected.is_animating() {
                assert_eq!(presented, snap(logical, DPR).unwrap());
                let id = scene
                    .engine
                    .get_slot(binding.raster)?
                    .as_ref()
                    .unwrap()
                    .unique_id();
                assert_eq!(*raster_id.get_or_insert(id), id);
                frames += 1;
            } else {
                assert_eq!(presented, logical);
                assert!(binding.original().is_none());
                assert!(scene.engine.get_slot(binding.raster)?.is_none());
                assert_eq!(
                    scene.engine.get_slot(image)?.as_ref().unwrap().unique_id(),
                    original
                );
            }
        }
        assert!(frames > 20);
        let after = scene.engine.viewport_stats(VP)?;
        assert_eq!(stats.total_plan_compiles, after.total_plan_compiles);
        assert_eq!(stats.total_layout_passes, after.total_layout_passes);
        scene.clear()?;
        assert_eq!(scene.engine.slot_count(), slots);
        Ok(())
    }

    #[test]
    fn recording_and_ineligible_lanes_always_use_the_original() -> Result<()> {
        let (mut scene, slots) = scrolling_scene()?;
        let scroll = scene.lanes["page"].slot;
        let logical = scene.offsets()["page"];
        let mut surface = raster();
        let bg = sk::Color::WHITE;
        scene.render(surface.canvas(), bg)?;
        assert_ne!(*scene.engine.get_slot(scroll)?, logical);

        let mut recorder = sk::PictureRecorder::new();
        let c = recorder.begin_recording(Rect::from_wh(540., 585.), false);
        scene.render(c, bg)?;
        assert_eq!(*scene.engine.get_slot(scroll)?, logical);
        assert!(
            scene.images[0]
                .preview
                .as_ref()
                .unwrap()
                .original()
                .is_none()
        );
        let picture = recorder.finish_recording_as_picture(None).unwrap();
        surface.canvas().draw_picture(picture, None, None);
        let captured = surface.peek_pixels().unwrap().bytes().unwrap().to_vec();
        let mut other = raster();
        scene.lanes.get_mut("page").unwrap().card_feed = false;
        scene.render(other.canvas(), bg)?;
        assert_eq!(*scene.engine.get_slot(scroll)?, logical);
        assert!(captured == other.peek_pixels().unwrap().bytes().unwrap());

        scene.lanes.get_mut("page").unwrap().card_feed = true;
        scene.render(surface.canvas(), bg)?;
        assert_ne!(*scene.engine.get_slot(scroll)?, logical);
        surface.canvas().scale((0.75, 0.75));
        scene.render(surface.canvas(), bg)?;
        assert_eq!(*scene.engine.get_slot(scroll)?, logical);
        scene.render(other.canvas(), bg)?;
        scene.clear()?;
        assert_eq!(scene.engine.slot_count(), slots);
        Ok(())
    }

    #[test]
    fn pending_images_and_shell_transitions_skip_snapping() -> Result<()> {
        let (mut scene, _) = scrolling_scene()?;
        let scroll = scene.lanes["page"].slot;
        let logical = scene.offsets()["page"];
        let slot = scene.images[0].slot;
        let mut surface = raster();
        let bg = sk::Color::WHITE;
        scene.images[0].bound = false;
        scene.engine.set_slot(slot, None)?;
        scene.render(surface.canvas(), bg)?;
        assert_eq!(*scene.engine.get_slot(scroll)?, logical);

        let original = source();
        scene.images[0].bound = true;
        scene.engine.set_slot(slot, Some(original.clone()))?;
        scene.render(surface.canvas(), bg)?;
        assert_ne!(*scene.engine.get_slot(scroll)?, logical);
        let endpoint = scene.media("BV1").unwrap().0;
        scene.script.update(
            &mut scene.engine,
            scene.root,
            &json!({
                "w":240, "h":260, "dpr":DPR, "top":0, "bottom":0, "mini":0,
                "route":"home", "params":null, "settings":{}, "systemDark":false,
                "fullscreen":false, "reduced":false, "loading":false,
                "transition":{"kind":"cover-out", "elapsedMs":40, "image":[640,360],
                    "from":[0,24,240,135], "to":[18.25,endpoint.top,120,67.5]}
            }),
        )?;
        assert!(scene.script.animating());
        scene.render(surface.canvas(), bg)?;
        assert_eq!(*scene.engine.get_slot(scroll)?, logical);
        assert_eq!(
            scene.engine.get_slot(slot)?.as_ref().unwrap().unique_id(),
            original.unique_id()
        );
        assert_eq!(scene.media("BV1").unwrap().0, endpoint);
        Ok(())
    }

    #[test]
    fn stable_keys_with_bounded_cost_and_pinned_residency() {
        let src = source();
        let job = |x, dpr| Job::new(&src, [x, 8.], [120., 67.5, 8.], dpr, FORMAT).unwrap();
        let base = job(8., DPR);
        assert_eq!(base.key, job(12.00001, DPR).key);
        assert_ne!(base.key, job(8.125, DPR).key);
        assert_ne!(base.key, job(8., 2.).key);
        assert!(Job::new(&src, [0., 0.], [360., 204., 12.], DPR, FORMAT).is_none());
        let mut budget = Budget::default();
        assert!(budget.take());
        let _ = budget.take();
        assert!(!budget.take());
        let mut cache = Cache::default();
        let pinned = Rc::new(base.build(&src).unwrap());
        cache.bytes = pinned.bytes;
        cache.entries.push_back(pinned.clone());
        assert!(!cache.reserve(CACHE_BYTES));
        assert_eq!(cache.bytes, pinned.bytes);
        drop(pinned);
        assert!(cache.reserve(CACHE_BYTES));
        assert_eq!(cache.bytes, 0);
    }

    #[test]
    fn physical_half_pixel_limit_includes_ties() {
        for y in [2., -2., 13.375, 8194., 32770.] {
            let aligned = snap(y, DPR).unwrap();
            assert!((f64::from(aligned) - f64::from(y)).abs() * f64::from(DPR) <= 0.5);
        }
        assert!(snap(13., f32::NAN).is_none());
    }
}
