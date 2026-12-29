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
    start_with(db, home, manifest())
}

fn terms(meta: &Value) -> (ObjectiveScope, Budget) {
    let scope = ObjectiveScope { domain: "inference".into(),
        workload: "v6-cold-screen-512-64".into(),
        protocol: meta["protocol"].as_str().unwrap().into(), objective: "gen".into(),
        metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
            direction: Direction::Maximize, limit: None }] };
    let funds = Budget { unit: "ms".into(), total: 40_000, protected: 30_000, max_choices: 3 };
    (scope, funds)
}

fn start_with<'a>(db: &'a mut Connection, home: &Path, meta: Value) -> Result<Session<'a>, SessionError> {
    let (scope, funds) = terms(&meta);
    Session::start(db, home, meta, &observed(), scope, &funds, 41_000, 1_000)
}

fn resume<'a>(db: &'a mut Connection, home: &Path, mut meta: Value, previous: &str,
    cancel: &Arc<AtomicBool>) -> Result<Session<'a>, SessionError>
{
    meta["session_id"] = json!("continued");
    let (scope, funds) = terms(&meta);
    Session::resume(db, home, meta, &observed(), scope, &funds, 41_000, 1_000, previous, cancel)
}

fn statuses(db: &Connection) -> (String, String) {
    db.query_row("SELECT r.status, e.status FROM runs r JOIN experiments e ON e.run_id=r.id
        WHERE r.ended IS NOT NULL AND e.ended IS NOT NULL", [],
        |row| Ok((row.get(0)?, row.get(1)?))).unwrap()
}

fn prior_unsafe(db: &Connection, mut config: Value) {
    config["cpu_moe"] = json!(false);
    let signature = "e".repeat(64);
    db.execute("INSERT INTO runs VALUES ('prior',?1,1.0,2.0,'interrupted','{}')",
        [&signature]).unwrap();
    db.execute("INSERT INTO experiments
        (run_id,signature,phase,category,config_key,config,started,ended,status,data)
        VALUES ('prior',?1,'screen','random',?2,?3,1.0,2.0,'unsafe',?4)",
        params![signature, canonical_json(&config).unwrap(), config.to_string(),
            json!({"config":config}).to_string()]).unwrap();
}

#[test]
fn unsafe_alias_excludes_only_its_cell_across_signatures() {
    let (mut db, home, mut candidate) = database();
    prior_unsafe(&db, candidate.configuration.clone());
    let mut session = start(&mut db, &home).unwrap();
    let cancel = AtomicBool::new(false);
    assert_eq!(session.next(&observed(), std::slice::from_ref(&candidate), 1, &cancel,
        |_, _, _| panic!("unsafe retry"), || panic!("unexpected proof")).unwrap(), None);
    assert_eq!(session.progress().unwrap().screens, 0);
    assert_eq!(session.db.query_row("SELECT COUNT(*) FROM experiments", [],
        |r| r.get::<_, i64>(0)).unwrap(), 1);
    candidate.configuration["batch"] = json!(128);
    assert_eq!(session.next(&observed(), &[candidate], 2, &cancel,
        |_, _, _| (Err(RequestFailure::Negative), true), || Some(proof())).unwrap(),
        Some(Outcome::Negative));
    session.finish().unwrap();
}

#[test]
fn legacy_cpu_options_preserve_the_matching_veto_without_blocking_other_cells() {
    let (mut db, home, mut candidate) = database();
    let mut legacy = candidate.configuration.clone();
    legacy["load_mode"] = json!("mmap");
    prior_unsafe(&db, legacy);
    let cancel = AtomicBool::new(false);
    let mut session = start(&mut db, &home).unwrap();
    assert_eq!(session.next(&observed(), std::slice::from_ref(&candidate), 1, &cancel,
        |_, _, _| panic!("legacy retry"), || panic!()).unwrap(), None);
    candidate.configuration["batch"] = json!(128);
    assert_eq!(session.next(&observed(), &[candidate], 2, &cancel,
        |_, _, _| (Err(RequestFailure::Negative), true), || Some(proof())).unwrap(),
        Some(Outcome::Negative));
    session.finish().unwrap();
}

#[test]
fn hybrid_veto_does_not_consume_a_cpu_candidate() {
    let (mut db, home, candidate) = database();
    let mut hybrid = candidate.configuration.clone();
    hybrid["gpu_layers"] = json!(1);
    prior_unsafe(&db, hybrid);
    let mut meta = manifest();
    meta["baseline"] = candidate.configuration.clone();
    let mut session = start_with(&mut db, &home, meta).unwrap();
    assert_eq!(session.next(&observed(), &[candidate], 1, &AtomicBool::new(false),
        |_, _, _| (Err(RequestFailure::Negative), true), || Some(proof())).unwrap(),
        Some(Outcome::Negative));
    session.finish().unwrap();
}

