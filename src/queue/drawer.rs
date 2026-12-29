use super::{
    Action, Block, Button, List, Mode, Page, Queue, Request, Result, Value, item, json, same,
};

impl Queue {
    pub(super) fn row_action(&self, method: &'static str, index: usize) -> Action {
        let row = &self.list.items[index];
        Action::Run(
            method,
            json!({"index":index,"videoId":row.video_id,"partId":row.part_id}),
        )
    }

    fn row(&self, payload: &Value) -> Result<usize> {
        let index = payload["index"]
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .ok_or("缺少队列位置")?;
        let row = self.list.items.get(index).ok_or("队列位置无效")?;
        if payload["videoId"].is_string()
            && (payload["videoId"] != row.video_id || payload["partId"] != row.part_id)
        {
            return Err("队列已更新，请重新选择".into());
        }
        Ok(index)
    }

    fn update(&mut self, patch: Value) -> Result<()> {
        // A drawer action may only persist the three queue preferences.
        let patch = if let Some(mode) = patch["playMode"].as_str().and_then(Mode::parse) {
            self.countdown = None;
            self.save_at = Some(std::time::Instant::now() + super::SAVE_DELAY);
            json!({"playMode":mode.name()})
        } else if let Some(enabled) = patch["autoPlayNext"].as_bool() {
            if !enabled {
                self.countdown = None;
            }
            json!({"autoPlayNext":enabled,"autoNext":enabled})
        } else if let Some(enabled) = patch["restoreQueueOnLaunch"].as_bool() {
            json!({"restoreQueueOnLaunch":enabled})
        } else {
            return Err("队列设置无效".into());
        };
        self.updates.push_back(patch.clone());
        self.store.submit(Request::Update(patch));
        Ok(())
    }

    pub fn handle(&mut self, method: &str, payload: Value, position_ms: u64) -> Result<()> {
        match method {
            "queue.mode" => {
                let mode = match payload.get("mode") {
                    Some(v) => v.as_str().and_then(Mode::parse).ok_or("播放模式无效")?,
                    None if self.queue_enabled() => self.prefs().mode.cycle(),
                    None => match self.prefs().mode {
                        Mode::Single => Mode::Order,
                        _ => Mode::Single,
                    },
                };
                self.update(json!({"playMode":mode.name()}))?;
            }
            "queue.autoNext" => {
                let enabled = payload["enabled"].as_bool().unwrap_or(!self.prefs().auto);
                self.update(json!({"autoPlayNext":enabled}))?;
            }
            "queue.restore" => {
                if !self.queue_enabled() {
                    return Err("本地播放队列已关闭".into());
                }
                let enabled = payload["enabled"]
                    .as_bool()
                    .unwrap_or(!self.prefs().restore);
                self.update(json!({"restoreQueueOnLaunch":enabled}))?;
            }
            "queue.settings" => self.update(payload)?,
            "queue.refresh" => self.store.submit(Request::Refresh),
            "queue.context" => self.context(&payload),
            "queue.close" => self.detach(),
            "queue.reload" => self.store.submit(Request::Load),
            "queue.save" => self.changed(),
            "queue.history" => {
                let started = payload["started"].as_u64().ok_or("记录时间无效")?;
                self.store
                    .submit(Request::History(started, payload["item"].clone()));
            }
            "queue.next" => self.next(),
            "queue.prev" => self.prev(),
            "queue.confirmAutoNext" => self.confirm_next(),
            "queue.cancelAutoNext" => self.countdown = None,
            "queue.current" => {
                if !self.queue_enabled() {
                    return Err("本地播放队列已关闭".into());
                }
                self.select(self.current_or_first().ok_or("队列为空")?);
            }
            "queue.play" => {
                if !self.queue_enabled() {
                    return Err("本地播放队列已关闭".into());
                }
                self.select(self.row(&payload)?);
            }
            "queue.insertNext" => {
                if !self.queue_enabled() {
                    return Err("本地播放队列已关闭".into());
                }
                if let Some(items) = payload["items"].as_array() {
                    for entry in items.iter().rev().filter_map(item) {
                        self.list.insert_next(entry);
                    }
                } else {
                    self.list.insert_next(item(&payload).ok_or("无效的视频")?);
                }
                self.countdown = None;
                self.changed();
            }
            "queue.up" | "queue.down" | "queue.move" => {
                if !self.queue_enabled() {
                    return Err("本地播放队列已关闭".into());
                }
                let from = self.row(&payload)?;
                let to = match method {
                    "queue.up" => from.checked_sub(1),
                    "queue.down" => from.checked_add(1),
                    _ => payload["to"].as_u64().and_then(|i| usize::try_from(i).ok()),
                }
                .filter(|i| *i < self.list.items.len())
                .ok_or("目标位置无效")?;
                self.list.move_item(from, to);
                self.countdown = None;
                self.changed();
            }
            "queue.remove" => {
                if !self.queue_enabled() {
                    return Err("本地播放队列已关闭".into());
                }
                let index = self.row(&payload)?;
                if self.list.current == Some(index) {
                    self.cancel_selection();
                }
                self.list.remove(index);
                self.countdown = None;
                self.changed();
            }
            "queue.clear" => {
                self.cancel_selection();
                self.list = List::default();
                if self.queue_enabled() {
                    self.changed();
                }
            }
            _ => self.practice_action(method, &payload, position_ms)?,
        }
        self.error = None;
        self.dirty = true;
        Ok(())
    }

