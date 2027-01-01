use super::*;
use crate::model::Action;
use miaobb_native_host::{HostConfig, NativeHost};
use std::time::Duration;
use tempfile::TempDir;

async fn fixture(settings: Value) -> (TempDir, Tracks) {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_owned(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();
    call(&host, "settings.update", settings).await.unwrap();
    let snapshot = call(&host, "app.getCoreSnapshot", json!({})).await.unwrap();
    let mut tracks = Tracks::new(
        host,
        Handle::current(),
        crate::script::Script::new().unwrap().program(),
    );
    tracks.apply_settings(&snapshot["settings"]);
    (dir, tracks)
}

impl Tracks {
    // Exercise the same owner binding as the application even in tests that
    // construct Tracks without the native window and media decoder.
    fn apply_settings(&mut self, settings: &Value) {
        #[derive(serde::Deserialize)]
        struct View {
            display: crate::bindings::view::Presentation,
        }
        let view = self
            .program
            .session::<View>(
                &json!({"op":"snapshot","auth":{"status":"guest","uid":""},"settings":settings}),
            )
            .unwrap();
        self.apply_display(&view.display);
    }
}

async fn settle(tracks: &mut Tracks) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            tracks.poll();
            let loading = matches!(tracks.settings, Load::Loading(_))
                || tracks.editor.busy()
                || matches!(tracks.catalog, Load::Loading(_))
                || matches!(tracks.lyrics, Load::Loading(_))
                || matches!(tracks.comments, Load::Loading(_))
                || matches!(tracks.chapters, Load::Loading(_))
                || tracks
                    .catalog
                    .get()
                    .is_some_and(|c| c.tracks.iter().any(|t| matches!(t.cues, Load::Loading(_))));
            if !loading {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("track requests did not finish");
    assert!(!tracks.poll());
}

fn lyric_payload(tracks: &Tracks, op: &str, line: Option<usize>) -> Value {
    let proj = tracks.projection_json();
    let mut payload = json!({
        "videoId": tracks.media.video_id,
        "partId": tracks.media.part_id,
        "op": op,
        "version": proj["localLyrics"]["version"],
        "input": "$input",
    });
    if let Some(idx) = line {
        payload["line"] = json!(idx);
    }
    payload
}

fn action(tracks: &Tracks, label: &str) -> Action {
    let proj = tracks.projection_json();
    let style = &proj["danmakuStyle"];
    let has_local = proj["localLyrics"].is_object();
    match label {
        "章节" => Action::Run("tracks.chapters", json!({})),
        "字幕与歌词" => Action::Run("tracks.subtitles", json!({})),
        "弹幕" => Action::Run("tracks.danmaku", json!({})),
        "弹幕设置" => Action::Run("tracks.showStyle", json!({})),
        "逐句查看" => Action::Run("tracks.lines", json!({"page": 0})),
        "逐句编辑" => Action::Run("tracks.lines", json!({"page": 0})),
        "延后" => Action::Run("tracks.offset", json!({"ms": tracks.offset_ms + 500})),
        "提前" => Action::Run("tracks.offset", json!({"ms": tracks.offset_ms - 500})),
        "复位" => Action::Run("tracks.offset", json!({"ms": 0})),
        "重新读取" => Action::Run("tracks.retry", json!({"target": "lyrics"})),
        "本地歌词" => Action::Run("tracks.primary", json!({"track": "lyrics"})),
        "关闭双语" => Action::Run("tracks.secondary", json!({"track": Value::Null})),
        "滚动" => Action::Run("tracks.style", json!({"key": "scroll"})),
        "字号" => Action::Run("tracks.style", json!({"key": "fontSize"})),
        s if s.starts_with("字号 ") => {
            assert_eq!(style["fontSize"].as_f64().unwrap().round() as i64, s[7..].parse::<i64>().unwrap());
            Action::Run("tracks.style", json!({"key": "fontSize"}))
        }
        s if s.starts_with("不透明度 ") => {
            let pct = (style["opacity"].as_f64().unwrap() * 100.).round() as i64;
            assert_eq!(format!("不透明度 {pct}%"), s);
            Action::Run("tracks.style", json!({"key": "opacity"}))
        }
        s if s.starts_with("范围 ") => {
            let pct = (style["area"].as_f64().unwrap() * 100.).round() as i64;
            assert_eq!(format!("范围 {pct}%"), s);
            Action::Run("tracks.style", json!({"key": "area"}))
        }
        s if s.starts_with("速度 ") => {
            let sp = style["speed"].as_f64().unwrap();
            assert_eq!(format!("速度 {sp:.1}×"), s);
            Action::Run("tracks.style", json!({"key": "speed"}))
        }
        "重试" => {
            if let Some(op) = proj["editorRetryOp"].as_str() {
                let initial = tracks.editor.error_input().unwrap_or_default().to_owned();
                let mut payload = lyric_payload(tracks, op, Some(0));
                payload["input"] = json!("$input");
                Action::Input {
                    label: "重试".into(),
                    initial,
                    submit: Box::new(Action::Run("tracks.lyrics", payload)),
                }
            } else if proj["secondaryCueStatus"] == "error" {
                Action::Run("tracks.retry", json!({"target": "secondary"}))
            } else if proj["primaryCueStatus"] == "error" {
                Action::Run("tracks.retry", json!({"target": "primary"}))
            } else {
                Action::Run("tracks.retry", json!({"target": "catalog"}))
            }
        }
        "粘贴歌词" => {
            let input = Action::Input {
                label: label.into(),
                initial: String::new(),
                submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "paste", None))),
            };
            if has_local {
                Action::Confirm("覆盖已有本地歌词？".into(), Box::new(input))
            } else {
                input
            }
        }
        "导入文件" => Action::Input {
            label: label.into(),
            initial: String::new(),
            submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "file", None))),
        },
        "导出 .lrc" => Action::Input {
            label: label.into(),
            initial: String::new(),
            submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "export", None))),
        },
        "改名" => Action::Input {
            label: label.into(),
            initial: proj["localLyrics"]["label"].as_str().unwrap_or_default().to_owned(),
            submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "rename", None))),
        },
        "移除" => Action::Confirm(
            "移除本地歌词？".into(),
            Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "remove", None))),
        ),
        "改词" => Action::Input {
            label: label.into(),
            initial: proj["cues"][0]["text"].as_str().unwrap_or_default().to_owned(),
            submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "line", Some(0)))),
        },
        "译文" => Action::Input {
            label: label.into(),
            initial: proj["cues"][0]["localTranslation"].as_str().unwrap_or_default().to_owned(),
            submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "translation", Some(0)))),
        },
        "校时" => {
            let from = proj["cues"][0]["fromMs"].as_u64().unwrap_or(0);
            let to = proj["cues"][0]["toMs"].as_u64().unwrap_or(0);
            let fmt = |ms: u64| {
                format!(
                    "{:02}:{:02}:{:02},{:03}",
                    ms / 3_600_000,
                    (ms / 60_000) % 60,
                    (ms / 1000) % 60,
                    ms % 1000
                )
            };
            Action::Input {
                label: label.into(),
                initial: format!("{} --> {}", fmt(from), fmt(to)),
                submit: Box::new(Action::Run("tracks.lyrics", lyric_payload(tracks, "time", Some(0)))),
            }
        }
        other => panic!("unsupported test action {other}"),
    }
}

