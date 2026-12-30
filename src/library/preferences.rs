use super::*;
use miaobb_native_core::infrastructure::storage::sqlite::MAX_BACKUP_BYTES;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

#[derive(serde::Deserialize)]
struct Reads {
    sections: Vec<String>,
    queries: Vec<String>,
    fields: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Display {
    values: serde_json::Map<String, Value>,
}

async fn optional(host: &Host, reads: &Reads, key: &str, method: &'static str) -> Value {
    if reads.queries.iter().any(|query| query == key) {
        // Null is the explicit unavailable state for an optional panel.
        call(host, method, json!({})).await.unwrap_or(Value::Null)
    } else {
        Value::Null
    }
}

pub(super) async fn load(host: &Host, params: &Value, ctl: &Controller) -> Result<Page> {
    let reads:Reads=ctl.preference_page(json!({"op":"preferenceReads","section":params["section"].as_str(),"tab":params["tab"].as_str()})).await?;
    let (core, usage, downloads, blocked, diagnostic) = tokio::join!(
        account::snapshot_with_generation(host),
        optional(host, &reads, "usage", "storage.getUsage"),
        optional(host, &reads, "downloads", "downloads.list"),
        optional(host, &reads, "blocklist", "blocklist.get"),
        optional(host, &reads, "diagnostics", "diagnostics.summary"),
    );
    let (mut core, generation) = core?;
    let mut settings = core["settings"].take();
    let auth = core["auth"].take();
    drop(core);
    let missing: Vec<_> = [
        ("usage", &usage),
        ("downloads", &downloads),
        ("blocklist", &blocked),
        ("diagnostics", &diagnostic),
    ]
    .into_iter()
    .filter_map(|(key, result)| {
        (result.is_null() && reads.queries.iter().any(|q| q == key)).then_some(key)
    })
    .collect();
    let fields: Vec<_> = reads.fields.iter().map(String::as_str).collect();
    let display: Display = ctl
        .preference_page(json!({"op":"preferences","sections":reads.sections,
        "status":s(&auth["status"]),"settings":project(&settings,&fields),"missing":missing}))
        .await?;
    for (key, value) in display.values {
        settings[key] = value;
    }
    let mut p = Page::default();
    p.account.generation = Some(generation);
    p.extra = json!({"settings":settings,"auth":auth,"storage":usage,"blocklist":blocked,"diagnostics":diagnostic,"downloads":downloads});
    Ok(p)
}

fn read_backup(path: PathBuf) -> Result<String> {
    if !path.is_file() {
        return Err("请选择已有的备份文件".into());
    }
    let mut content = String::new();
    let file = File::open(path).map_err(|_| "无法打开备份文件")?;
    file.take(MAX_BACKUP_BYTES as u64 + 1)
        .read_to_string(&mut content)
        .map_err(|_| "无法读取 UTF-8 备份文件")?;
    if content.len() > MAX_BACKUP_BYTES {
        return Err("备份文件超过 5 MB 上限".into());
    }
    Ok(content)
}

fn write_new(path: PathBuf, text: &str) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|err| match err.kind() {
        std::io::ErrorKind::AlreadyExists => "文件已存在，请选择新文件名",
        _ => "无法创建文件，请检查路径和写入权限",
    })?;
    if file
        .write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err("写入文件失败，请检查磁盘空间".into());
    }
    Ok(())
}

pub(super) async fn backup(host: &Host, method: &str, payload: Value) -> Result<String> {
    let path = PathBuf::from(s(&payload["path"]));
    if !path.is_absolute() {
        return Err("请输入完整的文件路径".into());
    }
    if method == "library.importJson" {
        let content = tokio::task::spawn_blocking(move || read_backup(path))
            .await
            .map_err(|_| "无法读取备份")??;
        let result = call(host, method, json!({"content":content,"mode":"merge"})).await?;
        return Ok(format!(
            "已导入 {} 个视频、{} 条书签，跳过 {} 个重复项",
            number(&result["importedVideos"]),
            number(&result["importedBookmarks"]),
            number(&result["skippedDuplicates"])
        ));
    }
    let result = call(host, method, json!({"nodeId":payload["nodeId"]})).await?;
    let content = result["content"].as_str().ok_or("导出内容为空")?.to_owned();
    tokio::task::spawn_blocking(move || write_new(path, &content))
        .await
        .map_err(|_| "无法保存文件")??;
    Ok(if method == "library.exportM3u8" {
        "已导出播放列表"
    } else {
        "已保存备份"
    }
    .into())
}
