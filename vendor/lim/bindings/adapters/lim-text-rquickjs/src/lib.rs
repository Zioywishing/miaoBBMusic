//! Independent QuickJS adapter for `lim-text` (static registration at app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs`, `lim-text`, and `skia-safe` (`textlayout`).
//! - Installs global `__lim_text` via [`install`] using an explicitly shared [`EngineHandle`] and
//!   [`TextAdapterStore`].

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_rquickjs::lim_ui_core::{EngineError, NodeId, Slot, UiEngine};
use lim_rquickjs::rquickjs::function::Opt;
use lim_rquickjs::rquickjs::{Array, Ctx, Exception, Function, Object, TypedArray, Value};
use lim_rquickjs::{BindingError, EngineHandle};
use lim_text::{ParagraphCustomLayout, ParagraphLayout, TextAffinity, TextPosition};
use skia_safe as sk;

struct ParagraphEntry {
    node: NodeId,
    spec: ParagraphSpec,
    layout: Rc<RefCell<ParagraphLayout>>,
    revision_slot: Option<Slot<f32>>,
}

/// Retained text adapter store owning Skia's [`sk::textlayout::FontCollection`],
/// [`sk::textlayout::TypefaceFontProvider`], and live [`ParagraphLayout`] handles.
pub struct TextAdapterStore {
    font_collection: sk::textlayout::FontCollection,
    font_provider: sk::textlayout::TypefaceFontProvider,
    registered_families: Vec<String>,
    paragraphs: HashMap<u32, ParagraphEntry>,
    /// Tracks which paragraph ID currently owns each live node's `ParagraphCustomLayout`
    /// so stale/deferred `destroyParagraph(oldId, node)` after re-binding replacement `newId`
    /// removes `oldId` from `paragraphs` WITHOUT clobbering `newId`'s active custom layout!
    node_owners: HashMap<NodeId, u32>,
    next_id: u32,
}

impl Default for TextAdapterStore {
    fn default() -> Self {
        Self::new()
    }
}

impl TextAdapterStore {
    /// Creates a new [`TextAdapterStore`] wired with both an explicit
    /// [`sk::textlayout::TypefaceFontProvider`] (required on Web Emscripten where system fonts are
    /// absent) and the platform default [`sk::FontMgr`].
    #[must_use]
    pub fn new() -> Self {
        let font_provider = sk::textlayout::TypefaceFontProvider::new();
        let mut font_collection = sk::textlayout::FontCollection::new();
        font_collection.set_asset_font_manager(Some(font_provider.clone().into()));
        font_collection.set_default_font_manager(sk::FontMgr::new(), None);
        Self {
            font_collection,
            font_provider,
            registered_families: Vec::new(),
            paragraphs: HashMap::new(),
            node_owners: HashMap::new(),
            next_id: 1,
        }
    }

