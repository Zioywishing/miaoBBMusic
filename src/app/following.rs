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

    pub(super) fn switch_following(&mut self, engine: &UiEngine, target: &Route) -> bool {
        let current = &self.screen.route;
        if current.name != "following"
            || target.name != "following"
            || !target.params["hostMid"].is_null()
            || !current.params["hostMid"].is_null()
            || !target.params["offset"].is_null()
        {
            return false;
        }
        let from = current.params["feedType"].as_str().unwrap_or("video");
        let to = target.params["feedType"].as_str().unwrap_or("video");
        if from == to || !matches!(to, "video" | "all" | "draw") {
            return false;
        }
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        let rail = offsets.get("following.ups").copied();
        if !self.screen.stale && self.screen.page.extra["feedLoaded"] == true {
            self.following
                .tabs
                .insert(from.into(), (self.screen.page.clone(), offsets));
        }
        self.following.transition.start(
            engine,
            self.reduced,
            crate::social_ui::indicator(from),
            crate::social_ui::indicator(to),
        );
        self.screen.route = target.clone();
        self.focus = None;
        self.hover = None;
        self.retry = None;
        let saved = self.following.tabs.remove(to);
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
