//! Read-only data projections and host-authoritative action resolution for
//! `Home` and `Ranking` feeds, plus shared video card helpers reused by `Search`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{Program, media_image::MediaImageStore, ui_intents::FeedActionOp},
    catalog::{self, FeedPlan},
    model::{Action, Card, Page, Route},
};

use super::{num, project_issues, s};

fn duration_ms_from_badge(badge: &str) -> u64 {
    let mut seconds = 0_u64;
    let mut count = 0;
    for part in badge.trim().split(':') {
        let Ok(n) = part.parse::<u64>() else {
            return 0;
        };
        seconds = seconds.saturating_mul(60).saturating_add(n);
        count += 1;
    }
    if matches!(count, 2 | 3) {
        seconds.saturating_mul(1000)
    } else {
        0
    }
}

fn publication_ts(item: &Value) -> Option<i64> {
    ["pubdate", "pubTs"].iter().find_map(|key| {
        let v = &item[*key];
        v.as_i64().or_else(|| s(v).parse().ok()).filter(|&n| n > 0)
    })
}

pub(crate) fn project_feed_card(
    index: usize,
    card: &Card,
    ranked: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let params = match &card.action {
        Action::Go(route) | Action::Replace(route) if route.name == "detail" => &route.params,
        _ => &Value::Null,
    };
    let item = &params["tile"];
    let media_key = s(&params["videoId"]).to_owned();
    let cover_asset = media_images.register_asset(&card.cover);
    let author = if !item.is_object() {
        card.meta.as_str()
    } else {
        s(&item["creator"])
    };
    let author_id = item["authorId"]
        .as_u64()
        .or_else(|| s(&item["authorId"]).parse().ok())
        .filter(|&n| n != 0)
        .map(|n| n.to_string())
        .unwrap_or_default();
    let play_count = item["playCount"].as_u64();
    let duration_ms = item["durationMs"]
        .as_u64()
        .unwrap_or_else(|| duration_ms_from_badge(&card.badge));
    let publish_ts = publication_ts(item);
    let progress = item["progressPercent"]
        .as_f64()
        .map(|v| (v.clamp(0.0, 100.0) / 100.0) as f32)
        .filter(|&p| p > 0.0);
    let editorial_note = if ranked {
        s(&item["editorialNote"]).to_owned()
    } else {
        String::new()
    };
    let can_open_menu = !matches!(card.action, Action::None) && !media_key.is_empty();
    let aid = item["aid"]
        .as_u64()
        .or_else(|| s(&item["aid"]).parse().ok())
        .filter(|&n| n > 0);
    json!({
        "index": index,
        "mediaKey": media_key,
        "aid": aid,
        "coverAsset": cover_asset,
        "title": card.title,
        "author": author,
        "authorId": author_id,
        "playCount": play_count,
        "durationMs": duration_ms,
        "publishTs": publish_ts,
        "progress": progress,
        "editorialNote": editorial_note,
        "rank": if ranked { Some(index + 1) } else { None },
        "canOpenMenu": can_open_menu,
    })
}

pub(crate) fn card_menu_item_payload(page: &Page, video_id: &str) -> Option<Value> {
    let target = video_id.trim();
    if target.is_empty() {
        return None;
    }
    let card = page.cards().iter().find(|card| match &card.action {
        Action::Go(r) | Action::Replace(r) if r.name == "detail" => {
            s(&r.params["videoId"]) == target
        }
        _ => false,
    })?;
    let (Action::Go(r) | Action::Replace(r)) = &card.action else {
        return None;
    };
    let params = &r.params;
    let item = &params["tile"];
    let bvid = s(&item["bvid"]);
    let author_id = if item["authorId"].is_null() {
        &params["authorId"]
    } else {
        &item["authorId"]
    };
    let part_id = if item["partId"].is_null() {
        &params["partId"]
    } else {
        &item["partId"]
    };
    Some(json!({
        "videoId": target,
        "bvid": if bvid.is_empty() { target } else { bvid },
        "aid": item["aid"],
        "partId": part_id,
        "title": card.title,
        "authorName": item["creator"],
        "authorId": author_id,
        "coverUrl": card.cover,
        "durationMs": item["durationMs"]
            .as_u64()
            .unwrap_or_else(|| duration_ms_from_badge(&card.badge)),
    }))
}

