//! Plan lanes in media time. Drawing never advances a simulation, so paused
//! frames and seeks to the same timestamp produce identical overlays.
use crate::model::{Host, Result, call};
use serde_json::{Value, json};

const BASE_ROWS: f32 = 8.;
pub(super) const DEFAULT_FONT_SIZE: f32 = 20.;
const MAX_PER_FRAME: usize = 40;

// The drawer supplies absolute values. Key-only buttons cycle these presets.
// The first/last entries are also the limits used by NativeHost.
const OPACITY: &[f32] = &[0.2, 0.5, 0.7, 0.85, 1.];
const SPEED: &[f32] = &[0.6, 0.8, 1., 1.25, 1.6];
const AREA: &[f32] = &[0.25, 0.5, 0.75, 1.];
const FONT_SIZE: &[f32] = &[14., 16., 18., DEFAULT_FONT_SIZE, 22., 24., 26., 28.];

fn bounded(value: f64, presets: &[f32]) -> f32 {
    (value as f32).clamp(presets[0], presets[presets.len() - 1])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Style {
    pub opacity: f32,
    pub speed: f32,
    pub area: f32,
    pub font_size: f32,
    pub scroll: bool,
    pub top: bool,
    pub bottom: bool,
    pub prevent_overlap: bool,
}

impl Style {
    pub fn read(data: &Value) -> Self {
        let number = |key: &str, fallback, presets: &[f32]| {
            data[key].as_f64().map_or(fallback, |v| bounded(v, presets))
        };
        Self {
            opacity: number("opacity", 0.85, OPACITY),
            speed: number("speed", 1., SPEED),
            area: number("area", 0.5, AREA),
            font_size: number("fontSize", DEFAULT_FONT_SIZE, FONT_SIZE),
            scroll: data["blockScroll"] != true,
            top: data["blockTop"] != true,
            bottom: data["blockBottom"] != true,
            prevent_overlap: data["preventOverlap"] != false,
        }
    }

    // Keep display flags positive inside the renderer. NativeHost and the
    // Web player store block flags and round the numeric values on write.
    pub fn settings(self, enabled: bool) -> Value {
        let rounded = |v: f32, scale: f64| (f64::from(v) * scale).round() / scale;
        json!({
            "enabled": enabled,
            "opacity": rounded(self.opacity, 100.),
            "area": rounded(self.area, 100.),
            "fontSize": rounded(self.font_size, 10.),
            "speed": rounded(self.speed, 100.),
            "blockScroll": !self.scroll,
            "blockTop": !self.top,
            "blockBottom": !self.bottom,
            "preventOverlap": self.prevent_overlap,
        })
    }

    pub fn change(&mut self, payload: &Value) -> Result<()> {
        let value = payload.get("value");
        let flag = |current: bool| match value {
            Some(v) => v.as_bool().ok_or("无效的弹幕开关"),
            None => Ok(!current),
        };
        let number = |current, presets: &[f32]| match value {
            Some(v) => v
                .as_f64()
                .map(|n| bounded(n, presets))
                .ok_or("无效的弹幕数值"),
            None => Ok(presets
                .iter()
                .copied()
                .find(|&v| v > current)
                .unwrap_or(presets[0])),
        };
        match payload["key"].as_str() {
            Some("top") => self.top = flag(self.top)?,
            Some("bottom") => self.bottom = flag(self.bottom)?,
            Some("scroll") => self.scroll = flag(self.scroll)?,
            Some("overlap") => self.prevent_overlap = flag(self.prevent_overlap)?,
            Some("speed") => self.speed = number(self.speed, SPEED)?,
            Some("opacity") => self.opacity = number(self.opacity, OPACITY)?,
            Some("area") => self.area = number(self.area, AREA)?,
            Some("fontSize") => self.font_size = number(self.font_size, FONT_SIZE)?,
            _ => return Err("无效的弹幕设置".into()),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Scroll,
    Reverse,
    Top,
    Bottom,
}

struct Comment {
    text: String,
    mode: Mode,
    rgb: u32,
    time: u64,
    center_y: Option<f32>,
    half_width: f32,
}

pub(super) struct Stream {
    items: Vec<Comment>,
    scroll_ms: u64,
    fixed_ms: u64,
    scale: f32,
    alpha: u32,
    layout_key: Option<(Style, bool)>,
}

impl Stream {
    pub async fn load(host: Host, payload: Value) -> Result<Self> {
        let (page, filters) = tokio::try_join!(
            call(&host, "danmaku.list", payload),
            call(&host, "blocklist.get", json!({})),
        )?;
        Self::parse(&page, &filters)
    }

    pub fn parse(page: &Value, filters: &Value) -> Result<Self> {
        let patterns = filters["keywords"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|rule| {
                let pattern = rule["pattern"].as_str()?.trim();
                if pattern.is_empty() {
                    return None;
                }
                Some(if rule["isRegex"] == true {
                    pattern.to_owned()
                } else {
                    regex::escape(pattern)
                })
            });
        let blocked = regex::RegexSetBuilder::new(patterns)
            .case_insensitive(true)
            .build()
            .map_err(|_| "无法应用弹幕屏蔽规则，请检查屏蔽词")?;
        let mut items = Vec::new();
        for entry in page["items"].as_array().ok_or("弹幕格式错误")? {
            let mode = match entry["mode"].as_u64() {
                Some(1..=3) => Mode::Scroll,
                Some(4) => Mode::Bottom,
                Some(5) => Mode::Top,
                Some(6) => Mode::Reverse,
                _ => continue, // Scripted and positioned comments require a different renderer.
            };
            let Some(time) = entry["timeMs"].as_u64() else {
                continue;
            };
            let text = entry["text"].as_str().unwrap_or_default().trim();
            if text.is_empty() || (entry["isSelf"] != true && blocked.is_match(text)) {
                continue;
            }
            let rgb = entry["color"]
                .as_str()
                .and_then(|s| s.strip_prefix('#'))
                .filter(|s| s.len() == 6)
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .unwrap_or(0xffffff);
            items.push(Comment {
                // Approximate advances on a phone-width player. Actual glyph
                // measurements are owned by the canvas.
                half_width: text
                    .chars()
                    .map(|c| if c.is_ascii() { 0.0125 } else { 0.025 })
                    .sum(),
                text: text.replace(['\r', '\n'], " "),
                time,
                mode,
                rgb,
                center_y: None,
            });
        }
        items.sort_by_key(|item| item.time);
        Ok(Self {
            items,
            scroll_ms: 0,
            fixed_ms: 0,
            scale: 1.,
            alpha: 0,
            layout_key: None,
        })
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Fixed and scrolling comments share rows. A scrolling row is reusable
    /// in the same direction when the two centers are far enough apart.
    pub fn layout(&mut self, style: Style, subtitles: bool) {
        self.alpha = ((style.opacity * 255.).round() as u32) << 24;
        // Dragging opacity doesn't change lane allocation.
        let key = (
            Style {
                opacity: 1.,
                ..style
            },
            subtitles,
        );
        if self.layout_key == Some(key) {
            return;
        }
        self.layout_key = Some(key);
        self.scroll_ms = (7500. / style.speed).round() as u64;
        self.fixed_ms = (4000. / style.speed).round() as u64;
        let scale = style.font_size / DEFAULT_FONT_SIZE;
        self.scale = scale;
        let full_rows = (BASE_ROWS / scale).round() as usize;
        let rows = full_rows - usize::from(subtitles);
        let area = ((full_rows as f32 * style.area).floor() as usize).clamp(1, rows);
        let mut lanes: Vec<Option<(u64, f32, Mode)>> = vec![None; rows];
        for item in &mut self.items {
            item.center_y = None;
            let enabled = match item.mode {
                Mode::Bottom => style.bottom,
                Mode::Top => style.top,
                Mode::Scroll | Mode::Reverse => style.scroll,
            };
            if !enabled {
                continue;
            }
            let moving = matches!(item.mode, Mode::Scroll | Mode::Reverse);
            let candidates = (0..area).map(|i| {
                if item.mode == Mode::Bottom {
                    rows - 1 - i
                } else {
                    i
                }
            });
            let mut earliest = u64::MAX;
            let mut lane = None;
            for i in candidates {
                let Some((last, half_width, mode)) = lanes[i] else {
                    lane = Some(i);
                    break;
                };
                let delay = match mode {
                    Mode::Top | Mode::Bottom => self.fixed_ms,
                    _ if moving && mode == item.mode => {
                        let separation =
                            ((half_width + item.half_width) * scale + 0.08).clamp(0.25, 1.);
                        (self.scroll_ms as f32 * separation).ceil() as u64
                    }
                    _ => self.scroll_ms,
                };
                let available = last.saturating_add(delay);
                if available <= item.time {
                    lane = Some(i);
                    break;
                }
                if !style.prevent_overlap && available < earliest {
                    lane = Some(i);
                    earliest = available;
                }
            }
            if let Some(i) = lane {
                item.center_y = Some((i as f32 + 0.5) / full_rows as f32);
                lanes[i] = Some((item.time, item.half_width, item.mode));
            }
        }
    }

    pub fn at(&self, ms: u64) -> Vec<(String, f32, f32, u32)> {
        let start = self
            .items
            .partition_point(|item| item.time < ms.saturating_sub(self.scroll_ms));
        let end = self.items.partition_point(|item| item.time <= ms);
        const FIXED_FADE_MS: f32 = crate::motion::MICRO * 1000.;
        self.items[start..end]
            .iter()
            .filter_map(|item| {
                let y = item.center_y?;
                let age = ms - item.time;
                // Offset scroll travel by the estimated half-width + edge margin
                // so bullets enter cleanly from outside the right edge and exit
                // completely past the left edge.
                let pad = (item.half_width * self.scale).max(0.02) + 0.02;
                let span = 1. + 2. * pad;
                let (x, fade) = match item.mode {
                    Mode::Scroll if age < self.scroll_ms => {
                        let t = age as f32 / self.scroll_ms as f32;
                        ((1. + pad) - span * t, 1.)
                    }
                    Mode::Reverse if age < self.scroll_ms => {
                        let t = age as f32 / self.scroll_ms as f32;
                        (-pad + span * t, 1.)
                    }
                    Mode::Top | Mode::Bottom if age < self.fixed_ms => {
                        let fade_in = (age as f32 / FIXED_FADE_MS).clamp(0., 1.);
                        let fade_out = (self.fixed_ms.saturating_sub(age) as f32 / FIXED_FADE_MS)
                            .clamp(0., 1.);
                        let alpha = crate::motion::Curve::Smooth.eval(fade_in.min(fade_out));
                        (0.5, alpha)
                    }
                    _ => return None,
                };
                let base_alpha = (self.alpha >> 24) as f32;
                let a = ((base_alpha * fade).round().clamp(0., 255.) as u32) << 24;
                Some((item.text.clone(), x, y, a | item.rgb))
            })
            .take(MAX_PER_FRAME)
            .collect()
    }
}
