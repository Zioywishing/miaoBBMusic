use super::{Action, Cell, Duration, Instant, Value};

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
