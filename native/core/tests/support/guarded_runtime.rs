//! Software-only lifecycle over the same peer that proved fixture readiness.
use super::{fixture_identity, fixture_launch_slot, role_command, with_ready_fixture, FixtureError, OwnedChild};
use autoference_core::{
    hardware::resources::{
        BasisPoints, ByteCapacity, PressureObservation, ResourceSnapshot, SwapTraffic,
        ThermalObservation, Timed,
    },
    inference_measurement::{
        run_guarded_stream, ColdMeasurement, Finish, GuardedStreamError, MeasurementError,
        PrefixRun, PrefixStep,
    },
    research_selection::{
        fidelity::{FidelityBudget, Outcome as PhaseOutcome, Reservation},
        inference::{AttemptHistory, ScreenCandidate},
        Budget, Cost, Direction, Metric, ObjectiveScope,
    },
    runtime::stream::StreamError,
    supervision::{
        linux_limits::{
            host_resources::{CpuResourceMonitor, DiskBudget, HostField, HostResourceError},
            CgroupBudget, CpuReferenceSafety,
        },
        ControllerEvent, GuardBudget, GuardSession, StopReason, StopToken,
    },
    task_controller::{
        BackendEvent, BackendTicket, ControllerError, DrainReason, JobKind, JobPhase, Outcome,
        TaskController,
    },
    ResourceAdmission,
};
use autoference_contracts::qualification::{
    v6_measurement::{summarize, summarize_prefix, ColdSample, Refusal},
    v6_workload::{optional_prefix, required_requests, Phase, Request},
};
use autoference_contracts::{canonical_json, historical_learning::compatible::CpuArtifacts, measurement_identity};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    process::Stdio,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

const GIB: u64 = 1024 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(25);
const MAX_AGE: Duration = Duration::from_secs(2);
const RUN_BUDGET: Duration = Duration::from_secs(5);
// The v6 screen phase (64->8 warm-up, 512->64 screen) as served SSE bodies,
// with the record and summary fields Python derives from the same bytes.
const VECTOR: &str = include_str!("../../../contracts/tests/fixtures/o03_1_v6_screen_records.json");
// The v6 verify phase (warm-up and two different 512->64 repetitions) and the
// optional final prefix triple, each with Python's records from the same bytes.
const VERIFY: &str = include_str!("../../../contracts/tests/fixtures/o03_1_v6_verify_records.json");
const PREFIX: &str = include_str!("../../../contracts/tests/fixtures/o03_1_v6_prefix_records.json");
fn vector() -> Value {
    serde_json::from_str(VECTOR).unwrap()
}
/// The warm-up mode serves screen request 0; every other screen mode serves request 1.
fn request_index(mode: &str) -> usize {
    usize::from(mode != "stream-warmup")
}

/// The stored body each streaming fixture mode serves; `None` for any other mode.
pub(super) fn served_body(mode: &str) -> Option<String> {
    let (vector, pointer) = match mode {
        "stream-warmup" => (VECTOR, "/requests/0/body"),
        "stream-complete" | "stream-no-cache" | "stream-miscount" | "stream-stall"
        | "stream-crash" => (VECTOR, "/requests/1/body"),
        "stream-verify-0" => (VERIFY, "/requests/0/body"),
        "stream-verify-1" => (VERIFY, "/requests/1/body"),
        "stream-verify-2" => (VERIFY, "/requests/2/body"),
        "stream-prefix-0" | "stream-final-8192" => (PREFIX, "/requests/0/body"),
        "stream-prefix-1" => (PREFIX, "/requests/1/body"),
        "stream-prefix-2" => (PREFIX, "/requests/2/body"),
        "stream-prefix-refused-0" => (PREFIX, "/refused/0/body"),
        "stream-prefix-refused-1" => (PREFIX, "/refused/1/body"),
        "stream-prefix-refused-2" => (PREFIX, "/refused/2/body"),
        "stream-prefix-populate-no-cache" => (PREFIX, "/populate_without_cache_count"),
        _ => return None,
    };
    Some(serde_json::from_str::<Value>(vector).ok()?.pointer(pointer)?.as_str()?.to_owned())
}

