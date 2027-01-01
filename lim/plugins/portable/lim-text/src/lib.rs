//! Ultra-thin native `SkParagraph` bridge for `lim-ui-core`.
//!
//! Zero RichText/Span secondary DSL: callers construct native [`textlayout::Paragraph`] instances
//! directly with [`textlayout::FontCollection`], [`textlayout::ParagraphBuilder`],
//! [`textlayout::ParagraphStyle`], and [`textlayout::TextStyle`].
//!
//! This crate bridges native `SkParagraph` into `lim-ui-core`'s [`CustomLayout`] (preserving strict
//! `RunMode::ComputeSize` speculative-probe isolation) and [`Reactive<skia_safe::Picture>`] (with
//! optional revision-slot invalidation for same-size text edits).

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use lim_ui_core::taffy::{
    AvailableSpace, LayoutInput, LayoutOutput, ResolveOrZero, RunMode, Size,
};
use lim_ui_core::{CustomLayout, Dependency, EngineError, LayoutContext, Reactive, ResolveError, Slot, UiEngine};
use skia_safe as sk;

pub use skia_safe::textlayout;
mod cache;
pub use cache::LayoutCache;

/// Finite upper-bound width used when Taffy requests `AvailableSpace::MaxContent`.
const MAX_CONTENT_FINITE_WIDTH: f32 = 1.0e7;

/// Unbounded layout width used for single-line horizontal text inputs so text never wraps.
const SINGLE_LINE_UNBOUNDED_WIDTH: f32 = 1_000_000.0;

/// Errors returned by `lim-text` measurement, recording, and engine synchronization APIs.
#[derive(Debug, Clone, PartialEq)]
pub enum TextError {
    /// Layout width must be finite and `>= 0.0`.
    InvalidWidth(f32),
    /// Skia failed to record a `Picture` for the paragraph.
    EmptyParagraph,
    /// Underlying `lim-ui-core` engine error.
    Engine(EngineError),
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWidth(w) => write!(f, "invalid paragraph layout width: {w} (must be finite and >= 0.0)"),
            Self::EmptyParagraph => f.write_str("failed to record paragraph picture"),
            Self::Engine(err) => write!(f, "engine error: {err}"),
        }
    }
}

impl std::error::Error for TextError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Engine(err) => Some(err),
            _ => None,
        }
    }
}

impl From<EngineError> for TextError {
    fn from(err: EngineError) -> Self {
        Self::Engine(err)
    }
}

/// Measured layout metrics extracted directly from native `skia_safe::textlayout::Paragraph`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMetrics {
    /// Width of the longest laid-out line (`Paragraph::longest_line()`).
    pub width: f32,
    /// Total laid-out paragraph height (`Paragraph::height()`).
    pub height: f32,
    /// Intrinsic width without soft wrapping (`Paragraph::max_intrinsic_width()`).
    pub max_intrinsic_width: f32,
    /// Minimum intrinsic width at widest unbreakable run (`Paragraph::min_intrinsic_width()`).
    pub min_intrinsic_width: f32,
    /// First-line alphabetic baseline offset (`Paragraph::alphabetic_baseline()`).
    pub alphabetic_baseline: f32,
    /// Total number of laid-out lines (`Paragraph::line_number()`).
    pub line_count: usize,
}

/// Visual line affinity for a text offset at a soft-wrapped line boundary, mapping directly to
/// [`skia_safe::textlayout::Affinity`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextAffinity {
    /// Associated with the preceding glyph (e.g. end of the previous visual line at a soft wrap).
    Upstream,
    /// Associated with the following glyph (e.g. start of the next visual line at a soft wrap).
    #[default]
    Downstream,
}

impl From<sk::textlayout::Affinity> for TextAffinity {
    #[inline]
    fn from(value: sk::textlayout::Affinity) -> Self {
        match value {
            sk::textlayout::Affinity::Upstream => Self::Upstream,
            sk::textlayout::Affinity::Downstream => Self::Downstream,
        }
    }
}

impl From<TextAffinity> for sk::textlayout::Affinity {
    #[inline]
    fn from(value: TextAffinity) -> Self {
        match value {
            TextAffinity::Upstream => Self::Upstream,
            TextAffinity::Downstream => Self::Downstream,
        }
    }
}

/// A UTF-16 code-unit offset paired with its [`TextAffinity`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TextPosition {
    /// UTF-16 code-unit offset clamped to a valid Unicode scalar boundary.
    pub offset: u32,
    /// Visual line affinity at ambiguous boundaries such as soft line wraps.
    pub affinity: TextAffinity,
}

impl TextPosition {
    /// Creates a [`TextPosition`] with the given UTF-16 `offset` and [`TextAffinity`].
    #[inline]
    #[must_use]
    pub const fn new(offset: u32, affinity: TextAffinity) -> Self {
        Self { offset, affinity }
    }

    /// Creates a [`TextPosition`] at `offset` with [`TextAffinity::Downstream`].
    #[inline]
    #[must_use]
    pub const fn downstream(offset: u32) -> Self {
        Self {
            offset,
            affinity: TextAffinity::Downstream,
        }
    }
}

