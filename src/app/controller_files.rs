//! A document request always starts with a user action. Only the native picker
//! sees paths. Read, write and cleanup use the same FIFO as controller storage.
use super::*;

const LIMIT: usize = 32 * 1024;
pub(crate) enum Dialog {
    Open(u64),
    Save(u64, PathBuf, String),
}
enum Phase {
    Open,
    Reading(mpsc::Receiver<Result<String>>),
    Writing(String, mpsc::Receiver<Result<PathBuf>>),
    Saving(PathBuf),
}
pub(super) struct Pending {
    ticket: u64,
    key: Key,
    phase: Phase,
}

fn file_name(name: &str) -> bool {
    name.len() <= 192
        && !name.starts_with('.')
        && name == name.trim()
        && name
            .chars()
            .all(|ch| ch.is_alphanumeric() || " ._()-（）".contains(ch))
        && matches!(name.rsplit_once('.'),Some((base,"json"|"txt"|"lrc"|"srt"|"vtt")) if !base.is_empty())
}
fn read_text(path: &Path) -> Result<String> {
    let mut text = String::new();
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut text)?;
    ensure!(
        text.len() <= LIMIT && !text.contains('\0'),
        "文件过大或包含二进制数据"
    );
    Ok(text)
}
fn write_text(path: &Path, text: &str) -> Result<()> {
    fs::create_dir_all(path.parent().context("导出目录不可用")?)?;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    if let Err(e) = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
    {
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}

impl Controllers {
    fn background(&self, job: impl FnOnce() + Send + 'static) -> Result<()> {
        self.worker
            .as_ref()
            .context("控制器已停用")?
            .tx
            .send(Work::Io(Box::new(job)))
            .map_err(|_| anyhow!("控制器线程已停止"))
    }
    fn discard(&self, path: PathBuf) {
        let _ = self.background(move || {
            let _ = fs::remove_file(path);
        });
    }
    fn file_event(&mut self, key: &Key, status: &str, contents: Option<String>) {
        self.emit(key, "file", json!({"status":status,"text":contents}));
    }
    pub(crate) fn begin_document(
        &mut self,
        request: &Request,
        dir: &Path,
    ) -> Result<Option<Dialog>> {
        ensure!(
            request.current() && request.gesture,
            "请通过插件按钮选择文件"
        );
        ensure!(self.document.is_none(), "请先完成当前文件操作");
        self.serial = self.serial.wrapping_add(1);
        let ticket = self.serial;
        let (phase, dialog) = if request.data["command"] == "open" {
            (Phase::Open, Some(Dialog::Open(ticket)))
        } else {
            let name = text(&request.data["name"]);
            let data = request.data["text"].as_str().context("导出内容无效")?;
            ensure!(file_name(name), "导出格式支持 JSON、TXT、LRC、SRT 和 VTT");
            ensure!(
                data.len() <= LIMIT && !data.contains('\0'),
                "导出内容超过 32 KiB 或格式无效"
            );
            // Do not join user-controlled path components, even after checking
            // the proposed display name. The picker receives that name separately.
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos();
            let ext = name.rsplit_once('.').unwrap().1;
            let path = dir
                .join("mbx3/controllers")
                .join("outgoing")
                .join(format!("{nonce}-{ticket}.{ext}"));
            let data = data.to_owned();
            let (tx, rx) = mpsc::channel();
            self.background(move || {
                let written = write_text(&path, &data).map(|_| path.clone());
                if tx.send(written).is_err() {
                    let _ = fs::remove_file(path);
                }
            })?;
            (Phase::Writing(name.into(), rx), None)
        };
        self.document = Some(Pending {
            ticket,
            key: request.key.clone(),
            phase,
        });
        Ok(dialog)
    }

    pub(crate) fn document_result(
        &mut self,
        ticket: u64,
        result: std::result::Result<Option<PathBuf>, String>,
    ) {
        if !self.document.as_ref().is_some_and(|p| {
            p.ticket == ticket && matches!(p.phase, Phase::Open | Phase::Saving(_))
        }) {
            return;
        }
        let mut doc = self.document.take().unwrap();
        if let Phase::Saving(path) = &doc.phase {
            self.discard(path.clone());
        }
        match result {
            Ok(Some(path)) if matches!(doc.phase, Phase::Open) => {
                let key = doc.key.clone();
                let (tx, rx) = mpsc::channel();
                if self
                    .background(move || {
                        if !key.cancelled.load(Ordering::Relaxed) {
                            let _ = tx.send(read_text(&path));
                        }
                        let _ = fs::remove_file(path);
                    })
                    .is_ok()
                {
                    doc.phase = Phase::Reading(rx);
                    self.document = Some(doc);
                } else {
                    self.file_event(&doc.key, "error", None);
                }
            }
            Ok(Some(_)) => self.file_event(&doc.key, "saved", None),
            Ok(None) => self.file_event(&doc.key, "cancelled", None),
            Err(_) => self.file_event(&doc.key, "error", None),
        }
    }

    pub(crate) fn poll_document(&mut self) -> Option<Dialog> {
        let mut doc = self.document.take()?;
        match &doc.phase {
            Phase::Reading(rx) => match rx.try_recv() {
                Ok(Ok(text)) => {
                    self.file_event(&doc.key, "opened", Some(text));
                    return None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => {
                    self.file_event(&doc.key, "error", None);
                    return None;
                }
            },
            Phase::Writing(name, rx) => match rx.try_recv() {
                Ok(Ok(path)) => {
                    if doc.key.cancelled.load(Ordering::Relaxed) {
                        self.discard(path);
                        return None;
                    }
                    let action = Dialog::Save(doc.ticket, path.clone(), name.clone());
                    doc.phase = Phase::Saving(path);
                    self.document = Some(doc);
                    return Some(action);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => {
                    self.file_event(&doc.key, "error", None);
                    return None;
                }
            },
            _ => {}
        }
        self.document = Some(doc);
        None
    }
    pub(super) fn clear_document(&mut self) {
        if let Some(doc) = self.document.take() {
            match doc.phase {
                Phase::Saving(path) => self.discard(path),
                Phase::Writing(_, rx) => {
                    let _ = self.background(move || {
                        if let Ok(Ok(path)) = rx.try_recv() {
                            let _ = fs::remove_file(path);
                        }
                    });
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn picker_accepts_only_simple_text_file_names() {
        for ok in [
            "练习 01.txt",
            "歌词.lrc",
            "字幕.srt",
            "字幕.vtt",
            "settings.json",
        ] {
            assert!(file_name(ok));
        }
        for bad in [
            "../../settings.json",
            "a\\b.txt",
            "evil.txt\n",
            "note.png",
            ".json",
            "foo.exe",
            " 练习.txt",
        ] {
            assert!(!file_name(bad));
        }
    }
}
