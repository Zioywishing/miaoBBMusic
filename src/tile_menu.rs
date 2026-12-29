//! VideoTileContextMenu actions. Open immediately with buttons(item, None),
//! then update that same open menu from state(). The caller can attach the
//! shell's current auth DTO to item["auth"] to avoid reading local favorites.
use crate::model::{Action, Button, Host, Route, call};
use miaobb_native_core::infrastructure::bilibili::BilibiliError;
use miaobb_native_host::{NativeHost, host::HostError, source::SourceError};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;

fn text<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|key| v[*key].as_str().map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or_default()
}

fn positive(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .filter(|id| *id != 0)
}

fn account(auth: &Value) -> String {
    let id = &auth["user"]["id"];
    id.as_u64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| id.as_str().unwrap_or_default().trim().to_owned())
}

// NativeHost.video_summary_dto uses id/bvid; the tile and mutation payloads
// use videoId. Part selection affects queue playback, never list membership.
#[derive(Debug)]
struct Video {
    id: String,
    alias: Option<String>,
    aid: Option<u64>,
}

impl Video {
    fn read(v: &Value) -> Self {
        let id = text(v, &["videoId", "id", "bvid"]);
        let bvid = text(v, &["bvid"]);
        Self {
            id: id.to_owned(),
            alias: (!bvid.is_empty() && bvid != id).then(|| bvid.to_owned()),
            aid: positive(&v["aid"]),
        }
    }

    fn bvid(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.id)
    }

    fn matches(&self, other: &Self) -> bool {
        if let (Some(a), Some(b)) = (self.aid, other.aid) {
            return a == b;
        }
        !self.id.is_empty()
            && !other.id.is_empty()
            && (self.id == other.id
                || self.bvid() == other.bvid()
                || self.bvid() == other.id
                || self.id == other.bvid())
    }
}

/// Choose a concrete add/remove action at display time, so a late response
/// cannot change the meaning of a press. The queue, UP page and local
/// blocklist are available even when the viewer is signed out.
pub fn buttons(item: &Value, state: Option<&Value>) -> Vec<Button> {
    let video = Video::read(item);
    if video.id.is_empty() {
        return Vec::new();
    }
    let mid = positive(&item["authorId"]);
    let auth = &item["auth"];
    let uid = account(auth);
    let state = state.filter(|s| {
        s["videoId"] == video.id
            && positive(&s["authorId"]) == mid
            && (!auth["status"].is_string() || s["userId"] == uid)
            && !matches!((video.aid, positive(&s["aid"])), (Some(a), Some(b)) if a != b)
    });
    let login = auth["status"]
        .as_str()
        .is_some_and(|v| v != "authenticated")
        || state.is_some_and(|s| s["authenticated"] == false);
    // When opening a tile menu before async state resolves, consult the warm
    // in-memory cache synchronously so frame 0 renders final labels without jump.
    let cached = if state.is_none() && !login && !uid.is_empty() {
        cached_state(&uid, &video, mid)
    } else {
        (None, None, None)
    };
    let in_later = !login
        && state
            .and_then(|s| s["inWatchLater"].as_bool())
            .or_else(|| item["inWatchLater"].as_bool())
            .or(cached.0)
            .unwrap_or(false);
    let name = text(item, &["authorName", "creator"]);
    let mut buttons = Vec::new();
    if item["enablePlayQueue"] == true {
        // Queue::item consumes coverId, whereas ui.tile carries coverUrl. Keep
        // only queue fields here, especially when the caller attached auth.
        let queued = json!({
            "videoId": video.id,
            "partId": item["partId"],
            "title": item["title"],
            "authorName": name,
            "authorId": mid,
            "coverId": text(item, &["coverUrl", "coverId", "coverResourceId"]),
            "durationMs": item["durationMs"].as_u64().unwrap_or_default(),
        });
        buttons.push(Button::new(
            "下一个播放",
            Action::Run("queue.insertNext", queued.clone()),
        ));
        buttons.push(Button::new(
            "加入播放队列",
            Action::Run("ui.enqueueAll", json!({"items":[queued]})),
        ));
    }
    let aid = video
        .aid
        .or_else(|| state.and_then(|s| positive(&s["aid"])))
        .or(cached.1);
    let later = if login {
        Action::Run("ui.loginHint", Value::Null)
    } else if in_later {
        Action::Run("watchLater.remove", json!({"videoId":video.id, "aid":aid}))
    } else {
        Action::Run(
            "watchLater.add",
            json!({"videoId":video.id, "bvid":video.bvid(), "aid":aid}),
        )
    };
    buttons.push(
        Button::new(
            if in_later {
                "移出稍后再看"
            } else {
                "加入稍后再看"
            },
            later,
        )
        .active(in_later),
    );
    if let Some(mid) = mid {
        buttons.push(Button::new(
            "前往 UP 主空间",
            Action::Go(Route::new("space", json!({"mid":mid}))),
        ));
        let blocked = state
            .and_then(|s| s["isAuthorBlocked"].as_bool())
            .or_else(|| item["isAuthorBlocked"].as_bool())
            .or(cached.2)
            .unwrap_or(false);
        buttons.push(if blocked {
            Button::new(
                "取消屏蔽此 UP 主",
                Action::Run("blocklist.removeUp", json!({"mid":mid})),
            )
        } else {
            let name = if name.is_empty() {
                format!("UID {mid}")
            } else {
                name.to_owned()
            };
            Button::new(
                "屏蔽此 UP 主",
                Action::Run("blocklist.addUp", json!({"mid":mid, "name":name})),
            )
        });
    }
    buttons
}

