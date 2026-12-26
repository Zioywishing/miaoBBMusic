//! Native Taffy 0.16 JS bindings — zero CSS string parsing, direct typed enum & struct mapping.

use lim_ui_core::taffy::{self, prelude::*};
use rquickjs::{Array, Ctx, Function, Object, Value};

use crate::error::{BindingError, to_js_result};

// ============================================================================
// Integer Enum Constants (never CSS strings!)
// ============================================================================

const DISPLAY_BLOCK: i32 = 0;
const DISPLAY_FLOW_ROOT: i32 = 1;
const DISPLAY_FLEX: i32 = 2;
const DISPLAY_GRID: i32 = 3;
const DISPLAY_NONE: i32 = 4;

const POSITION_STATIC: i32 = 0;
const POSITION_RELATIVE: i32 = 1;
const POSITION_ABSOLUTE: i32 = 2;
const POSITION_FIXED: i32 = 3;
const POSITION_STICKY: i32 = 4;

const BOX_SIZING_BORDER_BOX: i32 = 0;
const BOX_SIZING_CONTENT_BOX: i32 = 1;

const DIRECTION_LTR: i32 = 0;
const DIRECTION_RTL: i32 = 1;

const OVERFLOW_VISIBLE: i32 = 0;
const OVERFLOW_CLIP: i32 = 1;
const OVERFLOW_HIDDEN: i32 = 2;
const OVERFLOW_SCROLL: i32 = 3;

const FLEX_DIR_ROW: i32 = 0;
const FLEX_DIR_COLUMN: i32 = 1;
const FLEX_DIR_ROW_REVERSE: i32 = 2;
const FLEX_DIR_COLUMN_REVERSE: i32 = 3;

const FLEX_WRAP_NO_WRAP: i32 = 0;
const FLEX_WRAP_WRAP: i32 = 1;
const FLEX_WRAP_WRAP_REVERSE: i32 = 2;
const FLEX_WRAP_BALANCE: i32 = 3;
const FLEX_WRAP_BALANCE_REVERSE: i32 = 4;

const ALIGN_ITEMS_NORMAL: i32 = 0;
const ALIGN_ITEMS_START: i32 = 1;
const ALIGN_ITEMS_END: i32 = 2;
const ALIGN_ITEMS_FLEX_START: i32 = 3;
const ALIGN_ITEMS_FLEX_END: i32 = 4;
const ALIGN_ITEMS_SELF_START: i32 = 5;
const ALIGN_ITEMS_SELF_END: i32 = 6;
const ALIGN_ITEMS_CENTER: i32 = 7;
const ALIGN_ITEMS_BASELINE: i32 = 8;
const ALIGN_ITEMS_STRETCH: i32 = 9;

const ALIGN_CONTENT_NORMAL: i32 = 0;
const ALIGN_CONTENT_START: i32 = 1;
const ALIGN_CONTENT_END: i32 = 2;
const ALIGN_CONTENT_FLEX_START: i32 = 3;
const ALIGN_CONTENT_FLEX_END: i32 = 4;
const ALIGN_CONTENT_CENTER: i32 = 5;
const ALIGN_CONTENT_STRETCH: i32 = 6;
const ALIGN_CONTENT_SPACE_BETWEEN: i32 = 7;
const ALIGN_CONTENT_SPACE_EVENLY: i32 = 8;
const ALIGN_CONTENT_SPACE_AROUND: i32 = 9;

const GRID_AUTO_FLOW_ROW: i32 = 0;
const GRID_AUTO_FLOW_COLUMN: i32 = 1;
const GRID_AUTO_FLOW_ROW_DENSE: i32 = 2;
const GRID_AUTO_FLOW_COLUMN_DENSE: i32 = 3;

const REPEAT_AUTO_FILL: i32 = -1;
const REPEAT_AUTO_FIT: i32 = -2;

// ============================================================================
// Install `__lim_core.taffy`
// ============================================================================

