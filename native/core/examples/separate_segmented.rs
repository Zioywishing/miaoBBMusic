//! M0 probe: actual separator -> continuous AAC encoder -> atomically published fMP4.
//! No player, webview, Host bootstrap, or fixture model. Not a production scheduler.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use miaobb_native_core::application::ports::{AudioSeparator, SeparationRequest};
use miaobb_native_core::infrastructure::uvr::MdxNetSeparator;
use serde_json::json;
use sha2::{Digest, Sha256};

fn publish(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("pending");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(temporary, path)
}

fn fragments(
    mut stream: impl Read,
    output: &Path,
    started: Instant,
) -> std::io::Result<Vec<serde_json::Value>> {
    let mut init = Vec::new();
    let mut fragment = Vec::new();
    let mut segments = Vec::new();
    loop {
        let mut header = [0_u8; 8];
        let count = stream.read(&mut header[..1])?;
        if count == 0 {
            break;
        }
        stream.read_exact(&mut header[1..])?;
        let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        if !(8..=16 * 1024 * 1024).contains(&size) {
            return Err(std::io::Error::other("invalid/oversized encoder box"));
        }
        let mut bytes = vec![0; size];
        bytes[..8].copy_from_slice(&header);
        stream.read_exact(&mut bytes[8..])?;
        match &header[4..8] {
            b"ftyp" | b"moov" => {
                init.extend_from_slice(&bytes);
                if &header[4..8] == b"moov" {
                    publish(&output.join("init.mp4"), &init)?;
                }
            }
            b"moof" => {
                if !fragment.is_empty() {
                    return Err(std::io::Error::other("missing mdat"));
                }
                fragment = bytes;
            }
            b"mdat" => {
                if fragment.is_empty() {
                    return Err(std::io::Error::other("missing moof"));
                }
                fragment.extend_from_slice(&bytes);
                let name = format!("{:04}.m4s", segments.len());
                publish(&output.join(&name), &fragment)?;
                segments.push(json!({"path":name,"sha256":format!("{:x}",Sha256::digest(&fragment)),"publishedAtMs":started.elapsed().as_millis()}));
                publish(
                    &output.join("progress.json"),
                    &serde_json::to_vec_pretty(&json!({"finalized":false,"segments":segments}))?,
                )?;
                eprintln!(
                    "segment {} published at {}ms",
                    segments.len(),
                    started.elapsed().as_millis()
                );
                fragment.clear();
            }
            _ => {}
        }
    }
    if !fragment.is_empty() || segments.is_empty() {
        return Err(std::io::Error::other("incomplete encoder output"));
    }
    Ok(segments)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: separate_segmented INPUT_AUDIO MODEL_ONNX NEW_OUTPUT_DIRECTORY".into());
    }
    let input = std::fs::canonicalize(&args[0])?;
    let model = std::fs::canonicalize(&args[1])?;
    let output = PathBuf::from(&args[2]);
    // Refuse stale/mixed evidence from a previous run.
    std::fs::create_dir(&output)?;
    let output = std::fs::canonicalize(output)?;
    let started = Instant::now();
    let stderr = std::fs::File::create(output.join("encoder.log"))?;
    let mut encoder = Command::new("ffmpeg")
        .args([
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
            "-b:a",
            "128k",
            "-movflags",
            "+empty_moov+default_base_moof",
            "-frag_duration",
            "2000000",
            "-flush_packets",
            "1",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(stderr)
        .spawn()?;
    let pcm_sink = Arc::new(Mutex::new(encoder.stdin.take()));
    let stream = encoder.stdout.take().unwrap();
    let reader_output = output.clone();
    let reader = std::thread::spawn(move || fragments(stream, &reader_output, started));
    let observer_sink = pcm_sink.clone();
    let updates = Arc::new(Mutex::new(Vec::new()));
    let observer_updates = updates.clone();
    let separator = MdxNetSeparator::new();
    let result = separator.separate(SeparationRequest { checkpoint: None,input_audio:input.clone(),model_path:model.clone(),output_dir:output.join("stems")},Some(Arc::new(move |update| {
        observer_updates.lock().unwrap().push(json!({"atMs":started.elapsed().as_millis(),"progress":update.progress_permille,"bytes":update.instrumental_pcm.len(),"totalPcmBytes":update.total_pcm_bytes}));
        if update.instrumental_pcm.is_empty() { return true; }
        observer_sink.lock().unwrap().as_mut().is_some_and(|sink| sink.write_all(&update.instrumental_pcm).is_ok())
    }))).await;
    let inference_finished_ms = started.elapsed().as_millis();
    pcm_sink.lock().unwrap().take();
    let status = encoder.wait()?;
    let segments = reader.join().map_err(|_| "encoder reader panicked")??;
    result?;
    if !status.success() {
        return Err(format!("encoder failed: {status}").into());
    }
    let runtime = separator.inference_runtime();
    let evidence = json!({
        "finalized":true,"inputHash":format!("{:x}",Sha256::digest(std::fs::read(input)?)),
        "modelHash":format!("{:x}",Sha256::digest(std::fs::read(model)?)),
        "inferenceFinishedAtMs":inference_finished_ms,"finishedAtMs":started.elapsed().as_millis(),
        "runtime":{"provider":runtime.provider,"accelerated":runtime.accelerated,"fallbackReason":runtime.fallback_reason},
        "updates":*updates.lock().unwrap(),"segments":segments,
        "limits":["M0 CLI probe; not durable task service","requires host FFmpeg; not Android encoder proof","publication before completion is not playback or quality proof"]
    });
    publish(
        &output.join("progress.json"),
        &serde_json::to_vec_pretty(&evidence)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&evidence)?);
    Ok(())
}
