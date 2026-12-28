use super::*;
use super::super::{phase::manifest, tests::{fixture, Database}};
use autoference_core::research_selection::{Cost, Direction, Metric, fidelity::RequestFailure};
use std::path::PathBuf;

fn database() -> (Database, PathBuf, ScreenCandidate) {
    let (db, _, configuration) = fixture();
    db.execute_batch("DELETE FROM runs;
        CREATE TABLE research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL);
        CREATE TABLE campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL);
        CREATE INDEX campaign_members ON campaign_sessions(campaign_id,run_id);").unwrap();
    let home = Path::new(db.path().unwrap()).parent().unwrap().to_owned();
    let cost = Some(Cost { unit: "ms".into(), upper: 10_000 });
    (db, home, ScreenCandidate { configuration, cost })
}

fn observed() -> CpuArtifacts<'static> {
    CpuArtifacts {
        model_sha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        binary_sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        context_capacity: 524288, kv_precision: "q8_0",
    }
}

fn start<'a>(db: &'a mut Connection, home: &Path) -> Result<Session<'a>, SessionError> {
    let meta = manifest();
    let scope = ObjectiveScope { domain: "inference".into(),
        workload: "v6-cold-screen-512-64".into(),
        protocol: meta["protocol"].as_str().unwrap().into(), objective: "gen".into(),
        metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
            direction: Direction::Maximize, limit: None }] };
    let funds = Budget { unit: "ms".into(), total: 40_000, protected: 30_000, max_choices: 3 };
    Session::start(db, home, meta, &observed(), scope, &funds, 41_000, 1_000)
}

fn statuses(db: &Connection) -> (String, String) {
    db.query_row("SELECT r.status, e.status FROM runs r JOIN experiments e ON e.run_id=r.id
        WHERE r.ended IS NOT NULL AND e.ended IS NOT NULL", [],
        |row| Ok((row.get(0)?, row.get(1)?))).unwrap()
}

#[test]
fn negative_exhausts_the_only_candidate_but_abort_interrupts_the_run() {
    for abort in [false, true] {
        let (mut db, home, candidate) = database();
        let mut session = start(&mut db, &home).unwrap();
        let candidates = [candidate];
        let cancel = AtomicBool::new(false);
        let outcome = session.next(&observed(), &candidates, 1, &cancel, |_, _, _| {
            if abort {
                cancel.store(true, std::sync::atomic::Ordering::Release);
                (Err(RequestFailure::Aborted), true)
            } else {
                (Err(RequestFailure::Negative), true)
            }
        }, || Some(json!({"source":"autoference","synthetic":false,"physical_execution_started":true,
            "guard":{"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,
                "watchdog_returncode":0}}))).unwrap();
        assert_eq!(outcome, Some(if abort { Outcome::Aborted } else { Outcome::Negative }));
        let again = session.next(&observed(), &candidates, 2, &AtomicBool::new(false),
            |_, _, _| panic!("measured twice"), || panic!("duplicate proof"));
        if abort { assert!(again.is_err()); } else { assert_eq!(again.unwrap(), None); }
        session.finish().unwrap();
        let expected = if abort { ("interrupted", "interrupted") } else { ("completed", "error") };
        assert_eq!(statuses(&db), (expected.0.into(), expected.1.into()));
    }
}

#[test]
fn only_an_unlocked_owned_session_can_be_recovered() {
    let (mut db, home, candidate) = database();
    let mut second = Connection::open(db.path().unwrap()).unwrap();
    second.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;").unwrap();
    let (mut other, _, _) = database();
    {
        let _active = start(&mut db, &home).unwrap();
        assert!(matches!(start(&mut other, &home), Err(SessionError::Busy)));
        assert_eq!(recover(&mut second, &home, "fixture"), Err(SessionError::Busy));
    }
    let raw: String = db.query_row("SELECT metadata FROM runs", [], |row| row.get(0)).unwrap();
    let meta = serde_json::from_str(&raw).unwrap();
    super::super::ScreenRecord::begin(&mut db, &meta, &candidate.configuration, "random").unwrap();
    recover(&mut db, &home, "fixture").unwrap();
    assert_eq!(statuses(&db), ("abandoned".into(), "abandoned".into()));
}

