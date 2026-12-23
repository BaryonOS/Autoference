//! One independent supervisor, from the empty-scope baseline to the final sample.
use super::super::{while_current, BackendTicket, IntentTicket, RuntimeJournal, TaskController};
use super::{ControlledJob, JobError, Parts, Scope, ScopeReadError, Worker};
use autoference_core::{
    advisor::preflight::CpuAllocationEstimate,
    runtime::{CpuReferencePlan, LaunchHold, RuntimeObservation},
    supervision::linux_limits::{
        host_resources::{DiskBudget, HostResourceError},
        scope::prepare::{CpuPlanWatchError, CpuWatchError, LinuxCpuWatch, PreparedScope},
        CpuReferenceSafety, Placement,
    },
    supervision::GuardBudget,
    task_controller::{BackendEvent, ControllerError, JobPhase},
};
use autoference_core::{
    inference_measurement::{ColdMeasurement, Finish},
    inference_repetition::{run_repetitions, Reason, Refused},
    runtime::{
        loopback::{ApiKey, ReadyError},
        owned_session::{CompletionError, OwnedRuntime, Ownership, Report},
        RuntimeError,
    },
    supervision::{
        launch::{child_running, draw_port, spawn_launcher, SpawnError},
        owned_listener::prove_owned_listener,
        ControllerEvent, GuardSession, LAUNCHER_ROLE,
    },
    v6_repetition::Plan,
    v6_workload::{prompt_text, token_prefix},
};
use serde_json::{json, Value};
use crate::runtime_journal::CleanupObservation;
use std::{
    cell::Cell,
    ffi::OsStr,
    fs::File,
    path::Path,
    process::{Child, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuMonitorError {
    Job(JobError),
    Refused(CpuPlanWatchError),
    RefusedReport(CpuPlanWatchError, ControllerError),
}

impl From<JobError> for CpuMonitorError {
    fn from(error: JobError) -> Self {
        Self::Job(error)
    }
}

/// Readiness is independently established before Ready. Sample is a
/// heartbeat during startup or execution and never advances progress.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuUpdate {
    Sample,
    Ready,
    Progress(u32),
    Complete,
}

struct Attempt<'a> {
    controller: &'a TaskController,
    ticket: &'a BackendTicket,
    journal: &'a mut RuntimeJournal,
    intent: &'a IntentTicket,
    deadline: Instant,
    cancel: &'a AtomicBool,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        // Losing the monitor cannot leave an active job eligible for success.
        if self.cancel.load(Ordering::Acquire) {
            let _ = self.controller.cancel(self.ticket.id());
        } else {
            let _ = self.controller.fault_if_active(self.ticket);
        }
    }
}

impl Attempt<'_> {
    fn refuse(&self, cause: CpuPlanWatchError) -> CpuMonitorError {
        let reported = if self.cancel.load(Ordering::Acquire) {
            self.controller.cancel(self.ticket.id())
        } else {
            self.controller.fault_if_active(self.ticket)
        };
        match reported {
            Ok(()) => CpuMonitorError::Refused(cause),
            Err(error) => CpuMonitorError::RefusedReport(cause, error),
        }
    }

    fn check(&self) -> Result<(), CpuMonitorError> {
        let reason = if self.cancel.load(Ordering::Acquire) {
            ScopeReadError::Cancelled
        } else if Instant::now() >= self.deadline {
            ScopeReadError::Deadline
        } else {
            return Ok(());
        };
        Err(self.refuse(CpuPlanWatchError::Watch(CpuWatchError::Scope(
            reason.into(),
        ))))
    }

    fn update(
        &mut self,
        update: CpuUpdate,
        sample: impl FnOnce() -> Result<Instant, CpuWatchError>,
    ) -> Result<(), CpuMonitorError> {
        self.check()?;
        let valid_until = sample().map_err(|e| self.refuse(CpuPlanWatchError::Watch(e)))?;
        self.publish(update, valid_until)
    }

    fn publish(&mut self, update: CpuUpdate, valid_until: Instant) -> Result<(), CpuMonitorError> {
        self.check()?;
        let end = valid_until.min(self.deadline);
        let result = while_current(
            self.controller,
            self.ticket,
            self.journal,
            self.intent,
            |owner, ticket| {
                if self.cancel.load(Ordering::Acquire) {
                    return Err(ControllerError::InvalidTransition);
                }
                if Instant::now() >= end {
                    return Err(ControllerError::InvalidTransition);
                }
                let event = match update {
                    CpuUpdate::Sample => {
                        return match owner.snapshot()?.active {
                            Some(job)
                                if job.id == ticket.id()
                                    && matches!(
                                        job.phase,
                                        JobPhase::Starting | JobPhase::Running
                                    ) =>
                            {
                                Ok(())
                            }
                            _ => Err(ControllerError::InvalidTransition),
                        }
                    }
                    CpuUpdate::Ready => BackendEvent::RunningObserved,
                    CpuUpdate::Progress(n) => BackendEvent::Progress(n),
                    CpuUpdate::Complete => BackendEvent::WorkComplete,
                };
                owner.report_before(ticket, event, Some(end)).map_err(|error| error.into_controller_error())
            },
        );
        // The journal can block during commit. Preserve an ownership failure
        // even if the request was cancelled while waiting. WorkComplete
        // already transitioned to draining at the checked instant.
        if !matches!(result, Err(JobError::Journal(_)))
            && (update != CpuUpdate::Complete || result.is_err())
        {
            self.check()?;
            if Instant::now() >= valid_until {
                return Err(self.refuse(CpuPlanWatchError::Watch(CpuWatchError::Host(
                    HostResourceError::MonitoringGap,
                ))));
            }
        }
        result.map_err(Into::into)
    }
}

