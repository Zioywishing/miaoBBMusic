//! Durable automatic rules and execution budgets. No player or platform UI dependencies.
use super::separation_preparation::PreparationIdentity;
use crate::application::separation::TaskError;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerPolicy {
    pub revision: u64,
    pub enabled: bool,
    pub charging_only: bool,
    pub wifi_only: bool,
    pub idle_only: bool,
    pub daily_budget_seconds: u32,
    #[serde(default = "default_disk_budget")]
    pub disk_budget_bytes: u64,
}
fn default_disk_budget() -> u64 {
    4 * 1024 * 1024 * 1024
}
impl Default for SchedulerPolicy {
    fn default() -> Self {
        Self {
            revision: 1,
            enabled: true,
            charging_only: false,
            wifi_only: false,
            idle_only: false,
            daily_budget_seconds: 0,
            disk_budget_bytes: default_disk_budget(),
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct RuntimeConditions {
    pub charging: bool,
    pub unmetered: bool,
    pub idle: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomaticRule {
    pub id: String,
    pub revision: u64,
    pub enabled: bool,
    pub identity: PreparationIdentity,
    pub priority: i32,
}
pub struct SeparationSchedulerStore {
    connection: Mutex<Connection>,
}
fn storage(e: impl std::fmt::Display) -> TaskError {
    TaskError::Storage(e.to_string())
}
impl SeparationSchedulerStore {
    pub fn open(path: &Path) -> Result<Self, TaskError> {
        let db = Connection::open(path).map_err(storage)?;
        db.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(storage)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS scheduler_policy_v1(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS scheduler_runtime_v1(id INTEGER PRIMARY KEY CHECK(id=1),reason TEXT);
            INSERT OR IGNORE INTO scheduler_runtime_v1 VALUES(1,'PLATFORM_NOT_RUNNING');
            CREATE TABLE IF NOT EXISTS scheduler_usage_v1(day INTEGER PRIMARY KEY,spent_ms INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS scheduler_rules_v1(id TEXT PRIMARY KEY,revision INTEGER NOT NULL,enabled INTEGER NOT NULL,json TEXT NOT NULL,admitted_revision INTEGER NOT NULL DEFAULT 0);").map_err(storage)?;
        db.execute(
            "INSERT OR IGNORE INTO scheduler_policy_v1 VALUES(1,?1)",
            [serde_json::to_string(&SchedulerPolicy::default()).map_err(storage)?],
        )
        .map_err(storage)?;
        Ok(Self {
            connection: Mutex::new(db),
        })
    }
    pub fn policy(&self) -> Result<SchedulerPolicy, TaskError> {
        let json: String = self
            .connection
            .lock()
            .map_err(storage)?
            .query_row("SELECT json FROM scheduler_policy_v1 WHERE id=1", [], |r| {
                r.get(0)
            })
            .map_err(storage)?;
        serde_json::from_str(&json).map_err(storage)
    }
    pub fn update_policy(&self, mut policy: SchedulerPolicy) -> Result<SchedulerPolicy, TaskError> {
        if policy.disk_budget_bytes < 256 * 1024 * 1024
            || policy.disk_budget_bytes > 1024 * 1024 * 1024 * 1024
        {
            return Err(TaskError::Invalid(
                "disk budget must be 256 MiB to 1 TiB".into(),
            ));
        }
        if policy.daily_budget_seconds > 86400 {
            return Err(TaskError::Invalid("daily budget exceeds one day".into()));
        }
        let mut db = self.connection.lock().map_err(storage)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let old: SchedulerPolicy = serde_json::from_str(
            &tx.query_row::<String, _, _>(
                "SELECT json FROM scheduler_policy_v1 WHERE id=1",
                [],
                |r| r.get(0),
            )
            .map_err(storage)?,
        )
        .map_err(storage)?;
        if policy.revision != old.revision {
            return Err(TaskError::Conflict);
        }
        policy.revision = old.revision.checked_add(1).ok_or(TaskError::Conflict)?;
        tx.execute(
            "UPDATE scheduler_policy_v1 SET json=?1 WHERE id=1",
            [serde_json::to_string(&policy).map_err(storage)?],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(policy)
    }
    /// Active wall time is charged, including source preparation. UTC days; a clock
    /// rollback never opens a second budget for an earlier day.
    pub fn charge(&self, now_ms: i64, elapsed_ms: u64) -> Result<u64, TaskError> {
        if now_ms < 0 || elapsed_ms > 60000 {
            return Err(TaskError::Invalid(
                "invalid budget accounting interval".into(),
            ));
        }
        let mut db = self.connection.lock().map_err(storage)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let latest: Option<i64> = tx
            .query_row("SELECT MAX(day) FROM scheduler_usage_v1", [], |r| r.get(0))
            .map_err(storage)?;
        let day = (now_ms / 86400000).max(latest.unwrap_or(0));
        tx.execute("INSERT INTO scheduler_usage_v1 VALUES(?1,?2) ON CONFLICT(day) DO UPDATE SET spent_ms=spent_ms+excluded.spent_ms",params![day,elapsed_ms as i64]).map_err(storage)?;
        let spent: i64 = tx
            .query_row(
                "SELECT spent_ms FROM scheduler_usage_v1 WHERE day=?1",
                [day],
                |r| r.get(0),
            )
            .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(spent as u64)
    }
    pub fn permitted(
        &self,
        env: RuntimeConditions,
        now_ms: i64,
    ) -> Result<Option<&'static str>, TaskError> {
        let policy = self.policy()?;
        let reason = if !policy.enabled {
            Some("SCHEDULER_DISABLED")
        } else if policy.charging_only && !env.charging {
            Some("CHARGING_REQUIRED")
        } else if policy.wifi_only && !env.unmetered {
            Some("UNMETERED_NETWORK_REQUIRED")
        } else if policy.idle_only && !env.idle {
            Some("DEVICE_IDLE_REQUIRED")
        } else if policy.daily_budget_seconds > 0
            && self.charge(now_ms, 0)? >= u64::from(policy.daily_budget_seconds) * 1000
        {
            Some("DAILY_BUDGET_EXHAUSTED")
        } else {
            None
        };
        Ok(reason)
    }
    pub fn set_reason(&self, reason: Option<&str>) -> Result<(), TaskError> {
        self.connection
            .lock()
            .map_err(storage)?
            .execute(
                "UPDATE scheduler_runtime_v1 SET reason=?1 WHERE id=1",
                [reason],
            )
            .map_err(storage)?;
        Ok(())
    }
    pub fn reason(&self) -> Result<Option<String>, TaskError> {
        self.connection
            .lock()
            .map_err(storage)?
            .query_row(
                "SELECT reason FROM scheduler_runtime_v1 WHERE id=1",
                [],
                |r| r.get(0),
            )
            .map_err(storage)
    }
    pub fn put_rule(&self, mut rule: AutomaticRule) -> Result<AutomaticRule, TaskError> {
        rule.identity.key()?;
        if rule.id.is_empty() || rule.id.len() > 128 || !(0..=50).contains(&rule.priority) {
            return Err(TaskError::Invalid("invalid automatic rule".into()));
        }
        let mut db = self.connection.lock().map_err(storage)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let current: Option<i64> = tx
            .query_row(
                "SELECT revision FROM scheduler_rules_v1 WHERE id=?1",
                [&rule.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if rule.revision != current.unwrap_or(0) as u64 {
            return Err(TaskError::Conflict);
        }
        if current.is_none()
            && tx
                .query_row::<i64, _, _>("SELECT COUNT(*) FROM scheduler_rules_v1", [], |r| r.get(0))
                .map_err(storage)?
                >= 1000
        {
            return Err(TaskError::Invalid("automatic rule limit reached".into()));
        }
        rule.revision = rule
            .revision
            .checked_add(1)
            .filter(|v| *v <= i64::MAX as u64)
            .ok_or(TaskError::Conflict)?;
        tx.execute("INSERT INTO scheduler_rules_v1(id,revision,enabled,json) VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,enabled=excluded.enabled,json=excluded.json",params![rule.id,rule.revision as i64,rule.enabled,serde_json::to_string(&rule).map_err(storage)?]).map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(rule)
    }
    pub fn rules(&self) -> Result<Vec<AutomaticRule>, TaskError> {
        let db = self.connection.lock().map_err(storage)?;
        let mut stmt = db
            .prepare("SELECT json FROM scheduler_rules_v1 ORDER BY id LIMIT 1000")
            .map_err(storage)?;
        stmt.query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?
            .map(|r| serde_json::from_str(&r.map_err(storage)?).map_err(storage))
            .collect()
    }
    pub fn pending_rules(&self) -> Result<Vec<AutomaticRule>, TaskError> {
        let db = self.connection.lock().map_err(storage)?;
        let mut stmt=db.prepare("SELECT json FROM scheduler_rules_v1 WHERE enabled=1 AND admitted_revision!=revision ORDER BY id LIMIT 32").map_err(storage)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?;
        rows.map(|r| serde_json::from_str(&r.map_err(storage)?).map_err(storage))
            .collect()
    }
    /// The callback only admits a durable request and must deduplicate its stable ID.
    pub fn admit_rule(
        &self,
        rule: &AutomaticRule,
        admit: impl FnOnce(&str) -> Result<(), TaskError>,
    ) -> Result<bool, TaskError> {
        let mut db = self.connection.lock().map_err(storage)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let current: Option<(i64, bool, i64)> = tx
            .query_row(
                "SELECT revision,enabled,admitted_revision FROM scheduler_rules_v1 WHERE id=?1",
                [&rule.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        if !current.is_some_and(|(revision, enabled, admitted)| {
            revision as u64 == rule.revision && enabled && admitted < revision
        }) {
            return Ok(false);
        }
        let request = format!("rule:{}:{}", rule.id, rule.revision);
        admit(&request)?;
        tx.execute(
            "UPDATE scheduler_rules_v1 SET admitted_revision=revision WHERE id=?1",
            [&rule.id],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::separation_preparation::SeparationPreparation;
    use super::*;
    fn rule() -> AutomaticRule {
        AutomaticRule {
            id: "nightly".into(),
            revision: 0,
            enabled: true,
            priority: 10,
            identity: PreparationIdentity {
                provider: "bilibili".into(),
                video_id: "video".into(),
                part_id: "part".into(),
                source_version: "".into(),
                model_hash: "a".repeat(64),
                processing_version: "test".into(),
            },
        }
    }
    #[test]
    fn policy_conditions_and_budget_survive_restart_and_clock_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scheduler.db");
        let store = SeparationSchedulerStore::open(&path).unwrap();
        let mut policy = store.policy().unwrap();
        policy.charging_only = true;
        policy.wifi_only = true;
        policy.idle_only = true;
        policy.daily_budget_seconds = 2;
        store.update_policy(policy.clone()).unwrap();
        assert!(matches!(
            store.update_policy(policy),
            Err(TaskError::Conflict)
        ));
        let mut env = RuntimeConditions::default();
        assert_eq!(
            store.permitted(env, 86400000).unwrap(),
            Some("CHARGING_REQUIRED")
        );
        env.charging = true;
        assert_eq!(
            store.permitted(env, 86400000).unwrap(),
            Some("UNMETERED_NETWORK_REQUIRED")
        );
        env.unmetered = true;
        assert_eq!(
            store.permitted(env, 86400000).unwrap(),
            Some("DEVICE_IDLE_REQUIRED")
        );
        env.idle = true;
        assert_eq!(store.permitted(env, 86400000).unwrap(), None);
        store.charge(86400000, 2000).unwrap();
        drop(store);
        let store = SeparationSchedulerStore::open(&path).unwrap();
        assert_eq!(
            store.permitted(env, 86400000).unwrap(),
            Some("DAILY_BUDGET_EXHAUSTED")
        );
        assert_eq!(
            store.permitted(env, 0).unwrap(),
            Some("DAILY_BUDGET_EXHAUSTED")
        );
        assert_eq!(store.permitted(env, 172800000).unwrap(), None);
    }
    #[test]
    fn committed_child_admission_is_deduplicated_after_parent_failure_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scheduler.db");
        let queue = SeparationPreparation::open(&dir.path().join("preparation.db")).unwrap();
        let store = SeparationSchedulerStore::open(&path).unwrap();
        let rule = store.put_rule(rule()).unwrap();
        let mut first = None;
        let failure = store.admit_rule(&rule, |request| {
            first = Some(queue.ensure(&rule.identity, request, rule.priority, 1000)?);
            Err(TaskError::Storage(
                "injected crash after child commit".into(),
            ))
        });
        assert!(failure.is_err());
        drop(store);
        let store = SeparationSchedulerStore::open(&path).unwrap();
        assert_eq!(store.pending_rules().unwrap().len(), 1);
        assert!(
            store
                .admit_rule(&rule, |request| {
                    let retried = queue.ensure(&rule.identity, request, rule.priority, 2000)?;
                    assert_eq!(first.as_ref().unwrap().id, retried.id);
                    assert_eq!(first.as_ref().unwrap().revision, retried.revision);
                    Ok(())
                })
                .unwrap()
        );
        assert!(store.pending_rules().unwrap().is_empty());
        assert!(
            !store
                .admit_rule(&rule, |_| panic!("duplicate admission"))
                .unwrap()
        );
    }
    #[test]
    fn disabling_rule_fences_an_already_read_dispatch() {
        let dir = tempfile::tempdir().unwrap();
        let store = SeparationSchedulerStore::open(&dir.path().join("scheduler.db")).unwrap();
        let old = store.put_rule(rule()).unwrap();
        let mut disabled = old.clone();
        disabled.enabled = false;
        let disabled = store.put_rule(disabled).unwrap();
        assert!(store.pending_rules().unwrap().is_empty());
        assert!(
            !store
                .admit_rule(&old, |_| panic!("stale admission"))
                .unwrap()
        );
        assert!(
            !store
                .admit_rule(&disabled, |_| panic!("disabled admission"))
                .unwrap()
        );
        assert!(matches!(store.put_rule(old), Err(TaskError::Conflict)));
    }
}
