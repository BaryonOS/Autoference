//! P03.1: one private Windows job that owns a run. Its limits hold before the
//! first instruction of the child, and closing the job ends every member.
//!
//! The memory limits count committed memory. A model that is mapped from its
//! file is not part of that, so a caller needs its own check of free memory.
use std::{
    io,
    mem::size_of,
    os::windows::{
        io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
        process::{ChildExt, CommandExt},
    },
    process::{Child, Command},
    ptr::{from_mut, from_ref, null},
};
use windows_sys::Win32::System::{
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectBasicProcessIdList,
        JobObjectCpuRateControlInformation, JobObjectExtendedLimitInformation,
        QueryInformationJobObject, SetInformationJobObject, TerminateJobObject, JOBOBJECTINFOCLASS,
        JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    },
    Threading::{GetCurrentProcess, ResumeThread, CREATE_SUSPENDED, DETACHED_PROCESS},
};

/// With more members than this, reading the list fails.
const MAX_MEMBERS: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobLimits {
    pub job_commit_bytes: u64,
    pub process_commit_bytes: u64,
    pub active_processes: u32,
    /// Processor time in parts per 10,000, of the whole computer or, inside
    /// another job, of what that job may use.
    pub cpu_rate: u32,
}

/// What Windows reports about the job, not what was asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobSettings {
    pub limit_flags: u32,
    pub cpu_control_flags: u32,
    pub limits: JobLimits,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JobMembers {
    pub process_ids: Vec<u32>,
    pub complete: bool,
}

#[derive(Debug)]
pub struct OwnedJob(OwnedHandle);

fn done(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// True when this program already runs inside a job of somebody else, whose
/// limits then also hold for every job made here.
pub fn inside_another_job() -> io::Result<bool> {
    let mut inside = 0;
    // SAFETY: the pseudo handle needs no closing, and the answer is a live local.
    done(unsafe { IsProcessInJob(GetCurrentProcess(), std::ptr::null_mut(), &mut inside) })?;
    Ok(inside != 0)
}

impl OwnedJob {
    /// The job has no name, and no child inherits its handle.
    pub fn create(limits: JobLimits) -> io::Result<Self> {
        let size = |bytes: u64| usize::try_from(bytes).ok().filter(|bytes| *bytes != 0)
            .ok_or(io::ErrorKind::InvalidInput);
        // SAFETY: null asks for default security and no name.
        let raw = unsafe { CreateJobObjectW(null(), null()) };
        if raw.is_null() { return Err(io::Error::last_os_error()); }
        // SAFETY: the new handle has no other owner.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });

        let mut extended = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        extended.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_JOB_MEMORY
            | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        extended.BasicLimitInformation.ActiveProcessLimit = limits.active_processes;
        extended.ProcessMemoryLimit = size(limits.process_commit_bytes)?;
        extended.JobMemoryLimit = size(limits.job_commit_bytes)?;
        job.set(JobObjectExtendedLimitInformation, &extended)?;

        let mut cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
        cpu.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
        cpu.Anonymous.CpuRate = limits.cpu_rate;
        job.set(JobObjectCpuRateControlInformation, &cpu)?;
        Ok(job)
    }

    /// Starts the command without letting it run: it is a member of the job
    /// before it can execute anything. Check the job, then release the child.
    /// This replaces creation flags of the command, so do not use it again elsewhere.
    ///
    /// The child gets no console: Windows would add a console program to the job.
    ///
    /// If this program is killed between creating the child and
    /// adding it to the job, a child that never
    /// ran and never will can stay behind.
<<<<<<< HEAD
    ///
    /// The child inherits every handle this program holds as inheritable; see
    /// `program::keep_own_streams`.
=======
>>>>>>> origin/main
    pub fn launch(&self, command: &mut Command) -> io::Result<HeldChild> {
        let held = HeldChild(Some(command.creation_flags(CREATE_SUSPENDED | DETACHED_PROCESS).spawn()?));
        // SAFETY: both handles are alive during the call.
        done(unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), held.child().as_raw_handle()) })?;
        Ok(held)
    }

    pub fn settings(&self) -> io::Result<JobSettings> {
        let mut extended = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        self.query(JobObjectExtendedLimitInformation, &mut extended)?;
        let mut cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
        self.query(JobObjectCpuRateControlInformation, &mut cpu)?;
        Ok(JobSettings {
            limit_flags: extended.BasicLimitInformation.LimitFlags,
            cpu_control_flags: cpu.ControlFlags,
            limits: JobLimits {
                job_commit_bytes: extended.JobMemoryLimit as u64,
                process_commit_bytes: extended.ProcessMemoryLimit as u64,
                active_processes: extended.BasicLimitInformation.ActiveProcessLimit,
                // SAFETY: every bit pattern of this union is a valid number.
                cpu_rate: unsafe { cpu.Anonymous.CpuRate },
            },
        })
    }

    pub fn members(&self) -> io::Result<JobMembers> {
        /// JOBOBJECT_BASIC_PROCESS_ID_LIST with room for the whole list.
        #[repr(C)]
        struct List { assigned: u32, listed: u32, ids: [usize; MAX_MEMBERS] }
        let mut list = List { assigned: 0, listed: 0, ids: [0; MAX_MEMBERS] };
        self.query(JobObjectBasicProcessIdList, &mut list)?;
        let listed = (list.listed as usize).min(MAX_MEMBERS);
        Ok(JobMembers {
            process_ids: list.ids[..listed].iter().map(|id| *id as u32).collect(),
            complete: list.assigned == list.listed,
        })
    }

    pub fn owns(&self, process: &impl AsHandle) -> io::Result<bool> {
        let mut inside = 0;
        // SAFETY: both handles are alive during the call, and the answer is a live local.
        done(unsafe { IsProcessInJob(process.as_handle().as_raw_handle(), self.0.as_raw_handle(), &mut inside) })?;
        Ok(inside != 0)
    }

    /// Ends every member at once. Closing the job does the same.
    pub fn stop(&self) -> io::Result<()> {
        // SAFETY: the job handle is alive.
        done(unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) })
    }

    fn set<T>(&self, class: JOBOBJECTINFOCLASS, value: &T) -> io::Result<()> {
        // SAFETY: `value` is the structure of this class and is only read, for its own size.
        done(unsafe { SetInformationJobObject(self.0.as_raw_handle(), class, from_ref(value).cast(), size_of::<T>() as u32) })
    }

    fn query<T>(&self, class: JOBOBJECTINFOCLASS, value: &mut T) -> io::Result<()> {
        // SAFETY: `value` is the structure of this class and Windows writes at most its own size.
        done(unsafe { QueryInformationJobObject(self.0.as_raw_handle(), class, from_mut(value).cast(),
            size_of::<T>() as u32, std::ptr::null_mut()) })
    }
}

/// A child that has not run yet. Dropping it ends the child.
#[derive(Debug)]
pub struct HeldChild(Option<Child>);

impl HeldChild {
    pub fn child(&self) -> &Child { self.0.as_ref().expect("held until release") }

    /// Lets the child run.
    pub fn release(mut self) -> io::Result<Child> {
        // SAFETY: the child keeps its main thread handle alive during the call.
        let suspended = unsafe { ResumeThread(self.child().main_thread_handle().as_raw_handle()) };
        match suspended {
            1 => Ok(self.0.take().expect("held until release")),
            u32::MAX => Err(io::Error::last_os_error()),
            _ => Err(io::Error::other("the child was not held as expected")),
        }
    }
}

impl Drop for HeldChild {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
