use super::{tests::fixture, Screen};
use autoference_core::{
    historical_learning::compatible::CpuArtifacts,
    research_selection::{fidelity::{measurement_identity, ColdSample, FidelityBudget, Outcome,
        Refusal, RequestFailure, Timing}, Budget, Cost, SelectionKind},
    v6_workload::Counters,
};
use serde_json::{json, Value};
use std::{sync::{Arc, atomic::{AtomicBool, Ordering}}, time::Instant};

pub(super) fn manifest() -> Value {
    let mut meta = json!({
        "version":"0.1.9","signature":"d".repeat(64),"session_id":"fixture",
        "mode":"adaptive","protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
        "kv_cache":"q8_0","context":524288,"server_sha256":"a".repeat(64),
        "server_version":"fixture-engine","model":{"sha256":"b".repeat(64)},
        "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
            "affinity":{"all":[0,1,2]},"cores":[[0],[1],[2]],"l3":[]},
        "platform_inventory":{"kernel":"fixture","os_release":"fixture","cmake_options":{}},
        "initial_telemetry":{"mem_total":68719476736u64,"gpus":[]},
        "safe_gpu":null,"runtime_evidence_logging":{"level":4},
        "search_space":{"affinity":["all"],"threads":[2],"threads_batch":[2],
            "batch":[64,128,256],"ubatch":[32],"gpu_layers":[0],"kv_offload":[false]},
        "numeric_bounds":{}
    });
    meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
    meta
}

