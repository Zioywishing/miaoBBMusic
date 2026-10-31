//! Real dynamic loading and shared-buffer processing. Not an app playback E2E substitute.
use miaobb_media_core::playback::{Coverage, Session, State, Stream, Watermarks};
use miaobb_plugin_contracts::AudioFormat;
use miaobb_plugin_host::StreamingPlugin;
use std::{path::Path, time::Instant};

fn load(path: &str) -> StreamingPlugin {
    StreamingPlugin::load(
        Path::new(path),
        AudioFormat {
            sample_rate: 48_000,
            channels: 2,
            max_frames: 256,
        },
    )
    .unwrap()
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(
        args.len(),
        3,
        "usage: streaming_probe GAIN_LIBRARY CLIP_LIBRARY"
    );
    let mut gain = load(&args[1]);
    let mut clip = load(&args[2]);
    assert_eq!(gain.id(), "org.miaobb.examples.gain");
    assert_eq!(clip.id(), "org.miaobb.examples.clip");
    gain.set_parameter(0, 2.0).unwrap();
    clip.set_parameter(0, 0.5).unwrap();
    let mut s = Session::new(
        true,
        true,
        Watermarks {
            startup_us: 20_000,
            seek_us: 10_000,
            recovery_us: 30_000,
        },
    )
    .unwrap();
    let e = s.open(true).unwrap();
    s.device_ready(true);
    gain.reset(e).unwrap();
    clip.reset(e).unwrap();
    let mut input = vec![0.4_f32; 512];
    let buffer = input.as_ptr();
    gain.process(&mut input, e, 0).unwrap();
    clip.process(&mut input, e, 0).unwrap();
    assert_eq!(buffer, input.as_ptr());
    assert!(input.iter().all(|&x| x == 0.5));
    input.fill(0.4);
    clip.process(&mut input, e, 0).unwrap();
    gain.process(&mut input, e, 0).unwrap();
    assert!(input.iter().all(|&x| x == 0.8)); // order really changes output
    assert!(gain.set_parameter(0, f64::NAN).is_err());
    assert!(gain.process(&mut [0.0; 3], e, 0).is_err());
    assert!(gain.process(&mut input, e + 1, 0).is_err());

    s.supply(
        e,
        Stream::Audio,
        Coverage {
            start_us: 0,
            end_us: 100_000,
        },
    )
    .unwrap();
    assert_eq!(s.state(), State::Preparing); // missing video cannot resume audio
    s.supply(
        e,
        Stream::Video,
        Coverage {
            start_us: 0,
            end_us: 20_000,
        },
    )
    .unwrap();
    assert_eq!(s.present(e, 40_000).unwrap(), 20_000);
    assert_eq!(s.state(), State::Buffering);
    assert_eq!(s.present(e, 40_000).unwrap(), 0);
    assert_eq!(s.position_us(), 20_000);
    s.pause();
    s.supply(
        e,
        Stream::Video,
        Coverage {
            start_us: 20_000,
            end_us: 100_000,
        },
    )
    .unwrap();
    assert_eq!(s.state(), State::Paused);
    s.play();
    let next = s.seek(500_000).unwrap();
    assert!(!s.fail(e));
    assert!(
        !s.supply(
            e,
            Stream::Video,
            Coverage {
                start_us: 0,
                end_us: 900_000
            }
        )
        .unwrap()
    );
    for kind in [Stream::Audio, Stream::Video] {
        s.supply(
            next,
            kind,
            Coverage {
                start_us: 500_000,
                end_us: 505_000,
            },
        )
        .unwrap();
    }
    s.finish(next, 505_000).unwrap();
    assert_eq!(s.present(next, 30_000).unwrap(), 5_000);
    assert_eq!(s.state(), State::Ended);

    gain.reset(next).unwrap();
    clip.reset(next).unwrap();
    let blocks = 100_000;
    input.fill(0.01);
    let start = Instant::now();
    for i in 0..blocks {
        gain.process(&mut input, next, i * 256).unwrap();
        clip.process(&mut input, next, i * 256).unwrap();
    }
    let elapsed = start.elapsed();
    println!(
        "{}",
        serde_json::json!({"status":"PASS","scope":"native streaming ABI + playback coordinator; no device output or app UI", "plugins":[gain.id(),clip.id()],
        "cases":["same-buffer chain","noncommutative order","invalid parameter","unaligned PCM","epoch reset","required video wait","shared buffering","silence freezes time","pause wins","seek ignores stale results","EOS tail drains"],
        "performance":{"blocks":blocks,"framesPerBlock":256,"channels":2,"elapsedNs":elapsed.as_nanos() as u64,"nsPerBlock":elapsed.as_nanos() as f64/blocks as f64},"bufferAddressUnchanged":input.as_ptr()==buffer})
    );
}