    /// Decodes a TrueType/OpenType font payload from raw bytes and registers it into the store's
    /// [`sk::textlayout::TypefaceFontProvider`].
    ///
    /// Essential for Web Emscripten builds where the host environment provides no system fonts.
    pub fn register_font_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Err("font byte payload must not be empty".to_string());
        }
        let typeface = sk::FontMgr::new()
            .new_from_data(sk::Data::new_copy(bytes), None)
            .ok_or_else(|| "failed to decode typeface from font bytes".to_string())?;
        let family = typeface.family_name();
        if !family.is_empty() && !self.registered_families.iter().any(|f| f == &family) {
            self.registered_families.push(family);
        }
        self.font_provider.register_typeface(typeface, None);
        self.font_collection.clear_caches();
        Ok(())
    }

    /// Registers raw font bytes and immediately rebuilds all mounted paragraphs with the updated
    /// [`sk::textlayout::FontCollection`], synchronizing revision slots and invalidating node
    /// layouts so reactive text pictures repaint immediately (critical for Web async font loads).
    pub fn register_font_bytes_and_refresh(
        &mut self,
        bytes: &[u8],
        engine: &mut UiEngine,
    ) -> Result<(), String> {
        self.register_font_bytes(bytes)?;
        self.rebuild_all_paragraphs(engine);
        Ok(())
    }

    /// Rebuilds every retained paragraph using the current [`sk::textlayout::FontCollection`] and
    /// invalidates their engine nodes and revision slots.
    pub fn rebuild_all_paragraphs(&mut self, engine: &mut UiEngine) {
        let mut updates: Vec<(NodeId, Option<Slot<f32>>, u64)> =
            Vec::with_capacity(self.paragraphs.len());
        for entry in self.paragraphs.values() {
            let new_para = self.build_paragraph(&entry.spec);
            let rev = {
                let mut inner = entry.layout.borrow_mut();
                inner.replace_paragraph(new_para);
                inner.revision()
            };
            updates.push((entry.node, entry.revision_slot, rev));
        }
        for (node, rev_slot, rev) in updates {
            if let Some(slot) = rev_slot {
                let _ = engine.set_slot(slot, rev as f32);
            }
            if engine.contains_node(node) {
                let _ = engine.invalidate_node_layout(node);
                let _ = engine.invalidate_node_visual(node, true);
            }
        }
    }

    /// Returns a reference to the underlying [`sk::textlayout::FontCollection`].
    #[inline]
    #[must_use]
    pub fn font_collection(&self) -> &sk::textlayout::FontCollection {
        &self.font_collection
    }

    /// Returns the retained [`ParagraphLayout`] handle for `id`, if present.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<Rc<RefCell<ParagraphLayout>>> {
        self.paragraphs.get(&id).map(|e| Rc::clone(&e.layout))
    }

    /// Hit-tests paragraph `id` at paragraph-local `(x, y)` and returns the nearest valid UTF-16
    /// code-unit offset together with native SkParagraph [`TextAffinity`].
    pub fn hit_test_position_utf16(
        &self,
        id: u32,
        x: f32,
        y: f32,
    ) -> Result<TextPosition, String> {
        let entry = self
            .paragraphs
            .get(&id)
            .ok_or_else(|| format!("InvalidHandle: unknown paragraph id {id}"))?;
        let mut inner = entry
            .layout
            .try_borrow_mut()
            .map_err(|_| "ReentrantBorrow: ParagraphLayout".to_string())?;
        Ok(inner.hit_test_position_utf16(&entry.spec.text, x, y))
    }

    /// Hit-tests paragraph `id` at paragraph-local `(x, y)` and returns the nearest valid UTF-16
    /// code-unit offset.
    pub fn hit_test_utf16(&self, id: u32, x: f32, y: f32) -> Result<u32, String> {
        self.hit_test_position_utf16(id, x, y).map(|pos| pos.offset)
    }

    /// Returns visual selection rectangles `[left, top, right, bottom]` for the UTF-16 range
    /// `[start_utf16, end_utf16)` on paragraph `id`.
    pub fn selection_rects_utf16(
        &self,
        id: u32,
        start_utf16: u32,
        end_utf16: u32,
    ) -> Result<Vec<[f32; 4]>, String> {
        let entry = self
            .paragraphs
            .get(&id)
            .ok_or_else(|| format!("InvalidHandle: unknown paragraph id {id}"))?;
        let mut inner = entry
            .layout
            .try_borrow_mut()
            .map_err(|_| "ReentrantBorrow: ParagraphLayout".to_string())?;
        Ok(inner.selection_rects_utf16(&entry.spec.text, start_utf16, end_utf16))
    }

    /// Returns the first and last visual selection boxes `([left, top, right, bottom], [left, top, right, bottom])`
    /// for the UTF-16 range `[start_utf16, end_utf16)` on paragraph `id`, or `None` when empty.
    #[allow(clippy::type_complexity)]
    pub fn selection_endpoints_utf16(
        &self,
        id: u32,
        start_utf16: u32,
        end_utf16: u32,
    ) -> Result<Option<([f32; 4], [f32; 4])>, String> {
        let entry = self
            .paragraphs
            .get(&id)
            .ok_or_else(|| format!("InvalidHandle: unknown paragraph id {id}"))?;
        let mut inner = entry
            .layout
            .try_borrow_mut()
            .map_err(|_| "ReentrantBorrow: ParagraphLayout".to_string())?;
        Ok(inner.selection_endpoints_utf16(&entry.spec.text, start_utf16, end_utf16))
    }

    /// Returns the caret rectangle `[x, y, width, height]` at [`TextPosition`] on paragraph `id`,
    /// respecting [`TextPosition::affinity`] at soft-wrapped line boundaries.
    pub fn caret_rect_for_position(
        &self,
        id: u32,
        position: TextPosition,
    ) -> Result<[f32; 4], String> {
        let entry = self
            .paragraphs
            .get(&id)
            .ok_or_else(|| format!("InvalidHandle: unknown paragraph id {id}"))?;
        let mut inner = entry
            .layout
            .try_borrow_mut()
            .map_err(|_| "ReentrantBorrow: ParagraphLayout".to_string())?;
        Ok(inner.caret_rect_for_position(&entry.spec.text, position))
    }

    /// Returns the caret rectangle `[x, y, width, height]` at UTF-16 `offset_utf16` with
    /// [`TextAffinity::Downstream`] on paragraph `id`.
    pub fn caret_rect_utf16(&self, id: u32, offset_utf16: u32) -> Result<[f32; 4], String> {
        self.caret_rect_for_position(id, TextPosition::downstream(offset_utf16))
    }

    /// Returns the word boundary `[start_utf16, end_utf16]` containing `offset_utf16` on
    /// paragraph `id`.
    pub fn word_boundary_utf16(&self, id: u32, offset_utf16: u32) -> Result<[u32; 2], String> {
        let entry = self
            .paragraphs
            .get(&id)
            .ok_or_else(|| format!("InvalidHandle: unknown paragraph id {id}"))?;
        let mut inner = entry
            .layout
            .try_borrow_mut()
            .map_err(|_| "ReentrantBorrow: ParagraphLayout".to_string())?;
        Ok(inner.word_boundary_utf16(&entry.spec.text, offset_utf16))
    }

    /// Returns the measured horizontal content width of paragraph `id`.
    pub fn measure_width(&self, id: u32) -> Result<f32, String> {
        let entry = self
            .paragraphs
            .get(&id)
            .ok_or_else(|| format!("InvalidHandle: unknown paragraph id {id}"))?;
        let mut inner = entry
            .layout
            .try_borrow_mut()
            .map_err(|_| "ReentrantBorrow: ParagraphLayout".to_string())?;
        if inner.committed_width().is_none() && inner.paragraph().max_width() <= 0.0 {
            let _ = inner.measure(entry.spec.max_width);
        }
        Ok(inner.content_width())
    }

    /// Returns the number of currently registered paragraphs.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.paragraphs.len()
    }

    /// Returns `true` if no paragraphs are registered.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.paragraphs.is_empty()
    }

    fn allocate_id(&mut self) -> Result<u32, String> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| "paragraph id space exhausted".to_string())?;
        Ok(id)
    }

    fn build_paragraph(&self, spec: &ParagraphSpec) -> sk::textlayout::Paragraph {
        let mut p_style = sk::textlayout::ParagraphStyle::new();
        p_style.set_text_align(spec.align);
        if let Some(max_lines) = spec.max_lines {
            p_style.set_max_lines(Some(max_lines));
        }

        let mut t_style = sk::textlayout::TextStyle::new();
        t_style.set_font_size(spec.font_size);

        let mut paint = sk::Paint::default();
        paint.set_color4f(spec.color, None);
        paint.set_anti_alias(true);
        t_style.set_foreground_paint(&paint);

        if let Some(line_height) = spec.line_height {
            t_style.set_height(line_height);
            t_style.set_height_override(true);
        }

        if let Some(weight) = spec.weight {
            let font_style = sk::FontStyle::new(
                sk::font_style::Weight::from(weight),
                sk::font_style::Width::NORMAL,
                sk::font_style::Slant::Upright,
            );
            t_style.set_font_style(font_style);
        }

        if let Some(letter_spacing) = spec.letter_spacing {
            t_style.set_letter_spacing(letter_spacing);
        }

        match &spec.font_family {
            Some(family) => {
                if self.registered_families.is_empty() {
                    t_style.set_font_families(&[family.as_str()]);
                } else {
                    let lower = family.to_ascii_lowercase();
                    let want_mono = lower.contains("mono");
                    let want_serif = !want_mono && lower.contains("serif") && !lower.contains("sans");

                    let mut families: Vec<&str> = Vec::with_capacity(1 + self.registered_families.len());
                    families.push(family.as_str());
                    // First append registered families matching the requested generic stylistic class.
                    for reg in &self.registered_families {
                        if reg == family {
                            continue;
                        }
                        let rl = reg.to_ascii_lowercase();
                        let is_mono = rl.contains("mono");
                        let is_serif = !is_mono && rl.contains("serif") && !rl.contains("sans");
                        let matches_class = if want_mono {
                            is_mono
                        } else if want_serif {
                            is_serif
                        } else {
                            !is_mono && !is_serif
                        };
                        if matches_class {
                            families.push(reg.as_str());
                        }
                    }
                    // Append all remaining registered families as general glyph fallbacks.
                    for reg in &self.registered_families {
                        if reg != family && !families.contains(&reg.as_str()) {
                            families.push(reg.as_str());
                        }
                    }
                    t_style.set_font_families(&families);
                }
            }
            None if !self.registered_families.is_empty() => {
                t_style.set_font_families(&self.registered_families);
            }
            None => {}
        }

        let mut builder =
            sk::textlayout::ParagraphBuilder::new(&p_style, self.font_collection.clone());
        builder.push_style(&t_style);
        builder.add_text(&spec.text);
        builder.build()
    }
}