/// Builds the `__lim_core.taffy` native Taffy 0.16 namespace object.
pub(crate) fn build_taffy_namespace<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    let ns = Object::new(ctx.clone())?;

    // Display
    let display = Object::new(ctx.clone())?;
    display.set("Block", DISPLAY_BLOCK)?;
    display.set("FlowRoot", DISPLAY_FLOW_ROOT)?;
    display.set("Flex", DISPLAY_FLEX)?;
    display.set("Grid", DISPLAY_GRID)?;
    display.set("None", DISPLAY_NONE)?;
    ns.set("Display", display)?;

    // Position
    let position = Object::new(ctx.clone())?;
    position.set("Static", POSITION_STATIC)?;
    position.set("Relative", POSITION_RELATIVE)?;
    position.set("Absolute", POSITION_ABSOLUTE)?;
    position.set("Fixed", POSITION_FIXED)?;
    position.set("Sticky", POSITION_STICKY)?;
    ns.set("Position", position)?;

    // BoxSizing
    let box_sizing = Object::new(ctx.clone())?;
    box_sizing.set("BorderBox", BOX_SIZING_BORDER_BOX)?;
    box_sizing.set("ContentBox", BOX_SIZING_CONTENT_BOX)?;
    ns.set("BoxSizing", box_sizing)?;

    // Direction
    let direction = Object::new(ctx.clone())?;
    direction.set("Ltr", DIRECTION_LTR)?;
    direction.set("Rtl", DIRECTION_RTL)?;
    ns.set("Direction", direction)?;

    // Overflow
    let overflow = Object::new(ctx.clone())?;
    overflow.set("Visible", OVERFLOW_VISIBLE)?;
    overflow.set("Clip", OVERFLOW_CLIP)?;
    overflow.set("Hidden", OVERFLOW_HIDDEN)?;
    overflow.set("Scroll", OVERFLOW_SCROLL)?;
    ns.set("Overflow", overflow)?;

    // FlexDirection
    let flex_dir = Object::new(ctx.clone())?;
    flex_dir.set("Row", FLEX_DIR_ROW)?;
    flex_dir.set("Column", FLEX_DIR_COLUMN)?;
    flex_dir.set("RowReverse", FLEX_DIR_ROW_REVERSE)?;
    flex_dir.set("ColumnReverse", FLEX_DIR_COLUMN_REVERSE)?;
    ns.set("FlexDirection", flex_dir)?;

    // FlexWrap
    let flex_wrap = Object::new(ctx.clone())?;
    flex_wrap.set("NoWrap", FLEX_WRAP_NO_WRAP)?;
    flex_wrap.set("Wrap", FLEX_WRAP_WRAP)?;
    flex_wrap.set("WrapReverse", FLEX_WRAP_WRAP_REVERSE)?;
    flex_wrap.set("Balance", FLEX_WRAP_BALANCE)?;
    flex_wrap.set("BalanceReverse", FLEX_WRAP_BALANCE_REVERSE)?;
    ns.set("FlexWrap", flex_wrap)?;

    // AlignItems
    let align_items = Object::new(ctx.clone())?;
    align_items.set("Normal", ALIGN_ITEMS_NORMAL)?;
    align_items.set("Start", ALIGN_ITEMS_START)?;
    align_items.set("End", ALIGN_ITEMS_END)?;
    align_items.set("FlexStart", ALIGN_ITEMS_FLEX_START)?;
    align_items.set("FlexEnd", ALIGN_ITEMS_FLEX_END)?;
    align_items.set("SelfStart", ALIGN_ITEMS_SELF_START)?;
    align_items.set("SelfEnd", ALIGN_ITEMS_SELF_END)?;
    align_items.set("Center", ALIGN_ITEMS_CENTER)?;
    align_items.set("Baseline", ALIGN_ITEMS_BASELINE)?;
    align_items.set("Stretch", ALIGN_ITEMS_STRETCH)?;
    ns.set("AlignItems", align_items)?;

    // AlignContent & JustifyContent
    let make_align_content = |ctx: &Ctx<'js>| -> rquickjs::Result<Object<'js>> {
        let obj = Object::new(ctx.clone())?;
        obj.set("Normal", ALIGN_CONTENT_NORMAL)?;
        obj.set("Start", ALIGN_CONTENT_START)?;
        obj.set("End", ALIGN_CONTENT_END)?;
        obj.set("FlexStart", ALIGN_CONTENT_FLEX_START)?;
        obj.set("FlexEnd", ALIGN_CONTENT_FLEX_END)?;
        obj.set("Center", ALIGN_CONTENT_CENTER)?;
        obj.set("Stretch", ALIGN_CONTENT_STRETCH)?;
        obj.set("SpaceBetween", ALIGN_CONTENT_SPACE_BETWEEN)?;
        obj.set("SpaceEvenly", ALIGN_CONTENT_SPACE_EVENLY)?;
        obj.set("SpaceAround", ALIGN_CONTENT_SPACE_AROUND)?;
        Ok(obj)
    };
    ns.set("AlignContent", make_align_content(ctx)?)?;
    ns.set("JustifyContent", make_align_content(ctx)?)?;

    // GridAutoFlow
    let grid_auto_flow = Object::new(ctx.clone())?;
    grid_auto_flow.set("Row", GRID_AUTO_FLOW_ROW)?;
    grid_auto_flow.set("Column", GRID_AUTO_FLOW_COLUMN)?;
    grid_auto_flow.set("RowDense", GRID_AUTO_FLOW_ROW_DENSE)?;
    grid_auto_flow.set("ColumnDense", GRID_AUTO_FLOW_COLUMN_DENSE)?;
    ns.set("GridAutoFlow", grid_auto_flow)?;

    // Dimension
    let dimension = Object::new(ctx.clone())?;
    dimension.set(
        "length",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "Dimension.length"))?;
            make_tagged_val(&ctx, "length", num)
        })?,
    )?;
    dimension.set(
        "percent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "Dimension.percent"))?;
            make_tagged_val(&ctx, "percent", num)
        })?,
    )?;
    dimension.set(
        "auto",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| make_tagged_kind(&ctx, "auto"))?,
    )?;
    dimension.set("ZERO", make_tagged_val(ctx, "length", 0.0)?)?;
    dimension.set("AUTO", make_tagged_kind(ctx, "auto")?)?;
    ns.set("Dimension", dimension)?;

    // LengthPercentage
    let lp = Object::new(ctx.clone())?;
    lp.set(
        "length",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "LengthPercentage.length"))?;
            make_tagged_val(&ctx, "length", num)
        })?,
    )?;
    lp.set(
        "percent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "LengthPercentage.percent"))?;
            make_tagged_val(&ctx, "percent", num)
        })?,
    )?;
    lp.set("ZERO", make_tagged_val(ctx, "length", 0.0)?)?;
    ns.set("LengthPercentage", lp)?;

    // LengthPercentageAuto
    let lpa = Object::new(ctx.clone())?;
    lpa.set(
        "length",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "LengthPercentageAuto.length"))?;
            make_tagged_val(&ctx, "length", num)
        })?,
    )?;
    lpa.set(
        "percent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "LengthPercentageAuto.percent"))?;
            make_tagged_val(&ctx, "percent", num)
        })?,
    )?;
    lpa.set(
        "auto",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| make_tagged_kind(&ctx, "auto"))?,
    )?;
    lpa.set("ZERO", make_tagged_val(ctx, "length", 0.0)?)?;
    lpa.set("AUTO", make_tagged_kind(ctx, "auto")?)?;
    ns.set("LengthPercentageAuto", lpa)?;

    // TrackSizing
    let ts = Object::new(ctx.clone())?;
    ts.set("AutoFill", REPEAT_AUTO_FILL)?;
    ts.set("AutoFit", REPEAT_AUTO_FIT)?;
    ts.set(
        "length",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "TrackSizing.length"))?;
            make_tagged_val(&ctx, "length", num)
        })?,
    )?;
    ts.set(
        "percent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "TrackSizing.percent"))?;
            make_tagged_val(&ctx, "percent", num)
        })?,
    )?;
    ts.set(
        "fr",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(&ctx, require_finite_f32(&v, "TrackSizing.fr"))?;
            make_tagged_val(&ctx, "fr", num)
        })?,
    )?;
    ts.set(
        "auto",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| make_tagged_kind(&ctx, "auto"))?,
    )?;
    ts.set(
        "minContent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| {
            make_tagged_kind(&ctx, "minContent")
        })?,
    )?;
    ts.set(
        "maxContent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| {
            make_tagged_kind(&ctx, "maxContent")
        })?,
    )?;
    ts.set(
        "fitContentLength",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(
                &ctx,
                require_finite_f32(&v, "TrackSizing.fitContentLength"),
            )?;
            make_tagged_val(&ctx, "fitContentLength", num)
        })?,
    )?;
    ts.set(
        "fitContentPercent",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let num = to_js_result(
                &ctx,
                require_finite_f32(&v, "TrackSizing.fitContentPercent"),
            )?;
            make_tagged_val(&ctx, "fitContentPercent", num)
        })?,
    )?;
    ts.set(
        "minmax",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, min: Value<'js>, max: Value<'js>| {
                let obj = Object::new(ctx)?;
                obj.set("kind", "minmax")?;
                obj.set("min", min)?;
                obj.set("max", max)?;
                Ok::<_, rquickjs::Error>(obj)
            },
        )?,
    )?;
    ts.set(
        "repeat",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, count: Value<'js>, tracks: Value<'js>| {
                let obj = Object::new(ctx)?;
                obj.set("kind", "repeat")?;
                obj.set("count", count)?;
                obj.set("tracks", tracks)?;
                Ok::<_, rquickjs::Error>(obj)
            },
        )?,
    )?;
    ns.set("TrackSizing", ts)?;

    // GridPlacement
    let gp = Object::new(ctx.clone())?;
    gp.set(
        "auto",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| make_tagged_kind(&ctx, "auto"))?,
    )?;
    gp.set(
        "line",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let n = to_js_result(&ctx, require_i32(&v, "GridPlacement.line"))?;
            let obj = Object::new(ctx)?;
            obj.set("kind", "line")?;
            obj.set("value", n)?;
            Ok::<_, rquickjs::Error>(obj)
        })?,
    )?;
    gp.set(
        "span",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, v: Value<'js>| {
            let n = to_js_result(&ctx, require_i32(&v, "GridPlacement.span"))?;
            if n <= 0 {
                return Err(crate::error::throw_binding_error(
                    &ctx,
                    BindingError::InvalidTaffyValue("GridPlacement.span must be >= 1".to_string()),
                ));
            }
            let obj = Object::new(ctx)?;
            obj.set("kind", "span")?;
            obj.set("value", n)?;
            Ok::<_, rquickjs::Error>(obj)
        })?,
    )?;
    ns.set("GridPlacement", gp)?;

    // Style.default()
    let style_ns = Object::new(ctx.clone())?;
    style_ns.set(
        "default",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| make_default_style_object(&ctx))?,
    )?;
    ns.set("Style", style_ns)?;

    Ok(ns)
}