/// Retained native `SkParagraph` layout wrapper with revision tracking, probe-safe measurement,
/// and `(revision, width)`-keyed [`skia_safe::Picture`] caching.
pub struct ParagraphLayout {
    paragraph: sk::textlayout::Paragraph,
    revision: u64,
    single_line: bool,
    committed_width: Option<f32>,
    last_committed_width: Option<f32>,
    custom_layout_width: Option<f32>,
    current_paragraph_width: Option<f32>,
    cached_picture: Option<(u64, u32, sk::Picture)>,
}

impl ParagraphLayout {
    /// Wraps a caller-built native [`textlayout::Paragraph`] at revision `1`.
    pub fn new(paragraph: sk::textlayout::Paragraph) -> Self {
        Self {
            paragraph,
            revision: 1,
            single_line: false,
            committed_width: None,
            last_committed_width: None,
            custom_layout_width: None,
            current_paragraph_width: None,
            cached_picture: None,
        }
    }

    /// Configures unbounded single-line layout mode so horizontal text inputs never wrap or
    /// drop glyphs when constrained by a narrower container width.
    pub fn set_single_line(&mut self, single_line: bool) {
        if self.single_line != single_line {
            self.single_line = single_line;
            self.committed_width = None;
            self.current_paragraph_width = None;
            self.cached_picture = None;
        }
    }

    /// Returns `true` when unbounded single-line layout mode is enabled.
    #[inline]
    pub fn is_single_line(&self) -> bool {
        self.single_line
    }

    /// Replaces the underlying [`textlayout::Paragraph`], increments [`Self::revision`], and
    /// clears the cached [`skia_safe::Picture`].
    ///
    /// Note: if the text edit does not change the node's layout size, the caller must also update
    /// the revision `Slot<f32>` passed to [`reactive_picture`] (e.g. via [`sync_revision_slot`])
    /// so `lim-ui-core` invalidates the cached `Picture` binding.
    pub fn replace_paragraph(&mut self, paragraph: sk::textlayout::Paragraph) {
        self.paragraph = paragraph;
        self.revision = self.revision.saturating_add(1);
        self.committed_width = None;
        self.current_paragraph_width = None;
        self.cached_picture = None;
    }

    /// Returns the monotonic content revision of this paragraph (starts at `1`).
    #[inline]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the last committed draw layout width, if any.
    #[inline]
    pub fn committed_width(&self) -> Option<f32> {
        self.committed_width
    }

    /// Borrows the underlying native [`textlayout::Paragraph`].
    #[inline]
    pub fn paragraph(&self) -> &sk::textlayout::Paragraph {
        &self.paragraph
    }

    fn validate_width(width: f32) -> Result<f32, TextError> {
        if !width.is_finite() || width < 0.0 {
            return Err(TextError::InvalidWidth(width));
        }
        // Normalize -0.0 to +0.0 for deterministic bit-keyed caching.
        Ok(if width == 0.0 { 0.0 } else { width })
    }

    fn layout_paragraph_if_needed(&mut self, width: f32) {
        let _scope = lim_ui_core::profile::scope("TextLayout");
        if self.current_paragraph_width.map(f32::to_bits) != Some(width.to_bits()) {
            self.paragraph.layout(width);
            self.current_paragraph_width = Some(width);
        }
    }

    fn snapshot_metrics(&self) -> TextMetrics {
        TextMetrics {
            width: self.paragraph.longest_line(),
            height: self.paragraph.height(),
            max_intrinsic_width: self.paragraph.max_intrinsic_width(),
            min_intrinsic_width: self.paragraph.min_intrinsic_width(),
            alphabetic_baseline: self.paragraph.alphabetic_baseline(),
            line_count: self.paragraph.line_number(),
        }
    }

    #[inline]
    fn effective_layout_width(&self, width: f32) -> f32 {
        if self.single_line {
            SINGLE_LINE_UNBOUNDED_WIDTH
        } else {
            width
        }
    }

    fn ensure_laid_out(&mut self) {
        let target = if self.single_line {
            SINGLE_LINE_UNBOUNDED_WIDTH
        } else if let Some(committed) = self.committed_width {
            committed
        } else if let Some(prev) = self.last_committed_width.or(self.custom_layout_width) {
            prev
        } else if self.current_paragraph_width.is_some() {
            return;
        } else {
            MAX_CONTENT_FINITE_WIDTH
        };
        self.layout_paragraph_if_needed(target);
    }

    fn default_line_height(&self) -> f32 {
        if let Some(lm) = self.paragraph.get_line_metrics_at(0)
            && lm.height.is_finite()
            && lm.height > 0.0
        {
            return lm.height as f32;
        }
        self.paragraph.height().max(16.0)
    }

    /// Returns the measured horizontal content width of this paragraph (`>= 0.0`).
    #[inline]
    pub fn content_width(&self) -> f32 {
        self.paragraph
            .longest_line()
            .max(self.paragraph.max_intrinsic_width())
            .max(0.0)
    }

