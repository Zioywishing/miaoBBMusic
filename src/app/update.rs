//! Manual update check, verified APK download, and Android installer handoff.
use super::*;
use crate::{
    platform::InstallApkStatus,
    updater::{CheckOutcome, UpdateManifest},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UpdateDialog {
    pub manifest: UpdateManifest,
    pub can_install: bool,
    // The installer capability and progress counters never enter JS.
    pub(super) file: Option<PathBuf>,
    pub(super) progress: (u64, u64),
    pub(super) hint: Option<String>,
    pub(super) view: Option<UpdateView>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct UpdateView {
    pub title: String,
    pub meta: String,
    pub fallback: String,
    pub block_dismiss: bool,
    pub status: Option<Status>,
    pub primary: Option<String>,
    pub secondary: String,
    pub browser: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub(super) struct Status {
    pub kind: StatusKind,
    pub height: u8,
    pub offset: u8,
    pub text: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum StatusKind {
    Meter,
    Hint,
    Error,
}

impl UpdateDialog {
    pub(super) fn new(manifest: UpdateManifest, can_install: bool) -> Self {
        Self {
            manifest,
            can_install,
            file: None,
            view: None,
            hint: None,
            progress: (0, 0),
        }
    }
    // Project only on transitions. Progress samples and exit frames reuse
    // the render data without crossing the VM boundary.
    pub(super) fn project(&mut self, program: &crate::bindings::Program) -> anyhow::Result<()> {
        let m = &self.manifest;
        let view: UpdateView = program.updater(&json!({
            "type": "view",
            "canInstall": self.can_install,
            "version": m.version,
            "commit": m.commit,
            "sizeBytes": m.apk_size,
        }))?;
        self.view = Some(view);
        Ok(())
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Decision {
    Check {
        id: u64,
    },
    Notice {
        message: String,
    },
    Ignore,
    Browser,
    Install,
    Download {
        id: u64,
    },
    Ready {
        message: String,
        keep: bool,
        notice: Option<String>,
    },
    Failed {
        message: String,
        notice: Option<String>,
    },
}

#[derive(Default)]
pub(super) struct UpdateController {
    next_id: u64,
    check_task: Option<(u64, AbortHandle)>,
    download_task: Option<(u64, AbortHandle)>,
    pub(super) install_request: Option<u64>,
}

impl UpdateController {
    fn alloc(&mut self) -> u64 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.next_id
    }

    pub(super) fn checking(&self) -> bool {
        self.check_task.is_some()
    }

    pub(super) fn abort_download(&mut self) {
        if let Some((_, handle)) = self.download_task.take() {
            handle.abort();
        }
        self.install_request = None;
    }

    pub(super) fn abort_all(&mut self) {
        if let Some((_, handle)) = self.check_task.take() {
            handle.abort();
        }
        self.abort_download();
    }
}

impl App {
    pub(super) fn check_update(&mut self) {
        let id = match self
            .scene
            .script
            .program()
            .updater(&json!({"type":"check","fixture":self.fixture}))
        {
            Ok(Decision::Check { id }) => id,
            Ok(Decision::Notice { message }) => {
                self.notify(message);
                return;
            }
            Ok(_) => return,
            Err(e) => {
                self.notify(e.to_string());
                return;
            }
        };
        let info = self.build_info.clone();
        let tx = self.tx.clone();
        let handle = self
            .runtime
            .spawn(async move {
                let res = crate::updater::check_for_update(&info).await;
                let _ = tx.send(Event::UpdateChecked(id, res));
            })
            .abort_handle();
        self.updater.check_task = Some((id, handle));
        self.invalidate();
    }

    pub(super) fn handle_update_checked(
        &mut self,
        engine: &mut UiEngine,
        id: u64,
        result: Result<CheckOutcome, String>,
    ) {
        if self.updater.check_task.as_ref().map(|(cur, _)| *cur) != Some(id) {
            return;
        }
        self.updater.check_task = None;
        let event = json!({"type":"checked","id":id,"available":matches!(result,Ok(CheckOutcome::Available(_)))});
        if !self
            .scene
            .script
            .program()
            .updater::<bool>(&event)
            .unwrap_or(false)
        {
            return;
        }
        match result {
            Ok(CheckOutcome::UpToDate) => {
                self.notify("当前已是最新版本");
                self.invalidate();
            }
            Ok(CheckOutcome::Available(manifest)) => {
                let mut dialog = UpdateDialog::new(manifest, self.build_info.can_install_in_app());
                let _ = dialog.project(&self.scene.script.program());
                self.open_update_modal(engine, dialog);
            }
            Err(error) => {
                self.notify(error);
                self.invalidate();
            }
        }
    }

    pub(super) fn start_update_action(&mut self) {
        let Some(dialog) = self.updater_modal.as_mut() else {
            return;
        };
        let decision = self
            .scene
            .script
            .program()
            .updater(&json!({"type":"begin","canInstall":dialog.can_install}));
        match decision {
            Err(e) => self.notify(e.to_string()),
            Ok(Decision::Browser) => self.open_update_in_browser(),
            Ok(Decision::Install) => {
                if let Some(apk_path) = dialog.file.clone() {
                    self.begin_apk_install(apk_path)
                }
            }
            Ok(Decision::Download { id }) => {
                let manifest = dialog.manifest.clone();
                dialog.file = None;
                dialog.hint = None;
                dialog.progress = (0, manifest.apk_size);
                if let Err(e) = dialog.project(&self.scene.script.program()) {
                    self.notify(e.to_string());
                    return;
                }

                let dir = self.path.clone();
                let tx = self.tx.clone();
                let tx_progress = tx.clone();
                let handle = self
                    .runtime
                    .spawn(async move {
                        let res = crate::updater::download_and_verify_apk(
                            &dir,
                            &manifest,
                            move |downloaded, total| {
                                let _ =
                                    tx_progress.send(Event::UpdateProgress(id, downloaded, total));
                            },
                        )
                        .await;
                        let _ = tx.send(Event::UpdateDownloaded(id, res));
                    })
                    .abort_handle();
                self.updater.download_task = Some((id, handle));
                self.invalidate();
            }
            Ok(_) => {}
        }
    }

    pub(super) fn open_update_in_browser(&mut self) {
        let Some(dialog) = self.updater_modal.as_ref() else {
            return;
        };
        let url = dialog.manifest.release_url.clone();
        self.updater.abort_download();
        self.close_modal(true);
        match self.platform.open_external_url(&url) {
            Ok(()) => self.notify("已在浏览器打开下载页"),
            Err(error) => self.notify(error),
        }
    }

    pub(super) fn handle_update_progress(&mut self, id: u64, downloaded: u64, total: u64) {
        if self.updater.download_task.as_ref().map(|(cur, _)| *cur) != Some(id) {
            return;
        }
        if let Some(dialog) = self.updater_modal.as_mut() {
            dialog.progress = (downloaded, total);
            self.invalidate();
        }
    }

    pub(super) fn handle_update_downloaded(&mut self, id: u64, result: Result<PathBuf, String>) {
        if self.updater.download_task.as_ref().map(|(cur, _)| *cur) != Some(id) {
            return;
        }
        self.updater.download_task = None;
        let event = json!({"type":"downloaded","id":id,"verified":result.is_ok()});
        if !self
            .scene
            .script
            .program()
            .updater::<bool>(&event)
            .unwrap_or(false)
        {
            return;
        }
        match result {
            Ok(apk_path) => self.begin_apk_install(apk_path),
            Err(message) => {
                if let Some(dialog) = self.updater_modal.as_mut() {
                    dialog.file = None;
                    dialog.hint = Some(message);
                    if let Err(e) = dialog.project(&self.scene.script.program()) {
                        self.notify(e.to_string());
                    }
                    self.invalidate();
                } else {
                    self.notify(message);
                }
            }
        }
    }

    fn begin_apk_install(&mut self, apk_path: PathBuf) {
        let req = self.updater.alloc();
        if !self
            .scene
            .script
            .program()
            .updater::<bool>(&json!({"type":"installation","id":req}))
            .unwrap_or(false)
        {
            return;
        }
        if let Some(dialog) = self.updater_modal.as_mut() {
            dialog.file = Some(apk_path.clone());
            dialog.hint = None;
            if let Err(e) = dialog.project(&self.scene.script.program()) {
                self.notify(e.to_string());
                return;
            }
        }
        self.updater.install_request = Some(req);
        if let Err(message) = self.platform.install_apk(req, &apk_path) {
            self.handle_install_apk_result(req, InstallApkStatus::Failed, Some(message))
        }
        self.invalidate();
    }

    pub(super) fn handle_install_apk_result(
        &mut self,
        request_id: u64,
        status: InstallApkStatus,
        message: Option<String>,
    ) {
        if self.updater.install_request != Some(request_id) {
            return;
        }
        let Some(dialog) = self.updater_modal.as_mut() else {
            self.updater.install_request = None;
            if let Some(msg) = message {
                self.notify(msg)
            }
            return;
        };
        let status = match status {
            InstallApkStatus::Launched => "Launched",
            InstallApkStatus::NeedsPermission => "NeedsPermission",
            InstallApkStatus::Cancelled => "Cancelled",
            InstallApkStatus::Failed => "Failed",
        };
        let reply = self.scene.script.program().updater(
            &json!({"type":"result","id":request_id,"status":status,"verified":dialog.file.is_some(),"message":message}),
        );
        self.updater.install_request = None;
        let notice = match reply {
            Ok(Decision::Ready {
                message,
                keep,
                notice,
            }) => {
                if keep {
                    self.updater.install_request = Some(request_id)
                }
                dialog.hint = Some(message);
                notice
            }
            Ok(Decision::Failed { message, notice }) => {
                dialog.file = None;
                dialog.hint = Some(message);
                notice
            }
            Ok(_) => return,
            Err(e) => {
                self.notify(e.to_string());
                return;
            }
        };
        if let Err(e) = dialog.project(&self.scene.script.program()) {
            self.notify(e.to_string());
            return;
        }
        if let Some(message) = notice {
            self.notify(message)
        }
        self.invalidate()
    }
}