// NativeHost currently exposes watchLater.list but no per-video lookup.
// Keep only identities, scoped to one live host and account. A OnceCell
// shares the in-flight request across tiles without holding a lock across I/O.
enum Listing {
    Ready(Vec<Video>),
    LoginRequired,
    Unavailable,
}

impl Listing {
    async fn load(host: &Host) -> Self {
        match host.dispatch("watchLater.list", json!({})).await {
            Ok(page) => match page["items"].as_array() {
                Some(rows) => Self::Ready(rows.iter().map(Video::read).collect()),
                None => Self::Unavailable,
            },
            Err(HostError::Source(
                SourceError::NotAuthenticated
                | SourceError::Bilibili(
                    BilibiliError::NotAuthenticated
                    | BilibiliError::Api {
                        code: -101 | -401, ..
                    },
                ),
            )) => Self::LoginRequired,
            Err(_) => Self::Unavailable,
        }
    }
}

type Request = Arc<OnceCell<(Instant, Listing)>>;

struct Cache {
    host: Weak<NativeHost>,
    user: String,
    listing: Request,
    // Successful writes supersede an older response even if it is still
    // in flight. Never infer a removal from an unsuccessful request.
    edits: Vec<(Video, bool)>,
    blocked_ups: Option<Vec<u64>>,
}

static CACHE: Mutex<Vec<Cache>> = Mutex::new(Vec::new());

fn cached_state(
    user: &str,
    video: &Video,
    mid: Option<u64>,
) -> (Option<bool>, Option<u64>, Option<bool>) {
    let caches = caches();
    let mut matches = caches.iter().filter(|c| c.user == user);
    let Some(cache) = matches.next() else {
        return (None, None, None);
    };
    // Avoid reading across ambiguous concurrent test hosts sharing one fixture uid.
    if matches.next().is_some() {
        return (None, None, None);
    }
    let (in_later, aid) =
        if let Some((key, present)) = cache.edits.iter().find(|(v, _)| v.matches(video)) {
            (Some(*present), key.aid)
        } else if let Some((_, Listing::Ready(ids))) = cache.listing.get() {
            let found = ids.iter().find(|id| id.matches(video));
            (Some(found.is_some()), found.and_then(|v| v.aid))
        } else {
            (None, None)
        };
    let blocked = mid.and_then(|id| cache.blocked_ups.as_ref().map(|ups| ups.contains(&id)));
    (in_later, aid, blocked)
}