#[test]
fn excess_veto_history_refuses_instead_of_truncating() {
    let (mut db, home, candidate) = database();
    let mut hybrid = candidate.configuration;
    hybrid["gpu_layers"] = json!(1);
    prior_unsafe(&db, hybrid);
    db.execute("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<?1)
        INSERT INTO experiments(run_id,config_key,config,status)
        SELECT run_id,config_key,config,status FROM experiments,n WHERE id=1",
        [autoference_core::historical_learning::MAX_ROWS as i64]).unwrap();
    assert!(start(&mut db, &home).is_err());
    assert_eq!(db.query_row("SELECT COUNT(*) FROM runs WHERE id='fixture'", [],
        |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn unsafe_baseline_or_inconsistent_veto_key_refuses_start() {
    let (mut db, home, candidate) = database();
    prior_unsafe(&db, candidate.configuration.clone());
    let mut meta = manifest();
    meta["baseline"] = candidate.configuration;
    assert!(start_with(&mut db, &home, meta).is_err());
    // A duplicate property would collapse to the same canonical key with
    // ordinary JSON decoding. Reject the ambiguity before writing a run.
    db.execute("UPDATE experiments SET config='{\"batch\":256,' || substr(config,2)", []).unwrap();
    assert!(start(&mut db, &home).is_err());
    db.execute("UPDATE experiments SET config=config_key", []).unwrap();
    db.execute("UPDATE experiments SET config_key='{}' WHERE run_id='prior'", []).unwrap();
    assert!(start(&mut db, &home).is_err());
    assert_eq!(db.query_row("SELECT COUNT(*) FROM runs WHERE id='fixture'", [],
        |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn negative_exhausts_the_only_candidate_but_abort_interrupts_the_run() {
    for abort in [false, true] {
        let (mut db, home, candidate) = database();
        let mut session = start(&mut db, &home).unwrap();
        let initial = session.progress().unwrap();
        assert_eq!((initial.screens, initial.finals, initial.negatives, initial.last, initial.elapsed_ms),
            (0, 0, 0, None, 0));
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
        let progress = session.progress().unwrap();
        assert_eq!((progress.screens, progress.finals, progress.negatives, progress.last),
            (1, 0, usize::from(!abort), outcome));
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

#[cfg(target_os = "linux")]
#[test]
fn desktop_recovery_requires_exclusive_ownership_and_guard_confirmation() {
    let (mut db, home, _) = database();
    let unexpected = |_| -> Result<(), SessionError> { panic!("unexpected recovery guard") };
    linux::reconcile(&mut db, &home, unexpected).unwrap();
    let mut second = Connection::open(db.path().unwrap()).unwrap();
    second.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;").unwrap();
    let mut meta = manifest();
    meta["session_id"] = json!("cpu-0123456789abcdef");
    {
        let _active = start_with(&mut db, &home, meta).unwrap();
        assert_eq!(linux::reconcile(&mut second, &home, unexpected), Err(SessionError::Busy));
    }
    db.execute("INSERT INTO runs(id,status) VALUES('cpu-fedcba9876543210','running')", []).unwrap();
    assert!(linux::reconcile(&mut db, &home, unexpected).is_err());
    db.execute("DELETE FROM runs WHERE id='cpu-fedcba9876543210'", []).unwrap();
    let changes = db.total_changes();
    assert_eq!(linux::reconcile(&mut db, &home, |has_experiments| {
        assert!(!has_experiments);
        Err::<(), _>(SessionError::Deadline)
    }), Err(SessionError::Deadline));
    assert_eq!(db.total_changes(), changes);

    db.execute("INSERT INTO experiments(run_id,phase,started,status,data)
        VALUES('cpu-0123456789abcdef','screen',1.0,'running','{}')", []).unwrap();
    let changes = db.total_changes();
    assert_eq!(linux::reconcile(&mut db, &home, |has_experiments| {
        assert!(has_experiments);
        Err::<(), _>(SessionError::Cancelled)
    }), Err(SessionError::Cancelled));
    assert_eq!(db.total_changes(), changes);
    let mut confirmed = false;
    linux::reconcile(&mut db, &home, |has_experiments| {
        assert!(has_experiments);
        confirmed = true;
        Ok(())
    }).unwrap();
    assert!(confirmed);
    assert_eq!(statuses(&db), ("abandoned".into(), "abandoned".into()));
    linux::reconcile(&mut db, &home, unexpected).unwrap();
    let mut next = manifest();
    next["session_id"] = json!("cpu-fedcba9876543210");
    drop(start_with(&mut db, &home, next).unwrap());
}

#[cfg(target_os = "linux")]
#[test]
fn desktop_recovery_never_adopts_another_session_namespace() {
    for id in ["fixture", "gpu-0123456789abcdef", "cpu-0123456789abcde", "cpu-0123456789abcdef0",
        "cpu-0123456789abcdeF", "cpu-0123456789abcdeg"] {
        let (mut db, home, _) = database();
        let mut meta = manifest();
        meta["session_id"] = json!(id);
        drop(start_with(&mut db, &home, meta).unwrap());
        let changes = db.total_changes();
        assert!(linux::reconcile(&mut db, &home, |_| -> Result<(), SessionError> { panic!("adopted {id}") }).is_err());
        assert_eq!(db.total_changes(), changes);
        assert!(start(&mut db, &home).is_err());
    }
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

fn sample(request: Request, native_generation_ms: f64) -> (Result<ColdSample, RequestFailure>, bool) {
    timed_sample(request, native_generation_ms, 1000.0)
}

fn timed_sample(request: Request, native_generation_ms: f64, native_prompt_ms: f64)
    -> (Result<ColdSample, RequestFailure>, bool)
{
    use autoference_core::{research_selection::fidelity::Timing, v6_workload::Counters};
    let count = u64::from(request.generated_tokens());
    let counts = Counters { evaluated_prompt: Some(request.prompt_tokens().into()),
        cached_prompt: Some(0), generated: Some(count), streamed: Some(count),
        truncated: Some(false), ..Counters::default() };
    let ids: Vec<_> = (0..request.generated_tokens()).collect();
    let timing = Timing { native_prompt_ms, native_generation_ms,
        first_chunk_seconds: 0.5, wall_seconds: 3.0 };
    (Ok(ColdSample::from_observation(request, counts, &ids, timing).unwrap()), true)
}

fn proof() -> Value {
    json!({"source":"autoference","synthetic":false,"physical_execution_started":true,
        "guard":{"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,
            "watchdog_returncode":0},
        "evidence":{"context_verified":true,"gpu_placement_verified":true,
            "kv_precision_log_evidence":true,"kv_placement_verified":true}})
}

fn final_proof(quality: bool) -> Option<Value> {
    let mut report = proof();
    if quality {
        report["quality"] = Value::Array(["arithmetic", "instruction", "rust", "logic",
            "refactor", "recall", "tool_use"].into_iter()
            .map(|name| json!({"name":name, "status":"pass"})).collect());
    }
    Some(report)
}

#[test]
fn final_requires_a_screen_and_its_own_quality_evidence() {
    // Leave room for a second final so a budget refusal cannot mask a duplicate.
    let cost = Cost { unit: "ms".into(), upper: 4_000 };
    for case in ["pass", "missing", "cancel", "fail", "spread", "failed_retraction", "settle_cancel", "settle_failure"] {
        let late_stop = matches!(case, "cancel" | "failed_retraction" | "settle_cancel" | "settle_failure");
        let negative = matches!(case, "fail" | "spread");
        let (mut db, home, candidate) = database();
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        if late_stop {
            let stop = cancel.clone();
            let mut commits = 0;
            db.commit_hook(Some(move || {
                // Session start, screen start/receipt/ack, final start/receipt/ack.
                commits += 1;
                let cancel_at = if case.starts_with("settle_") { 7 } else { 6 };
                if commits == cancel_at { stop.store(true, Ordering::Release); }
                matches!(case, "failed_retraction" | "settle_failure") && commits == cancel_at + 1
            })).unwrap();
        }
        let config = candidate.configuration.clone();
        let mut session = start(&mut db, &home).unwrap();
        assert!(session.run_final(&observed(), &config, &cost, &cancel,
            |_, _, _| panic!("unscreened"), || panic!("never launched")).is_err());
        let mut short = 0;
        let mut measure = |chosen: &Value, request: Request, _: Instant| {
            assert_eq!(chosen, &config);
            if request.prompt_tokens() == 512 { short += 1; }
            let faster = case == "spread" && request.prompt_tokens() == 512 && short == 3;
            sample(request, if faster { 1000.0 } else { 2000.0 })
        };
        assert_eq!(session.next(&observed(), &[candidate], 1, &cancel, &mut measure, || Some(proof())),
            Ok(Some(Outcome::StructurallyEligibleScreen)));
        let result = session.run_final(&observed(), &config, &cost, &cancel, measure, || {
            let mut report = final_proof(case != "missing")?;
            if case == "fail" { report["quality"][0]["status"] = json!("fail"); }
            Some(report)
        });
        if matches!(case, "failed_retraction" | "settle_failure") {
            assert!(result.is_err());
            assert!(session.finish().is_err());
            let receipt = |db: &Connection| db.query_row(
                "SELECT data FROM experiments WHERE phase='final'", [], |row| row.get::<_, String>(0)).unwrap();
            let saved = receipt(&db);
            assert_ne!(saved, "{}");
            recover(&mut db, &home, "fixture").unwrap();
            assert_eq!(receipt(&db), saved);
            assert!(db.query_row("SELECT status='abandoned' FROM runs WHERE ended IS NOT NULL",
                [], |r| r.get::<_, bool>(0)).unwrap());
        } else if late_stop {
            assert_eq!(result, Ok(Outcome::Aborted));
            session.finish().unwrap();
            assert!(db.query_row("SELECT status='interrupted' FROM runs WHERE ended IS NOT NULL",
                [], |r| r.get::<_, bool>(0)).unwrap());
        } else if case != "missing" {
            let expected = if negative { Outcome::Negative } else { Outcome::FinalUnqualified };
            assert_eq!(result, Ok(expected), "{case}");
            assert!(session.run_final(&observed(), &config, &cost, &cancel,
                |_, _, _| panic!("duplicate"), || panic!("duplicate proof")).is_err());
            session.finish().unwrap();
            assert_eq!(db.query_row("SELECT status FROM runs WHERE ended IS NOT NULL",
                [], |r| r.get::<_, String>(0)).unwrap(), "completed");
        } else {
            assert_eq!(result, Err(StoreError::InvalidRecord));
            assert!(session.finish().is_err());
        }
        let status = match case {
            "failed_retraction" | "settle_failure" => "abandoned", "cancel" | "settle_cancel" => "interrupted", "missing" => "unsafe", "pass" => "ok", _ => "negative",
        };
        if negative {
            let raw: String = db.query_row("SELECT data FROM experiments WHERE phase='final'",
                [], |r| r.get(0)).unwrap();
            let data: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(data["guard"], proof()["guard"]);
            assert_eq!(data["quality"].as_array().unwrap().len(), 7);
            assert_eq!(data["quality"][0]["status"], if case == "fail" { "fail" } else { "pass" });
            assert_eq!(data["screen"][0]["gen"], 32.0);
            assert_eq!(data["screen"][1]["gen"], if case == "spread" { 64.0 } else { 32.0 });
            assert_eq!(data["long"][0]["prompt_tokens"], 2048);
            assert_eq!(data["long"][1]["prompt_tokens"], 8192);
        }
        assert!(db.query_row("SELECT (SELECT count(*) FROM experiments)=2
            AND EXISTS(SELECT 1 FROM experiments WHERE phase='screen' AND status='ok')
            AND EXISTS(SELECT 1 FROM experiments WHERE phase='final' AND category='final_validation'
                AND ended IS NOT NULL AND status=?)", [status], |r| r.get::<_, bool>(0)).unwrap());
    }
}

fn completed_source(db: &mut Connection, home: &Path, first: &ScreenCandidate, positive: bool)
    -> ScreenCandidate
{
    let mut session = start(db, home).unwrap();
    let cancel = AtomicBool::new(false);
    if positive {
        assert_eq!(session.next(&observed(), std::slice::from_ref(first), 1, &cancel,
            |_, request, _| sample(request, 2000.0), || Some(proof())).unwrap(),
            Some(Outcome::StructurallyEligibleScreen));
    }
    let mut second = first.clone();
    second.configuration["batch"] = json!(128);
    assert_eq!(session.next(&observed(), std::slice::from_ref(&second), 2, &cancel,
        |_, _, _| (Err(RequestFailure::Negative), true), || Some(proof())).unwrap(),
        Some(Outcome::Negative));
    session.finish().unwrap();
    second
}

#[test]
fn resume_excludes_both_attempts_and_recovers_only_the_new_run() {
    let (mut db, home, first) = database();
    let second = completed_source(&mut db, &home, &first, true);
    let original = |db: &Connection| db.prepare("SELECT id,status,data FROM experiments WHERE run_id='fixture' ORDER BY id")
        .unwrap().query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    let before = original(&db);
    assert_eq!(before.len(), 2);
    let cancel = Arc::new(AtomicBool::new(false));
    let mut session = resume(&mut db, &home, manifest(), "fixture", &cancel).unwrap();
    assert_eq!(session.progress().unwrap(), Progress {
        screens: 0, finals: 0, negatives: 0, last: None, elapsed_ms: 0,
    });
    let mut third = first.clone();
    third.configuration["batch"] = json!(256);
    assert_eq!(session.next(&observed(), &[first, second], 3, &cancel,
        |_, _, _| panic!("repeated attempt"), || panic!("unexpected proof")).unwrap(), None);
    assert_eq!(session.next(&observed(), &[third], 4, &cancel,
        |_, request, _| sample(request, 2000.0), || Some(proof())).unwrap(),
        Some(Outcome::StructurallyEligibleScreen));
    drop(session);
    recover(&mut db, &home, "continued").unwrap();
    assert_eq!(original(&db), before);
    assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM campaign_sessions a
        JOIN campaign_sessions b ON b.campaign_id=a.campaign_id
        JOIN runs r ON r.id=b.run_id JOIN experiments e ON e.run_id=r.id
        WHERE a.run_id='fixture' AND b.run_id='continued' AND b.source_kind='resume_run'
        AND r.status='abandoned' AND e.status='abandoned')", [], |r| r.get::<_, bool>(0)).unwrap());
}

#[test]
fn resume_refuses_missing_incompatible_cancelled_or_negative_only_without_inserting() {
    for positive in [true, false] {
        let (mut db, home, first) = database();
        completed_source(&mut db, &home, &first, positive);
        let cancel = Arc::new(AtomicBool::new(false));
        if positive {
            let mut incompatible = manifest();
            incompatible["search_space"]["batch"] = json!([64, 128]);
            assert!(resume(&mut db, &home, incompatible, "fixture", &cancel).is_err());
            assert!(resume(&mut db, &home, manifest(), "missing", &cancel).is_err());
            let mut meta = manifest();
            meta["session_id"] = json!("continued");
            let (scope, funds) = terms(&meta);
            assert!(matches!(Session::resume(&mut db, &home, meta, &observed(), scope, &funds,
                1_000, 1_000, "fixture", &cancel), Err(SessionError::Deadline)));
            cancel.store(true, Ordering::Release);
        }
        let expected = if positive { SessionError::Cancelled } else { SessionError::Store(StoreError::InvalidRecord) };
        assert_eq!(resume(&mut db, &home, manifest(), "fixture", &cancel).err(), Some(expected));
        for table in ["runs", "campaign_sessions", "research_campaigns"] {
            assert_eq!(db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [],
                |r| r.get::<_, i64>(0)).unwrap(), 1);
        }
    }
}

#[test]
fn non_projected_baseline_is_refused_before_session_creation() {
    let (mut db, home, baseline) = database();
    let mut meta = manifest();
    meta["baseline"] = baseline.configuration;
    meta["baseline"]["cpu_moe"] = json!(false);
    assert!(start_with(&mut db, &home, meta).is_err());
    assert_eq!(db.query_row("SELECT COUNT(*) FROM runs", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn compare_requires_distinct_current_finals_and_unchanged_storage() {
    let (mut db, home, baseline) = database();
    let writer = Connection::open(db.path().unwrap()).unwrap();
    let mut meta = manifest();
    meta["baseline"] = baseline.configuration.clone();
    let mut candidate = baseline.configuration.clone();
    candidate["batch"] = json!(128);
    // This tests comparison and invalidation, not disk latency. Give both
    // finals the same bounded I/O allowance as the screens on slow runners.
    let cost = baseline.cost.clone().unwrap();
    let (scope, mut funds) = terms(&meta);
    funds.total = funds.protected + 2 * cost.upper;
    let mut session = Session::start(&mut db, &home, meta, &observed(), scope, &funds,
        funds.total + 1_000, 1_000).unwrap();
    let cancel = AtomicBool::new(false);
    for (config, ms) in [(&baseline.configuration, 2000.0), (&candidate, 1000.0)] {
        let cell = ScreenCandidate { configuration: config.clone(), cost: baseline.cost.clone() };
        let measure = |chosen: &Value, request: Request, _: Instant| {
            assert_eq!(chosen, config);
            timed_sample(request, ms, if config == &candidate { 500.0 } else { 1000.0 })
        };
        assert_eq!(session.next(&observed(), &[cell], 1, &cancel, measure, || Some(proof())),
            Ok(Some(Outcome::StructurallyEligibleScreen)));
        assert!(session.compare(&observed(), &candidate).is_err());
        assert!(session.compare_rates(&observed(), &candidate).is_err());
        assert_eq!(session.run_final(&observed(), config, &cost, &cancel, measure, || final_proof(true)),
            Ok(Outcome::FinalUnqualified));
    }
    assert!(session.compare(&observed(), &baseline.configuration).is_err());
    let mut changed = observed();
    changed.model_sha256 = changed.binary_sha256;
    assert!(session.compare(&changed, &candidate).is_err());
    let pair = session.compare(&observed(), &candidate).unwrap();
    let [generation, prefill] = session.compare_rates(&observed(), &candidate).unwrap();
    assert_eq!(generation, pair);
    let progress = session.progress().unwrap();
    assert_eq!((progress.screens, progress.finals, progress.negatives, progress.last),
        (2, 2, 0, Some(Outcome::FinalUnqualified)));
    // Weighted geometric mean of 512, 2048 and 8192 prompt tokens in one second.
    let prompt = 512_f64.powf(0.2) * 2048_f64.powf(0.3) * 8192_f64.powf(0.5);
    for (range, expected) in [(pair.baseline, 32.0), (pair.candidate, 64.0),
        (prefill.baseline, prompt), (prefill.candidate, 2.0 * prompt)] {
        for value in [range.lower, range.score, range.upper] {
            assert!((value - expected).abs() < 1e-9);
        }
    }
    assert_eq!(writer.execute("UPDATE experiments SET data='{}' WHERE phase='final'", []).unwrap(), 2);
    assert!(session.compare(&observed(), &candidate).is_err());
    assert!(session.compare_rates(&observed(), &candidate).is_err());
    assert!(session.progress().is_err());
}

#[test]
fn recovery_preserves_terminal_results_and_closes_only_uncertain_receipts() {
    for (status, ended, expected) in [
        ("ok", Some(2.0), "ok"), ("negative", Some(2.0), "negative"),
        ("ok", None, "abandoned"), ("pending_negative", Some(2.0), "abandoned"),
        ("pending_ok", Some(2.0), "abandoned"), ("provisional", None, "abandoned"),
    ] {
        let (mut db, home, _) = database();
        drop(start(&mut db, &home).unwrap());
        db.execute("INSERT INTO experiments(run_id,phase,started,ended,status,data)
            VALUES('fixture','final',1.0,?1,?2,'{}')", params![ended, status]).unwrap();
        if status == "provisional" {
            db.execute("UPDATE runs SET status='abandoned',ended=3", []).unwrap();
        }
        recover(&mut db, &home, "fixture").unwrap();
        let changes = db.total_changes();
        recover(&mut db, &home, "fixture").unwrap();
        assert_eq!(db.total_changes(), changes);
        assert_eq!(statuses(&db), ("abandoned".into(), expected.into()));
        let marked: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM interrupted_experiments)",
            [], |r| r.get(0)).unwrap();
        assert_eq!(marked, expected == "abandoned");
    }
}

#[test]
fn resume_keeps_negative_finals_out_of_positive_provenance_and_requires_fresh_screen() {
    let (mut db, home, candidate) = database();
    let config = &candidate.configuration;
    let cancel = Arc::new(AtomicBool::new(false));
    let cost = Cost { unit: "ms".into(), upper: 4_000 };
    let mut source = start(&mut db, &home).unwrap();
    let measure = |_: &Value, request, _: Instant| sample(request, 2000.0);
    assert_eq!(source.next(&observed(), std::slice::from_ref(&candidate), 1, &cancel,
        measure, || Some(proof())).unwrap(), Some(Outcome::StructurallyEligibleScreen));
    assert_eq!(source.run_final(&observed(), config, &cost, &cancel, measure, || {
        let mut report = final_proof(true)?;
        report["quality"][0]["status"] = json!("fail");
        Some(report)
    }).unwrap(), Outcome::Negative);
    source.finish().unwrap();
    let screen: i64 = db.query_row("SELECT id FROM experiments WHERE status='ok'", [], |r| r.get(0)).unwrap();
    let mut meta = manifest();
    meta["baseline"] = config.clone();
    let mut session = resume(&mut db, &home, meta, "fixture", &cancel).unwrap();
    assert_eq!(session.meta["resume_sources"][0]["experiment_ids"], json!([screen]));
    assert!(session.run_final(&observed(), config, &cost, &cancel,
        |_, _, _| panic!("unearned final"), || panic!()).is_err());
    assert_eq!(session.next(&observed(), std::slice::from_ref(&candidate), 2, &cancel,
        measure, || Some(proof())).unwrap(), Some(Outcome::StructurallyEligibleScreen));
    session.finish().unwrap();
}

#[test]
fn resume_rejects_shadowed_tables_and_broken_membership_before_writing() {
    let (mut db, home, first) = database();
    completed_source(&mut db, &home, &first, true);
    let cancel = Arc::new(AtomicBool::new(false));
    db.execute_batch("CREATE TEMP TABLE experiments AS SELECT * FROM main.experiments").unwrap();
    assert!(resume(&mut db, &home, manifest(), "fixture", &cancel).is_err());
    db.execute_batch("DROP TABLE temp.experiments; DELETE FROM campaign_sessions").unwrap();
    assert!(resume(&mut db, &home, manifest(), "fixture", &cancel).is_err());
    assert_eq!(db.query_row("SELECT COUNT(*) FROM runs", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn resume_recovery_requires_original_positive_screen_ids() {
    let (mut db, home, first) = database();
    completed_source(&mut db, &home, &first, true);
    let cancel = Arc::new(AtomicBool::new(false));
    let session = resume(&mut db, &home, manifest(), "fixture", &cancel).unwrap();
    let mut meta = session.meta.clone();
    drop(session);
    let failed: i64 = db.query_row("SELECT id FROM experiments WHERE status='error'", [], |r| r.get(0)).unwrap();
    for invalid in [failed, failed + 100] {
        meta["resume_sources"][0]["experiment_ids"] = json!([invalid]);
        db.execute("UPDATE runs SET metadata=? WHERE id='continued'", [meta.to_string()]).unwrap();
        assert!(recover(&mut db, &home, "continued").is_err());
        assert!(db.query_row("SELECT status='running' AND ended IS NULL FROM runs WHERE id='continued'",
            [], |r| r.get::<_, bool>(0)).unwrap());
    }
}

#[test]
fn veto_scan_propagates_cancellation_without_mutating_sources() {
    let (mut db, _, candidate) = database();
    prior_unsafe(&db, candidate.configuration);
    let meta = manifest();
    let (_, funds) = terms(&meta);
    let mut budget = FidelityBudget::new(&meta.to_string(), &observed(), "gen", &funds, 41_000, 1_000).unwrap();
    let tx = db.transaction().unwrap();
    assert_eq!(apply_vetoes(&tx, &mut budget, || Err(SessionError::Cancelled)), Err(SessionError::Cancelled));
    assert_eq!(tx.query_row("SELECT count(*) FROM experiments WHERE status='unsafe'", [],
        |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn resume_sql_interruption_rolls_back_and_releases_the_handler() {
    let (mut db, _, _) = database();
    let cancel = Arc::new(AtomicBool::new(false));
    let scan = "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<5000) SELECT max(i) FROM n";
    let result = continuation::admit(&mut db, Some(&cancel), Instant::now() + Duration::from_secs(5), |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO runs(id) VALUES ('rollback')", [])?;
        cancel.store(true, Ordering::Release);
        let error = tx.query_row(scan, [], |r| r.get::<_, i64>(0)).unwrap_err();
        assert_eq!(error.sqlite_error_code(), Some(rusqlite::ErrorCode::OperationInterrupted));
        Err::<(), _>(SessionError::Cancelled)
    });
    assert_eq!(result, Err(SessionError::Cancelled));
    assert_eq!(db.query_row(scan, [], |r| r.get::<_, i64>(0)).unwrap(), 5000);
    assert_eq!(db.query_row("SELECT count(*) FROM runs", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn one_runtime_per_reserved_phase_preserves_evidence_and_cleanup_rules() {
    for case in ["pass", "partial", "extra", "reordered", "unclean", "unverified", "stopped"] {
        let (mut db, home, candidate) = database();
        let config = candidate.configuration.clone();
        let cancel = AtomicBool::new(false);
        let mut session = start(&mut db, &home).unwrap();
        let run = |chosen: &Value, cpus: &[u32], phase, deadline| {
            assert_eq!(cpus, &[0, 1, 2]);
            assert_eq!(chosen, &config);
            assert!(Instant::now() < deadline);
            let mut samples: Vec<_> = required_requests(phase).into_iter()
                .map(|r| sample(r, 2000.0).0.unwrap()).collect();
            match case {
                "partial" => { samples.pop(); }
                "extra" => samples.push(samples[1].clone()),
                "reordered" => samples.swap(0, 1),
                "stopped" => cancel.store(true, Ordering::Release),
                _ => {}
            }
            PhaseRun { samples: Ok(samples), cleanup_confirmed: case != "unclean",
                report: match (case, phase) {
                    ("unverified", _) => None,
                    (_, Phase::Final) => final_proof(true),
                    _ => Some(proof()),
                } }
        };
        let screen = session.next_placed_phase(&observed(), std::slice::from_ref(&candidate), 1, &cancel, run);
        match case {
            "pass" => {
                assert_eq!(screen, Ok(Some(Outcome::StructurallyEligibleScreen)));
                // As in the comparison test, both phases include durable SQLite writes.
                // Reuse the screen allowance while preserving the original session limit.
                let cost = candidate.cost.clone().unwrap();
                assert_eq!(session.next_placed_phase(&observed(), &[candidate], 2, &cancel,
                    |_, _, _, _| panic!("exhausted search launched")), Ok(None));
                assert_eq!(session.final_placed_phase(&observed(), &config, &cost, &cancel, run),
                    Ok(Outcome::FinalUnqualified));
                session.finish().unwrap();
            }
            "unclean" => assert_eq!(screen, Ok(Some(Outcome::CleanupUnconfirmed))),
            "stopped" => assert_eq!(screen, Ok(Some(Outcome::Aborted))),
            "unverified" => assert_eq!(screen, Err(StoreError::InvalidRecord)),
            _ => assert_eq!(screen, Ok(Some(Outcome::Invalid))),
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn failed_phase_needs_terminal_evidence_even_after_confirmed_teardown() {
    use crate::runtime_journal::CpuRunError::{Completion, Ready};
    use autoference_core::runtime::{loopback::{HttpError, ReadyError}, owned_session::CompletionError};
    let timeout = Completion(CompletionError::Http(HttpError::Deadline));
    for (error, verified, outcome, status) in [
        (timeout, true, Ok(Some(Outcome::DeadlineExceeded)), "timeout"),
        (CpuRunError::CANCELLED, true, Ok(Some(Outcome::Aborted)), "interrupted"),
        (Ready(ReadyError::Cancelled), true, Ok(Some(Outcome::Aborted)), "interrupted"),
        (Completion(CompletionError::Tokens), true, Ok(Some(Outcome::Invalid)), "error"),
        (timeout, false, Err(StoreError::InvalidRecord), "unsafe"),
    ] {
        let (mut db, home, candidate) = database();
        let mut session = start(&mut db, &home).unwrap();
        let artifacts = observed();
        let cancel = AtomicBool::new(false);
        let config = candidate.configuration.clone();
        let result = session.next_linux_phase(&artifacts, &[candidate], 1, &cancel,
            |cell, phase, deadline, stop| {
                assert!(std::ptr::eq(cell.expected, &artifacts));
                assert!(std::ptr::eq(stop, &cancel));
                assert_eq!(cell.config, &config);
                assert_eq!(cell.selected, &[0, 1, 2]);
                assert_eq!(phase, Phase::Screen);
                assert!(deadline > Instant::now());
                (Err(error), Ok(()))
            }, |execution| {
                assert_eq!(execution.err(), Some(error));
                verified.then(proof)
            });
        assert_eq!(result, outcome);
        assert_eq!(session.db.query_row("SELECT status FROM experiments WHERE phase='screen'",
            [], |r| r.get::<_, String>(0)).unwrap(), status);
    }
}

#[test]
fn placement_requires_the_selected_group_without_fallback_or_id_truncation() {
    for group in [json!({"all":[1,2]}), json!({"selected":[]}),
        json!({"selected":[0,-1]}), json!({"selected":[1,4294967296u64]})] {
        let run = placed_launch(group, |_, _, _, _| panic!("unresolved group launched"));
        let result = run(&json!({"affinity":"selected"}), Phase::Screen, Instant::now());
        assert!(matches!(result.samples, Err(RequestFailure::Invalid)));
        assert!(result.report.is_none());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_final_requires_a_screen_and_confirmed_teardown_before_reading_proof() {
    let (mut db, home, candidate) = database();
    let mut session = start(&mut db, &home).unwrap();
    let cancel = AtomicBool::new(false);
    let cost = Cost { unit: "ms".into(), upper: 4_000 };
    let config = candidate.configuration.clone();
    let artifacts = observed();
    assert!(session.final_linux_phase(&artifacts, &config, &cost, &cancel,
        |_, _, _, _| panic!("unscreened"), |_| panic!("never launched")).is_err());
    assert_eq!(session.next(&artifacts, &[candidate], 1, &cancel,
        |_, request, _| sample(request, 2000.0), || Some(proof())),
        Ok(Some(Outcome::StructurallyEligibleScreen)));
    assert_eq!(session.final_linux_phase(&artifacts, &config, &cost, &cancel,
        |cell, phase, _, stop| {
            assert_eq!(phase, Phase::Final);
            assert_eq!(cell.config, &config);
            assert_eq!(cell.selected, &[0, 1, 2]);
            assert!(std::ptr::eq(stop, &cancel));
            (Err(CpuRunError::Entropy), Err(JobError::Refused))
        }, |_| panic!("uncertain teardown")),
        Err(StoreError::InvalidRecord));
    let (status, data): (String, String) = session.db.query_row(
        "SELECT status, data FROM experiments WHERE phase='final'", [],
        |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
    assert_eq!(status, "unsafe");
    assert_eq!(serde_json::from_str::<Value>(&data).unwrap()["reason"], "cleanup_unconfirmed");
}

#[cfg(target_os = "linux")]
#[path = "../../../tests/support/mod.rs"]
mod support;

#[cfg(target_os = "linux")]
#[test]
fn checked_final_persists_measured_failure_despite_passing_report() {
    use autoference_core::{local_model::AuthorizedLocalSelection,
        research_selection::fidelity::measurement_identity, runtime::{CpuReferenceConfig, KvPrecision}};
    let (mut db, home, candidate) = database();
    let cancel = AtomicBool::new(false);
    let path = home.join("fixture.gguf");
    std::fs::write(&path, support::model()).unwrap();
    let model = AuthorizedLocalSelection::from_open_files(true,
        vec![std::fs::File::open(path).unwrap()], 1024).unwrap()
        .observe(Instant::now() + std::time::Duration::from_secs(5), &cancel).unwrap();
    let digest = model.identity.model_sha256.clone();
    let artifacts = CpuArtifacts { model_sha256: &digest, ..observed() };
    let actual = RuntimeObservation { model, binary_sha256: artifacts.binary_sha256.into(),
        runtime_identity: "c".repeat(64), config: CpuReferenceConfig { threads: 2, threads_batch: 2,
            batch: 64, ubatch: 32, context: 524288, precision: KvPrecision::Q8_0, card: None } };
    let mut meta = manifest();
    meta["model"]["sha256"] = json!(digest);
    meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
    let (scope, funds) = terms(&meta);
    let mut session = Session::start(&mut db, &home, meta, &artifacts, scope, &funds, 41_000, 1_000).unwrap();
    let config = candidate.configuration.clone();
    assert_eq!(session.next(&artifacts, &[candidate], 1, &cancel,
        |_, request, _| sample(request, 2000.0), || Some(proof())),
        Ok(Some(Outcome::StructurallyEligibleScreen)));
    let samples = required_requests(Phase::Final).into_iter().map(|r| sample(r, 2000.0).0.unwrap()).collect();
    let mut quality = final_proof(true).unwrap()["quality"].as_array().unwrap().clone();
    quality[0]["status"] = json!("fail");
    let cost = Cost { unit: "ms".into(), upper: 4_000 };
    assert_eq!(session.final_linux_checked(&artifacts, &config, &cost, &cancel,
        |_, _, _| (Ok((actual, Placement::Affinity, CheckedSamples { samples, quality })), Ok(())),
        |_| final_proof(true)), Ok(Outcome::Negative));
    session.finish().unwrap();
    let data: String = db.query_row(
        "SELECT data FROM experiments WHERE phase='final' AND status='negative'", [],
        |row| row.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&data).unwrap()["quality"][0]["status"], "fail");
}

#[cfg(target_os = "linux")]
#[test]
fn expired_reference_deadline_blocks_the_reserved_session() {
    use crate::reference_run::{supervised_cpu_launch, Handover, ReferenceInputs};
    use autoference_core::runtime::{import::ImportedRuntime, REFERENCE_CONTEXT};
    use std::fs::File;
    let (mut db, home, candidate) = database();
    let mut session = start(&mut db, &home).unwrap();
    let runtime = ImportedRuntime { directory: File::open(&home).unwrap(), executable: File::open("/dev/null").unwrap() };
    let handover = Handover { model: &runtime.executable, state: &runtime.directory, runtime: &runtime };
    let cancel = AtomicBool::new(false);
    let inputs = ReferenceInputs { deadline: Duration::ZERO, setting: 0, context: REFERENCE_CONTEXT, card: false };
    let mut refusal = None;
    let artifacts = observed();
    let launch = supervised_cpu_launch(Path::new("not-started"), handover, &inputs, &artifacts,
        &cancel, |_, _| panic!("expired launch"), &mut refusal);
    assert_eq!(session.next_placed_phase(&artifacts, &[candidate], 1, &cancel, launch),
        Err(StoreError::InvalidRecord));
    assert_eq!(refusal, Some("reference_deadline"));
    assert_eq!(session.db.query_row("SELECT status FROM experiments WHERE phase='screen'",
        [], |r| r.get::<_, String>(0)).unwrap(), "unsafe");
    assert!(session.progress().is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn native_cpu_manifest_binds_the_build_and_topology_but_not_the_run_name() {
    use autoference_core::hardware::cpu_reserve::{CpuLayout, CpuReserve};
    use crate::reference_run::ReferenceSelection;
    let build = |id, runtime: &str, size: &str| {
        let selection = ReferenceSelection { model_sha256: observed().model_sha256.into(),
            runtime_identity: runtime.repeat(64) };
        let layout = CpuLayout {
            reserve: CpuReserve { all: vec![0,1,2,3], physical: 2, reserved: vec![4,5] },
            cores: vec![vec![0,2],vec![1,3],vec![4,5]], l3: vec![(vec![0,1,2,3,4,5], size.into())],
        };
        let host = ("model name: Synthetic CPU\nflags: a b".into(),
            json!({"kernel":"test","os_release":"ID=test"}), json!({"mem_total":68719476736u64,"gpus":[]}));
        linux::manifest(id, &selection, observed().binary_sha256, layout, host).unwrap()
    };
    let (meta, configs) = build("first", "c", "8192K");
    assert_eq!(configs.len(), 3);
    assert_eq!(meta["baseline"], configs[0]);
    assert_eq!(meta["signature"], build("second","c","8192K").0["signature"]);
    assert_ne!(meta["signature"], build("second","d","8192K").0["signature"]);
    assert_ne!(meta["signature"], build("second","c","4096K").0["signature"]);
    let (mut db, home, _) = database();
    let mut wrong = meta.clone();
    wrong["model"]["sha256"] = json!("d".repeat(64));
    assert!(start_with(&mut db, &home, wrong).is_err());
    let session = start_with(&mut db, &home, meta.clone()).unwrap();
    linux::check_session(&meta, &session).unwrap();
    let mut other = meta;
    other["platform_inventory"]["kernel"] = json!("changed");
    other["measurement_identity"] = autoference_core::research_selection::fidelity::measurement_identity(&other, false).unwrap();
    assert!(linux::check_session(&other, &session).is_err());
    assert_eq!(session.progress().unwrap().screens, 0);
    assert_eq!(session.db.query_row("SELECT count(*) FROM experiments", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    session.finish().unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn desktop_cpu_pair_needs_both_screens_and_both_new_finals() {
    use autoference_core::hardware::cpu_reserve::{CpuLayout, CpuReserve};
    use crate::reference_run::ReferenceSelection;
    let selection = ReferenceSelection { model_sha256: observed().model_sha256.into(), runtime_identity: "c".repeat(64) };
    let layout = CpuLayout {
        reserve: CpuReserve { all: vec![0,1,2], physical: 3, reserved: vec![3] },
        cores: vec![vec![0],vec![1],vec![2],vec![3]], l3: vec![],
    };
    let host = ("model name: Synthetic CPU\nflags: a b".into(),
        json!({"kernel":"test","os_release":"ID=test"}), json!({"mem_total":68719476736u64,"gpus":[]}));
    let (meta, configs) = linux::manifest("pair", &selection, observed().binary_sha256, layout, host).unwrap();
    // Without SMT the duplicate prompt setting disappears.
    assert_eq!(configs.len(), 2);
    let (mut db, home, _) = database();
    let (scope, mut funds) = terms(&meta);
    funds.max_choices = 2;
    funds.protected = 20_000;
    funds.total = 80_000;
    let mut session = Session::start(&mut db, &home, meta, &observed(), scope, &funds, 130_000, 30_000).unwrap();
    let cancel = AtomicBool::new(false);
    for config in &configs {
        let cell = ScreenCandidate { configuration: config.clone(), cost: Some(Cost { unit:"ms".into(), upper:10_000 }) };
        assert_eq!(session.next(&observed(), &[cell], 0, &cancel, |chosen, request, _| {
            assert_eq!(chosen, config);
            sample(request, 2000.0)
        }, || Some(proof())), Ok(Some(Outcome::StructurallyEligibleScreen)));
    }
    for config in &configs {
        assert!(session.compare(&observed(), &configs[1]).is_err());
        let cost = Cost { unit:"ms".into(), upper:30_000 };
        assert_eq!(session.run_final(&observed(), config, &cost, &cancel,
            |_, request, _| sample(request, 2000.0), || final_proof(true)), Ok(Outcome::FinalUnqualified));
    }
    assert!(session.compare(&observed(), &configs[1]).is_ok());
    session.finish().unwrap();
}