fn make_tagged_kind<'js>(ctx: &Ctx<'js>, kind: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("kind", kind)?;
    Ok(obj)
}

fn make_tagged_val<'js>(ctx: &Ctx<'js>, kind: &str, value: f32) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("kind", kind)?;
    obj.set("value", value as f64)?;
    Ok(obj)
}

fn make_size_obj<'js>(
    ctx: &Ctx<'js>,
    w: Object<'js>,
    h: Object<'js>,
) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("width", w)?;
    obj.set("height", h)?;
    Ok(obj)
}

fn make_rect_obj<'js>(
    ctx: &Ctx<'js>,
    make_item: impl Fn(&Ctx<'js>) -> rquickjs::Result<Object<'js>>,
) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("left", make_item(ctx)?)?;
    obj.set("right", make_item(ctx)?)?;
    obj.set("top", make_item(ctx)?)?;
    obj.set("bottom", make_item(ctx)?)?;
    Ok(obj)
}

fn make_line_auto<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("start", make_tagged_kind(ctx, "auto")?)?;
    obj.set("end", make_tagged_kind(ctx, "auto")?)?;
    Ok(obj)
}

/// Creates a fresh mutable JS object mirroring `taffy::Style::DEFAULT`.
pub(crate) fn make_default_style_object<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("display", DISPLAY_BLOCK)?;
    obj.set("position", POSITION_RELATIVE)?;
    obj.set("boxSizing", BOX_SIZING_BORDER_BOX)?;
    obj.set("direction", DIRECTION_LTR)?;

    let overflow = Object::new(ctx.clone())?;
    overflow.set("x", OVERFLOW_VISIBLE)?;
    overflow.set("y", OVERFLOW_VISIBLE)?;
    obj.set("overflow", overflow)?;
    obj.set("scrollbarWidth", 0.0_f64)?;

    obj.set(
        "size",
        make_size_obj(
            ctx,
            make_tagged_kind(ctx, "auto")?,
            make_tagged_kind(ctx, "auto")?,
        )?,
    )?;
    obj.set(
        "minSize",
        make_size_obj(
            ctx,
            make_tagged_kind(ctx, "auto")?,
            make_tagged_kind(ctx, "auto")?,
        )?,
    )?;
    obj.set(
        "maxSize",
        make_size_obj(
            ctx,
            make_tagged_kind(ctx, "auto")?,
            make_tagged_kind(ctx, "auto")?,
        )?,
    )?;
    obj.set("aspectRatio", rquickjs::Null)?;

    obj.set("margin", make_rect_obj(ctx, |c| make_tagged_val(c, "length", 0.0))?)?;
    obj.set("padding", make_rect_obj(ctx, |c| make_tagged_val(c, "length", 0.0))?)?;
    obj.set("border", make_rect_obj(ctx, |c| make_tagged_val(c, "length", 0.0))?)?;
    obj.set("inset", make_rect_obj(ctx, |c| make_tagged_kind(c, "auto"))?)?;
    obj.set(
        "gap",
        make_size_obj(
            ctx,
            make_tagged_val(ctx, "length", 0.0)?,
            make_tagged_val(ctx, "length", 0.0)?,
        )?,
    )?;

    obj.set("flexDirection", FLEX_DIR_ROW)?;
    obj.set("flexWrap", FLEX_WRAP_NO_WRAP)?;
    obj.set("flexBasis", make_tagged_kind(ctx, "auto")?)?;
    obj.set("flexGrow", 0.0_f64)?;
    obj.set("flexShrink", 1.0_f64)?;

    obj.set("alignItems", ALIGN_ITEMS_NORMAL)?;
    obj.set("alignSelf", rquickjs::Null)?;
    obj.set("alignContent", ALIGN_CONTENT_NORMAL)?;
    obj.set("justifyContent", ALIGN_CONTENT_NORMAL)?;
    obj.set("justifyItems", ALIGN_ITEMS_NORMAL)?;
    obj.set("justifySelf", rquickjs::Null)?;

    obj.set("gridAutoFlow", GRID_AUTO_FLOW_ROW)?;
    obj.set("gridTemplateColumns", Array::new(ctx.clone())?)?;
    obj.set("gridTemplateRows", Array::new(ctx.clone())?)?;
    obj.set("gridAutoColumns", Array::new(ctx.clone())?)?;
    obj.set("gridAutoRows", Array::new(ctx.clone())?)?;
    obj.set("gridColumn", make_line_auto(ctx)?)?;
    obj.set("gridRow", make_line_auto(ctx)?)?;

    Ok(obj)
}

