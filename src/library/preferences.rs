use super::*;
use miaobb_native_core::infrastructure::storage::sqlite::MAX_BACKUP_BYTES;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

pub(super) async fn load(host: &Host, params: &Value) -> Result<Page> {
    let mut p = page("设置");
    let selected = params["section"]
        .as_str()
        .or_else(|| params["tab"].as_str())
        .map(str::trim)
        .unwrap_or("");
    let need_storage = selected == "storage";
    let need_blocklist = matches!(selected, "" | "blocklist");
    let need_diagnostics = matches!(selected, "diagnostics" | "about");
    let (core, usage, downloads, blocked, diagnostic) = tokio::join!(
        snapshot(host),
        async {
            if need_storage {
                call(host, "storage.getUsage", json!({})).await.ok()
            } else {
                None
            }
        },
        async {
            if need_storage {
                call(host, "downloads.list", json!({})).await.ok()
            } else {
                None
            }
        },
        async {
            if need_blocklist {
                call(host, "blocklist.get", json!({})).await.ok()
            } else {
                None
            }
        },
        async {
            if need_diagnostics {
                call(host, "diagnostics.summary", json!({})).await.ok()
            } else {
                None
            }
        },
    );
    let core = core?;
    let settings = &core["settings"];
    // A failed optional query should leave the other preferences usable.
    let usage = usage.unwrap_or_default();
    let downloads = downloads.unwrap_or_default();
    let blocked = blocked.unwrap_or_default();
    let diagnostic = diagnostic.unwrap_or_default();
    let show = |section: &str| selected.is_empty() || selected == section;
    if show("general") || selected == "appearance" {
        p.blocks.push(Block::Section("账号与外观".into()));
        if show("general") {
            p.blocks.push(account::account_row(&core["auth"]));
        }
        let fallback = if settings["followSystem"] == true {
            "system"
        } else {
            "light"
        };
        choices(
            &mut p,
            "外观",
            "themeMode",
            settings["themeMode"].as_str().unwrap_or(fallback),
            &[("system", "跟随系统"), ("light", "浅色"), ("dark", "深色")],
        );
        if selected == "appearance" {
            glass_choices(&mut p, settings);
        }
        if show("general") {
            shortcuts_row(&mut p);
        }
    }
    if selected == "shortcuts" {
        shortcuts_row(&mut p);
    }
    if show("content") {
        content(&mut p, settings);
    }
    if need_blocklist {
        if blocked.is_null() {
            failed(&mut p, "屏蔽列表");
        } else {
            blocklist(&blocked, &mut p);
        }
    }
    if show("playback") {
        playback(&mut p, settings);
    }
    if selected == "backup" {
        backup_section(&mut p);
    }
    if need_storage {
        storage(&usage, &downloads, &mut p);
    }
    if need_diagnostics {
        if diagnostic.is_null() {
            failed(&mut p, "诊断信息");
        } else {
            diagnostics(&diagnostic, &mut p);
        }
    }
    p.extra = json!({"settings":settings,"auth":core["auth"],"storage":usage,"blocklist":blocked,
        "diagnostics":diagnostic,"downloads":downloads});
    Ok(p)
}

fn shortcuts_row(p: &mut Page) {
    p.blocks.push(row(
        "快捷键说明",
        "",
        "",
        Action::Menu(vec![
            Button::new("Space / K    播放或暂停", Action::None),
            Button::new("← / →    快退或快进 5 秒", Action::None),
            Button::new("J / L    快退或快进 10 秒", Action::None),
            Button::new("0–9    跳转至 0%–90% 进度", Action::None),
            Button::new("↑ / ↓    调节音量", Action::None),
            Button::new("M    静音或取消静音", Action::None),
            Button::new("F    切换全屏", Action::None),
            Button::new("Esc    关闭面板或退出全屏", Action::None),
        ]),
        vec![],
    ));
}

fn glass_choices(p: &mut Page, settings: &Value) {
    choices(
        p,
        "玻璃效果",
        "glassMode",
        s(&settings["glassMode"]),
        &[
            ("auto", "自动"),
            ("liquid", "液态玻璃 · 质量"),
            ("liquidPerformance", "液态玻璃 · 性能"),
            ("blur", "高斯模糊"),
            ("tint", "半透明底色"),
        ],
    );
}

