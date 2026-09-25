use miaobb_native_core::infrastructure::fragmented_media::{
    FragmentManifest, FragmentedMedia, parse_fragment_time, parse_init,
};
use std::io::Write;
use std::process::Command;

fn encoder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/media-toolchain/linux/bin/ffmpeg")
}

#[test]
fn continuous_encoder_publishes_timed_immutable_fragments() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("track");
    let mut command = Command::new(encoder());
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "s16le",
        "-ar",
        "44100",
        "-ac",
        "2",
        "-i",
        "pipe:0",
        "-c:a",
        "aac",
        "-profile:a",
        "aac_low",
        "-movflags",
        "+empty_moov+default_base_moof",
        "-frag_duration",
        "2000000",
        "-flush_packets",
        "1",
        "-f",
        "mp4",
        "pipe:1",
    ]);
    let mut process = FragmentedMedia::spawn(command, &path).unwrap();
    // Real encoder, seven seconds of deterministic stereo PCM.
    let mut pcm = Vec::new();
    for i in 0..44100 * 7 {
        let v = ((i as f32 * 440. * std::f32::consts::TAU / 44100.).sin() * 5000.) as i16;
        pcm.extend_from_slice(&v.to_le_bytes());
        pcm.extend_from_slice(&v.to_le_bytes());
    }
    process.input.as_mut().unwrap().write_all(&pcm).unwrap();
    let result = process.finish().unwrap();
    assert!(result.finalized);
    assert!(result.fragments.len() >= 3);
    let init = result.init.unwrap();
    assert_eq!(init.timescale, 44100);
    assert_eq!(init.mime, "audio/mp4; codecs=\"mp4a.40.2\"");
    for pair in result.fragments.windows(2) {
        assert_eq!(
            pair[0].start_ticks + pair[0].duration_ticks as i64,
            pair[1].start_ticks
        );
    }
    let duration: u64 = result.fragments.iter().map(|f| f.duration_ticks).sum();
    assert!((duration as i64 - 44100 * 7).abs() <= 2048);
    let saved = FragmentManifest::read(&path).unwrap();
    assert!(saved.finalized);
    let data = std::fs::read(path.join("init.mp4")).unwrap();
    for i in 0..data.len() {
        let mut corrupt = data.clone();
        corrupt[i] ^= 0xff;
        let _ = parse_init(&corrupt);
    }
    for length in 0..data.len() {
        assert!(parse_init(&data[..length]).is_err());
    }
    let bytes = std::fs::read(path.join(&result.fragments[0].path)).unwrap();
    // A fragment parser operates on the complete moof, not the trailing mdat.
    let size = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    for length in 0..size {
        assert!(parse_fragment_time(&bytes[..length], init.default_duration).is_err());
    }
}

#[test]
fn failed_encoder_does_not_finalize_or_reuse_output_directory() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("track");
    let mut command = Command::new(encoder());
    command.arg("-invalid-option");
    assert!(
        FragmentedMedia::spawn(command, &path)
            .unwrap()
            .finish()
            .is_err()
    );
    assert!(!FragmentManifest::read(&path).unwrap().finalized);
    assert!(FragmentedMedia::spawn(Command::new(encoder()), &path).is_err());
}

#[test]
fn malformed_nested_boxes_never_panic() {
    fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        bytes.extend(kind);
        bytes.extend(body);
        bytes
    }
    let init = atom(b"moov", &atom(b"trak", &atom(b"mdia", &atom(b"mdhd", &[]))));
    assert!(parse_init(&init).is_err());
    let mut tfhd = vec![0; 12];
    tfhd[7] = 1;
    let mut children = atom(b"tfhd", &tfhd);
    children.extend(atom(b"tfdt", &[]));
    let fragment = atom(b"moof", &atom(b"traf", &children));
    assert!(parse_fragment_time(&fragment, 1024).is_err());
}

#[test]
fn lossless_fragments_preserve_every_pcm_frame_and_reject_bad_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("flac");
    let mut command = Command::new(encoder());
    command.args([
        "-v",
        "error",
        "-f",
        "s16le",
        "-ar",
        "44100",
        "-ac",
        "2",
        "-i",
        "pipe:0",
        "-c:a",
        "flac",
        "-strict",
        "-2",
        "-movflags",
        "+empty_moov+default_base_moof",
        "-frag_duration",
        "2000000",
        "-f",
        "mp4",
        "pipe:1",
    ]);
    let mut process = FragmentedMedia::spawn_aligned(command, &path, 0).unwrap();
    // Non-block-aligned length exercises the final partial FLAC frame.
    let pcm: Vec<u8> = (0..(44100 * 7 + 13) * 2)
        .flat_map(|i| ((i as i64 * 7919) as i16).to_le_bytes())
        .collect();
    process.input.as_mut().unwrap().write_all(&pcm).unwrap();
    let manifest = process.finish().unwrap();
    assert_eq!(manifest.timestamp_offset_ticks, 0);
    let init = manifest.init.unwrap();
    assert_eq!(init.mime, "audio/mp4; codecs=\"fLaC\"");
    let data = std::fs::read(path.join(init.path)).unwrap();
    let mut packed = data.clone();
    for fragment in &manifest.fragments {
        packed.extend(std::fs::read(path.join(&fragment.path)).unwrap());
    }
    assert_eq!(manifest.fragments[0].start_ticks, 0);
    assert_eq!(
        manifest
            .fragments
            .iter()
            .map(|f| f.duration_ticks)
            .sum::<u64>(),
        (pcm.len() / 4) as u64
    );
    for pair in manifest.fragments.windows(2) {
        assert_eq!(
            pair[0].start_ticks + pair[0].duration_ticks as i64,
            pair[1].start_ticks
        );
    }
    let packed_path = temp.path().join("packed.mp4");
    std::fs::write(&packed_path, packed).unwrap();
    let decoded = Command::new(encoder())
        .args(["-v", "error", "-i"])
        .arg(packed_path)
        .args(["-f", "s16le", "-c:a", "pcm_s16le", "pipe:1"])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    assert_eq!(decoded.stdout, pcm);
    let dfla = data.windows(4).position(|bytes| bytes == b"dfLa").unwrap() - 4;
    for offset in [8, 12, 15, 26, 28] {
        let mut corrupt = data.clone();
        corrupt[dfla + offset] ^= 0xff;
        assert!(parse_init(&corrupt).is_err(), "offset {offset}");
    }
}