/// No process launch, placement or execution capability. Dropping this
/// value before binding the child faults a still-active attempt.
#[must_use]
pub struct CpuStart<'a> {
    attempt: Attempt<'a>,
    watch: LinuxCpuWatch<'a>,
    scope: &'a PreparedScope,
    worker: &'a mut Worker,
}

impl ControlledJob<'_> {
    /// Bind one fresh CPU baseline to an empty prepared leaf before the
    /// independent owner performs its own launch and placement checks.
    /// The `LaunchHold` keeps the observed runtime and model handles open
    /// (ADR-008 model channel); drop it only after the keyed readiness proof.
    pub fn begin_linux_cpu_watch<'a>(
        &'a mut self,
        plan: CpuReferencePlan,
        estimate: &CpuAllocationEstimate,
        policy: CpuReferenceSafety,
        scratch: &'a File,
        disk: DiskBudget,
        deadline: Instant,
        cancel: &'a AtomicBool,
    ) -> Result<(RuntimeObservation, LaunchHold, CpuStart<'a>), CpuMonitorError> {
        self.confirm_linux_start(deadline, cancel)?;
        let (Some(Scope::Prepared(scope)), Worker::Unbound) = (&self.scope, &self.worker) else {
            return Err(JobError::Controller(ControllerError::InvalidTransition).into());
        };
        let mut attempt = Attempt {
            controller: self.controller,
            ticket: &self.backend,
            journal: self.journal,
            intent: &self.intent,
            deadline,
            cancel,
        };
        let (observed, hold, watch) = scope
            .watch_linux_cpu_plan(plan, estimate, policy, scratch, disk, deadline, cancel)
            .map_err(|e| attempt.refuse(e))?;
        attempt.publish(CpuUpdate::Sample, watch.publication_window().0)?;
        Ok((
            observed,
            hold,
            CpuStart {
                attempt,
                watch,
                scope,
                worker: &mut self.worker,
            },
        ))
    }
}

impl<'a> CpuStart<'a> {
    /// Hand off the one independently placed child immediately, even when
    /// cancellation raced with placement. Drop the poller before stop_child.
    pub fn retain_child(
        self,
        child: Child,
    ) -> impl FnMut(CpuUpdate) -> Result<(), CpuMonitorError> + 'a {
        let Self {
            attempt,
            watch,
            worker,
            ..
        } = self;
        *worker = Worker::Owned(child);
        poller(attempt, watch, worker)
    }

    /// R03.2: hand off the gated launcher, attach it to the leaf and release
    /// its gate through the job's single release site, then poll it. Any
    /// refusal closes the gate (stdin dropped) and faults or cancels the
    /// attempt; the child stays retained for stop and reap. The first
    /// `CpuUpdate::Ready` is the running report; do not also call
    /// `report_linux_running`. Returns the placement the evidence carries.
    // An `impl Trait` return cannot be named by a type alias on stable Rust.
    #[allow(clippy::type_complexity)]
    pub fn retain_gated_child(
        self,
        child: Child,
        budget: &GuardBudget,
    ) -> Result<
        (
            impl FnMut(CpuUpdate) -> Result<(), CpuMonitorError> + 'a,
            Placement,
        ),
        CpuMonitorError,
    > {
        let Self {
            attempt,
            watch,
            scope,
            worker,
        } = self;
        *worker = Worker::Owned(child);
        let (deadline, cancel) = (attempt.deadline, attempt.cancel);
        let placement = Parts {
            controller: attempt.controller,
            backend: attempt.ticket,
            journal: &mut *attempt.journal,
            intent: attempt.intent,
        }
        .attach_and_release(Some(scope), worker, budget, deadline, cancel)?;
        Ok((poller(attempt, watch, worker), placement))
    }
}

