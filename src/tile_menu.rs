//! Resolve tile identities and bind owner-VM choices to the original native
//! payload. No account, URL, metadata or numeric ID crosses the VM boundary.
use crate::bindings::Program;
use crate::model::{Action, Button, Host, Route, call};
use miaobb_native_core::infrastructure::bilibili::BilibiliError;
use miaobb_native_host::{NativeHost, host::HostError, source::SourceError};
use serde::Deserialize;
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Choice {
    Next,
    Enqueue,
    LoginHint,
    Login,
    Add,
    Remove,
    Space,
    Block,
    Unblock,
    Disabled,
}

#[derive(Deserialize)]
struct OptionSpec {
    action: Choice,
    label: String,
    active: bool,
}

#[derive(Deserialize)]
struct Plan {
    buttons: Vec<OptionSpec>,
    notice: Option<String>,
}

pub(crate) struct Menu {
    pub buttons: Vec<Button>,
    pub notice: Option<String>,
}

const MENU_ERROR: &str = "无法加载视频操作，请重试";

struct Target<'a> {
    item: &'a Value,
    video: Video,
    mid: Option<u64>,
    user: String,
    authenticated: Option<bool>,
    state: Option<&'a Value>,
}

impl<'a> Target<'a> {
    fn read(item: &'a Value, state: Option<&'a Value>) -> Self {
        let mut video = Video::read(item);
        let mid = positive(&item["authorId"]);
        let auth = &item["auth"];
        let user = account(auth);
        let status = auth["status"].as_str();
        let state = state.filter(|s| {
            s["videoId"] == video.id
                && positive(&s["authorId"]) == mid
                && (status.is_none() || s["userId"] == user)
                && !matches!((video.aid, positive(&s["aid"])), (Some(a), Some(b)) if a != b)
        });
        video.aid = video
            .aid
            .or_else(|| state.and_then(|s| positive(&s["aid"])));
        let authenticated = match (status, state.and_then(|s| s["authenticated"].as_bool())) {
            (_, Some(false)) => Some(false),
            (Some(status), _) => Some(status == "authenticated"),
            (None, resolved) => resolved,
        };
        Self {
            item,
            video,
            mid,
            user,
            authenticated,
            state,
        }
    }

    fn bind(&self, spec: OptionSpec) -> crate::model::Result<Button> {
        let item = self.item;
        let video = &self.video;
        let name = text(item, &["authorName", "creator"]);
        let author = || self.mid.ok_or_else(|| MENU_ERROR.to_owned());
        let aid = video.aid;
        let action = match spec.action {
            Choice::Next | Choice::Enqueue => {
                let queued = json!({
                    "videoId": video.id, "partId": item["partId"], "title": item["title"],
                    "authorName": name, "authorId": self.mid,
                    "coverId": text(item, &["coverUrl", "coverId", "coverResourceId"]),
                    "durationMs": item["durationMs"].as_u64().unwrap_or_default(),
                });
                if matches!(spec.action, Choice::Next) {
                    Action::Run("queue.insertNext", queued)
                } else {
                    Action::Run("ui.enqueueAll", json!({"items":[queued]}))
                }
            }
            Choice::LoginHint => Action::Run("ui.loginHint", Value::Null),
            Choice::Login => Action::Go(Route::root("login")),
            Choice::Add | Choice::Remove
                if self.authenticated == Some(false) || video.id.is_empty() =>
            {
                return Err(MENU_ERROR.to_owned());
            }
            Choice::Add => Action::Run(
                "watchLater.add",
                json!({"videoId":video.id, "bvid":video.bvid(), "aid":aid}),
            ),
            Choice::Remove => {
                Action::Run("watchLater.remove", json!({"videoId":video.id, "aid":aid}))
            }
            Choice::Space => Action::Go(Route::new("space", json!({"mid":author()?}))),
            Choice::Block => {
                let mid = author()?;
                let name = if name.is_empty() {
                    format!("UID {mid}")
                } else {
                    name.to_owned()
                };
                Action::Run("blocklist.addUp", json!({"mid":mid, "name":name}))
            }
            Choice::Unblock => Action::Run("blocklist.removeUp", json!({"mid":author()?})),
            Choice::Disabled => Action::None,
        };
        Ok(Button::new(spec.label, action).active(spec.active))
    }
}