#[test]
fn foreign_run_is_left_running() {
    let (mut db, home, _) = database();
    let meta = manifest();
    db.execute("INSERT INTO runs VALUES ('fixture',?1,1.0,NULL,'running',?2)",
        params![meta["signature"].as_str(), meta.to_string()]).unwrap();
    assert!(recover(&mut db, &home, "fixture").is_err());
    assert_eq!(db.query_row("SELECT status FROM runs WHERE ended IS NULL", [],
        |row| row.get::<_, String>(0)).unwrap(), "running");
}

#[test]
fn unusable_lock_directory_is_distinct_from_an_active_owner() {
    let (mut db, home, _) = database();
    std::fs::write(home.join(".cache"), b"file").unwrap();
    assert!(matches!(start(&mut db, &home), Err(SessionError::Store(StoreError::Unavailable))));
}

#[test]
fn membership_collision_rolls_back_both_parent_inserts() {
    let (mut db, home, _) = database();
    db.execute_batch("PRAGMA foreign_keys=OFF;
        INSERT INTO campaign_sessions VALUES('fixture','original','fresh');
        PRAGMA foreign_keys=ON;").unwrap();
    // SQLite counts successful writes even when their transaction rolls back.
    let changes = |conn: &Connection| conn.query_row("SELECT total_changes()", [],
        |row| row.get::<_, i64>(0)).unwrap();
    let before = changes(&db);
    assert!(start(&mut db, &home).is_err());
    assert_eq!(changes(&db) - before, 2);
    assert!(db.is_autocommit());
    assert!(db.query_row("SELECT NOT EXISTS(SELECT 1 FROM runs)
        AND NOT EXISTS(SELECT 1 FROM research_campaigns)
        AND EXISTS(SELECT 1 FROM campaign_sessions WHERE run_id='fixture' AND campaign_id='original')",
        [], |row| row.get::<_, bool>(0)).unwrap());
}

#[test]
fn missing_membership_table_leaves_no_partial_session() {
    let (mut db, home, _) = database();
    db.execute("DROP TABLE campaign_sessions", []).unwrap();
    assert!(start(&mut db, &home).is_err());
    assert!(db.is_autocommit());
    assert_eq!(db.query_row("SELECT (SELECT count(*) FROM runs)+(SELECT count(*) FROM research_campaigns)",
        [], |row| row.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn changed_evidence_prevents_session_completion() {
    let (mut db, home, candidate) = database();
    let writer = Connection::open(db.path().unwrap()).unwrap();
    let mut session = start(&mut db, &home).unwrap();
    let candidates = [candidate];
    let stop = AtomicBool::new(true);
    assert_eq!(session.next(&observed(), &candidates, 1, &stop,
        |_, _, _| panic!("cancelled"), || panic!("never launched")).unwrap(), Some(Outcome::Aborted));
    assert_eq!(writer.execute("UPDATE experiments SET data='{}'", []).unwrap(), 1);
    assert!(session.finish().is_err());
    recover(&mut db, &home, "fixture").unwrap();
    assert_eq!(statuses(&db), ("abandoned".into(), "interrupted".into()));
}

#[test]
fn empty_search_releases_the_run_without_claiming_measurements() {
    let (mut db, home, _) = database();
    let mut session = start(&mut db, &home).unwrap();
    assert_eq!(session.next(&observed(), &[], 1, &AtomicBool::new(false),
        |_, _, _| panic!("empty pool"), || panic!("never launched")).unwrap(), None);
    session.finish().unwrap();
    let empty: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM runs
        WHERE status='not_run' AND ended IS NOT NULL) AND NOT EXISTS(SELECT 1 FROM experiments)",
        [], |r| r.get(0)).unwrap();
    assert!(empty);
}