fn caches() -> std::sync::MutexGuard<'static, Vec<Cache>> {
    let mut caches = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    caches.retain(|c| {
        c.host.strong_count() > 0
            && c.listing.get().is_none_or(|(loaded, result)| {
                let ttl = if matches!(result, Listing::Ready(_)) {
                    60
                } else {
                    5
                };
                loaded.elapsed() < Duration::from_secs(ttl)
            })
    });
    caches
}

fn listing(host: &Host, user: &str) -> Request {
    let key = Arc::downgrade(host);
    let mut caches = caches();
    caches.retain(|c| !c.host.ptr_eq(&key) || c.user == user);
    if let Some(c) = caches.iter().find(|c| c.host.ptr_eq(&key)) {
        return c.listing.clone();
    }
    let listing = Arc::new(OnceCell::new());
    caches.push(Cache {
        host: key,
        user: user.to_owned(),
        listing: listing.clone(),
        edits: Vec::new(),
        blocked_ups: None,
    });
    listing
}

/// Call only after a successful mutation with its original payload. Forget
/// the account's outstanding list on sign-out/account switch or bulk cleanup.
/// The blocklist is read from local storage each time and needs no cache.
pub fn changed(host: &Host, method: &str, payload: &Value) {
    if !matches!(
        method,
        "watchLater.add"
            | "watchLater.remove"
            | "watchLater.clearAll"
            | "watchLater.clearViewed"
            | "blocklist.addUp"
            | "blocklist.removeUp"
            | "auth.logout"
            | "auth.pollQrLogin"
    ) {
        return;
    }
    let key = Arc::downgrade(host);
    let mut caches = caches();
    let Some(i) = caches.iter().position(|c| c.host.ptr_eq(&key)) else {
        return;
    };
    let c = &mut caches[i];
    match method {
        "watchLater.add" | "watchLater.remove" => {
            let video = Video::read(payload);
            c.edits.retain(|(v, _)| !v.matches(&video));
            c.edits.push((video, method == "watchLater.add"));
        }
        "watchLater.clearAll" => {
            c.listing = Arc::new(OnceCell::new_with(Some((
                Instant::now(),
                Listing::Ready(Vec::new()),
            ))));
            c.edits.clear();
        }
        "blocklist.addUp" => {
            if let Some(mid) = positive(&payload["mid"])
                && let Some(ups) = &mut c.blocked_ups
                && !ups.contains(&mid)
            {
                ups.push(mid);
            }
        }
        "blocklist.removeUp" => {
            if let Some(mid) = positive(&payload["mid"])
                && let Some(ups) = &mut c.blocked_ups
            {
                ups.retain(|&id| id != mid);
            }
        }
        _ => {
            caches.swap_remove(i);
        }
    }
}

/// The result belongs to this video, author and account only. Discard a null
/// result or an event whose menu was closed/replaced while the lookup ran.
pub async fn state(host: &Host, item: &Value) -> Value {
    let video = Video::read(item);
    if video.id.is_empty() {
        return Value::Null;
    }
    let auth = if item["auth"]["status"].is_string() {
        item["auth"].clone()
    } else {
        call(host, "app.getCoreSnapshot", json!({}))
            .await
            .map(|snapshot| snapshot["auth"].clone())
            .unwrap_or_default()
    };
    let user = account(&auth);
    let mut authenticated = auth["status"].as_str().map(|s| s == "authenticated");
    let mut in_later = item["inWatchLater"].as_bool();
    let mut aid = video.aid;
    if authenticated == Some(true) && !user.is_empty() && in_later.is_none() {
        let request = listing(host, &user);
        let (_, result) = request
            .get_or_init(|| async {
                let list = Listing::load(host).await;
                (Instant::now(), list)
            })
            .await;
        let caches = caches();
        let Some(cache) = caches.iter().find(|c| Arc::ptr_eq(&c.listing, &request)) else {
            return Value::Null;
        };
        if let Some((key, present)) = cache.edits.iter().find(|(v, _)| v.matches(&video)) {
            in_later = Some(*present);
            aid = aid.or(key.aid);
        } else {
            match result {
                Listing::Ready(ids) => {
                    let found = ids.iter().find(|id| id.matches(&video));
                    in_later = Some(found.is_some());
                    aid = aid.or_else(|| found.and_then(|v| v.aid));
                }
                Listing::LoginRequired => authenticated = Some(false),
                Listing::Unavailable => {}
            }
        }
    }
    let mid = positive(&item["authorId"]);
    let blocked = if let Some(mid) = mid {
        call(host, "blocklist.get", json!({}))
            .await
            .ok()
            .and_then(|rules| {
                let ups: Vec<u64> = rules["ups"]
                    .as_array()?
                    .iter()
                    .filter_map(|up| positive(&up["mid"]))
                    .collect();
                let found = ups.contains(&mid);
                let key = Arc::downgrade(host);
                if let Some(cache) = caches().iter_mut().find(|c| c.host.ptr_eq(&key)) {
                    cache.blocked_ups = Some(ups);
                }
                Some(found)
            })
    } else {
        None
    };
    json!({
        "videoId":video.id, "aid":aid, "authorId":mid,
        "userId":user, "authenticated":authenticated,
        "inWatchLater":in_later, "isAuthorBlocked":blocked,
    })
}