    /// Light-weight overlay fields for route.params.playerUi. Rendering a
    /// playback frame never needs to materialize the entire drawer.
    pub fn player_ui(&self) -> Value {
        let dormant = self.dormant_entry();
        let current = self.playing.as_ref().or(dormant);
        json!({
            "canPrev": self.can_prev(), "canNext": self.can_next(),
            "authorName": current.map(|v| &v.author_name),
            "dormant": dormant.is_some(),
            "loopA": self.practice.a, "loopB": self.practice.b,
            "loopCount": self.practice.count.get(),
            "autoNextTarget": self.countdown.as_ref().map(|v| &v.target),
            "autoNextSeconds": self.countdown.as_ref().map(|v| v.seconds)
        })
    }

    /// Shared with the catalog detail screen's queue tab.
    pub fn extra(&self) -> Value {
        let prefs = self.prefs();
        let enabled = prefs.enabled;
        let mode = if enabled || prefs.mode == Mode::Single {
            prefs.mode
        } else {
            Mode::Order
        };
        let mut data = self.player_ui();
        data["enabled"] = json!(enabled);
        data["ready"] = json!(self.ready);
        data["items"] = if enabled {
            json!(self.list.items)
        } else {
            json!([])
        };
        data["currentItem"] = if enabled {
            json!(self.list.current.map(|i| &self.list.items[i]))
        } else {
            json!(self.playing)
        };
        data["currentIndex"] = if enabled {
            json!(self.list.current.map_or(-1, |i| i as i64))
        } else {
            json!(-1)
        };
        data["playMode"] = json!(mode.name());
        data["autoNext"] = json!(prefs.auto);
        data["restoreQueueOnLaunch"] = json!(enabled && prefs.restore);
        data["bookmarks"] = json!(self.practice.bookmarks);
        data
    }

    pub fn page(&self) -> Page {
        let prefs = self.prefs();
        let enabled = prefs.enabled;
        let mode = if enabled || prefs.mode == Mode::Single {
            prefs.mode
        } else {
            Mode::Order
        };
        let count = if enabled { self.list.items.len() } else { 0 };
        let mut blocks = Vec::new();
        let run = |method| Action::Run(method, Value::Null);
        if let Some(next) = &self.countdown {
            blocks.push(Block::Text(format!(
                "{} 秒后播放 {}",
                next.seconds, next.target.title
            )));
            blocks.push(Block::Buttons(vec![
                Button::new("立即播放", run("queue.confirmAutoNext")).active(true),
                Button::new("取消连播", run("queue.cancelAutoNext")),
            ]));
        }
        let mut commands = vec![
            Button::new(mode.label(), run("queue.mode")),
            Button::new(
                if prefs.auto {
                    "自动连播已开"
                } else {
                    "自动连播已关"
                },
                run("queue.autoNext"),
            )
            .active(prefs.auto),
        ];
        if enabled && count > 0 {
            commands.push(Button::new(
                "清空",
                Action::Confirm("清空播放队列？".into(), Box::new(run("queue.clear"))),
            ));
        }
        blocks.push(Block::Buttons(commands));
        if !self.ready && self.error.is_none() {
            blocks.push(Block::Text("正在读取播放设置…".into()));
        }
        if !self.updates.is_empty() {
            blocks.push(Block::Text("正在保存播放设置…".into()));
        }
        if let Some((message, retry)) = &self.error {
            blocks.push(Block::Text(message.clone()));
            blocks.push(Block::Buttons(vec![Button::new("重试", retry.clone())]));
        }
        if self.live {
            blocks.push(Block::Text("直播不参与队列连播和区间循环".into()));
        }
        self.practice_blocks(&mut blocks);
        if enabled {
            blocks.push(Block::Section(format!("播放队列 · {count}")));
            if count == 0 && self.ready {
                blocks.push(Block::Empty("队列为空，可从视频或收藏夹加入".into()));
            }
            for (index, entry) in self.list.items.iter().enumerate() {
                let mut meta = Vec::new();
                if self.list.current == Some(index) {
                    let status = if self.lookup.is_some() {
                        "正在读取分 P…"
                    } else if self.playing.as_ref().is_some_and(|v| same(v, entry)) {
                        "当前播放"
                    } else {
                        "已选中"
                    };
                    meta.push(status.to_owned());
                }
                if !entry.author_name.is_empty() {
                    meta.push(entry.author_name.clone());
                }
                if entry.duration_ms > 0 {
                    let s = entry.duration_ms / 1000;
                    meta.push(format!("{}:{:02}", s / 60, s % 60));
                }
                let mut options = Vec::new();
                if self.list.current != Some(index) && count > 1 {
                    options.push(Button::new(
                        "下一个播放",
                        Action::Run("queue.insertNext", json!(entry)),
                    ));
                }
                if index > 0 {
                    options.push(Button::new("上移", self.row_action("queue.up", index)));
                }
                if index + 1 < count {
                    options.push(Button::new("下移", self.row_action("queue.down", index)));
                }
                options.push(Button::new("移除", self.row_action("queue.remove", index)));
                blocks.push(Block::Row {
                    title: if entry.title.is_empty() {
                        entry.video_id.clone()
                    } else {
                        entry.title.clone()
                    },
                    meta: meta.join(" · "),
                    image: entry.cover_id.clone().unwrap_or_default(),
                    action: if self.lookup.is_some() && self.list.current == Some(index) {
                        Action::None
                    } else {
                        self.row_action("queue.play", index)
                    },
                    buttons: vec![Button::new("更多", Action::Menu(options))],
                });
            }
        }
        Page {
            title: "播放队列".into(),
            blocks,
            extra: self.extra(),
            ..Page::default()
        }
    }
}
