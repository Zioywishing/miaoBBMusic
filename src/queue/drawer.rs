use super::{Action, Block, Button, Page, Queue, Value, json, same};

impl Queue {
    pub(super) fn row_action(&self, method: &'static str, index: usize) -> Action {
        let row = &self.list.items[index];
        Action::Run(
            method,
            json!({"index":index,"videoId":row.video_id,"partId":row.part_id}),
        )
    }

    /// Light-weight overlay fields for route.params.playerUi. Rendering a
    /// playback frame never needs to materialize the entire drawer.
    pub fn player_ui(&self) -> Value {
        let dormant = self.dormant_entry();
        let current = self.view.playing.as_ref().or(dormant);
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

    /// Drawer and diagnostic snapshot. Inline reading uses the borrowed projection.
    pub fn extra(&self) -> Value {
        let prefs = &self.view;
        let enabled = prefs.enabled;
        let mut data = self.player_ui();
        data["enabled"] = json!(enabled);
        data["ready"] = json!(self.view.ready);
        data["items"] = if enabled {
            json!(self.list.items)
        } else {
            json!([])
        };
        data["currentItem"] = if enabled {
            json!(self.list.current.map(|i| &self.list.items[i]))
        } else {
            json!(self.view.playing)
        };
        data["currentIndex"] = if enabled {
            json!(self.list.current.map_or(-1, |i| i as i64))
        } else {
            json!(-1)
        };
        data["playMode"] = json!(prefs.mode);
        data["autoNext"] = json!(prefs.auto);
        data["restoreQueueOnLaunch"] = json!(enabled && prefs.restore);
        data["bookmarks"] = json!(self.practice.bookmarks);
        data
    }

    pub fn page(&self) -> Page {
        let prefs = &self.view;
        let enabled = prefs.enabled;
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
            Button::new(prefs.mode_label.clone(), run("queue.mode")),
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
        if !self.view.ready && self.error.is_none() {
            blocks.push(Block::Text("正在读取播放设置…".into()));
        }
        if self.view.updating {
            blocks.push(Block::Text("正在保存播放设置…".into()));
        }
        if let Some((message, retry)) = &self.error {
            blocks.push(Block::Text(message.clone()));
            blocks.push(Block::Buttons(vec![Button::new("重试", retry.clone())]));
        }
        if self.view.live {
            blocks.push(Block::Text("直播不参与队列连播和区间循环".into()));
        }
        self.practice_blocks(&mut blocks);
        if enabled {
            blocks.push(Block::Section(format!("播放队列 · {count}")));
            if count == 0 && self.view.ready {
                blocks.push(Block::Empty("队列为空，可从视频或收藏夹加入".into()));
            }
            for (index, entry) in self.list.items.iter().enumerate() {
                let mut meta = Vec::new();
                if self.list.current == Some(index) {
                    let status = if self.lookup.is_some() {
                        "正在读取分 P…"
                    } else if self.view.playing.as_ref().is_some_and(|v| same(v, entry)) {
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