pub(super) fn serve_fixture_body(peer: &mut TcpStream, mode: &str) -> io::Result<()> {
    // The test client sends a fixed marker only after verifying this socket.
    peer.set_read_timeout(Some(RUN_BUDGET))?;
    let mut marker = [0];
    peer.read_exact(&mut marker)?;
    if marker != [1] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid fixture marker",
        ));
    }
    let body = served_body(mode).ok_or_else(|| io::Error::new(
        io::ErrorKind::InvalidInput,
        "unknown fixture mode",
    ))?;
    // Invalid observations: an omitted cold cache counter, or a generated count
    // that disagrees with the streamed token IDs.
    let body = match mode {
        // Extend the cold 2048 fixture to the mandatory final long request.
        "stream-final-8192" => body.replacen("\"prompt_n\":2048", "\"prompt_n\":8192", 1),
        "stream-no-cache" => body.replacen("\"cache_n\":0,", "", 1),
        "stream-miscount" => body.replacen("\"predicted_n\":64", "\"predicted_n\":63", 1),
        _ => body,
    };
    let (chunk, rest) = body.split_at(body.find("\n\n").unwrap() + 2);
    for bytes in chunk.as_bytes().chunks(4) {
        peer.write_all(bytes)?;
    }
    if !matches!(mode, "stream-stall" | "stream-crash") {
        peer.write_all(rest.as_bytes())?;
        peer.shutdown(Shutdown::Write)?;
    } else if mode == "stream-stall" {
        // Keep this connection open until the independent caller stops it.
        // The socket timeout above is a finite fallback if that caller fails.
        if peer.read(&mut marker)? != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected fixture input",
            ));
        }
    }
    Ok(())
}

fn resources(now: Instant) -> ResourceSnapshot {
    fn timed<T>(observed_at: Instant, value: T) -> Option<Timed<T>> {
        Some(Timed { observed_at, value })
    }
    ResourceSnapshot {
        host_memory: timed(
            now,
            ByteCapacity {
                total_bytes: 64 * GIB,
                available_bytes: 32 * GIB,
            },
        ),
        disk: timed(
            now,
            ByteCapacity {
                total_bytes: 32 * GIB,
                available_bytes: 8 * GIB,
            },
        ),
        eligible_logical_threads: timed(now, 4),
        pressure: timed(
            now,
            PressureObservation {
                memory_some: BasisPoints::new(100),
                memory_full: BasisPoints::new(10),
                io_full: BasisPoints::new(20),
            },
        ),
        thermal: timed(
            now,
            ThermalObservation {
                cpu_millidegrees_celsius: Some(70_000),
                ..Default::default()
            },
        ),
        swap_traffic: timed(
            now,
            SwapTraffic {
                input_bytes: 100,
                output_bytes: 200,
            },
        ),
        ..Default::default()
    }
}

#[derive(Clone, Copy)]
enum Fault {
    None,
    MissingAtStart,
    StaleAtStart,
    MissingAfterChunk,
    CancelAfterChunk,
    DeadlineAfterChunk,
}

fn stop_token() -> StopToken {
    StopToken::from_bytes([7; 32]).unwrap()
}

/// Opens the measurement for one request against the fixture's deadline.
type Begin<'a> = Box<dyn FnOnce(Instant, &AtomicBool) -> Result<ColdMeasurement, MeasurementError> + 'a>;

