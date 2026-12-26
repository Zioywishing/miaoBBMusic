//! Text interchange for part-local lyrics. The host persists normalized
//! millisecond cues, not file paths or the user's original file contents.
use super::data::Cues;
use crate::model::Result;
use miaobb_native_core::domain::catalog::SubtitleCue;
use miaobb_native_core::infrastructure::storage::sqlite::{
    MAX_LOCAL_LYRICS_CUE_CHARS as MAX_CHARS, MAX_LOCAL_LYRICS_CUES as MAX_LINES,
    MAX_LOCAL_LYRICS_PAYLOAD_BYTES as MAX_BYTES, StoredLocalLyrics,
};
use regex::Regex;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::LazyLock,
};

pub(super) struct Document {
    pub label: String,
    pub format: String,
    pub cues: Vec<SubtitleCue>,
    pub translations: Vec<SubtitleCue>,
}

impl From<StoredLocalLyrics> for Document {
    fn from(item: StoredLocalLyrics) -> Self {
        Self {
            label: item.label,
            format: item.format,
            cues: item.cues,
            translations: item.secondary_cues,
        }
    }
}

pub(super) fn check_input(text: &str) -> Result<()> {
    if text.len() > MAX_BYTES {
        return Err("字幕文件不能超过 1 MB".into());
    }
    if text.contains('\0') {
        return Err("请使用 UTF-8 纯文本".into());
    }
    Ok(())
}

pub(super) fn check_line(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err("歌词内容不能为空".into());
    }
    if text.chars().count() > MAX_CHARS {
        return Err(format!("每句不能超过 {MAX_CHARS} 个字符"));
    }
    Ok(())
}

pub(super) fn import_file(name: &str) -> Result<Document> {
    let path = Path::new(name.trim());
    if !path.is_absolute() || !path.is_file() {
        return Err("请输入可读取的本地文件完整路径".into());
    }
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "lrc" | "srt" | "txt") {
        return Err("请选择 .lrc、.srt 或 .txt 文件".into());
    }
    let file = File::open(path).map_err(|_| "无法打开字幕文件，请检查读取权限")?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取字幕文件")?;
    if bytes.len() > MAX_BYTES {
        return Err("字幕文件不能超过 1 MB".into());
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| "请使用 UTF-8 编码的字幕文件")?;
    parse(
        raw,
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("本地歌词"),
    )
}

// The single-line LIM editor can remove pasted control characters. Preserve
// repeated timestamps while recovering distinct LRC lines from a flat paste.
// Explicit \n also works for SRT blocks and empty LRC end markers.
pub(super) fn parse_paste(raw: &str) -> Result<Document> {
    const LABEL: &str = "本地歌词";
    if raw.contains(['\r', '\n']) {
        return parse(raw, LABEL);
    }
    if raw.chars().count() == 16_384 {
        return Err("粘贴内容可能被截断，请使用文件导入".into());
    }
    if raw.contains(r"\n") {
        return parse(&raw.replace(r"\n", "\n"), LABEL);
    }
    if raw.contains("-->") {
        return Err(r"SRT 需要换行，请导入文件或用 \n 表示换行".into());
    }
    static MARK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[(?:[A-Za-z]+:[^\]]*|[0-9]{1,3}:[0-5][0-9](?:[.:][0-9]{1,3})?)\]").unwrap()
    });
    let mut expanded = String::new();
    let mut end = 0;
    let mut previous_time = false;
    for mark in MARK.find_iter(raw) {
        let body = &raw[end..mark.start()];
        let time = mark.as_str().as_bytes()[1].is_ascii_digit();
        expanded.push_str(body);
        if end > 0 && (!time || !previous_time || !body.trim().is_empty()) {
            expanded.push('\n');
        }
        expanded.push_str(mark.as_str());
        end = mark.end();
        previous_time = time;
    }
    expanded.push_str(&raw[end..]);
    parse(&expanded, LABEL)
}

