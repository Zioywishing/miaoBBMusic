//! Opt-in elapsed-time profiles for a single UI thread. Start a recording on
//! the host, use static labels in the core or any plugin, then finish it on
//! the same thread. The tree merges repeated calls with the same parent.
//! A frame owns its storage. No process-wide subscriber, clock or I/O is
//! needed when the feature is disabled.

#[cfg(not(feature = "profiling"))]
#[inline(always)]
pub fn scope(_: &'static str) -> Disabled {
    Disabled
}
#[cfg(not(feature = "profiling"))]
pub struct Disabled;

#[cfg(feature = "profiling")]
pub use enabled::*;

#[cfg(feature = "profiling")]
mod enabled {
    use std::{cell::RefCell, marker::PhantomData, rc::Rc, time::Instant};

    /// Bound both work and transport size even for recursive widgets.
    pub const MAX_NODES: usize = 64;

    #[derive(Debug)]
    pub struct Node {
        /// Zero denotes the implicit root. Other indices start at one.
        pub parent: usize,
        pub name: &'static str,
        pub calls: u32,
        pub inclusive_ns: u64,
    }

    #[derive(Default, Debug)]
    pub struct Profile {
        pub nodes: Vec<Node>,
        /// Dropped scopes are included in the nearest measured parent's self time.
        pub truncated: bool,
    }

    #[derive(Default)]
    struct Recorder {
        id: u64,
        active: bool,
        current: usize,
        data: Profile,
    }
    thread_local! {
        static RECORDER: RefCell<Recorder> = RefCell::default();
    }

    /// Never send a recording or a span guard across threads.
    pub struct Recording(u64, PhantomData<Rc<()>>);

    impl Recording {
        /// A nested host must not reset the parent recording.
        pub fn start() -> Option<Self> {
            RECORDER.with_borrow_mut(|r| {
                if r.active {
                    return None;
                }
                r.id = r.id.wrapping_add(1);
                r.active = true;
                r.current = 0;
                r.data = Profile::default();
                Some(Self(r.id, PhantomData))
            })
        }

        pub fn finish(self) -> Profile {
            RECORDER.with_borrow_mut(|r| {
                r.data.truncated |= r.current != 0;
                std::mem::take(&mut r.data)
            })
        }
    }
    impl Drop for Recording {
        fn drop(&mut self) {
            RECORDER.with_borrow_mut(|r| {
                if r.id == self.0 {
                    r.active = false;
                    r.data = Profile::default();
                }
            });
        }
    }

    #[must_use = "keep the scope guard alive while doing the measured work"]
    pub struct Scope(Option<(u64, usize, Instant)>, PhantomData<Rc<()>>);

    pub fn scope(name: &'static str) -> Scope {
        let item = RECORDER.with_borrow_mut(|r| {
            if !r.active {
                return None;
            }
            let parent = r.current;
            let nodes = &mut r.data.nodes;
            let i = if let Some(i) = nodes
                .iter()
                .position(|n| n.parent == parent && n.name == name)
            {
                i
            } else if nodes.len() == MAX_NODES {
                r.data.truncated = true;
                return None;
            } else {
                nodes.push(Node {
                    parent,
                    name,
                    calls: 0,
                    inclusive_ns: 0,
                });
                nodes.len() - 1
            };
            r.current = i + 1;
            Some((r.id, i, Instant::now()))
        });
        Scope(item, PhantomData)
    }
    impl Drop for Scope {
        fn drop(&mut self) {
            let Some((id, i, start)) = self.0 else { return };
            let elapsed = start.elapsed().as_nanos() as u64;
            RECORDER.with_borrow_mut(|r| {
                if !r.active || r.id != id {
                    return;
                }
                if r.current != i + 1 {
                    r.data.truncated = true;
                    return;
                }
                let n = &mut r.data.nodes[i];
                n.calls = n.calls.saturating_add(1);
                n.inclusive_ns = n.inclusive_ns.saturating_add(elapsed);
                r.current = n.parent;
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn folded_calls_are_separate_under_different_parents() {
            let frame = Recording::start().unwrap();
            assert!(Recording::start().is_none());
            for name in ["build", "replay"] {
                let _outer = scope(name);
                for _ in 0..5 {
                    let _inner = scope("text");
                }
            }
            let p = frame.finish();
            assert!(!p.truncated);
            assert_eq!(p.nodes.len(), 4);
            for i in [0, 2] {
                assert_eq!(p.nodes[i + 1].calls, 5);
                assert_eq!(p.nodes[i + 1].parent, i + 1);
                assert!(p.nodes[i].inclusive_ns >= p.nodes[i + 1].inclusive_ns);
            }
        }

        #[test]
        fn unbalanced_frames_and_stale_guards_do_not_poison_the_next_frame() {
            let frame = Recording::start().unwrap();
            let old = scope("old");
            assert!(frame.finish().truncated);
            let next = Recording::start().unwrap();
            drop(old);
            drop(scope("new"));
            let p = next.finish();
            assert!(!p.truncated);
            assert_eq!(p.nodes[0].calls, 1);
        }

        #[test]
        fn bounds_recursive_scopes_and_isolates_threads() {
            let frame = Recording::start().unwrap();
            let mut guards = (0..MAX_NODES + 2)
                .map(|_| scope("recurse"))
                .collect::<Vec<_>>();
            while guards.pop().is_some() {}
            std::thread::spawn(|| {
                let other = Recording::start().unwrap();
                assert!(other.finish().nodes.is_empty());
            })
            .join()
            .unwrap();
            let data = frame.finish();
            assert!(data.truncated);
            assert_eq!(data.nodes.len(), MAX_NODES);
            assert!(data.nodes.iter().all(|n| n.calls == 1));
        }
    }
}