// ============================================================================
// JS Object -> Native `taffy::Style` Conversion (Zero CSS String Parsing!)
// ============================================================================

/// Parses a native JS `TaffyStyle` object into `taffy::Style`.
/// Rejects raw CSS strings (e.g. `"100%"`, `"flex"`) and unknown shorthand keys explicitly.
pub(crate) fn parse_taffy_style(val: &Value<'_>) -> Result<taffy::Style, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(taffy::Style::DEFAULT);
    }
    if val.is_string() {
        return Err(BindingError::InvalidTaffyValue(
            "CSS string styles are forbidden; pass a native TaffyStyle object".to_string(),
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected TaffyStyle object, got {:?}",
            val.type_of()
        )));
    };

    let mut style = taffy::Style::DEFAULT;

    for entry in obj.props::<String, Value<'_>>() {
        let (key, prop_val) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if prop_val.is_undefined() {
            continue;
        }
        match key.as_str() {
            "display" => style.display = parse_display(&prop_val)?,
            "position" => style.position = parse_position(&prop_val)?,
            "boxSizing" => style.box_sizing = parse_box_sizing(&prop_val)?,
            "direction" => style.direction = parse_direction(&prop_val)?,
            "overflow" => style.overflow = parse_overflow_point(&prop_val)?,
            "scrollbarWidth" => {
                style.scrollbar_width = require_finite_f32(&prop_val, "scrollbarWidth")?;
            }
            "size" => style.size = parse_size_dimension(&prop_val)?,
            "minSize" => style.min_size = parse_size_lpa(&prop_val, "minSize")?,
            "maxSize" => style.max_size = parse_size_lpa(&prop_val, "maxSize")?,
            "aspectRatio" => {
                style.aspect_ratio = if prop_val.is_null() {
                    None
                } else {
                    Some(require_finite_f32(&prop_val, "aspectRatio")?)
                };
            }
            "margin" => {
                style.margin = parse_rect_lpa(&prop_val, "margin", LengthPercentageAuto::ZERO)?;
            }
            "padding" => style.padding = parse_rect_lp(&prop_val, "padding")?,
            "border" => style.border = parse_rect_lp(&prop_val, "border")?,
            "inset" => {
                style.inset = parse_rect_lpa(&prop_val, "inset", LengthPercentageAuto::AUTO)?;
            }
            "gap" => style.gap = parse_size_lp(&prop_val, "gap")?,
            "flexDirection" => style.flex_direction = parse_flex_direction(&prop_val)?,
            "flexWrap" => style.flex_wrap = parse_flex_wrap(&prop_val)?,
            "flexBasis" => style.flex_basis = parse_dimension(&prop_val, "flexBasis")?,
            "flexGrow" => style.flex_grow = require_finite_f32(&prop_val, "flexGrow")?,
            "flexShrink" => style.flex_shrink = require_finite_f32(&prop_val, "flexShrink")?,
            "alignItems" => style.align_items = parse_align_items(&prop_val, "alignItems")?,
            "alignSelf" => {
                style.align_self = if prop_val.is_null() {
                    None
                } else {
                    Some(parse_align_items(&prop_val, "alignSelf")?)
                };
            }
            "alignContent" => style.align_content = parse_align_content(&prop_val, "alignContent")?,
            "justifyContent" => {
                style.justify_content = parse_align_content(&prop_val, "justifyContent")?;
            }
            "justifyItems" => style.justify_items = parse_align_items(&prop_val, "justifyItems")?,
            "justifySelf" => {
                style.justify_self = if prop_val.is_null() {
                    None
                } else {
                    Some(parse_align_items(&prop_val, "justifySelf")?)
                };
            }
            "gridAutoFlow" => style.grid_auto_flow = parse_grid_auto_flow(&prop_val)?,
            "gridTemplateColumns" => {
                style.grid_template_columns =
                    parse_grid_template_list(&prop_val, "gridTemplateColumns")?;
            }
            "gridTemplateRows" => {
                style.grid_template_rows =
                    parse_grid_template_list(&prop_val, "gridTemplateRows")?;
            }
            "gridAutoColumns" => {
                style.grid_auto_columns = parse_track_list(&prop_val, "gridAutoColumns")?;
            }
            "gridAutoRows" => {
                style.grid_auto_rows = parse_track_list(&prop_val, "gridAutoRows")?;
            }
            "gridColumn" => style.grid_column = parse_grid_line(&prop_val, "gridColumn")?,
            "gridRow" => style.grid_row = parse_grid_line(&prop_val, "gridRow")?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown TaffyStyle property '{other}'; CSS shorthands are forbidden, use native Taffy 0.16 fields"
                )));
            }
        }
    }

    Ok(style)
}

