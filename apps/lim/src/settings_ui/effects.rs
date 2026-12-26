//! Native counterparts of plugins/{equalizer,dynamics,reverb,pitch}/panel.html.
//! Only the four bundled node contracts are recognized here. No plugin HTML,
//! scripts or opaque parameters are passed to the renderer or audio backend.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Equalizer,
    Dynamics,
    Reverb,
    Pitch,
}
use Kind::*;

type Preset = (&'static str, &'static str, &'static [f64]);
const EQ: &[Preset] = &[
    (
        "flat",
        "原声",
        &[0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 100.],
    ),
    (
        "vocal",
        "人声",
        &[-2., -1.5, -1., 0.5, 2., 3.5, 4., 3., 1.5, 0.5, 0., 100.],
    ),
    (
        "live",
        "现场",
        &[2.5, 2., 1., 0., -0.5, 0.5, 2., 3., 3.5, 2.5, 15., 130.],
    ),
    (
        "pop",
        "流行",
        &[1.5, 2.5, 2., 0.5, -0.5, 0.5, 2., 3., 2.5, 1.5, 15., 110.],
    ),
    (
        "rock",
        "摇滚",
        &[3.5, 3., 1.5, -1., -1.5, 0.5, 2.5, 3.5, 3.5, 2.5, 20., 115.],
    ),
    (
        "bass",
        "重低音",
        &[6., 5.5, 4., 2., 0., -0.5, 0., 0.5, 1., 0.5, 55., 100.],
    ),
    (
        "edm",
        "电音",
        &[5., 4.5, 2.5, -0.5, -2., -0.5, 1.5, 3.5, 4.5, 4., 40., 125.],
    ),
];
const DYNAMICS: &[Preset] = &[
    ("bypass", "直通", &[0., 0., 0.]),
    ("night", "深夜听歌", &[70., 35., 20.]),
    ("headphone", "耳机护耳", &[20., 80., 10.]),
    ("clarity", "清晰人声", &[45., 20., 75.]),
];
const REVERB: &[Preset] = &[
    ("bypass", "直通", &[0., 0.5, 0.5, 0., 85.]),
    ("studio", "录音棚", &[18., 0.42, 0.62, 8., 85.]),
    ("livehouse", "Livehouse", &[30., 0.64, 0.45, 18., 85.]),
    ("hall", "音乐厅", &[42., 0.82, 0.35, 32., 95.]),
    ("ktv", "KTV 练唱", &[36., 0.72, 0.48, 24., 85.]),
];
const LOUDNESS: &[(i32, &str)] = &[
    (-14, "-14 LUFS（响亮）"),
    (-16, "-16 LUFS（标准）"),
    (-18, "-18 LUFS（柔和）"),
];
const FREQUENCIES: &[&str] = &[
    "31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

// Slider steps are stricter than the range of values accepted from storage.
#[derive(Clone, Copy)]
struct Range {
    name: &'static str,
    title: &'static str,
    min: f64,
    max: f64,
    step: f64,
}

const fn range(name: &'static str, title: &'static str, min: f64, max: f64, step: f64) -> Range {
    Range {
        name,
        title,
        min,
        max,
        step,
    }
}

const BAND: Range = range("bands", "", -12., 12., 0.5);
const EQ_RANGES: &[Range] = &[
    BAND,
    BAND,
    BAND,
    BAND,
    BAND,
    BAND,
    BAND,
    BAND,
    BAND,
    BAND,
    range("bassBoost", "低音增强", 0., 100., 1.),
    range("stereoWidth", "声场宽度", 0., 200., 1.),
];
const DYNAMICS_RANGES: &[Range] = &[
    range("compression", "动态压缩强度", 0., 100., 1.),
    range("crossfeed", "耳机自然声场", 0., 100., 5.),
    range("vocalClarity", "人声清澈", 0., 100., 5.),
];
const REVERB_RANGES: &[Range] = &[
    range("wet", "湿声比例", 0., 80., 1.),
    range("roomSize", "空间大小", 0.20, 0.92, 0.01),
    range("damping", "高频阻尼", 0.10, 0.85, 0.01),
    range("preDelayMs", "预延迟", 0., 60., 2.),
    range("width", "声场宽度", 0., 100., 5.),
];
const PITCH_RANGES: &[Range] = &[
    range("semitones", "升降调", -12., 12., 1.),
    range("cents", "精细调音", -50., 50., 5.),
    range("targetLufs", "默认目标响度", -20., -12., 1.),
];

impl Kind {
    fn from_id(id: &str) -> Option<Self> {
        [Equalizer, Dynamics, Reverb, Pitch]
            .into_iter()
            .find(|kind| kind.ids().0 == id)
    }

    fn ids(self) -> (&'static str, &'static str) {
        match self {
            Equalizer => ("org.miaobb.equalizer", "eq"),
            Dynamics => ("org.miaobb.dynamics", "dynamics"),
            Reverb => ("org.miaobb.reverb", "reverb"),
            Pitch => ("org.miaobb.pitch", "pitch"),
        }
    }

    fn presets(self) -> &'static [Preset] {
        match self {
            Equalizer => EQ,
            Dynamics => DYNAMICS,
            Reverb => REVERB,
            Pitch => &[],
        }
    }

    fn default_index(self) -> usize {
        match self {
            Dynamics | Reverb => 1,
            _ => 0,
        }
    }

    fn ranges(self) -> &'static [Range] {
        match self {
            Equalizer => EQ_RANGES,
            Dynamics => DYNAMICS_RANGES,
            Reverb => REVERB_RANGES,
            Pitch => PITCH_RANGES,
        }
    }

    fn slot(self, index: usize) -> usize {
        match self {
            Dynamics | Reverb => index + 1,
            Pitch if index == 2 => 3,
            _ => index,
        }
    }

    fn limiter_slot(self) -> usize {
        match self {
            Equalizer => 13,
            Dynamics => 4,
            Reverb => 6,
            Pitch => 5,
        }
    }

    fn intro(self, playback: bool) -> &'static str {
        match (self, playback) {
            (Equalizer, false) => "配置均衡器启用时的默认预设与安全保护。",
            (Equalizer, true) => "调整当前播放的均衡曲线、低音与立体声场。",
            (Dynamics, false) => "配置深夜动态与耳机声场的默认预设与保护策略。",
            (Dynamics, true) => "平滑深夜听歌动态并柔和耳机声像，长时间佩戴更轻松。",
            (Reverb, false) => "配置空间混响启用时的默认声场预设与峰值保护。",
            (Reverb, true) => "为当前播放叠加细腻自然的立体声空间氛围。",
            (Pitch, false) => "配置升降调与响度均衡的默认目标电平与保护策略。",
            (Pitch, true) => "实时保速调节音高并平滑不同视频间的响度落差。",
        }
    }
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| s(value).parse().ok())
        .filter(|v| v.is_finite())
}