/// Why one guarded CPU reference measurement refused. Carries no key bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuRunError {
    Monitor(CpuMonitorError),
    /// Another program took the memory of the graphics card since the check.
    Card,
    /// No OS randomness for the key or the port.
    Entropy,
    Args(RuntimeError),
    /// ADR-009: the closure changed, or the runtime maps a foreign file,
    /// after admission or after the measurement.
    Closure(RuntimeError),
    Spawn(SpawnError),
    Ready(ReadyError<Ownership<CpuMonitorError>>),
    Completion(CompletionError<CpuMonitorError>),
    /// The runtime's tokens of the v6 prompt are fewer than a request needs,
    /// or negative (`v6_workload::token_prefix`).
    Prompt,
    /// A repetition refused without a runtime or monitor error.
    Repetition(Refused),
}

impl From<CpuMonitorError> for CpuRunError {
    fn from(error: CpuMonitorError) -> Self {
        Self::Monitor(error)
    }
}

impl ControlledJob<'_> {
    /// R03 composing caller: one guarded CPU reference measurement on the
    /// prepared leaf (ADR-007, ADR-008). Begins the CPU watch, draws the key
    /// and port, spawns `program` in the launcher role with the held runtime
    /// handle, attaches and releases it once, admits the owned runtime, has it
    /// tokenize the v6 prompt, runs every step of `workload` (O03.1) and
    /// reports completion. Then, on success and on every
    /// refusal, stops and reaps the child, removes the leaf and finishes the
    /// job; an unwind drops the job, whose `Drop` does the same uncertified.
    /// `program` must be absolute: the application's own executable.
    /// Returns the run (observation, placement whose guarantee the evidence
    /// carries, the repetition manifest) and, separately, the teardown result.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn run_linux_cpu_reference(
        mut self,
        plan: CpuReferencePlan,
        estimate: &CpuAllocationEstimate,
        policy: CpuReferenceSafety,
        scratch: &File,
        disk: DiskBudget,
        program: &Path,
        stderr: Stdio,
        budget: &GuardBudget,
        guard: &GuardSession,
        workload: Plan,
        poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
        deadline: Instant,
        cleanup_deadline: Instant,
        cancel: &AtomicBool,
    ) -> (
        Result<(RuntimeObservation, Placement, Value), CpuRunError>,
        Result<(), JobError>,
    ) {
        let run = (|| {
            let planned = self.planned_units().map_err(CpuMonitorError::Job)?;
            let (observed, mut hold, start) = self.begin_linux_cpu_watch(
                plan, estimate, policy, scratch, disk, deadline, cancel,
            )?;
            // Dropping `start` on any refusal below faults or cancels the attempt.
            let key = ApiKey::generate().map_err(|_| CpuRunError::Entropy)?;
            let port = draw_port().map_err(|_| CpuRunError::Entropy)?;
            let args = hold.launch_args(port).map_err(CpuRunError::Args)?;
            let runtime = hold.runtime_handle().map_err(CpuRunError::Closure)?;
            let role = [OsStr::new(LAUNCHER_ROLE)];
            if estimate.config.card.is_some_and(|card| !card.has_room()) {
                return Err(CpuRunError::Card);
            }
            let child = spawn_launcher(program, &role, runtime, &key, &args, stderr)
                .map_err(CpuRunError::Spawn)?;
            let pid = child.id();
            let (updater, placement) = start.retain_gated_child(child, budget)?;
            let measured = serve(port, &key, pid, planned, updater, |check| match check {
                Check::Admitted => hold.admitted(pid, deadline, cancel),
                Check::Measured => hold.mapped(pid),
            }, guard, workload, poll, deadline, cancel)?;
            drop(hold);
            Ok((observed, placement, measured))
        })();
        (run, self.teardown(cleanup_deadline, cancel))
    }

    fn planned_units(&self) -> Result<u32, JobError> {
        let invalid = JobError::Controller(ControllerError::InvalidTransition);
        let snapshot = self.controller.snapshot().map_err(JobError::Controller)?;
        let active = snapshot.active.filter(|job| job.id == self.id());
        active.map(|job| job.planned_units).ok_or(invalid)
    }

    /// Stop and reap the owned child, remove the leaf and finish the job.
    fn teardown(mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), JobError> {
        if matches!(self.worker, Worker::Owned(_)) {
            // Faults a still-active attempt after reaping.
            self.stop_child(deadline)?;
        } else if !matches!(self.phase()?, JobPhase::Draining(_)) {
            // Refused before any child, for example before the watch began.
            if cancel.load(Ordering::Acquire) {
                self.controller.cancel(self.id())
            } else {
                self.controller.fault_if_active(&self.backend)
            }
            .map_err(JobError::Controller)?;
        }
        if self.scope.is_some() {
            self.remove_empty_linux_scope(deadline)?;
        }
        self.finish(CleanupObservation::Confirmed)
    }
}