    /// Returns the laid-out visual line count of this paragraph (`SkParagraph::line_number`).
    ///
    /// Uses [`Self::committed_width`] if laid out (or the last committed / measured width),
    /// lazily laying out at an unbounded finite width if the paragraph has never been laid out.
    pub fn line_count(&mut self) -> usize {
        self.ensure_laid_out();
        self.paragraph.line_number()
    }

    /// Returns the current [`TextMetrics`] snapshot for this paragraph.
    ///
    /// Uses [`Self::committed_width`] if laid out (or the last committed / measured width),
    /// lazily laying out at an unbounded finite width if the paragraph has never been laid out.
    pub fn metrics(&mut self) -> TextMetrics {
        self.ensure_laid_out();
        self.snapshot_metrics()
    }

    /// Returns `true` when the laid-out paragraph exceeded its configured `max_lines` limit
    /// (`SkParagraph::did_exceed_max_lines`).
    ///
    /// Uses [`Self::committed_width`] if laid out (or the last committed / measured width),
    /// lazily laying out at an unbounded finite width if the paragraph has never been laid out.
    pub fn did_exceed_max_lines(&mut self) -> bool {
        self.ensure_laid_out();
        self.paragraph.did_exceed_max_lines()
    }

    /// Hit-tests paragraph-local coordinates `(x, y)` and returns the nearest valid UTF-16
    /// code-unit scalar boundary in `0..=utf16_len(text)` together with native SkParagraph
    /// [`TextAffinity`].
    ///
    /// Uses [`Self::committed_width`] if laid out, or lazily lays out at
    /// `MAX_CONTENT_FINITE_WIDTH` without overwriting committed width.
    pub fn hit_test_position_utf16(&mut self, text: &str, x: f32, y: f32) -> TextPosition {
        if text.is_empty() || !x.is_finite() || !y.is_finite() {
            return TextPosition::downstream(0);
        }
        self.ensure_laid_out();
        let pos = self.paragraph.get_glyph_position_at_coordinate((x, y));
        let raw = u32::try_from(pos.position.max(0)).unwrap_or(u32::MAX);
        let offset = clamp_utf16_floor(text, raw);
        TextPosition::new(offset, TextAffinity::from(pos.affinity))
    }

    /// Hit-tests paragraph-local coordinates `(x, y)` and returns the nearest valid UTF-16
    /// code-unit scalar boundary in `0..=utf16_len(text)`.
    ///
    /// Uses [`Self::committed_width`] if laid out, or lazily lays out at
    /// `MAX_CONTENT_FINITE_WIDTH` without overwriting committed width.
    pub fn hit_test_utf16(&mut self, text: &str, x: f32, y: f32) -> u32 {
        self.hit_test_position_utf16(text, x, y).offset
    }

    /// Returns tight visual selection rectangles `[left, top, right, bottom]` for the UTF-16
    /// range between `start_utf16` and `end_utf16`.
    ///
    /// Orders and clamps endpoints to valid UTF-16 scalar boundaries; returns an empty `Vec`
    /// when the range is empty.
    pub fn selection_rects_utf16(
        &mut self,
        text: &str,
        start_utf16: u32,
        end_utf16: u32,
    ) -> Vec<[f32; 4]> {
        if text.is_empty() || start_utf16 == end_utf16 {
            return Vec::new();
        }
        let (raw_lo, raw_hi) = if start_utf16 <= end_utf16 {
            (start_utf16, end_utf16)
        } else {
            (end_utf16, start_utf16)
        };
        let lo = clamp_utf16_floor(text, raw_lo);
        let hi = clamp_utf16_ceil(text, raw_hi);
        if lo >= hi {
            return Vec::new();
        }
        self.ensure_laid_out();
        self.paragraph
            .get_rects_for_range(
                lo as usize..hi as usize,
                textlayout::RectHeightStyle::Max,
                textlayout::RectWidthStyle::Tight,
            )
            .into_iter()
            .map(|tb| [tb.rect.left, tb.rect.top, tb.rect.right, tb.rect.bottom])
            .collect()
    }

    /// Returns laid-out bounding boxes `[left, top, right, bottom]` for inline placeholders in
    /// insertion order (`SkParagraph::get_rects_for_placeholders`).
    ///
    /// Uses [`Self::committed_width`] if laid out (or the last committed / measured width),
    /// lazily laying out at an unbounded finite width if the paragraph has never been laid out.
    pub fn placeholder_rects(&mut self) -> Vec<[f32; 4]> {
        self.ensure_laid_out();
        self.paragraph
            .get_rects_for_placeholders()
            .into_iter()
            .map(|tb| [tb.rect.left, tb.rect.top, tb.rect.right, tb.rect.bottom])
            .collect()
    }

    /// Returns the first and last visual selection boxes `([left, top, right, bottom], [left, top, right, bottom])`
    /// for the UTF-16 range between `start_utf16` and `end_utf16` (matching Flutter's
    /// `RenderEditable.getEndpointsForSelection`), or `None` when the range is empty.
    pub fn selection_endpoints_utf16(
        &mut self,
        text: &str,
        start_utf16: u32,
        end_utf16: u32,
    ) -> Option<([f32; 4], [f32; 4])> {
        let rects = self.selection_rects_utf16(text, start_utf16, end_utf16);
        let first = *rects.first()?;
        let last = *rects.last()?;
        Some((first, last))
    }