pub(super) fn parse(raw: &str, label: &str) -> Result<Document> {
    check_input(raw)?;
    let text = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if text.trim().is_empty() {
        return Err("字幕文件内容为空".into());
    }
    let mut doc = Document {
        label: label.into(),
        format: "lrc".into(),
        cues: Vec::new(),
        translations: Vec::new(),
    };
    if text.lines().any(|s| s.contains("-->") && timing(s).is_ok()) {
        doc.format = "srt".into();
        parse_srt(&text, &mut doc)?;
    } else {
        parse_lrc(&text, &mut doc)?;
    }
    if doc.cues.is_empty() {
        return Err("未找到带时间轴的歌词，请使用 LRC 或 SRT 格式".into());
    }
    Ok(doc)
}

fn push(cues: &mut Vec<SubtitleCue>, from_ms: u64, end: u64, text: String) -> Result<()> {
    if cues.len() >= MAX_LINES {
        return Err(format!("每条字幕轨道最多支持 {MAX_LINES} 句"));
    }
    check_line(&text)?;
    cues.push(SubtitleCue {
        index: cues.len(),
        from_ms,
        to_ms: end.max(from_ms + 200),
        text,
    });
    Ok(())
}

fn parse_lrc(text: &str, doc: &mut Document) -> Result<()> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[([0-9]{1,3}):([0-5][0-9])(?:[.:]([0-9]{1,3}))?\]").unwrap()
    });
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<[0-9]{1,3}:[0-5][0-9](?:[.:][0-9]{1,3})?>").unwrap());
    let mut offset = 0i64;
    let mut entries = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some((tag, value)) = line
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.split_once(':'))
        {
            if tag.eq_ignore_ascii_case("ti") && !value.trim().is_empty() {
                doc.label = value.trim().to_owned();
                continue;
            }
            if tag.eq_ignore_ascii_case("offset") {
                offset = value
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| "LRC 偏移量必须是毫秒数")?
                    .clamp(-30_000, 30_000);
                continue;
            }
        }
        if !TAG.is_match(line) {
            continue;
        }
        let without_time = TAG.replace_all(line, "");
        let plain = WORD.replace_all(&without_time, "");
        let body = plain.trim();
        if !body.is_empty() {
            check_line(body)?
        }
        for cap in TAG.captures_iter(line) {
            // Bound amplification from multi-timestamp lines before cloning.
            if entries.len() >= MAX_LINES * 3 {
                return Err("LRC 时间标签过多".into());
            }
            let fraction = cap.get(3).map_or(0, |f| {
                f.as_str().parse::<u64>().unwrap() * 10u64.pow(3 - f.len() as u32)
            });
            let ms = cap[1].parse::<u64>().unwrap() * 60_000
                + cap[2].parse::<u64>().unwrap() * 1000
                + fraction;
            entries.push((ms, body.to_owned()));
        }
    }

    // Standard LRC positive offsets advance playback. The independent UI
    // delay is applied later, when sampling the resulting cue timeline.
    for (ms, _) in &mut entries {
        *ms = ms.saturating_add_signed(-offset);
    }
    entries.sort_by_key(|(ms, _)| *ms);
    let mut groups: Vec<(u64, String, Vec<String>)> = Vec::new();
    let mut stops = Vec::new();
    for (ms, text) in entries {
        if text.is_empty() {
            stops.push(ms);
        } else if let Some((start, _, translations)) = groups.last_mut()
            && ms - *start <= 50
        {
            translations.push(text);
        } else {
            groups.push((ms, text, Vec::new()));
        }
    }
    let mut iter = groups.into_iter().peekable();
    while let Some((from, text, translations)) = iter.next() {
        let next = iter.peek().map(|group| group.0);
        let explicit_end = stops.get(stops.partition_point(|&ms| ms <= from)).copied();
        let to = explicit_end
            .filter(|&end| next.is_none_or(|next| end <= next))
            .or(next)
            .unwrap_or(from + 5000);
        push(&mut doc.cues, from, to, text)?;
        if !translations.is_empty() {
            push(&mut doc.translations, from, to, translations.join(" / "))?;
        }
    }
    Ok(())
}

