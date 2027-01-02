//! Fetch, validate and filter on-demand comments before exposing bounded ranges.
use crate::model::{Host, Result, call};
use serde_json::{Value, json};

pub(super) const DEFAULT_FONT_SIZE: f32 = 20.;

// Validate persisted settings at the resource boundary.
const OPACITY: &[f32] = &[0.2, 1.];
const SPEED: &[f32] = &[0.6, 1.6];
const AREA: &[f32] = &[0.25, 1.];
const FONT_SIZE: &[f32] = &[14., 28.];

fn bounded(value: f64, presets: &[f32]) -> f32 {
    (value as f32).clamp(presets[0], presets[presets.len() - 1])
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Style {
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
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Filter {
    keep_self: bool,
    ignore_case: bool,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum Mode {
    Scroll,
    Reverse,
    Top,
    Bottom,
}

#[derive(serde::Serialize)]
struct Comment {
    text: String,
    mode: Mode,
    rgb: u32,
    time: u64,
}

pub(super) struct Stream {
    items: Vec<Comment>,
}

impl Stream {
    pub async fn load(host: Host, payload: Value, policy: Filter) -> Result<Self> {
        let (page, filters) = tokio::try_join!(
            call(&host, "danmaku.list", payload),
            call(&host, "blocklist.get", json!({})),
        )?;
        Self::parse(&page, &filters, policy)
    }

    pub fn parse(page: &Value, filters: &Value, policy: Filter) -> Result<Self> {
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
            .case_insensitive(policy.ignore_case)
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
            if text.is_empty()
                || (!(policy.keep_self && entry["isSelf"] == true) && blocked.is_match(text))
            {
                continue;
            }
            let rgb = entry["color"]
                .as_str()
                .and_then(|s| s.strip_prefix('#'))
                .filter(|s| s.len() == 6)
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .unwrap_or(0xffffff);
            items.push(Comment {
                text: text.replace(['\r', '\n'], " "),
                time,
                mode,
                rgb,
            });
        }
        items.sort_by_key(|item| item.time);
        Ok(Self { items })
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn range(&self, from: u64, to: u64, limit: usize) -> Vec<Value> {
        let start = self.items.partition_point(|item| item.time < from);
        let end = self.items.partition_point(|item| item.time < to);
        self.items[start..end]
            .iter()
            .enumerate()
            .take(limit)
            .map(|(i, item)| {
                let mut value = json!(item);
                value["id"] = (start + i).into();
                value
            })
            .collect()
    }

    pub fn visible(&self, sample: [f32; 4]) -> Option<(String, f32, f32, u32)> {
        let [index, x, y, alpha] = sample;
        if !sample.iter().all(|n| n.is_finite()) || index < 0. || index.fract() != 0. || alpha <= 0.
        {
            return None;
        }
        let item = self.items.get(index as usize)?;
        let color = item.rgb | (((alpha.clamp(0., 1.) * 255.).round() as u32) << 24);
        Some((item.text.clone(), x, y, color))
    }
}