    /// Returns the caret rectangle `[x, y, width, height]` (`width = 2.0`, `height > 0.0`) at
    /// `position`, respecting [`TextPosition::affinity`] at soft-wrapped line boundaries
    /// (matching Flutter's `RenderEditable.getLocalRectForCaret`).
    pub fn caret_rect_for_position(&mut self, text: &str, position: TextPosition) -> [f32; 4] {
        const CARET_WIDTH: f32 = 2.0;

        self.ensure_laid_out();
        if text.is_empty() {
            return [0.0, 0.0, CARET_WIDTH, self.paragraph.height().max(16.0)];
        }

        let default_h = self.default_line_height();
        let total = utf16_len(text);
        let offset = clamp_utf16_floor(text, position.offset);

        let rect_height = |r: sk::Rect| {
            let h = r.bottom - r.top;
            if h.is_finite() && h > 0.0 {
                h
            } else {
                default_h
            }
        };

        if offset == 0 {
            let next = next_char_utf16(text, 0);
            if let Some(first) = self
                .paragraph
                .get_rects_for_range(
                    0..next as usize,
                    textlayout::RectHeightStyle::Max,
                    textlayout::RectWidthStyle::Tight,
                )
                .first()
            {
                return [
                    first.rect.left,
                    first.rect.top,
                    CARET_WIDTH,
                    rect_height(first.rect),
                ];
            }
            return [0.0, 0.0, CARET_WIDTH, default_h];
        }

        if offset < total {
            let prev = prev_char_utf16(text, offset);
            let next = next_char_utf16(text, offset);
            let prev_ch = char_at_utf16(text, prev);
            let next_ch = char_at_utf16(text, offset);

            match position.affinity {
                TextAffinity::Upstream => {
                    if prev_ch != Some('\n')
                        && let Some(last) = self
                            .paragraph
                            .get_rects_for_range(
                                prev as usize..offset as usize,
                                textlayout::RectHeightStyle::Max,
                                textlayout::RectWidthStyle::Tight,
                            )
                            .last()
                    {
                        return [
                            last.rect.right,
                            last.rect.top,
                            CARET_WIDTH,
                            rect_height(last.rect),
                        ];
                    }
                    if next_ch != Some('\n')
                        && let Some(first) = self
                            .paragraph
                            .get_rects_for_range(
                                offset as usize..next as usize,
                                textlayout::RectHeightStyle::Max,
                                textlayout::RectWidthStyle::Tight,
                            )
                            .first()
                    {
                        return [
                            first.rect.left,
                            first.rect.top,
                            CARET_WIDTH,
                            rect_height(first.rect),
                        ];
                    }
                }
                TextAffinity::Downstream => {
                    if next_ch != Some('\n')
                        && let Some(first) = self
                            .paragraph
                            .get_rects_for_range(
                                offset as usize..next as usize,
                                textlayout::RectHeightStyle::Max,
                                textlayout::RectWidthStyle::Tight,
                            )
                            .first()
                    {
                        return [
                            first.rect.left,
                            first.rect.top,
                            CARET_WIDTH,
                            rect_height(first.rect),
                        ];
                    }
                    if prev_ch != Some('\n')
                        && let Some(last) = self
                            .paragraph
                            .get_rects_for_range(
                                prev as usize..offset as usize,
                                textlayout::RectHeightStyle::Max,
                                textlayout::RectWidthStyle::Tight,
                            )
                            .last()
                    {
                        return [
                            last.rect.right,
                            last.rect.top,
                            CARET_WIDTH,
                            rect_height(last.rect),
                        ];
                    }
                }
            }
            if let Some(last) = self
                .paragraph
                .get_rects_for_range(
                    0..offset as usize,
                    textlayout::RectHeightStyle::Max,
                    textlayout::RectWidthStyle::Tight,
                )
                .last()
            {
                return [
                    last.rect.right,
                    last.rect.top,
                    CARET_WIDTH,
                    rect_height(last.rect),
                ];
            }
            return [0.0, 0.0, CARET_WIDTH, default_h];
        }

        // offset == total (end of text)
        if text.ends_with('\n') {
            let lines = self.paragraph.get_line_metrics();
            if let Some(last_line) = lines.last() {
                let h = if last_line.height.is_finite() && last_line.height > 0.0 {
                    last_line.height as f32
                } else {
                    default_h
                };
                let y = (last_line.baseline - last_line.ascent).max(0.0) as f32;
                return [last_line.left as f32, y, CARET_WIDTH, h];
            }
            let y = (self.paragraph.height() - default_h).max(0.0);
            return [0.0, y, CARET_WIDTH, default_h];
        }

        let prev = prev_char_utf16(text, total);
        if let Some(last) = self
            .paragraph
            .get_rects_for_range(
                prev as usize..total as usize,
                textlayout::RectHeightStyle::Max,
                textlayout::RectWidthStyle::Tight,
            )
            .last()
        {
            return [
                last.rect.right,
                last.rect.top,
                CARET_WIDTH,
                rect_height(last.rect),
            ];
        }
        if let Some(last) = self
            .paragraph
            .get_rects_for_range(
                0..total as usize,
                textlayout::RectHeightStyle::Max,
                textlayout::RectWidthStyle::Tight,
            )
            .last()
        {
            return [
                last.rect.right,
                last.rect.top,
                CARET_WIDTH,
                rect_height(last.rect),
            ];
        }
        [
            self.paragraph.longest_line().max(0.0),
            0.0,
            CARET_WIDTH,
            default_h,
        ]
    }

