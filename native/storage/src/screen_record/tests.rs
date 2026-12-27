use super::ScreenRecord;
use autoference_core::canonical_json;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

// Close SQLite before removing the directory, including on Windows.
pub(super) struct Database(Connection, crate::experiment_record::tests::Dir);

impl std::ops::Deref for Database {
    type Target = Connection;
    fn deref(&self) -> &Connection { &self.0 }
}

impl std::ops::DerefMut for Database {
    fn deref_mut(&mut self) -> &mut Connection { &mut self.0 }
}

pub(super) fn fixture() -> (Database, Value, Value) {
    let dir = crate::experiment_record::tests::Dir::new();
    let db = Database(Connection::open(dir.file()).unwrap(), dir);
    let (meta, config) = populate(&db);
    (db, meta, config)
}

fn populate(db: &Connection) -> (Value, Value) {
    // database.py version 1, including its experiment indexes.
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
        CREATE TABLE IF NOT EXISTS experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
        CREATE INDEX IF NOT EXISTS exp_signature ON experiments(signature,status,phase,config_key);
        CREATE INDEX IF NOT EXISTS exp_run_status ON experiments(run_id,status,id);
        PRAGMA user_version=1;").unwrap();
    let signature = "d".repeat(64);
    let meta = json!({"session_id":"fixture", "signature":signature});
    db.execute("INSERT INTO runs VALUES ('fixture',?1,1.0,NULL,'running',?2)",
        params![signature, meta.to_string()]).unwrap();
    let config = json!({"affinity":"all","threads":2,"threads_batch":2,
        "batch":64,"ubatch":32,"gpu_layers":0,"kv_offload":false});
    (meta, config)
}

#[test]
fn memory_and_temporary_databases_cannot_reserve_a_screen() {
    for mut db in [Connection::open_in_memory().unwrap(), Connection::open("").unwrap()] {
        let (meta, config) = populate(&db);
        assert!(ScreenRecord::begin(&mut db, &meta, &config, "random").is_err());
        let rows: i64 = db.query_row("SELECT count(*) FROM experiments", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0);
    }
}

#[test]
fn an_interruption_leaves_a_committed_running_experiment() {
    let (mut db, meta, config) = fixture();
    let id = ScreenRecord::begin(&mut db, &meta, &config, "random").unwrap().id;
    assert!(db.is_autocommit());
    let Database(connection, dir) = db;
    drop(connection);
    let db = Connection::open(dir.file()).unwrap();
    let key: String = db.query_row("SELECT config_key FROM experiments WHERE id=?1
        AND run_id='fixture' AND status='running' AND ended IS NULL AND phase='screen'
        AND category='random'", [id], |r| r.get(0)).unwrap();
    assert_eq!(key, canonical_json(&config).unwrap());
}

#[test]
fn error_receipt_matches_the_committed_experiment() {
    let (mut db, meta, config) = fixture();
    let rec = ScreenRecord::begin(&mut db, &meta, &config, "random").unwrap();
    let id = rec.id;
    let receipt = rec.finish(&mut db, "error", &json!({}), || true).unwrap();
    assert!(db.is_autocommit());
    let key: String = db.query_row("SELECT config_key FROM experiments WHERE id=?1
        AND status='error' AND ended IS NOT NULL", [id], |r| r.get(0)).unwrap();
    assert_eq!(key, canonical_json(&config).unwrap());
    assert_eq!(receipt["id"], id);
    assert_eq!(receipt["key"], key);
    assert_eq!(receipt["config"], config);
    assert_eq!(receipt["status"], "error");
}

#[test]
fn finish_refuses_a_stale_row_or_changed_run() {
    for change in [
        "DELETE FROM experiments",
        "UPDATE experiments SET status='abandoned', ended=2.0",
        "UPDATE experiments SET config='{}'",
        "UPDATE experiments SET run_id='foreign'",
        "UPDATE runs SET status='abandoned', ended=2.0",
        "UPDATE runs SET metadata='{}'",
    ] {
        let (mut db, meta, config) = fixture();
        let rec = ScreenRecord::begin(&mut db, &meta, &config, "random").unwrap();
        assert_eq!(db.execute(change, []).unwrap(), 1);
        assert!(rec.finish(&mut db, "error", &json!({}), || true).is_err(), "{change}");
        let updated: i64 = db.query_row("SELECT count(*) FROM experiments WHERE status='error'",
            [], |r| r.get(0)).unwrap();
        assert_eq!(updated, 0, "{change}");
    }
}

#[test]
fn a_foreign_run_or_an_experiment_trigger_prevents_reservation() {
    let (mut db, meta, config) = fixture();
    let mut foreign = meta.clone();
    foreign["session_id"] = json!("foreign");
    assert!(ScreenRecord::begin(&mut db, &foreign, &config, "random").is_err());
    db.execute_batch("CREATE TRIGGER unexpected AFTER INSERT ON experiments
        BEGIN UPDATE experiments SET status='ok'; END;").unwrap();
    assert!(ScreenRecord::begin(&mut db, &meta, &config, "random").is_err());
    let rows: i64 = db.query_row("SELECT count(*) FROM experiments", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0);
}

#[test]
fn an_untrusted_connection_or_temporary_trigger_cannot_change_history() {
    for statement in [
        "PRAGMA trusted_schema=ON",
        "PRAGMA synchronous=OFF",
        "PRAGMA journal_mode=MEMORY",
        "PRAGMA user_version=2",
        "ALTER TABLE experiments ADD COLUMN extra TEXT",
        "CREATE TEMP TRIGGER changed AFTER UPDATE ON main.experiments
         BEGIN DELETE FROM experiments; END",
    ] {
        let (mut db, meta, config) = fixture();
        let rec = ScreenRecord::begin(&mut db, &meta, &config, "random").unwrap();
        db.execute_batch(statement).unwrap();
        assert!(rec.finish(&mut db, "error", &json!({}), || true).is_err());
        assert_eq!(db.query_row("SELECT status FROM experiments", [], |r| r.get::<_, String>(0))
            .unwrap(), "running");
    }
}

#[test]
fn losing_authorization_inside_the_write_transaction_rolls_back() {
    let (mut db, meta, config) = fixture();
    let rec = ScreenRecord::begin(&mut db, &meta, &config, "random").unwrap();
    assert!(rec.finish(&mut db, "ok", &json!({}), || false).is_err());
    let pending: bool = db.query_row("SELECT status='running' AND ended IS NULL AND data='{}'
        FROM experiments", [], |r| r.get(0)).unwrap();
    assert!(pending);
}

#[test]
fn stale_history_cannot_repeat_an_attempt_or_overlap_an_unfinished_one() {
    let (mut db, meta, config) = fixture();
    let mut other = config.clone();
    other["batch"] = json!(128);
    let first = ScreenRecord::begin(&mut db, &meta, &config, "random").unwrap();
    assert!(ScreenRecord::begin(&mut db, &meta, &other, "random").is_err());
    first.finish(&mut db, "error", &json!({}), || true).unwrap();
    assert!(ScreenRecord::begin(&mut db, &meta, &config, "novelty").is_err());
    assert!(ScreenRecord::begin(&mut db, &meta, &other, "random").is_ok());
}