fn press(tracks: &mut Tracks, label: &str) {
    let Action::Run(method, payload) = action(tracks, label) else {
        panic!("missing tracks action")
    };
    tracks.handle(method, payload).unwrap();
    assert!(tracks.poll());
}

fn has_seek(tracks: &Tracks, expected: u64) -> bool {
    let proj = tracks.projection_json();
    let in_cues = tracks.line_page.is_some()
        && proj["cues"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| r["fromMs"] == expected));
    let in_chapters = proj["chapters"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|r| r["fromMs"] == expected));
    in_cues || in_chapters
}

fn line_payload(tracks: &Tracks, text: &str) -> Value {
    let proj = tracks.projection_json();
    proj["cues"]
        .as_array()
        .and_then(|rows| {
            rows.iter().find(|r| r["text"] == text).map(|r| {
                json!({
                    "ms": r["fromMs"],
                    "endMs": r["toMs"],
                    "secondaryText": r["secondaryText"],
                })
            })
        })
        .unwrap_or_else(|| panic!("missing line {text}"))
}

#[tokio::test]
async fn drawer_lines_pair_source_times_and_shift_both_boundaries() {
    let (_dir, mut t) = fixture(json!({"showSubtitles":true, "showVideoChapters":true})).await;
    call(
        &t.host,
        "subtitles.local.save",
        json!({
            "videoId":"BV1FIXTURE001", "partId":"1000", "format":"lrc",
            "cues":[{"text":"甲","fromMs":1000,"toMs":3000},
                    {"text":"乙","fromMs":4800,"toMs":6600}],
            "secondaryCues":[{"text":"A","fromMs":1600,"toMs":2200},
                             {"text":"B","fromMs":4900,"toMs":5100}]
        }),
    )
    .await
    .unwrap();
    t.open("BV1FIXTURE001", "1000");
    t.handle("tracks.lines", json!({"page":0})).unwrap();
    assert!(t.handle("tracks.lines", json!({"page":1})).is_err());
    settle(&mut t).await;
    t.handle("tracks.offset", json!({"ms":500})).unwrap();
    assert_eq!(
        line_payload(&t, "甲"),
        json!({"ms":1500, "endMs":3500, "secondaryText":"A"})
    );
    assert_eq!(
        line_payload(&t, "乙"),
        json!({"ms":5300, "endMs":7100, "secondaryText":"B"})
    );
    assert_eq!(t.subtitle(2500), "甲\nA");
    assert_eq!(t.subtitle(3500), "");
    assert!(t.projection_json()["chapters"].as_array().unwrap().iter().any(|ch| ch["fromMs"] == 45000));
    t.handle("tracks.offset", json!({"ms":-1500})).unwrap();
    assert_eq!(
        line_payload(&t, "甲"),
        json!({"ms":0, "endMs":1500, "secondaryText":"A"})
    );
    t.handle("tracks.secondary", json!({"track":null})).unwrap();
    assert_eq!(line_payload(&t, "甲")["secondaryText"], "");
    t.handle("tracks.lines", json!({"page":null})).unwrap();
    // The chapter at zero remains seekable when the cue list is closed.
    assert!(!has_seek(&t, 3300));
    t.handle("tracks.lines", json!({})).unwrap();
    assert_eq!(line_payload(&t, "乙")["ms"], 3300);
}

#[tokio::test]
async fn opening_drawer_early_preserves_disabled_settings_and_resets_on_reopen() {
    let (_dir, mut t) = fixture(json!({"danmaku":{"fontSize":17}})).await;
    t.open("BV1FIXTURE001", "1000");
    t.handle("tracks.showStyle", json!({"enabled":true}))
        .unwrap();
    t.handle("tracks.lines", json!({"page":0})).unwrap();
    settle(&mut t).await;
    assert!(!t.danmaku_enabled() && !t.subtitles_enabled());
    assert!(t.catalog.idle() && t.comments.idle());
    assert_eq!(t.danmaku_font_size(), 17.);
    assert!(matches!(
        action(&t, "字号 17"),
        Action::Run("tracks.style", _)
    ));
    t.handle("tracks.subtitles", json!({"enabled":true}))
        .unwrap();
    settle(&mut t).await;
    assert!(has_seek(&t, 0));
    t.open("BV1FIXTURE001", "1001");
    settle(&mut t).await;
    assert!(t.line_page.is_none());
    assert!(!t.subtitles_enabled() && !t.danmaku_enabled());
}

#[tokio::test]
async fn danmaku_drawer_sets_absolute_values_and_keeps_key_only_controls() {
    let (_dir, mut t) = fixture(json!({"showDanmaku":true})).await;
    t.open("BV1FIXTURE001", "1000");
    t.handle("tracks.showStyle", json!({})).unwrap();
    settle(&mut t).await;
    let initial = t.danmaku(5250)[0].clone();
    assert_eq!(t.danmaku_font_size(), 20.);
    for (key, value, label) in [
        ("opacity", 0.65, "不透明度 65%"),
        ("area", 0.75, "范围 75%"),
        ("speed", 1.3, "速度 1.3×"),
        ("fontSize", 26., "字号 26"),
    ] {
        for _ in 0..2 {
            t.handle("tracks.style", json!({"key":key,"value":value}))
                .unwrap();
        }
        assert_eq!(
            action(&t, label),
            Action::Run("tracks.style", json!({"key":key}))
        );
    }
    let current = t.danmaku(5250)[0].clone();
    assert_eq!(current.3, 0xa6ffffff);
    assert!(current.1 < initial.1 && current.2 > initial.2);
    assert_eq!(t.danmaku_font_size(), 26.);
    assert!(
        t.handle("tracks.style", json!({"key":"fontSize","value":"16"}))
            .is_err()
    );
    assert_eq!(t.danmaku_font_size(), 26.);
    press(&mut t, "字号");
    assert_eq!(t.danmaku_font_size(), 28.);
    press(&mut t, "滚动");
    assert!(t.danmaku(5250).is_empty());
    t.handle("tracks.style", json!({"key":"fontSize","value":-1}))
        .unwrap();
    assert_eq!(t.danmaku_font_size(), 14.);
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert_eq!(t.danmaku(5250)[0], initial);
}

