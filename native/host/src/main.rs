use std::path::PathBuf;
use std::sync::Arc;

use miaobb_native_host::{HostConfig, NativeHost};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = std::env::var_os("MIAOBB_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or(std::env::current_dir()?.join(".miaobb-data"));
    let config = HostConfig {
        platform: std::env::var("MIAOBB_PLATFORM").unwrap_or_else(|_| "desktop".into()),
        data_dir,
        uvr_executable: None,
        uvr_model: None,
        media_executable: std::env::var_os("MIAOBB_MEDIA_EXECUTABLE").map(PathBuf::from),
        source_mode: std::env::var("MIAOBB_SOURCE_MODE").ok(),
    };
    let host = NativeHost::new(config).await?;
    #[cfg(unix)]
    if std::env::var("MIAOBB_PLATFORM_CONDITIONS_FD").as_deref() == Ok("3") {
        use std::os::fd::FromRawFd;
        use tokio::io::AsyncReadExt;
        // Descriptor 3 is passed exclusively by the parent shell, separately from RPC stdin.
        let file = unsafe { std::fs::File::from_raw_fd(3) };
        let platform_host = host.clone();
        tokio::spawn(async move {
            let mut input = tokio::fs::File::from_std(file);
            let mut flags = [0_u8; 1];
            while input.read_exact(&mut flags).await.is_ok() {
                if flags[0] > 7 {
                    break;
                }
                platform_host.set_separation_conditions(
                    flags[0] & 1 != 0,
                    flags[0] & 2 != 0,
                    flags[0] & 4 != 0,
                );
            }
            platform_host.set_separation_conditions(false, false, false);
        });
    }
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let (responses, mut received) = tokio::sync::mpsc::channel::<String>(32);
    let writer = tokio::spawn(async move {
        let mut output = tokio::io::stdout();
        while let Some(response) = received.recv().await {
            output.write_all(response.as_bytes()).await?;
            output.write_all(b"\n").await?;
            output.flush().await?;
        }
        Ok::<(), std::io::Error>(())
    });
    let permits = Arc::new(tokio::sync::Semaphore::new(32));
    let mut requests = tokio::task::JoinSet::new();
    while let Some(line) = lines.next_line().await? {
        let permit = permits.clone().acquire_owned().await?;
        let host = host.clone();
        let responses = responses.clone();
        requests.spawn(async move {
            let _permit = permit;
            let response = host.handle_envelope_json(&line).await;
            let _ = responses.send(response).await;
        });
        while requests.try_join_next().is_some() {}
    }
    while requests.join_next().await.is_some() {}
    drop(responses);
    writer.await??;
    Ok(())
}