    /// Returns the caret rectangle `[x, y, width, height]` (`width = 2.0`, `height > 0.0`) at
    /// `offset_utf16` with [`TextAffinity::Downstream`] (clamped to a valid UTF-16 scalar
    /// boundary without splitting surrogate pairs).
    pub fn caret_rect_utf16(&mut self, text: &str, offset_utf16: u32) -> [f32; 4] {
        self.caret_rect_for_position(text, TextPosition::downstream(offset_utf16))
    }

    /// Returns the word boundary `[start_utf16, end_utf16]` containing `offset_utf16` in exact
    /// UTF-16 code-unit offsets.
    ///
    /// Delegates to native `SkParagraph::get_word_boundary` and falls back to a Unicode
    /// word-class scan when `SkParagraph` returns an empty range (e.g. whitespace/punctuation).
    pub fn word_boundary_utf16(&mut self, text: &str, offset_utf16: u32) -> [u32; 2] {
        if text.is_empty() {
            return [0, 0];
        }
        let total = utf16_len(text);
        let clamped = clamp_utf16_floor(text, offset_utf16);
        let query = if clamped >= total {
            prev_char_utf16(text, total)
        } else {
            clamped
        };

        self.ensure_laid_out();
        let sk_range = self.paragraph.get_word_boundary(query);
        let start = clamp_utf16_floor(text, u32::try_from(sk_range.start).unwrap_or(total));
        let end = clamp_utf16_ceil(text, u32::try_from(sk_range.end).unwrap_or(total));
        if start < end {
            return [start, end];
        }
        fallback_word_boundary_utf16(text, query)
    }

    /// Performs a speculative measurement at `width` without corrupting committed draw state.
    ///
    /// If a committed layout width already exists, the underlying `SkParagraph` is restored to
    /// that committed width before returning, and [`Self::committed_width`] / cached pictures are
    /// left completely untouched.
    pub fn measure(&mut self, width: f32) -> Result<TextMetrics, TextError> {
        let width = Self::validate_width(width)?;
        let eff_width = self.effective_layout_width(width);
        self.layout_paragraph_if_needed(eff_width);
        let metrics = self.snapshot_metrics();

        if let Some(committed) = self.committed_width {
            self.layout_paragraph_if_needed(committed);
        }
        Ok(metrics)
    }

    /// Commits final layout at `width` (used by `RunMode::PerformLayout`) and returns measured
    /// metrics.
    pub fn commit_layout(&mut self, width: f32) -> Result<TextMetrics, TextError> {
        let width = Self::validate_width(width)?;
        let eff_width = self.effective_layout_width(width);
        self.layout_paragraph_if_needed(eff_width);
        self.committed_width = Some(eff_width);
        if !self.single_line {
            self.last_committed_width = Some(eff_width);
        }
        Ok(self.snapshot_metrics())
    }

    /// Commits layout at `width` and records an immutable [`skia_safe::Picture`], returning a
    /// cached picture when `(revision, width)` matches.
    pub fn layout_and_record(&mut self, width: f32) -> Result<sk::Picture, TextError> {
        let _scope = lim_ui_core::profile::scope("TextRecord");
        let width = Self::validate_width(width)?;
        let eff_width = self.effective_layout_width(width);
        let width_bits = eff_width.to_bits();

        if let Some((cached_rev, cached_width_bits, picture)) = &self.cached_picture
            && *cached_rev == self.revision
            && *cached_width_bits == width_bits
        {
            return Ok(picture.clone());
        }

        self.layout_paragraph_if_needed(eff_width);
        self.committed_width = Some(eff_width);
        if !self.single_line {
            self.last_committed_width = Some(eff_width);
        }

        let cull_w = if self.single_line {
            self.paragraph.longest_line().max(0.0)
        } else {
            width.max(self.paragraph.longest_line()).max(0.0)
        };
        let cull_h = self.paragraph.height().max(0.0);
        let cull = sk::Rect::from_wh(cull_w, cull_h);
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(cull, false);
        self.paragraph.paint(canvas, (0.0, 0.0));
        let picture = recorder
            .finish_recording_as_picture(None)
            .ok_or(TextError::EmptyParagraph)?;

        self.cached_picture = Some((self.revision, width_bits, picture.clone()));
        Ok(picture)
    }
}

/// [`CustomLayout`] adapter driving a shared [`ParagraphLayout`] inside Taffy layout passes.
///
/// Strict `RunMode` contract:
/// - During [`RunMode::ComputeSize`], runs speculative [`ParagraphLayout::measure`] ONLY and never
///   overwrites committed draw state.
/// - Only during [`RunMode::PerformLayout`] does it commit the resolved layout width.
pub struct ParagraphCustomLayout {
    layout: Rc<RefCell<ParagraphLayout>>,
}