#[tokio::test]
async fn default_off_chapters_only_then_enable_tracks_and_clear() {
    let (_dir, mut t) = fixture(json!({})).await;
    t.open("BV1FIXTURE001", "1000");
    assert!(t.poll());
    settle(&mut t).await;
    assert!(t.catalog.idle() && t.lyrics.idle() && t.chapters.idle() && t.comments.idle());
    assert!(t.subtitle(0).is_empty() && t.danmaku(1500).is_empty());

    press(&mut t, "章节");
    settle(&mut t).await;
    assert!(has_seek(&t, 45_000) && has_seek(&t, 165_000));
    assert!(t.catalog.idle() && t.lyrics.idle());

    press(&mut t, "字幕与歌词");
    press(&mut t, "弹幕");
    settle(&mut t).await;
    assert_eq!(t.primary, Some(Choice::Online(0)));
    let opening = t.subtitle(0);
    assert!(!opening.is_empty());
    assert_eq!(opening, t.subtitle(5199));
    assert_eq!(t.subtitle(5200), "");
    assert!(!t.subtitle(5400).is_empty());
    assert!(t.danmaku(1499).is_empty());
    let first = t.danmaku(1500);
    assert_eq!(first[0].3, 0xd9ffffff);
    assert!(first[0].1 > t.danmaku(3000)[0].1);
    assert_eq!(first, t.danmaku(1500));

    press(&mut t, "延后");
    assert_eq!(t.subtitle(499), "");
    assert_eq!(t.subtitle(500), opening);
    press(&mut t, "逐句查看");
    assert!(has_seek(&t, 5900));
    assert!(has_seek(&t, 45_000)); // Chapter starts ignore subtitle offset.
    press(&mut t, "复位");
    press(&mut t, "提前");
    assert_eq!(t.subtitle(4700), "");
    assert!(has_seek(&t, 4900));

    press(&mut t, "弹幕设置");
    press(&mut t, "滚动");
    assert!(t.danmaku(1500).is_empty());
    // Fixed top comments fade in over 120 ms from their start time (8200 ms).
    assert_eq!(t.danmaku(8200)[0].3 & 0x00ff_ffff, 0x00fb_7299);
    assert_eq!(t.danmaku(8200)[0].3 >> 24, 0);
    assert_eq!(t.danmaku(8320)[0].3, 0xd9fb7299);
    press(&mut t, "弹幕");
    assert!(t.danmaku(8320).is_empty());
    t.clear();
    assert!(t.poll() && !t.poll());
    assert!(t.projection_json()["hasVideo"] == false && t.subtitle(0).is_empty());
    assert!(
        t.handle("tracks.subtitles", json!({"enabled":true}))
            .is_err()
    );
}

