//! Execute one durable job without constructing a player or Host.
use miaobb_native_core::application::separation::SeparationTaskRepository;
use miaobb_native_core::domain::separation::{SeparationIdentity, SeparationState};
use miaobb_native_core::infrastructure::separation_queue::SqliteSeparationQueue;
use miaobb_native_core::infrastructure::separation_worker::SeparationWorker;
use miaobb_native_core::infrastructure::uvr::MdxNetSeparator;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 4 {
        return Err("usage: run_separation_job INPUT MODEL FFMPEG DATA_DIRECTORY".into());
    }
    let audio = std::fs::canonicalize(&args[0])?;
    let model = std::fs::canonicalize(&args[1])?;
    let executable = std::fs::canonicalize(&args[2])?;
    let root = PathBuf::from(&args[3]);
    std::fs::create_dir_all(&root)?;
    let queue = Arc::new(SqliteSeparationQueue::open(&root.join("queue.sqlite"))?);
    let worker = SeparationWorker::new(
        queue.clone(),
        Arc::new(MdxNetSeparator::new()),
        executable,
        root.join("artifacts"),
    )?;
    let identity = SeparationIdentity {
        provider: "local".into(),
        video_id: "cli-input".into(),
        part_id: "audio".into(),
        content_hash: format!("{:x}", Sha256::digest(std::fs::read(&audio)?)),
        model_hash: format!("{:x}", Sha256::digest(std::fs::read(&model)?)),
        processing_version: format!(
            "{}-44100-stereo-flac16-v3",
            miaobb_native_core::infrastructure::uvr::MDX_INFERENCE_VERSION
        ),
    };
    let request = uuid::Uuid::new_v4().to_string();
    let task = worker.enqueue(&identity, &audio, &model, &request, 10)?;
    queue.release_request(&request)?;
    eprintln!("enqueued {} and detached requester", task.task_id);
    let started = std::time::Instant::now();
    let result = worker
        .run_next(&format!("cli-{}", std::process::id()))
        .await?;
    let task = result.unwrap_or(queue.get(&task.task_id)?);
    println!(
        "{}",
        serde_json::json!({"task":task,"elapsedMs":started.elapsed().as_millis(),"directory":worker.generation_directory(&task)?})
    );
    if task.state != SeparationState::Completed {
        return Err("job did not complete".into());
    }
    Ok(())
}
