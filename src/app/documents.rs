//! The owner VM chooses a workflow. Only the host can bind a path, match a
//! picker request to its original action, or settle a controller ticket.
use super::*;
use serde::Deserialize;
use std::sync::atomic::{AtomicI64, Ordering};

static NEXT: AtomicI64 = AtomicI64::new(1);
const INVALID: &str = "无法处理文件操作，请重试";

pub(super) struct Pending {
    request: i64,
    phase: Phase,
}

enum Phase {
    Choosing(Action, Target),
    Controller {
        ticket: u64,
        source: Option<PathBuf>,
    },
    Processing {
        file: Temporary,
        method: &'static str,
        operation: Option<u64>,
        export: bool,
    },
    Saving(Temporary),
}

// Ownership moves with the request, including Processing -> Saving. Neither
// desktop destinations nor controller-owned exports ever use this guard.
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[derive(Deserialize, serde::Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Target {
    Library,
    Lyrics,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Plan {
    Input {
        #[serde(default)]
        prompt: Option<String>,
    },
    Open { kind: String, target: Target },
    Export { extension: String, target: Target },
    ControllerOpen,
    ControllerSave,
    DesktopOpen,
    DesktopSave,
    Process,
    Save,
    Discard,
    Resume,
    Notice { message: String },
    Report,
}

fn pick_event(method: &str, data: &Value, native: bool, busy: bool) -> Value {
    let op = data["op"].as_str().filter(|s| {
        method == "tracks.lyrics" && s.len() <= 24 && s.bytes().all(|b| b.is_ascii_lowercase())
    });
    json!({"type":"pick","method":method,"op":op,"native":native,"busy":busy})
}

// MainActivity stores data in files/{native,fixtures}. LimDocuments stages
// imports in the sibling cache, never in the user-selected destination.
fn private_import(root: &Path, path: &Path) -> bool {
    let Some(app) = root.parent().and_then(Path::parent) else {
        return false;
    };
    let cache = app.join("cache");
    let Some(parent) = path.parent() else {
        return false;
    };
    let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
        return false;
    };
    ((parent == cache && name.starts_with("lim-import-")) || parent == cache.join("lim-subtitles"))
        && !cache.is_symlink()
        && !parent.is_symlink()
        && !path.is_symlink()
}

#[cfg(not(target_os = "android"))]
fn desktop_open(root: &Path) -> Result<Option<PathBuf>> {
    let Some(src) = super::desktop_store::pick_desktop_file(None)? else {
        return Ok(None);
    };
    let mut input = std::fs::File::open(src)?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    std::io::copy(&mut input, &mut file)?;
    Ok(Some(file.into_temp_path().keep()?))
}

#[cfg(not(target_os = "android"))]
fn copy_desktop(src: &Path, dest: &Path, approved: Option<&std::fs::Metadata>) -> Result<()> {
    let mut input = std::fs::File::open(src)?;
    let mut file =
        tempfile::NamedTempFile::new_in(dest.parent().ok_or_else(|| anyhow::anyhow!(INVALID))?)?;
    std::io::copy(&mut input, &mut file)?;
    file.as_file().sync_all()?;
    match approved {
        None => {
            file.persist_noclobber(dest)?;
        }
        Some(before) => {
            // The save dialog confirmed an existing file. Never follow a
            // symlink, recreate a removed file, or silently switch targets.
            let now = dest.symlink_metadata()?;
            anyhow::ensure!(before.is_file() && now.is_file(), INVALID);
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                anyhow::ensure!(
                    (before.dev(), before.ino()) == (now.dev(), now.ino()),
                    INVALID
                );
            }
            anyhow::ensure!(
                before.len() == now.len() && before.modified()? == now.modified()?,
                INVALID
            );
            file.persist(dest)?;
        }
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn finish_desktop_save(src: &Path, selected: Option<PathBuf>) -> Result<Option<PathBuf>> {
    let Some(dest) = selected else {
        return Ok(None);
    };
    // Only a positive result from the platform's save dialog reaches here.
    // An initially absent destination stays create-only throughout the copy.
    let approved = match dest.symlink_metadata() {
        Ok(meta) => {
            anyhow::ensure!(meta.is_file(), INVALID);
            Some(meta)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    copy_desktop(src, &dest, approved.as_ref())?;
    Ok(Some(dest))
}

impl Pending {
    fn name(&self) -> &'static str {
        match self.phase {
            Phase::Choosing(..) => "choosing",
            Phase::Controller { .. } => "controller",
            Phase::Processing { export: true, .. } => "export",
            Phase::Processing { .. } => "import",
            Phase::Saving(_) => "saving",
        }
    }
}
pub(super) enum PickResult {
    Handled,
    Input(Option<String>),
}

impl App {
    fn document_transition(&self, kind: &str, pending: &Pending) -> bool {
        self.scene
            .script
            .program()
            .documents::<bool>(&json!({"type":kind,"id":pending.request.to_string(),
            "phase":pending.name(),"page":self.generation}))
            .unwrap_or(false)
    }
    fn bind_document(&mut self, pending: Pending) {
        if self.document_transition("bind", &pending) {
            self.document = Some(pending)
        } else {
            self.notify(INVALID)
        }
    }
    pub(super) fn cancel_document(&mut self) {
        let _ = self
            .scene
            .script
            .program()
            .documents::<()>(&json!({"type":"cancel"}));
        self.release_document();
    }
    pub(super) fn release_document(&mut self) {
        if let Some(Pending {
            phase: Phase::Controller { ticket, .. },
            ..
        }) = self.document.take()
        {
            self.controller_document_result(ticket, Err("文件操作已取消".into()));
        }
    }

    fn document_plan(&mut self, event: Value) -> Plan {
        match self.scene.script.program().documents(&event) {
            Ok(plan) => plan,
            Err(_) => {
                eprintln!("documents: invalid VM response");
                Plan::Notice {
                    message: INVALID.into(),
                }
            }
        }
    }

    pub(super) fn controller_open_document(&mut self, ticket: u64) {
        self.controller_dialog(ticket, None);
    }

    pub(super) fn controller_save_document(&mut self, ticket: u64, path: PathBuf, name: String) {
        self.controller_dialog(ticket, Some((path, name)));
    }

    fn controller_dialog(&mut self, ticket: u64, save: Option<(PathBuf, String)>) {
        let native = self.platform.uses_native_document_picker();
        let busy = self.document.is_some() || self.mutation.is_some();
        let plan = self.document_plan(
            json!({"type":"controller","native":native,"save":save.is_some(),"busy":busy}),
        );
        let request = NEXT.fetch_add(1, Ordering::Relaxed);
        let result = match (plan, save.as_ref()) {
            (Plan::ControllerOpen, None) if native && !busy => {
                self.platform.open_document(request, "controller")
            }
            (Plan::ControllerSave, Some((path, name))) if native && !busy => {
                self.platform.save_document(request, path, name)
            }
            #[cfg(not(target_os = "android"))]
            (Plan::DesktopOpen, None) if !native => {
                let result = desktop_open(&self.path).map_err(|_| "无法读取文件".to_owned());
                self.controller_document_result(ticket, result);
                return;
            }
            #[cfg(not(target_os = "android"))]
            (Plan::DesktopSave, Some((path, name))) if !native => {
                let result = super::desktop_store::pick_desktop_file(Some(name))
                    .and_then(|dest| finish_desktop_save(path, dest));
                self.controller_document_result(
                    ticket,
                    result.map_err(|_| "无法保存文件，请选择新文件名".to_owned()),
                );
                return;
            }
            (Plan::Notice { message }, _) => Err(message),
            _ => Err(INVALID.into()),
        };
        match result {
            Ok(()) => self.bind_document(Pending {
                request,
                phase: Phase::Controller {
                    ticket,
                    source: save.map(|(path, _)| path),
                },
            }),
            Err(error) => {
                self.notify(error.clone());
                self.controller_document_result(ticket, Err(error));
            }
        }
    }

    pub(super) fn pick_document(&mut self, engine: &mut UiEngine, submit: &Action) -> PickResult {
        let Action::Run(method, data) = submit else {
            return PickResult::Input(None);
        };
        let native = self.platform.uses_native_document_picker();
        let busy = self.document.is_some() || self.mutation.is_some();
        let plan = self.document_plan(pick_event(method, data, native, busy));
        match plan {
            Plan::Input { prompt } => return PickResult::Input(prompt),
            Plan::Notice { message } => self.notify(message),
            Plan::Open { kind, target }
                if native && !busy && matches!(kind.as_str(), "json" | "lyrics") =>
            {
                let request = NEXT.fetch_add(1, Ordering::Relaxed);
                match self.platform.open_document(request, &kind) {
                    Ok(()) => self.bind_document(Pending {
                        request,
                        phase: Phase::Choosing(submit.clone(), target),
                    }),
                    Err(e) => self.notify(e),
                }
            }
            Plan::Export { extension, target }
                if native && !busy && matches!(extension.as_str(), "json" | "m3u8" | "lrc") =>
            {
                let request = NEXT.fetch_add(1, Ordering::Relaxed);
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
                let path = self
                    .path
                    .join(format!("MiaoBili-{stamp}-{request}.{extension}"));
                if matches!(path.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
                {
                    self.start_document(
                        engine,
                        request,
                        submit.clone(),
                        target,
                        Temporary(path),
                        true,
                    );
                } else {
                    self.notify("无法创建导出文件，请重试");
                }
            }
            _ => self.notify(INVALID),
        }
        PickResult::Handled
    }

    fn start_document(
        &mut self,
        engine: &mut UiEngine,
        request: i64,
        action: Action,
        target: Target,
        file: Temporary,
        export: bool,
    ) {
        let Action::Run(method, mut data) = action else {
            self.notify(INVALID);
            return;
        };
        let Some(path) = file.0.to_str() else {
            self.notify(INVALID);
            return;
        };
        let operation = match target {
            Target::Lyrics if method == "tracks.lyrics" => {
                data["input"] = path.into();
                if let Err(error) = self.tracks.handle(method, data) {
                    self.notify(error);
                    return;
                }
                self.invalidate();
                None
            }
            Target::Library
                if matches!(
                    method,
                    "library.importJson" | "library.exportJson" | "library.exportM3u8"
                ) && self.mutation.is_none() =>
            {
                data["path"] = path.into();
                self.dispatch(engine, Action::Run(method, data));
                // A rejected dispatch has no future callback to release the file.
                let Some(ticket) = self.operation else { return };
                Some(ticket)
            }
            _ => {
                self.notify(INVALID);
                return;
            }
        };
        self.bind_document(Pending {
            request,
            phase: Phase::Processing {
                file,
                method,
                operation,
                export,
            },
        });
    }

    pub(super) fn poll_document(&mut self) {
        let Some(Pending {
            phase: Phase::Processing { operation, .. },
            ..
        }) = &self.document
        else {
            return;
        };
        if let Some(ticket) = operation {
            // A write reset (account change or failed receipt) seals its callback.
            if self.operation != Some(*ticket) {
                self.cancel_document();
            }
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(done) = self.tracks.file_result() {
            self.processed_document("tracks.lyrics", done);
        }
    }

    pub(super) fn processed_document(
        &mut self,
        method: &str,
        result: std::result::Result<(), String>,
    ) -> bool {
        if !matches!(&self.document,Some(Pending{phase:Phase::Processing{method:m,..},..}) if *m==method)
        {
            return false;
        }
        let pending = self.document.take().unwrap();
        let current = self.document_transition("settle", &pending);
        let Pending {
            phase: Phase::Processing { file, export, .. },
            ..
        } = pending
        else {
            unreachable!()
        };
        if !current {
            return true;
        }
        let ready = export && current && result.is_ok() && file.0.is_file();
        let status = if result.is_ok() { "ok" } else { "failed" };
        let plan = self.document_plan(if export {
            json!({"type":"result","phase":"export","status":status,"current":current,"ready":ready})
        } else {
            json!({"type":"result","phase":"import","status":status})
        });
        match (plan, result) {
            (Plan::Resume, Ok(())) if !export => return false,
            (Plan::Save, Ok(())) if ready => self.launch_save(file),
            (Plan::Report, Err(error)) => self.notify(error),
            (Plan::Notice { message }, _) => self.notify(message),
            (Plan::Discard, _) => {}
            _ => self.notify(INVALID),
        }
        true
    }

    pub(super) fn save_document(&mut self, path: PathBuf) {
        if matches!(&self.document, Some(Pending {phase: Phase::Saving(file), ..}) if file.0 == path)
        {
            return;
        }
        let file = Temporary(path);
        let busy = self.document.is_some();
        match self.document_plan(json!({"type":"save","busy":busy})) {
            Plan::Save if !busy => self.launch_save(file),
            Plan::Notice { message } => self.notify(message),
            _ => self.notify(INVALID),
        }
    }

    fn launch_save(&mut self, file: Temporary) {
        let name = file.0.file_name().unwrap_or_default().to_string_lossy();
        let request = NEXT.fetch_add(1, Ordering::Relaxed);
        match self.platform.save_document(request, &file.0, &name) {
            Ok(()) => self.bind_document(Pending {
                request,
                phase: Phase::Saving(file),
            }),
            Err(e) => self.notify(e),
        }
    }

    pub(crate) fn document_result(
        &mut self,
        engine: &mut UiEngine,
        id: i64,
        result: std::result::Result<Option<PathBuf>, String>,
    ) {
        let path = result.as_ref().ok().and_then(Option::as_deref);
        let pending = self.document.as_ref();
        // Processing still owns the import even if the platform repeats the
        // original success callback. A save can only acknowledge its own source.
        let valid = pending.is_some_and(|p| {
            p.request == id
                && match &p.phase {
                    Phase::Processing { .. } => false,
                    Phase::Saving(file) => path.is_none_or(|path| path == file.0),
                    Phase::Controller {
                        source: Some(file), ..
                    } => path.is_none_or(|path| path == file),
                    _ => true,
                }
        });
        if !valid {
            if let Some(path) = path
                && private_import(&self.path, path)
                && !matches!(pending,Some(Pending{phase:Phase::Processing{file,..},..}) if path==file.0)
            {
                #[cfg(target_os = "android")]
                crate::android::documents::cleanup_stale_import(path);
                #[cfg(not(target_os = "android"))]
                let _ = std::fs::remove_file(path);
            }
            return;
        }
        let pending = self.document.take().unwrap();
        let current = self.document_transition("settle", &pending);
        let importing = matches!(
            pending.phase,
            Phase::Choosing(..) | Phase::Controller { source: None, .. }
        );
        let result =
            if importing && path.is_some_and(|p| !private_import(&self.path, p) || !p.is_file()) {
                Err("无法读取临时文件，请重新选择".into())
            } else {
                result
            };
        if let Phase::Controller { ticket, .. } = pending.phase {
            self.controller_document_result(ticket, result);
            return;
        }

        let status = match &result {
            Ok(Some(_)) => "ok",
            Ok(None) => "cancelled",
            Err(_) => "failed",
        };
        let plan = self.document_plan(if let Phase::Choosing(_, target) = &pending.phase {
            json!({"type":"result","phase":"choosing","status":status,"current":current,
                   "target":target,"busy":self.mutation.is_some()})
        } else {
            json!({"type":"result","phase":"saving","status":status})
        });
        let result = result.map(|path| path.filter(|_| importing).map(Temporary));
        match (plan, result, pending.phase) {
            (Plan::Process, Ok(Some(file)), Phase::Choosing(action, target)) if current => {
                self.start_document(engine, id, action, target, file, false)
            }
            (Plan::Discard, _, _) => {}
            (Plan::Notice { message }, _, _) => self.notify(message),
            (Plan::Report, Err(e), _) => self.notify(e),
            _ => self.notify(INVALID),
        }
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn selection_projection_excludes_paths_and_opaque_payloads() {
        let payload = json!({"op":"file","input":"/private/test.lrc","path":"/private/test.json",
            "version":u64::MAX,"nodeId":u64::MAX,"token":"opaque"});
        assert_eq!(
            pick_event("tracks.lyrics", &payload, true, false),
            json!({"type":"pick","method":"tracks.lyrics","op":"file","native":true,"busy":false})
        );
        assert_eq!(
            pick_event("library.exportM3u8", &payload, true, false)["op"],
            Value::Null
        );
        assert_eq!(
            pick_event("tracks.lyrics", &json!({"op":"/tmp/test"}), true, false)["op"],
            Value::Null
        );
    }

    #[test]
    fn desktop_save_refuses_existing_destination_and_leaves_no_partial_files() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source");
        let dest = dir.path().join("selected.txt");
        fs::write(&src, b"first").unwrap();
        copy_desktop(&src, &dest, None).unwrap();
        fs::write(&src, b"second").unwrap();
        assert!(copy_desktop(&src, &dest, None).is_err());
        assert_eq!(fs::read(dest).unwrap(), b"first");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn save_dialog_accepts_confirmed_replacement_and_preserves_cancelled_or_changed_targets() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("export");
        let dest = dir.path().join("picked.txt");
        let picked = || Some(dest.clone());
        fs::write(&dest, b"original").unwrap();
        assert_eq!(finish_desktop_save(&src, None).unwrap(), None);
        assert!(finish_desktop_save(&src, picked()).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"original");
        fs::write(&src, b"replacement").unwrap();
        assert_eq!(finish_desktop_save(&src, picked()).unwrap(), picked());
        assert_eq!(fs::read(&dest).unwrap(), b"replacement");
        let before = dest.symlink_metadata().unwrap();
        fs::write(&dest, b"edited").unwrap();
        assert!(copy_desktop(&src, &dest, Some(&before)).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"edited");
        fs::remove_file(&dest).unwrap();
        assert!(copy_desktop(&src, &dest, Some(&before)).is_err());
        assert!(!dest.exists());
        assert_eq!(finish_desktop_save(&src, picked()).unwrap(), picked());
        assert_eq!(fs::read(&dest).unwrap(), b"replacement");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn save_dialog_does_not_follow_links_or_replace_a_different_inode() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("export");
        let dest = dir.path().join("picked.txt");
        let target = dir.path().join("unrelated");
        fs::write(&src, b"replacement").unwrap();
        fs::write(&target, b"protected").unwrap();
        std::os::unix::fs::symlink(&target, &dest).unwrap();
        assert!(finish_desktop_save(&src, Some(dest.clone())).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"protected");
        fs::remove_file(&dest).unwrap();
        fs::write(&dest, b"selected!").unwrap();
        let selected = dest.symlink_metadata().unwrap();
        fs::rename(&target, &dest).unwrap();
        assert!(copy_desktop(&src, &dest, Some(&selected)).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"protected");
    }

    fn fixture() -> (tempfile::TempDir, UiEngine, App) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("files/native");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(dir.path().join("cache/lim-subtitles")).unwrap();
        let mut engine = UiEngine::new();
        let mut app = App::new_for_test(root, true, &mut engine).unwrap();
        app.platform = Box::new(crate::platform::AndroidBridgePlatform::new());
        (dir, engine, app)
    }

    #[test]
    fn picker_cancellation_and_obsolete_results_only_release_owned_files() {
        let (dir, mut engine, mut app) = fixture();
        let submit = Action::Run("library.importJson", json!({"path":"$input"}));
        assert!(matches!(app.pick_document(&mut engine, &submit), PickResult::Handled));
        let request = app.document.as_ref().unwrap().request;
        assert!(matches!(app.platform.drain_commands().as_slice(),
            [PlatformCommand::OpenDocument{request_id,kind}] if *request_id==request && kind=="json"));
        app.document_result(&mut engine, request, Ok(None));
        assert!(app.document.is_none() && app.toast.is_none());

        assert!(matches!(app.pick_document(&mut engine, &submit), PickResult::Handled));
        let active = app.document.as_ref().unwrap().request;
        let foreign = dir.path().join("lim-import-foreign.json");
        let stale = dir.path().join("cache/lim-import-stale.json");
        for path in [&foreign, &stale] {
            fs::write(path, b"{}").unwrap();
            app.document_result(&mut engine, request, Ok(Some(path.clone())));
        }
        assert!(foreign.exists() && !stale.exists());
        assert_eq!(app.document.as_ref().unwrap().request, active);
        app.generation += 1;
        let file = dir.path().join("cache/lim-import-expired.json");
        fs::write(&file, b"{}").unwrap();
        app.document_result(&mut engine, active, Ok(Some(file.clone())));
        assert!(!file.exists());
        assert!(app.document.is_none() && app.mutation.is_none() && app.toast.is_none());
    }

    #[test]
    fn repeated_picker_results_do_not_interrupt_processing_or_consume_a_different_write() {
        let (dir, mut engine, mut app) = fixture();
        let path = dir.path().join("cache/lim-subtitles/title.lrc");
        fs::write(&path, b"[00:00]test").unwrap();
        let request = i64::MAX;
        app.bind_document(Pending {
            request,
            phase: Phase::Processing {
                file: Temporary(path.clone()),
                method: "tracks.lyrics",
                operation: None,
                export: false,
            },
        });
        app.document_result(&mut engine, request, Ok(Some(path.clone())));
        app.document_result(&mut engine, request, Ok(None));
        assert!(!app.processed_document("library.exportJson", Ok(())));
        assert!(app.document.is_some() && path.exists());
        assert!(!app.processed_document("tracks.lyrics", Ok(())));
        assert!(app.document.is_none() && !path.exists());
    }

    #[test]
    fn export_keeps_source_through_save_and_ignores_mismatched_acknowledgements() {
        let (_dir, mut engine, mut app) = fixture();
        let path = app.path.join("out.json");
        fs::write(&path, b"{}").unwrap();
        app.bind_document(Pending {
            request: i64::MAX,
            phase: Phase::Processing {
                file: Temporary(path.clone()),
                method: "library.exportJson",
                operation: Some(u64::MAX),
                export: true,
            },
        });
        assert!(app.processed_document("library.exportJson", Ok(())));
        let request = app.document.as_ref().unwrap().request;
        assert!(matches!(app.platform.drain_commands().as_slice(),
            [PlatformCommand::SaveDocument{source_path,request_id,display_name}]
            if *request_id==request && source_path==&path && display_name=="out.json"));
        app.save_document(path.clone());
        assert!(app.platform.drain_commands().is_empty());
        app.document_result(&mut engine, request, Ok(Some(app.path.join("other.json"))));
        assert!(path.exists() && app.document.is_some());
        let screenshot = app.path.join("screen.png");
        fs::write(&screenshot, b"test").unwrap();
        app.save_document(screenshot.clone());
        assert!(!screenshot.exists() && path.exists());
        app.document_result(&mut engine, request, Ok(Some(path.clone())));
        assert_eq!(app.toast.as_ref().unwrap().0, "文件已保存");
        assert!(!path.exists() && app.document.is_none());
        for result in [Ok(None), Err("另存失败".to_owned())] {
            fs::write(&path, b"{}").unwrap();
            app.save_document(path.clone());
            let id = app.document.as_ref().unwrap().request;
            app.document_result(&mut engine, id, result);
            assert!(!path.exists() && app.document.is_none());
        }
        assert_eq!(app.toast.as_ref().unwrap().0, "另存失败");
    }
}