#[tokio::test]
async fn player_settings_patch_round_trips_through_native_host_and_another_part() {
    let (_dir, mut t) = fixture(json!({
        "showDanmaku":true,"showSubtitles":true,
        "danmaku":{"enabled":true,"opacity":0.4,"blockBottom":true}
    }))
    .await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert!(t.take_settings_patch().is_none());
    t.handle("tracks.danmaku", json!({"enabled":false}))
        .unwrap();
    for (key, value) in [
        ("opacity", 0.65),
        ("area", 0.75),
        ("speed", 1.3),
        ("fontSize", 26.),
    ] {
        t.handle("tracks.style", json!({"key":key,"value":value}))
            .unwrap();
    }
    for key in ["top", "scroll", "overlap"] {
        t.handle("tracks.style", json!({"key":key})).unwrap();
    }
    t.handle("tracks.primary", json!({"track":1})).unwrap();
    let patch = t.take_settings_patch().unwrap();
    assert_eq!(
        patch,
        json!({
            "danmaku":{
                "enabled":false,"opacity":0.65,"area":0.75,"speed":1.3,"fontSize":26.,
                "blockScroll":true,"blockTop":true,"blockBottom":true,"preventOverlap":false
            },
            "subtitlePreferredLan":"ai-zh"
        })
    );
    assert!(t.take_settings_patch().is_none());
    let saved = call(&t.host, "settings.update", patch.clone())
        .await
        .unwrap();
    assert_eq!(saved["danmaku"], patch["danmaku"]);
    assert_eq!(saved["showDanmaku"], true);
    assert_eq!(saved["showSubtitles"], true);
    let snapshot = call(&t.host, "app.getCoreSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(snapshot["settings"]["subtitlePreferredLan"], "ai-zh");
    t.apply_settings(&snapshot["settings"]);
    settle(&mut t).await;
    assert!(t.take_settings_patch().is_none());
    t.open("BV1FIXTURE001", "1001");
    settle(&mut t).await;
    assert_eq!(t.primary, Some(Choice::Online(1)));
    assert_eq!(t.danmaku_font_size(), 26.);
    assert!(!t.danmaku_enabled());
    t.handle("tracks.style", json!({"key":"opacity","value":0.65}))
        .unwrap();
    assert!(t.take_settings_patch().is_none());
    t.handle("tracks.primary", json!({"track":0})).unwrap();
    assert_eq!(
        t.take_settings_patch(),
        Some(json!({"subtitlePreferredLan":"zh-CN"}))
    );
    t.handle("tracks.danmaku", json!({})).unwrap();
    let enable = t.take_settings_patch().unwrap();
    assert_eq!(enable["danmaku"]["enabled"], true);
    assert!(enable.get("showDanmaku").is_none());
}

#[tokio::test]
async fn fresh_settings_override_open_and_cancel_old_requests_without_writing_back() {
    let (_dir, mut t) = fixture(json!({})).await;
    t.open("BV1FIXTURE001", "1000");
    // Even a completed older snapshot must not replace the one from App.
    tokio::task::yield_now().await;
    let all = json!({"showDanmaku":true,"showSubtitles":true,"showVideoChapters":true});
    t.apply_settings(&all);
    assert!(t.danmaku_enabled() && t.subtitles_enabled());
    assert!(matches!(t.catalog, Load::Loading(_)));
    t.apply_settings(&json!({"showVideoChapters":true}));
    settle(&mut t).await;
    assert!(t.comments.idle() && t.catalog.idle() && t.lyrics.idle());
    assert!(has_seek(&t, 45_000));
    assert!(t.subtitle(0).is_empty());
    t.apply_settings(&all);
    assert!(t.poll());
    settle(&mut t).await;
    assert!(!t.subtitle(0).is_empty() && !t.danmaku(1500).is_empty());
    t.apply_settings(&all);
    assert!(!t.poll());
    t.apply_settings(&json!({
        "showDanmaku":true,"danmaku":{"enabled":true,"opacity":0.4,"fontSize":24},
        "subtitleEnabled":true,"subtitlePreferredLan":"ai-zh","showVideoChapters":false
    }));
    settle(&mut t).await;
    assert_eq!(t.primary, Some(Choice::Online(1)));
    assert_eq!(t.danmaku(1500)[0].3, 0x66ffffff);
    assert_eq!(t.danmaku_font_size(), 24.);
    assert!(t.chapters.idle() && !has_seek(&t, 45_000));
    assert!(t.take_settings_patch().is_none());
    t.clear();
    t.apply_settings(&all);
    assert!(t.projection_json()["hasVideo"] == false && t.catalog.idle() && t.comments.idle());
}

#[tokio::test]
async fn local_caption_choices_survive_unrelated_snapshots_and_never_change_feature_switches() {
    let (_dir, mut t) = fixture(json!({"showSubtitles":true,"showDanmaku":true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    t.handle("tracks.secondary", json!({"track":1})).unwrap();
    t.handle("tracks.offset", json!({"ms":500})).unwrap();
    t.handle("tracks.lines", json!({"page":0})).unwrap();
    t.handle("tracks.showStyle", json!({"enabled":true}))
        .unwrap();
    let update = call(
        &t.host,
        "settings.update",
        json!({"danmaku":{"enabled":false}}),
    )
    .await
    .unwrap();
    t.apply_settings(&update);
    settle(&mut t).await;
    assert_eq!(t.secondary, Some(Choice::Online(1)));
    assert_eq!(t.offset_ms, 500);
    assert!(has_seek(&t, 500));
    assert!(!t.danmaku_enabled());
    t.handle("tracks.subtitles", json!({"enabled":false}))
        .unwrap();
    // Toggling subtitles off preserves primary/secondary tracks and offset for when turned back on.
    assert_eq!(
        (t.primary, t.secondary, t.offset_ms),
        (Some(Choice::Online(0)), Some(Choice::Online(1)), 500)
    );
    assert!(t.subtitle(500).is_empty());
    let update = call(
        &t.host,
        "settings.update",
        json!({"showVideoChapters":true}),
    )
    .await
    .unwrap();
    t.apply_settings(&update);
    settle(&mut t).await;
    assert!(t.chapters_enabled() && !t.subtitles_enabled());
    t.handle("tracks.chapters", json!({"enabled":false}))
        .unwrap();
    assert!(t.take_settings_patch().is_none());
    let off = call(&t.host, "settings.update", json!({"showSubtitles":false}))
        .await
        .unwrap();
    t.apply_settings(&off);
    let on = call(&t.host, "settings.update", json!({"showSubtitles":true}))
        .await
        .unwrap();
    t.apply_settings(&on);
    settle(&mut t).await;
    assert!(t.subtitles_enabled() && !t.chapters_enabled());
    assert!(t.take_settings_patch().is_none());
}

#[tokio::test]
async fn toolbar_toggles_and_reopen_follow_saved_settings_and_blocklist() {
    let (_dir, mut t) = fixture(json!({
        "showDanmaku": true, "showSubtitles": false, "danmaku": {"opacity": 0.4}
    }))
    .await;
    call(&t.host, "blocklist.addKeyword", json!({"pattern":"现场"}))
        .await
        .unwrap();
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert!(t.danmaku_enabled() && !t.subtitles_enabled());
    assert_eq!(t.danmaku(1500)[0].3, 0x66ffffff);
    assert!(t.danmaku(9200).is_empty());
    t.handle("tracks.danmaku", json!({})).unwrap();
    t.handle("tracks.subtitles", json!({})).unwrap();
    assert!(t.subtitles_enabled() && !t.danmaku_enabled());
    assert!(t.danmaku(1500).is_empty());
    assert!(
        t.handle("tracks.danmaku", json!({"enabled":"yes"}))
            .is_err()
    );
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert!(t.danmaku_enabled() && !t.subtitles_enabled());
    assert!(t.catalog.idle() && t.lyrics.idle());
}

#[tokio::test]
async fn reload_local_lyrics_and_recover_only_failed_remote_cues() {
    let (_dir, mut t) = fixture(json!({"showSubtitles": true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    let remote_line = t.subtitle(1000);
    assert!(!remote_line.is_empty());
    call(
        &t.host,
        "subtitles.local.save",
        json!({
            "videoId":"BV1FIXTURE001","partId":"1000","format":"srt",
            "cues":[{"text":"甲","fromMs":0,"toMs":1200}]
        }),
    )
    .await
    .unwrap();
    press(&mut t, "重新读取");
    settle(&mut t).await;
    assert_eq!(t.subtitle(1000), remote_line);
    press(&mut t, "本地歌词");
    assert_eq!(t.subtitle(1000), "甲");
    t.handle("tracks.secondary", json!({"track":0})).unwrap();
    assert!(t.take_settings_patch().is_none());
    assert_eq!(t.subtitle(1000), format!("甲\n{remote_line}"));
    if let Load::Ready(catalog) = &mut t.catalog {
        catalog.tracks[0].cues =
            Load::Error("request for https://example.org/?token=secret".into());
    }
    assert!(!t.projection_json().to_string().contains("token="));
    assert_eq!(t.subtitle(1000), "甲");
    press(&mut t, "重试");
    settle(&mut t).await;
    assert_eq!(t.subtitle(1000), format!("甲\n{remote_line}"));
}

#[tokio::test]
async fn settings_language_cue_switches_and_stale_part_requests() {
    let (_dir, mut t) = fixture(json!({
        "showSubtitles":true, "subtitlePreferredLan":"AI-ZH",
        "showDanmaku":true, "danmaku":{"enabled":false}, "showVideoChapters":true
    }))
    .await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert!(t.comments.idle());
    assert_eq!(t.primary, Some(Choice::Online(1)));
    assert!(t.catalog.get().unwrap().tracks[0].cues.idle());
    assert!(has_seek(&t, 45_000));
    t.handle("tracks.secondary", json!({"track":0})).unwrap();
    t.handle("tracks.primary", json!({"track":0})).unwrap();
    assert_eq!(t.secondary, None);
    assert!(t.handle("tracks.secondary", json!({"track":0})).is_err());
    assert!(t.handle("tracks.primary", json!({"track":99})).is_err());
    assert!(t.handle("tracks.lines", json!({"page":u64::MAX})).is_err());
    assert!(t.handle("tracks.unknown", json!({})).is_err());

    // Neither an outstanding cue load nor an old settings response can
    // install content after a quick part switch.
    t.open("BV1FIXTURE001", "1000");
    t.open("BV1FIXTURE001", "1001");
    settle(&mut t).await;
    assert!(!has_seek(&t, 45_000));
    assert_eq!(t.primary, Some(Choice::Online(1)));
    assert!(!t.subtitle(0).is_empty());
    t.open("BV1FIXTURE001", "1000");
    t.clear();
    tokio::task::yield_now().await;
    assert!(t.poll() && !t.poll() && t.projection_json()["hasVideo"] == false);
}

#[tokio::test]
async fn local_lyrics_translation_survive_online_error_with_retry() {
    let (_dir, mut t) = fixture(json!({"showSubtitles":true})).await;
    // Text storage allows arbitrary local part keys. The online player
    // requires a positive numeric CID and will return an actual host error.
    call(
        &t.host,
        "subtitles.local.save",
        json!({
            "videoId":"BV1FIXTURE001","partId":"offline","format":"lrc","label":"测试",
            "cues":[{"text":"甲","fromMs":1000,"toMs":3000}],
            "secondaryCues":[{"text":"A","fromMs":1200,"toMs":2300}],
        }),
    )
    .await
    .unwrap();
    t.open("BV1FIXTURE001", "offline");
    settle(&mut t).await;
    assert!(matches!(t.catalog, Load::Error(_)));
    assert_eq!(t.subtitle(999), "");
    assert_eq!(t.subtitle(1000), "甲");
    assert_eq!(t.subtitle(1200), "甲\nA");
    assert_eq!(t.subtitle(2300), "甲");
    assert_eq!(t.subtitle(3000), "");
    press(&mut t, "重试");
    settle(&mut t).await;
    assert!(matches!(t.catalog, Load::Error(_)));
    assert_eq!(t.subtitle(1200), "甲\nA");
    press(&mut t, "关闭双语");
    assert_eq!(t.subtitle(1200), "甲");
    press(&mut t, "字幕与歌词");
    assert_eq!(t.subtitle(1200), "");
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert!(t.local().is_none());
    assert_eq!(t.primary, Some(Choice::Online(0)));
}

#[test]
fn cue_boundaries_gaps_and_nested_overlaps() {
    let mut items = vec![json!({"fromMs": 10,"toMs":100,"text":"outer"})];
    for ms in (20..40).rev() {
        items.push(json!({"fromMs":ms,"toMs":ms+1,"text":"inner"}));
    }
    let cues = Cues::new(serde_json::from_value(Value::Array(items)).unwrap()).unwrap();
    assert_eq!(cues.at(9), "");
    assert_eq!(cues.at(10), "outer");
    assert_eq!(cues.at(39), "inner");
    assert_eq!(cues.at(40), "outer");
    assert_eq!(cues.at(100), "");
    assert_eq!(cues.at(u64::MAX), "");
    assert_eq!(cues.at(20), "inner");
}

fn filter_policy() -> danmaku::Filter {
    let owner = crate::script::Script::new().unwrap().program();
    let plan:Value=owner.tracks(&json!({"type":"sync",
        "selection":{"primary":null,"secondary":null,"page":null,"offset":0},
        "resources":{"catalog":"idle","lyrics":"idle","chapters":"idle","comments":"idle",
            "tracks":[],"local":false,"bilingual":false},
        "preferences":{"language":"zh-CN","chapters":false,"subtitles":false,"danmaku":true,"showDanmaku":true},
        "chapterResult":null})).unwrap();
    serde_json::from_value(plan["filter"].clone()).unwrap()
}

#[test]
fn danmaku_filtering_modes_duration_and_density() {
    let page = json!({"items":[
        {"timeMs":1500,"mode":4,"text":"下","color":"#abcdef"},
        {"timeMs":1000,"mode":1,"text":"左","color":"#000000"},
        {"timeMs":1000,"mode":5,"text":"上","color":"#ABCDEF"},
        {"timeMs":1000,"mode":6,"text":"右","color":"#123456"},
        {"timeMs":1000,"mode":1,"text":"blocked.*"},
        {"timeMs":1000,"mode":1,"text":"spoiler123"},
        {"timeMs":1000,"mode":7,"text":"script"}
    ]});
    let mut stream = Stream::parse(
        &page,
        &json!({"keywords":[
            {"pattern":"Blocked.*"},{"pattern":"spoiler[0-9]+","isRegex":true}
        ]}),
        filter_policy(),
    )
    .unwrap();
    let mut style = Style::read(&json!({"opacity":0.5}));
    stream.layout(style, true);
    let frame = stream.at(2000);
    assert_eq!(frame.len(), 4);
    assert_eq!(frame[0].3, 0x80000000);
    assert_eq!(frame[1].3, 0x80abcdef);
    assert_eq!(frame[1].1, 0.5);
    assert!(frame[0].1 > frame[2].1);
    assert!(frame[1].2 < frame[3].2);
    for (_, x, y, _) in &frame {
        assert!((0.0..=1.0).contains(x) && (0.0..=1.0).contains(y));
    }
    assert_eq!(stream.at(4999).len(), 4);
    assert_eq!(stream.at(5000).len(), 3);
    assert_eq!(stream.at(5500).len(), 2);
    assert!(stream.at(8500).is_empty());
    assert_eq!(stream.at(2000), frame);
    style.speed = 1.5;
    style.top = false;
    stream.layout(style, false);
    assert_eq!(stream.at(2000).len(), 3);
    assert!(stream.at(6000).is_empty());

    let burst = vec![json!({"timeMs":0,"mode":1,"text":"弹幕"}); 100];
    let mut dense = Stream::parse(&json!({"items":burst}), &json!({}), filter_policy()).unwrap();
    dense.layout(Style::read(&json!({"area":0.25})), false);
    let visible = dense.at(1);
    assert_eq!(visible.len(), 2);
    assert_ne!(visible[0].2, visible[1].2);
}

fn submit(t: &mut Tracks, action: Action, input: &str) -> Result<()> {
    match action {
        Action::Confirm(_, next) => submit(t, *next, input),
        Action::Input { submit: next, .. } => {
            let Action::Run(method, mut payload) = *next else {
                panic!("missing submit action")
            };
            assert_eq!(payload["input"], "$input");
            payload["input"] = json!(input);
            t.handle(method, payload)
        }
        Action::Run(method, payload) => t.handle(method, payload),
        _ => panic!("not a lyric control"),
    }
}

async fn enter(t: &mut Tracks, label: &str, input: &str) {
    let control = action(t, label);
    submit(t, control, input).unwrap();
    assert!(t.editor.busy());
    settle(t).await;
}

#[test]
fn lrc_timestamps_metadata_offsets_stops_and_translations() {
    let raw = concat!(
        "\u{feff}[ti:双语测试]\r\n[offset:500]\r\n",
        "[00:10.5][01:20.50]<00:10.5>甲\r\n",
        "[00:10.53]A\n[00:10.55]B\n[00:12.050]\n",
        "[00:00.20]序\n[00:06.123]乙"
    );
    let doc = format::parse(raw, "未命名").unwrap();
    assert_eq!(doc.label, "双语测试");
    assert_eq!(doc.format, "lrc");
    let intervals: Vec<_> = doc
        .cues
        .iter()
        .map(|c| (c.from_ms, c.to_ms, c.text.as_str()))
        .collect();
    assert_eq!(
        intervals,
        [
            (0, 5623, "序"),
            (5623, 10_000, "乙"),
            (10_000, 11_550, "甲"),
            (80_000, 85_000, "甲")
        ]
    );
    assert_eq!(doc.translations.len(), 1);
    assert_eq!(doc.translations[0].text, "A / B");
    assert_eq!(doc.translations[0].to_ms, 11_550);
    let doc = format::parse("[00:01:05]甲\n[offset:-100]", "local").unwrap();
    assert_eq!(doc.cues[0].from_ms, 1150);
}

#[test]
fn single_line_editor_handles_flat_lrc_and_escaped_srt() {
    let doc = format::parse_paste("[ti:测试][offset:50][00:01][00:04]甲[00:01]A[00:02]乙").unwrap();
    assert_eq!(doc.label, "测试");
    assert_eq!(
        doc.cues
            .iter()
            .map(|c| (c.from_ms, c.text.as_str()))
            .collect::<Vec<_>>(),
        [(950, "甲"), (1950, "乙"), (3950, "甲")]
    );
    assert_eq!(doc.translations[0].text, "A");
    let doc = format::parse_paste(r"1\n00:00:01,000 --> 00:00:02,000\n甲\n乙").unwrap();
    assert_eq!(doc.cues[0].text, "甲\n乙");
    assert!(format::parse_paste("100:00:01,000 --> 00:00:02,000甲").is_err());
    assert!(
        matches!(format::parse_paste(&"a".repeat(16_384)), Err(reason) if reason.contains("截断"))
    );
}

#[test]
fn srt_markup_and_size_validation() {
    let raw = concat!(
        "\u{feff}1\r\n00:00:01,250 --> 00:00:04,500 align:center\r\n",
        "{\\an8}<b>甲 &amp; 乙</b>\r\n<i>文本 &lt;x&gt;</i>\r\n \r\n",
        "00:01:00.000 --> 00:01:00.020\n尾"
    );
    let doc = format::parse(raw, "test").unwrap();
    assert_eq!(doc.format, "srt");
    assert_eq!(doc.cues[0].text, "甲 & 乙\n文本 <x>");
    assert_eq!((doc.cues[0].from_ms, doc.cues[0].to_ms), (1250, 4500));
    assert_eq!(doc.cues[1].to_ms, 60_200);
    for bad in [
        "",
        "普通文本",
        "[01:60]无效",
        "[01:00]",
        "00:00:04,000 --> 00:00:01,000\n倒序",
    ] {
        assert!(format::parse(bad, "test").is_err());
    }
    assert!(format::parse(&format!("[00:00]{}", "字".repeat(501)), "test").is_err());
    assert!(format::parse(&"a".repeat(1_048_577), "test").is_err());
}

#[tokio::test]
async fn paste_edit_retime_and_remove_with_online_fallback() {
    let (_dir, mut t) = fixture(json!({"showSubtitles":true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    let online = t.subtitle(1200);
    let paste = action(&t, "粘贴歌词");
    submit(
        &mut t,
        paste.clone(),
        "[ti:测试]\n[00:01.00]甲\n[00:01.00]A\n[00:03.00]乙",
    )
    .unwrap();
    assert!(submit(&mut t, paste, "[00:00]重复提交").is_err());
    assert_eq!(t.subtitle(1200), online);
    settle(&mut t).await;
    assert_eq!(t.subtitle(1200), "甲\nA");
    assert!(matches!(action(&t, "粘贴歌词"), Action::Confirm(..)));
    press(&mut t, "逐句编辑");
    let stale = action(&t, "改词");
    assert!(matches!(&stale, Action::Input { initial, .. } if initial == "甲"));
    enter(&mut t, "改词", "甲改").await;
    assert!(submit(&mut t, stale, "过时操作").is_err());
    enter(&mut t, "译文", "B").await;
    enter(&mut t, "改名", "本地测试").await;
    assert!(matches!(action(&t, "校时"), Action::Input { initial, .. }
        if initial == "00:00:01,000 --> 00:00:03,000"));
    enter(&mut t, "校时", "00:00:01,500 --> 00:00:02,750").await;
    assert_eq!(t.subtitle(1499), "");
    assert_eq!(t.subtitle(1500), "甲改\nB");
    assert_eq!(t.subtitle(2750), "");
    let stored = t.media.stored(&t.host).await.unwrap().unwrap();
    assert_eq!(stored.label, "本地测试");
    assert_eq!(stored.secondary_cues[0].from_ms, 1500);
    assert_eq!(stored.secondary_cues[0].to_ms, 2750);

    enter(&mut t, "校时", "00:00:03,000 --> 00:00:02,000").await;
    assert_eq!(t.subtitle(1500), "甲改\nB");
    assert!(
        matches!(action(&t, "重试"), Action::Input { initial, .. } if initial.contains("03,000"))
    );
    enter(&mut t, "重试", "00:00:01,500 --> 00:00:02,500").await;
    assert_eq!(t.subtitle(2500), "");
    enter(&mut t, "译文", "").await;
    assert_eq!(t.subtitle(1500), "甲改");
    assert_eq!(t.secondary, None);
    enter(&mut t, "译文", "C").await;
    assert_eq!(t.subtitle(1500), "甲改\nC");
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    assert_eq!(t.subtitle(1500), "甲改\nC");
    assert!(matches!(action(&t, "移除"), Action::Confirm(..)));
    enter(&mut t, "移除", "").await;
    assert_eq!(t.subtitle(1200), online);
    assert!(t.media.stored(&t.host).await.unwrap().is_none());
    assert!(matches!(action(&t, "粘贴歌词"), Action::Input { .. }));
}

#[tokio::test]
async fn file_import_export_preserves_offset_pairing_and_existing_files() {
    let (dir, mut t) = fixture(json!({"showSubtitles":true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    let source = dir.path().join("片段.SRT");
    let body = "1\n00:00:01,235 --> 00:00:03,000\n甲";
    std::fs::write(&source, body).unwrap();
    enter(&mut t, "导入文件", source.to_str().unwrap()).await;
    assert_eq!(t.local().unwrap().label, "片段");
    press(&mut t, "逐句编辑");
    enter(&mut t, "译文", "A").await;
    press(&mut t, "延后");
    let path = dir.path().join("export.lrc");
    enter(&mut t, "导出 .lrc", path.to_str().unwrap()).await;
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("[00:01.735]甲\n[00:01.735]A\n[00:03.50]"));
    let reloaded = format::parse(&saved, "test").unwrap();
    assert_eq!(reloaded.cues[0].from_ms, 1735);
    assert_eq!(reloaded.translations[0].to_ms, 3500);
    press(&mut t, "复位");
    enter(&mut t, "导出 .lrc", path.to_str().unwrap()).await;
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
    assert!(matches!(action(&t, "重试"), Action::Input { .. }));
    enter(&mut t, "粘贴歌词", "格式错误").await;
    assert_eq!(t.subtitle(1500), "甲\nA");
    assert_eq!(std::fs::read_to_string(&source).unwrap(), body);
    assert_eq!(
        t.media.stored(&t.host).await.unwrap().unwrap().format,
        "srt"
    );
}

#[tokio::test]
async fn stale_dialog_cannot_write_another_part_or_overwrite_newer_native_data() {
    let (_dir, mut t) = fixture(json!({"showSubtitles":true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    let stale = action(&t, "粘贴歌词");
    t.open("BV1FIXTURE001", "1001");
    settle(&mut t).await;
    assert!(submit(&mut t, stale, "[00:00]甲").is_err());
    assert!(t.media.stored(&t.host).await.unwrap().is_none());
    let stale = action(&t, "粘贴歌词");
    call(
        &t.host,
        "subtitles.local.save",
        json!({
            "videoId":"BV1FIXTURE001","partId":"1001","format":"lrc",
            "cues":[{"text":"乙","fromMs":0,"toMs":1000}],
        }),
    )
    .await
    .unwrap();
    submit(&mut t, stale, "[00:00]甲").unwrap();
    settle(&mut t).await;
    assert_eq!(
        t.media.stored(&t.host).await.unwrap().unwrap().cues[0].text,
        "乙"
    );
    assert!(
        t.projection_json()["editorNotice"]
            .as_str()
            .is_some_and(|message| message.contains("更改"))
    );
    assert_eq!(t.local().unwrap().primary.at(0), "乙");
}

#[tokio::test]
async fn subtitle_toggle_preserves_track_selection_and_offset() {
    let (_dir, mut t) = fixture(json!({"showSubtitles": true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    t.handle("tracks.primary", json!({"track": 1})).unwrap();
    t.handle("tracks.secondary", json!({"track": 0})).unwrap();
    t.handle("tracks.offset", json!({"ms": 500})).unwrap();
    let active_text = t.subtitle(600);
    assert!(!active_text.is_empty());

    t.handle("tracks.subtitles", json!({"enabled": false}))
        .unwrap();
    assert!(!t.subtitles_enabled());
    assert!(t.subtitle(600).is_empty());
    assert_eq!(t.primary, Some(Choice::Online(1)));
    assert_eq!(t.secondary, Some(Choice::Online(0)));
    assert_eq!(t.offset_ms, 500);

    t.handle("tracks.subtitles", json!({"enabled": true}))
        .unwrap();
    assert!(t.subtitles_enabled());
    assert_eq!(t.primary, Some(Choice::Online(1)));
    assert_eq!(t.secondary, Some(Choice::Online(0)));
    assert_eq!(t.offset_ms, 500);
    assert_eq!(t.subtitle(600), active_text);
}

#[tokio::test]
async fn subtitle_lines_emit_all_cues_for_full_search() {
    let (_dir, mut t) = fixture(json!({"showSubtitles": true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    let mut lrc = String::new();
    for i in 0..25 {
        lrc.push_str(&format!("[00:{:02}.00]第{}句台词\n", i * 2, i + 1));
    }
    enter(&mut t, "粘贴歌词", &lrc).await;
    t.handle("tracks.lines", json!({"page": 0})).unwrap();
    let proj = t.projection_json();
    let rows: Vec<_> = proj["cues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["text"].as_str())
        .collect();
    assert_eq!(rows.len(), 25);
    assert_eq!(rows[0], "第1句台词");
    assert_eq!(rows[24], "第25句台词");
}

#[test]
fn scrolling_danmaku_enters_and_exits_fully_outside_edges_and_fixed_fades() {
    let page = json!({
        "items": [
            {"timeMs": 1000, "mode": 1, "color": "#ffffff", "text": "这是一条足够长的滚动弹幕"},
            {"timeMs": 1000, "mode": 6, "color": "#66ccff", "text": "逆向弹幕测试"},
            {"timeMs": 2000, "mode": 5, "color": "#fb7299", "text": "顶部固定弹幕"}
        ]
    });
    let mut stream = danmaku::Stream::parse(&page, &json!([]), filter_policy()).unwrap();
    let style = danmaku::Style::read(&json!({
        "opacity": 0.85, "speed": 1.0, "fontSize": 20.0, "area": 1.0
    }));
    stream.layout(style, false);

    // At exact start (age == 0), scroll enters completely past right edge
    // (> 1.0 + half_width) and reverse enters completely past left edge (< -half_width).
    // "这是一条足够长的滚动弹幕" = 12 CJK chars -> half_width = 0.30.
    // "逆向弹幕测试" = 6 CJK chars -> half_width = 0.15.
    let start = stream.at(1000);
    let scroll_start = start.iter().find(|d| d.0.contains("滚动弹幕")).unwrap();
    assert!(scroll_start.1 > 1.30, "scroll start x={}", scroll_start.1);
    let rev_start = start.iter().find(|d| d.0.contains("逆向弹幕")).unwrap();
    assert!(rev_start.1 < -0.15, "reverse start x={}", rev_start.1);

    // Right before scroll_ms (7500 ms), scroll has exited completely past left edge
    // (< -half_width) and reverse has exited completely past right edge (> 1.0 + half_width).
    let end = stream.at(8499);
    let scroll_end = end.iter().find(|d| d.0.contains("滚动弹幕")).unwrap();
    assert!(scroll_end.1 < -0.30, "scroll end x={}", scroll_end.1);
    let rev_end = end.iter().find(|d| d.0.contains("逆向弹幕")).unwrap();
    assert!(rev_end.1 > 1.15, "reverse end x={}", rev_end.1);

    // Top fixed comment fades in over 120 ms and fades out over the final 120 ms of its 4000 ms life.
    let top_alpha = |at: u64| {
        stream
            .at(at)
            .into_iter()
            .find(|d| d.0 == "顶部固定弹幕")
            .map(|d| d.3 >> 24)
    };
    let a0 = top_alpha(2000).unwrap();
    let a_mid_in = top_alpha(2060).unwrap();
    let a_full = top_alpha(2120).unwrap();
    let a_mid_out = top_alpha(5940).unwrap();
    assert_eq!(a0, 0);
    assert!(a_mid_in > 0 && a_mid_in < a_full);
    assert_eq!(a_full, 0xd9);
    assert!(a_mid_out > 0 && a_mid_out < a_full);
    assert!(top_alpha(6000).is_none());
}

#[tokio::test]
async fn stale_export_reloads_native_revision_before_creating_the_file() {
    let (dir, mut t) = fixture(json!({"showSubtitles":true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    enter(&mut t, "粘贴歌词", "[00:00.00]旧内容").await;
    let export = action(&t, "导出 .lrc");
    let path = dir.path().join("stale.lrc");
    call(
        &t.host,
        "subtitles.local.save",
        json!({
            "videoId":"BV1FIXTURE001","partId":"1000","format":"lrc",
            "cues":[{"text":"新内容","fromMs":0,"toMs":1000}]
        }),
    )
    .await
    .unwrap();
    submit(&mut t, export, path.to_str().unwrap()).unwrap();
    settle(&mut t).await;
    assert!(!path.exists());
    assert_eq!(t.subtitle(0), "新内容");
    assert!(
        t.projection_json()["editorNotice"]
            .as_str()
            .is_some_and(|message| message.contains("更改"))
    );
    assert!(t.take_settings_patch().is_none());
}

#[tokio::test]
async fn owner_rejects_lossy_track_keys_and_preserves_explicit_toggles() {
    let (_dir, mut t) = fixture(json!({"showSubtitles":true,"showDanmaku":true})).await;
    t.open("BV1FIXTURE001", "1000");
    settle(&mut t).await;
    let original = t.primary;
    assert!(
        t.handle("tracks.primary", json!({"track":u64::MAX}))
            .is_err()
    );
    assert!(
        t.handle("tracks.secondary", json!({"track":"/private/example"}))
            .is_err()
    );
    assert!(t.handle("tracks.danmaku", json!({"enabled":null})).is_err());
    assert_eq!(t.primary, original);
    assert!(t.take_settings_patch().is_none());
    t.handle("tracks.danmaku", json!({"enabled":false}))
        .unwrap();
    assert_eq!(
        t.take_settings_patch().unwrap()["danmaku"]["enabled"],
        false
    );
    t.handle("tracks.danmaku", json!({"enabled":false}))
        .unwrap();
    assert!(t.take_settings_patch().is_none());
    assert!(!t.should_flush(true, true).unwrap());
    assert!(t.should_flush(false, true).unwrap());
}


#[tokio::test]
async fn opening_a_part_observes_the_owner_while_a_subtitle_write_is_outstanding() {
    let (_dir, mut tracks) = fixture(json!({"showSubtitles":false})).await;
    let _: Value = tracks
        .program
        .session(&json!({"op":"stage","origin":{"kind":"tracks"},"patch":{"showSubtitles":true}}))
        .unwrap();
    let work: Value = tracks.program.session(&json!({"op":"next"})).unwrap();
    tracks.open("BV1FIXTURE001", "1000");
    tracks.open("BV1FIXTURE001", "1001");
    settle(&mut tracks).await;
    assert!(tracks.subtitles_enabled());
    assert_eq!(
        call(&tracks.host, "app.getCoreSnapshot", json!({}))
            .await
            .unwrap()["settings"]["showSubtitles"],
        false
    );
    #[derive(serde::Deserialize)]
    struct ResultView {
        display: crate::bindings::view::Presentation,
    }
    let receipt: ResultView = tracks
        .program
        .session(&json!({"op":"finish","id":work["id"],"settings":null}))
        .unwrap();
    tracks.apply_display(&receipt.display);
    settle(&mut tracks).await;
    assert!(!tracks.subtitles_enabled());
    assert!(tracks.take_settings_patch().is_none());
}
