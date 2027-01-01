//! Pure non-drawing data projection, bounded slide stepping, and host-authoritative
//! action resolver for the full-screen `Image` lightbox viewer.
//!
//! Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw URLs or local media
//! paths exposed to QuickJS.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::ImageViewerActionOp},
    model::{Action, Route},
};

use super::{
    community::{copy_dynamic_link_action, image_url, public_link},
    decimal_id, list, num, s,
};

#[derive(Clone, Copy)]
struct SlideEntry<'a> {
    url: &'a str,
    original_url: &'a str,
    caption: &'a str,
    width: u64,
    height: u64,
}

impl<'a> SlideEntry<'a> {
    fn from_meta(url: &'a str, meta: &'a Value) -> Self {
        Self {
            url,
            original_url: s(&meta["originalUrl"]),
            caption: s(&meta["caption"]),
            width: num(&meta["width"]),
            height: num(&meta["height"]),
        }
    }

    fn best_url(self) -> &'a str {
        if !self.original_url.is_empty() {
            self.original_url
        } else {
            self.url
        }
    }

    fn public_copy_url(self) -> Option<&'a str> {
        [self.original_url, self.url]
            .into_iter()
            .find(|raw| !raw.is_empty() && public_link(raw).is_some())
    }
}

struct ParsedGallery<'a> {
    slides: Vec<SlideEntry<'a>>,
    index: usize,
    dynamic_id: u64,
}

impl<'a> ParsedGallery<'a> {
    fn parse(params: &'a Value) -> Option<Self> {
        let fallback_url = s(&params["url"]);
        let mut slides: Vec<SlideEntry<'a>> = list(&params["images"])
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let src = image_url(entry);
                if src.is_empty() {
                    return None;
                }
                let meta = if entry.is_object() {
                    entry
                } else {
                    &params["imageMeta"][i]
                };
                Some(SlideEntry::from_meta(src, meta))
            })
            .collect();

        if slides.is_empty() {
            if fallback_url.is_empty() {
                return None;
            }
            slides.push(SlideEntry::from_meta(fallback_url, params));
        }

        let index = if params["index"].is_null() {
            slides
                .iter()
                .position(|slide| slide.url == fallback_url)
                .unwrap_or(0)
        } else {
            num(&params["index"]).min((slides.len() - 1) as u64) as usize
        };

        let active = &mut slides[index];
        if active.url == fallback_url {
            if active.caption.is_empty() {
                active.caption = s(&params["caption"]);
            }
            if active.original_url.is_empty() {
                active.original_url = s(&params["originalUrl"]);
            }
        }

        Some(Self {
            slides,
            index,
            dynamic_id: num(&params["dynamicId"]),
        })
    }

    fn current(&self) -> SlideEntry<'a> {
        self.slides[self.index]
    }
}

/// Pure bounded slide step for the `image` route (`delta` in `{-1, 1}`).
/// Updates `index`, `url`, `caption`, and `originalUrl` in place via
/// `Action::Replace` without pushing a new navigation stack entry.
pub(crate) fn image_step(route: &Route, delta: i32) -> Action {
    if route.name != "image" || !matches!(delta, -1 | 1) {
        return Action::None;
    }
    let Some(gallery) = ParsedGallery::parse(&route.params) else {
        return Action::None;
    };
    let Some(next_index) = gallery.index.checked_add_signed(delta as isize) else {
        return Action::None;
    };
    let Some(next_slide) = gallery.slides.get(next_index) else {
        return Action::None;
    };

    let mut params = route.params.clone();
    if !params.is_object() {
        params = json!({});
    }
    if let Some(map) = params.as_object_mut() {
        map.insert("index".into(), json!(next_index));
        map.insert("url".into(), json!(next_slide.url));
        map.insert("caption".into(), json!(next_slide.caption));
        if !next_slide.original_url.is_empty() {
            map.insert("originalUrl".into(), json!(next_slide.original_url));
        } else {
            map.remove("originalUrl");
        }
    }
    Action::Replace(Route::new("image", params))
}

