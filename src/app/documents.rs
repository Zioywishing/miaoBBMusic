//! User-initiated documents go through the Android system picker. The
//! existing NativeHost and timed-text APIs only see app-private files.
use super::*;
use std::sync::atomic::{AtomicI64, Ordering};

static NEXT: AtomicI64 = AtomicI64::new(1);
pub(super) struct Pending {
    request: i64,
    generation: u64,
    phase: Phase,
}
enum Phase {
    Choosing(Action),
    Controller(u64),
    Processing {
        path: PathBuf,
        method: &'static str,
        export: bool,
    },
    Saving(PathBuf),
}
impl Pending {
    fn cleanup(&self) {
        if let Phase::Processing { path, .. } | Phase::Saving(path) = &self.phase {
            let _ = std::fs::remove_file(path);
        }
    }
}
impl App {
    pub(super) fn controller_open_document(&mut self, ticket: u64) {
        if self.platform.uses_native_document_picker() {
            self.controller_dialog(ticket, None);
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            let result = (|| -> Result<_> {
                let Some(src) = super::desktop_store::pick_desktop_file(None)? else {
                    return Ok(None);
                };
                let path = self.path.join(format!("mbx-picked-{ticket}.txt"));
                std::fs::copy(src, &path)?;
                Ok(Some(path))
            })();
            self.controller_document_result(ticket, result.map_err(|e| e.to_string()));
        }
    }
    pub(super) fn controller_save_document(&mut self, ticket: u64, path: PathBuf, name: String) {
        if self.platform.uses_native_document_picker() {
            self.controller_dialog(ticket, Some((path, name)));
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            let result = (|| -> Result<_> {
                let Some(dest) = super::desktop_store::pick_desktop_file(Some(&name))? else {
                    return Ok(None);
                };
                std::fs::copy(path, &dest)?;
                Ok(Some(dest))
            })();
            self.controller_document_result(ticket, result.map_err(|e| e.to_string()));
        }
    }
    fn controller_dialog(&mut self, ticket: u64, save: Option<(PathBuf, String)>) {
        if self.document.is_some() || self.mutation.is_some() {
            self.controller_document_result(ticket, Err("请先完成当前文件操作".into()));
            return;
        }
        let request = NEXT.fetch_add(1, Ordering::Relaxed);
        let result = match save {
            Some((path, name)) => self.platform.save_document(request, &path, &name),
            None => self.platform.open_document(request, "controller"),
        };
        match result {
            Ok(()) => {
                self.document = Some(Pending {
                    request,
                    generation: self.generation,
                    phase: Phase::Controller(ticket),
                })
            }
            Err(error) => self.controller_document_result(ticket, Err(error)),
        }
    }

    pub(super) fn pick_document(&mut self, engine: &mut UiEngine, submit: &Action) -> bool {
        let Action::Run(method, v) = submit else {
            return false;
        };
        let kind = match *method {
            "library.importJson" => Some("json"),
            "tracks.lyrics" if v["op"] == "file" => Some("lyrics"),
            "tracks.lyrics" if v["op"] == "export" => None,
            "library.exportJson" | "library.exportM3u8" => None,
            _ => return false,
        };
        if self.document.is_some() || self.mutation.is_some() {
            self.notify("请先完成当前操作");
            return true;
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        if let Some(kind) = kind {
            match self.platform.open_document(id, kind) {
                Ok(()) => {
                    self.document = Some(Pending {
                        request: id,
                        generation: self.generation,
                        phase: Phase::Choosing(submit.clone()),
                    })
                }
                Err(e) => self.notify(e),
            }
        } else {
            let extension = match *method {
                "tracks.lyrics" => "lrc",
                "library.exportM3u8" => "m3u8",
                _ => "json",
            };
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
            let path = self.path.join(format!("MiaoBili-{stamp}-{id}.{extension}"));
            self.start_document(engine, id, submit.clone(), path, true);
        }
        true
    }
    fn start_document(
        &mut self,
        engine: &mut UiEngine,
        id: i64,
        mut action: Action,
        path: PathBuf,
        export: bool,
    ) {
        let Action::Run(method, ref mut data) = action else {
            return;
        };
        data[if method == "tracks.lyrics" {
            "input"
        } else {
            "path"
        }] = path.to_string_lossy().as_ref().into();
        let pending = Pending {
            request: id,
            generation: self.generation,
            phase: Phase::Processing {
                path,
                method,
                export,
            },
        };
        if method == "tracks.lyrics" {
            if let Err(e) = self.tracks.handle(method, data.take()) {
                pending.cleanup();
                self.notify(e);
                return;
            }
            self.invalidate();
        } else if self.mutation.is_some() {
            pending.cleanup();
            self.notify("已有操作正在进行，请重试");
            return;
        } else {
            self.dispatch(engine, action);
        }
        self.document = Some(pending);
    }
    pub(super) fn poll_document(&mut self) {
        #[cfg(target_os = "android")]
        if let Some(Pending {
            phase:
                Phase::Processing {
                    method: "tracks.lyrics",
                    ..
                },
            ..
        }) = &self.document
            && let Some(done) = self.tracks.file_result()
        {
            self.processed_document("tracks.lyrics", done);
        }
    }
    pub(super) fn processed_document(
        &mut self,
        method: &str,
        result: std::result::Result<(), String>,
    ) -> bool {
        let Some(Pending {
            phase: Phase::Processing { method: m, .. },
            ..
        }) = &self.document
        else {
            return false;
        };
        if method != *m {
            return false;
        }
        let pending = self.document.take().unwrap();
        if let Err(error) = result {
            pending.cleanup();
            self.notify(error);
            return true;
        }
        if let Phase::Processing {
            path, export: true, ..
        } = &pending.phase
        {
            if self.generation == pending.generation && path.is_file() {
                self.save_document(path.clone());
            } else {
                pending.cleanup();
            }
            return true;
        }
        pending.cleanup();
        false
    }
    pub(super) fn save_document(&mut self, path: PathBuf) {
        if self.document.is_some() {
            self.notify("请先完成当前文件操作");
            return;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        match self.platform.save_document(id, &path, &name) {
            Ok(()) => {
                self.document = Some(Pending {
                    request: id,
                    generation: self.generation,
                    phase: Phase::Saving(path),
                })
            }
            Err(e) => {
                let _ = std::fs::remove_file(path);
                self.notify(e)
            }
        }
    }
    pub(crate) fn document_result(
        &mut self,
        engine: &mut UiEngine,
        id: i64,
        result: std::result::Result<Option<PathBuf>, String>,
    ) {
        if self.document.as_ref().is_none_or(|p| p.request != id) {
            #[cfg(target_os = "android")]
            if let Ok(Some(path)) = result {
                crate::android::documents::cleanup_stale_import(&path);
            }
            return;
        }
        let pending = self.document.take().unwrap();
        if let Phase::Controller(ticket) = pending.phase {
            self.controller_document_result(ticket, result);
            return;
        }
        match result {
            Ok(Some(path)) => match pending.phase {
                Phase::Choosing(action) if pending.generation == self.generation => {
                    self.start_document(engine, id, action, path, false)
                }
                Phase::Choosing(_) => {
                    let _ = std::fs::remove_file(path);
                }
                Phase::Saving(_) => {
                    pending.cleanup();
                    self.notify("文件已保存")
                }
                _ => pending.cleanup(),
            },
            Ok(None) => pending.cleanup(),
            Err(e) => {
                pending.cleanup();
                self.notify(e)
            }
        }
    }
}