struct ParagraphSpec {
    text: String,
    font_size: f32,
    color: sk::Color4f,
    line_height: Option<f32>,
    font_family: Option<String>,
    weight: Option<i32>,
    letter_spacing: Option<f32>,
    max_lines: Option<usize>,
    align: sk::textlayout::TextAlign,
    max_width: f32,
    single_line: bool,
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(ctx: &Ctx<'js>, res: Result<T, BindingError>) -> lim_rquickjs::rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn require_f32(val: &Value<'_>, field: &str) -> Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        i as f64
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!(
            "TypeMismatch: expected finite number for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    let f = raw as f32;
    if !f.is_finite() {
        return Err(format!("InvalidSpec: '{field}' overflowed f32"));
    }
    Ok(f)
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_color4f(val: &Value<'_>) -> Result<sk::Color4f, String> {
    let Some(arr) = val.as_array() else {
        return Err(format!(
            "TypeMismatch: expected [r, g, b, a] array for 'color', got {:?}",
            val.type_of()
        ));
    };
    if arr.len() != 4 {
        return Err(format!(
            "InvalidSpec: 'color' must have length 4, got {}",
            arr.len()
        ));
    }
    let mut c = [0.0f32; 4];
    for (idx, dst) in c.iter_mut().enumerate() {
        let elem: Value<'_> = arr.get(idx).map_err(|e| format!("JsError: {e}"))?;
        *dst = require_f32(&elem, "color")?;
    }
    Ok(sk::Color4f::new(c[0], c[1], c[2], c[3]))
}

fn parse_paragraph_spec(val: &Value<'_>) -> Result<ParagraphSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: expected paragraph spec object, got {:?}",
            val.type_of()
        ));
    };

    let text_val: Value<'_> = obj.get("text").map_err(|e| format!("JsError: {e}"))?;
    let Some(text_js) = text_val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for 'text', got {:?}",
            text_val.type_of()
        ));
    };
    let text = text_js.to_string().map_err(|e| format!("JsError: {e}"))?;

    let font_size_val: Value<'_> = obj.get("fontSize").map_err(|e| format!("JsError: {e}"))?;
    let font_size = require_f32(&font_size_val, "fontSize")?;
    if font_size <= 0.0 {
        return Err("InvalidSpec: 'fontSize' must be > 0".to_string());
    }

    let color_val: Value<'_> = obj.get("color").map_err(|e| format!("JsError: {e}"))?;
    let color = parse_color4f(&color_val)?;

    let line_height_val: Value<'_> = obj.get("lineHeight").map_err(|e| format!("JsError: {e}"))?;
    let line_height = if line_height_val.is_undefined() || line_height_val.is_null() {
        None
    } else {
        let lh = require_f32(&line_height_val, "lineHeight")?;
        if lh <= 0.0 {
            return Err("InvalidSpec: 'lineHeight' must be > 0".to_string());
        }
        Some(lh)
    };

    let font_family_val: Value<'_> = obj.get("fontFamily").map_err(|e| format!("JsError: {e}"))?;
    let font_family = if font_family_val.is_undefined() || font_family_val.is_null() {
        None
    } else if let Some(s) = font_family_val.as_string() {
        Some(s.to_string().map_err(|e| format!("JsError: {e}"))?)
    } else {
        return Err(format!(
            "TypeMismatch: expected string for 'fontFamily', got {:?}",
            font_family_val.type_of()
        ));
    };

    let weight_val: Value<'_> = obj.get("weight").map_err(|e| format!("JsError: {e}"))?;
    let weight = if weight_val.is_undefined() || weight_val.is_null() {
        None
    } else {
        let w = require_f32(&weight_val, "weight")?;
        if !(1.0..=1000.0).contains(&w) {
            return Err("InvalidSpec: 'weight' must be in [1, 1000]".to_string());
        }
        Some(w.round() as i32)
    };

    let letter_spacing_val: Value<'_> = obj
        .get("letterSpacing")
        .map_err(|e| format!("JsError: {e}"))?;
    let letter_spacing = if letter_spacing_val.is_undefined() || letter_spacing_val.is_null() {
        None
    } else {
        Some(require_f32(&letter_spacing_val, "letterSpacing")?)
    };

    let max_lines_val: Value<'_> = obj.get("maxLines").map_err(|e| format!("JsError: {e}"))?;
    let max_lines = if max_lines_val.is_undefined() || max_lines_val.is_null() {
        None
    } else {
        let n = parse_u32(&max_lines_val, "maxLines")? as usize;
        if n == 0 {
            return Err("InvalidSpec: 'maxLines' must be >= 1".to_string());
        }
        Some(n)
    };

    let align_val: Value<'_> = obj.get("align").map_err(|e| format!("JsError: {e}"))?;
    let align = if align_val.is_undefined() || align_val.is_null() {
        sk::textlayout::TextAlign::Left
    } else if let Some(s) = align_val.as_string() {
        let align_str = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        match align_str.as_str() {
            "left" => sk::textlayout::TextAlign::Left,
            "center" => sk::textlayout::TextAlign::Center,
            "right" => sk::textlayout::TextAlign::Right,
            other => {
                return Err(format!(
                    "InvalidSpec: unsupported align '{other}'; expected 'left', 'center', or 'right'"
                ));
            }
        }
    } else {
        return Err(format!(
            "TypeMismatch: expected string for 'align', got {:?}",
            align_val.type_of()
        ));
    };

    let max_width_val: Value<'_> = obj.get("maxWidth").map_err(|e| format!("JsError: {e}"))?;
    let max_width = if max_width_val.is_undefined() || max_width_val.is_null() {
        10_000.0
    } else {
        let mw = require_f32(&max_width_val, "maxWidth")?;
        if mw < 0.0 {
            return Err("InvalidSpec: 'maxWidth' must be >= 0".to_string());
        }
        mw
    };

    let single_line_val: Value<'_> = obj.get("singleLine").map_err(|e| format!("JsError: {e}"))?;
    let single_line = if single_line_val.is_undefined() || single_line_val.is_null() {
        false
    } else if let Some(b) = single_line_val.as_bool() {
        b
    } else {
        return Err(format!(
            "TypeMismatch: expected boolean for 'singleLine', got {:?}",
            single_line_val.type_of()
        ));
    };

    let max_lines = if single_line { Some(1) } else { max_lines };
    let max_width = if single_line { 1_000_000.0 } else { max_width };

    Ok(ParagraphSpec {
        text,
        font_size,
        color,
        line_height,
        font_family,
        weight,
        letter_spacing,
        max_lines,
        align,
        max_width,
        single_line,
    })
}

