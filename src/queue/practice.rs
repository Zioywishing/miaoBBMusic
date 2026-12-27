use super::{Action, Block, Button, Cell, Duration, Instant, Queue, Request, Result, Value, json};

// Interactive points move in half-second steps. NativeHost also accepts
// shorter existing bookmarks (100 ms minimum) from imported libraries.
const STEP: u64 = 500;

#[derive(Default)]
pub(super) struct Practice {
    pub a: Option<u64>,
    pub b: Option<u64>,
    jump: Cell<bool>,
    pub count: Cell<u64>,
    pub changed: Cell<bool>,
    seeking: Cell<Option<Instant>>,
    pub bookmarks: Vec<Value>,
    loading: bool,
    saving: bool,
    error: Option<(String, Action)>,
}

impl Practice {
    pub fn range(&self) -> Option<(u64, u64)> {
        self.a.zip(self.b).filter(|(a, b)| a < b)
    }

    pub fn seek(&self, position: u64) -> Option<u64> {
        let (a, b) = self.range()?;
        let jump = self.jump.replace(false);
        if !jump {
            if position < b {
                self.seeking.set(None);
                return None;
            }
            // Decoder snapshots can still show the old timestamp during a seek.
            if self
                .seeking
                .get()
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                return None;
            }
            self.count.set(self.count.get().saturating_add(1));
            self.changed.set(true);
        }
        self.seeking.set(Some(Instant::now()));
        Some(a)
    }

    pub fn ended(&self) {
        // Some decoders end one frame short of B. Keep the same practice
        // range while seeking from the end, without dispatching a new Play.
        if self.seeking.get().is_none() && !self.jump.replace(true) {
            self.count.set(self.count.get().saturating_add(1));
            self.changed.set(true);
        }
    }

    fn set(&mut self, a: Option<u64>, b: Option<u64>, jump: bool) {
        self.a = a;
        self.b = b;
        self.count.set(0);
        self.seeking.set(None);
        self.jump.set(jump);
    }

    fn mark(&mut self, first: bool, position: u64, duration: u64) -> Result<()> {
        let at = position.min(duration);
        let (mut a, mut b) = if first {
            (Some(at), self.b)
        } else {
            (self.a, Some(at))
        };
        if let (Some(x), Some(y)) = (a, b) {
            let start = x.min(y);
            let end = x.max(y).max(start.saturating_add(STEP)).min(duration);
            if end.saturating_sub(start) < 100 {
                return Err("循环区间太短".into());
            }
            a = Some(start);
            b = Some(end);
        }
        self.set(a, b, false);
        Ok(())
    }

    fn nudge(&mut self, first: bool, delta: i64, duration: u64) -> Result<()> {
        let (mut a, mut b) = (self.a, self.b);
        if first {
            let max = b.map_or(duration, |end| end.saturating_sub(STEP));
            a = Some(
                a.ok_or("请先设置 A 点")?
                    .saturating_add_signed(delta)
                    .min(max),
            );
        } else {
            let min = a.unwrap_or_default().saturating_add(STEP);
            b = Some(
                b.ok_or("请先设置 B 点")?
                    .saturating_add_signed(delta)
                    .max(min)
                    .min(duration),
            );
        }
        self.set(a, b, false);
        Ok(())
    }

    pub fn loaded(&mut self, method: &str, payload: Value, result: Result<Vec<Value>>) {
        if method == "bookmarks.list" {
            self.loading = false;
        } else {
            self.saving = false;
        }
        match result {
            Ok(items) => {
                self.bookmarks = items;
                self.error = None;
            }
            Err(message) => {
                let action = match method {
                    "bookmarks.save" => "queue.bookmarkSave",
                    "bookmarks.remove" => "queue.bookmarkRemove",
                    _ => "queue.bookmarks",
                };
                self.error = Some((message, Action::Run(action, payload)));
            }
        }
    }
}

impl Queue {
    pub(super) fn load_bookmarks(&mut self) {
        let Some(target) = &self.playing else {
            return;
        };
        self.practice.loading = true;
        self.practice.error = None;
        self.store.submit(Request::Bookmarks(
            self.session,
            "bookmarks.list",
            json!({"videoId":target.video_id,"partId":target.part_id,"session":self.session}),
        ));
    }