/// Drives the production loop; the fixture faults act only through its hooks.
fn consume<T>(
    peer: &TcpStream,
    deadline: Instant,
    guard: &GuardSession,
    mut monitor: CpuResourceMonitor,
    (controller, ticket): (&TaskController, &BackendTicket),
    fault: Fault,
    (request, begin, finish): (Request, Begin<'_>, Finish<T>),
) -> Result<T, FixtureError> {
    let cancel = AtomicBool::new(false);
    let saw_chunk = Cell::new(false);
    peer.set_write_timeout(Some(POLL))
        .and_then(|()| peer.set_read_timeout(Some(POLL)))
        .map_err(|_| FixtureError::PeerIo)?;
    // The marker is this fixture's dispatch, sent once the measurement has started.
    let open = |deadline, cancel: &AtomicBool| {
        let measurement = begin(deadline, cancel)?;
        let mut writer = peer;
        writer
            .write_all(&[1])
            .map_err(|_| MeasurementError::Codec(StreamError::Disconnected))?;
        Ok(measurement)
    };
    let poll = || {
        let mut now = Instant::now();
        let active = controller.snapshot().unwrap().active.unwrap();
        if saw_chunk.get() && matches!(fault, Fault::DeadlineAfterChunk) {
            assert_eq!(active.phase, JobPhase::Running);
            assert_eq!(active.completed_units, 1);
            assert!(
                now < deadline,
                "fixture did not reach running before its deadline"
            );
            // Prove the verified peer is still open and waiting, rather than
            // treating a disconnected child as a successful deadline stop.
            peer.set_read_timeout(Some(POLL.min(guard.remaining(now))))
                .unwrap();
            let mut probe = [0];
            assert!(
                matches!(peer.peek(&mut probe), Err(error) if matches!(
                    error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                )),
                "stalled fixture peer must remain open without completing"
            );
            // Advance only this software fixture's observation clock to the
            // original deadline. Identity, startup and streaming retain that
            // one budget; no new guard or deadline is created after readiness.
            now = deadline;
        }
        let stop = (active.phase == JobPhase::Draining(DrainReason::Cancel))
            .then(|| ControllerEvent::Stop(stop_token().stop_frame()));
        (now, stop)
    };
    let sample = |now| {
        let mut sample = resources(now);
        if saw_chunk.get() && matches!(fault, Fault::MissingAfterChunk) {
            sample.thermal = None;
        }
        monitor
            .observe(&sample, now)
            .map(drop)
            .map_err(FixtureError::Host)
    };
    let progress = |streamed| {
        assert_eq!(streamed, request.generated_tokens() as usize);
        controller
            .report(ticket, BackendEvent::Progress(1))
            .unwrap();
        saw_chunk.set(true);
        if matches!(fault, Fault::CancelAfterChunk) {
            controller.cancel(ticket.id()).unwrap();
            controller.cancel(ticket.id()).unwrap();
            assert_eq!(
                controller.reserve(JobKind::LocalInference, 1).err(),
                Some(ControllerError::Busy)
            );
        }
        Ok(())
    };
    let mut reader = peer;
    run_guarded_stream(
        &mut reader,
        guard,
        &cancel,
        (open, finish),
        poll,
        sample,
        progress,
    )
    .map_err(|error| match error {
        GuardedStreamError::Stopped(reason) => FixtureError::Stopped(reason),
        GuardedStreamError::Measurement(MeasurementError::Codec(error)) => {
            FixtureError::Stream(error)
        }
        GuardedStreamError::Measurement(other) => FixtureError::Measurement(other),
        GuardedStreamError::Caller(error) => error,
    })
}

fn run(
    controller: &TaskController,
    ticket: &BackendTicket,
    mode: &str,
    fault: Fault,
    reservation_end: Option<Instant>,
) -> Result<ColdSample, FixtureError> {
    let request = required_requests(Phase::Screen)[request_index(mode)];
    run_with(controller, ticket, mode, fault, reservation_end, (request, cold(request), ColdMeasurement::finish))
}

fn cold<'a>(request: Request) -> Begin<'a> {
    Box::new(move |deadline, cancel| {
        ColdMeasurement::new(request, &vec![1; request.prompt_tokens() as usize], Instant::now(), deadline, cancel)
    })
}

/// One step of the prefix triple; records the request body the native client
/// would send. The fixture peer only receives a marker, never this body.
fn prefix_step<'a>(run: &'a PrefixRun, step: usize, bodies: &'a mut Vec<Value>) -> Begin<'a> {
    Box::new(move |deadline, cancel| {
        let measurement = run.measure(step, Instant::now(), deadline, cancel)?;
        bodies.push(serde_json::from_slice(measurement.request_body()).unwrap());
        Ok(measurement)
    })
}

fn run_with<T: PartialEq>(
    controller: &TaskController,
    ticket: &BackendTicket,
    mode: &str,
    fault: Fault,
    reservation_end: Option<Instant>,
    begin: (Request, Begin<'_>, Finish<T>),
) -> Result<T, FixtureError> {
    let identity = fixture_identity();
    let start = Instant::now();
    let end = reservation_end.unwrap_or(start + RUN_BUDGET).min(start + RUN_BUDGET);
    let timeout_ms = end.saturating_duration_since(start).as_millis() as u64;
    if timeout_ms == 0 {
        controller.report(ticket, BackendEvent::Admission(ResourceAdmission::Unknown)).unwrap();
        return Err(FixtureError::Deadline);
    }
    let guard = GuardBudget::new(timeout_ms, stop_token(), RUN_BUDGET)
        .unwrap()
        .begin(start)
        .unwrap();
    let result = with_ready_fixture(
        mode,
        0,
        identity,
        start + guard.remaining(start),
        || {
            let now = Instant::now();
            let mut sample = resources(now);
            match fault {
                Fault::MissingAtStart => sample.thermal = None,
                Fault::StaleAtStart => {
                    sample.thermal.as_mut().unwrap().observed_at =
                        now - MAX_AGE - Duration::from_millis(1)
                }
                _ => {}
            }
            let budget =
                CgroupBudget::new(16 * GIB, 200_000, 100_000, 32, &[0, 1], &[2, 3]).unwrap();
            let disk = DiskBudget {
                minimum_reserve_bytes: 0,
                additional_scratch_bytes: 1,
            };
            let monitor = CpuReferenceSafety::new(0, MAX_AGE)
                .unwrap()
                .begin_cpu_monitor(&sample, &budget, disk, now)
                .map_err(FixtureError::Host)?;
            controller
                .report(ticket, BackendEvent::Admission(ResourceAdmission::Admitted))
                .unwrap();
            Ok(monitor)
        },
        |peer, deadline, monitor| {
            controller
                .report(ticket, BackendEvent::RunningObserved)
                .unwrap();
            let result = consume(peer, deadline, &guard, monitor, (controller, ticket), fault, begin);
            if result.is_ok() {
                controller
                    .report(ticket, BackendEvent::WorkComplete)
                    .unwrap();
            }
            result
        },
    );

    // Admission changes the controller before spawn. Ordinary post-admission
    // results return only after any child that was spawned has been reaped.
    if controller.snapshot().unwrap().active.unwrap().phase == JobPhase::AwaitingAdmission {
        controller
            .report(ticket, BackendEvent::Admission(ResourceAdmission::Unknown))
            .unwrap();
    } else if result == Err(FixtureError::Cleanup) {
        controller
            .report(ticket, BackendEvent::OwnershipLost)
            .unwrap();
    } else {
        if result.is_err() && result != Err(FixtureError::Stopped(StopReason::Cancelled)) {
            controller.report(ticket, BackendEvent::Fault).unwrap();
        }
        controller
            .report(ticket, BackendEvent::CleanupObserved { confirmed: true })
            .unwrap();
    }
    result.map(|(_, sample)| sample)
}

fn assert_terminal(controller: &TaskController, ticket: &BackendTicket, outcome: Outcome) {
    let snapshot = controller.snapshot().unwrap();
    assert!(snapshot.active.is_none());
    let terminal = snapshot.last_terminal.unwrap();
    assert_eq!(terminal.id, ticket.id());
    assert_eq!(terminal.phase, JobPhase::Terminal(outcome));
}

#[test]
fn guarded_runtime_completes_only_after_checked_stream_and_reaping() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
    let sample = run(&controller, &ticket, "stream-complete", Fault::None, None).unwrap();
    let record = sample.record();
    // adapter.py: sha256(json.dumps(list(range(64)))), the served output tokens.
    assert_eq!(
        record["token_ids_sha256"],
        "ccf91e2b960f51464b77d855d580f583fe4e1cf0472832315bad6d855cf732f6"
    );
    assert_eq!((record["prefill"].as_f64(), record["gen"].as_f64()), (Some(2000.0), Some(1000.0)));
    assert!(autoference_contracts::qualification::valid_cold_request(record, 512));
    assert_terminal(&controller, &ticket, Outcome::Completed);
}

fn reserved_screen() -> (FidelityBudget, Reservation, Instant, Value) {
    let config = json!({"affinity":"all","threads":2,"threads_batch":2,
        "batch":64,"ubatch":32,"gpu_layers":0,"kv_offload":false});
    let protocol = "native-sse-cold512-gen64-v6-evidence-log4-q8_0";
    let mut meta = json!({
        "version":"0.1.9","signature":"d".repeat(64),"session_id":"fixture",
        "mode":"adaptive","protocol":protocol,"kv_cache":"q8_0","context":524288,
        "server_sha256":"a".repeat(64),"server_version":"fixture","model":{"sha256":"b".repeat(64)},
        "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
            "affinity":{"all":[0,1]},"cores":[[0],[1]],"l3":[]},
        "platform_inventory":{"kernel":"fixture","os_release":"fixture","cmake_options":{}},
        "initial_telemetry":{"mem_total":16*GIB,"gpus":[]},"safe_gpu":null,
        "runtime_evidence_logging":{"level":4},"numeric_bounds":{},"search_space":{}
    });
    for (field, value) in config.as_object().unwrap() {
        meta["search_space"][field] = json!([value]);
    }
    meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
    let observed = CpuArtifacts { model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
        context_capacity: 524288, kv_precision: "q8_0" };
    let scope = ObjectiveScope { domain: "inference".into(), workload: "v6-cold-screen-512-64".into(),
        protocol: protocol.into(), objective: "gen".into(),
        metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
            direction: Direction::Maximize, limit: None }] };
    let funds = Budget { unit: "ms".into(), total: 50_000, protected: 20_000, max_choices: 1 };
    let candidate = ScreenCandidate { configuration: config,
        cost: Some(Cost { unit: "ms".into(), upper: funds.protected }) };
    let mut budget = FidelityBudget::new(&meta.to_string(), &observed, "gen", &funds, 55_000, 5_000).unwrap();
    let start = Instant::now();
    let (chosen, reservation) = budget.reserve_next_protected(&observed, &scope,
        AttemptHistory::Complete(&[]), &[candidate], 1, 0).unwrap().unwrap();
    (budget, reservation, start, chosen)
}