fn parse_opt_affinity(val: Option<Value<'_>>) -> Result<TextAffinity, String> {
    match val {
        None => Ok(TextAffinity::Downstream),
        Some(v) if v.is_undefined() || v.is_null() => Ok(TextAffinity::Downstream),
        Some(v) => {
            let Some(s) = v.as_string() else {
                return Err(format!(
                    "TypeMismatch: expected string for 'affinity', got {:?}",
                    v.type_of()
                ));
            };
            let s = s.to_string().map_err(|e| format!("JsError: {e}"))?;
            match s.as_str() {
                "upstream" => Ok(TextAffinity::Upstream),
                "downstream" => Ok(TextAffinity::Downstream),
                other => Err(format!(
                    "InvalidSpec: unsupported affinity '{other}'; expected 'upstream' or 'downstream'"
                )),
            }
        }
    }
}

fn affinity_to_str(affinity: TextAffinity) -> &'static str {
    match affinity {
        TextAffinity::Upstream => "upstream",
        TextAffinity::Downstream => "downstream",
    }
}

fn parse_opt_revision_slot(
    engine: &EngineHandle,
    val: Option<Value<'_>>,
) -> Result<Option<Slot<f32>>, BindingError> {
    match val {
        None => Ok(None),
        Some(v) if v.is_undefined() || v.is_null() => Ok(None),
        Some(v) => Ok(Some(engine.extract_slot_scalar(&v)?)),
    }
}