#[test]
fn only_a_screen_with_confirmed_guard_evidence_can_open_final_work() {
    let guard_cases = ["valid", "missing", "guard", "unsafe", "cleanup", "watchdog"];
    let success_cases = ["standalone", "synthetic", "unstarted", "foreign", "late", "ack_cancel", "campaign_write", "context_verified",
        "gpu_placement_verified", "kv_precision_log_evidence", "kv_placement_verified"];
    for (negative, case) in guard_cases.into_iter().chain(success_cases).map(|c| (false, c))
        .chain(guard_cases.into_iter().map(|c| (true, c))) {
        let (mut db, _, config) = fixture();
        let mut meta = manifest();
        if case == "standalone" { meta["native_screen_version"] = json!(1); }
        let text = meta.to_string();
        db.execute("UPDATE runs SET metadata=?1", [&text]).unwrap();
        let fresh_budget = || FidelityBudget::new(&text, &CpuArtifacts {
            model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
            context_capacity: 524288, kv_precision: "q8_0",
        }, "combined", &Budget { unit: "ms".into(), total: 20_000, protected: 10_000,
            max_choices: 3 }, 21_000, 1_000).unwrap();
        let mut budget = fresh_budget();
        let cost = Cost { unit: "ms".into(), upper: 10_000 };
        let reservation = budget.reserve_screen(&config, SelectionKind::ProtectedExploration,
            &cost, 0).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        if matches!(case, "late" | "ack_cancel") {
            let stop = cancel.clone();
            let mut commits = 0;
            db.commit_hook(Some(move || {
                commits += 1;
                if commits == (if case == "late" { 2 } else { 3 }) { stop.store(true, Ordering::Release); }
                false
            })).unwrap();
        }
        let screen = Screen { reservation: &reservation, config: &config, category: "random",
            session_start: Instant::now(), cancel: &cancel };
        if case == "standalone" {
            assert!(matches!(screen.run(&mut db, budget, |_, _| unreachable!(), || unreachable!()),
                Err(super::StoreError::InvalidRecord)));
            assert_eq!(db.query_row("SELECT count(*) FROM experiments", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
            continue;
        }
        let mut writer = (case == "campaign_write").then(|| {
            db.execute_batch("CREATE TABLE research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL);
                INSERT INTO research_campaigns VALUES('campaign-fixture','fixture',1,'{}');").unwrap();
            rusqlite::Connection::open(db.path().unwrap()).unwrap()
        });
        let result = screen.run(&mut db, budget, |request, _| {
            if let Some(other) = writer.take() {
                assert_eq!(other.execute("UPDATE research_campaigns SET metadata='{\"changed\":true}'",
                    []).unwrap(), 1);
            }
            if negative { return (Err(RequestFailure::Negative), true); }
            let count = u64::from(request.generated_tokens());
            let counts = Counters { evaluated_prompt: Some(request.prompt_tokens().into()),
                cached_prompt: Some(0), generated: Some(count), streamed: Some(count),
                truncated: Some(false), ..Counters::default() };
            let ids: Vec<_> = (0..request.generated_tokens()).collect();
            let timing = Timing { native_prompt_ms: 1000.0, native_generation_ms: 2000.0,
                first_chunk_seconds: 0.5, wall_seconds: 3.0 };
            (Ok(ColdSample::from_observation(request, counts, &ids, timing).unwrap()), true)
        }, || (case != "missing").then(|| json!({
            "source": if case == "foreign" { "external" } else { "autoference" },
            "synthetic":case == "synthetic","physical_execution_started":case != "unstarted",
            "guard":{"state": if case == "unsafe" { "unsafe" } else { "stopped" },
                "supervisor_valid":case != "guard","cleanup_confirmed":case != "cleanup",
                "watchdog_returncode":i32::from(case == "watchdog")},
            "evidence":{"context_verified":case != "context_verified",
                "gpu_placement_verified":case != "gpu_placement_verified",
                "kv_precision_log_evidence":case != "kv_precision_log_evidence",
                "kv_placement_verified":case != "kv_placement_verified"}
        })));
        assert!(db.is_autocommit());
        if case == "campaign_write" {
            assert!(writer.is_none());
            assert!(matches!(result, Err(super::StoreError::InvalidRecord)));
            assert_eq!(db.query_row("SELECT count(*) FROM experiments WHERE status='ok'", [],
                |r| r.get::<_, i64>(0)).unwrap(), 0);
            continue;
        }
        let (status, data): (String, String) = db.query_row(
            "SELECT status, data FROM experiments WHERE ended IS NOT NULL", [],
            |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        if !matches!(case, "valid" | "late" | "ack_cancel") {
            assert!(matches!(result, Err(super::StoreError::InvalidRecord)), "{case}, negative={negative}");
            assert_eq!(status, "unsafe", "{case}, negative={negative}");
            continue;
        }
        let (outcome, mut budget) = result.unwrap();
        let elapsed = budget.attempts()[0].finished_elapsed_ms;
        let next = budget.reserve_final(&config, &cost, elapsed);
        if negative {
            assert_eq!(outcome, Outcome::Negative);
            assert_eq!(status, "error");
            assert_eq!(next.unwrap_err(), Refusal::ScreenRequired);
        } else if case == "valid" {
            assert_eq!(outcome, Outcome::StructurallyEligibleScreen);
            assert_eq!(status, "ok");
            let data: Value = serde_json::from_str(&data).unwrap();
            assert_eq!(data["screen"][0]["prompt_tokens"], 512);
            assert_eq!(data["metrics"]["gen"], 32.0);
            assert!(next.is_ok());
            // A new ledger cannot repeat the same stored CPU cell under a neutral alias.
            let mut alias = config.clone();
            alias["cpu_moe"] = json!(false);
            let mut fresh = fresh_budget();
            let duplicate = fresh.reserve_screen(&alias, SelectionKind::ProtectedExploration, &cost, 0).unwrap();
            let retry = Screen { reservation: &duplicate, config: &alias, category: "random",
                session_start: Instant::now(), cancel: &cancel };
            assert!(matches!(retry.run(&mut db, fresh, |_, _| panic!("duplicate measured"),
                || panic!("duplicate proof")), Err(super::StoreError::InvalidRecord)));
            assert_eq!(db.query_row("SELECT COUNT(*) FROM experiments", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
        } else {
            assert_eq!(outcome, Outcome::Aborted);
            assert_eq!(status, "interrupted");
            assert_eq!(next.unwrap_err(), Refusal::ScreenRequired);
        }
    }
}