#[test]
fn expired_screen_cannot_receive_a_new_request_budget() {
    let _slot = fixture_launch_slot();
    fixture_identity();
    let controller = TaskController::default();
    let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
    assert_eq!(run(&controller, &ticket, "stream-warmup", Fault::None, Some(Instant::now())),
        Err(FixtureError::Deadline));
    assert_terminal(&controller, &ticket, Outcome::Refused);
}

#[test]
fn guarded_screen_phase_matches_python_record_and_summary_vectors() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let mut samples = Vec::new();
    // Resolve the cached fixture identity before starting the reservation clock.
    fixture_identity();
    let (mut budget, reservation, start, config) = reserved_screen();
    let mut recorded = None;
    let mut receipt = None;
    let outcome = budget.run_screen(&reservation, start, &AtomicBool::new(false),
        |request, deadline| {
            let mode = ["stream-warmup", "stream-complete"][samples.len()];
            assert_eq!(request, required_requests(Phase::Screen)[request_index(mode)]);
            let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
            let sample = run(&controller, &ticket, mode, Fault::None, Some(deadline)).unwrap();
            assert_terminal(&controller, &ticket, Outcome::Completed);
            samples.push(sample.clone());
            (Ok(sample), true)
        },
        |summary| {
            // Simulate the store's response only. No physical evidence is created or persisted.
            recorded = Some(summary.clone());
            let mut data = summary.clone();
            data["config"] = config.clone();
            data["physical_execution_started"] = json!(true);
            data["evidence"] = json!({"context_verified":true,"gpu_placement_verified":true,
                "kv_precision_log_evidence":true,"kv_placement_verified":true});
            data["guard"] = json!({"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,
                "watchdog_returncode":0});
            receipt = Some(json!({"id":1,"run_id":"fixture","signature":"d".repeat(64),"phase":"screen",
                "category":"random","status":"ok","config":config,"key":canonical_json(&config).unwrap(),
                "data":data}));
            receipt.clone()
        }).unwrap();
    assert_eq!(outcome, PhaseOutcome::StructurallyEligibleScreen);
    guarded_final_requires_receipt(&controller, &mut budget, start, &config);
    let vector = vector();
    // Fields Python derives from the same bytes; ttft and wall are clock-bound.
    for (sample, expected) in samples.iter().zip(vector["records"].as_array().unwrap()) {
        for (key, value) in expected.as_object().unwrap() {
            assert_eq!(sample.record().get(key), Some(value), "record field {key}");
        }
        let (ttft, wall) = (sample.record()["ttft"].as_f64().unwrap(), sample.record()["wall"].as_f64().unwrap());
        assert!(0.0 < ttft && ttft <= wall && wall < RUN_BUDGET.as_secs_f64());
    }
    let summary = summarize(Phase::Screen, &samples).unwrap();
    assert_eq!(recorded.as_ref(), Some(&summary));
    assert_eq!(summary["screen"].as_array().unwrap().len(), 1, "warm-up is excluded");
    for key in ["gen", "prefill"] {
        assert_eq!(summary["metrics"][key], vector["metrics"][key], "metric {key}");
        assert_eq!(summary["spread"][key], vector["spread"][key], "spread {key}");
    }
    // Replay the software samples without starting additional peers.
    let mut stale = receipt.unwrap();
    stale["data"]["screen"][0]["token_ids_sha256"] = json!("f".repeat(64));
    let (mut second, next, clock, _) = reserved_screen();
    let mut replay = samples.iter().cloned();
    assert_eq!(second.run_screen(&next, clock, &AtomicBool::new(false),
        |_, _| (Ok(replay.next().unwrap()), true), |_| Some(stale)), Ok(PhaseOutcome::Invalid));

    let (mut third, last, clock, _) = reserved_screen();
    let cancel = AtomicBool::new(false);
    assert_eq!(third.run_screen(&last, clock, &cancel, |_, _| {
        cancel.store(true, std::sync::atomic::Ordering::Release);
        (Ok(samples[0].clone()), true)
    }, |_| panic!("cancelled before measured request")), Ok(PhaseOutcome::Aborted));
    // A phase out of order is refused rather than summarized.
    samples.reverse();
    assert!(summarize(Phase::Screen, &samples).is_err());
}

