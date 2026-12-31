//! Account- and host-scoped asynchronous video card fact cache (watch-later
//! membership & author blocklist status) for TS `feedMenu.ts`.
//!
//! Pure non-drawing data layer: zero Chinese copy, zero menu assembly, and no
//! account credentials or raw media URLs cross into QuickJS.

#![forbid(unsafe_code)]

use std::{
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

use miaobb_native_core::infrastructure::bilibili::BilibiliError;
use miaobb_native_host::{NativeHost, host::HostError, source::SourceError};
use serde_json::{Value, json};
use tokio::sync::OnceCell;

use crate::model::{Host, call};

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
    edits: Vec<(Video, bool)>,
    blocked_ups: Option<Vec<u64>>,
}

static CACHE: Mutex<Vec<Cache>> = Mutex::new(Vec::new());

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

fn cached_state(
    host: &Host,
    user: &str,
    video: &Video,
    mid: Option<u64>,
) -> (Option<bool>, Option<u64>, Option<bool>) {
    let caches = caches();
    let key = Arc::downgrade(host);
    let Some(cache) = caches
        .iter()
        .find(|c| c.host.ptr_eq(&key) && c.user == user)
    else {
        return (None, None, None);
    };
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

/// Synchronous cached watch-later & blocklist facts for TS `feedMenu.ts`.
pub(crate) fn cached_facts(host: &Host, item: &Value) -> Value {
    let video = Video::read(item);
    let mid = positive(&item["authorId"]);
    let auth = &item["auth"];
    let user = account(auth);
    let authenticated = auth["status"].as_str().map(|s| s == "authenticated");
    let (cached_present, cached_aid, cached_blocked) =
        if authenticated != Some(false) && !user.is_empty() {
            cached_state(host, &user, &video, mid)
        } else {
            (None, None, None)
        };
    json!({
        "videoId": video.id,
        "aid": video.aid.or(cached_aid),
        "cachedPresent": cached_present,
        "cachedBlocked": cached_blocked,
    })
}

/// Updates or invalidates the host/account cache after a confirmed mutation.
pub(crate) fn changed(host: &Host, method: &str, payload: &Value) {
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

/// Asynchronous lookup of watch-later and author blocklist membership scoped to
/// the current host, account, video, and author.
pub(crate) async fn state(host: &Host, item: &Value) -> Value {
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
    let mut later_failed =
        authenticated.is_none() || (authenticated == Some(true) && user.is_empty());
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
                Listing::Unavailable => later_failed = true,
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
                if let Some(cache) = caches()
                    .iter_mut()
                    .find(|c| c.host.ptr_eq(&key) && c.user == user)
                {
                    cache.blocked_ups = Some(ups);
                }
                Some(found)
            })
    } else {
        None
    };
    json!({
        "videoId": video.id,
        "aid": aid,
        "authorId": mid,
        "userId": user,
        "authenticated": authenticated,
        "inWatchLater": in_later,
        "isAuthorBlocked": blocked,
        "laterFailed": later_failed,
        "blockFailed": mid.is_some() && blocked.is_none(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile() -> Value {
        json!({
            "videoId": "BV1FIXTURE001",
            "partId": "205",
            "title": "sample",
            "authorId": "10001",
            "authorName": "creator",
            "durationMs": 240000,
            "coverUrl": "fixture/cover",
            "auth": { "status": "authenticated", "user": { "id": "fixture-user" } }
        })
    }

    async fn fixture() -> (tempfile::TempDir, Host) {
        let dir = tempfile::tempdir().unwrap();
        let host = NativeHost::new(miaobb_native_host::HostConfig {
            data_dir: dir.path().to_owned(),
            platform: "desktop".into(),
            source_mode: Some("fixture".into()),
        })
        .await
        .unwrap();
        (dir, host)
    }

    #[tokio::test]
    async fn host_membership_writes_and_sign_out_are_scoped_to_host_and_session() {
        let (_a, first) = fixture().await;
        let (_b, second) = fixture().await;
        let item = tile();
        let s1 = state(&first, &item).await;
        let s2 = state(&second, &item).await;
        assert_eq!(s1["inWatchLater"], true);
        assert_eq!(s2["inWatchLater"], true);

        changed(&second, "watchLater.remove", &item);
        assert_eq!(cached_facts(&first, &item)["cachedPresent"], true);
        assert_eq!(cached_facts(&second, &item)["cachedPresent"], false);

        changed(&first, "auth.logout", &Value::Null);
        assert!(
            !caches()
                .iter()
                .any(|c| c.host.ptr_eq(&Arc::downgrade(&first)))
        );
    }
}