    pub(super) fn practice_action(
        &mut self,
        method: &str,
        payload: &Value,
        position: u64,
    ) -> Result<()> {
        let current = self.playing.as_ref().ok_or("请先播放视频")?;
        if payload["session"]
            .as_u64()
            .is_some_and(|s| s != self.session)
        {
            return Err("当前视频已切换".into());
        }
        let duration = if current.duration_ms == 0 {
            u64::MAX
        } else {
            current.duration_ms
        };
        let p = &mut self.practice;
        match method {
            "queue.loopA" | "queue.loopB" => {
                p.mark(
                    method == "queue.loopA",
                    payload["positionMs"].as_u64().unwrap_or(position),
                    duration,
                )?;
            }
            "queue.nudgeA" | "queue.nudgeB" => {
                let delta = payload["deltaMs"].as_i64().ok_or("调整时间无效")?;
                p.nudge(method == "queue.nudgeA", delta, duration)?;
            }
            "queue.loopClear" => p.set(None, None, false),
            "queue.loopRange" | "queue.bookmarkApply" => {
                let range = if method == "queue.bookmarkApply" {
                    p.bookmarks
                        .iter()
                        .find(|b| b["id"] == payload["id"])
                        .ok_or("书签不存在")?
                } else {
                    payload
                };
                let a = range["startMs"].as_u64().ok_or("缺少起点")?;
                let b = range["endMs"].as_u64().ok_or("缺少终点")?.min(duration);
                if b.saturating_sub(a) < 100 {
                    return Err("循环区间无效".into());
                }
                p.set(Some(a), Some(b), true);
            }
            "queue.bookmarks" => self.load_bookmarks(),
            "queue.bookmarkSave" | "queue.bookmarkRemove" => {
                if p.saving {
                    return Err("正在更新书签".into());
                }
                let mut request = json!({"videoId":current.video_id,"partId":current.part_id,"session":self.session});
                let rpc = if method == "queue.bookmarkSave" {
                    let (a, b) = p.range().ok_or("请先设置 A 和 B 两点")?;
                    request["startMs"] = json!(a);
                    request["endMs"] = json!(b);
                    request["label"] = json!(payload["label"].as_str().unwrap_or("").trim());
                    "bookmarks.save"
                } else {
                    if !p.bookmarks.iter().any(|b| b["id"] == payload["id"]) {
                        return Err("书签不存在".into());
                    }
                    request["id"] = payload["id"].clone();
                    "bookmarks.remove"
                };
                p.saving = true;
                p.error = None;
                self.store
                    .submit(Request::Bookmarks(self.session, rpc, request));
            }
            _ => return Err("未知的队列操作".into()),
        }
        if self.practice.range().is_some() {
            self.countdown = None;
        }
        Ok(())
    }

    pub(super) fn practice_blocks(&self, blocks: &mut Vec<Block>) {
        if self.playing.is_none() {
            return;
        }
        let p = &self.practice;
        let session = self.session;
        let run = |op| Action::Run(op, json!({"session":session}));
        blocks.push(Block::Section(match p.count.get() {
            0 => "A-B 循环".into(),
            count => format!("A-B 循环 · 已循环 {count} 次"),
        }));
        let mut buttons = Vec::new();
        for (name, op, pos) in [("A", "queue.loopA", p.a), ("B", "queue.loopB", p.b)] {
            let label = pos.map_or_else(
                || format!("设 {name} 点"),
                |ms| format!("{name} {}", time(ms)),
            );
            buttons.push(Button::new(label, run(op)).active(pos.is_some()));
        }
        if p.a.is_some() || p.b.is_some() {
            buttons.push(Button::new("清除循环", run("queue.loopClear")));
        }
        blocks.push(Block::Buttons(buttons));
        if let Some((a, b)) = p.range() {
            let mut edits = Vec::new();
            for (name, op) in [("A", "queue.nudgeA"), ("B", "queue.nudgeB")] {
                for (sign, delta) in [("−", -500), ("+", 500)] {
                    edits.push(Button::new(
                        format!("{name} {sign}0.5s"),
                        Action::Run(op, json!({"session":session, "deltaMs":delta})),
                    ));
                }
            }
            blocks.push(Block::Buttons(edits));
            if !p.saving {
                blocks.push(Block::Buttons(vec![Button::new(
                    "保存片段书签",
                    Action::Input {
                        label: "书签名称".into(),
                        initial: format!("{} – {}", time(a), time(b)),
                        submit: Box::new(Action::Run(
                            "queue.bookmarkSave",
                            json!({"session":session, "label":"$input"}),
                        )),
                    },
                )]));
            }
        }
        if p.loading || p.saving {
            blocks.push(Block::Text(
                if p.saving {
                    "正在更新书签…"
                } else {
                    "正在读取书签…"
                }
                .into(),
            ));
        }
        if let Some((msg, retry)) = &p.error {
            blocks.push(Block::Text(format!("书签更新失败，{msg}")));
            blocks.push(Block::Buttons(vec![Button::new("重试", retry.clone())]));
        }
        if !p.bookmarks.is_empty() {
            blocks.push(Block::Section("片段书签".into()));
        }
        for entry in &p.bookmarks {
            let payload = json!({"session":session,"id":entry["id"]});
            let a = entry["startMs"].as_u64().unwrap_or_default();
            let b = entry["endMs"].as_u64().unwrap_or_default();
            let status = if p.range() == Some((a, b)) {
                "循环中 · "
            } else {
                ""
            };
            let buttons = if p.saving {
                Vec::new()
            } else {
                vec![Button::new(
                    "删除",
                    Action::Confirm(
                        "删除这个片段书签？".into(),
                        Box::new(Action::Run("queue.bookmarkRemove", payload.clone())),
                    ),
                )]
            };
            blocks.push(Block::Row {
                title: entry["label"].as_str().unwrap_or("片段").into(),
                meta: format!("{status}{} – {}", time(a), time(b)),
                image: String::new(),
                action: Action::Run("queue.bookmarkApply", payload),
                buttons,
            });
        }
    }
}

fn time(ms: u64) -> String {
    format!("{:02}:{:02}.{}", ms / 60_000, ms / 1000 % 60, ms / 100 % 10)
}