fn guarded_final_requires_receipt(controller: &TaskController, budget: &mut FidelityBudget,
    start: Instant, config: &Value) {
    let cost = Cost { unit: "ms".into(), upper: 30_000 };
    let reservation = budget.reserve_final(config, &cost, start.elapsed().as_millis() as u64).unwrap();
    let expected = required_requests(Phase::Final);
    let modes = ["stream-verify-0", "stream-verify-1", "stream-verify-2",
        "stream-prefix-0", "stream-final-8192"];
    let mut count = 0;
    let mut recorded = false;
    let result = budget.run_final(&reservation, start, &AtomicBool::new(false),
        |request, deadline| {
            assert_eq!(request, expected[count]);
            let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
            let sample = run_with(controller, &ticket, modes[count], Fault::None, Some(deadline),
                (request, cold(request), ColdMeasurement::finish)).unwrap();
            assert_terminal(controller, &ticket, Outcome::Completed);
            count += 1;
            (Ok(sample), true)
        },
        |summary| {
            assert_eq!(summary["screen"].as_array().unwrap().len(), 2);
            assert_eq!(summary["long"][0]["prompt_tokens"], 2048);
            assert_eq!(summary["long"][1]["prompt_tokens"], 8192);
            assert!(summary["final_metrics"]["gen"].is_number());
            recorded = true;
            None // No durable receipt or quality evidence for synthetic observations.
        });
    assert_eq!(count, modes.len());
    assert!(recorded);
    assert_eq!(result, Ok(PhaseOutcome::Invalid));
    assert_eq!(budget.attempts().last().unwrap().outcome, PhaseOutcome::Invalid);
}

