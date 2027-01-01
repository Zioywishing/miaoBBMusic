//! Read-only data projection for the `Me` profile overview page.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{bindings::media_image::MediaImageStore, model::Page};

use super::s;

pub(crate) fn me_projection(
    auth: &Value,
    page: &Page,
    media_images: &mut MediaImageStore,
) -> Value {
    let guest = auth["status"] != "authenticated";
    let user = &auth["user"];
    let name = if guest {
        String::new()
    } else {
        s(&user["name"]).to_owned()
    };
    let avatar_asset = if guest {
        String::new()
    } else {
        media_images.register_asset(s(&user["avatarResourceId"]))
    };
    let recent: Vec<Value> = crate::library::me_recent_items(page)
        .into_iter()
        .map(|item| {
            let cover_asset = media_images.register_asset(&item.cover_url);
            json!({
                "id": item.id,
                "title": item.title,
                "coverAsset": cover_asset,
                "positionMs": item.position_ms,
                "durationMs": item.duration_ms,
                "target": item.target,
            })
        })
        .collect();
    json!({
        "name": name,
        "avatarAsset": avatar_asset,
        "recent": recent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn me_projection_masks_avatar_and_handles_guest() {
        let mut media = MediaImageStore::new();
        let page = Page::default();

        let guest = me_projection(&json!({ "status": "guest" }), &page, &mut media);
        assert_eq!(guest["name"], "");
        assert_eq!(guest["avatarAsset"], "");
        assert_eq!(guest["recent"], json!([]));

        let auth = json!({
            "status": "authenticated",
            "user": {
                "name": "Tester",
                "avatarResourceId": "http://127.0.0.1:18080/media/avatar"
            }
        });
        let signed = me_projection(&auth, &page, &mut media);
        assert_eq!(signed["name"], "Tester");
        assert!(signed["avatarAsset"].as_str().unwrap().starts_with("m:"));
        assert!(!signed.to_string().contains("127.0.0.1"));
    }
}
