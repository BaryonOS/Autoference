//! Software-only lifecycle over the same peer that proved fixture readiness.
use super::{fixture_digest, fixture_launch_slot, role_command, with_ready_fixture, FixtureError, OwnedChild};
use autoference_core::{
    hardware::resources::{
        BasisPoints, ByteCapacity, PressureObservation, ResourceSnapshot, SwapTraffic,
        ThermalObservation, Timed,
    },
    inference_measurement::{ColdMeasurement, MeasurementError},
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
    v6_measurement::{summarize, ColdSample, Refusal},
    v6_workload::{required_requests, Phase, Request},
};
use serde_json::Value;
use std::{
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
fn vector() -> Value {
    serde_json::from_str(VECTOR).unwrap()
}
/// The warm-up mode serves screen request 0; every other mode serves request 1.
fn request_index(mode: &str) -> usize {
    usize::from(mode != "stream-warmup")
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
    let body = vector()["requests"][request_index(mode)]["body"].as_str().unwrap().to_owned();
    // Invalid observations: an omitted cold cache counter, or a generated count
    // that disagrees with the streamed token IDs.
    let body = match mode {
        "stream-no-cache" => body.replacen("\"cache_n\":0,", "", 1),
        "stream-miscount" => body.replacen("\"predicted_n\":64", "\"predicted_n\":63", 1),
        _ => body,
    };
    let (chunk, rest) = body.split_at(body.find("\n\n").unwrap() + 2);
    for bytes in chunk.as_bytes().chunks(4) {
        peer.write_all(bytes)?;
    }
    if matches!(mode, "stream-complete" | "stream-warmup" | "stream-no-cache" | "stream-miscount") {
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

fn consume(
    peer: &mut TcpStream,
    deadline: Instant,
    guard: GuardSession,
    mut monitor: CpuResourceMonitor,
    (controller, ticket): (&TaskController, &BackendTicket),
    fault: Fault,
    request: Request,
) -> Result<ColdSample, FixtureError> {
    let cancel = AtomicBool::new(false);
    let mut measurement = ColdMeasurement::new(request, &[1; 512], Instant::now(), deadline, &cancel)
        .map_err(measured)?;
    let mut buffer = [0; 13];
    let mut saw_chunk = false;
    let mut last_sample = None;
    peer.set_write_timeout(Some(POLL))
        .map_err(|_| FixtureError::PeerIo)?;
    peer.write_all(&[1]).map_err(|_| FixtureError::PeerIo)?;
    loop {
        let mut now = Instant::now();
        let active = controller.snapshot().unwrap().active.unwrap();
        if saw_chunk && matches!(fault, Fault::DeadlineAfterChunk) {
            assert_eq!(active.phase, JobPhase::Running);
            assert_eq!(active.completed_units, 1);
            assert!(now < deadline, "fixture did not reach running before its deadline");
            // Prove the verified peer is still open and waiting, rather than
            // treating a disconnected child as a successful deadline stop.
            peer.set_read_timeout(Some(POLL.min(guard.remaining(now))))
                .map_err(|_| FixtureError::PeerIo)?;
            let mut probe = [0];
            assert!(matches!(peer.peek(&mut probe), Err(error) if matches!(
                error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            )), "stalled fixture peer must remain open without completing");
            // Advance only this software fixture's observation clock to the
            // original deadline. Identity, startup and streaming retain that
            // one budget; no new guard or deadline is created after readiness.
            now = deadline;
        }
        let stop = (active.phase == JobPhase::Draining(DrainReason::Cancel))
            .then(|| ControllerEvent::Stop(stop_token().stop_frame()));
        if let Some(reason) = guard.stop_reason(now, stop) {
            return Err(FixtureError::Stopped(reason));
        }
        let telemetry_lost = saw_chunk && matches!(fault, Fault::MissingAfterChunk);
        if last_sample == Some(now) && telemetry_lost {
            continue;
        }
        if last_sample != Some(now) {
            let mut sample = resources(now);
            if telemetry_lost {
                sample.thermal = None;
            }
            monitor.observe(&sample, now).map_err(FixtureError::Host)?;
            last_sample = Some(now);
        }
        peer.set_read_timeout(Some(POLL.min(guard.remaining(now))))
            .map_err(|_| FixtureError::PeerIo)?;
        match peer.read(&mut buffer) {
            Ok(0) => return measurement.finish(&cancel).map_err(measured),
            Ok(count) => {
                let mut pending = &buffer[..count];
                while !pending.is_empty() {
                    let consumed = measurement.advance(pending, &cancel).map_err(measured)?;
                    pending = &pending[consumed..];
                    if !saw_chunk && measurement.streamed_tokens() > 0 {
                        assert_eq!(measurement.streamed_tokens(), request.generated_tokens() as usize);
                        controller
                            .report(ticket, BackendEvent::Progress(1))
                            .unwrap();
                        saw_chunk = true;
                        if matches!(fault, Fault::CancelAfterChunk) {
                            controller.cancel(ticket.id()).unwrap();
                            controller.cancel(ticket.id()).unwrap();
                            assert_eq!(
                                controller.reserve(JobKind::LocalInference, 1).err(),
                                Some(ControllerError::Busy)
                            );
                        }
                        if matches!(fault, Fault::CancelAfterChunk | Fault::MissingAfterChunk
                            | Fault::DeadlineAfterChunk)
                        {
                            // Recheck the terminal condition before consuming more bytes.
                            break;
                        }
                    }
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return Err(FixtureError::Stream(StreamError::Disconnected)),
        }
    }
}

fn measured(error: MeasurementError) -> FixtureError {
    match error {
        MeasurementError::Codec(error) => FixtureError::Stream(error),
        other => FixtureError::Measurement(other),
    }
}

fn run(
    controller: &TaskController,
    ticket: &BackendTicket,
    mode: &str,
    fault: Fault,
    timeout_ms: u64,
) -> Result<ColdSample, FixtureError> {
    let digest = fixture_digest();
    let start = Instant::now();
    let guard = GuardBudget::new(timeout_ms, stop_token(), RUN_BUDGET)
        .unwrap()
        .begin(start)
        .unwrap();
    let result = with_ready_fixture(
        mode,
        0,
        digest,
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
            let request = required_requests(Phase::Screen)[request_index(mode)];
            let result = consume(peer, deadline, guard, monitor, (controller, ticket), fault, request);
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
    let sample = run(&controller, &ticket, "stream-complete", Fault::None, 5_000).unwrap();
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

#[test]
fn guarded_screen_phase_matches_python_record_and_summary_vectors() {
    let _slot = fixture_launch_slot();
    let controller = TaskController::default();
    let mut samples = Vec::new();
    for mode in ["stream-warmup", "stream-complete"] {
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        samples.push(run(&controller, &ticket, mode, Fault::None, 5_000).unwrap());
        assert_terminal(&controller, &ticket, Outcome::Completed);
    }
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
    assert_eq!(summary["screen"].as_array().unwrap().len(), 1, "warm-up is excluded");
    for key in ["gen", "prefill"] {
        assert_eq!(summary["metrics"][key], vector["metrics"][key], "metric {key}");
        assert_eq!(summary["spread"][key], vector["spread"][key], "spread {key}");
    }
    // A phase out of order is refused rather than summarized.
    samples.reverse();
    assert!(summarize(Phase::Screen, &samples).is_err());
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
        assert_eq!(run(&controller, &ticket, mode, Fault::None, 5_000), Err(refusal), "{mode}");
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
            run(&controller, &ticket, "stream-stall", fault, 5_000),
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
            run(&controller, &ticket, "stream-stall", fault, 5_000),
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
        run(&controller, &crashed, "stream-crash", Fault::None, 5_000),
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
    run(&controller, &next, "stream-complete", Fault::None, 5_000).unwrap();
    assert_terminal(&controller, &next, Outcome::Completed);
}