fn slot(parameters: &Value, n: usize) -> Option<f64> {
    if parameters.is_array() {
        number(&parameters[n])
    } else {
        number(&parameters[n.to_string()])
    }
}

fn scalar(n: f64) -> Value {
    if n.fract() == 0.0 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

#[derive(Clone, Copy, Debug)]
struct Effect {
    kind: Kind,
    values: [f64; 12],
    limiter: bool,
    leveling: bool,
    baseline: usize,
}

impl Effect {
    fn defaults(kind: Kind) -> Self {
        let baseline = kind.default_index();
        let mut fx = Self {
            kind,
            values: [0.0; 12],
            limiter: true,
            leveling: false,
            baseline,
        };
        if kind == Pitch {
            fx.values[2] = -16.0;
            fx
        } else {
            fx.preset(baseline)
        }
    }

    fn preset(mut self, index: usize) -> Self {
        if let Some(&(_, _, values)) = self.kind.presets().get(index) {
            self.values[..values.len()].copy_from_slice(values);
            self.baseline = index;
        }
        self
    }

    fn detected(&self) -> Option<usize> {
        let eps = if self.kind == Equalizer { 1e-3 } else { 1e-6 };
        self.kind
            .presets()
            .iter()
            .position(|(_, _, p)| p.iter().zip(self.values).all(|(a, b)| (*a - b).abs() < eps))
    }

    fn read(kind: Kind, stored: &Value, parameters: &Value, baseline: &str) -> Self {
        Self::defaults(kind).apply(stored, parameters, baseline)
    }

    fn apply(self, stored: &Value, parameters: &Value, baseline: &str) -> Self {
        let mut fx = self;
        let kind = self.kind;
        let find = |key: &str| kind.presets().iter().position(|(id, _, _)| *id == key);
        // EQ's normalizeSettings treats any explicitly stored curve as a
        // patch over flat. Dynamics and reverb patch the requested preset.
        let explicit_curve = kind == Equalizer
            && (stored["bands"].is_array()
                || stored.get("bassBoost").is_some()
                || stored.get("stereoWidth").is_some());
        // Imported audio scenes may carry a preset index without the
        // corresponding per-slider values. The player seeds those values
        // from that preset before applying individual slot overrides.
        let indexed = match kind {
            Dynamics | Reverb => slot(parameters, kind.limiter_slot() + 1)
                .filter(|v| *v >= 0. && *v < kind.presets().len() as f64)
                .map(|v| v as usize),
            _ => None,
        };
        if !explicit_curve && let Some(index) = indexed.or_else(|| find(s(&stored["preset"]))) {
            fx = fx.preset(index);
        }
        for (i, r) in kind.ranges().iter().enumerate() {
            let stored_value = match r.name {
                "bands" => number(&stored["bands"][i]),
                "vocalClarity" => {
                    number(&stored["vocalClarity"]).or_else(|| number(&stored["clarity"]))
                }
                _ => number(&stored[r.name]),
            };
            let n = slot(parameters, kind.slot(i))
                .or(stored_value)
                .unwrap_or(fx.values[i])
                .clamp(r.min, r.max);
            // JS Math.round breaks ties towards positive infinity.
            fx.values[i] = match (kind, r.name) {
                (Equalizer, _) => n,
                (Pitch, "cents") => (n / 5.0 + 0.5).floor() * 5.0,
                (Reverb, "roomSize" | "damping") => (n * 100.0 + 0.5).floor() / 100.0,
                _ => (n + 0.5).floor(),
            };
        }
        fx.limiter = slot(parameters, kind.limiter_slot())
            .map_or(stored["limiter"].as_bool().unwrap_or(fx.limiter), |v| {
                v >= 0.5
            });
        if kind == Pitch {
            fx.leveling = slot(parameters, 2)
                .map_or(stored["leveling"].as_bool().unwrap_or(fx.leveling), |v| {
                    v >= 0.5
                });
        }
        fx.baseline = fx
            .detected()
            .or_else(|| find(baseline))
            .unwrap_or(fx.baseline);
        fx
    }

    fn adjust(mut self, index: usize, value: f64, manual: bool) -> Self {
        // Moving any room control on the bypass preset wakes wet sound, as in
        // reverb/web/panel.js. A click on its numeric reset does not.
        if manual && self.kind == Reverb && index != 0 && self.detected() == Some(0) {
            self.values[0] = REVERB[1].2[0];
        }
        let r = self.kind.ranges()[index];
        self.values[index] = value.clamp(r.min, r.max);
        self
    }

    fn slide(self, index: usize, progress: f32) -> Self {
        if !progress.is_finite() {
            return self;
        }
        let r = self.kind.ranges()[index];
        let step = (f64::from(progress.clamp(0., 1.)) * (r.max - r.min) / r.step).round();
        let value = ((r.min + step * r.step) * 100.0).round() / 100.0;
        self.adjust(index, value, true)
    }

    fn toggle_limiter(mut self) -> Self {
        self.limiter = !self.limiter;
        self
    }
    fn toggle_leveling(mut self) -> Self {
        self.leveling = !self.leveling;
        self
    }

    fn live_reset(self) -> Self {
        match self.kind {
            Equalizer => self.preset(0),
            Pitch => Self::defaults(Pitch).adjust(2, self.values[2], false),
            kind => Self::defaults(kind),
        }
    }

    fn action(self) -> Action {
        let (plugin_id, node_id) = self.kind.ids();
        let mut config = json!({"limiter":self.limiter});
        let mut parameters = json!({});
        for (i, r) in self.kind.ranges().iter().enumerate() {
            let value = scalar(self.values[i]);
            parameters[self.kind.slot(i).to_string()] = value.clone();
            if r.name != "bands" {
                config[r.name] = value;
            }
        }
        parameters[self.kind.limiter_slot().to_string()] = json!(u8::from(self.limiter));
        if self.kind != Pitch {
            let preset = self.detected();
            let list = self.kind.presets();
            config["preset"] = json!(preset.map_or("custom", |i| list[i].0));
            if self.kind == Equalizer {
                config["bands"] =
                    Value::Array(self.values[..10].iter().copied().map(scalar).collect());
                parameters["12"] = json!(1);
            } else {
                config["enabled"] = json!(true);
                parameters["0"] = json!(1);
                parameters[(self.kind.limiter_slot() + 1).to_string()] =
                    json!(preset.unwrap_or(list.len()));
            }
        } else {
            config["leveling"] = json!(self.leveling);
            parameters["2"] = json!(u8::from(self.leveling));
            parameters["4"] = json!(1);
        }
        Action::Run(
            "ui.effect",
            json!({"pluginId":plugin_id,"nodeId":node_id,"configuration":config,"parameters":parameters}),
        )
    }

    fn remove(self) -> Action {
        Action::Run("ui.effectRemove", json!({"pluginId":self.kind.ids().0}))
    }
}

// Panel content uses the width of the supplied content area for its media
// queries, including when hosted in a narrow player sidebar on a wide window.
struct Panel {
    fx: Effect,
    x: f32,
    y: f32,
    w: f32,
    live: bool,
    active: bool,
    has_source: bool,
    compact: bool,
    control: f32,
}

enum Widget {
    Check(bool, Action),
    Select(Vec<Button>),
}

pub(super) fn render(
    ui: &mut Ui<'_>,
    entry: &Value,
    x: f32,
    y: f32,
    w: f32,
    playback: bool,
) -> Option<f32> {
    let id = s(&entry["manifest"]["id"]);
    let kind = Kind::from_id(id)?;
    let settings = &entry["pluginSettings"];
    let stored = if settings[id].is_object() {
        &settings[id]
    } else {
        settings
    };
    let node = list(&entry["activeNodes"])
        .iter()
        .find(|node| node["pluginId"] == id && node["nodeId"] == kind.ids().1);
    let baseline = s(&ui.route.params["effectBaseline"]);
    let mut fx = Effect::read(kind, stored, &Value::Null, baseline);
    if let Some(node) = node.filter(|_| playback) {
        fx = fx.apply(&node["configuration"], &node["parameters"], baseline);
    }
    let mut panel = Panel {
        fx,
        x,
        y,
        w,
        live: playback,
        active: node.is_some(),
        has_source: entry["hasSource"].as_bool().unwrap_or(node.is_some()),
        compact: w <= 600.0,
        control: control_h(ui),
    };
    let intro = Label::new(
        ui,
        kind.intro(playback),
        w,
        12.8,
        400,
        ui.p.muted,
        TextAlign::Left,
        TextRole::Intro,
    );
    intro.draw(ui, x, y);
    panel.y += intro.h
        + if matches!(kind, Dynamics | Reverb) {
            rem(1.1)
        } else {
            20.0
        };
    if playback {
        let switch = if !panel.has_source || ui.pending {
            Action::None
        } else if panel.active {
            fx.remove()
        } else {
            fx.action()
        };
        panel.setting(
            ui,
            s(&entry["manifest"]["name"]),
            "",
            Widget::Check(panel.active, switch),
            false,
        );
        match kind {
            Equalizer => panel.equalizer(ui),
            Dynamics | Reverb => panel.acoustics(ui),
            Pitch => panel.pitch(ui),
        }
    } else {
        panel.preferences(ui);
    }
    panel.y += match kind {
        Equalizer => 16.0,
        Pitch => rem(0.85),
        Dynamics | Reverb => 12.0,
    };
    let status = if playback && !panel.has_source {
        "请先播放一个视频。"
    } else {
        s(&entry["effectMessage"])
    };
    let label = Label::new(
        ui,
        status,
        w,
        12.8,
        400,
        if entry["effectError"] == true {
            ui.p.danger
        } else {
            ui.p.muted
        },
        TextAlign::Left,
        TextRole::Intro,
    );
    label.draw(ui, x, panel.y);
    // PluginPanel uses the ceiling of the measured content height.
    Some((panel.y - y + label.h.max(rem(1.4 * 0.8))).ceil())
}

impl Panel {
    fn disabled(&self) -> bool {
        self.live && (!self.active || !self.has_source)
    }

    fn setting(
        &mut self,
        ui: &mut Ui<'_>,
        title: &str,
        hint: &str,
        widget: Widget,
        separator: bool,
    ) {
        let x = self.x + 16.0;
        let w = self.w - 32.0;
        let (cw, ch) = match &widget {
            Widget::Check(..) => (SWITCH_W, SWITCH_H),
            Widget::Select(items) => {
                let label = items
                    .iter()
                    .find(|b| b.active)
                    .map_or("请选择", |b| &b.label);
                let label_w = intrinsic(ui, title, BODY, 450).max(intrinsic(ui, hint, MICRO, 400));
                let intrinsic = intrinsic(ui, label, META, 500) + SELECT_TRIM;
                let available = (w - 16.0).max(1.0);
                let fraction = intrinsic / (intrinsic + label_w).max(1.0);
                (
                    intrinsic.min(available * fraction).min(w * 0.65),
                    self.control,
                )
            }
        };
        let text_w = (w - cw - 16.0).max(1.0);
        let caption = Label::new(
            ui,
            title,
            text_w,
            BODY,
            450,
            ui.p.ink,
            TextAlign::Left,
            TextRole::Wrap,
        );
        let help = Label::new(
            ui,
            hint,
            text_w,
            MICRO,
            400,
            ui.p.muted,
            TextAlign::Left,
            TextRole::Hint,
        );
        let label_h = caption.h
            + if hint.is_empty() {
                0.0
            } else {
                rem(0.2) + help.h
            };
        let row_h = (2.0 * rem(0.85) + ch.max(label_h)).max(56.0);
        if separator {
            divider(ui, x, self.y, self.w - 16.0);
        }
        let top = self.y + (row_h - label_h) * 0.5;
        caption.draw(ui, x, top);
        help.draw(ui, x, top + caption.h + rem(0.2));
        let r = area(x + w - cw, self.y + (row_h - ch) * 0.5, cw, ch);
        match widget {
            Widget::Check(on, action) => {
                let disabled = matches!(action, Action::None);
                switch(
                    ui,
                    r.left,
                    r.center_y(),
                    on,
                    if disabled { 0.45 } else { 1.0 },
                );
                if !disabled {
                    hit(ui, area(self.x, self.y, self.w, row_h), action);
                }
            }
            Widget::Select(items) => {
                let label = items
                    .iter()
                    .find(|b| b.active)
                    .map_or("请选择", |b| &b.label);
                select_trigger(ui, r, label);
                hit(ui, r, Action::Menu(items));
            }
        }
        self.y += row_h;
    }

    fn limiter(&mut self, ui: &mut Ui<'_>, hint: &str, separator: bool) {
        let action = if self.disabled() {
            Action::None
        } else {
            self.fx.toggle_limiter().action()
        };
        self.setting(
            ui,
            "防削波软限幅",
            hint,
            Widget::Check(self.fx.limiter, action),
            separator,
        );
    }

    fn leveling(&mut self, ui: &mut Ui<'_>, separator: bool) {
        let action = if self.disabled() {
            Action::None
        } else {
            self.fx.toggle_leveling().action()
        };
        let (title, hint) = if self.live {
            ("智能音量均衡", "平滑不同视频间的音量落差")
        } else {
            ("启用时默认开启音量均衡", "开启插件时自动平滑不同视频响度。")
        };
        self.setting(
            ui,
            title,
            hint,
            Widget::Check(self.fx.leveling, action),
            separator,
        );
    }

    fn reset(&mut self, ui: &mut Ui<'_>) {
        let eq = self.fx.kind == Equalizer;
        let text = if !self.live {
            "恢复默认参数"
        } else if eq {
            "重置为原声"
        } else {
            "恢复默认"
        };
        let solid = !self.live || eq;
        let h = if eq {
            self.control
        } else if self.compact {
            44.0
        } else {
            40.0
        };
        let w = intrinsic(ui, text, 12.8, 500) + 34.0;
        self.y += match self.fx.kind {
            Equalizer if self.live => 16.0,
            Equalizer => 24.0,
            Pitch => rem(1.15),
            _ => rem(1.05),
        };
        let r = area(self.x + self.w - w, self.y, w, h);
        let alpha = if self.disabled() { 0.42 } else { 1.0 };
        if solid {
            fill(
                ui,
                r,
                h * 0.5,
                opacity(ui.p.soft, alpha),
                Some(opacity(ui.p.line, alpha)),
            );
        }
        line(
            ui,
            text,
            r,
            12.8,
            500,
            opacity(ui.p.ink, alpha),
            TextAlign::Center,
        );
        if !self.disabled() {
            let reset = if self.live {
                self.fx.live_reset()
            } else {
                Effect::defaults(self.fx.kind)
            };
            hit(ui, r, reset.action());
        }
        self.y += h;
    }

    fn preferences(&mut self, ui: &mut Ui<'_>) {
        let fx = self.fx;
        let (title, hint, limiter) = match fx.kind {
            Equalizer => ("默认预设", "", "大幅增益时自动柔化峰值，避免破音。"),
            Dynamics => (
                "默认声学预设",
                "在播放器开启深夜动态与耳机声场时的默认预设。",
                "动态增益补足后自动柔化峰值，防止破音。",
            ),
            Reverb => (
                "默认声场预设",
                "在播放器开启空间混响时的默认声场。",
                "混响叠加后自动柔化峰值，避免破音。",
            ),
            Pitch => ("默认目标响度", "", "自动限制峰值不超过 -1 dBFS，防止破音。"),
        };
        let options = if fx.kind == Pitch {
            LOUDNESS
                .iter()
                .map(|&(target, text)| {
                    Button::new(text, fx.adjust(2, target as f64, false).action())
                        .active(fx.values[2] == target as f64)
                })
                .collect()
        } else {
            let current = fx.detected();
            let active = current.unwrap_or_else(|| fx.kind.default_index());
            let custom = fx.kind == Equalizer && current.is_none();
            let mut items: Vec<_> = fx
                .kind
                .presets()
                .iter()
                .enumerate()
                .map(|(i, (_, label, _))| {
                    Button::new(*label, fx.preset(i).action()).active(!custom && active == i)
                })
                .collect();
            if custom {
                items.push(Button::new("自定义", Action::None).active(true));
            }
            items
        };
        self.setting(ui, title, hint, Widget::Select(options), false);
        if fx.kind == Pitch {
            self.leveling(ui, true);
        }
        self.limiter(ui, limiter, true);
        self.reset(ui);
    }

    // The original range input is 32dp high inside each larger m-slider.
    // The gradient runs edge to edge. The 12.8dp thumb stays inside the track.
    fn slider(&self, ui: &mut Ui<'_>, r: Rect, index: usize, alpha: f32) {
        let fx = self.fx;
        let spec = fx.kind.ranges()[index];
        let progress =
            ((fx.values[index] - spec.min) / (spec.max - spec.min)).clamp(0.0, 1.0) as f32;
        let alpha = if self.disabled() { alpha * 0.45 } else { alpha };
        let w = r.width();
        let y = r.top + 16.0;
        let x = r.left;
        let split = w * progress;
        let ink = opacity(ui.p.cta, alpha);
        let empty = opacity(ui.p.strong, alpha);
        ui.paint(x, y - 2.0, w, 4.0, |c| {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            for (start, end, color) in [(0.0, split, ink), (split, w, empty)] {
                if start >= end {
                    continue;
                }
                c.save();
                c.clip_rect(area(start, 0.0, end - start, 4.0), None, false);
                c.draw_round_rect(area(0.0, 0.0, w, 4.0), 2.0, 2.0, paint.set_color(color));
                c.restore();
            }
        });
        let left = x + (w - 12.8).max(0.0) * progress;
        ui.paint(left - 5.0, y - 11.4, 22.8, 23.8, |c| {
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_color(opacity(Color::BLACK, alpha * 0.35))
                .set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 1.5, true));
            c.draw_circle((11.4, 12.4), 6.4, &paint);
        });
        ui.rect(left, y - 6.4, 12.8, 12.8, 6.4, ink);
        if !self.disabled() {
            ui.slider(x, r.top, w, r.height(), move |position| {
                let fraction = (position * w - 6.4) / (w - 12.8).max(1.0);
                fx.slide(index, fraction).action()
            });
        }
    }

    fn equalizer(&mut self, ui: &mut Ui<'_>) {
        let x = self.x;
        let w = self.w;
        let fx = self.fx;
        let active = fx.detected();
        let disabled = self.disabled();
        self.y += 24.0;
        let header_h = if active.is_none() {
            rem(1.08) + 2.0 * (1.0 + rem(0.1))
        } else {
            rem(1.23)
        };
        line(
            ui,
            "声音预设",
            area(x, self.y, w, header_h),
            13.12,
            400,
            ui.p.ink,
            TextAlign::Left,
        );
        if active.is_none() {
            let bw = 3.0 * 11.52 + 2.0 * (1.0 + rem(0.45));
            let r = area(x + w - bw, self.y, bw, header_h);
            fill(ui, r, 10.0, ui.p.soft, Some(ui.p.line));
            line(ui, "自定义", r, 11.52, 450, ui.p.muted, TextAlign::Center);
        }
        self.y += header_h + rem(0.65);
        let gap = rem(0.2);
        let pad = gap + 1.0;
        let inside = w - 2.0 * pad;
        let columns = (((inside + gap) / (rem(4.2) + gap)).floor() as usize).clamp(1, EQ.len());
        let rows = EQ.len().div_ceil(columns);
        let h = pad * 2.0 + rows as f32 * (36.0 + gap) - gap;
        let alpha = if disabled { 0.45 } else { 1.0 };
        fill(
            ui,
            area(x, self.y, w, h),
            h * 0.5,
            opacity(ui.p.soft, alpha),
            Some(opacity(ui.p.line, alpha)),
        );
        for (line_no, items) in EQ.chunks(columns).enumerate() {
            let cw = (inside + gap) / items.len() as f32 - gap;
            for (col, (_, label, _)) in items.iter().enumerate() {
                let index = line_no * columns + col;
                let r = area(
                    x + pad + col as f32 * (cw + gap),
                    self.y + pad + line_no as f32 * (36.0 + gap),
                    cw,
                    36.0,
                );
                let on = active == Some(index);
                if on {
                    shadow(ui, r, 18.0, false);
                    fill(
                        ui,
                        r,
                        18.0,
                        opacity(elevated(ui), alpha),
                        Some(if ui.p.dark { ui.p.strong } else { ui.p.line }),
                    );
                }
                let ink = if on { ui.p.ink } else { ui.p.muted };
                line(
                    ui,
                    label,
                    r,
                    12.48,
                    if on { 600 } else { 500 },
                    opacity(ink, alpha),
                    TextAlign::Center,
                );
                if !disabled {
                    hit(ui, r, fx.preset(index).action());
                }
            }
        }
        self.y += h;
        for i in [10, 11] {
            self.y += rem(1.35);
            let header = area(x, self.y, w, rem(1.26));
            line(
                ui,
                EQ_RANGES[i].title,
                header,
                13.44,
                400,
                ui.p.ink,
                TextAlign::Left,
            );
            line(
                ui,
                &format!("{:.0}%", fx.values[i].round()),
                header,
                12.8,
                400,
                ui.p.muted,
                TextAlign::Right,
            );
            self.y += header.height() + rem(0.55);
            self.slider(ui, area(x, self.y, w, 32.0), i, 1.0);
            self.y += 32.0;
        }
        self.y += 24.0;
        divider(ui, x, self.y, w);
        self.y += 9.0;
        let open = ui.route.params["bandsOpen"].as_bool().unwrap_or(true);
        let r = area(x, self.y, w, 44.0);
        line(
            ui,
            "10 段均衡微调",
            r,
            BODY,
            500,
            ui.p.secondary,
            TextAlign::Left,
        );
        line(
            ui,
            if open { "−" } else { "+" },
            r,
            16.0,
            500,
            ui.p.muted,
            TextAlign::Right,
        );
        hit(ui, r, params(json!({"bandsOpen":!open})));
        self.y += 44.0;
        if !open {
            return;
        }
        self.y += 8.0;
        for (i, &name) in FREQUENCIES.iter().enumerate() {
            let h = rem(2.6);
            let row = area(x, self.y, w, h);
            let level = fx.values[i];
            let output = if level.abs() < 0.05 {
                "0.0 dB".to_owned()
            } else {
                format!("{level:+.1} dB")
            };
            line(ui, name, row, 12.48, 400, ui.p.muted, TextAlign::Left);
            line(ui, &output, row, 12.48, 400, ui.p.ink, TextAlign::Right);
            let left = x + rem(3.1) + rem(0.65);
            let end = x + w - rem(3.75) - rem(0.65);
            self.slider(
                ui,
                area(left, row.center_y() - 16.0, end - left, 32.0),
                i,
                1.0,
            );
            self.y += h;
            if i + 1 < FREQUENCIES.len() {
                divider(ui, x, self.y - 1.0, w);
            }
        }
        self.reset(ui);
        self.y += 12.0;
    }

    fn preset_tabs(&mut self, ui: &mut Ui<'_>) {
        let fx = self.fx;
        let reverb = fx.kind == Reverb;
        let compact = self.compact;
        let alpha = if self.disabled() { 0.45 } else { 1.0 };
        let active = fx.detected();
        self.y += rem(0.9);
        let header = area(self.x, self.y, self.w, rem(1.26));
        line(
            ui,
            if reverb {
                "空间预设"
            } else {
                "声学预设"
            },
            header,
            13.44,
            400,
            opacity(ui.p.ink, alpha),
            TextAlign::Left,
        );
        if active.is_none() {
            styled_line(
                ui,
                "自定义",
                header,
                11.52,
                450,
                opacity(ui.p.muted, alpha),
                TextAlign::Right,
                TextRole::Tracked,
            );
        }
        self.y += header.height() + rem(0.2);
        let gap = match (reverb, compact) {
            (true, true) => rem(0.45),
            (false, true) => rem(0.6),
            (true, false) => rem(0.9),
            (false, false) => rem(0.95),
        };
        let size = if compact { 12.48 } else { 13.12 };
        let h = if compact { 44.0 } else { 40.0 };
        let presets = fx.kind.presets();
        let widths: Vec<_> = presets
            .iter()
            .enumerate()
            .map(|(i, (_, label, _))| {
                intrinsic(ui, label, size, if Some(i) == active { 600 } else { 450 })
            })
            .collect();
        let gap = if compact {
            gap.max((self.w - widths.iter().sum::<f32>()) / (presets.len() - 1) as f32)
        } else {
            gap
        };
        let enabled = !self.disabled();
        let id = if reverb {
            "reverb.presets"
        } else {
            "dynamics.presets"
        };
        let width = self.w;
        ui.hscroll(id, self.x, self.y, width, h, move |ui| {
            let mut left = 0.0;
            for (i, (_, label, _)) in presets.iter().enumerate() {
                let on = active == Some(i);
                let r = area(left, 0.0, widths[i], h);
                let color = if on { ui.p.ink } else { ui.p.muted };
                line(
                    ui,
                    label,
                    r,
                    size,
                    if on { 600 } else { 450 },
                    opacity(color, alpha * alpha),
                    TextAlign::Center,
                );
                if on {
                    ui.rect(left, h - 1.5, r.width(), 1.5, 0.0, opacity(ui.p.ink, alpha));
                }
                if enabled {
                    hit(ui, r, fx.preset(i).action());
                }
                left += r.width() + gap;
            }
            (left - gap).max(width)
        });
        self.y += h;
        divider(ui, self.x, self.y, self.w);
        self.y += 1.0;
    }

    fn acoustics(&mut self, ui: &mut Ui<'_>) {
        self.preset_tabs(ui);
        let fx = self.fx;
        let reverb = fx.kind == Reverb;
        let disabled = self.disabled();
        let bypass = fx.detected() == Some(0) || (reverb && fx.values[0] <= 0.0);
        let alpha = if disabled {
            0.45
        } else if bypass {
            0.68
        } else {
            1.0
        };
        let reset_h = if reverb {
            self.control
        } else if self.compact {
            44.0
        } else {
            40.0
        };
        let slider_h = if self.compact { 44.0 } else { 40.0 };
        let base = fx.kind.presets()[fx.baseline].2;
        self.y += rem(0.65);
        for (index, range) in fx.kind.ranges().iter().enumerate() {
            if index > 0 {
                self.y += rem(0.55);
            }
            let value = fx.values[index];
            let neutral = (value - base[index]).abs() < 1e-6;
            let text = match range.name {
                "roomSize" | "damping" => format!("{:.0}%", value * 100.0),
                "preDelayMs" => format!("{value:.0} ms"),
                _ => format!("{value:.0}%"),
            };
            let header = area(self.x, self.y, self.w, reset_h);
            line(
                ui,
                range.title,
                header,
                13.44,
                400,
                opacity(ui.p.ink, alpha),
                TextAlign::Left,
            );
            // The panel template's .value-reset is overridden by the injected
            // .ui-button in reverb. Dynamics scopes it to .slider-header.
            let width = if reverb {
                (intrinsic(ui, &text, BODY, 500) + 34.0).max(56.0)
            } else {
                56.0
            };
            let reset = area(header.right - width, header.top, width, reset_h);
            let a = if disabled { alpha * 0.45 } else { alpha };
            let ink = opacity(if neutral { ui.p.muted } else { ui.p.ink }, a);
            if reverb {
                fill(
                    ui,
                    reset,
                    reset_h * 0.5,
                    opacity(ui.p.soft, a),
                    Some(opacity(ui.p.line, a)),
                );
                line(
                    ui,
                    &text,
                    reset,
                    BODY,
                    if neutral { 450 } else { 500 },
                    ink,
                    TextAlign::Center,
                );
            } else {
                line(
                    ui,
                    &text,
                    area(reset.left, reset.top, width - rem(0.35), reset_h),
                    12.8,
                    if neutral { 450 } else { 550 },
                    ink,
                    TextAlign::Right,
                );
            }
            if !disabled && !neutral {
                hit(ui, reset, fx.adjust(index, base[index], false).action());
            }
            self.y += reset_h + rem(0.1);
            self.slider(ui, area(self.x, self.y, self.w, slider_h), index, alpha);
            self.y += slider_h;
        }
        self.y += 12.0;
        divider(ui, self.x, self.y, self.w);
        self.y += 1.0;
        self.limiter(ui, "", false);
        self.reset(ui);
    }

    fn pitch(&mut self, ui: &mut Ui<'_>) {
        let fx = self.fx;
        let alpha = if self.disabled() { 0.45 } else { 1.0 };
        let x = self.x;
        let w = self.w;
        let h = self.control;
        let slider_h = if self.compact { 44.0 } else { 40.0 };
        for (index, r) in PITCH_RANGES[..2].iter().enumerate() {
            let value = fx.values[index] as i32;
            self.y += 16.0;
            let header = area(x, self.y, w, h);
            line(
                ui,
                r.title,
                header,
                13.44,
                400,
                opacity(ui.p.ink, alpha),
                TextAlign::Left,
            );
            let mut right = header.right;
            let mut control =
                |ui: &mut Ui<'_>, text: &str, width: f32, next: i32, neutral: bool| {
                    let bw = width.max(intrinsic(ui, text, BODY, 500) + 34.0);
                    let rect = area(right - bw, header.top, bw, h);
                    let disabled = self.disabled() || next < r.min as i32 || next > r.max as i32;
                    let a = if disabled { alpha * 0.42 } else { alpha };
                    fill(
                        ui,
                        rect,
                        h * 0.5,
                        opacity(ui.p.soft, a),
                        Some(opacity(ui.p.line, a)),
                    );
                    line(
                        ui,
                        text,
                        rect,
                        BODY,
                        if neutral { 450 } else { 500 },
                        opacity(if neutral { ui.p.muted } else { ui.p.ink }, a),
                        TextAlign::Center,
                    );
                    if !disabled && next != value {
                        hit(ui, rect, fx.adjust(index, next as f64, false).action());
                    }
                    right -= bw + rem(0.2);
                };
            if index == 0 {
                let label = if value == 0 {
                    "原调".to_owned()
                } else {
                    format!("{value:+} 半音")
                };
                let bw = if self.compact { 44.0 } else { 40.0 };
                control(ui, "+", bw, value + 1, false);
                control(ui, &label, 76.0, 0, value == 0);
                control(ui, "−", bw, value - 1, false);
            } else {
                let label = if value == 0 {
                    "0¢".to_owned()
                } else {
                    format!("{value:+}¢")
                };
                control(ui, &label, 48.0, 0, value == 0);
            }
            self.y += h + rem(0.35);
            self.slider(ui, area(x, self.y, w, slider_h), index, alpha);
            self.y += slider_h;
            if index == 0 {
                self.y += rem(0.35) - 4.0;
                let scale = area(x, self.y, w, rem(1.02));
                for (label, align) in [
                    ("-12", TextAlign::Left),
                    ("原调", TextAlign::Center),
                    ("+12", TextAlign::Right),
                ] {
                    line(
                        ui,
                        label,
                        scale,
                        10.88,
                        400,
                        opacity(ui.p.muted, alpha),
                        align,
                    );
                }
                self.y += scale.height();
            }
            self.y += rem(0.85);
            divider(ui, x, self.y, w);
            self.y += 1.0;
        }
        self.leveling(ui, false);
        self.limiter(ui, "高电平瞬间自动柔化峰值，避免破音", true);
        self.reset(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(fx: Effect) -> Value {
        let Action::Run("ui.effect", payload) = fx.action() else {
            panic!("effect action required");
        };
        payload
    }

    #[test]
    fn defaults_follow_the_four_dsp_slot_contracts() {
        for (kind, node, expected) in [
            (
                Equalizer,
                "eq",
                json!({"0":0,"1":0,"2":0,"3":0,"4":0,"5":0,"6":0,"7":0,"8":0,"9":0,"10":0,"11":100,"12":1,"13":1}),
            ),
            (
                Dynamics,
                "dynamics",
                json!({"0":1,"1":70,"2":35,"3":20,"4":1,"5":1}),
            ),
            (
                Reverb,
                "reverb",
                json!({"0":1,"1":18,"2":0.42,"3":0.62,"4":8,"5":85,"6":1,"7":1}),
            ),
            (
                Pitch,
                "pitch",
                json!({"0":0,"1":0,"2":0,"3":-16,"4":1,"5":1}),
            ),
        ] {
            let fx = Effect::defaults(kind);
            let data = payload(fx);
            assert_eq!(Kind::from_id(s(&data["pluginId"])), Some(kind));
            assert_eq!(data["nodeId"], node);
            assert_eq!(data["parameters"], expected);
            assert_eq!(
                payload(Effect::read(kind, &Value::Null, &expected, "")),
                data
            );
            assert_eq!(
                fx.remove(),
                Action::Run("ui.effectRemove", json!({"pluginId":data["pluginId"]}))
            );
        }
        assert_eq!(Kind::from_id("org.miaobb.pitch.extra"), None);
    }

    #[test]
    fn preset_and_curve_round_trips_retain_the_limiter() {
        for kind in [Equalizer, Dynamics, Reverb] {
            for (index, &(name, _, _)) in kind.presets().iter().enumerate() {
                let fx = Effect::defaults(kind).toggle_limiter().preset(index);
                let data = payload(fx);
                let config = &data["configuration"];
                assert_eq!(config["preset"], name);
                assert_eq!(config["limiter"], false);
                let by_name = json!({"preset":name,"limiter":false});
                assert_eq!(
                    payload(Effect::read(kind, &by_name, &Value::Null, "")),
                    data
                );
                assert_eq!(payload(Effect::read(kind, config, &Value::Null, "")), data);
                assert_eq!(
                    payload(Effect::read(kind, &Value::Null, &data["parameters"], "")),
                    data
                );
                if kind != Equalizer {
                    assert_eq!(
                        data["parameters"][(kind.limiter_slot() + 1).to_string()],
                        index
                    );
                }
            }
        }
    }

    #[test]
    fn explicit_eq_bands_patch_flat_and_live_slots_override_saved_values() {
        let stored = json!({"preset":"rock","bands":[1, -99],"limiter":false});
        let live = json!({"0":4.5,"11":204,"13":1});
        let fx = Effect::read(Equalizer, &stored, &live, "");
        let data = payload(fx);
        assert_eq!(
            data["configuration"],
            json!({
                "preset":"custom","bands":[4.5,-12,0,0,0,0,0,0,0,0],"limiter":true,"bassBoost":0,"stereoWidth":200
            })
        );
        assert_eq!(
            payload(fx.toggle_limiter().live_reset()),
            payload(Effect::defaults(Equalizer).toggle_limiter())
        );
    }

    #[test]
    fn acoustic_edits_keep_last_preset_for_individual_reset() {
        let fx = Effect::read(
            Dynamics,
            &json!({"preset":"headphone","clarity":17}),
            &Value::Null,
            "headphone",
        );
        assert_eq!(fx.values[..3], [20., 80., 17.]);
        assert_eq!(fx.baseline, 2);
        assert_eq!(payload(fx)["parameters"]["5"], 4);
        assert_eq!(
            fx.adjust(2, DYNAMICS[fx.baseline].2[2], false).detected(),
            Some(2)
        );
        let off = Effect::defaults(Reverb).preset(0);
        assert_eq!(off.adjust(1, 0.42, false).values[0], 0.);
        let manual = off.slide(1, 0.5);
        assert_eq!(manual.values[..2], [18., 0.56]);
        assert_eq!(payload(manual)["parameters"]["7"], 5);
        assert_eq!(
            payload(manual.toggle_limiter().live_reset()),
            payload(Effect::defaults(Reverb))
        );
    }

    #[test]
    fn sparse_scene_presets_override_preferences_without_mutating_them() {
        let eq = Effect::defaults(Equalizer).preset(1).toggle_limiter();
        let live = eq.apply(&json!({"preset":"edm"}), &Value::Null, "");
        assert_eq!(eq.detected(), Some(1));
        assert_eq!(live.detected(), Some(6));
        assert!(!live.limiter);
        let reverb = Effect::defaults(Reverb);
        let hall = reverb.apply(&Value::Null, &json!({"7":3}), "");
        assert_eq!(hall.detected(), Some(3));
        assert_eq!(hall.values[0], 42.);
        let edited = reverb.apply(&Value::Null, &json!({"7":3,"1":28}), "");
        assert_eq!(edited.baseline, 3);
        assert_eq!(edited.detected(), None);
        assert_eq!(edited.values[..2], [28., 0.82]);
    }

    #[test]
    fn pitch_uses_js_rounding_and_reset_keeps_loudness_target() {
        let fx = Effect::read(
            Pitch,
            &json!({"semitones":-1.5,"cents":-7.5,"targetLufs":-18}),
            &Value::Null,
            "",
        );
        let fx = fx.toggle_leveling().toggle_limiter();
        assert_eq!(
            payload(fx)["parameters"],
            json!({"0":-1,"1":-5,"2":1,"3":-18,"4":1,"5":0})
        );
        assert_eq!(
            payload(fx.live_reset())["configuration"],
            json!({"semitones":0,"cents":0,"leveling":false,"targetLufs":-18,"limiter":true})
        );
    }

    #[test]
    fn slider_clamps_to_range_and_quantizes_from_its_start() {
        for kind in [Equalizer, Dynamics, Reverb, Pitch] {
            let fx = Effect::defaults(kind);
            for (i, r) in kind.ranges().iter().enumerate() {
                assert_eq!(fx.slide(i, -0.1).values[i], r.min);
                assert_eq!(fx.slide(i, 1.1).values[i], r.max);
                assert_eq!(fx.slide(i, f32::NAN).values, fx.values);
                for n in 0..=100 {
                    let step = (fx.slide(i, n as f32 / 100.).values[i] - r.min) / r.step;
                    assert!((step - step.round()).abs() < 1e-6);
                }
            }
        }
    }
}
