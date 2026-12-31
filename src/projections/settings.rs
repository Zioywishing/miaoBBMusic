//! Read-only data projection and host-authoritative action resolution for `Settings`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::SettingsActionOp},
    model::{Action, Page, Route},
};

use super::{account::login_generation_payload, decimal_id, list, s};

#[allow(clippy::too_many_arguments)]
pub(crate) fn settings_projection(
    route: &Route,
    auth: &Value,
    settings: &Value,
    page: &Page,
    pending: bool,
    coarse: bool,
    force_dark: bool,
    installed_plugins: &[Value],
    media_images: &mut MediaImageStore,
) -> Value {
    let section = {
        let sec = s(&route.params["section"]);
        if sec.is_empty() {
            s(&route.params["tab"])
        } else {
            sec
        }
    };
    let signed = auth["status"] == "authenticated";
    let user = &auth["user"];
    let name = if signed {
        s(&user["name"]).to_owned()
    } else {
        String::new()
    };
    let uid = if signed {
        decimal_id(&user["id"])
    } else {
        String::new()
    };
    let avatar_asset = if signed {
        media_images.register_asset(s(&user["avatarResourceId"]))
    } else {
        String::new()
    };
    let media_cache_bytes = page.extra["storage"]["mediaCacheBytes"].as_u64();
    let rules = &page.extra["blocklist"];
    let rules_count = rules
        .is_object()
        .then(|| list(&rules["keywords"]).len() + list(&rules["ups"]).len());

    let diagnostics = if matches!(section, "diagnostics" | "about") {
        let data = &page.extra["diagnostics"];
        let ready = data.is_object();
        let build = &settings["buildInfo"];
        let plugins: Vec<Value> = installed_plugins
            .iter()
            .map(|p| {
                json!({
                    "name": s(&p["name"]),
                    "version": s(&p["version"]),
                    "enabled": p["enabled"] == true,
                })
            })
            .collect();
        let counts: [u64; 6] = [
            data["counts"]["folders"].as_u64().unwrap_or_default(),
            data["counts"]["favoriteVideos"].as_u64().unwrap_or_default(),
            data["counts"]["watchHistory"].as_u64().unwrap_or_default(),
            data["counts"]["bookmarks"].as_u64().unwrap_or_default(),
            data["counts"]["audioScenes"].as_u64().unwrap_or_default(),
            data["counts"]["localLyrics"].as_u64().unwrap_or_default(),
        ];
        let storage_bytes = data["storageBytes"].as_u64().unwrap_or_default();
        json!({
            "ready": ready,
            "checking": settings["updateChecking"] == true,
            "hasSummary": ready,
            "appName": s(&data["appName"]),
            "fallbackName": miaobb_native_host::app_name(false),
            "appVersion": s(&data["appVersion"]),
            "platform": s(&data["platform"]),
            "arch": s(&data["arch"]),
            "buildVersion": s(&build["version"]),
            "buildCommit": s(&build["commit"]),
            "buildChannel": s(&build["channel"]),
            "isAndroid": build["isAndroid"] == true,
            "plugins": plugins,
            "pluginCount": list(&data["plugins"]).len(),
            "counts": counts,
            "storageBytes": storage_bytes,
        })
    } else {
        Value::Null
    };

    let blocklist = if section == "blocklist" {
        let ready = rules.is_object();
        let keywords: Vec<Value> = list(&rules["keywords"])
            .iter()
            .map(|r| {
                json!({
                    "id": decimal_id(&r["id"]),
                    "pattern": s(&r["pattern"]),
                    "isRegex": r["isRegex"] == true,
                })
            })
            .collect();
        let ups: Vec<Value> = list(&rules["ups"])
            .iter()
            .map(|u| {
                json!({
                    "mid": decimal_id(&u["mid"]),
                    "name": s(&u["name"]),
                })
            })
            .collect();
        json!({
            "ready": ready,
            "keywords": keywords,
            "ups": ups,
        })
    } else {
        Value::Null
    };

    json!({
        "section": section,
        "signed": signed,
        "name": name,
        "uid": uid,
        "avatarAsset": avatar_asset,
        "pending": pending,
        "coarse": coarse,
        "forceDark": force_dark,
        "mediaCacheBytes": media_cache_bytes,
        "rulesCount": rules_count,
        "diagnostics": diagnostics,
        "blocklist": blocklist,
    })
}