/// Legacy M5 (`src/social_ui.rs`) video card menu builder; slated for removal in Wave 4.
/// Migrated M3 pages (`Home`/`Ranking`/`Search`) render card menus in TS `TsOverlayHost`
/// via `cached_facts` + async `state`.
pub(crate) fn buttons(
    program: &Program,
    host: &Host,
    item: &Value,
    state: Option<&Value>,
) -> crate::model::Result<Menu> {
    let mut target = Target::read(item, state);
    if target.video.id.is_empty() {
        return Err(MENU_ERROR.to_owned());
    }
    let state = target.state;
    let cached =
        if state.is_none() && target.authenticated != Some(false) && !target.user.is_empty() {
            cached_state(host, &target.user, &target.video, target.mid)
        } else {
            (None, None, None)
        };
    target.video.aid = target.video.aid.or(cached.1);
    let flag = |key: &str| {
        state
            .and_then(|s| s[key].as_bool())
            .or_else(|| item[key].as_bool())
    };
    let plan: Plan = program
        .tile_menu(&json!({
            "op":"menu", "queue":item["enablePlayQueue"] == true, "author":target.mid.is_some(),
            "authenticated":target.authenticated, "present":flag("inWatchLater"),
            "blocked":flag("isAuthorBlocked"), "cachedPresent":cached.0, "cachedBlocked":cached.2,
            "laterFailed":state.is_some_and(|s| s["laterFailed"] == true),
            "blockFailed":state.is_some_and(|s| s["blockFailed"] == true),
        }))
        .map_err(|_| MENU_ERROR.to_owned())?;
    Ok(Menu {
        buttons: plan
            .buttons
            .into_iter()
            .map(|spec| target.bind(spec))
            .collect::<crate::model::Result<_>>()?,
        notice: plan.notice,
    })
}

/// Synchronous cached watch-later & blocklist facts for TS `feedMenu.ts`.
pub(crate) fn cached_facts(host: &Host, item: &Value) -> Value {
    let target = Target::read(item, None);
    let (cached_present, cached_aid, cached_blocked) =
        if target.authenticated != Some(false) && !target.user.is_empty() {
            cached_state(host, &target.user, &target.video, target.mid)
        } else {
            (None, None, None)
        };
    json!({
        "videoId": target.video.id,
        "aid": target.video.aid.or(cached_aid),
        "cachedPresent": cached_present,
        "cachedBlocked": cached_blocked,
    })
}