/// Returns `(index, count, active_best_url)` for mounting `Scene.viewer` and
/// querying `Images::original_failed(...)` in the native host render pass.
pub(crate) fn viewer_mount_info(route: &Route) -> Option<(usize, usize, String)> {
    let gallery = ParsedGallery::parse(&route.params)?;
    Some((
        gallery.index,
        gallery.slides.len(),
        gallery.current().best_url().to_owned(),
    ))
}

/// Builds the read-only `ImageViewerProjection` JSON matching
/// `app/contracts/imageViewer.ts::ImageViewerProjection`.
pub(crate) fn image_viewer_projection(
    route: &Route,
    viewer_anchored: bool,
    original_failed: bool,
    coarse: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let Some(gallery) = ParsedGallery::parse(&route.params) else {
        return json!({
            "frame": {
                "x": 0.0,
                "y": 0.0,
                "width": 0.0,
                "height": 0.0,
                "top": 0.0,
                "bottom": 0.0,
            },
            "index": 0,
            "count": 0,
            "slides": [],
            "canCopyPost": num(&route.params["dynamicId"]) > 0,
            "originalFailed": original_failed,
            "viewerAnchored": viewer_anchored,
            "coarse": coarse,
        });
    };

    let slides: Vec<Value> = gallery
        .slides
        .iter()
        .map(|slide| {
            let asset_key = media_images.register_asset(slide.best_url());
            json!({
                "assetKey": asset_key,
                "width": slide.width,
                "height": slide.height,
                "caption": slide.caption,
                "canCopyOriginal": slide.public_copy_url().is_some(),
            })
        })
        .collect();

    json!({
        "frame": {
            "x": 0.0,
            "y": 0.0,
            "width": 0.0,
            "height": 0.0,
            "top": 0.0,
            "bottom": 0.0,
        },
        "index": gallery.index,
        "count": slides.len(),
        "slides": slides,
        "canCopyPost": gallery.dynamic_id > 0,
        "originalFailed": original_failed,
        "viewerAnchored": viewer_anchored,
        "coarse": coarse,
    })
}