impl ParagraphCustomLayout {
    /// Creates a [`CustomLayout`] backed by `layout`.
    pub fn new(layout: Rc<RefCell<ParagraphLayout>>) -> Self {
        Self { layout }
    }

    /// Returns a cloned handle to the underlying [`ParagraphLayout`].
    pub fn layout_handle(&self) -> Rc<RefCell<ParagraphLayout>> {
        Rc::clone(&self.layout)
    }
}

fn resolve_measure_width(known_width: Option<f32>, available_width: AvailableSpace) -> Result<f32, TextError> {
    let raw = match known_width {
        Some(w) => w,
        None => match available_width {
            AvailableSpace::Definite(w) => w,
            AvailableSpace::MinContent => 0.0,
            AvailableSpace::MaxContent => MAX_CONTENT_FINITE_WIDTH,
        },
    };
    if !raw.is_finite() {
        return Err(TextError::InvalidWidth(raw));
    }
    Ok(raw.max(0.0))
}

impl CustomLayout for ParagraphCustomLayout {
    fn layout(
        &mut self,
        ctx: &mut LayoutContext<'_, '_>,
        input: LayoutInput,
    ) -> Result<LayoutOutput, EngineError> {
        let mut measure_err: Option<TextError> = None;
        let mut measured_metrics: Option<TextMetrics> = None;

        let mut output = ctx.compute_leaf(input, |known_dimensions, available_space| {
            let constraint_width =
                match resolve_measure_width(known_dimensions.width, available_space.width) {
                    Ok(w) => w,
                    Err(err) => {
                        measure_err = Some(err);
                        return Size::ZERO;
                    }
                };

            let mut inner = self.layout.borrow_mut();
            let metrics = match inner.measure(constraint_width) {
                Ok(m) => m,
                Err(err) => {
                    measure_err = Some(err);
                    return Size::ZERO;
                }
            };

            let intrinsic_w = match available_space.width {
                AvailableSpace::MinContent => metrics.min_intrinsic_width.ceil(),
                AvailableSpace::MaxContent => metrics.max_intrinsic_width.ceil(),
                AvailableSpace::Definite(_) => metrics.width.ceil(),
            };
            let resolved_w = known_dimensions.width.unwrap_or(intrinsic_w).max(0.0);
            let resolved_h = known_dimensions
                .height
                .unwrap_or(metrics.height.ceil())
                .max(0.0);

            measured_metrics = Some(metrics);
            Size {
                width: resolved_w,
                height: resolved_h,
            }
        });

        if let Some(err) = measure_err {
            return Err(match err {
                TextError::InvalidWidth(_) => {
                    EngineError::InvalidParameter("non-finite or negative paragraph layout width")
                }
                TextError::EmptyParagraph => {
                    EngineError::InvalidParameter("failed to measure empty paragraph")
                }
                TextError::Engine(e) => e,
            });
        }

        if input.run_mode == RunMode::PerformLayout {
            // Derive exact content-box width from Taffy's resolved border-box width minus
            // horizontal padding and border so stretched/fixed boxes align text accurately.
            let style = ctx.style();
            let basis = input.parent_size.width;
            let padding = style
                .padding
                .resolve_or_zero(basis, |val, b| ctx.resolve_calc_value(val, b));
            let border = style
                .border
                .resolve_or_zero(basis, |val, b| ctx.resolve_calc_value(val, b));
            let horiz_inset = padding.left + padding.right + border.left + border.right;
            let commit_width = (output.size.width - horiz_inset).max(0.0);

            let mut inner = self.layout.borrow_mut();
            let committed_metrics = inner.commit_layout(commit_width).map_err(|_| {
                EngineError::InvalidParameter("invalid committed paragraph layout width")
            })?;
            inner.custom_layout_width = Some(commit_width);
            output.baselines.first = Some(committed_metrics.alphabetic_baseline);
        } else if let Some(metrics) = measured_metrics {
            output.baselines.first = Some(metrics.alphabetic_baseline);
        }

        Ok(output)
    }
}

/// Builds a [`Reactive<skia_safe::Picture>`] bound to `Dependency::SelfSize` and an optional
/// revision `Slot<f32>`.
///
/// Providing `revision_slot` ensures same-size text edits invalidate the cached `Picture` binding
/// even when the node's layout dimensions do not change.
pub fn reactive_picture(
    layout: Rc<RefCell<ParagraphLayout>>,
    revision_slot: Option<Slot<f32>>,
) -> Reactive<sk::Picture> {
    let mut deps = Vec::with_capacity(2);
    deps.push(Dependency::SelfSize);
    if let Some(slot) = revision_slot {
        deps.push(Dependency::from(slot));
    }

    Reactive::dynamic(deps, move |ctx| {
        let size = ctx.self_size();
        if let Some(slot) = revision_slot {
            let _ = ctx.read(slot)?;
        }
        let mut inner = layout.borrow_mut();
        let width = inner.custom_layout_width.unwrap_or(size.width);
        inner
            .layout_and_record(width)
            .map_err(|err| ResolveError::message(err.to_string()))
    })
}