fn srt_ms(time: &str) -> Option<u64> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([0-9]{1,2}):([0-5][0-9]):([0-5][0-9])[.,]([0-9]{3})$").unwrap()
    });
    let cap = TIME.captures(time)?;
    let n = |i: usize| cap[i].parse::<u64>().unwrap();
    Some(((n(1) * 60 + n(2)) * 60 + n(3)) * 1000 + n(4))
}

pub(super) fn timing(line: &str) -> Result<(u64, u64)> {
    const INVALID: &str = "请使用 时:分:秒,毫秒 --> 时:分:秒,毫秒";
    let (start, end) = line.split_once("-->").ok_or(INVALID)?;
    let from = srt_ms(start.trim()).ok_or(INVALID)?;
    let to = end
        .split_whitespace()
        .next()
        .and_then(srt_ms)
        .ok_or(INVALID)?;
    if to < from {
        return Err("结束时间不能早于开始时间".into());
    }
    Ok((from, to))
}

pub(super) fn srt_stamp(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn parse_srt(text: &str, doc: &mut Document) -> Result<()> {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n[ \t]*\n+").unwrap());
    static MARKUP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\{\\[^}]*\}|</?[a-z][^>]*>").unwrap());
    for block in BREAK.split(text.trim()).filter(|s| !s.trim().is_empty()) {
        let mut lines = block.lines();
        let time = lines
            .by_ref()
            .take(3)
            .find(|line| line.contains("-->"))
            .ok_or("SRT 字幕缺少时间轴")?;
        let (from, end) = timing(time)?;
        let mut words = Vec::new();
        for line in lines {
            if line.contains("-->") && timing(line).is_ok() {
                return Err("请在 SRT 字幕段落之间保留空行".into());
            }
            let cleaned = MARKUP
                .replace_all(line, "")
                .replace("&nbsp;", " ")
                .replace("&quot;", "\"")
                .replace("&#39;", "'")
                .replace("&apos;", "'")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&");
            let cleaned = cleaned.trim();
            if !cleaned.is_empty() {
                words.push(cleaned.to_owned())
            }
        }
        if !words.is_empty() {
            push(&mut doc.cues, from, end, words.join("\n"))?;
        }
    }
    doc.cues.sort_by_key(|cue| cue.from_ms);
    Ok(())
}

fn lrc_stamp(ms: u64) -> String {
    let fraction = if ms % 10 == 0 {
        format!("{:02}", ms % 1000 / 10)
    } else {
        format!("{:03}", ms % 1000)
    };
    format!("[{:02}:{:02}.{}]", ms / 60_000, ms / 1000 % 60, fraction)
}

pub(super) fn export_lrc(
    label: &str,
    primary: &Cues,
    secondary: Option<&Cues>,
    delay: i64,
) -> String {
    let mut text = format!("[ti:{}]\n", label.replace(['\r', '\n', ']'], " ").trim());
    for (i, line) in primary.lines.iter().enumerate() {
        let stamp = lrc_stamp(line.from_ms.saturating_add_signed(delay));
        text.push_str(&format!(
            "{stamp}{}\n",
            line.text.replace(['\r', '\n'], " ")
        ));
        if let Some(second) = secondary {
            let translation = second.paired_text(line);
            if !translation.is_empty() && translation != line.text {
                text.push_str(&format!(
                    "{stamp}{}\n",
                    translation.replace(['\r', '\n'], " ")
                ));
            }
        }
        if primary
            .lines
            .get(i + 1)
            .is_none_or(|next| next.from_ms > line.to_ms)
        {
            text.push_str(&lrc_stamp(line.to_ms.saturating_add_signed(delay)));
            text.push('\n');
        }
    }
    text
}

pub(super) fn write_new(name: &str, content: &str) -> Result<()> {
    let path = Path::new(name.trim());
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lrc"))
    {
        return Err("请输入以 .lrc 结尾的完整文件路径".into());
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "文件已存在，请使用新文件名",
        _ => "无法创建文件，请检查路径和写入权限",
    })?;
    if file
        .write_all(content.as_bytes())
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err("写入歌词失败，请检查磁盘空间".into());
    }
    Ok(())
}