#[test]
fn guarded_verify_repetitions_match_python_median_and_spread() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let vector: Value = serde_json::from_str(VERIFY).unwrap();
    let mut samples = Vec::new();
    for (index, request) in required_requests(Phase::Verify).into_iter().enumerate() {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        let mode = format!("stream-verify-{index}");
        samples.push(run_with(&controller, &ticket, &mode, Fault::None, None, (request, cold(request), ColdMeasurement::finish)).unwrap());
        assert_terminal(&controller, &ticket, Outcome::Completed);
    }
    for (sample, expected) in samples.iter().zip(vector["records"].as_array().unwrap()) {
        for (key, value) in expected.as_object().unwrap() {
            assert_eq!(sample.record().get(key), Some(value), "record field {key}");
        }
    }
    // Two different repetitions: the two-sample median is their mean.
    assert_ne!(samples[1].record()["gen"], samples[2].record()["gen"]);
    let summary = summarize(Phase::Verify, &samples).unwrap();
    assert_eq!(summary["screen"].as_array().unwrap().len(), 2, "warm-up is excluded");
    for key in ["gen", "prefill"] {
        assert_eq!(summary["metrics"][key], vector["metrics"][key], "metric {key}");
        assert_eq!(summary["spread"][key], vector["spread"][key], "spread {key}");
    }
    // A verify phase without its second repetition is refused.
    assert!(summarize(Phase::Verify, &samples[..2]).is_err());
}