/// Resolves a closed-enum `ImageViewerActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_image_viewer_action(op: &ImageViewerActionOp, route: &Route) -> Action {
    match op {
        ImageViewerActionOp::Step { delta } => image_step(route, *delta),
        ImageViewerActionOp::CopyLink => {
            let Some(gallery) = ParsedGallery::parse(&route.params) else {
                return Action::None;
            };
            let Some(url) = gallery.current().public_copy_url() else {
                return Action::None;
            };
            Action::Run("ui.copy", json!({ "text": url }))
        }
        ImageViewerActionOp::CopyPostLink => {
            let dynamic_id = decimal_id(&route.params["dynamicId"]);
            if num(&route.params["dynamicId"]) == 0 {
                return Action::None;
            }
            copy_dynamic_link_action(&dynamic_id)
        }
        ImageViewerActionOp::RetryOriginal => Action::Refresh,
        ImageViewerActionOp::Close => Action::Back,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multi_slide_route(index: usize) -> Route {
        Route::new(
            "image",
            json!({
                "index": index,
                "url": if index == 0 { "http://127.0.0.1:18080/media/a" } else { "http://127.0.0.1:18080/media/b" },
                "caption": if index == 0 { "first slide" } else { "second slide" },
                "dynamicId": "900123456789",
                "images": [
                    "http://127.0.0.1:18080/media/a",
                    "http://127.0.0.1:18080/media/b"
                ],
                "imageMeta": [
                    {
                        "width": 1920,
                        "height": 1080,
                        "caption": "first slide",
                        "originalUrl": "https://i0.hdslb.com/bfs/new_dyn/a.jpg"
                    },
                    {
                        "width": 800,
                        "height": 1200,
                        "caption": "second slide"
                    }
                ]
            }),
        )
    }

    #[test]
    fn image_viewer_projection_hides_urls_and_computes_copy_capabilities() {
        let route = multi_slide_route(0);
        let mut media = MediaImageStore::new();
        let proj = image_viewer_projection(&route, true, false, false, &mut media);

        assert_eq!(proj["index"], 0);
        assert_eq!(proj["count"], 2);
        assert_eq!(proj["canCopyPost"], true);
        assert_eq!(proj["viewerAnchored"], true);
        assert_eq!(proj["originalFailed"], false);
        assert_eq!(proj["slides"][0]["canCopyOriginal"], true);
        assert_eq!(proj["slides"][0]["width"], 1920);
        assert_eq!(proj["slides"][0]["height"], 1080);
        assert_eq!(proj["slides"][0]["caption"], "first slide");
        // Second slide only has loopback proxy url, so canCopyOriginal must be false.
        assert_eq!(proj["slides"][1]["canCopyOriginal"], false);

        let raw = proj.to_string();
        assert!(!raw.contains("127.0.0.1"));
        assert!(!raw.contains("hdslb.com"));

        // First slide prefers originalUrl when registering into MediaImageStore.
        let key0 = s(&proj["slides"][0]["assetKey"]);
        assert_eq!(
            media.resolve_asset(key0),
            Some("https://i0.hdslb.com/bfs/new_dyn/a.jpg")
        );
    }

    #[test]
    fn image_step_enforces_bounds_and_updates_route_via_replace() {
        let route0 = multi_slide_route(0);
        assert_eq!(image_step(&route0, -1), Action::None);
        assert_eq!(image_step(&route0, 2), Action::None);
        assert_eq!(image_step(&Route::root("following"), 1), Action::None);

        let next = image_step(&route0, 1);
        match next {
            Action::Replace(next_route) => {
                assert_eq!(next_route.name, "image");
                assert_eq!(next_route.params["index"], 1);
                assert_eq!(next_route.params["url"], "http://127.0.0.1:18080/media/b");
                assert_eq!(next_route.params["caption"], "second slide");
                assert!(next_route.params.get("originalUrl").is_none());
                assert_eq!(image_step(&next_route, 1), Action::None);
                match image_step(&next_route, -1) {
                    Action::Replace(prev_route) => {
                        assert_eq!(prev_route.params["index"], 0);
                        assert_eq!(
                            prev_route.params["originalUrl"],
                            "https://i0.hdslb.com/bfs/new_dyn/a.jpg"
                        );
                    }
                    other => panic!("expected replace back to slide 0, got {other:?}"),
                }
            }
            other => panic!("expected replace to slide 1, got {other:?}"),
        }
    }

    #[test]
    fn resolve_image_viewer_action_validates_public_links_and_refresh_retry() {
        let route0 = multi_slide_route(0);
        assert_eq!(
            resolve_image_viewer_action(&ImageViewerActionOp::CopyLink, &route0),
            Action::Run(
                "ui.copy",
                json!({ "text": "https://i0.hdslb.com/bfs/new_dyn/a.jpg" })
            )
        );
        assert_eq!(
            resolve_image_viewer_action(&ImageViewerActionOp::CopyPostLink, &route0),
            Action::Run(
                "ui.copy",
                json!({ "text": "https://t.bilibili.com/900123456789" })
            )
        );
        assert_eq!(
            resolve_image_viewer_action(&ImageViewerActionOp::RetryOriginal, &route0),
            Action::Refresh
        );
        assert_eq!(
            resolve_image_viewer_action(&ImageViewerActionOp::Close, &route0),
            Action::Back
        );

        // Slide 1 only has loopback URL -> CopyLink must return Action::None.
        let route1 = multi_slide_route(1);
        assert_eq!(
            resolve_image_viewer_action(&ImageViewerActionOp::CopyLink, &route1),
            Action::None
        );

        // Route without dynamicId -> CopyPostLink must return Action::None.
        let single = Route::new(
            "image",
            json!({ "url": "https://i0.hdslb.com/bfs/new_dyn/single.png" }),
        );
        assert_eq!(
            resolve_image_viewer_action(&ImageViewerActionOp::CopyPostLink, &single),
            Action::None
        );
    }
}
