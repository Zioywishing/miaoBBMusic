//! Read-only data projection and host-authoritative action resolution for `Login`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::LoginActionOp},
    model::{Action, Page},
};

use super::{decimal_id, s};

pub(super) fn login_generation_payload(page: &Page) -> Value {
    page.account
        .generation
        .map_or_else(|| json!({}), |n| json!({"loginGeneration": n.to_string()}))
}

pub(crate) fn login_qr(page: &Page) -> Option<&str> {
    let image = page.account.qr.as_deref()?;
    (page.extra["auth"]["status"] == "waiting" && !image.is_empty()).then_some(image)
}

pub(crate) fn login_projection(
    auth: &Value,
    settings: &Value,
    page: &Page,
    loading: bool,
    pending: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let effective_auth = if page.extra["auth"].is_object() {
        &page.extra["auth"]
    } else {
        auth
    };
    let user = &effective_auth["user"];
    let status = s(&effective_auth["status"]);
    let display = {
        let d = s(&user["displayName"]);
        if d.is_empty() {
            s(&user["name"])
        } else {
            d
        }
    };
    let uid = decimal_id(&user["id"]);
    let avatar_asset = media_images.register_asset(s(&user["avatarResourceId"]));
    let qr_opt = login_qr(page);
    let qr_asset = qr_opt
        .map(|qr| media_images.register_asset(qr))
        .unwrap_or_default();

    json!({
        "status": status,
        "sessionExpired": settings["sessionExpired"] == true,
        "pending": pending,
        "loading": loading,
        "authenticated": auth["status"] == "authenticated",
        "hasQr": qr_opt.is_some(),
        "qrAsset": qr_asset,
        "error": s(&page.extra["error"]),
        "user": {
            "name": display,
            "uid": uid,
            "mid": uid,
            "avatarAsset": avatar_asset,
        },
    })
}

pub(crate) fn resolve_login_action(op: &LoginActionOp, page: &Page) -> Action {
    match op {
        LoginActionOp::StartQr => Action::Run("auth.startQrLogin", login_generation_payload(page)),
        LoginActionOp::PollQr => Action::Run("auth.pollQrLogin", login_generation_payload(page)),
        LoginActionOp::Logout => Action::Run("auth.logout", login_generation_payload(page)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_qr_blocks_are_ignored_when_login_expires() {
        let mut page = Page {
            account: crate::model::AccountResources {
                qr: Some("qr1".into()),
                generation: Some(42),
            },
            extra: json!({"auth": {"status": "waiting"}}),
            ..Page::default()
        };
        assert!(login_qr(&page).is_some());
        assert_eq!(
            resolve_login_action(&LoginActionOp::Logout, &page),
            Action::Run("auth.logout", json!({ "loginGeneration": "42" }))
        );
        page.extra["auth"]["status"] = json!("expired");
        assert!(login_qr(&page).is_none());
        page.extra["auth"]["status"] = json!("waiting");
        page.account.qr = Some(String::new());
        assert!(login_qr(&page).is_none());
    }
}
