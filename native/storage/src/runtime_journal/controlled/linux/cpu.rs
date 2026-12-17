//! One independent supervisor, from the empty-scope baseline to the final sample.
use super::super::{while_current, BackendTicket, IntentTicket, RuntimeJournal, TaskController};
use super::{ControlledJob, JobError, Parts, Scope, ScopeReadError, Worker};
use autoference_core::{
    advisor::preflight::CpuAllocationEstimate,
    runtime::{CpuReferencePlan, RuntimeObservation},
    supervision::linux_limits::{
        host_resources::{DiskBudget, HostResourceError},
        scope::prepare::{CpuPlanWatchError, CpuWatchError, LinuxCpuWatch, PreparedScope},
        CpuReferenceSafety, Placement,
    },
    supervision::GuardBudget,
    task_controller::{BackendEvent, ControllerError, JobPhase},
};
use std::{
    fs::File,
    process::Child,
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
    pub fn begin_linux_cpu_watch<'a>(
        &'a mut self,
        plan: CpuReferencePlan,
        estimate: &CpuAllocationEstimate,
        policy: CpuReferenceSafety,
        scratch: &'a File,
        disk: DiskBudget,
        deadline: Instant,
        cancel: &'a AtomicBool,
    ) -> Result<(RuntimeObservation, CpuStart<'a>), CpuMonitorError> {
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
        let (observed, watch) = scope
            .watch_linux_cpu_plan(plan, estimate, policy, scratch, disk, deadline, cancel)
            .map_err(|e| attempt.refuse(e))?;
        attempt.publish(CpuUpdate::Sample, watch.publication_window().0)?;
        Ok((
            observed,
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
}