fn reject_css_string(val: &Value<'_>, field: &str) -> Result<(), BindingError> {
    if let Some(s) = val.as_string() {
        let text = s.to_string().unwrap_or_else(|_| "<string>".to_string());
        return Err(BindingError::InvalidTaffyValue(format!(
            "CSS string \"{text}\" is forbidden for Taffy '{field}'; use __lim_core.taffy enums/constructors"
        )));
    }
    Ok(())
}

fn require_i32(val: &Value<'_>, field: &str) -> Result<i32, BindingError> {
    reject_css_string(val, field)?;
    if let Some(i) = val.as_int() {
        return Ok(i);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= i32::MIN as f64
        && f <= i32::MAX as f64
    {
        return Ok(f as i32);
    }
    Err(BindingError::InvalidTaffyValue(format!(
        "expected integer enum/value for Taffy '{field}', got {:?}",
        val.type_of()
    )))
}

fn require_finite_f32(val: &Value<'_>, field: &str) -> Result<f32, BindingError> {
    reject_css_string(val, field)?;
    let num = if let Some(n) = val.as_number() {
        n as f32
    } else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected finite number for Taffy '{field}', got {:?}",
            val.type_of()
        )));
    };
    if !num.is_finite() {
        return Err(BindingError::InvalidTaffyValue(format!(
            "non-finite number for Taffy '{field}'"
        )));
    }
    Ok(num)
}

fn parse_display(val: &Value<'_>) -> Result<taffy::Display, BindingError> {
    match require_i32(val, "display")? {
        DISPLAY_BLOCK => Ok(taffy::Display::Block),
        DISPLAY_FLOW_ROOT => Ok(taffy::Display::FlowRoot),
        DISPLAY_FLEX => Ok(taffy::Display::Flex),
        DISPLAY_GRID => Ok(taffy::Display::Grid),
        DISPLAY_NONE => Ok(taffy::Display::None),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.Display enum code {code}"
        ))),
    }
}

fn parse_position(val: &Value<'_>) -> Result<taffy::Position, BindingError> {
    match require_i32(val, "position")? {
        POSITION_STATIC => Ok(taffy::Position::Static),
        POSITION_RELATIVE => Ok(taffy::Position::Relative),
        POSITION_ABSOLUTE => Ok(taffy::Position::Absolute),
        POSITION_FIXED => Ok(taffy::Position::Fixed),
        POSITION_STICKY => Ok(taffy::Position::Sticky),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.Position enum code {code}"
        ))),
    }
}

fn parse_box_sizing(val: &Value<'_>) -> Result<taffy::BoxSizing, BindingError> {
    match require_i32(val, "boxSizing")? {
        BOX_SIZING_BORDER_BOX => Ok(taffy::BoxSizing::BorderBox),
        BOX_SIZING_CONTENT_BOX => Ok(taffy::BoxSizing::ContentBox),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.BoxSizing enum code {code}"
        ))),
    }
}

fn parse_direction(val: &Value<'_>) -> Result<taffy::Direction, BindingError> {
    match require_i32(val, "direction")? {
        DIRECTION_LTR => Ok(taffy::Direction::Ltr),
        DIRECTION_RTL => Ok(taffy::Direction::Rtl),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.Direction enum code {code}"
        ))),
    }
}

fn parse_overflow(val: &Value<'_>, field: &str) -> Result<taffy::Overflow, BindingError> {
    match require_i32(val, field)? {
        OVERFLOW_VISIBLE => Ok(taffy::Overflow::Visible),
        OVERFLOW_CLIP => Ok(taffy::Overflow::Clip),
        OVERFLOW_HIDDEN => Ok(taffy::Overflow::Hidden),
        OVERFLOW_SCROLL => Ok(taffy::Overflow::Scroll),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.Overflow enum code {code}"
        ))),
    }
}

fn parse_overflow_point(val: &Value<'_>) -> Result<taffy::Point<taffy::Overflow>, BindingError> {
    reject_css_string(val, "overflow")?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(
            "overflow must be { x, y } object".to_string(),
        ));
    };
    let mut out = taffy::Point {
        x: taffy::Overflow::Visible,
        y: taffy::Overflow::Visible,
    };
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "x" => out.x = parse_overflow(&v, "overflow.x")?,
            "y" => out.y = parse_overflow(&v, "overflow.y")?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown overflow field '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_flex_direction(val: &Value<'_>) -> Result<taffy::FlexDirection, BindingError> {
    match require_i32(val, "flexDirection")? {
        FLEX_DIR_ROW => Ok(taffy::FlexDirection::Row),
        FLEX_DIR_COLUMN => Ok(taffy::FlexDirection::Column),
        FLEX_DIR_ROW_REVERSE => Ok(taffy::FlexDirection::RowReverse),
        FLEX_DIR_COLUMN_REVERSE => Ok(taffy::FlexDirection::ColumnReverse),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.FlexDirection enum code {code}"
        ))),
    }
}