/// Synchronizes `layout.revision()` into a caller-owned revision `Slot<f32>` to trigger
/// invalidation of [`reactive_picture`] on same-size text edits.
pub fn sync_revision_slot(
    engine: &mut UiEngine,
    slot: Slot<f32>,
    layout: &ParagraphLayout,
) -> Result<bool, TextError> {
    Ok(engine.set_slot(slot, layout.revision() as f32)?)
}

fn utf16_len(text: &str) -> u32 {
    let len: usize = text.chars().map(char::len_utf16).sum();
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn clamp_utf16_floor(text: &str, offset: u32) -> u32 {
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if acc == offset || next > offset {
            return acc;
        }
        acc = next;
    }
    acc
}

fn clamp_utf16_ceil(text: &str, offset: u32) -> u32 {
    let mut acc: u32 = 0;
    for ch in text.chars() {
        if acc >= offset {
            return acc;
        }
        acc = acc.saturating_add(ch.len_utf16() as u32);
    }
    acc
}

fn char_at_utf16(text: &str, offset: u32) -> Option<char> {
    let mut acc: u32 = 0;
    for ch in text.chars() {
        if acc == offset {
            return Some(ch);
        }
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if offset < next {
            return Some(ch);
        }
        acc = next;
    }
    None
}

fn prev_char_utf16(text: &str, offset: u32) -> u32 {
    let target = clamp_utf16_floor(text, offset);
    if target == 0 {
        return 0;
    }
    let mut prev: u32 = 0;
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if next >= target {
            return acc;
        }
        prev = acc;
        acc = next;
    }
    prev
}

fn next_char_utf16(text: &str, offset: u32) -> u32 {
    let target = clamp_utf16_floor(text, offset);
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if acc == target {
            return next;
        }
        acc = next;
    }
    acc
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordCharClass {
    Whitespace,
    Word,
    Cjk,
    Other,
}

fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x309F
            | 0x30A0..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2FA1F
    )
}

fn classify_word_char(ch: char) -> WordCharClass {
    if ch.is_whitespace() {
        WordCharClass::Whitespace
    } else if is_cjk_char(ch) {
        WordCharClass::Cjk
    } else if ch.is_alphanumeric() || ch == '_' {
        WordCharClass::Word
    } else {
        WordCharClass::Other
    }
}