#[test]
fn guarded_prefix_triple_matches_python_cold_and_warm_records() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let vector: Value = serde_json::from_str(PREFIX).unwrap();
    let tokenized: Vec<i64> = (0..2048).collect();
    let prefix = PrefixRun::new(&tokenized).unwrap();
    let mut bodies = Vec::new();
    let mut steps = Vec::new();
    for (index, request) in optional_prefix(Phase::Final).unwrap().into_iter().enumerate() {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        let mode = format!("stream-prefix-{index}");
        let begin = (request, prefix_step(&prefix, index, &mut bodies), ColdMeasurement::finish_prefix as Finish<_>);
        steps.push(run_with(&controller, &ticket, &mode, Fault::None, None, begin).unwrap());
        assert_terminal(&controller, &ticket, Outcome::Completed);
    }
    // Python: completion(ids2, 64), completion(ids2, 8, warm=True), completion(ids2, 64, warm=True).
    let flags: Vec<_> = bodies.iter().map(|body| body["cache_prompt"].as_bool()).collect();
    assert_eq!(flags, [Some(false), Some(true), Some(true)]);
    assert_eq!(bodies[0]["prompt"].as_array().unwrap().len(), 2048);
    assert!(bodies.iter().all(|body| body["prompt"] == bodies[0]["prompt"]));
    let [PrefixStep::Cold(cold), PrefixStep::Populated, PrefixStep::Warm(warm)] = &steps[..] else {
        panic!("unexpected prefix steps: {steps:?}");
    };
    for (name, record) in [("cold", cold.record()), ("warm", warm.record())] {
        for (key, value) in vector["records"][name].as_object().unwrap() {
            assert_eq!(record.get(key), Some(value), "{name} record field {key}");
        }
    }
    let summary = summarize_prefix(cold, warm).unwrap();
    assert_eq!((&summary["cold"], &summary["warm"]), (cold.record(), warm.record()));
}

#[test]
fn guarded_prefix_refuses_unproven_or_misaccounted_cache_reuse() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let tokenized: Vec<i64> = (0..2048).collect();
    let prefix = PrefixRun::new(&tokenized).unwrap();
    let mut bodies = Vec::new();
    let counts = FixtureError::Measurement(MeasurementError::Measurement(Refusal::Counts));
    let mismatch = FixtureError::Stream(StreamError::TokenMismatch);
    for (mode, step, refusal) in [
        // Fixture `refused` cases in order: no reuse, 8 + 2039 != 2048, no cache count.
        ("stream-prefix-refused-0", 2, counts),
        ("stream-prefix-refused-1", 2, mismatch),
        ("stream-prefix-refused-2", 2, mismatch),
        // Divergence: Python accepts a populate body without a cache count.
        ("stream-prefix-populate-no-cache", 1, mismatch),
    ] {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        let request = optional_prefix(Phase::Final).unwrap()[step];
        let begin = (request, prefix_step(&prefix, step, &mut bodies), ColdMeasurement::finish_prefix as Finish<_>);
        assert_eq!(run_with(&controller, &ticket, mode, Fault::None, None, begin), Err(refusal), "{mode}");
        assert_terminal(&controller, &ticket, Outcome::Failed);
    }
}