fn parse_flex_wrap(val: &Value<'_>) -> Result<taffy::FlexWrap, BindingError> {
    match require_i32(val, "flexWrap")? {
        FLEX_WRAP_NO_WRAP => Ok(taffy::FlexWrap::NoWrap),
        FLEX_WRAP_WRAP => Ok(taffy::FlexWrap::Wrap),
        FLEX_WRAP_WRAP_REVERSE => Ok(taffy::FlexWrap::WrapReverse),
        FLEX_WRAP_BALANCE => Ok(taffy::FlexWrap::Balance),
        FLEX_WRAP_BALANCE_REVERSE => Ok(taffy::FlexWrap::BalanceReverse),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.FlexWrap enum code {code}"
        ))),
    }
}

fn parse_align_items(val: &Value<'_>, field: &str) -> Result<taffy::AlignItems, BindingError> {
    match require_i32(val, field)? {
        ALIGN_ITEMS_NORMAL => Ok(taffy::AlignItems::NORMAL),
        ALIGN_ITEMS_START => Ok(taffy::AlignItems::START),
        ALIGN_ITEMS_END => Ok(taffy::AlignItems::END),
        ALIGN_ITEMS_FLEX_START => Ok(taffy::AlignItems::FLEX_START),
        ALIGN_ITEMS_FLEX_END => Ok(taffy::AlignItems::FLEX_END),
        ALIGN_ITEMS_SELF_START => Ok(taffy::AlignItems::SELF_START),
        ALIGN_ITEMS_SELF_END => Ok(taffy::AlignItems::SELF_END),
        ALIGN_ITEMS_CENTER => Ok(taffy::AlignItems::CENTER),
        ALIGN_ITEMS_BASELINE => Ok(taffy::AlignItems::BASELINE),
        ALIGN_ITEMS_STRETCH => Ok(taffy::AlignItems::STRETCH),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.AlignItems enum code {code} for '{field}'"
        ))),
    }
}

fn parse_align_content(val: &Value<'_>, field: &str) -> Result<taffy::AlignContent, BindingError> {
    match require_i32(val, field)? {
        ALIGN_CONTENT_NORMAL => Ok(taffy::AlignContent::NORMAL),
        ALIGN_CONTENT_START => Ok(taffy::AlignContent::START),
        ALIGN_CONTENT_END => Ok(taffy::AlignContent::END),
        ALIGN_CONTENT_FLEX_START => Ok(taffy::AlignContent::FLEX_START),
        ALIGN_CONTENT_FLEX_END => Ok(taffy::AlignContent::FLEX_END),
        ALIGN_CONTENT_CENTER => Ok(taffy::AlignContent::CENTER),
        ALIGN_CONTENT_STRETCH => Ok(taffy::AlignContent::STRETCH),
        ALIGN_CONTENT_SPACE_BETWEEN => Ok(taffy::AlignContent::SPACE_BETWEEN),
        ALIGN_CONTENT_SPACE_EVENLY => Ok(taffy::AlignContent::SPACE_EVENLY),
        ALIGN_CONTENT_SPACE_AROUND => Ok(taffy::AlignContent::SPACE_AROUND),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.AlignContent/JustifyContent enum code {code} for '{field}'"
        ))),
    }
}

fn parse_grid_auto_flow(val: &Value<'_>) -> Result<taffy::GridAutoFlow, BindingError> {
    match require_i32(val, "gridAutoFlow")? {
        GRID_AUTO_FLOW_ROW => Ok(taffy::GridAutoFlow::Row),
        GRID_AUTO_FLOW_COLUMN => Ok(taffy::GridAutoFlow::Column),
        GRID_AUTO_FLOW_ROW_DENSE => Ok(taffy::GridAutoFlow::RowDense),
        GRID_AUTO_FLOW_COLUMN_DENSE => Ok(taffy::GridAutoFlow::ColumnDense),
        code => Err(BindingError::InvalidTaffyValue(format!(
            "invalid taffy.GridAutoFlow enum code {code}"
        ))),
    }
}

fn parse_dimension(val: &Value<'_>, field: &str) -> Result<taffy::Dimension, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected taffy.Dimension object for '{field}', got {:?}",
            val.type_of()
        )));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::InvalidTaffyValue(format!("missing 'kind' on taffy.Dimension for '{field}'"))
    })?;
    match kind.as_str() {
        "length" => {
            let v: Value<'_> = obj
                .get("value")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::Dimension::length(require_finite_f32(&v, field)?))
        }
        "percent" => {
            let v: Value<'_> = obj
                .get("value")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::Dimension::percent(require_finite_f32(&v, field)?))
        }
        "auto" => Ok(taffy::Dimension::AUTO),
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid Dimension kind '{other}' for '{field}'"
        ))),
    }
}

fn parse_lpa(val: &Value<'_>, field: &str) -> Result<taffy::LengthPercentageAuto, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected taffy.LengthPercentageAuto object for '{field}', got {:?}",
            val.type_of()
        )));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::InvalidTaffyValue(format!(
            "missing 'kind' on taffy.LengthPercentageAuto for '{field}'"
        ))
    })?;
    match kind.as_str() {
        "length" => {
            let v: Value<'_> = obj
                .get("value")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::LengthPercentageAuto::length(require_finite_f32(
                &v, field,
            )?))
        }
        "percent" => {
            let v: Value<'_> = obj
                .get("value")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::LengthPercentageAuto::percent(require_finite_f32(
                &v, field,
            )?))
        }
        "auto" => Ok(taffy::LengthPercentageAuto::AUTO),
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid LengthPercentageAuto kind '{other}' for '{field}'"
        ))),
    }
}