fn backup_section(p: &mut Page) {
    p.blocks.push(Block::Section("备份与迁移".into()));
    p.blocks.push(Block::Text(
        "备份包含本地收藏夹、视频信息、片段书签和音频场景。导入时合并内容并跳过重复项。".into(),
    ));
    p.blocks.push(Block::Buttons(vec![
        Button::new(
            "导出备份",
            prompt(
                "保存到新的 .json 文件，输入完整路径",
                "",
                Action::Run("library.exportJson", json!({"path":"$input"})),
            ),
        ),
        Button::new(
            "导入备份",
            prompt(
                "输入要合并的 .json 备份文件完整路径",
                "",
                Action::Run("library.importJson", json!({"path":"$input"})),
            ),
        ),
    ]));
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

fn choices(p: &mut Page, title: &str, key: &str, current: &str, options: &[(&str, &str)]) {
    p.blocks.push(Block::Section(title.into()));
    p.blocks.push(Block::Buttons(
        options
            .iter()
            .map(|(value, label)| {
                Button::new(*label, Action::Run("settings.update", json!({(key):value})))
                    .active(*value == current)
            })
            .collect(),
    ));
}

fn switches(p: &mut Page, settings: &Value, title: &str, options: &[(&str, &str)]) {
    p.blocks.push(Block::Section(title.into()));
    for &(key, label) in options {
        let disabled = (key == "showCommentBadges" && settings["showComments"] != true)
            || (key == "restoreQueueOnLaunch" && settings["enablePlayQueue"] != true);
        let value = settings[key] == true;
        let action = if disabled {
            Action::None
        } else {
            Action::Run("settings.update", json!({(key):!value}))
        };
        let toggle =
            Button::new(if value { "已开启" } else { "已关闭" }, action.clone()).active(value);
        let hint = match key {
            "showHomeCategories" => "在首页顶部显示分区切换",
            "showSearchHistory" => "打开搜索时列出最近的搜索记录",
            "showSearchDiscovery" => "在历史记录下方显示热门词",
            "showComments" => "在播放页下方展示评论与回复",
            "showCommentBadges" => "在评论中显示用户等级与 IP 属地",
            "showRelated" => "在播放页展示相关视频推荐",
            "showVideoChapters" => "在带章节的长视频上显示进度条刻度与章节目录",
            "enablePlayQueue" => "启用会话内播放队列与加入队列入口；关闭后仅按当前视频的分 P、合集或推荐播放",
            "restoreQueueOnLaunch" => "仅恢复列表与位置，不会自动播放声音。关闭后立即清除本地记录",
            "showDanmaku" => "在视频画面上显示弹幕及快捷开关",
            "showSubtitles" => "在视频画面上显示字幕浮层与字幕列表",
            "autoPlayNext" => "当前视频结束后自动播放下一个",
            "enableMiniPlayer" => "离开播放页时在底部保持迷你播放条",
            "enablePlayerGestures" => "触屏横滑调进度，全屏左右两侧分别调节亮度和音量",
            "autoRotateFullscreen" => "横屏视频随手机旋转自动切换全屏，竖屏视频保持竖屏",
            "resumePlayback" => "打开已看视频时自动从上次播放位置继续",
            "showResumePrompt" => "自动续播后在播放器底部显示提示和从头播放按钮",
            "syncCloudHistory" => "已登录时定时向 B 站云端历史同步播放位置",
            _ => "",
        };
        p.blocks.push(row(label, hint, "", action, vec![toggle]));
    }
}

fn playback(p: &mut Page, settings: &Value) {
    p.blocks.push(Block::Section("播放体验".into()));
    let video_options = [
        ("highest", "最高画质"),
        ("1080p60", "1080P60"),
        ("1080p+", "1080P 高码率"),
        ("1080p", "1080P"),
        ("720p", "720P"),
        ("480p", "480P"),
    ];
    choices(
        p,
        "Wi-Fi 默认画质",
        "preferredVideoQualityWifi",
        settings["preferredVideoQualityWifi"]
            .as_str()
            .unwrap_or("highest"),
        &video_options,
    );
    choices(
        p,
        "流量默认画质",
        "preferredVideoQualityCellular",
        settings["preferredVideoQualityCellular"]
            .as_str()
            .unwrap_or("720p"),
        &video_options,
    );
    choices(
        p,
        "首选音质",
        "preferredAudioQuality",
        s(&settings["preferredAudioQuality"]),
        &[
            ("auto", "自动最高"),
            ("flac", "Hi-Res 无损"),
            ("high", "高品质"),
            ("standard", "标准"),
        ],
    );
    p.blocks.push(Block::Section("默认直播画质".into()));
    let current = number(&settings["preferredLiveQuality"]);
    p.blocks.push(Block::Buttons(
        [
            (0, "自动"),
            (80, "流畅"),
            (150, "高清"),
            (250, "超清"),
            (400, "蓝光"),
            (10000, "原画"),
            (20000, "4K"),
        ]
        .into_iter()
        .map(|(qn, label)| {
            Button::new(
                label,
                Action::Run("settings.update", json!({"preferredLiveQuality":qn})),
            )
            .active(qn == current)
        })
        .collect(),
    ));
    switches(
        p,
        settings,
        "播放偏好",
        &[
            ("enablePlayQueue", "本地播放队列"),
            ("restoreQueueOnLaunch", "启动时恢复上次播放队列"),
            ("showDanmaku", "弹幕显示"),
            ("showSubtitles", "视频字幕"),
            ("autoPlayNext", "自动连播"),
            ("enableMiniPlayer", "后台迷你播放条"),
            ("enablePlayerGestures", "播放器触控手势"),
            ("autoRotateFullscreen", "旋转屏幕自动全屏"),
            ("resumePlayback", "断点续播"),
            ("showResumePrompt", "显示续播提示"),
            ("syncCloudHistory", "同步 B 站云端播放进度"),
        ],
    );
}

fn content(p: &mut Page, settings: &Value) {
    p.blocks.push(Block::Section("界面精简".into()));
    glass_choices(p, settings);
    switches(
        p,
        settings,
        "内容显示",
        &[
            ("showHomeCategories", "首页分类栏"),
            ("showSearchHistory", "搜索历史"),
            ("showSearchDiscovery", "热门搜索"),
            ("showComments", "显示评论区"),
            ("showCommentBadges", "评论等级与属地"),
            ("showRelated", "显示相关推荐"),
            ("showVideoChapters", "视频章节分段"),
        ],
    );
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

fn storage(usage: &Value, downloads: &Value, p: &mut Page) {
    p.blocks.push(Block::Section("插件与存储".into()));
    p.blocks.push(row(
        "扩展插件",
        "管理插件与插件数据",
        "",
        go("plugins", Value::Null),
        vec![Button::new("管理", go("plugins", Value::Null))],
    ));
    if usage.is_null() {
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
    backup_section(p);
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
