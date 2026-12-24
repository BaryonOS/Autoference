//! The job on a real Windows. The child is this test program itself.
#![cfg(windows)]
use autoference_core::platform_windows::{
    JobBudget, JobLimitObservation, JobReadback, JobRefusal, JobScopeObservation, JobStage,
};
use autoference_windows_fs::job::{inside_another_job, JobLimits, JobSettings, OwnedJob};
use std::{
    env, fs,
    os::windows::{io::{AsRawHandle, FromRawHandle, OwnedHandle}, process::CommandExt},
    path::Path,
    process::{exit, Command},
    ptr::{null, null_mut},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::{
        Memory::{CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, PAGE_READONLY},
        Threading::{OpenProcess, WaitForSingleObject, DETACHED_PROCESS, PROCESS_SYNCHRONIZE},
    },
};

const MIB: usize = 1 << 20;
const LIMITS: JobLimits = JobLimits {
    job_commit_bytes: 128 << 20, process_commit_bytes: 96 << 20, active_processes: 2, cpu_rate: 9_000,
};
const REFUSED: i32 = 7;

fn fixture(what: &str, file: &Path) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", "child", "--nocapture"]).env("AF_JOB_CHILD", what).env("AF_JOB_FILE", file).creation_flags(DETACHED_PROCESS);
    command
}

/// Not a test by itself: the work of the child, chosen by the tests below.
#[test]
fn child() {
    let Ok(what) = env::var("AF_JOB_CHILD") else { return };
    let file = env::var_os("AF_JOB_FILE").unwrap();
    let file = Path::new(&file);
    match what.as_str() {
        "write" => fs::write(file, "ran").unwrap(),
        "allocate" => {
            let mut room = Vec::<u8>::new();
            exit(if room.try_reserve_exact(200 * MIB).is_err() { REFUSED } else { 0 });
        }
        "map" => exit(read_mapped(file)),
        "second" => exit(if fixture("wait", file).spawn().is_err() { REFUSED } else { 0 }),
        "tree" => { let _child = fixture("wait", file).spawn().unwrap(); sleep(Duration::from_secs(120)); }
        "wait" => sleep(Duration::from_secs(120)),
        other => panic!("unknown work {other}"),
    }
}

/// Reads every page of a mapped file, as llama.cpp does with a model.
fn read_mapped(path: &Path) -> i32 {
    let file = fs::File::open(path).unwrap();
    let length = file.metadata().unwrap().len() as usize;
    // SAFETY: the mapping is read-only, checked, and lives until the process ends.
    let bytes = unsafe {
        let mapping = CreateFileMappingW(file.as_raw_handle(), null(), PAGE_READONLY, 0, 0, null());
        if mapping.is_null() { return REFUSED; }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        if view.Value.is_null() { return REFUSED; }
        std::slice::from_raw_parts(view.Value.cast::<u8>(), length)
    };
    i32::from(bytes.iter().step_by(4096).any(|byte| *byte != 0))
}

fn observation(settings: JobSettings) -> JobLimitObservation {
    JobLimitObservation {
        limit_flags: settings.limit_flags, cpu_control_flags: settings.cpu_control_flags,
        job_commit_bytes: settings.limits.job_commit_bytes, process_commit_bytes: settings.limits.process_commit_bytes,
        active_process_limit: settings.limits.active_processes, cpu_rate: settings.limits.cpu_rate,
    }
}

/// The hosted computer runs the tests inside its own job, so the scope is
/// filled in here; everything else is read from Windows.
fn check(job: &OwnedJob, owned: u32, stage: JobStage) {
    let nested = inside_another_job().unwrap();
    println!("inside another job: {nested}");
    let before = observation(job.settings().unwrap());
    let members = job.members().unwrap();
    let mut seen = JobReadback {
        scope: Some(JobScopeObservation::PrivateStandaloneRetained),
        limits_before: Some(before), limits_after: Some(observation(job.settings().unwrap())),
        active_processes: Some(members.process_ids.len() as u32), exact_owned_members: Some(owned),
        membership_complete: Some(members.complete),
    };
    let budget = JobBudget::new(LIMITS.job_commit_bytes, LIMITS.process_commit_bytes, LIMITS.active_processes, LIMITS.cpu_rate).unwrap();
    assert_eq!(budget.compare(&seen, stage).unwrap().active_processes, owned);
    seen.scope = Some(JobScopeObservation::NestedOrInherited);
    assert_eq!(budget.compare(&seen, stage), Err(JobRefusal::UnsupportedScope));
}

