use super::{Action, Block, Button, Cell, Duration, Instant, Queue, Value, json};

#[derive(Default)]
pub(super) struct Practice {
    pub a: Option<u64>,
    pub b: Option<u64>,
    jump: Cell<bool>,
    pub count: Cell<u64>,
    pub changed: Cell<bool>,
    seeking: Cell<Option<Instant>>,
    pub bookmarks: Vec<Value>,
    pub loading: bool,
    pub saving: bool,
    pub error: Option<(String, Action)>,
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

    pub fn set(&mut self, a: Option<u64>, b: Option<u64>, jump: bool) {
        self.a = a;
        self.b = b;
        self.count.set(0);
        self.seeking.set(None);
        self.jump.set(jump);
    }
}

impl Queue {
    pub(super) fn practice_blocks(&self, blocks: &mut Vec<Block>) {
        if self.view.playing.is_none() {
            return;
        }
        let p = &self.practice;
        let session = self.view.session;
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