/// None opens a disabled placeholder. A completed but invalidated lookup
/// arrives as Some(Null) and cannot acquire a write action.
pub(crate) fn later_button(
    program: &Program,
    item: &Value,
    state: Option<&Value>,
) -> crate::model::Result<Button> {
    let target = Target::read(item, state);
    let event = if state.is_none() {
        json!({"op":"pending"})
    } else {
        json!({"op":"later","authenticated":target.authenticated,
            "present":target.state.and_then(|s| s["inWatchLater"].as_bool())})
    };
    let spec = program
        .tile_menu(&event)
        .map_err(|_| MENU_ERROR.to_owned())?;
    target.bind(spec)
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
        "videoId":video.id, "aid":aid, "authorId":mid,
        "userId":user, "authenticated":authenticated,
        "inWatchLater":in_later, "isAuthorBlocked":blocked,
        "laterFailed":later_failed, "blockFailed":mid.is_some() && blocked.is_none(),
    })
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

    fn menu_for<'a>(
        program: &'a Program,
        host: &'a Host,
    ) -> impl Fn(&Value, Option<&Value>) -> Vec<Button> + 'a {
        move |item, state| super::buttons(program, host, item, state).unwrap().buttons
    }

    #[tokio::test]
    async fn queue_parts_and_large_identifiers_stay_exact_in_native_payloads() {
        let (_dir, host) = fixture().await;
        let program = crate::script::Script::new().unwrap().program();
        let mut item = tile_with_queue();
        item["partId"] = json!(u64::MAX);
        item["authorId"] = json!(u64::MAX - 1);
        item["auth"]["user"]["id"] = json!(u64::MAX - 2);
        item["auth"]["token"] = json!("fixture-secret");
        let current = json!({"videoId":item["videoId"], "aid":u64::MAX - 3,
            "authorId":item["authorId"], "userId":(u64::MAX - 2).to_string(),
            "authenticated":true, "inWatchLater":true});
        let first = buttons(&program, &host, &item, Some(&current))
            .unwrap()
            .buttons;
        let Action::Run("queue.insertNext", queued) = &first[0].action else {
            panic!()
        };
        assert_eq!(queued["partId"], u64::MAX);
        assert_eq!(queued["authorId"], u64::MAX - 1);
        assert!(!queued.to_string().contains("fixture-secret"));
        assert_eq!(
            first[2].action,
            Action::Run(
                "watchLater.remove",
                json!({"videoId":item["videoId"], "aid":u64::MAX - 3})
            )
        );
        item["partId"] = json!("another-part");
        let second = buttons(&program, &host, &item, Some(&current))
            .unwrap()
            .buttons;
        assert_ne!(first[0].action, second[0].action);
        assert_eq!(first[2], second[2]);
        assert_eq!(
            later_button(&program, &item, Some(&current)).unwrap(),
            first[2]
        );
    }

    #[test]
    fn detail_pending_unknown_and_foreign_results_cannot_write() {
        let program = crate::script::Script::new().unwrap().program();
        let item = tile();
        let foreign = json!({"videoId":item["videoId"], "authorId":10001,
            "userId":"another-account", "authenticated":true, "inWatchLater":true});
        for state in [None, Some(&Value::Null), Some(&foreign)] {
            let button = later_button(&program, &item, state).unwrap();
            assert_eq!(button.action, Action::None);
            assert!(!button.active);
        }
        let mut expired = foreign;
        expired["userId"] = item["auth"]["user"]["id"].clone();
        expired["authenticated"] = json!(false);
        assert_eq!(
            later_button(&program, &item, Some(&expired))
                .unwrap()
                .action,
            Action::Go(Route::root("login"))
        );
    }

    #[tokio::test]
    async fn warm_membership_is_scoped_to_the_host_even_for_equal_account_ids() {
        let (_a, first) = fixture().await;
        let (_b, second) = fixture().await;
        let program = crate::script::Script::new().unwrap().program();
        let mut item = tile();
        item["auth"]["user"]["id"] = json!("fixture-user");
        assert_eq!(state(&first, &item).await["inWatchLater"], true);
        assert_eq!(state(&second, &item).await["inWatchLater"], true);
        changed(&second, "watchLater.remove", &item);
        assert!(buttons(&program, &first, &item, None).unwrap().buttons[0].active);
        assert!(!buttons(&program, &second, &item, None).unwrap().buttons[0].active);
    }

    #[tokio::test]
    async fn first_open_preserves_queue_metadata_and_original_command_order() {
        let (_dir, host) = fixture().await;
        let program = crate::script::Script::new().unwrap().program();
        let buttons = menu_for(&program, &host);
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

    #[tokio::test]
    async fn guest_can_use_local_actions_and_missing_author_hides_only_author_group() {
        let (_dir, host) = fixture().await;
        let program = crate::script::Script::new().unwrap().program();
        let buttons = menu_for(&program, &host);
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

    #[tokio::test]
    async fn stale_responses_cannot_switch_another_tiles_actions_to_remove() {
        let (_dir, host) = fixture().await;
        let program = crate::script::Script::new().unwrap().program();
        let buttons = menu_for(&program, &host);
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
        let (_dir, host) = fixture().await;
        let program = crate::script::Script::new().unwrap().program();
        let buttons = menu_for(&program, &host);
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
        assert_eq!(
            later_button(&program, &item, Some(&state(&host, &item).await)).unwrap(),
            menu[2]
        );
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
            later_button(&program, &item, Some(&state(&host, &item).await))
                .unwrap()
                .action,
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
