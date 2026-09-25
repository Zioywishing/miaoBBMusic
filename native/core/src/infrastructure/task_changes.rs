//! A bounded change journal committed atomically by repository triggers.
use crate::application::separation::TaskError;
use rusqlite::{Connection, params};
#[derive(Debug)]
pub struct TaskChange {
    pub sequence: i64,
    pub id: String,
    pub revision: i64,
    pub generation: i64,
}
pub struct Changes {
    pub gap: bool,
    pub rows: Vec<TaskChange>,
}
pub fn initialize(db: &Connection, table: &'static str) -> rusqlite::Result<()> {
    assert!(matches!(table, "preparation_v1" | "separation_tasks"));
    db.execute_batch(&format!("CREATE TABLE IF NOT EXISTS task_changes_v1(sequence INTEGER PRIMARY KEY AUTOINCREMENT,id TEXT NOT NULL,revision INTEGER NOT NULL,generation INTEGER NOT NULL);
        CREATE TRIGGER IF NOT EXISTS task_change_insert_v1 AFTER INSERT ON {table} BEGIN
          INSERT INTO task_changes_v1(id,revision,generation) VALUES(NEW.id,NEW.revision,NEW.generation);
          DELETE FROM task_changes_v1 WHERE sequence <= (SELECT MAX(sequence)-4096 FROM task_changes_v1);
        END;
        CREATE TRIGGER IF NOT EXISTS task_change_update_v1 AFTER UPDATE ON {table} WHEN NEW.revision != OLD.revision BEGIN
          INSERT INTO task_changes_v1(id,revision,generation) VALUES(NEW.id,NEW.revision,NEW.generation);
          DELETE FROM task_changes_v1 WHERE sequence <= (SELECT MAX(sequence)-4096 FROM task_changes_v1);
        END;"))
}
pub fn read(db: &Connection, after: i64) -> Result<Changes, TaskError> {
    let storage = |e: rusqlite::Error| TaskError::Storage(e.to_string());
    let oldest: Option<i64> = db
        .query_row("SELECT MIN(sequence) FROM task_changes_v1", [], |r| {
            r.get(0)
        })
        .map_err(storage)?;
    let mut statement=db.prepare("SELECT sequence,id,revision,generation FROM task_changes_v1 WHERE sequence>?1 ORDER BY sequence LIMIT 256").map_err(storage)?;
    let rows = statement
        .query_map(params![after], |r| {
            Ok(TaskChange {
                sequence: r.get(0)?,
                id: r.get(1)?,
                revision: r.get(2)?,
                generation: r.get(3)?,
            })
        })
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)?;
    Ok(Changes {
        gap: after > 0 && oldest.is_some_and(|v| after < v - 1),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mutations_are_atomic_and_trimmed_history_signals_a_gap() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE preparation_v1(id TEXT PRIMARY KEY,revision INTEGER,generation INTEGER);INSERT INTO preparation_v1 VALUES('task',1,0);").unwrap();
        initialize(&db, "preparation_v1").unwrap();
        {
            let tx = db.transaction().unwrap();
            tx.execute("UPDATE preparation_v1 SET revision=2", [])
                .unwrap();
        }
        assert!(
            read(&db, 0).unwrap().rows.is_empty(),
            "rolled back task must not publish a change"
        );
        for _ in 0..4200 {
            db.execute("UPDATE preparation_v1 SET revision=revision+1", [])
                .unwrap();
        }
        let count: i64 = db
            .query_row("SELECT COUNT(*) FROM task_changes_v1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 4096);
        let changes = read(&db, 1).unwrap();
        assert!(changes.gap);
        assert_eq!(changes.rows.len(), 256);
        assert!(
            changes
                .rows
                .windows(2)
                .all(|w| w[1].sequence > w[0].sequence)
        );
    }
}
