//! Read-only data projection and host-authoritative action resolution for
//! `Dynamic` and `Article` detail pages.
//!
//! Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw media URLs or
//! credentials exposed to QuickJS.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::DynamicActionOp},
    model::{Action, Page, Route},
};

use super::{
    community::{
        copy_dynamic_link_action, dynamic_detail_action, image_route_action, image_url,
        project_attachments, project_emotes, project_mentions, project_orig,
        resolve_attachment_action, resolve_rich_url_at_index,
    },
    decimal_id, first, list, num, project_issues, s,
};

fn is_signed_in(auth: &Value) -> bool {
    auth["status"] == "authenticated" || (auth["status"].is_null() && num(&auth["user"]["id"]) != 0)
}

fn merged_info(page: &Page, route: &Route) -> Value {
    let article = &page.extra["article"];
    let mut info = json!({});
    for k in [
        "id",
        "title",
        "previewText",
        "authorName",
        "authorMid",
        "authorAvatarUrl",
        "authorAvatarResourceId",
        "pubTimeLabel",
        "commentCount",
        "likeCount",
        "liked",
        "forwardCount",
        "following",
        "isFollowing",
        "commentIdStr",
        "commentType",
        "kind",
    ] {
        let value = &article[k];
        info[k] = if value.is_null() || value == "" {
            route.params[k].clone()
        } else {
            value.clone()
        };
    }
    if decimal_id(&info["id"]).is_empty() {
        let fallback_id = if !decimal_id(&article["dynamicId"]).is_empty() {
            &article["dynamicId"]
        } else {
            &route.params["dynamicId"]
        };
        info["id"] = fallback_id.clone();
    }
    info
}

fn collect_article_images(article: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for block in list(&article["blocks"]) {
        if s(&block["kind"]) == "image" && !image_url(block).is_empty() {
            out.push(block.clone());
        }
    }
    for img in list(&article["images"]) {
        if !image_url(img).is_empty() {
            out.push(img.clone());
        }
    }
    out
}

fn project_blocks(
    article: &Value,
    preview_text: &str,
    media_images: &mut MediaImageStore,
) -> Vec<Value> {
    let raw_blocks = list(&article["blocks"]);
    let article_emotes = &article["emotes"];
    let article_mentions = &article["mentions"];
    let mut out = Vec::new();
    let mut gallery_index = 0usize;

    if !raw_blocks.is_empty() {
        for block in raw_blocks {
            match s(&block["kind"]) {
                "heading" => {
                    let text = block["text"].as_str().unwrap_or_default();
                    out.push(json!({
                        "kind": "heading",
                        "text": text,
                    }));
                }
                "quote" => {
                    let text = block["text"].as_str().unwrap_or_default();
                    out.push(json!({
                        "kind": "quote",
                        "text": text,
                    }));
                }
                "list" => {
                    let items: Vec<Value> = list(&block["items"])
                        .iter()
                        .map(|item| Value::String(s(item).to_owned()))
                        .collect();
                    out.push(json!({
                        "kind": "list",
                        "ordered": block["ordered"] == true,
                        "items": items,
                    }));
                }
                "image" => {
                    let url = image_url(block);
                    if !url.is_empty() {
                        let asset_key = media_images.register_asset(url);
                        let idx = gallery_index;
                        gallery_index += 1;
                        out.push(json!({
                            "kind": "image",
                            "assetKey": asset_key,
                            "width": num(&block["width"]),
                            "height": num(&block["height"]),
                            "caption": s(&block["caption"]),
                            "galleryIndex": idx,
                        }));
                    }
                }
                "code" => {
                    let content = block["content"].as_str().unwrap_or_default();
                    out.push(json!({
                        "kind": "code",
                        "content": content,
                    }));
                }
                "divider" => {
                    out.push(json!({ "kind": "divider" }));
                }
                _ => {
                    let text = block["text"].as_str().unwrap_or_default();
                    if !text.is_empty() {
                        let raw_emotes =
                            if block["emotes"].is_array() || block["emotes"].is_object() {
                                &block["emotes"]
                            } else {
                                article_emotes
                            };
                        let raw_mentions = if block["mentions"].is_object() {
                            &block["mentions"]
                        } else {
                            article_mentions
                        };
                        out.push(json!({
                            "kind": "text",
                            "text": text,
                            "emotes": project_emotes(raw_emotes, media_images),
                            "mentions": project_mentions(raw_mentions),
                        }));
                    }
                }
            }
        }
    } else {
        let fallback_text = article["text"]
            .as_str()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(preview_text);
        if !fallback_text.trim().is_empty() {
            out.push(json!({
                "kind": "text",
                "text": fallback_text,
                "emotes": project_emotes(article_emotes, media_images),
                "mentions": project_mentions(article_mentions),
            }));
        }
    }

    for img in list(&article["images"]) {
        let url = image_url(img);
        if !url.is_empty() {
            let asset_key = media_images.register_asset(url);
            let idx = gallery_index;
            gallery_index += 1;
            out.push(json!({
                "kind": "image",
                "assetKey": asset_key,
                "width": num(&img["width"]),
                "height": num(&img["height"]),
                "caption": s(&img["caption"]),
                "galleryIndex": idx,
            }));
        }
    }

    out
}

