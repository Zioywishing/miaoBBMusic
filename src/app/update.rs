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
    pub stage: UpdateStage,
}

impl UpdateDialog {
    pub(crate) fn is_busy(&self) -> bool {
        matches!(
            self.stage,
            UpdateStage::Downloading { .. } | UpdateStage::Installing { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateStage {
    Available,
    Downloading {
        downloaded: u64,
        total: u64,
    },
    Installing {
        apk_path: PathBuf,
    },
    ReadyToInstall {
        apk_path: PathBuf,
        hint: Option<String>,
    },
    Failed {
        message: String,
    },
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

    pub(super) fn handle_update_checked(&mut self, id: u64, result: Result<CheckOutcome, String>) {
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
                let dialog = UpdateDialog {
                    manifest,
                    can_install: self.build_info.can_install_in_app(),
                    stage: UpdateStage::Available,
                };
                self.open_prompt(Modal::Update(dialog));
            }
            Err(error) => {
                self.notify(error);
                self.invalidate();
            }
        }
    }

    pub(super) fn start_update_action(&mut self) {
        let Some(Modal::Update(dialog)) = self.modal.as_mut() else {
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
                if let UpdateStage::ReadyToInstall { apk_path, .. } = dialog.stage.clone() {
                    self.begin_apk_install(apk_path)
                }
            }
            Ok(Decision::Download { id }) => {
                let manifest = dialog.manifest.clone();
                dialog.stage = UpdateStage::Downloading {
                    downloaded: 0,
                    total: manifest.apk_size,
                };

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
        let Some(Modal::Update(dialog)) = self.modal.as_ref() else {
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
        if let Some(Modal::Update(dialog)) = self.modal.as_mut() {
            dialog.stage = UpdateStage::Downloading { downloaded, total };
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
                if let Some(Modal::Update(dialog)) = self.modal.as_mut() {
                    dialog.stage = UpdateStage::Failed { message };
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
        if let Some(Modal::Update(dialog)) = self.modal.as_mut() {
            dialog.stage = UpdateStage::Installing {
                apk_path: apk_path.clone(),
            };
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
        let Some(Modal::Update(dialog)) = self.modal.as_mut() else {
            self.updater.install_request = None;
            if let Some(msg) = message {
                self.notify(msg)
            }
            return;
        };
        let file = match &dialog.stage {
            UpdateStage::Installing { apk_path } | UpdateStage::ReadyToInstall { apk_path, .. } => {
                Some(apk_path.clone())
            }
            _ => None,
        };
        let status = match status {
            InstallApkStatus::Launched => "Launched",
            InstallApkStatus::NeedsPermission => "NeedsPermission",
            InstallApkStatus::Cancelled => "Cancelled",
            InstallApkStatus::Failed => "Failed",
        };
        let reply = self.scene.script.program().updater(
            &json!({"type":"result","id":request_id,"status":status,"verified":file.is_some(),"message":message}),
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
                if let Some(apk_path) = file {
                    dialog.stage = UpdateStage::ReadyToInstall {
                        apk_path,
                        hint: Some(message),
                    }
                }
                notice
            }
            Ok(Decision::Failed { message, notice }) => {
                dialog.stage = UpdateStage::Failed { message };
                notice
            }
            Ok(_) => None,
            Err(e) => {
                dialog.stage = UpdateStage::Failed {
                    message: e.to_string(),
                };
                None
            }
        };
        if let Some(message) = notice {
            self.notify(message)
        }
        self.invalidate()
    }
}
