//! Translate the built-in audio scene contracts into native libavfilter
//! graphs. These are native equivalents of the four Web Audio effects.
//! Only finite, bounded numbers reach the graph, never plugin-supplied text.

use miaobb_native_core::infrastructure::storage::sqlite::MAX_AUDIO_SCENE_NODES;
use serde_json::Value;
use std::f64::consts::FRAC_PI_2;

struct Params<'a> {
    config: &'a Value,
    slots: &'a Value,
}

impl Params<'_> {
    fn slot(&self, index: usize) -> Option<f64> {
        self.slots
            .get(index.to_string())
            .or_else(|| self.slots.get(index))
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
    }

    fn number(&self, slot: usize, key: &str, default: f64, min: f64, max: f64) -> f64 {
        self.slot(slot)
            .or_else(|| self.config[key].as_f64())
            .unwrap_or(default)
            .clamp(min, max)
    }

    fn flag(&self, slot: usize, key: &str, default: bool) -> bool {
        self.slot(slot)
            .map(|v| v >= 0.5)
            .or_else(|| self.config[key].as_bool())
            .unwrap_or(default)
    }

    fn preset(&self, slot: usize, names: &[&str], default: usize) -> usize {
        self.slot(slot)
            .filter(|v| *v >= 0. && *v < names.len() as f64)
            .map(|v| v as usize)
            .or_else(|| names.iter().position(|name| self.config["preset"] == *name))
            .unwrap_or(default)
    }
}

fn stage(node: &Value) -> Result<u16, String> {
    match (node["pluginId"].as_str(), node["nodeId"].as_str()) {
        (Some("org.miaobb.pitch"), Some("pitch")) => Ok(250),
        (Some("org.miaobb.equalizer"), Some("eq")) => Ok(300),
        (Some("org.miaobb.dynamics"), Some("dynamics")) => Ok(325),
        (Some("org.miaobb.reverb"), Some("reverb")) => Ok(350),
        (Some("org.miaobb.separation"), _) => {
            Err("当前播放器尚不支持模型人声分离，请移除此节点".into())
        }
        _ => Err("音频场景包含暂不支持的插件节点".into()),
    }
}

pub(super) fn compile(nodes: Vec<Value>) -> Result<(Vec<Value>, String), String> {
    if nodes.len() > MAX_AUDIO_SCENE_NODES {
        return Err(format!("音频场景最多可包含 {MAX_AUDIO_SCENE_NODES} 个节点"));
    }
    let mut ordered = nodes
        .into_iter()
        .map(|node| Ok((stage(&node)?, node)))
        .collect::<Result<Vec<_>, String>>()?;
    // Plugin-declared stages are mandatory. Stable sorting retains the user's
    // order among instances at the same stage, just like the web planner.
    ordered.sort_by_key(|entry| entry.0);
    let mut graph = Vec::new();
    for (index, (stage, node)) in ordered.iter().enumerate() {
        let p = Params {
            config: &node["configuration"],
            slots: &node["parameters"],
        };
        let (gate, limiter) = match stage {
            250 => (4, 5),
            300 => (12, 13),
            325 => (0, 4),
            _ => (0, 6),
        };
        if !p.flag(gate, "enabled", true) {
            continue;
        }
        let before = graph.len();
        match stage {
            250 => pitch(&p, &mut graph),
            300 => equalizer(&p, &mut graph),
            325 => dynamics(&p, &mut graph),
            _ => reverb(&p, &mut graph, index),
        }
        if graph.len() != before && p.flag(limiter, "limiter", true) {
            // No automatic makeup. Compensate lookahead to preserve A/V sync.
            graph.push("alimiter=limit=0.89125094:level=0:latency=1".into());
        }
    }
    let graph = if graph.is_empty() {
        String::new()
    } else {
        format!("lavfi=[{}]", graph.join(","))
    };
    Ok((ordered.into_iter().map(|(_, node)| node).collect(), graph))
}

fn linear(db: f64) -> f64 {
    10f64.powf(db / 20.)
}

fn pitch(p: &Params, graph: &mut Vec<String>) {
    let semitones = p.number(0, "semitones", 0., -12., 12.).round();
    let cents = (p.number(1, "cents", 0., -50., 50.) / 5.).round() * 5.;
    let shift = semitones + cents / 100.;
    if shift != 0. {
        let ratio = 2f64.powf(shift / 12.);
        graph.push(format!(
            "rubberband=pitch={ratio:.8}:pitchq=quality:channels=together"
        ));
    }
    if p.flag(2, "leveling", false) {
        let rms = linear(p.number(3, "targetLufs", -16., -20., -12.));
        graph.push(format!("dynaudnorm=f=60:g=5:p=0.96:m=5:r={rms:.6}:t=0.004"));
    }
}

