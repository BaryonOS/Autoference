//! P03.1: Windows Job Object limit observation policy, without OS actuation.
//! Values must ultimately be acquired by an independently reviewed native owner
//! from a newly created, private, non-nested job and retained process handles.
//! Matching observations are not proof of actual enforcement or admission.

/// Exact narrow reference flag sets from the Win32 Job Object API.
const ACTIVE_PROCESS: u32 = 0x0000_0008;
const PROCESS_MEMORY: u32 = 0x0000_0100;
const JOB_MEMORY: u32 = 0x0000_0200;
const KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
const LIMIT_FLAGS: u32 = ACTIVE_PROCESS | PROCESS_MEMORY | JOB_MEMORY | KILL_ON_JOB_CLOSE;
const CPU_HARD_CAP_FLAGS: u32 = 0x1 | 0x4;
const MAX_ACTIVE_PROCESSES: u32 = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobRefusal {
    InvalidBudget,
    MissingObservation,
    UnsupportedScope,
    ChangedReadback,
    LimitFlags,
    CpuMode,
    LimitMismatch,
    MembershipMismatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobStage {
    BeforeAssignment,
    Running,
    AfterCleanup,
}

/// Observed scope category. Only an independent retained-handle acquisition
/// layer can establish the first case; this type cannot authenticate callers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobScopeObservation {
    PrivateStandaloneRetained,
    NestedOrInherited,
    Unverified,
}

/// Expected kernel-normalized settings. Memory is committed virtual memory,
/// not RSS, physical RAM, swap isolation or accelerator memory. CPU rate is
/// cycles per 10,000, not a physical-core or host reserve guarantee.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobBudget {
    job_commit_bytes: u64,
    process_commit_bytes: u64,
    active_process_limit: u32,
    cpu_rate: u32,
}

/// Complete single read of the enabled extended limits and CPU control.
/// Missing queries must remain None, not all-zero structures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobLimitObservation {
    pub limit_flags: u32,
    pub cpu_control_flags: u32,
    pub job_commit_bytes: u64,
    pub process_commit_bytes: u64,
    pub active_process_limit: u32,
    pub cpu_rate: u32,
}

/// Bracket stable settings around a complete membership observation. No PIDs,
/// job names or handle values are stored here. The owner must compare exact
/// retained process handles, not merely counts or a PID snapshot.
#[derive(Clone, Copy, Debug, Default)]
pub struct JobReadback {
    pub scope: Option<JobScopeObservation>,
    pub limits_before: Option<JobLimitObservation>,
    pub limits_after: Option<JobLimitObservation>,
    pub active_processes: Option<u32>,
    pub exact_owned_members: Option<u32>,
    pub membership_complete: Option<bool>,
}

/// Evidence of matching supplied observations only. Not a launch capability,
/// proof of cleanup, physical support, independent resource or GPU admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MatchingJobReadback {
    pub limits: JobLimitObservation,
    pub active_processes: u32,
}

impl JobBudget {
    pub fn new(job_commit_bytes: u64, process_commit_bytes: u64,
               active_process_limit: u32, cpu_rate: u32) -> Result<Self, JobRefusal> {
        if job_commit_bytes == 0 || process_commit_bytes == 0
            || process_commit_bytes > job_commit_bytes
            || !(1..=MAX_ACTIVE_PROCESSES).contains(&active_process_limit)
            || !(1..10_000).contains(&cpu_rate)
        {
            return Err(JobRefusal::InvalidBudget);
        }
        Ok(Self { job_commit_bytes, process_commit_bytes, active_process_limit, cpu_rate })
    }

