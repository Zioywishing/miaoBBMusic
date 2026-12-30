use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Menu {
    Keep,
    Replace,
    Close,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Dismiss {
    Keep,
    Composer,
    Modal,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Mode {
    Keep,
    Cancel,
    Restore,
    Animate,
}
#[derive(Deserialize)]
pub(super) struct Close {
    pub mode: Mode,
    pub abort: bool,
}
#[derive(Deserialize)]
#[serde(tag = "effect", rename_all = "camelCase")]
pub(super) enum Effect {
    Watch,
    Extension,
    Scene,
    Write,
    Login,
    System,
    Refresh,
    Notice,
    Dismiss,
    Submit,
    Check,
    Update,
    Browser,
    Close,
    Focus,
    CancelSearch,
    Clear,
    Append,
    DismissSession,
    Comments,
    Patch {
        reset: bool,
        inline: bool,
        section: bool,
        drawer: bool,
        supplement: bool,
    },
    Copy,
    Open,
    Tile,
    Media,
    Invalid,
    Ignore,
}

impl App {
    pub(super) fn command<T: serde::de::DeserializeOwned>(&mut self, event: Value) -> Option<T> {
        match self.scene.script.program().command(&event) {
            Ok(decision) => Some(decision),
            Err(error) => {
                eprintln!("{error}");
                self.notify("无法处理操作，请重试");
                None
            }
        }
    }
    pub(super) fn run_command(&mut self, engine: &mut UiEngine, key: &'static str, v: Value) {
        if key == "ui.params" && v["dismissSuggestions"] == true {
            self.cancel_suggestions();
            self.invalidate();
            return;
        }
        if key == "ui.params"
            && let Some(edit) = v.get("favoriteEdit")
        {
            if self.screen.route.name == "favorites" && self.operation.is_none() {
                let request = json!({"op":"editFavorite","video":s(&self.screen.route.params["pick"]),"edit":edit});
                match self.scene.script.program().library::<bool>(&request) {
                    Ok(true) => self.invalidate(),
                    Ok(false) => {}
                    Err(e) => self.notify(e.to_string()),
                }
            }
            return;
        }
        let mut event = json!({"op":"run","key":key,
            "system":self.screen.route.name=="messages"&&self.screen.route.params["tab"]=="system"});
        if matches!(key, "ui.params" | "ui.watch") {
            let data = &self.screen.page.extra["comments"];
            let mut params = json!({
                "current":self.screen.param("commentSort"),
                "cursor":v["commentNext"].is_number()||v["commentOffset"].is_string(),
                "matches":data["next"]==v["commentNext"]&&data["nextOffset"]==v["commentOffset"],
                "drawer":v.get("drawerQueueTab").is_some(),
                "comments":(["commentSort","commentNext","commentOffset"].iter().any(|k|v.get(*k).is_some()))
            });
            if let Some(sort) = v.get("commentSort") {
                params["sort"] = sort.clone()
            }
            if let Some(queue) = v.get("watchQueue") {
                params["queue"] = queue.clone()
            }
            event["params"] = params;
        }
        let Some(effect) = self.command::<Effect>(event) else {
            return;
        };
        match effect {
            Effect::Watch => self.watch_action(engine, key, v),
            Effect::Extension => self.extension_action(engine, key, v),
            Effect::Scene => self.audio_scene(key, v),
            Effect::Write => self.mutate(key, v),
            Effect::Media => self.media_action(engine, key, v),
            Effect::Invalid => self.notify("操作不可用"),
            Effect::Ignore => {}
            Effect::Login => self.offer(
                "请先登录 B 站账号",
                "去登录",
                Action::Go(Route::root("login")),
                3500,
            ),
            Effect::System => self.navigate(
                engine,
                Route::new("messages", json!({"tab":"system"})),
                false,
            ),
            Effect::Refresh => self.refresh_page(),
            Effect::Comments => {
                self.fetch_comment_page(v["commentNext"].clone(), v["commentOffset"].clone())
            }
            Effect::Patch {
                reset,
                inline,
                section,
                drawer,
                supplement,
            } => {
                if reset {
                    let mut pos = self.scene.offsets();
                    pos.remove("watch.read.comments");
                    self.offsets = Some(pos);
                }
                if section {
                    self.patch_fields(json!({"watchSection":null}));
                }
                if inline {
                    self.scene.watch.inline_episode.reset();
                }
                if drawer {
                    self.scene.watch.drawer_episode.reset();
                }
                self.patch_fields(v);
                self.invalidate();
                if supplement {
                    self.supplement()
                }
            }
            Effect::Notice => {
                if let Some(action) = self.consume_notice() {
                    self.dispatch(engine, action)
                }
            }
            Effect::Dismiss => self.dismiss(),
            Effect::Submit => self.submit(engine),
            Effect::Check => self.check_update(),
            Effect::Update => self.start_update_action(),
            Effect::Browser => self.open_update_in_browser(),
            Effect::Close => self.close_modal(true),
            Effect::Focus => self.focus_search(),
            Effect::CancelSearch => {
                self.blur();
                if !self.back(engine) {
                    self.navigate(engine, Route::root("home"), true);
                }
            }
            Effect::Clear => {
                self.navigate(engine, Route::root("search"), true);
                self.focus_search()
            }
            Effect::Append => {
                self.error = None;
                self.append()
            }
            Effect::DismissSession => self.report_rejection(true),
            Effect::Copy | Effect::Open => {
                let result = if matches!(effect, Effect::Copy) {
                    self.copy_text(s(&v["text"]))
                } else {
                    self.platform.open_external_url(s(&v["url"]))
                };
                self.notify(match result {
                    Ok(()) => {
                        if matches!(effect, Effect::Copy) {
                            "已复制".into()
                        } else {
                            "已打开链接".into()
                        }
                    }
                    Err(e) => e,
                })
            }
            Effect::Tile => {
                let mut item = v;
                item["auth"] = self.auth.clone();
                item["enablePlayQueue"] = json!(self.settings["enablePlayQueue"] == true);
                let menu = match crate::tile_menu::buttons(
                    &self.scene.script.program(),
                    &self.host,
                    &item,
                    None,
                ) {
                    Ok(menu) => menu,
                    Err(error) => return self.notify(error),
                };
                self.dispatch(engine, Action::Menu(menu.buttons));
                let (tx, host, id, menu_id) = (
                    self.tx.clone(),
                    self.host.clone(),
                    self.generation,
                    self.menu_id,
                );
                self.runtime.spawn(async move {
                    let state = crate::tile_menu::state(&host, &item).await;
                    if !state.is_null() {
                        let _ = tx.send(Event::Tile(id, menu_id, item, state));
                    }
                });
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Transport {
    Toggle,
    Next,
    Prev,
    Seek,
    Close,
}