fn equalizer(p: &Params, graph: &mut Vec<String>) {
    // Curves and slot order from plugins/equalizer/web/dsp.js.
    const HZ: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
    let (gains, bass, width) = match p.config["preset"].as_str() {
        Some("vocal") => ([-2., -1.5, -1., 0.5, 2., 3.5, 4., 3., 1.5, 0.5], 0., 100.),
        Some("live") => ([2.5, 2., 1., 0., -0.5, 0.5, 2., 3., 3.5, 2.5], 15., 130.),
        Some("pop") => ([1.5, 2.5, 2., 0.5, -0.5, 0.5, 2., 3., 2.5, 1.5], 15., 110.),
        Some("rock") => (
            [3.5, 3., 1.5, -1., -1.5, 0.5, 2.5, 3.5, 3.5, 2.5],
            20.,
            115.,
        ),
        Some("bass") => ([6., 5.5, 4., 2., 0., -0.5, 0., 0.5, 1., 0.5], 55., 100.),
        Some("edm") => (
            [5., 4.5, 2.5, -0.5, -2., -0.5, 1.5, 3.5, 4.5, 4.],
            40.,
            125.,
        ),
        _ => ([0.; 10], 0., 100.),
    };
    for (i, hz) in HZ.into_iter().enumerate() {
        let gain = p
            .slot(i)
            .or_else(|| p.config["bands"][i].as_f64())
            .unwrap_or(gains[i])
            .clamp(-12., 12.);
        if gain.abs() >= 0.0001 {
            graph.push(format!("equalizer=f={hz}:t=q:w=1.4:g={gain:.4}"));
        }
    }
    let bass_db = p.number(10, "bassBoost", bass, 0., 100.) * 0.09;
    if bass_db > 0. {
        graph.push(format!("bass=f=85:t=s:w=1:g={bass_db:.4}"));
    }
    let width = p.number(11, "stereoWidth", width, 0., 200.) / 100.;
    if width != 1. {
        graph.push(format!("extrastereo=m={width:.4}:c=0"));
    }
}

fn dynamics(p: &Params, graph: &mut Vec<String>) {
    let preset = p.preset(5, &["bypass", "night", "headphone", "clarity"], 1);
    let (compression, feed, clarity) = [
        (0., 0., 0.),
        (70., 35., 20.),
        (20., 80., 10.),
        (45., 20., 75.),
    ][preset];
    let c = p.number(1, "compression", compression, 0., 100.) / 100.;
    if c > 0. {
        let threshold_db = -10. - 18. * c;
        let threshold = linear(threshold_db);
        let ratio = 1. + 4.5 * c;
        let makeup = linear((-threshold_db * (1. - 1. / ratio) * 0.42).min(10.));
        graph.push(format!("acompressor=threshold={threshold:.6}:ratio={ratio:.4}:attack=8:release=180:knee=2:makeup={makeup:.6}"));
    }
    let feed = p.number(2, "crossfeed", feed, 0., 100.) / 100.;
    if feed > 0. {
        graph.push(format!("crossfeed=strength={feed:.4}:level_in=1"));
    }
    let gain = p.number(
        3,
        "vocalClarity",
        p.config["clarity"].as_f64().unwrap_or(clarity),
        0.,
        100.,
    ) * 0.04;
    if gain > 0. {
        graph.push(format!("equalizer=f=3000:t=q:w=0.9:g={gain:.4}"));
    }
}

fn reverb(p: &Params, graph: &mut Vec<String>, n: usize) {
    let preset = p.preset(7, &["bypass", "studio", "livehouse", "hall", "ktv"], 1);
    let (wet, room, damping, delay, width) = [
        (0., 0.5, 0.5, 0., 85.),
        (18., 0.42, 0.62, 8., 85.),
        (30., 0.64, 0.45, 18., 85.),
        (42., 0.82, 0.35, 32., 95.),
        (36., 0.72, 0.48, 24., 85.),
    ][preset];
    let mix = p.number(1, "wet", wet, 0., 80.) * FRAC_PI_2 / 100.;
    if mix == 0. {
        return;
    }
    let decay = 0.16 + 2.5 * p.number(2, "roomSize", room, 0.2, 0.92).powi(2);
    let cutoff = 16000. - 14200. * p.number(3, "damping", damping, 0.1, 0.85);
    let delay = p.number(4, "preDelayMs", delay, 0., 60.).round();
    let width = p.number(5, "width", width, 0., 100.) / 100.;
    let dry = mix.cos();
    let wet = mix.sin() * 0.5;
    // Independently seeded, damped, exponentially decaying stereo impulse
    // responses feed only the convolution input. Silence stays silent. Width
    // and pre-delay affect only the wet branch, never the original signal.
    graph.push(format!(
        "aresample=48000,aformat=channel_layouts=stereo,asplit[d{n}][x{n}];\
         anoisesrc=r=48000:d={decay:.4}:seed=1589[l{n}];\
         anoisesrc=r=48000:d={decay:.4}:seed=5023[r{n}];\
         [l{n}][r{n}]join=inputs=2:channel_layout=stereo,lowpass=f={cutoff:.1},\
         afade=t=out:d={decay:.4}:curve=exp,adelay={delay}:all=1[ir{n}];\
         [x{n}][ir{n}]afir=gtype=gn:minp=512:maxp=4096,extrastereo=m={width:.4}:c=0[w{n}];\
         [d{n}][w{n}]amix=inputs=2:duration=first:weights='{dry:.6} {wet:.6}':normalize=0"
    ));
}