#[cfg(test)]
const INVALID: CpuRunError =
    CpuRunError::Monitor(CpuMonitorError::Job(JobError::Controller(ControllerError::InvalidTransition)));

/// Work units after `tokens` of the current completion: never below the
/// last report, never above the plan (ADR-008 launcher slice).
fn progress_units(last: u32, tokens: usize, planned: u32) -> u32 {
    last.max(u32::try_from(tokens).unwrap_or(u32::MAX).min(planned))
}

/// ADR-009 checks of the admitted runtime: closure and mappings once its
/// libraries are loaded, mappings again after the measurement (a late
/// `dlopen`).
#[derive(Clone, Copy)]
enum Check {
    Admitted,
    Measured,
}

/// After the gate release: admit the owned runtime, check it (`Check`), have
/// it tokenize the v6 prompt, run every step of `workload`, check its mappings
/// again, complete.
/// Liveness never reaps (`child_running`), so the monitor stays the sole waiter.
#[allow(clippy::too_many_arguments)]
fn serve(
    port: u16,
    key: &ApiKey,
    pid: u32,
    planned: u32,
    mut updater: impl FnMut(CpuUpdate) -> Result<(), CpuMonitorError>,
    mut check: impl FnMut(Check) -> Result<(), RuntimeError>,
    guard: &GuardSession,
    workload: Plan,
    mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Value, CpuRunError> {
    // Output tokens of finished completions, so progress spans every step.
    let (finished, current) = (Cell::new(0usize), Cell::new(0usize));
    let mut units = 0;
    let update = |report| {
        updater(match report {
            Report::Sample => CpuUpdate::Sample,
            Report::Ready => CpuUpdate::Ready,
            Report::Progress(tokens) => {
                current.set(tokens);
                units = progress_units(units, finished.get().saturating_add(tokens), planned);
                CpuUpdate::Progress(units)
            }
            Report::Complete => CpuUpdate::Complete,
        })
    };
    let alive = || child_running(pid);
    let prove = |port| prove_owned_listener(pid, port);
    let mut runtime = OwnedRuntime::admit(port, key, deadline, cancel, alive, prove, update)
        .map_err(CpuRunError::Ready)?;
    check(Check::Admitted).map_err(CpuRunError::Closure)?;
    // adapter.py `Server.bench_prompt`: the runtime's own tokens of the v6
    // text, special tokens included (`Server.tokens` default), cut exactly.
    let length = workload.steps().first().map(|(_, request)| request.prompt_tokens()).ok_or(CpuRunError::Prompt)?;
    let text = prompt_text(length).ok_or(CpuRunError::Prompt)?;
    let body = json!({"content": text, "add_special": true}).to_string();
    let tokens = runtime.tokenize(guard, cancel, body.as_bytes(), &mut poll).map_err(CpuRunError::Completion)?;
    let prompt = token_prefix(length, &tokens).ok_or(CpuRunError::Prompt)?;
    // The step's own error is kept; `Resource` only stops the repetitions.
    let mut failure = None;
    let manifest = run_repetitions(workload, &prompt, |run, _, index| {
        let finish: Finish<_> = ColdMeasurement::finish_observed;
        let step = (|end, c: &AtomicBool| run.measure(index, Instant::now(), end, c), finish);
        let observed = runtime.measure(guard, cancel, step, &mut poll).map_err(|error| {
            failure = Some(error);
            Reason::Resource
        });
        finished.set(finished.get() + current.replace(0));
        observed
    })
    .map_err(|refused| failure.map_or(CpuRunError::Repetition(refused), CpuRunError::Completion))?;
    check(Check::Measured).map_err(CpuRunError::Closure)?;
    runtime.complete().map_err(CpuRunError::Completion)?;
    Ok(manifest)
}

fn poller<'a>(
    mut attempt: Attempt<'a>,
    watch: LinuxCpuWatch<'a>,
    worker: &'a mut Worker,
) -> impl FnMut(CpuUpdate) -> Result<(), CpuMonitorError> + 'a {
    let Worker::Owned(child) = worker else {
        unreachable!()
    };
    let maximum_age = watch.publication_window().1;
    let mut poll = watch.for_child_timed(child);
    move |update| {
        attempt.update(update, || {
            let valid_until = Instant::now() + maximum_age;
            poll().map(|(_, _, expires)| valid_until.min(expires))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_journal::{tests::Fixture, CleanupObservation, JobStart, RecoveryStatus};
    use autoference_core::{
        task_controller::{DrainReason, JobKind, Outcome},
        ResourceAdmission,
    };
    use std::time::Duration;

    fn fresh() -> Result<Instant, CpuWatchError> {
        Ok(Instant::now() + Duration::from_secs(2))
    }

    fn exercise(reason: DrainReason, run: impl FnOnce(&mut Attempt<'_>)) {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let mut job = journal
            .begin_job(
                &controller,
                JobStart::New(JobKind::InferenceBenchmark, 2),
                ResourceAdmission::Admitted,
                true,
                [1; 32],
            )
            .unwrap();
        let cancel = AtomicBool::new(false);
        {
            let mut attempt = Attempt {
                controller: &controller,
                ticket: &job.backend,
                journal: job.journal,
                intent: &job.intent,
                deadline: Instant::now() + Duration::from_secs(5),
                cancel: &cancel,
            };
            run(&mut attempt);
        }
        assert_eq!(job.phase(), Ok(JobPhase::Draining(reason)));
        assert!(matches!(
            job.journal.status(),
            Ok(RecoveryStatus::RecoveryRequired { .. })
        ));
        job.finish(CleanupObservation::Confirmed).unwrap();
        let expected = match reason {
            DrainReason::Complete => Outcome::Completed,
            DrainReason::Cancel => Outcome::Cancelled,
            DrainReason::Fault => Outcome::Failed,
            DrainReason::Pause => panic!("a pause is not terminal"),
        };
        assert_eq!(
            controller.snapshot().unwrap().last_terminal.unwrap().phase,
            JobPhase::Terminal(expected)
        );
    }

    #[test]
    fn late_explicit_failure_overrides_completion_before_monitor_drop() {
        exercise(DrainReason::Fault, |attempt| {
            attempt.update(CpuUpdate::Ready, fresh).unwrap();
            attempt.update(CpuUpdate::Complete, fresh).unwrap();
            attempt
                .controller
                .report(attempt.ticket, BackendEvent::Fault)
                .unwrap();
        });
    }

    #[test]
    fn a_replaced_attempt_cannot_report_running_or_clear_the_new_record() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let job = journal
            .begin_job(
                &controller,
                JobStart::New(JobKind::LocalInference, 1),
                ResourceAdmission::Admitted,
                true,
                [1; 32],
            )
            .unwrap();
        let cancel = AtomicBool::new(false);
        {
            let mut attempt = Attempt {
                controller: &controller,
                ticket: &job.backend,
                journal: job.journal,
                intent: &job.intent,
                deadline: Instant::now() + Duration::from_secs(5),
                cancel: &cancel,
            };
            attempt
                .journal
                .conn
                .execute("UPDATE runtime_intent SET generation=generation+1", [])
                .unwrap();
            assert!(matches!(
                attempt.update(CpuUpdate::Ready, fresh),
                Err(CpuMonitorError::Job(JobError::Journal(_)))
            ));
            let cause = CpuWatchError::Host(HostResourceError::MonitoringGap);
            assert_eq!(
                attempt.update(CpuUpdate::Complete, || Err(cause)),
                Err(CpuMonitorError::RefusedReport(
                    CpuPlanWatchError::Watch(cause),
                    ControllerError::RecoveryRequired
                ))
            );
        }
        assert_eq!(
            controller.snapshot().unwrap().active.unwrap().phase,
            JobPhase::RecoveryRequired
        );
        drop(job);
        assert_eq!(
            journal.status().unwrap(),
            RecoveryStatus::RecoveryRequired { generation: 2 }
        );
    }

    #[test]
    fn simulated_samples_gate_running_progress_and_completion() {
        exercise(DrainReason::Complete, |attempt| {
            let mut samples = 0;
            let mut case = |update| {
                attempt.update(update, || {
                    samples += 1;
                    fresh()
                })
            };
            for event in [
                CpuUpdate::Sample,
                CpuUpdate::Ready,
                CpuUpdate::Progress(1),
                CpuUpdate::Progress(2),
                CpuUpdate::Complete,
            ] {
                case(event).unwrap();
            }
            assert_eq!(samples, 5);
            assert_eq!(
                attempt
                    .controller
                    .snapshot()
                    .unwrap()
                    .active
                    .unwrap()
                    .completed_units,
                2
            );
        });
    }

    #[test]
    fn a_writer_wait_cannot_publish_an_expired_completion() {
        exercise(DrainReason::Fault, |attempt| {
            attempt.update(CpuUpdate::Ready, fresh).unwrap();
            let competing =
                rusqlite::Connection::open(attempt.journal.conn.path().unwrap()).unwrap();
            competing.execute_batch("BEGIN IMMEDIATE").unwrap();
            let expires = Instant::now() + Duration::from_millis(10);
            let release = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(35));
                competing.execute_batch("ROLLBACK").unwrap();
            });
            let result = attempt.publish(CpuUpdate::Complete, expires);
            release.join().unwrap();
            assert_eq!(
                result,
                Err(CpuMonitorError::Refused(CpuPlanWatchError::Watch(
                    CpuWatchError::Host(HostResourceError::MonitoringGap)
                )))
            );
        });
    }

    #[test]
    fn lost_monitor_or_stale_sample_cannot_complete() {
        exercise(DrainReason::Fault, |_| {});
        exercise(DrainReason::Fault, |attempt| {
            attempt.update(CpuUpdate::Ready, fresh).unwrap();
            let cause = CpuWatchError::Host(HostResourceError::MonitoringGap);
            assert_eq!(
                attempt.update(CpuUpdate::Complete, || Err(cause)),
                Err(CpuMonitorError::Refused(CpuPlanWatchError::Watch(cause)))
            );
            assert!(attempt.update(CpuUpdate::Complete, fresh).is_err());
        });
    }

    #[test]
    fn stop_during_sample_withholds_progress_and_keeps_reason() {
        exercise(DrainReason::Cancel, |attempt| {
            attempt.update(CpuUpdate::Ready, fresh).unwrap();
            let cancel = attempt.cancel;
            let result = attempt.update(CpuUpdate::Progress(1), || {
                cancel.store(true, Ordering::Release);
                fresh()
            });
            assert!(matches!(result, Err(CpuMonitorError::Refused(_))));
            assert_eq!(
                attempt
                    .controller
                    .snapshot()
                    .unwrap()
                    .active
                    .unwrap()
                    .completed_units,
                0
            );
        });
        exercise(DrainReason::Fault, |attempt| {
            attempt.deadline = Instant::now();
            assert!(matches!(
                attempt.update(CpuUpdate::Ready, || panic!("late sample")),
                Err(CpuMonitorError::Refused(_))
            ));
        });
    }

    const RUN_PORT: &str = "AUTOFERENCE_TEST_CPU_RUN_PORT";

    /// Runtime stand-in: binds the given loopback port and closes every
    /// connection unanswered, so admission refuses after the bind.
    #[test]
    fn cpu_run_fixture_entry() {
        if let Some(port) = std::env::var(RUN_PORT).ok().and_then(|p| p.parse::<u16>().ok()) {
            let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).unwrap();
            for peer in listener.incoming() {
                drop(peer);
            }
        }
    }

    /// A loopback port that no other socket can hold during the test: outside
    /// the kernel's ephemeral range, whose client sockets (even in TIME_WAIT)
    /// block a later bind, free now, and handed out only once.
    fn quiet_port() -> u16 {
        let range = std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range").unwrap();
        let [low, high]: [u16; 2] =
            range.split_whitespace().map(|n| n.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap();
        quiet_port_outside(low..=high)
    }

    /// Any unprivileged port qualifies: `serve` takes any loopback port; only
    /// `spawn_launcher`, unused here, requires `RUNTIME_PORTS`. The scan starts
    /// at a random candidate, so it also works when the ephemeral range covers
    /// all of `RUNTIME_PORTS`.
    fn quiet_port_outside(ephemeral: std::ops::RangeInclusive<u16>) -> u16 {
        static HANDED_OUT: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());
        let candidates: Vec<u16> = (1024..=u16::MAX).filter(|port| !ephemeral.contains(port)).collect();
        let start = usize::from(autoference_core::supervision::launch::draw_port().unwrap());
        let mut handed_out = HANDED_OUT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for offset in 0..candidates.len() {
            let port = candidates[(start + offset) % candidates.len()];
            if !handed_out.contains(&port)
                && std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok()
            {
                handed_out.push(port);
                return port;
            }
        }
        panic!("no free unprivileged port outside the ephemeral range {ephemeral:?}");
    }

    #[test]
    fn a_quiet_port_exists_when_the_ephemeral_range_covers_every_runtime_port() {
        let port = quiet_port_outside(32768..=65535);
        assert!((1024..32768).contains(&port), "{port}");
        assert_ne!(quiet_port_outside(32768..=65535), port);
    }

    fn guard() -> GuardSession {
        let token = autoference_core::supervision::StopToken::from_bytes([7; 32]).unwrap();
        GuardBudget::new(5_000, token, Duration::from_secs(10)).unwrap().begin(Instant::now()).unwrap()
    }

    fn workload() -> Plan {
        Plan::new(autoference_core::v6_repetition::MIN_REPETITIONS, "q8_0").unwrap()
    }

    /// A released child refuses after the gate; the job tears down: child
    /// stopped and reaped, port free, job finished as failed, intent clean.
    fn refuse_after_release(child: Child, port: u16, within: Duration) -> CpuRunError {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let mut job = journal
            .begin_job(&controller, JobStart::New(JobKind::LocalInference, 4), ResourceAdmission::Admitted, true, [1; 32])
            .unwrap();
        let pid = child.id();
        job.retain_child(child).unwrap();
        let (key, cancel) = (ApiKey::generate().unwrap(), AtomicBool::new(false));
        let mut reports = Vec::new();
        let updater = |update| {
            reports.push(update);
            Ok(())
        };
        let now = || (Instant::now(), None);
        let deadline = Instant::now() + within;
        let error = serve(port, &key, pid, 4, updater, |_| unreachable!("admission refuses first"), &guard(), workload(), now, deadline, &cancel)
            .unwrap_err();
        let torn = job.teardown(Instant::now() + Duration::from_secs(5), &cancel);
        assert_eq!(torn, Ok(()));
        assert!(!format!("{error:?} {torn:?}").contains(key.expose_hex()));
        assert!(!reports.iter().any(|r| matches!(r, CpuUpdate::Ready | CpuUpdate::Progress(_) | CpuUpdate::Complete)));
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "child not reaped");
        assert!(std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok(), "port still held");
        assert_eq!(
            controller.snapshot().unwrap().last_terminal.unwrap().phase,
            JobPhase::Terminal(Outcome::Failed)
        );
        assert!(matches!(journal.status(), Ok(RecoveryStatus::Clean { .. })));
        error
    }

    #[test]
    fn an_exited_unreaped_child_refuses_as_not_alive_and_is_torn_down() {
        let child = std::process::Command::new("true").spawn().unwrap();
        let port = quiet_port();
        assert_eq!(
            refuse_after_release(child, port, Duration::from_secs(5)),
            CpuRunError::Ready(ReadyError::Owned(Ownership::ChildExited))
        );
    }

    #[test]
    fn a_refusal_after_the_bind_stops_the_child_and_frees_its_port() {
        let port = quiet_port();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "runtime_journal::controlled::linux::cpu::tests::cpu_run_fixture_entry"])
            .env(RUN_PORT, port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // The stand-in closes /health unanswered: refused after the owned bind.
        assert!(matches!(
            refuse_after_release(child, port, Duration::from_secs(10)),
            CpuRunError::Ready(ReadyError::Http(_))
        ));
    }

    #[test]
    fn progress_is_monotonic_and_never_exceeds_the_plan() {
        assert_eq!(progress_units(0, 0, 4), 0);
        assert_eq!(progress_units(0, 3, 4), 3);
        assert_eq!(progress_units(3, 1, 4), 3);
        assert_eq!(progress_units(3, 64, 4), 4);
        assert_eq!(progress_units(4, usize::MAX, 4), 4);
    }

    /// No prepared leaf: the composer refuses at the watch, so no key, port
    /// or launcher exists, and the job still finishes as failed.
    #[test]
    fn a_refusal_before_the_watch_spawns_nothing_and_finishes_the_job() {
        use autoference_core::{
            local_model::AuthorizedLocalSelection,
            runtime::{trust::RuntimeClosure, CpuReferenceConfig, KvPrecision, ObservedRuntime, RuntimePin},
            supervision::linux_limits::host_resources::DiskBudget,
        };
        use crate::runtime_trust::RuntimeTrustStore;
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        // ADR-009 ancestor walk: not under the world-writable `/tmp`.
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|dir| dir.is_dir());
        let base = base.unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned());
        let dir = base.join(format!("autoference-cpu-run-{}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(0o600)).unwrap();
            File::open(dir.join(name)).unwrap()
        };
        let cancel = AtomicBool::new(false);
        let deadline = Instant::now() + Duration::from_secs(5);
        let closure = RuntimeClosure::inspect(
            File::open(&dir).unwrap(), &file("runtime", b"fixture-runtime-alpha"), 1024, deadline, &cancel,
        ).unwrap();
        let identity = closure.identity().to_owned();
        let store = RuntimeTrustStore::open(rusqlite::Connection::open(dir.join("trust.sqlite")).unwrap()).unwrap();
        store.grant(Some(crate::runtime_trust::TrustOffer::new(&closure)), crate::runtime_trust::Answer { identity: &identity, confirmed: true }).unwrap();
        let trusted = closure.trust(&store).unwrap();
        let runtime = ObservedRuntime::inspect(trusted, RuntimePin::reviewed_reference().unwrap(), deadline, &cancel).unwrap();
        let model = AuthorizedLocalSelection::from_open_files(true, vec![file("model", b"m")], 1024).unwrap();
        let config = CpuReferenceConfig { threads: 2, threads_batch: 2, batch: 256, ubatch: 128, precision: KvPrecision::Q8_0, context: autoference_core::runtime::REFERENCE_CONTEXT, card: None };
        let plan = runtime.plan_cpu(model, config, 4).unwrap();
        let estimate = CpuAllocationEstimate {
            model_sha256: String::new(), runtime_sha256: identity, config, required_host_bytes: 1,
        };
        let policy = CpuReferenceSafety::new(0, Duration::from_secs(1)).unwrap();
        let disk = DiskBudget { minimum_reserve_bytes: 0, additional_scratch_bytes: 0 };
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let job = journal
            .begin_job(&controller, JobStart::New(JobKind::LocalInference, 4), ResourceAdmission::Admitted, true, [1; 32])
            .unwrap();
        // A launcher spawned from here would fail on this missing program.
        let program = dir.join("never-spawned");
        let token = autoference_core::supervision::StopToken::from_bytes([7; 32]).unwrap();
        let budget = GuardBudget::new(5_000, token, Duration::from_secs(10)).unwrap();
        let (run, torn) = job.run_linux_cpu_reference(
            plan, &estimate, policy, &file("scratch", b""), disk, &program, Stdio::null(), &budget, &guard(),
            workload(), || (Instant::now(), None), deadline, deadline, &cancel,
        );
        assert_eq!(run.err(), Some(INVALID));
        assert_eq!(torn, Ok(()));
        assert_eq!(
            controller.snapshot().unwrap().last_terminal.unwrap().phase,
            JobPhase::Terminal(Outcome::Failed)
        );
        assert!(matches!(journal.status(), Ok(RecoveryStatus::Clean { .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