fn fallback_word_boundary_utf16(text: &str, query_utf16: u32) -> [u32; 2] {
    let mut chars: Vec<(u32, u32, WordCharClass)> = Vec::new();
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        chars.push((acc, next, classify_word_char(ch)));
        acc = next;
    }
    if chars.is_empty() {
        return [0, 0];
    }
    let idx = chars
        .iter()
        .position(|(s, e, _)| query_utf16 >= *s && query_utf16 < *e)
        .unwrap_or(chars.len() - 1);
    let target_class = chars[idx].2;
    let mut start_idx = idx;
    while start_idx > 0 && chars[start_idx - 1].2 == target_class {
        start_idx -= 1;
    }
    let mut end_idx = idx + 1;
    while end_idx < chars.len() && chars[end_idx].2 == target_class {
        end_idx += 1;
    }
    [chars[start_idx].0, chars[end_idx - 1].1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextStyle};

    fn test_font_collection() -> FontCollection {
        let mut collection = FontCollection::new();
        collection.set_default_font_manager(sk::FontMgr::new(), None);
        collection
    }

    fn build_styled_paragraph(
        text: &str,
        font_size: f32,
        max_lines: Option<usize>,
        ellipsis: Option<&str>,
    ) -> sk::textlayout::Paragraph {
        let fonts = test_font_collection();
        let mut p_style = ParagraphStyle::new();
        if let Some(lines) = max_lines {
            p_style.set_max_lines(Some(lines));
        }
        if let Some(ell) = ellipsis {
            p_style.set_ellipsis(ell);
        }
        let mut builder = ParagraphBuilder::new(&p_style, fonts);
        let mut t_style = TextStyle::new();
        t_style.set_font_size(font_size);
        let mut paint = sk::Paint::default();
        paint.set_color(sk::Color::BLACK);
        paint.set_anti_alias(true);
        t_style.set_foreground_paint(&paint);
        builder.push_style(&t_style);
        builder.add_text(text);
        builder.build()
    }

    #[test]
    fn native_ellipsis_layout_paint_metrics_and_geometry_queries() {
        let text = "Native paragraph ellipsis truncation for long text lines with mixed 中文内容排版测试";
        let total_u16 = utf16_len(text);

        // 1. Single-line truncation with U+2026 ellipsis under a narrow constraint.
        let mut single = ParagraphLayout::new(build_styled_paragraph(
            text,
            18.0,
            Some(1),
            Some("\u{2026}"),
        ));
        let pic1 = single
            .layout_and_record(120.0)
            .expect("record single-line ellipsized paragraph");
        assert_eq!(single.line_count(), 1);
        assert!(single.did_exceed_max_lines());

        let m1 = single.metrics();
        assert_eq!(m1.line_count, 1);
        assert!(m1.width > 0.0 && m1.height > 0.0);
        assert!(m1.max_intrinsic_width > 120.0);
        assert!(m1.alphabetic_baseline > 0.0);

        // Paint the recorded Picture onto a raster surface and confirm visible glyph pixels.
        let mut surface = sk::surfaces::raster_n32_premul((160, 60)).expect("raster surface");
        surface.canvas().clear(sk::Color4f::new(1.0, 1.0, 1.0, 1.0));
        surface.canvas().draw_picture(&pic1, None, None);
        let img = surface.image_snapshot();
        let info = sk::ImageInfo::new(
            (160, 60),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            sk::ColorSpace::new_srgb(),
        );
        let mut pixels = vec![0u8; 160 * 60 * 4];
        assert!(img.read_pixels(
            &info,
            &mut pixels,
            160 * 4,
            (0, 0),
            sk::image::CachingHint::Disallow,
        ));
        assert!(
            pixels
                .chunks_exact(4)
                .any(|px| px[0] < 200 || px[1] < 200 || px[2] < 200),
            "ellipsized paragraph picture must paint visible glyph pixels"
        );

        let rects1 = single.selection_rects_utf16(text, 0, 6);
        assert!(!rects1.is_empty(), "selection rects for visible prefix must be non-empty");
        assert!(
            rects1.iter().all(|r| r[2] > r[0] && r[3] > r[1]),
            "selection rects must have positive dimensions: {rects1:?}"
        );
        let hit_start = single.hit_test_position_utf16(text, 0.0, m1.height * 0.5);
        assert_eq!(hit_start.offset, 0);
        let hit_mid = single.hit_test_position_utf16(text, 48.0, m1.height * 0.5);
        assert!(hit_mid.offset > 0 && hit_mid.offset <= total_u16);

        // 2. Two-line truncation with U+2026 ellipsis under the same narrow constraint.
        let mut two_line = ParagraphLayout::new(build_styled_paragraph(
            text,
            18.0,
            Some(2),
            Some("\u{2026}"),
        ));
        let m2 = two_line
            .commit_layout(120.0)
            .expect("commit two-line ellipsized paragraph");
        assert_eq!(two_line.line_count(), 2);
        assert_eq!(m2.line_count, 2);
        assert!(two_line.did_exceed_max_lines());
        assert!(m2.height > m1.height);
        let pic2 = two_line
            .layout_and_record(120.0)
            .expect("record two-line ellipsized paragraph");
        assert_ne!(pic1.unique_id(), pic2.unique_id());

        let rects2 = two_line.selection_rects_utf16(text, 0, 12);
        assert!(!rects2.is_empty());
        let hit_line2 = two_line.hit_test_position_utf16(text, 24.0, m2.height * 0.75);
        assert!(hit_line2.offset > 0 && hit_line2.offset <= total_u16);

        // 3. Short text under max_lines does not exceed max_lines.
        let mut short = ParagraphLayout::new(build_styled_paragraph(
            "Short title",
            18.0,
            Some(2),
            Some("\u{2026}"),
        ));
        let m_short = short.commit_layout(400.0).expect("commit short paragraph");
        assert_eq!(short.line_count(), 1);
        assert_eq!(m_short.line_count, 1);
        assert!(!short.did_exceed_max_lines());
    }

    #[test]
    fn placeholder_rects_match_inserted_inline_boxes() {
        let mut font_collection = textlayout::FontCollection::new();
        font_collection.set_default_font_manager(sk::FontMgr::new(), None);
        let p_style = textlayout::ParagraphStyle::new();
        let mut t_style = textlayout::TextStyle::new();
        t_style.set_font_size(16.0);
        let mut builder = textlayout::ParagraphBuilder::new(&p_style, font_collection);
        builder.push_style(&t_style);
        builder.add_text("Hello ");
        builder.add_placeholder(&textlayout::PlaceholderStyle::new(
            20.0,
            20.0,
            textlayout::PlaceholderAlignment::Middle,
            textlayout::TextBaseline::Alphabetic,
            0.0,
        ));
        builder.add_text(" world ");
        builder.add_placeholder(&textlayout::PlaceholderStyle::new(
            36.0,
            36.0,
            textlayout::PlaceholderAlignment::Middle,
            textlayout::TextBaseline::Alphabetic,
            0.0,
        ));
        let mut layout = ParagraphLayout::new(builder.build());
        let _ = layout.commit_layout(320.0).expect("commit placeholder paragraph");
        let rects = layout.placeholder_rects();
        assert_eq!(rects.len(), 2);
        assert!(
            (rects[0][2] - rects[0][0] - 20.0).abs() < 1.0
                && (rects[0][3] - rects[0][1] - 20.0).abs() < 1.0,
            "first placeholder box mismatch: {:?}",
            rects[0]
        );
        assert!(
            (rects[1][2] - rects[1][0] - 36.0).abs() < 1.0
                && (rects[1][3] - rects[1][1] - 36.0).abs() < 1.0,
            "second placeholder box mismatch: {:?}",
            rects[1]
        );
        assert!(rects[1][0] > rects[0][2]);
    }
}