fn parse_lp(val: &Value<'_>, field: &str) -> Result<taffy::LengthPercentage, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected taffy.LengthPercentage object for '{field}', got {:?}",
            val.type_of()
        )));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::InvalidTaffyValue(format!(
            "missing 'kind' on taffy.LengthPercentage for '{field}'"
        ))
    })?;
    match kind.as_str() {
        "length" => {
            let v: Value<'_> = obj
                .get("value")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::LengthPercentage::length(require_finite_f32(
                &v, field,
            )?))
        }
        "percent" => {
            let v: Value<'_> = obj
                .get("value")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::LengthPercentage::percent(require_finite_f32(
                &v, field,
            )?))
        }
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid LengthPercentage kind '{other}' for '{field}' (note: 'auto' is illegal for LengthPercentage)"
        ))),
    }
}

fn parse_size_dimension(val: &Value<'_>) -> Result<taffy::Size<taffy::Dimension>, BindingError> {
    reject_css_string(val, "size")?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(
            "size must be { width?, height? } object".to_string(),
        ));
    };
    let mut out = taffy::Size::auto();
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "width" => out.width = parse_dimension(&v, "size.width")?,
            "height" => out.height = parse_dimension(&v, "size.height")?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown size field '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_size_lpa(
    val: &Value<'_>,
    field: &str,
) -> Result<taffy::Size<taffy::LengthPercentageAuto>, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be {{ width?, height? }} object"
        )));
    };
    let mut out = taffy::Size::auto();
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "width" => out.width = parse_lpa(&v, field)?,
            "height" => out.height = parse_lpa(&v, field)?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown {field} field '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_size_lp(
    val: &Value<'_>,
    field: &str,
) -> Result<taffy::Size<taffy::LengthPercentage>, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be {{ width?, height? }} object"
        )));
    };
    let mut out = taffy::Size::zero();
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "width" => out.width = parse_lp(&v, field)?,
            "height" => out.height = parse_lp(&v, field)?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown {field} field '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_rect_lpa(
    val: &Value<'_>,
    field: &str,
    default_edge: taffy::LengthPercentageAuto,
) -> Result<taffy::Rect<taffy::LengthPercentageAuto>, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be {{ left?, right?, top?, bottom? }} object"
        )));
    };
    let mut out = taffy::Rect {
        left: default_edge,
        right: default_edge,
        top: default_edge,
        bottom: default_edge,
    };
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "left" => out.left = parse_lpa(&v, field)?,
            "right" => out.right = parse_lpa(&v, field)?,
            "top" => out.top = parse_lpa(&v, field)?,
            "bottom" => out.bottom = parse_lpa(&v, field)?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown {field} edge '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_rect_lp(
    val: &Value<'_>,
    field: &str,
) -> Result<taffy::Rect<taffy::LengthPercentage>, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be {{ left?, right?, top?, bottom? }} object"
        )));
    };
    let mut out = taffy::Rect::zero();
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "left" => out.left = parse_lp(&v, field)?,
            "right" => out.right = parse_lp(&v, field)?,
            "top" => out.top = parse_lp(&v, field)?,
            "bottom" => out.bottom = parse_lp(&v, field)?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown {field} edge '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_min_track(val: &Value<'_>, field: &str) -> Result<taffy::MinTrackSizingFunction, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected TrackSizing object for '{field}'"
        )));
    };
    let kind: String = obj
        .get("kind")
        .map_err(|_| BindingError::InvalidTaffyValue(format!("missing 'kind' on '{field}'")))?;
    match kind.as_str() {
        "length" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MinTrackSizingFunction::length(require_finite_f32(
                &v, field,
            )?))
        }
        "percent" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MinTrackSizingFunction::percent(require_finite_f32(
                &v, field,
            )?))
        }
        "auto" => Ok(taffy::MinTrackSizingFunction::AUTO),
        "minContent" => Ok(taffy::MinTrackSizingFunction::MIN_CONTENT),
        "maxContent" => Ok(taffy::MinTrackSizingFunction::MAX_CONTENT),
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid MinTrackSizingFunction kind '{other}' for '{field}'"
        ))),
    }
}

fn parse_max_track(val: &Value<'_>, field: &str) -> Result<taffy::MaxTrackSizingFunction, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected TrackSizing object for '{field}'"
        )));
    };
    let kind: String = obj
        .get("kind")
        .map_err(|_| BindingError::InvalidTaffyValue(format!("missing 'kind' on '{field}'")))?;
    match kind.as_str() {
        "length" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MaxTrackSizingFunction::length(require_finite_f32(
                &v, field,
            )?))
        }
        "percent" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MaxTrackSizingFunction::percent(require_finite_f32(
                &v, field,
            )?))
        }
        "fr" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MaxTrackSizingFunction::fr(require_finite_f32(
                &v, field,
            )?))
        }
        "auto" => Ok(taffy::MaxTrackSizingFunction::AUTO),
        "minContent" => Ok(taffy::MaxTrackSizingFunction::MIN_CONTENT),
        "maxContent" => Ok(taffy::MaxTrackSizingFunction::MAX_CONTENT),
        "fitContentLength" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MaxTrackSizingFunction::fit_content(
                taffy::LengthPercentage::length(require_finite_f32(&v, field)?),
            ))
        }
        "fitContentPercent" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::MaxTrackSizingFunction::fit_content(
                taffy::LengthPercentage::percent(require_finite_f32(&v, field)?),
            ))
        }
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid MaxTrackSizingFunction kind '{other}' for '{field}'"
        ))),
    }
}

