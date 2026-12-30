use super::*;
use crate::settings_ui::{Control, Setting, update};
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
    sections: Vec<String>,
    values: serde_json::Map<String, Value>,
    controls: std::collections::BTreeMap<String, Vec<Setting>>,
    shortcuts: Vec<String>,
    signed: bool,
    retry: Vec<String>,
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
    let mut display: Display = ctl
        .preference_page(json!({"op":"preferences","sections":reads.sections,
        "status":s(&auth["status"]),"settings":project(&settings,&fields),"missing":missing}))
        .await?;
    for (key, value) in display.values {
        settings[key] = value;
    }
    let mut p = page("设置");
    let retry = |key: &str| display.retry.iter().any(|failed| failed == key);
    for section in &display.sections {
        match section.as_str() {
            "general" | "appearance" => {
                p.blocks.push(Block::Section("账号与外观".into()));
                if section == "general" {
                    p.blocks
                        .push(account::account_row(&auth, generation, display.signed));
                }
            }
            "blocklist" if retry("blocklist") => failed(&mut p, "屏蔽列表"),
            "blocklist" => blocklist(&blocked, &mut p),
            "storage" => storage(
                &usage,
                &downloads,
                &mut p,
                retry("usage"),
                retry("downloads"),
            ),
            "diagnostics" if retry("diagnostics") => failed(&mut p, "诊断信息"),
            "diagnostics" => diagnostics(&diagnostic, &mut p),
            _ => {}
        }
        if let Some(controls) = display.controls.remove(section) {
            for setting in controls {
                bind_setting(&mut p, setting);
            }
        }
        if matches!(section.as_str(), "general" | "shortcuts") {
            let keys = display
                .shortcuts
                .iter()
                .map(|label| Button::new(label.as_str(), Action::None))
                .collect();
            p.blocks
                .push(row("快捷键说明", "", "", Action::Menu(keys), vec![]));
        }
    }
    p.extra = json!({"settings":settings,"auth":auth,"storage":usage,"blocklist":blocked,"diagnostics":diagnostic,"downloads":downloads});
    Ok(p)
}

// Keep native actions available to keyboard and command lookup. Selection,
// ordering, enabled state and patches come from the visible controls.
fn bind_setting(p: &mut Page, setting: Setting) {
    let Setting {
        title,
        hint,
        control,
    } = setting;
    match control {
        Control::Select { items, .. } => {
            p.blocks.push(Block::Section(title));
            p.blocks.push(Block::Buttons(
                items.iter().map(|item| item.button()).collect(),
            ));
        }
        Control::Toggle { on, patch, .. } => {
            let action = patch.as_ref().map(update).unwrap_or(Action::None);
            let toggle =
                Button::new(if on { "已开启" } else { "已关闭" }, action.clone()).active(on);
            p.blocks.push(row(title, hint, "", action, vec![toggle]));
        }
        Control::Backup(buttons) => {
            p.blocks.push(Block::Section(title));
            p.blocks.push(Block::Text(hint));
            p.blocks
                .push(Block::Buttons(vec![buttons.export(), buttons.import()]));
        }
        // Storage usage and its destructive confirmation stay native.
        Control::Cache { .. } => {}
    }
}

fn failed(p: &mut Page, name: &str) {
    p.blocks.push(row(
        format!("无法读取{name}"),
        "",
        "",
        Action::Refresh,
        vec![Button::new("重试", Action::Refresh)],
    ));
}

fn blocklist(data: &Value, p: &mut Page) {
    let keywords = list(&data["keywords"]);
    let users = list(&data["ups"]);
    p.blocks
        .push(Block::Section(format!("屏蔽词 · {}", keywords.len())));
    p.blocks.push(Block::Buttons(vec![
        Button::new(
            "添加关键词",
            prompt(
                "屏蔽关键词",
                "",
                Action::Run(
                    "blocklist.addKeyword",
                    json!({"pattern":"$input","isRegex":false}),
                ),
            ),
        ),
        Button::new(
            "添加正则表达式",
            prompt(
                "输入正则表达式",
                "",
                Action::Run(
                    "blocklist.addKeyword",
                    json!({"pattern":"$input","isRegex":true}),
                ),
            ),
        ),
    ]));
    for rule in keywords {
        let kind = if rule["isRegex"] == true {
            "正则表达式"
        } else {
            "关键词"
        };
        p.blocks.push(row(
            s(&rule["pattern"]),
            kind,
            "",
            Action::None,
            vec![Button::new(
                "移除",
                Action::Run("blocklist.removeKeyword", json!({"id":rule["id"]})),
            )],
        ));
    }
    p.blocks
        .push(Block::Section(format!("已屏蔽的 UP 主 · {}", users.len())));
    p.blocks.push(Block::Buttons(vec![Button::new(
        "添加 UP 主",
        prompt(
            "输入 UP 主的 UID",
            "",
            Action::Run("blocklist.addUp", json!({"mid":"$input"})),
        ),
    )]));
    for user in users {
        p.blocks.push(row(
            s(&user["name"]),
            format!("UID {}", s(&user["mid"])),
            "",
            go("space", json!({"mid":user["mid"]})),
            vec![Button::new(
                "取消屏蔽",
                Action::Run("blocklist.removeUp", json!({"mid":user["mid"]})),
            )],
        ));
    }
}