fn extract_block_text<'a>(
    article: &'a Value,
    preview_text: &'a str,
    block_index: usize,
) -> Option<&'a str> {
    let raw_blocks = list(&article["blocks"]);
    let mut projected_idx = 0usize;

    if !raw_blocks.is_empty() {
        for block in raw_blocks {
            let emitted: Option<Option<&'a str>> = match s(&block["kind"]) {
                "heading" | "quote" => Some(block["text"].as_str()),
                "list" | "code" | "divider" => Some(None),
                "image" => {
                    if !image_url(block).is_empty() {
                        Some(None)
                    } else {
                        None
                    }
                }
                _ => {
                    let text = block["text"].as_str().unwrap_or_default();
                    if text.is_empty() {
                        None
                    } else {
                        Some(Some(text))
                    }
                }
            };
            if let Some(maybe_text) = emitted {
                if projected_idx == block_index {
                    return maybe_text;
                }
                projected_idx += 1;
            }
        }
        return None;
    }

    let fallback_text = article["text"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(preview_text);
    if !fallback_text.trim().is_empty() && block_index == 0 {
        return Some(fallback_text);
    }
    None
}

/// Builds the read-only `DynamicDetailProjection` JSON for `Dynamic` and `Article`
/// detail pages. `discussion_json` is pre-projected by the caller to keep the
/// module dependency graph strictly acyclic.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dynamic_detail_projection(
    route: &Route,
    page: &Page,
    auth: &Value,
    discussion_json: Value,
    loading: bool,
    pending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let article = &page.extra["article"];
    let loaded = article.is_object();
    let info = merged_info(page, route);

    let id = decimal_id(&info["id"]);
    let title = s(&info["title"]);
    let is_article = route.name == "article" || s(&info["kind"]) == "article" || !title.is_empty();
    let preview_text = info["previewText"].as_str().unwrap_or_default();
    let author_mid = decimal_id(&info["authorMid"]);
    let author_name = s(&info["authorName"]);
    let avatar_url = first(&info, &["authorAvatarUrl", "authorAvatarResourceId"]);
    let author_avatar_asset = media_images.register_asset(avatar_url);
    let author_following = info["following"]
        .as_bool()
        .or_else(|| info["isFollowing"].as_bool());

    let self_mid = num(&auth["user"]["id"]);
    let author_mid_num = num(&info["authorMid"]);
    let is_author_self = self_mid != 0 && self_mid == author_mid_num;

    let comment_count = if page.extra["comments"].is_object() {
        page.extra["comments"]["total"]
            .as_u64()
            .unwrap_or_else(|| num(&info["commentCount"]))
    } else if discussion_json["total"].as_u64().is_some_and(|n| n > 0) {
        discussion_json["total"].as_u64().unwrap_or(0)
    } else {
        num(&info["commentCount"])
    };

    let can_copy_link = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    let blocks = project_blocks(article, preview_text, media_images);
    let attachments = if loaded {
        project_attachments(article, media_images)
    } else {
        Vec::new()
    };
    let orig = if loaded {
        project_orig(&article["orig"], media_images)
    } else {
        None
    };

    let frame = if discussion_json["frame"].is_object() {
        discussion_json["frame"].clone()
    } else {
        json!({
            "x": 0.0,
            "y": 0.0,
            "width": 0.0,
            "height": 0.0,
            "top": 0.0,
            "bottom": 0.0,
        })
    };

    json!({
        "frame": frame,
        "id": id,
        "isArticle": is_article,
        "loaded": loaded,
        "title": title,
        "previewText": preview_text,
        "authorMid": author_mid,
        "authorName": author_name,
        "authorAvatarAsset": author_avatar_asset,
        "authorFollowing": author_following,
        "isAuthorSelf": is_author_self,
        "pubTimeLabel": s(&info["pubTimeLabel"]),
        "likeCount": num(&info["likeCount"]),
        "liked": info["liked"] == true,
        "commentCount": comment_count,
        "forwardCount": num(&info["forwardCount"]),
        "canCopyLink": can_copy_link,
        "blocks": blocks,
        "attachments": attachments,
        "orig": orig,
        "discussion": discussion_json,
        "loading": loading,
        "pending": pending,
        "authenticated": is_signed_in(auth),
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

/// Resolves a closed-enum `DynamicActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_dynamic_action(
    op: &DynamicActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
) -> Action {
    let article = &page.extra["article"];
    let info = merged_info(page, route);

    match op {
        DynamicActionOp::OpenAuthor { mid } => {
            let trimmed = mid.trim();
            if trimmed.is_empty() || trimmed == "0" || !trimmed.bytes().all(|b| b.is_ascii_digit())
            {
                return Action::None;
            }
            Action::Go(Route::new("space", json!({ "mid": trimmed })))
        }
        DynamicActionOp::ToggleFollowAuthor { follow } => {
            let author_mid_num = num(&info["authorMid"]);
            if author_mid_num == 0 {
                return Action::None;
            }
            let self_mid = num(&auth["user"]["id"]);
            if self_mid != 0 && self_mid == author_mid_num {
                return Action::None;
            }
            if !is_signed_in(auth) {
                return Action::Go(Route::root("login"));
            }
            let target_mid = if info["authorMid"].is_u64() {
                info["authorMid"].clone()
            } else {
                Value::String(decimal_id(&info["authorMid"]))
            };
            let action = if *follow { "follow" } else { "unfollow" };
            Action::Run(
                "video.interact",
                json!({ "targetMid": target_mid, "action": action }),
            )
        }
        DynamicActionOp::ToggleLike { liked } => {
            let id = decimal_id(&info["id"]);
            if id.is_empty() {
                return Action::None;
            }
            if !is_signed_in(auth) {
                return Action::Go(Route::root("login"));
            }
            Action::Run("dynamic.like", json!({ "dynamicId": id, "like": *liked }))
        }
        DynamicActionOp::CopyLink => {
            let id = decimal_id(&info["id"]);
            copy_dynamic_link_action(&id)
        }
        DynamicActionOp::OpenImage { index, orig } => {
            if !article.is_object() {
                return Action::None;
            }
            if *orig {
                let orig_obj = &article["orig"];
                if !orig_obj.is_object() {
                    return Action::None;
                }
                let orig_id = if num(&orig_obj["id"]) > 0 {
                    &orig_obj["id"]
                } else {
                    &info["id"]
                };
                return image_route_action(
                    list(&orig_obj["images"]),
                    *index,
                    orig_id,
                    s(&orig_obj["title"]),
                );
            }
            let images = collect_article_images(article);
            image_route_action(&images, *index, &info["id"], s(&info["title"]))
        }
        DynamicActionOp::OpenAttachment {
            attachment_index,
            orig,
        } => {
            if !article.is_object() {
                return Action::None;
            }
            let target = if *orig { &article["orig"] } else { article };
            if !target.is_object() {
                return Action::None;
            }
            resolve_attachment_action(target, *attachment_index)
        }
        DynamicActionOp::OpenOrig => {
            if !article.is_object()
                || !article["orig"].is_object()
                || article["orig"]["deleted"] == true
            {
                return Action::None;
            }
            dynamic_detail_action(&article["orig"])
        }
        DynamicActionOp::OpenRichLink {
            block_index,
            url_index,
            orig,
        } => {
            if *orig {
                if !article.is_object() || !article["orig"].is_object() {
                    return Action::None;
                }
                let text = article["orig"]["text"].as_str().unwrap_or_default();
                return resolve_rich_url_at_index(text, *url_index);
            }
            let preview = info["previewText"].as_str().unwrap_or_default();
            let Some(text) = extract_block_text(article, preview, *block_index) else {
                return Action::None;
            };
            resolve_rich_url_at_index(text, *url_index)
        }
        DynamicActionOp::Refresh => Action::Refresh,
        DynamicActionOp::GoLogin => Action::Go(Route::root("login")),
        DynamicActionOp::Back => Action::Back,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_auth(uid: u64) -> Value {
        json!({
            "status": "authenticated",
            "user": { "id": uid, "name": "Tester" }
        })
    }

    fn guest_auth() -> Value {
        json!({ "status": "guest" })
    }

    #[test]
    fn dynamic_detail_projection_maps_all_article_blocks_and_masks_urls() {
        let mut media = MediaImageStore::new();
        let route = Route::new(
            "article",
            json!({
                "dynamicId": "900100200",
                "previewText": "seed preview"
            }),
        );
        let mut page = Page::default();
        page.extra = json!({
            "article": {
                "id": "900100200",
                "title": "Acoustic Recording Notes",
                "authorMid": "10001",
                "authorName": "Live Studio",
                "authorAvatarUrl": "http://127.0.0.1:18080/media/avatar-1",
                "pubTimeLabel": "2026-12-13 20:00",
                "following": true,
                "likeCount": 92,
                "liked": true,
                "commentCount": 19,
                "forwardCount": 6,
                "emotes": [
                    { "text": "[doge]", "url": "http://127.0.0.1:18080/media/doge", "size": 1 }
                ],
                "mentions": { "Alice": "20002" },
                "blocks": [
                    { "kind": "heading", "text": "Part 1" },
                    { "kind": "text", "text": "Hello @Alice [doge] https://www.bilibili.com/read/cv1" },
                    { "kind": "quote", "text": "Keep room tone natural." },
                    { "kind": "list", "ordered": true, "items": ["Mic A", "Mic B"] },
                    {
                        "kind": "image",
                        "url": "http://127.0.0.1:18080/media/photo-1",
                        "width": 1280,
                        "height": 720,
                        "caption": "Booth setup"
                    },
                    {
                        "kind": "image",
                        "url": "http://127.0.0.1:18080/media/photo-2",
                        "width": 800,
                        "height": 600,
                        "caption": "Mixer"
                    },
                    { "kind": "code", "content": "{\"rate\":48000}" },
                    { "kind": "divider" }
                ],
                "video": {
                    "bvid": "BV1TEST00001",
                    "aid": 42,
                    "title": "Session Clip",
                    "coverUrl": "http://127.0.0.1:18080/media/cover-1",
                    "durationMs": 120000,
                    "playCount": 5000,
                    "authorName": "Live Studio",
                    "authorId": "10001"
                },
                "orig": {
                    "id": "800100100",
                    "authorMid": "30003",
                    "authorName": "Origin Author",
                    "text": "Check https://example.com/notes",
                    "images": [
                        { "url": "http://127.0.0.1:18080/media/orig-1", "width": 640, "height": 480 }
                    ]
                }
            },
            "comments": { "total": 25 }
        });

        let discussion = json!({
            "frame": { "x": 0.0, "y": 0.0, "width": 1280.0, "height": 800.0, "top": 0.0, "bottom": 0.0 },
            "targetKey": "900100200",
            "total": 25
        });

        let proj = dynamic_detail_projection(
            &route,
            &page,
            &signed_auth(99999),
            discussion,
            false,
            false,
            false,
            12.0,
            3,
            &mut media,
        );

        let serialized = proj.to_string();
        assert!(!serialized.contains("127.0.0.1"));
        assert_eq!(proj["id"], "900100200");
        assert_eq!(proj["isArticle"], true);
        assert_eq!(proj["loaded"], true);
        assert_eq!(proj["canCopyLink"], true);
        assert_eq!(proj["authorFollowing"], true);
        assert_eq!(proj["isAuthorSelf"], false);
        assert_eq!(proj["commentCount"], 25);
        assert!(
            proj["authorAvatarAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );

        let blocks = proj["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 8);
        assert_eq!(blocks[0]["kind"], "heading");
        assert_eq!(blocks[1]["kind"], "text");
        assert_eq!(blocks[1]["emotes"][0]["text"], "[doge]");
        assert!(
            blocks[1]["emotes"][0]["assetKey"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert_eq!(blocks[1]["mentions"]["Alice"], "20002");
        assert_eq!(blocks[2]["kind"], "quote");
        assert_eq!(blocks[3]["kind"], "list");
        assert_eq!(blocks[3]["ordered"], true);
        assert_eq!(blocks[4]["kind"], "image");
        assert_eq!(blocks[4]["galleryIndex"], 0);
        assert_eq!(blocks[5]["kind"], "image");
        assert_eq!(blocks[5]["galleryIndex"], 1);
        assert_eq!(blocks[6]["kind"], "code");
        assert_eq!(blocks[7]["kind"], "divider");

        assert_eq!(proj["attachments"].as_array().unwrap().len(), 1);
        assert_eq!(proj["attachments"][0]["kind"], "video");
        assert_eq!(proj["orig"]["id"], "800100100");
        assert_eq!(proj["discussion"]["targetKey"], "900100200");
    }

    #[test]
    fn dynamic_detail_projection_synthesizes_fallback_text_and_images_when_blocks_empty() {
        let mut media = MediaImageStore::new();
        let route = Route::new(
            "dynamic",
            json!({
                "dynamicId": "777888999",
                "previewText": "Fallback preview https://example.com/fallback",
                "authorMid": "55555",
                "authorName": "Seed Author"
            }),
        );
        let mut page = Page::default();
        page.extra = json!({
            "article": {
                "id": "777888999",
                "images": [
                    { "url": "https://i0.hdslb.com/a.jpg", "width": 500, "height": 500, "caption": "Pic 1" }
                ]
            }
        });

        let proj = dynamic_detail_projection(
            &route,
            &page,
            &signed_auth(55555),
            json!({}),
            false,
            false,
            true,
            0.0,
            0,
            &mut media,
        );

        assert_eq!(proj["isArticle"], false);
        assert_eq!(proj["isAuthorSelf"], true);
        let blocks = proj["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["kind"], "text");
        assert_eq!(
            blocks[0]["text"],
            "Fallback preview https://example.com/fallback"
        );
        assert_eq!(blocks[1]["kind"], "image");
        assert_eq!(blocks[1]["galleryIndex"], 0);
        assert!(blocks[1]["assetKey"].as_str().unwrap().starts_with("m:"));
    }

    #[test]
    fn resolve_dynamic_action_enforces_authoritative_checks() {
        let route = Route::new("dynamic", json!({ "dynamicId": "123456789" }));
        let mut page = Page::default();
        page.extra = json!({
            "article": {
                "id": "123456789",
                "title": "Sample",
                "authorMid": "10001",
                "blocks": [
                    { "kind": "text", "text": "Read https://www.bilibili.com/read/cv99 and https://example.org/doc" },
                    { "kind": "image", "url": "https://i0.hdslb.com/p0.jpg", "width": 800, "height": 600 }
                ],
                "images": [
                    { "url": "https://i0.hdslb.com/p1.jpg", "width": 600, "height": 600 }
                ],
                "video": {
                    "bvid": "BV1ABCD12345",
                    "authorId": "10001",
                    "title": "Attached Clip"
                },
                "orig": {
                    "id": "999000111",
                    "authorMid": "20002",
                    "authorName": "Orig User",
                    "text": "Source https://example.com/orig",
                    "images": [
                        { "url": "https://i0.hdslb.com/orig0.jpg", "width": 400, "height": 400 }
                    ],
                    "live": {
                        "roomId": 8888,
                        "title": "Orig Live"
                    }
                }
            }
        });

        let authed = signed_auth(99999);
        let guest = guest_auth();
        let own = signed_auth(10001);

        // Follow checks: guest -> login, self -> None, authed -> video.interact
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::ToggleFollowAuthor { follow: true },
                &route,
                &page,
                &guest
            ),
            Action::Go(Route::root("login"))
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::ToggleFollowAuthor { follow: true },
                &route,
                &page,
                &own
            ),
            Action::None
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::ToggleFollowAuthor { follow: false },
                &route,
                &page,
                &authed
            ),
            Action::Run(
                "video.interact",
                json!({ "targetMid": "10001", "action": "unfollow" })
            )
        );

        // Like checks
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::ToggleLike { liked: true },
                &route,
                &page,
                &guest
            ),
            Action::Go(Route::root("login"))
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::ToggleLike { liked: true },
                &route,
                &page,
                &authed
            ),
            Action::Run(
                "dynamic.like",
                json!({ "dynamicId": "123456789", "like": true })
            )
        );

        // CopyLink
        assert_eq!(
            resolve_dynamic_action(&DynamicActionOp::CopyLink, &route, &page, &authed),
            Action::Run(
                "ui.copy",
                json!({ "text": "https://t.bilibili.com/123456789" })
            )
        );

        // OpenImage: block image 0, appended image 1, orig image 0, out-of-bounds
        match resolve_dynamic_action(
            &DynamicActionOp::OpenImage {
                index: 1,
                orig: false,
            },
            &route,
            &page,
            &authed,
        ) {
            Action::Go(r) => {
                assert_eq!(r.name, "image");
                assert_eq!(r.params["index"], 1);
                assert_eq!(r.params["url"], "https://i0.hdslb.com/p1.jpg");
            }
            other => panic!("expected image route, got {other:?}"),
        }
        match resolve_dynamic_action(
            &DynamicActionOp::OpenImage {
                index: 0,
                orig: true,
            },
            &route,
            &page,
            &authed,
        ) {
            Action::Go(r) => {
                assert_eq!(r.name, "image");
                assert_eq!(r.params["url"], "https://i0.hdslb.com/orig0.jpg");
            }
            other => panic!("expected orig image route, got {other:?}"),
        }
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenImage {
                    index: 9,
                    orig: false
                },
                &route,
                &page,
                &authed
            ),
            Action::None
        );

        // OpenAttachment: main video and orig live
        match resolve_dynamic_action(
            &DynamicActionOp::OpenAttachment {
                attachment_index: 0,
                orig: false,
            },
            &route,
            &page,
            &authed,
        ) {
            Action::Go(r) => {
                assert_eq!(r.name, "detail");
                assert_eq!(r.params["videoId"], "BV1ABCD12345");
            }
            other => panic!("expected video detail route, got {other:?}"),
        }
        match resolve_dynamic_action(
            &DynamicActionOp::OpenAttachment {
                attachment_index: 0,
                orig: true,
            },
            &route,
            &page,
            &authed,
        ) {
            Action::Go(r) => {
                assert_eq!(r.name, "live");
                assert_eq!(r.params["roomId"], 8888);
            }
            other => panic!("expected orig live route, got {other:?}"),
        }

        // OpenOrig
        match resolve_dynamic_action(&DynamicActionOp::OpenOrig, &route, &page, &authed) {
            Action::Go(r) => {
                assert_eq!(r.name, "dynamic");
                assert_eq!(r.params["dynamicId"], "999000111");
            }
            other => panic!("expected orig dynamic route, got {other:?}"),
        }

        // OpenRichLink: trusted bilibili -> openUrl, external -> copy, orig -> copy, oob -> None
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenRichLink {
                    block_index: 0,
                    url_index: 0,
                    orig: false
                },
                &route,
                &page,
                &authed
            ),
            Action::Run(
                "ui.openUrl",
                json!({ "url": "https://www.bilibili.com/read/cv99" })
            )
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenRichLink {
                    block_index: 0,
                    url_index: 1,
                    orig: false
                },
                &route,
                &page,
                &authed
            ),
            Action::Run("ui.copy", json!({ "text": "https://example.org/doc" }))
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenRichLink {
                    block_index: 0,
                    url_index: 0,
                    orig: true
                },
                &route,
                &page,
                &authed
            ),
            Action::Run("ui.copy", json!({ "text": "https://example.com/orig" }))
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenRichLink {
                    block_index: 5,
                    url_index: 0,
                    orig: false
                },
                &route,
                &page,
                &authed
            ),
            Action::None
        );

        // OpenAuthor / Refresh / GoLogin / Back
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenAuthor {
                    mid: "20002".into()
                },
                &route,
                &page,
                &authed
            ),
            Action::Go(Route::new("space", json!({ "mid": "20002" })))
        );
        assert_eq!(
            resolve_dynamic_action(
                &DynamicActionOp::OpenAuthor { mid: "0".into() },
                &route,
                &page,
                &authed
            ),
            Action::None
        );
        assert_eq!(
            resolve_dynamic_action(&DynamicActionOp::Refresh, &route, &page, &authed),
            Action::Refresh
        );
        assert_eq!(
            resolve_dynamic_action(&DynamicActionOp::GoLogin, &route, &page, &authed),
            Action::Go(Route::root("login"))
        );
        assert_eq!(
            resolve_dynamic_action(&DynamicActionOp::Back, &route, &page, &authed),
            Action::Back
        );
    }
}