fn parse_opt_node_id(
    engine: &EngineHandle,
    val: Option<Value<'_>>,
) -> Result<Option<NodeId>, BindingError> {
    match val {
        None => Ok(None),
        Some(v) if v.is_undefined() || v.is_null() => Ok(None),
        Some(v) => Ok(Some(engine.extract_node_id(&v)?)),
    }
}

#[allow(unsafe_code)]
fn read_uint8_array_bytes<'js>(val: Value<'js>) -> Result<Vec<u8>, String> {
    let ta = TypedArray::<u8>::from_value(val).map_err(|_| {
        "TypeMismatch: expected Uint8Array for 'bytes'".to_string()
    })?;
    // SAFETY: No JavaScript executes while the slice is borrowed; we immediately copy the bytes
    // into an owned `Vec<u8>` before returning.
    let slice = unsafe { ta.as_bytes() }
        .ok_or_else(|| "InvalidSpec: Uint8Array backing buffer is detached".to_string())?;
    Ok(slice.to_vec())
}

/// Installs the global `__lim_text` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<TextAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // registerFontData(bytes: Uint8Array)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "registerFontData",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, bytes_val: Value<'js>| {
                let bytes = read_uint8_array_bytes(bytes_val).map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                let mut font_err: Option<String> = None;
                to_js_binding(
                    &ctx,
                    eng.with_engine(|e| {
                        if let Err(msg) = guard.register_font_bytes_and_refresh(&bytes, e) {
                            font_err = Some(msg);
                        }
                        Ok(())
                    }),
                )?;
                if let Some(msg) = font_err {
                    return Err(throw_js(&ctx, format!("TextError: {msg}")));
                }
                Ok(())
            })?,
        )?;
    }

    // bindParagraph(node, spec, revisionSlot?) -> { id, picture, width, height }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindParagraph",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node_val: Value<'js>,
                      spec_val: Value<'js>,
                      revision_slot_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let node = to_js_binding(&ctx, eng.extract_node_id(&node_val))?;
                    let spec = parse_paragraph_spec(&spec_val).map_err(|m| throw_js(&ctx, m))?;
                    let revision_slot =
                        to_js_binding(&ctx, parse_opt_revision_slot(&eng, revision_slot_val.0))?;

                    let paragraph = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard.build_paragraph(&spec)
                    };
                    let mut raw_layout = ParagraphLayout::new(paragraph);
                    raw_layout.set_single_line(spec.single_line);
                    let layout = Rc::new(RefCell::new(raw_layout));

                    // Speculatively measure initial dimensions without fixing a stale draw width;
                    // actual draw recording happens via `lim_text::reactive_picture` at Taffy's
                    // committed `SelfSize` width!
                    let (width, height, revision) = {
                        let mut inner = layout.borrow_mut();
                        let metrics = inner
                            .measure(spec.max_width)
                            .map_err(|e| throw_js(&ctx, format!("TextError: {e}")))?;
                        (metrics.width, metrics.height, inner.revision())
                    };

                    // Allocate id, register reactive picture, and construct result object BEFORE
                    // mutating native node custom-layout or paragraph store so any VM allocation
                    // failure unwinds cleanly with zero orphaned layout, store entry, or factory.
                    let id = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard.allocate_id().map_err(|m| throw_js(&ctx, m))?
                    };

                    let layout_for_pic = Rc::clone(&layout);
                    let pic_handle = eng.register_reactive_picture(&ctx, move || {
                        lim_text::reactive_picture(Rc::clone(&layout_for_pic), revision_slot)
                    })?;
                    let build_out = (|| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                        let out = Object::new(ctx.clone())?;
                        out.set("id", id)?;
                        out.set("picture", pic_handle.clone())?;
                        out.set("width", f64::from(width))?;
                        out.set("height", f64::from(height))?;
                        Ok(out)
                    })();
                    let out = match build_out {
                        Ok(obj) => obj,
                        Err(err) => {
                            let _ = eng.unregister_reactive_picture(&pic_handle);
                            return Err(err);
                        }
                    };

                    // Attach CustomLayout & optional revision slot atomically.
                    if let Err(err) = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            e.set_custom_layout(
                                node,
                                Some(Box::new(ParagraphCustomLayout::new(Rc::clone(&layout)))),
                            )?;
                            if let Some(slot) = revision_slot
                                && let Err(slot_err) = e.set_slot(slot, revision as f32)
                            {
                                let _ = e.set_custom_layout(node, None);
                                return Err(slot_err);
                            }
                            Ok(())
                        }),
                    ) {
                        let _ = eng.unregister_reactive_picture(&pic_handle);
                        return Err(err);
                    }

                    {
                        let mut guard = match st.try_borrow_mut() {
                            Ok(g) => g,
                            Err(_) => {
                                let _ = eng.with_engine(|e| e.set_custom_layout(node, None));
                                let _ = eng.unregister_reactive_picture(&pic_handle);
                                return Err(throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"));
                            }
                        };
                        guard.paragraphs.insert(
                            id,
                            ParagraphEntry {
                                node,
                                spec,
                                layout,
                                revision_slot,
                            },
                        );
                        guard.node_owners.insert(node, id);
                    }

                    Ok(out)
                },
            )?,
        )?;
    }

    // updateParagraph(id, node, spec, revisionSlot?) -> { picture, width, height }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "updateParagraph",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      node_val: Value<'js>,
                      spec_val: Value<'js>,
                      revision_slot_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let node = to_js_binding(&ctx, eng.extract_node_id(&node_val))?;
                    let spec = parse_paragraph_spec(&spec_val).map_err(|m| throw_js(&ctx, m))?;
                    let revision_slot =
                        to_js_binding(&ctx, parse_opt_revision_slot(&eng, revision_slot_val.0))?;

                    // Validate node exists before mutating paragraph layout.
                    to_js_binding(
                        &ctx,
                        eng.with_engine_ref(|e| {
                            if !e.contains_node(node) {
                                Err(EngineError::InvalidNode(node))
                            } else {
                                Ok(())
                            }
                        }),
                    )?;

                    let max_w = spec.max_width;
                    if !max_w.is_finite() || max_w < 0.0 {
                        return Err(throw_js(
                            &ctx,
                            format!("TextError: invalid layout width {max_w}"),
                        ));
                    }
                    let is_single_line = spec.single_line;

                    // Phase 1: acquire BOTH mutable borrows upfront BEFORE any engine or factory
                    // allocation so Phase 4 commit is 100% infallible (an external shared borrow
                    // fails cleanly here with zero mutated state or leaked factories!).
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                    let (layout, mut new_paragraph, effective_slot) = {
                        let entry = guard.paragraphs.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown paragraph id {id}"))
                        })?;
                        // V2.8 P4-A: Reject updating a paragraph through an unrelated live node
                        // before allocating any factory or invalidating the wrong node's layout!
                        if entry.node != node {
                            return Err(throw_js(
                                &ctx,
                                format!(
                                    "InvalidHandle: paragraph {id} is bound to a different node"
                                ),
                            ));
                        }
                        let eff_slot = revision_slot.or(entry.revision_slot);
                        let layout = Rc::clone(&entry.layout);
                        let para = guard.build_paragraph(&spec);
                        (layout, para, eff_slot)
                    };
                    let mut inner = layout
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ParagraphLayout"))?;
                    let next_revision = inner.revision().saturating_add(1);

                    let layout_w = if is_single_line {
                        1_000_000.0
                    } else if max_w == 0.0 {
                        0.0
                    } else {
                        max_w
                    };
                    new_paragraph.layout(layout_w);
                    let width = new_paragraph.longest_line();
                    let height = new_paragraph.height();

                    // Phase 2: register reactive picture factory & build JS result BEFORE
                    // mutating shared paragraph/entry/slot state so any failure rolls back cleanly!
                    let layout_for_pic = Rc::clone(&layout);
                    let pic_handle = eng.register_reactive_picture(&ctx, move || {
                        lim_text::reactive_picture(Rc::clone(&layout_for_pic), effective_slot)
                    })?;
                    let out = match (|| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                        let out = Object::new(ctx.clone())?;
                        out.set("picture", pic_handle.clone())?;
                        out.set("width", f64::from(width))?;
                        out.set("height", f64::from(height))?;
                        Ok(out)
                    })() {
                        Ok(out) => out,
                        Err(err) => {
                            let _ = eng.unregister_reactive_picture(&pic_handle);
                            return Err(err);
                        }
                    };

                    // Phase 3: apply engine slot + layout invalidation; if this fails, unregister
                    // the newly registered factory with zero mutations to `entry` or `layout`!
                    if let Err(err) = eng.with_engine(|e| {
                        if let Some(slot) = effective_slot {
                            e.set_slot(slot, next_revision as f32)?;
                        }
                        e.invalidate_node_layout(node)?;
                        Ok(())
                    }) {
                        let _ = eng.unregister_reactive_picture(&pic_handle);
                        return Err(throw_js(&ctx, format!("{err}")));
                    }

                    // Phase 4 (strictly infallible commit — both mutable guards already held!):
                    if let Some(entry) = guard.paragraphs.get_mut(&id) {
                        entry.node = node;
                        entry.revision_slot = effective_slot;
                        entry.spec = spec;
                    }
                    inner.replace_paragraph(new_paragraph);
                    inner.set_single_line(is_single_line);
                    let _ = inner.measure(max_w);

                    Ok(out)
                },
            )?,
        )?;
    }

    // destroyParagraph(id, node?)
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "destroyParagraph",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      node_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let node_opt = to_js_binding(&ctx, parse_opt_node_id(&eng, node_val.0))?;

                    // V2.7 + V2.8 P4-A (Bidirectional Atomicity + Strict Node Ownership):
                    // Acquire exclusive mutable borrow of `TextAdapterStore` FIRST (so any
                    // external shared borrow fails BEFORE mutating the engine!), verify `id`
                    // exists AND that any supplied `node` matches `entry.node` (rejecting
                    // unrelated live nodes explicitly instead of stranding `entry.node`'s
                    // installed custom layout!), preserve valid stale-rebind when a newer
                    // paragraph already owns `entry.node`, execute fallible `set_custom_layout`
                    // while holding exclusive store access, and commit removal only on success!
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                    let bound_node = guard
                        .paragraphs
                        .get(&id)
                        .ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown paragraph id {id}"))
                        })?
                        .node;
                    if let Some(passed_node) = node_opt
                        && passed_node != bound_node
                    {
                        return Err(throw_js(
                            &ctx,
                            format!(
                                "InvalidHandle: paragraph {id} is bound to a different node"
                            ),
                        ));
                    }
                    let should_clear_layout = guard.node_owners.get(&bound_node) == Some(&id);

                    if should_clear_layout {
                        to_js_binding(
                            &ctx,
                            eng.with_engine(|e| {
                                if e.contains_node(bound_node) {
                                    e.set_custom_layout(bound_node, None)?;
                                }
                                Ok(())
                            }),
                        )?;
                    }

                    guard.paragraphs.remove(&id);
                    if guard.node_owners.get(&bound_node) == Some(&id) {
                        guard.node_owners.remove(&bound_node);
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // hitTestPosition(id, x, y) -> { offset: number, affinity: "upstream" | "downstream" }
    {
        let st = Rc::clone(&store);
        ns.set(
            "hitTestPosition",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      x_val: Value<'js>,
                      y_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let x = require_f32(&x_val, "x").map_err(|m| throw_js(&ctx, m))?;
                    let y = require_f32(&y_val, "y").map_err(|m| throw_js(&ctx, m))?;
                    let pos = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard
                            .hit_test_position_utf16(id, x, y)
                            .map_err(|m| throw_js(&ctx, m))?
                    };
                    let out = Object::new(ctx.clone())?;
                    out.set("offset", pos.offset)?;
                    out.set("affinity", affinity_to_str(pos.affinity))?;
                    Ok(out)
                },
            )?,
        )?;
    }

    // hitTest(id, x, y) -> number (UTF-16 offset)
    {
        let st = Rc::clone(&store);
        ns.set(
            "hitTest",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      x_val: Value<'js>,
                      y_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let x = require_f32(&x_val, "x").map_err(|m| throw_js(&ctx, m))?;
                    let y = require_f32(&y_val, "y").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                    guard.hit_test_utf16(id, x, y).map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // selectionRects(id, startUtf16, endUtf16) -> number[][] ([left, top, right, bottom])
    {
        let st = Rc::clone(&store);
        ns.set(
            "selectionRects",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      start_val: Value<'js>,
                      end_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let start = parse_u32(&start_val, "startUtf16").map_err(|m| throw_js(&ctx, m))?;
                    let end = parse_u32(&end_val, "endUtf16").map_err(|m| throw_js(&ctx, m))?;
                    let rects = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard
                            .selection_rects_utf16(id, start, end)
                            .map_err(|m| throw_js(&ctx, m))?
                    };
                    let out = Array::new(ctx.clone())?;
                    for (i, r) in rects.into_iter().enumerate() {
                        let item = Array::new(ctx.clone())?;
                        item.set(0, f64::from(r[0]))?;
                        item.set(1, f64::from(r[1]))?;
                        item.set(2, f64::from(r[2]))?;
                        item.set(3, f64::from(r[3]))?;
                        out.set(i, item)?;
                    }
                    Ok(out)
                },
            )?,
        )?;
    }

    // selectionEndpoints(id, startUtf16, endUtf16) -> [[l, t, r, b], [l, t, r, b]] | null
    {
        let st = Rc::clone(&store);
        ns.set(
            "selectionEndpoints",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      start_val: Value<'js>,
                      end_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let start = parse_u32(&start_val, "startUtf16").map_err(|m| throw_js(&ctx, m))?;
                    let end = parse_u32(&end_val, "endUtf16").map_err(|m| throw_js(&ctx, m))?;
                    let endpoints = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard
                            .selection_endpoints_utf16(id, start, end)
                            .map_err(|m| throw_js(&ctx, m))?
                    };
                    let Some((first, last)) = endpoints else {
                        return Ok(Value::new_null(ctx));
                    };
                    let out = Array::new(ctx.clone())?;
                    for (idx, r) in [first, last].into_iter().enumerate() {
                        let item = Array::new(ctx.clone())?;
                        item.set(0, f64::from(r[0]))?;
                        item.set(1, f64::from(r[1]))?;
                        item.set(2, f64::from(r[2]))?;
                        item.set(3, f64::from(r[3]))?;
                        out.set(idx, item)?;
                    }
                    Ok(out.into_value())
                },
            )?,
        )?;
    }

    // caretRect(id, offsetUtf16, affinity?) -> number[] ([x, y, width, height])
    {
        let st = Rc::clone(&store);
        ns.set(
            "caretRect",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      offset_val: Value<'js>,
                      affinity_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let offset =
                        parse_u32(&offset_val, "offsetUtf16").map_err(|m| throw_js(&ctx, m))?;
                    let affinity =
                        parse_opt_affinity(affinity_val.0).map_err(|m| throw_js(&ctx, m))?;
                    let rect = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard
                            .caret_rect_for_position(id, TextPosition::new(offset, affinity))
                            .map_err(|m| throw_js(&ctx, m))?
                    };
                    let out = Array::new(ctx.clone())?;
                    out.set(0, f64::from(rect[0]))?;
                    out.set(1, f64::from(rect[1]))?;
                    out.set(2, f64::from(rect[2]))?;
                    out.set(3, f64::from(rect[3]))?;
                    Ok(out)
                },
            )?,
        )?;
    }

    // wordBoundary(id, offsetUtf16) -> number[] ([startUtf16, endUtf16])
    {
        let st = Rc::clone(&store);
        ns.set(
            "wordBoundary",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      offset_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let offset =
                        parse_u32(&offset_val, "offsetUtf16").map_err(|m| throw_js(&ctx, m))?;
                    let wb = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                        guard
                            .word_boundary_utf16(id, offset)
                            .map_err(|m| throw_js(&ctx, m))?
                    };
                    let out = Array::new(ctx.clone())?;
                    out.set(0, wb[0])?;
                    out.set(1, wb[1])?;
                    Ok(out)
                },
            )?,
        )?;
    }

    // measureWidth(id) -> number
    {
        let st = store;
        ns.set(
            "measureWidth",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: TextAdapterStore"))?;
                    guard
                        .measure_width(id)
                        .map(f64::from)
                        .map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_text", ns)?;
    Ok(())
}