fn end_of(job: &OwnedJob, what: &str, file: &Path) -> i32 {
    job.launch(&mut fixture(what, file)).unwrap().release().unwrap().wait().unwrap().code().unwrap()
}

/// A folder of its own for one test, removed afterwards.
struct Folder(std::path::PathBuf);
impl Folder {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("autoference-job-{}-{test}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &std::path::Path { &self.0 }
}
impl Drop for Folder {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

/// Windows may list an ended program for a moment longer.
fn wait_until_empty(job: &OwnedJob) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !job.members().unwrap().process_ids.is_empty() {
        assert!(Instant::now() < deadline, "a program stayed in the job");
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn nothing_runs_before_release() {
    let folder = Folder::new("release");
    let file = folder.path().join("ran");
    let job = OwnedJob::create(LIMITS).unwrap();
    check(&job, 0, JobStage::BeforeAssignment);

    let held = job.launch(&mut fixture("write", &file)).unwrap();
    assert!(job.owns(held.child()).unwrap());
    assert_eq!(job.members().unwrap().process_ids, [held.child().id()]);
    check(&job, 1, JobStage::Running);
    sleep(Duration::from_secs(1));
    assert!(!file.exists());

    assert!(held.release().unwrap().wait().unwrap().success());
    assert_eq!(fs::read(&file).unwrap(), b"ran");
    wait_until_empty(&job);
    check(&job, 0, JobStage::AfterCleanup);
}

#[test]
fn a_child_that_is_not_released_never_runs() {
    let folder = Folder::new("limits");
    let file = folder.path().join("ran");
    let job = OwnedJob::create(LIMITS).unwrap();
    drop(job.launch(&mut fixture("write", &file)).unwrap());
    wait_until_empty(&job);
    assert!(!file.exists());
}

#[test]
fn memory_and_process_limits_hold() {
    let folder = Folder::new("mapped");
    let file = folder.path().join("model");
    // The program's own limit under a roomy job, both limits, and then enough room.
    for (job, process, end) in [(512, 96, REFUSED), (128, 128, REFUSED), (512, 512, 0)] {
        let limits = JobLimits { job_commit_bytes: job << 20, process_commit_bytes: process << 20, ..LIMITS };
        assert_eq!(end_of(&OwnedJob::create(limits).unwrap(), "allocate", &file), end, "{limits:?}");
    }

    let alone = OwnedJob::create(JobLimits { active_processes: 1, ..LIMITS }).unwrap();
    assert_eq!(end_of(&alone, "second", &file), REFUSED);
    assert_eq!(end_of(&OwnedJob::create(LIMITS).unwrap(), "second", &file), 0);
}

/// The known gap: a mapped model is not committed memory. If this ever fails,
/// Windows counts it after all and the text in `job.rs` must change.
#[test]
fn a_mapped_file_is_outside_the_memory_limit() {
    let folder = Folder::new("closed");
    let file = folder.path().join("model");
    fs::File::create(&file).unwrap().set_len(200 * MIB as u64).unwrap();
    assert_eq!(end_of(&OwnedJob::create(LIMITS).unwrap(), "map", &file), 0);
}

#[test]
fn closing_or_stopping_the_job_ends_child_and_grandchild() {
    let folder = Folder::new("last");
    for stop in [false, true] {
        let job = OwnedJob::create(LIMITS).unwrap();
        let _child = job.launch(&mut fixture("tree", folder.path())).unwrap().release().unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let members = loop {
            let members = job.members().unwrap().process_ids;
            if members.len() == 2 { break members; }
            assert!(Instant::now() < deadline, "the grandchild did not start");
            sleep(Duration::from_millis(50));
        };
        let open: Vec<OwnedHandle> = members.iter().map(|id| {
            // SAFETY: a new handle that only allows waiting, checked before it gets an owner.
            let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, *id) };
            assert_ne!(raw, null_mut());
            unsafe { OwnedHandle::from_raw_handle(raw) }
        }).collect();
        let job = if stop { job.stop().unwrap(); Some(job) } else { drop(job); None };
        for process in open {
            // SAFETY: the handle is alive and allows waiting.
            assert_eq!(unsafe { WaitForSingleObject(process.as_raw_handle(), 10_000) }, WAIT_OBJECT_0);
        }
        drop(job);
    }
}

#[test]
fn an_empty_memory_limit_is_refused() {
    assert!(OwnedJob::create(JobLimits { process_commit_bytes: 0, ..LIMITS }).is_err());
}