pub(crate) fn resolve_settings_action(op: &SettingsActionOp, page: &Page) -> Action {
    match op {
        SettingsActionOp::Logout => Action::Run("auth.logout", login_generation_payload(page)),
        SettingsActionOp::ClearCache => Action::Run("cache.clear", json!({})),
        SettingsActionOp::ImportBackup => Action::Input {
            label: String::new(),
            initial: String::new(),
            submit: Box::new(Action::Run("library.importJson", json!({"path": "$input"}))),
        },
        SettingsActionOp::ExportBackup => Action::Input {
            label: String::new(),
            initial: String::new(),
            submit: Box::new(Action::Run("library.exportJson", json!({"path": "$input"}))),
        },
        SettingsActionOp::CopyDiagnostics { text } => {
            Action::Run("ui.copy", json!({"text": text}))
        }
        SettingsActionOp::AddBlockUp { mid } => {
            Action::Run("blocklist.addUp", json!({"mid": mid}))
        }
        SettingsActionOp::AddBlockKeyword { pattern, is_regex } => Action::Run(
            "blocklist.addKeyword",
            json!({"pattern": pattern.trim(), "isRegex": is_regex}),
        ),
        SettingsActionOp::RemoveBlockKeyword { id } => {
            Action::Run("blocklist.removeKeyword", json!({"id": id}))
        }
        SettingsActionOp::RemoveBlockUp { mid } => {
            Action::Run("blocklist.removeUp", json!({"mid": mid}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_projection_never_leaks_raw_urls_or_private_paths() {
        let mut media = MediaImageStore::new();
        let auth = json!({
            "status": "authenticated",
            "user": {
                "id": 42,
                "name": "Tester",
                "avatarResourceId": "http://127.0.0.1:9999/media/secret-avatar",
                "cookie": "SESSDATA=secret"
            }
        });
        let settings = json!({
            "themeMode": "dark",
            "glassMode": "liquid",
            "showDanmaku": true,
            "secretPath": "/home/user/.config/token"
        });
        let mut page = Page::default();
        page.account.generation = Some(7);
        page.extra = json!({
            "storage": { "mediaCacheBytes": 2048 },
            "diagnostics": {
                "appName": "MiaoBili",
                "appVersion": "0.4.1",
                "platform": "linux",
                "arch": "x86_64",
                "storageBytes": 4096,
                "counts": {
                    "folders": 2,
                    "favoriteVideos": 5,
                    "watchHistory": 10,
                    "bookmarks": 1,
                    "audioScenes": 0,
                    "localLyrics": 3
                }
            }
        });
        let projected = settings_projection(
            &Route::new("settings", json!({ "section": "diagnostics" })),
            &auth,
            &settings,
            &page,
            false,
            false,
            true,
            &[],
            &mut media,
        );
        let serialized = projected.to_string();
        assert!(!serialized.contains("127.0.0.1"));
        assert!(!serialized.contains("SESSDATA"));
        assert!(!serialized.contains("secretPath"));
        assert!(projected.get("values").is_none());
        assert!(projected.get("cacheLabel").is_none());
        assert_eq!(projected["forceDark"], true);
        assert_eq!(projected["mediaCacheBytes"], 2048);
        assert_eq!(
            projected["diagnostics"]["counts"],
            json!([2, 5, 10, 1, 0, 3])
        );
        assert_eq!(projected["diagnostics"]["storageBytes"], 4096);
        assert!(projected["diagnostics"].get("cacheLabel").is_none());
        assert!(projected["avatarAsset"].as_str().unwrap().starts_with("m:"));

        assert_eq!(
            resolve_settings_action(&SettingsActionOp::Logout, &page),
            Action::Run("auth.logout", json!({ "loginGeneration": "7" }))
        );
        assert_eq!(
            resolve_settings_action(&SettingsActionOp::ClearCache, &page),
            Action::Run("cache.clear", json!({}))
        );
        assert_eq!(
            resolve_settings_action(
                &SettingsActionOp::CopyDiagnostics {
                    text: "MiaoBili v0.4.1".into(),
                },
                &page,
            ),
            Action::Run("ui.copy", json!({ "text": "MiaoBili v0.4.1" }))
        );
        assert_eq!(
            resolve_settings_action(&SettingsActionOp::ImportBackup, &page),
            Action::Input {
                label: String::new(),
                initial: String::new(),
                submit: Box::new(Action::Run("library.importJson", json!({"path": "$input"}))),
            }
        );
    }
}