fn storage(
    usage: &Value,
    downloads: &Value,
    p: &mut Page,
    missing_usage: bool,
    missing_downloads: bool,
) {
    p.blocks.push(Block::Section("插件与存储".into()));
    p.blocks.push(row(
        "扩展插件",
        "管理插件与插件数据",
        "",
        go("plugins", Value::Null),
        vec![Button::new("管理", go("plugins", Value::Null))],
    ));
    if missing_usage {
        failed(p, "存储用量");
    } else {
        p.blocks.push(row(
            "本地缓存",
            bytes(number(&usage["mediaCacheBytes"])),
            "",
            Action::None,
            vec![Button::new(
                "清理缓存",
                confirm(
                    "清理临时媒体缓存？已下载的离线文件将保留。",
                    "cache.clear",
                    json!({}),
                ),
            )],
        ));
    }
    if missing_downloads {
        failed(p, "离线缓存");
    } else {
        p.blocks.push(row(
            "离线缓存",
            format!(
                "{} / {}",
                bytes(number(&downloads["totalBytes"])),
                bytes(number(&downloads["quotaBytes"]))
            ),
            "",
            go("downloads", Value::Null),
            vec![Button::new("管理", go("downloads", Value::Null))],
        ));
    }
}

fn diagnostics(data: &Value, p: &mut Page) {
    // This allowlisted host summary deliberately excludes account identifiers,
    // session secrets and private filesystem paths.
    p.blocks.push(Block::Section("关于与诊断".into()));
    p.blocks.push(Block::Section(strings(&[
        s(&data["appName"]),
        s(&data["appVersion"]),
    ])));
    p.blocks.push(Block::Text(strings(&[
        s(&data["platform"]),
        s(&data["arch"]),
        &format!("缓存 {}", bytes(number(&data["storageBytes"]))),
    ])));
    let counts = &data["counts"];
    p.blocks.push(Block::Section("本地数据".into()));
    for (key, label) in [
        ("folders", "收藏夹"),
        ("favoriteVideos", "收藏视频"),
        ("watchHistory", "历史记录"),
        ("bookmarks", "片段书签"),
        ("audioScenes", "音频场景"),
        ("localLyrics", "本地歌词"),
    ] {
        p.blocks.push(row(
            label,
            number(&counts[key]).to_string(),
            "",
            Action::None,
            vec![],
        ));
    }
    let plugins = list(&data["plugins"]);
    p.blocks
        .push(Block::Section(format!("插件 · {}", plugins.len())));
    for plugin in plugins {
        let status = if plugin["enabled"] == true {
            "已启用"
        } else {
            "已停用"
        };
        p.blocks.push(row(
            s(&plugin["name"]),
            strings(&[s(&plugin["version"]), status]),
            "",
            go("plugin", json!({"id":plugin["id"]})),
            vec![],
        ));
    }
    let summary = format!(
        "{} v{} · {} · {}\n已安装插件 {} 个\n收藏夹 {} · 视频 {} · 历史 {} · 书签 {} · 本地字幕 {} · 缓存 {}",
        s(&data["appName"]),
        s(&data["appVersion"]),
        s(&data["platform"]),
        s(&data["arch"]),
        plugins.len(),
        number(&counts["folders"]),
        number(&counts["favoriteVideos"]),
        number(&counts["watchHistory"]),
        number(&counts["bookmarks"]),
        number(&counts["localLyrics"]),
        bytes(number(&data["storageBytes"]))
    );
    p.blocks.push(Block::Buttons(vec![Button::new(
        "复制诊断摘要",
        Action::Run("ui.copy", json!({"text":summary})),
    )]));
    p.blocks.push(Block::Text(
        "仅包含版本与本地统计，不含账号、Cookie 或私密路径".into(),
    ));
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
