//! The creator rail belongs to the signed-in account. Its request and
//! horizontal position survive changes of the content filter below it.
use super::*;
use lim_ui_core::UiEngine;
use std::{collections::HashMap, rc::Rc};

pub(crate) struct Following {
    pub portal: Value,
    pub loading: bool,
    pub epoch: u64,
    pub(super) tabs: HashMap<String, (Rc<Page>, Offsets)>,
    pub transition: crate::tabs::Motion,
}

impl Following {
    pub(super) fn new(engine: &mut UiEngine) -> Self {
        Self {
            portal: Value::Null,
            loading: false,
            epoch: 0,
            tabs: HashMap::new(),
            transition: crate::tabs::Motion::new(engine),
        }
    }

    pub(super) fn clear(&mut self) {
        self.epoch += 1;
        self.portal = Value::Null;
        self.loading = false;
        self.tabs.clear();
        self.transition.stop();
    }

    pub(super) fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.clear();
        self.transition.teardown(engine)
    }
}

pub(super) fn following_key(route: &Route) -> String {
    let feed = route.params["feedType"].as_str().unwrap_or("video");
    let host = route.params["hostMid"]
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| route.params["hostMid"].as_str().map(str::to_owned))
        .unwrap_or_default();
    format!("{host}:{feed}")
}

impl App {
    pub(super) fn ensure_portal(&mut self, refresh: bool) {
        if self.auth["status"] != "authenticated"
            || self.following.loading
            || (!refresh && !self.following.portal.is_null())
        {
            return;
        }
        self.following.loading = true;
        self.following.epoch += 1;
        let (host, tx, epoch) = (self.host.clone(), self.tx.clone(), self.following.epoch);
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Portal(epoch, catalog::following_portal(&host).await));
        });
    }

    pub(super) fn save_following_cache(&mut self, offsets: &Offsets) {
        if self.screen.route.name == "following"
            && !self.screen.stale
            && !self.loading
            && self.error.is_none()
            && self.screen.route.params["offset"].is_null()
            && self.screen.page.extra["feedLoaded"] == true
        {
            let key = following_key(&self.screen.route);
            self.following
                .tabs
                .insert(key, (self.screen.page.clone(), offsets.clone()));
        }
    }

    pub(super) fn restore_following_cache(&mut self, route: &Route) -> Option<(Rc<Page>, Offsets)> {
        if route.name != "following" || !route.params["offset"].is_null() {
            return None;
        }
        let key = following_key(route);
        self.following.tabs.get(&key).cloned()
    }

    pub(super) fn switch_following(&mut self, engine: &UiEngine, target: &Route) -> bool {
        let current = &self.screen.route;
        if current.name != "following"
            || target.name != "following"
            || !target.params["offset"].is_null()
        {
            return false;
        }
        let from_feed = current.params["feedType"].as_str().unwrap_or("video");
        let to_feed = target.params["feedType"].as_str().unwrap_or("video");
        if !matches!(to_feed, "video" | "all" | "draw") {
            return false;
        }
        let from_key = following_key(current);
        let to_key = following_key(target);
        if from_key == to_key && current.params["offset"].is_null() {
            return false;
        }
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        let rail = offsets.get("following.ups").copied();
        // Never overwrite page-1 cache when the current route has an offset cursor.
        if !self.screen.stale
            && self.screen.page.extra["feedLoaded"] == true
            && current.params["offset"].is_null()
        {
            self.following
                .tabs
                .insert(from_key, (self.screen.page.clone(), offsets));
        }
        if from_feed != to_feed {
            self.following.transition.start(
                engine,
                self.reduced,
                crate::social_ui::indicator(from_feed),
                crate::social_ui::indicator(to_feed),
            );
        }
        self.screen.route = target.clone();
        self.focus = None;
        self.hover = None;
        self.retry = None;
        let saved = self.following.tabs.get(&to_key).cloned();
        self.screen.stale = saved.is_none();
        let (page, mut positions) = saved.unwrap_or_default();
        self.screen.page = page;
        if let Some(pos) = rail {
            positions.insert("following.ups", pos);
        }
        self.offsets = Some(positions);
        if self.screen.stale {
            self.load(false);
        } else {
            self.cancel_requests();
            self.invalidate();
        }
        true
    }
}
