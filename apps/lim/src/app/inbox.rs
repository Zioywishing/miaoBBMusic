//! Only server snapshots set badge counts. The epoch rejects polls or tab
//! loads that predate an acknowledgement or a change of account.
use super::*;

#[derive(Default)]
pub(super) struct Inbox {
    pub counts: Value,
    pub epoch: u64,
    pub load_epoch: u64,
    pub pending: bool,
    visible_page: Option<u64>,
}

impl App {
    pub(super) fn reset_account_views(&mut self) {
        self.following.clear();
        self.discussion.reset();
        self.inbox = Inbox {
            epoch: self.inbox.epoch + 1,
            ..Default::default()
        };
        self.read_at = Instant::now();
    }

    pub(super) fn poll_unread(&mut self) {
        if self.auth["status"] != "authenticated" || self.inbox.pending {
            return;
        }
        let (host, tx, epoch) = (self.host.clone(), self.tx.clone(), self.inbox.epoch);
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Unread(
                epoch,
                call(&host, "messages.unread", json!({})).await,
            ));
        });
    }

    pub(super) fn received_counts(&mut self, result: crate::model::Result<Value>) {
        let acknowledging = std::mem::take(&mut self.inbox.pending);
        if acknowledging {
            self.inbox.epoch += 1;
        }
        match result {
            Ok(counts) if counts.is_object() => {
                if self.inbox.counts != counts {
                    self.inbox.counts = counts;
                    for screen in std::iter::once(&mut self.screen).chain(&mut self.stack) {
                        if screen.route.name == "messages" && !screen.stale {
                            screen.edit().extra["unread"] = self.inbox.counts.clone();
                        }
                    }
                    self.invalidate();
                }
            }
            Err(error) if acknowledging => self.offer(error, "重试", run("ui.retrySystem"), 5000),
            _ => {}
        }
    }

    pub(super) fn inbox_loaded(&mut self) {
        let page = &self.screen.page.extra;
        if page["inboxUser"].is_null() || page["inboxUser"] != self.auth["user"]["id"] {
            return;
        }
        if !self.inbox.pending
            && self.inbox.load_epoch == self.inbox.epoch
            && page["unread"].is_object()
        {
            self.inbox.epoch += 1;
            self.received_counts(Ok(page["unread"].clone()));
        } else {
            self.screen.edit().extra["unread"] = self.inbox.counts.clone();
        }
        let route = &self.screen.route;
        if route.params["tab"] == "system"
            && route.params["cursorId"].is_null()
            && !self.inbox.pending
            && self.inbox.counts["system"] != 0
        {
            self.inbox.visible_page = Some(self.generation);
        }
    }

    pub(super) fn acknowledge_visible_messages(&mut self) {
        if self.inbox.visible_page != Some(self.generation)
            || self.screen.route.name != "messages"
            || self.previous.is_some()
            || self.modal.is_some()
            || self.pip
            || self.loading
        {
            return;
        }
        self.inbox.visible_page = None;
        let page = &self.screen.page.extra;
        if page["inboxUser"] != self.auth["user"]["id"] || self.inbox.counts["system"] == 0 {
            return;
        }
        let Some(cursor) = page["readCursor"]
            .as_str()
            .filter(|c| c.parse::<u64>().is_ok_and(|n| n > 0))
        else {
            if self.inbox.counts["system"].as_u64().is_some_and(|n| n > 0) {
                self.offer("系统通知未完整加载", "重试", run("ui.retrySystem"), 5000);
            }
            return;
        };
        if !page["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            return;
        }
        let payload = json!({"cursor":cursor,"userId":page["inboxUser"]});
        self.inbox.epoch += 1;
        self.inbox.pending = true;
        let (host, tx, epoch) = (self.host.clone(), self.tx.clone(), self.inbox.epoch);
        self.runtime.spawn(async move {
            let counts = match call(&host, "messages.readSystem", payload).await {
                Ok(_) => call(&host, "messages.unread", json!({}))
                    .await
                    .map_err(|_| "未能同步未读数量".to_string()),
                Err(_) => Err("系统通知已读同步失败".to_string()),
            };
            let _ = tx.send(Event::Unread(epoch, counts));
        });
    }
}