/// Resolve only the matching action. Never propose an add when the host
/// cannot tell whether the video is already in the account's list.
pub async fn later_button(host: &Host, item: &Value) -> Button {
    let state = state(host, item).await;
    if state["authenticated"] == false {
        return Button::new("登录后查看稍后再看", Action::Go(Route::root("login")));
    }
    if let Some(present) = state["inWatchLater"].as_bool()
        && let Some(button) = buttons(item, Some(&state)).into_iter().find(|b| {
            matches!(
                b.action,
                Action::Run("watchLater.add" | "watchLater.remove", _)
            )
        })
        && button.active == present
    {
        return button;
    }
    Button::new("稍后再看状态暂不可用", Action::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile() -> Value {
        json!({
            "videoId":"BV1FIXTURE001", "partId":"205", "title":"晴天 · 现场版",
            "authorId":"10001", "authorName":"音乐现场", "durationMs":240000,
            "coverUrl":"fixture/cover", "anchorRect":{"left":15},
            "auth":{"status":"authenticated","user":{"id":"unit-cold-user"}}
        })
    }

    fn tile_with_queue() -> Value {
        let mut item = tile();
        item["enablePlayQueue"] = json!(true);
        item
    }

    #[test]
    fn first_open_preserves_queue_metadata_and_original_command_order() {
        let default_menu = buttons(&tile(), None);
        assert_eq!(
            default_menu
                .iter()
                .map(|b| b.label.as_str())
                .collect::<Vec<_>>(),
            ["加入稍后再看", "前往 UP 主空间", "屏蔽此 UP 主"]
        );

        let menu = buttons(&tile_with_queue(), None);
        assert_eq!(
            menu.iter().map(|b| b.label.as_str()).collect::<Vec<_>>(),
            [
                "下一个播放",
                "加入播放队列",
                "加入稍后再看",
                "前往 UP 主空间",
                "屏蔽此 UP 主"
            ]
        );
        let Action::Run("queue.insertNext", next) = &menu[0].action else {
            panic!()
        };
        assert_eq!(next["partId"], "205");
        assert_eq!(next["authorName"], "音乐现场");
        assert_eq!(next["coverId"], "fixture/cover");
        assert!(next.get("auth").is_none() && next.get("anchorRect").is_none());
        let Action::Run("ui.enqueueAll", all) = &menu[1].action else {
            panic!()
        };
        assert_eq!(&all["items"][0], next);
        assert!(matches!(menu[2].action, Action::Run("watchLater.add", _)));
        assert_eq!(
            menu[3].action,
            Action::Go(Route::new("space", json!({"mid":10001})))
        );
        assert_eq!(
            menu[4].action,
            Action::Run("blocklist.addUp", json!({"mid":10001,"name":"音乐现场"}))
        );
    }

    #[test]
    fn guest_can_use_local_actions_and_missing_author_hides_only_author_group() {
        let mut item = tile_with_queue();
        item["auth"] = json!({"status":"anonymous"});
        item["authorName"] = json!("  ");
        let menu = buttons(&item, None);
        assert_eq!(menu[2].action, Action::Run("ui.loginHint", Value::Null));
        assert_eq!(
            menu[4].action,
            Action::Run("blocklist.addUp", json!({"mid":10001,"name":"UID 10001"}))
        );
        for id in [Value::Null, json!(0), json!("  ")] {
            item["authorId"] = id;
            assert_eq!(buttons(&item, None).len(), 3);
        }
    }

    #[test]
    fn stale_responses_cannot_switch_another_tiles_actions_to_remove() {
        let mut item = tile_with_queue();
        item["aid"] = json!(100001);
        let current = json!({"videoId":"BV1FIXTURE001","authorId":10001,"aid":100001,
            "userId":"unit-cold-user","authenticated":true,"inWatchLater":true,"isAuthorBlocked":true});
        let menu = buttons(&item, Some(&current));
        assert!(menu[2].active && matches!(menu[2].action, Action::Run("watchLater.remove", _)));
        assert_eq!(menu[4].label, "取消屏蔽此 UP 主");
        assert!(matches!(
            menu[4].action,
            Action::Run("blocklist.removeUp", _)
        ));
        for key in ["videoId", "userId", "authorId", "aid"] {
            let mut stale = current.clone();
            stale[key] = json!("555");
            assert_eq!(buttons(&item, Some(&stale)), buttons(&item, None));
        }
    }

    #[tokio::test]
    async fn host_membership_writes_and_sign_out_are_scoped_to_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let host = NativeHost::new(miaobb_native_host::HostConfig {
            data_dir: dir.path().to_owned(),
            platform: "desktop".into(),
            source_mode: Some("fixture".into()),
        })
        .await
        .unwrap();
        let mut item = tile_with_queue();
        item["auth"] = Value::Null;
        let mut other = item.clone();
        other["videoId"] = json!("BV1FIXTURE003");
        let (first, third) = tokio::join!(state(&host, &item), state(&host, &other));
        assert_eq!(first["inWatchLater"], true);
        assert_eq!(third["inWatchLater"], false);
        assert_eq!(first["aid"], 100001);
        // Once the cache is warm, synchronous buttons(&item, None) returns the
        // final watch-later label immediately on frame 0 without jumping.
        let mut warm = item.clone();
        warm["auth"] = json!({"status":"authenticated","user":{"id":"fixture-user"}});
        let sync_menu = buttons(&warm, None);
        assert_eq!(sync_menu[2].label, "移出稍后再看");
        assert!(sync_menu[2].active);
        assert!(matches!(
            sync_menu[2].action,
            Action::Run("watchLater.remove", _)
        ));
        let before = listing(&host, "fixture-user");
        let menu = buttons(&item, Some(&first));
        assert_eq!(later_button(&host, &item).await, menu[2]);
        for i in [2, 4] {
            let Action::Run(method, payload) = &menu[i].action else {
                panic!()
            };
            call(&host, method, payload.clone()).await.unwrap();
            changed(&host, method, payload);
        }
        // Cached mutations also reflect immediately in synchronous buttons(&warm, None).
        let after_edits = buttons(&warm, None);
        assert_eq!(after_edits[2].label, "加入稍后再看");
        assert_eq!(after_edits[4].label, "取消屏蔽此 UP 主");
        let next = state(&host, &item).await;
        assert_eq!(next["inWatchLater"], false);
        assert!(matches!(
            later_button(&host, &item).await.action,
            Action::Run("watchLater.add", _)
        ));
        assert_eq!(next["isAuthorBlocked"], true);
        assert!(Arc::ptr_eq(&before, &listing(&host, "fixture-user")));
        call(&host, "auth.logout", json!({})).await.unwrap();
        changed(&host, "auth.logout", &Value::Null);
        let guest = state(&host, &item).await;
        assert_eq!(guest["authenticated"], false);
        assert_eq!(
            buttons(&item, Some(&guest))[2].action,
            Action::Run("ui.loginHint", Value::Null)
        );
        assert!(
            !caches()
                .iter()
                .any(|c| c.host.ptr_eq(&Arc::downgrade(&host)))
        );
    }
}
