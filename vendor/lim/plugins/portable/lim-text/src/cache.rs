//! Immutable SkParagraph layouts for retained UI remounts.
use crate::textlayout::Paragraph;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

struct Entry<K> {
    text: Box<str>,
    width: f32,
    style: K,
    paragraph: Rc<Paragraph>,
}

/// A bounded LRU owned by one scene and font collection. Include all style,
/// locale and rich-text inputs in K. Clear on font replacement or user change.
/// Input editors should retain their own mutable paragraph instead.
pub struct LayoutCache<K> {
    entries: RefCell<VecDeque<Entry<K>>>,
    capacity: usize,
    max_text_bytes: usize,
}

impl<K: PartialEq + Clone> LayoutCache<K> {
    pub fn new(capacity: usize, max_text_bytes: usize) -> Self {
        Self {
            entries: RefCell::default(),
            capacity,
            max_text_bytes,
        }
    }

    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
    }

    /// Build on a miss and perform the width-dependent layout exactly once.
    /// Long strings and invalid widths do not enter the cache.
    pub fn layout(
        &self,
        text: &str,
        width: f32,
        style: &K,
        build: impl FnOnce() -> Paragraph,
    ) -> Rc<Paragraph> {
        let retain = self.capacity > 0
            && text.len() <= self.max_text_bytes
            && width.is_finite()
            && width >= 0.;
        let width = if width.is_finite() { width.max(0.) } else { 0. };
        if retain {
            let mut queue = self.entries.borrow_mut();
            if let Some(i) = queue.iter().position(|entry| {
                entry.width == width && &*entry.text == text && &entry.style == style
            }) {
                let entry = queue.remove(i).expect("index from same queue");
                let paragraph = entry.paragraph.clone();
                queue.push_front(entry);
                return paragraph;
            }
        }
        let _scope = lim_ui_core::profile::scope("ShapeMiss");
        let mut paragraph = build();
        paragraph.layout(width);
        let paragraph = Rc::new(paragraph);
        if retain {
            let mut queue = self.entries.borrow_mut();
            if queue.len() >= self.capacity {
                queue.pop_back();
            }
            queue.push_front(Entry {
                text: text.into(),
                width,
                style: style.clone(),
                paragraph: paragraph.clone(),
            });
        }
        paragraph
    }
}
