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

fn feed(route: &Route) -> Value {
    json!({"host":catalog::social_id(&route.params["hostMid"]),
        "mode":catalog::token(&route.params["feedType"]),"cursor":!route.params["offset"].is_null()})
}
#[derive(serde::Deserialize)]
struct Switch {
    save: Option<String>,
    restore: String,
    from: String,
    to: String,
    animate: bool,
}

impl App {
    pub(super) fn social<T: serde::de::DeserializeOwned>(&mut self, input: Value) -> Option<T> {
        match self.scene.script.program().social(&input) {
            Ok(value) => Some(value),
            Err(_) => {
                self.notify("社交操作失败，请重试");
                None
            }
        }
    }

    pub(super) fn inherit_profile(&mut self, target: &mut Screen) {
        #[derive(serde::Deserialize)]
        struct Carry {
            header: bool,
            folder: bool,
        }
        let Some(carry):Option<Carry>=self.social(json!({"type":"profile","source":self.screen.route.name,"target":target.route.name,
            "sourceMid":catalog::social_id(&self.screen.route.params["mid"]),"mid":catalog::social_id(&target.route.params["mid"]),
            "profile":catalog::social_id(&self.screen.page.extra["profile"]["mid"])}))else{return};
        let data = &self.screen.page.extra;
        if carry.header {
            target.edit().extra["profile"] = data["profile"].clone();
        }
        if carry.folder
            && let Some(folder) = data["items"].as_array().and_then(|rows| {
                rows.iter().find(|v| {
                    v["id"] == target.route.params["id"] && v["kind"] == target.route.params["kind"]
                })
            })
        {
            target.edit().extra["folder"] = folder.clone();
        }
    }

    fn current_feed(&self) -> Value {
        let mut from = feed(&self.screen.route);
        from["loaded"] = json!(self.screen.page.extra["feedLoaded"] == true);
        from["stale"] = json!(self.screen.stale);
        from
    }

    pub(super) fn clear_portal(&mut self) {
        self.following.clear();
        if let Some(epoch) = self.social(json!({"type":"clearPortal"})) {
            self.following.epoch = epoch;
        }
    }
    pub(super) fn ensure_portal(&mut self, refresh: bool) {
        self.request_portal(refresh, false)
    }
    pub(super) fn request_portal(&mut self, refresh: bool, force: bool) {
        let Some(Some(epoch)) = self.social::<Option<u64>>(json!({"type":"requestPortal",
            "refresh":refresh,"force":force,"signedIn":self.auth["status"]=="authenticated"}))
        else {
            return;
        };
        self.following.loading = true;
        self.following.epoch = epoch;
        let (host, tx, epoch) = (self.host.clone(), self.tx.clone(), self.following.epoch);
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Portal(
                epoch,
                catalog::following_portal(&host, &tx).await,
            ));
        });
    }

    pub(super) fn save_following_cache(&mut self, offsets: &Offsets) {
        if self.screen.route.name != "following" {
            return;
        }
        if let Some(Some(key)) = self
            .social::<Option<String>>(json!({"type":"bucket","from":self.current_feed(),
            "loading":self.loading,"failed":self.error.is_some()}))
        {
            self.following
                .tabs
                .insert(key, (self.screen.page.clone(), offsets.clone()));
        }
    }

    pub(super) fn restore_following_cache(&mut self, route: &Route) -> Option<(Rc<Page>, Offsets)> {
        if route.name != "following" {
            return None;
        }
        let key = self.social::<Option<String>>(json!({"type":"restore","to":feed(route)}))??;
        self.following.tabs.get(&key).cloned()
    }

    pub(super) fn switch_following(&mut self, engine: &UiEngine, target: &Route) -> bool {
        if self.screen.route.name != "following" || target.name != "following" {
            return false;
        }
        let Some(plan) = self.social::<Option<Switch>>(
            json!({"type":"switch","from":self.current_feed(),"to":feed(target)}),
        ) else {
            return true;
        };
        let Some(plan) = plan else { return false };
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        let rail = offsets.get("following.ups").copied();
        if let Some(key) = plan.save {
            self.following
                .tabs
                .insert(key, (self.screen.page.clone(), offsets));
        }
        if plan.animate {
            self.following.transition.start(
                engine,
                self.reduced,
                crate::social_ui::indicator(&plan.from),
                crate::social_ui::indicator(&plan.to),
            );
        }
        self.select_route(target.clone());
        self.focus = None;
        self.hover = None;
        self.retry = None;
        let saved = self.following.tabs.get(&plan.restore).cloned();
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
