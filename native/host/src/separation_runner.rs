//! Platform-owned execution loop. It consumes durable work, never a player or WebView.
use crate::separation_service::SeparationService;
use miaobb_native_core::infrastructure::separation_scheduler::RuntimeConditions;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::task::JoinHandle;

pub struct SeparationRunner {
    service: Arc<SeparationService>,
    running: Mutex<Option<(JoinHandle<()>, String)>>,
    busy: Arc<AtomicBool>,
    conditions: Arc<AtomicU8>,
    enabled: Arc<AtomicBool>,
    wake: Arc<tokio::sync::Notify>,
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}
fn environment(flags: u8) -> RuntimeConditions {
    RuntimeConditions {
        charging: flags & 1 != 0,
        unmetered: flags & 2 != 0,
        idle: flags & 4 != 0,
    }
}
fn interrupt(service: &SeparationService, owner: &str) {
    let _ = service.preparation.interrupt_owner(owner);
    let _ = service.queue.interrupt_owner(owner);
}
impl SeparationRunner {
    pub fn new(service: Arc<SeparationService>) -> Self {
        Self {
            service,
            running: Mutex::new(None),
            busy: Arc::new(AtomicBool::new(false)),
            conditions: Arc::new(AtomicU8::new(0)),
            enabled: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(tokio::sync::Notify::new()),
        }
    }
    /// Called by platform adapters, never exposed as a Web RPC command.
    pub fn set_conditions(&self, charging: bool, unmetered: bool, idle: bool) {
        self.conditions.store(
            u8::from(charging) | (u8::from(unmetered) << 1) | (u8::from(idle) << 2),
            Ordering::Release,
        );
    }
    pub fn start(&self) {
        self.enabled.store(true, Ordering::Release);
        self.wake.notify_one();
        let mut running = self.running.lock().expect("runner lock poisoned");
        if running
            .as_ref()
            .is_some_and(|(task, _)| !task.is_finished())
        {
            return;
        }
        let service = self.service.clone();
        let busy = self.busy.clone();
        let conditions = self.conditions.clone();
        let enabled = self.enabled.clone();
        let wake = self.wake.clone();
        let owner = format!("platform-{}", uuid::Uuid::new_v4());
        let run_owner = owner.clone();
        let task = tokio::spawn(async move {
            let owner = run_owner;
            loop {
                if !enabled.load(Ordering::Acquire) {
                    busy.store(false, Ordering::Release);
                    wake.notified().await;
                    continue;
                }
                let reason = service
                    .scheduler
                    .permitted(environment(conditions.load(Ordering::Acquire)), now())
                    .and_then(|reason| {
                        if reason.is_some() {
                            Ok(reason)
                        } else {
                            service.disk_budget_reason()
                        }
                    })
                    .unwrap_or(Some("SCHEDULER_STORAGE_ERROR"));
                if service.scheduler.set_reason(reason).is_err() || reason.is_some() {
                    busy.store(false, Ordering::Release);
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
                if service.admit_automatic_rules().is_err() {
                    let _ = service.scheduler.set_reason(Some("RULE_ADMISSION_FAILED"));
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
                let pending = match (
                    service.preparation.has_pending(),
                    service.queue.has_pending(),
                ) {
                    (Ok(preparation), Ok(inference)) => preparation || inference,
                    _ => {
                        busy.store(false, Ordering::Release);
                        let _ = service
                            .scheduler
                            .set_reason(Some("SCHEDULER_STORAGE_ERROR"));
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                };
                if !pending {
                    busy.store(false, Ordering::Release);
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                busy.store(true, Ordering::Release);
                let admitted = AtomicBool::new(true);
                let operation = async {
                    let prepared = service.prepare_next(&owner).await;
                    let produced =
                        if admitted.load(Ordering::Acquire) && enabled.load(Ordering::Acquire) {
                            service.worker.run_next(&owner).await
                        } else {
                            Ok(None)
                        };
                    (prepared, produced)
                };
                tokio::pin!(operation);
                let mut tick = tokio::time::interval(Duration::from_secs(1));
                tick.tick().await;
                let mut accounted = Instant::now();
                let worked = loop {
                    tokio::select! {
                        result=&mut operation=>break matches!(result.0,Ok(Some(_)))||matches!(result.1,Ok(Some(_))),
                        _=tick.tick()=> {
                            let elapsed=accounted.elapsed().as_millis().min(u64::MAX as u128) as u64;accounted=Instant::now();
                            let reason=if !enabled.load(Ordering::Acquire){Some("PLATFORM_NOT_RUNNING")}
                                else if service.scheduler.charge(now(),elapsed).is_err(){Some("BUDGET_ACCOUNTING_FAILED")}
                                else {service.scheduler.permitted(environment(conditions.load(Ordering::Acquire)),now()).and_then(|reason|if reason.is_some(){Ok(reason)}else{service.disk_budget_reason()}).unwrap_or(Some("SCHEDULER_STORAGE_ERROR"))};
                            if let Some(reason)=reason {
                                admitted.store(false, Ordering::Release);
                                if reason == "DISK_BUDGET_EXHAUSTED" {
                                    let _ = service.preparation.pause_owner_for_disk_budget(&owner);
                                    let _ = service.queue.pause_owner_for_disk_budget(&owner);
                                } else { interrupt(&service,&owner); }
                                let _=service.scheduler.set_reason(Some(reason));
                                // spawn_blocking inference outlives a dropped future. Drain it
                                // after fencing before admitting any replacement generation.
                                let _ = (&mut operation).await;
                                break false;
                            }
                        }
                    }
                };
                let _ = service
                    .scheduler
                    .charge(now(), accounted.elapsed().as_millis().min(60000) as u64);
                busy.store(false, Ordering::Release);
                if !worked {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        });
        *running = Some((task, owner));
    }
    pub fn is_busy(&self) -> bool {
        if !self.enabled.load(Ordering::Acquire)
            || self
                .service
                .scheduler
                .reason()
                .ok()
                .flatten()
                .is_some_and(|reason| reason != "PLATFORM_NOT_RUNNING")
        {
            return false;
        }
        self.busy.load(Ordering::Acquire)
            || self.service.preparation.has_pending().unwrap_or(true)
            || self.service.queue.has_pending().unwrap_or(true)
    }
    pub fn stop(&self) {
        self.enabled.store(false, Ordering::Release);
        if let Some((_, owner)) = self.running.lock().expect("runner lock poisoned").as_ref() {
            interrupt(&self.service, owner);
        }
        self.wake.notify_one();
        if self.service.scheduler.reason().ok().flatten().is_none() {
            let _ = self
                .service
                .scheduler
                .set_reason(Some("PLATFORM_NOT_RUNNING"));
        }
        self.busy.store(false, Ordering::Release);
    }
}
impl Drop for SeparationRunner {
    fn drop(&mut self) {
        self.stop();
        if let Some((task, _)) = self.running.get_mut().expect("runner lock poisoned").take() {
            task.abort();
        }
    }
}

#[cfg(all(test, feature = "test-fixtures"))]
mod lifecycle_tests {
    use super::*;
    use async_trait::async_trait;
    use miaobb_native_core::application::ports::{
        AudioSeparator, SeparationArtifacts, SeparationError, SeparationObserver,
        SeparationRequest, SeparationUpdate,
    };
    use miaobb_native_core::domain::separation::SeparationIdentity;
    use sha2::{Digest, Sha256};
    use std::sync::atomic::AtomicUsize;

    struct BlockingWindow {
        active: Arc<AtomicUsize>,
        maximum: Arc<AtomicUsize>,
        calls: Arc<AtomicUsize>,
        gate: Arc<(Mutex<usize>, std::sync::Condvar)>,
    }
    #[async_trait]
    impl AudioSeparator for BlockingWindow {
        async fn separate(
            &self,
            _: SeparationRequest,
            observer: Option<SeparationObserver>,
        ) -> Result<SeparationArtifacts, SeparationError> {
            let active = self.active.clone();
            let maximum = self.maximum.clone();
            let calls = self.calls.clone();
            let gate = self.gate.clone();
            tokio::task::spawn_blocking(move || {
                let count = active.fetch_add(1, Ordering::SeqCst) + 1;
                maximum.fetch_max(count, Ordering::SeqCst);
                let ordinal = calls.fetch_add(1, Ordering::SeqCst) + 1;
                let (lock, ready) = &*gate;
                let (guard, timeout) = ready
                    .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(5), |released| {
                        *released < ordinal
                    })
                    .unwrap();
                assert!(!timeout.timed_out(), "test window was not released");
                drop(guard);
                let accepted = observer.unwrap()(SeparationUpdate {
                    progress_permille: 0,
                    total_pcm_bytes: None,
                    instrumental_pcm: vec![],
                    vocal_pcm: vec![],
                });
                active.fetch_sub(1, Ordering::SeqCst);
                assert!(!accepted, "test stops both windows before they finish");
                Err(SeparationError::Cancelled)
            })
            .await
            .unwrap()
        }
    }
    async fn wait_for(counter: &AtomicUsize, value: usize) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while counter.load(Ordering::SeqCst) != value {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }
    async fn stop_start_case(abort_in_flight: bool) -> usize {
        let root = tempfile::tempdir().unwrap();
        let audio = root.path().join("audio");
        let model = root.path().join("model");
        std::fs::write(&audio, b"audio").unwrap();
        std::fs::write(&model, b"model").unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let maximum = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new((Mutex::new(0), std::sync::Condvar::new()));
        let service = SeparationService::new(
            &root.path().join("service"),
            Arc::new(crate::fixture::FixtureSource),
            Arc::new(BlockingWindow {
                active: active.clone(),
                maximum: maximum.clone(),
                calls: calls.clone(),
                gate: gate.clone(),
            }),
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/media-toolchain/linux/bin/ffmpeg"),
        )
        .unwrap();
        service.worker.enqueue(&SeparationIdentity {provider:"test".into(),video_id:"video".into(),part_id:"part".into(),content_hash:format!("{:x}",Sha256::digest(b"audio")),model_hash:format!("{:x}",Sha256::digest(b"model")),processing_version:format!("test{}",miaobb_native_core::infrastructure::separation_worker::OUTPUT_PROCESSING_SUFFIX)},&audio,&model,"background",10).unwrap();
        let runner = SeparationRunner::new(service);
        runner.start();
        wait_for(&calls, 1).await;
        runner.stop();
        assert!(!runner.is_busy());
        if abort_in_flight {
            // Negative control reproduces the old detached blocking-worker bug.
            runner.running.lock().unwrap().take().unwrap().0.abort();
        }
        runner.start();
        if abort_in_flight {
            wait_for(&calls, 2).await;
        } else {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        *gate.0.lock().unwrap() = 1;
        gate.1.notify_all();
        wait_for(&calls, 2).await;
        runner.stop();
        *gate.0.lock().unwrap() = 2;
        gate.1.notify_all();
        wait_for(&active, 0).await;
        maximum.load(Ordering::SeqCst)
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stop_then_immediate_start_drains_blocking_window_before_replacement() {
        assert_eq!(stop_start_case(false).await, 1);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn detached_blocking_worker_negative_control_detects_overlap() {
        assert_eq!(stop_start_case(true).await, 2);
    }
}
