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
        source_mode: std::env::var("MIAOBB_SOURCE_MODE").ok(),
    };
    let host = NativeHost::new(config).await?;
    #[cfg(unix)]
    if std::env::var("MIAOBB_PLATFORM_CONDITIONS_FD").as_deref() == Ok("3") {
        use std::os::fd::FromRawFd;
        // Descriptor 3 carries observations from the platform shell, not UI RPC.
        let file=unsafe {std::fs::File::from_raw_fd(3)};let platform_host=host.clone();
        tokio::spawn(async move {
            let mut lines=BufReader::new(tokio::fs::File::from_std(file)).lines();
            while let Ok(Some(line))=lines.next_line().await {if let Ok(value)=serde_json::from_str(&line) {platform_host.update_platform_state(value);}}
            platform_host.update_platform_state(serde_json::json!({"available":false}));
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