pub(crate) fn resolve_card_menu_op(
    op: &crate::bindings::ui_intents::CardMenuOp,
    page: &Page,
) -> Action {
    use crate::bindings::ui_intents::CardMenuOp;
    let video_id = match op {
        CardMenuOp::QueryFacts { video_id }
        | CardMenuOp::QueueNext { video_id }
        | CardMenuOp::Enqueue { video_id }
        | CardMenuOp::AddWatchLater { video_id, .. }
        | CardMenuOp::RemoveWatchLater { video_id, .. }
        | CardMenuOp::BlockAuthor { video_id }
        | CardMenuOp::UnblockAuthor { video_id } => video_id,
    };
    let Some(item) = card_menu_item_payload(page, video_id) else {
        return Action::None;
    };
    resolve_card_menu_op_from_item(op, &item)
}

pub(crate) fn resolve_card_menu_op_from_item(
    op: &crate::bindings::ui_intents::CardMenuOp,
    item: &Value,
) -> Action {
    use crate::bindings::ui_intents::CardMenuOp;
    let mid = item["authorId"]
        .as_u64()
        .or_else(|| s(&item["authorId"]).parse().ok())
        .filter(|&n| n > 0);
    let item_aid = item["aid"]
        .as_u64()
        .or_else(|| s(&item["aid"]).parse().ok())
        .filter(|&n| n > 0);
    let queued = || {
        json!({
            "videoId": item["videoId"],
            "partId": item["partId"],
            "title": item["title"],
            "authorName": item["authorName"],
            "authorId": mid,
            "coverId": item["coverUrl"],
            "durationMs": item["durationMs"],
        })
    };
    match op {
        CardMenuOp::QueryFacts { .. } => Action::None,
        CardMenuOp::QueueNext { .. } => Action::Run("queue.insertNext", queued()),
        CardMenuOp::Enqueue { .. } => Action::Run("ui.enqueueAll", json!({ "items": [queued()] })),
        CardMenuOp::AddWatchLater { aid, .. } => Action::Run(
            "watchLater.add",
            json!({
                "videoId": item["videoId"],
                "bvid": item["bvid"],
                "aid": item_aid.or(*aid),
            }),
        ),
        CardMenuOp::RemoveWatchLater { aid, .. } => Action::Run(
            "watchLater.remove",
            json!({
                "videoId": item["videoId"],
                "aid": item_aid.or(*aid),
            }),
        ),
        CardMenuOp::BlockAuthor { .. } => {
            let Some(mid) = mid else {
                return Action::None;
            };
            let author_name = s(&item["authorName"]);
            let name = if author_name.is_empty() {
                format!("UID {mid}")
            } else {
                author_name.to_owned()
            };
            Action::Run("blocklist.addUp", json!({ "mid": mid, "name": name }))
        }
        CardMenuOp::UnblockAuthor { .. } => {
            let Some(mid) = mid else {
                return Action::None;
            };
            Action::Run("blocklist.removeUp", json!({ "mid": mid }))
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn home_projection(
    program: &Program,
    route: &Route,
    page: &Page,
    settings: &Value,
    loading: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let plan: Option<FeedPlan> = program.feed(&catalog::feed_input(route, settings)).ok();
    let show_categories = plan
        .as_ref()
        .map_or(settings["showHomeCategories"] == true, |p| p.show);
    let empty_message = plan.as_ref().map_or("", |p| p.empty.as_str());
    let mut active_category = String::from("rcmd");
    let categories: Vec<Value> = plan
        .as_ref()
        .map(|p| {
            p.buttons("home")
                .into_iter()
                .map(|b| {
                    let id = match &b.action {
                        Action::Replace(r) => s(&r.params["category"]).to_owned(),
                        _ => String::new(),
                    };
                    if b.active && !id.is_empty() {
                        active_category = id.clone();
                    }
                    json!({
                        "id": id,
                        "label": b.label,
                        "active": b.active,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let cards: Vec<Value> = page
        .cards()
        .iter()
        .enumerate()
        .map(|(i, card)| project_feed_card(i, card, false, media_images))
        .collect();
    let has_cards = !cards.is_empty();
    let is_empty = !has_cards && !loading && page.has_projection() && page.next.is_none();
    json!({
        "showCategories": show_categories,
        "activeCategory": active_category,
        "categories": categories,
        "cards": cards,
        "loading": loading || (!has_cards && !page.has_projection() && page.failure.is_none()),
        "empty": is_empty,
        "hasMore": page.next.is_some(),
        "emptyMessage": empty_message,
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ranking_projection(
    program: &Program,
    route: &Route,
    page: &Page,
    settings: &Value,
    loading: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let plan: Option<FeedPlan> = program.feed(&catalog::feed_input(route, settings)).ok();
    let empty_message = plan.as_ref().map_or("", |p| p.empty.as_str());
    let mut active_board = String::from("popular");
    let boards: Vec<Value> = plan
        .as_ref()
        .map(|p| {
            p.buttons("ranking")
                .into_iter()
                .map(|b| {
                    let id = match &b.action {
                        Action::Replace(r) => s(&r.params["board"]).to_owned(),
                        _ => String::new(),
                    };
                    if b.active && !id.is_empty() {
                        active_board = id.clone();
                    }
                    json!({
                        "id": id,
                        "label": b.label,
                        "active": b.active,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let cards: Vec<Value> = page
        .cards()
        .iter()
        .enumerate()
        .map(|(i, card)| project_feed_card(i, card, true, media_images))
        .collect();
    let has_cards = !cards.is_empty();
    let initial_loading =
        loading || (!has_cards && !page.has_projection() && page.failure.is_none());
    let is_empty = !has_cards && !initial_loading && page.next.is_none();

    let is_weekly = plan.as_ref().is_some_and(|p| p.picker.is_some()) || active_board == "weekly";
    let mut weekly_issues = Vec::new();
    let mut weekly_loading = false;
    if let Some(picker) = plan.as_ref().and_then(|p| p.picker.as_ref()) {
        if let Some(list) = page.extra["weeklyIssues"]
            .as_array()
            .filter(|list| !list.is_empty())
        {
            let (choices, _) = picker.choices(list);
            for (choice, item) in choices.into_iter().zip(list.iter()) {
                weekly_issues.push(json!({
                    "number": num(&item["number"]),
                    "name": s(&item["name"]),
                    "active": choice.active,
                }));
            }
        } else if loading || !page.has_projection() {
            weekly_loading = true;
        }
    }

    json!({
        "activeBoard": active_board,
        "boards": boards,
        "chartLabel": s(&page.extra["chartLabel"]),
        "isWeekly": is_weekly,
        "weeklyLoading": weekly_loading,
        "weeklyIssues": weekly_issues,
        "cards": cards,
        "loading": initial_loading,
        "empty": is_empty,
        "hasMore": page.next.is_some(),
        "emptyMessage": empty_message,
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

pub(crate) fn resolve_feed_action(op: &FeedActionOp, page: &Page) -> Action {
    match op {
        FeedActionOp::OpenVideo { index } => page
            .cards()
            .get(*index)
            .map_or(Action::None, |card| card.action.clone()),
        FeedActionOp::OpenAuthor { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                Action::Go(Route::new("space", json!({ "mid": parsed })))
            } else {
                Action::None
            }
        }
        FeedActionOp::CardMenu(card_op) => resolve_card_menu_op(card_op, page),
        FeedActionOp::SelectCategory { category } => {
            Action::Replace(Route::new("home", json!({ "category": category })))
        }
        FeedActionOp::SelectBoard { board } => {
            Action::Replace(Route::new("ranking", json!({ "board": board })))
        }
        FeedActionOp::SelectWeeklyIssue {
            weekly_number,
            weekly_name,
        } => Action::Replace(Route::new(
            "ranking",
            json!({
                "board": "weekly",
                "weeklyNumber": weekly_number,
                "weeklyName": weekly_name,
            }),
        )),
        FeedActionOp::PlayChart => Action::Run("ui.playChart", json!({})),
        FeedActionOp::LoadMore => Action::Run("ui.append", json!({})),
        FeedActionOp::Refresh => Action::Refresh,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_projection_masks_urls_and_resolves_tile_menu() {
        let mut store = MediaImageStore::new();
        let params = json!({
            "videoId": "BV123",
            "partId": "42",
            "tile": {
                "aid": 200,
                "creator": "Music Live",
                "authorId": "10001",
                "playCount": 1_257_000,
                "durationMs": 3_901_000,
                "editorialNote": "Editor pick"
            }
        });
        let card = Card {
            title: "Sunny Day Live".into(),
            meta: "display fallback".into(),
            cover: "http://127.0.0.1:18080/media/secret".into(),
            badge: "1:05:01".into(),
            action: Action::Go(Route::new("detail", params.clone())),
        };
        let mut page = Page::default();
        page.clips = Some(vec![card]);
        page.extra = json!({ "chartLabel": "Hot Chart" });
        let script = crate::script::Script::new().unwrap();
        let proj = ranking_projection(
            &script.program(),
            &Route::root("ranking"),
            &page,
            &json!({ "enablePlayQueue": true }),
            false,
            false,
            0.0,
            0,
            &mut store,
        );
        assert_eq!(proj["chartLabel"], "Hot Chart");
        assert!(proj.get("playLabel").is_none());
        assert!(proj.get("summaryText").is_none());
        let projected_card = &proj["cards"][0];
        assert!(
            projected_card["coverAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert!(!projected_card.to_string().contains("127.0.0.1"));
        assert!(projected_card.get("durationText").is_none());
        assert_eq!(projected_card["durationMs"], 3_901_000);
        assert_eq!(projected_card["rank"], 1);
        assert_eq!(projected_card["editorialNote"], "Editor pick");
        assert_eq!(projected_card["mediaKey"], "BV123");

        let Action::Run("queue.insertNext", queued) = resolve_feed_action(
            &FeedActionOp::CardMenu(crate::bindings::ui_intents::CardMenuOp::QueueNext {
                video_id: "BV123".into(),
            }),
            &page,
        ) else {
            panic!("expected queue.insertNext action");
        };
        assert_eq!(queued["videoId"], "BV123");
        assert_eq!(queued["authorId"], 10001);
        assert_eq!(queued["partId"], "42");
        assert_eq!(queued["durationMs"], 3_901_000);
        assert_eq!(queued["coverId"], "http://127.0.0.1:18080/media/secret");
        assert_eq!(
            resolve_feed_action(
                &FeedActionOp::CardMenu(crate::bindings::ui_intents::CardMenuOp::AddWatchLater {
                    video_id: "BV123".into(),
                    aid: None,
                }),
                &page,
            ),
            Action::Run(
                "watchLater.add",
                json!({"videoId": "BV123", "bvid": "BV123", "aid": 200}),
            )
        );
        // A07: Authoritative item_aid MUST override any spoofed client aid.
        assert_eq!(
            resolve_feed_action(
                &FeedActionOp::CardMenu(crate::bindings::ui_intents::CardMenuOp::AddWatchLater {
                    video_id: "BV123".into(),
                    aid: Some(999_999),
                }),
                &page,
            ),
            Action::Run(
                "watchLater.add",
                json!({"videoId": "BV123", "bvid": "BV123", "aid": 200}),
            )
        );
        assert_eq!(
            resolve_feed_action(
                &FeedActionOp::CardMenu(
                    crate::bindings::ui_intents::CardMenuOp::RemoveWatchLater {
                        video_id: "BV123".into(),
                        aid: Some(888_888),
                    }
                ),
                &page,
            ),
            Action::Run("watchLater.remove", json!({"videoId": "BV123", "aid": 200}),)
        );
        assert_eq!(
            resolve_feed_action(
                &FeedActionOp::CardMenu(crate::bindings::ui_intents::CardMenuOp::BlockAuthor {
                    video_id: "BV123".into(),
                }),
                &page,
            ),
            Action::Run(
                "blocklist.addUp",
                json!({"mid": 10001, "name": "Music Live"}),
            )
        );
        assert_eq!(
            resolve_feed_action(
                &FeedActionOp::CardMenu(crate::bindings::ui_intents::CardMenuOp::QueueNext {
                    video_id: "BV_MISSING".into(),
                }),
                &page,
            ),
            Action::None
        );
    }
}