    /// Check only a bounded standalone reference scope. Extra/unknown flags,
    /// nested jobs, weight-based/notification-only CPU control, missing or
    /// changing settings and incomplete membership all refuse. Job Object
    /// limits do not replace R's monotonic deadline or H's fresh resource
    /// reserves and safety checks.
    pub fn compare(&self, input: &JobReadback,
                   stage: JobStage) -> Result<MatchingJobReadback, JobRefusal> {
        let scope = input.scope.ok_or(JobRefusal::MissingObservation)?;
        if scope != JobScopeObservation::PrivateStandaloneRetained {
            return Err(JobRefusal::UnsupportedScope);
        }
        let before = input.limits_before.ok_or(JobRefusal::MissingObservation)?;
        let after = input.limits_after.ok_or(JobRefusal::MissingObservation)?;
        if before != after {
            return Err(JobRefusal::ChangedReadback);
        }
        if before.limit_flags != LIMIT_FLAGS {
            return Err(JobRefusal::LimitFlags);
        }
        if before.cpu_control_flags != CPU_HARD_CAP_FLAGS {
            return Err(JobRefusal::CpuMode);
        }
        if before.job_commit_bytes != self.job_commit_bytes
            || before.process_commit_bytes != self.process_commit_bytes
            || before.active_process_limit != self.active_process_limit
            || before.cpu_rate != self.cpu_rate
        {
            return Err(JobRefusal::LimitMismatch);
        }
        let active = input.active_processes.ok_or(JobRefusal::MissingObservation)?;
        let owned = input.exact_owned_members.ok_or(JobRefusal::MissingObservation)?;
        if input.membership_complete != Some(true)
            || active != owned || active > self.active_process_limit
            || match stage {
                JobStage::BeforeAssignment | JobStage::AfterCleanup => active != 0,
                JobStage::Running => active == 0,
            }
        {
            return Err(JobRefusal::MembershipMismatch);
        }
        Ok(MatchingJobReadback { limits: before, active_processes: active })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> JobBudget { JobBudget::new(1_000_000, 750_000, 2, 2000).unwrap() }
    fn limits() -> JobLimitObservation {
        JobLimitObservation {
            limit_flags: LIMIT_FLAGS, cpu_control_flags: CPU_HARD_CAP_FLAGS,
            job_commit_bytes: 1_000_000, process_commit_bytes: 750_000,
            active_process_limit: 2, cpu_rate: 2000,
        }
    }
    fn observed(n: u32) -> JobReadback {
        JobReadback { scope: Some(JobScopeObservation::PrivateStandaloneRetained),
            limits_before: Some(limits()), limits_after: Some(limits()),
            active_processes: Some(n), exact_owned_members: Some(n),
            membership_complete: Some(true) }
    }
    fn both(input: &mut JobReadback, change: impl FnOnce(&mut JobLimitObservation)) {
        let mut l = limits();
        change(&mut l);
        input.limits_before = Some(l);
        input.limits_after = Some(l);
    }

    #[test]
    fn exact_finite_observations_by_stage() {
        let b = budget();
        assert_eq!(b.compare(&observed(0), JobStage::BeforeAssignment).unwrap().active_processes, 0);
        assert_eq!(b.compare(&observed(2), JobStage::Running).unwrap().limits.cpu_rate, 2000);
        assert!(b.compare(&observed(0), JobStage::AfterCleanup).is_ok());
        assert_eq!(b.compare(&observed(1), JobStage::AfterCleanup), Err(JobRefusal::MembershipMismatch));
        assert_eq!(b.compare(&observed(0), JobStage::Running), Err(JobRefusal::MembershipMismatch));
    }

    #[test]
    fn invalid_budgets_are_refused() {
        for (job, process, count, rate) in [(0, 1, 1, 1), (10, 0, 1, 1),
            (10, 11, 1, 1), (10, 1, 0, 1), (10, 1, 513, 1),
            (10, 1, 1, 0), (10, 1, 1, 10_000)] {
            assert_eq!(JobBudget::new(job, process, count, rate), Err(JobRefusal::InvalidBudget));
        }
    }

    #[test]
    fn missing_permissions_scope_and_unstable_readback_refuse() {
        let b = budget();
        assert_eq!(b.compare(&JobReadback::default(), JobStage::BeforeAssignment), Err(JobRefusal::MissingObservation));
        for scope in [JobScopeObservation::NestedOrInherited, JobScopeObservation::Unverified] {
            let input = JobReadback { scope: Some(scope), ..observed(0) };
            assert_eq!(b.compare(&input, JobStage::BeforeAssignment), Err(JobRefusal::UnsupportedScope));
        }
        let input = JobReadback { limits_after: None, ..observed(1) };
        assert_eq!(b.compare(&input, JobStage::Running), Err(JobRefusal::MissingObservation));
        let input = JobReadback { limits_after: Some(JobLimitObservation { cpu_rate: 1999, ..limits() }), ..observed(1) };
        assert_eq!(b.compare(&input, JobStage::Running), Err(JobRefusal::ChangedReadback));
    }

    #[test]
    fn disabled_kill_on_close_breakaway_and_unknown_flags_refuse() {
        let b = budget();
        for flags in [LIMIT_FLAGS & !KILL_ON_JOB_CLOSE, LIMIT_FLAGS & !JOB_MEMORY,
                      LIMIT_FLAGS & !PROCESS_MEMORY, LIMIT_FLAGS & !ACTIVE_PROCESS,
                      LIMIT_FLAGS | 0x800, LIMIT_FLAGS | 0x1000, LIMIT_FLAGS | 0x8000_0000] {
            let mut input = observed(1);
            both(&mut input, |l| l.limit_flags = flags);
            assert_eq!(b.compare(&input, JobStage::Running), Err(JobRefusal::LimitFlags));
        }
    }

    #[test]
    fn monitoring_weights_and_changed_bounds_are_not_hard_limit_matches() {
        let b = budget();
        for flags in [0, 1, 3, 0x9, 0x11, 0xD] {
            let mut input = observed(1);
            both(&mut input, |l| l.cpu_control_flags = flags);
            assert_eq!(b.compare(&input, JobStage::Running), Err(JobRefusal::CpuMode));
        }
        for changed in [JobLimitObservation { job_commit_bytes: 1_000_001, ..limits() },
                        JobLimitObservation { process_commit_bytes: 0, ..limits() },
                        JobLimitObservation { cpu_rate: 2001, ..limits() },
                        JobLimitObservation { active_process_limit: 3, ..limits() }] {
            let mut input = observed(1);
            both(&mut input, |l| *l = changed);
            assert_eq!(b.compare(&input, JobStage::Running), Err(JobRefusal::LimitMismatch));
        }
    }

    #[test]
    fn unexpected_incomplete_or_excess_membership_refuses() {
        let b = budget();
        for input in [
            JobReadback { exact_owned_members: Some(0), ..observed(1) },
            JobReadback { membership_complete: Some(false), ..observed(1) },
            JobReadback { membership_complete: None, ..observed(1) },
            observed(3),
        ] {
            assert_eq!(b.compare(&input, JobStage::Running), Err(JobRefusal::MembershipMismatch));
        }
        assert_eq!(b.compare(&JobReadback { active_processes: None, ..observed(1) },
            JobStage::Running), Err(JobRefusal::MissingObservation));
    }
}