fn parse_track_sizing(
    val: &Value<'_>,
    field: &str,
) -> Result<taffy::TrackSizingFunction, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected TrackSizing object for '{field}'"
        )));
    };
    let kind: String = obj
        .get("kind")
        .map_err(|_| BindingError::InvalidTaffyValue(format!("missing 'kind' on '{field}'")))?;
    match kind.as_str() {
        "length" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::TrackSizingFunction::from_length(require_finite_f32(
                &v, field,
            )?))
        }
        "percent" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::TrackSizingFunction::from_percent(require_finite_f32(
                &v, field,
            )?))
        }
        "fr" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::TrackSizingFunction::from_fr(require_finite_f32(
                &v, field,
            )?))
        }
        "auto" => Ok(taffy::TrackSizingFunction::AUTO),
        "minContent" => Ok(taffy::TrackSizingFunction::MIN_CONTENT),
        "maxContent" => Ok(taffy::TrackSizingFunction::MAX_CONTENT),
        "fitContentLength" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::TrackSizingFunction::fit_content(
                taffy::LengthPercentage::length(require_finite_f32(&v, field)?),
            ))
        }
        "fitContentPercent" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::TrackSizingFunction::fit_content(
                taffy::LengthPercentage::percent(require_finite_f32(&v, field)?),
            ))
        }
        "minmax" => {
            let min_v: Value<'_> = obj.get("min").map_err(|e| BindingError::Js(e.to_string()))?;
            let max_v: Value<'_> = obj.get("max").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(taffy::TrackSizingFunction {
                min: parse_min_track(&min_v, field)?,
                max: parse_max_track(&max_v, field)?,
            })
        }
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid TrackSizingFunction kind '{other}' for '{field}'"
        ))),
    }
}

fn parse_track_list(
    val: &Value<'_>,
    field: &str,
) -> Result<Vec<taffy::TrackSizingFunction>, BindingError> {
    reject_css_string(val, field)?;
    let Some(arr) = val.as_array() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be an array of TrackSizing objects"
        )));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr.iter::<Value<'_>>() {
        let v = item.map_err(|e| BindingError::Js(e.to_string()))?;
        out.push(parse_track_sizing(&v, field)?);
    }
    Ok(out)
}

fn parse_grid_template_list(
    val: &Value<'_>,
    field: &str,
) -> Result<Vec<taffy::GridTemplateComponent<String>>, BindingError> {
    reject_css_string(val, field)?;
    let Some(arr) = val.as_array() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be an array of TrackSizing objects"
        )));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr.iter::<Value<'_>>() {
        let v = item.map_err(|e| BindingError::Js(e.to_string()))?;
        reject_css_string(&v, field)?;
        let Some(obj) = v.as_object() else {
            return Err(BindingError::InvalidTaffyValue(format!(
                "expected TrackSizing object inside {field}"
            )));
        };
        let kind: String = obj
            .get("kind")
            .map_err(|_| BindingError::InvalidTaffyValue(format!("missing 'kind' in {field}")))?;
        if kind == "repeat" {
            let count_v: Value<'_> = obj
                .get("count")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let rep_count = match require_i32(&count_v, field)? {
                REPEAT_AUTO_FILL => taffy::RepetitionCount::AutoFill,
                REPEAT_AUTO_FIT => taffy::RepetitionCount::AutoFit,
                n if n > 0 && n <= u16::MAX as i32 => taffy::RepetitionCount::Count(n as u16),
                other => {
                    return Err(BindingError::InvalidTaffyValue(format!(
                        "invalid TrackSizing.repeat count {other}"
                    )));
                }
            };
            let tracks_v: Value<'_> = obj
                .get("tracks")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let tracks = parse_track_list(&tracks_v, field)?;
            out.push(taffy::GridTemplateComponent::Repeat(
                taffy::GridTemplateRepetition {
                    count: rep_count,
                    tracks,
                    line_names: Vec::new(),
                },
            ));
        } else {
            out.push(taffy::GridTemplateComponent::Single(parse_track_sizing(
                &v, field,
            )?));
        }
    }
    Ok(out)
}

fn parse_grid_placement(
    val: &Value<'_>,
    field: &str,
) -> Result<taffy::GridPlacement<String>, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "expected taffy.GridPlacement object for '{field}'"
        )));
    };
    let kind: String = obj
        .get("kind")
        .map_err(|_| BindingError::InvalidTaffyValue(format!("missing 'kind' for '{field}'")))?;
    match kind.as_str() {
        "auto" => Ok(taffy::GridPlacement::Auto),
        "line" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            let n = require_i32(&v, field)?;
            let line = i16::try_from(n).map_err(|_| {
                BindingError::InvalidTaffyValue(format!("grid line {n} out of i16 range"))
            })?;
            Ok(taffy::GridPlacement::from_line_index(line))
        }
        "span" => {
            let v: Value<'_> = obj.get("value").map_err(|e| BindingError::Js(e.to_string()))?;
            let n = require_i32(&v, field)?;
            if n <= 0 || n > u16::MAX as i32 {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "grid span {n} must be in 1..={}",
                    u16::MAX
                )));
            }
            Ok(taffy::GridPlacement::from_span(n as u16))
        }
        other => Err(BindingError::InvalidTaffyValue(format!(
            "invalid GridPlacement kind '{other}' for '{field}'"
        ))),
    }
}

fn parse_grid_line(
    val: &Value<'_>,
    field: &str,
) -> Result<taffy::Line<taffy::GridPlacement<String>>, BindingError> {
    reject_css_string(val, field)?;
    let Some(obj) = val.as_object() else {
        return Err(BindingError::InvalidTaffyValue(format!(
            "{field} must be {{ start?, end? }} object"
        )));
    };
    let mut out = taffy::Line {
        start: taffy::GridPlacement::Auto,
        end: taffy::GridPlacement::Auto,
    };
    for entry in obj.props::<String, Value<'_>>() {
        let (k, v) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if v.is_undefined() {
            continue;
        }
        match k.as_str() {
            "start" => out.start = parse_grid_placement(&v, field)?,
            "end" => out.end = parse_grid_placement(&v, field)?,
            other => {
                return Err(BindingError::InvalidTaffyValue(format!(
                    "unknown {field} property '{other}'"
                )));
            }
        }
    }
    Ok(out)
}