#[test]
fn guarded_runtime_invalid_observations_fail_without_a_sample() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    for (mode, refusal) in [
        ("stream-no-cache", FixtureError::Measurement(MeasurementError::Measurement(Refusal::Counts))),
        ("stream-miscount", FixtureError::Stream(StreamError::TokenMismatch)),
    ] {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        assert_eq!(run(&controller, &ticket, mode, Fault::None, None), Err(refusal), "{mode}");
        assert_terminal(&controller, &ticket, Outcome::Failed);
    }
}

#[test]
fn guarded_runtime_missing_or_stale_preflight_never_reaches_spawn() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    for (fault, error) in [
        (
            Fault::MissingAtStart,
            HostResourceError::Missing(HostField::Thermal),
        ),
        (
            Fault::StaleAtStart,
            HostResourceError::StaleOrFuture(HostField::Thermal),
        ),
    ] {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        assert_eq!(
            run(&controller, &ticket, "stream-stall", fault, None),
            Err(FixtureError::Host(error))
        );
        assert_terminal(&controller, &ticket, Outcome::Refused);
        assert_eq!(
            controller
                .snapshot()
                .unwrap()
                .last_terminal
                .unwrap()
                .completed_units,
            0
        );
    }
}

#[test]
fn guarded_runtime_cancel_telemetry_and_both_deadlines_preserve_unrelated_child() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let mut unrelated = OwnedChild(
        role_command("idle")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    for (fault, error, outcome) in [
        (
            Fault::CancelAfterChunk,
            FixtureError::Stopped(StopReason::Cancelled),
            Outcome::Cancelled,
        ),
        (
            Fault::MissingAfterChunk,
            FixtureError::Host(HostResourceError::Missing(HostField::Thermal)),
            Outcome::Failed,
        ),
        (
            Fault::None,
            FixtureError::Stopped(StopReason::Deadline),
            Outcome::Failed,
        ),
        (
            Fault::DeadlineAfterChunk,
            FixtureError::Stopped(StopReason::Deadline),
            Outcome::Failed,
        ),
    ] {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        assert_eq!(
            run(&controller, &ticket, "stream-stall", fault, None),
            Err(error)
        );
        assert_terminal(&controller, &ticket, outcome);
        assert_eq!(
            controller
                .snapshot()
                .unwrap()
                .last_terminal
                .unwrap()
                .completed_units,
            1
        );
        assert!(unrelated.0.try_wait().unwrap().is_none());
    }
    unrelated.terminate().unwrap();
}

#[test]
fn guarded_runtime_crash_reaps_and_requires_a_new_attempt() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let crashed = controller.reserve(JobKind::LocalInference, 1).unwrap();
    assert_eq!(
        run(&controller, &crashed, "stream-crash", Fault::None, None),
        Err(FixtureError::Stream(StreamError::Disconnected))
    );
    assert_terminal(&controller, &crashed, Outcome::Failed);
    let next = controller.reserve(JobKind::LocalInference, 1).unwrap();
    assert_ne!(next.id(), crashed.id());
    assert_eq!(controller.cancel(crashed.id()), Ok(()));
    assert_eq!(
        controller.report(&crashed, BackendEvent::RunningObserved),
        Err(ControllerError::StaleJob)
    );
    assert_eq!(
        controller.snapshot().unwrap().active.unwrap().phase,
        JobPhase::AwaitingAdmission
    );
    run(&controller, &next, "stream-complete", Fault::None, None).unwrap();
    assert_terminal(&controller, &next, Outcome::Completed);
}
