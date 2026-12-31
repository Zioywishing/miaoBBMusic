//! Read-only data projection and host-authoritative action resolution for `Messages`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::MessageActionOp},
    model::{Action, Page, Route},
};

use super::{cover, decimal_id, list, normalize_timestamp_ms, num, s};

fn message_row_business_id(item: &Value) -> Option<String> {
    let raw = decimal_id(&item["id"]);
    if !raw.is_empty() {
        return Some(raw);
    }
    let rpid = decimal_id(&item["target"]["rpid"]);
    if !rpid.is_empty() {
        return Some(format!("rpid:{rpid}"));
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn messages_projection(
    route: &Route,
    auth: &Value,
    page: &Page,
    inbox_counts: &Value,
    loading: bool,
    pending: bool,
    appending: bool,
    coarse: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let authenticated = auth["status"] == "authenticated" && page.extra["authRequired"] != true;
    let tab = match s(&route.params["tab"]) {
        "at" => "at",
        "like" => "like",
        "system" => "system",
        _ => "reply",
    };
    let counts = json!({
        "reply": num(&inbox_counts["reply"]),
        "at": num(&inbox_counts["at"]),
        "like": num(&inbox_counts["like"]),
        "system": num(&inbox_counts["system"]),
    });
    let raw_items = list(&page.extra["items"]);
    let mut items = Vec::with_capacity(page.messages.len().min(raw_items.len()));
    for (index, (binding, item)) in page.messages.iter().zip(raw_items).enumerate() {
        let system = binding.system;
        let title = if system {
            let t = s(&item["title"]);
            if t.is_empty() {
                binding.title_fallback.as_str()
            } else {
                t
            }
        } else {
            s(&item["actorName"])
        };
        let avatar_asset = if system {
            String::new()
        } else {
            media_images.register_asset(s(&item["actorAvatarResourceId"]))
        };
        let avatar_fallback = if title.is_empty() { "B" } else { title };
        let thumb_asset = if system {
            String::new()
        } else {
            media_images.register_asset(cover(&item["target"]))
        };
        let body_action = match binding.body(item) {
            Action::None => "none",
            Action::Run("ui.control", ref v) if v["kind"] == "messageNotice" => "unsupported",
            _ => "open",
        };
        let controls: Vec<Value> = binding
            .controls(item)
            .enumerate()
            .map(|(control_index, (_label, icon, active, _action))| {
                let kind = if matches!(icon, "like" | "liked" | "thumb-up") {
                    "like"
                } else {
                    "reply"
                };
                json!({
                    "controlIndex": control_index,
                    "kind": kind,
                    "active": active,
                })
            })
            .collect();
        let row_id = message_row_business_id(item).unwrap_or_else(|| format!("{tab}:{index}"));
        items.push(json!({
            "index": index,
            "id": row_id,
            "system": system,
            "title": title,
            "summary": if system { "" } else { binding.summary.as_str() },
            "avatarAsset": avatar_asset,
            "avatarFallback": avatar_fallback,
            "thumbAsset": thumb_asset,
            "timeMs": normalize_timestamp_ms(&item["time"]),
            "content": s(&item["content"]),
            "quote": if system { "" } else { s(&item["sourceExcerpt"]) },
            "canOpenActor": !system && binding.actor(item) != Action::None,
            "bodyAction": body_action,
            "canOpenCover": !system && binding.cover(item) != Action::None,
            "controls": controls,
        }));
    }

    json!({
        "authenticated": authenticated,
        "tab": tab,
        "counts": counts,
        "loading": loading,
        "pending": pending,
        "appending": appending,
        "hasMore": page.next.is_some(),
        "coarse": coarse,
        "items": items,
    })
}

pub(crate) fn resolve_message_action(op: &MessageActionOp, page: &Page) -> Action {
    match op {
        MessageActionOp::Body { index } => {
            let Some(binding) = page.messages.get(*index) else {
                return Action::None;
            };
            let Some(item) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            binding.body(item)
        }
        MessageActionOp::Actor { index } => {
            let Some(binding) = page.messages.get(*index) else {
                return Action::None;
            };
            let Some(item) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            binding.actor(item)
        }
        MessageActionOp::Cover { index } => {
            let Some(binding) = page.messages.get(*index) else {
                return Action::None;
            };
            let Some(item) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            binding.cover(item)
        }
        MessageActionOp::Control {
            item_id,
            control_index,
        } => {
            let target_id = item_id.trim();
            if target_id.is_empty() {
                return Action::None;
            }
            let items = list(&page.extra["items"]);
            let resolved_index = if let Some(pos) = items
                .iter()
                .position(|item| message_row_business_id(item).as_deref() == Some(target_id))
            {
                pos
            } else if let Some((prefix, suffix)) = target_id.split_once(':')
                && matches!(prefix, "reply" | "at" | "like" | "system")
                && let Ok(fallback_idx) = suffix.parse::<usize>()
                && suffix == fallback_idx.to_string()
                && items
                    .get(fallback_idx)
                    .is_some_and(|item| message_row_business_id(item).is_none())
            {
                fallback_idx
            } else {
                return Action::None;
            };
            let Some(binding) = page.messages.get(resolved_index) else {
                return Action::None;
            };
            let Some(item) = items.get(resolved_index) else {
                return Action::None;
            };
            binding
                .controls(item)
                .nth(*control_index)
                .map_or(Action::None, |(_, _, _, action)| action)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_control_resolves_by_stable_item_id_after_list_prepend() {
        let binding: crate::library::MessageBinding = serde_json::from_value(json!({
            "system": false,
            "titleFallback": "",
            "summary": "replied",
            "actor": "actor",
            "body": "detail",
            "cover": "detail",
            "controls": [{
                "action": "like",
                "label": "like",
                "icon": "like",
                "selectedLabel": "liked",
                "selectedIcon": "liked"
            }],
            "post": null,
            "parent": true,
            "root": true,
            "includeOid": false,
            "includeType": false
        }))
        .unwrap();

        let notice_binding: crate::library::MessageBinding = serde_json::from_value(json!({
            "system": false,
            "titleFallback": "",
            "summary": "unsupported",
            "actor": "none",
            "body": "notice",
            "cover": "none",
            "controls": [],
            "post": null,
            "parent": false,
            "root": false,
            "includeOid": false,
            "includeType": false
        }))
        .unwrap();

        let mut page = Page::default();
        page.messages = vec![binding.clone(), binding, notice_binding];
        page.extra = json!({
            "items": [
                {
                    "id": 2002,
                    "time": 1_700_000_100,
                    "actorName": "ActorNew",
                    "content": "New reply",
                    "target": { "bvid": "BV1NEW", "aid": 22, "oidStr": "22", "replyType": 1, "rpid": 9002, "rootRpid": 9002, "liked": false }
                },
                {
                    "id": 1001,
                    "time": 1_700_000_000_000_u64,
                    "actorName": "ActorOld",
                    "content": "Old reply",
                    "target": { "bvid": "BV1OLD", "aid": 11, "oidStr": "11", "replyType": 1, "rpid": 9001, "rootRpid": 9001, "liked": false }
                },
                {
                    "actorName": "NoticeActor",
                    "content": "Unsupported item",
                    "target": {}
                }
            ]
        });

        let mut media = MediaImageStore::new();
        let proj = messages_projection(
            &Route::new("messages", json!({ "tab": "reply" })),
            &json!({ "status": "authenticated" }),
            &page,
            &json!({}),
            false,
            false,
            false,
            false,
            &mut media,
        );
        assert!(proj.get("unsupportedNotice").is_none());
        assert_eq!(proj["items"][0]["id"], "2002");
        assert_eq!(proj["items"][0]["timeMs"], 1_700_000_100_000_u64);
        assert_eq!(proj["items"][0]["bodyAction"], "open");
        assert_eq!(
            proj["items"][0]["controls"][0],
            json!({ "controlIndex": 0, "kind": "like", "active": false })
        );
        assert_eq!(proj["items"][1]["id"], "1001");
        assert_eq!(proj["items"][1]["timeMs"], 1_700_000_000_000_u64);
        assert_eq!(proj["items"][2]["id"], "reply:2");
        assert_eq!(proj["items"][2]["timeMs"], 0);
        assert_eq!(proj["items"][2]["bodyAction"], "unsupported");

        // Exact stable item_id="1001" targets rpid 9001 (index 1), not 9002.
        let liked = resolve_message_action(
            &MessageActionOp::Control {
                item_id: "1001".into(),
                control_index: 0,
            },
            &page,
        );
        assert!(matches!(
            liked,
            Action::Run("comments.like", ref payload)
                if payload["rpid"] == 9001 && payload["videoId"] == "BV1OLD" && payload["liked"] == true
        ));

        // Fallback syntax cannot target rows that have a business ID.
        let spoofed = resolve_message_action(
            &MessageActionOp::Control {
                item_id: "reply:0".into(),
                control_index: 0,
            },
            &page,
        );
        assert_eq!(spoofed, Action::None);

        // Non-existent item_id returns Action::None.
        let missing = resolve_message_action(
            &MessageActionOp::Control {
                item_id: "9999".into(),
                control_index: 0,
            },
            &page,
        );
        assert_eq!(missing, Action::None);
    }
}
