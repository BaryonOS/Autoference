//! Single-use Linux host memory and optional pressure observations for a local, approved inspection.
//! A host report cannot establish a process or cgroup allowance.
use super::{linux_text, ByteCapacity, ResourceSnapshot, Timed};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags, CWD, PROC_SUPER_MAGIC};
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// The caller also bounds the wait and concurrency. A kernel read in flight
/// cannot be preempted by a cooperative deadline.
pub fn observe(deadline: Instant, cancel: &AtomicBool) -> Option<Timed<ByteCapacity>> {
    observe_host(deadline, cancel, false)?.host_memory
}

/// Requires confirmation covering both host memory and aggregate memory and I/O pressure.
pub fn observe_with_pressure(deadline: Instant, cancel: &AtomicBool) -> Option<ResourceSnapshot> {
    observe_host(deadline, cancel, true)
}

fn observe_host(
    deadline: Instant,
    cancel: &AtomicBool,
    pressure: bool,
) -> Option<ResourceSnapshot> {
    if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
        return None;
    }
    let root = openat2(
        CWD,
        "/proc",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
    .ok()?;
    from_proc(&File::from(root), deadline, cancel, pressure)
}

fn from_proc(
    root: &File,
    deadline: Instant,
    cancel: &AtomicBool,
    pressure: bool,
) -> Option<ResourceSnapshot> {
    if fstatfs(root).ok()?.f_type != PROC_SUPER_MAGIC {
        return None;
    }
    let open = |name| {
        if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
            return None;
        }
        open_report(root, name)
    };
    let mut ram = open("meminfo");
    let mut memory = if pressure {
        open("pressure/memory")
    } else {
        None
    };
    let mut io = if pressure { open("pressure/io") } else { None };
    let readers = linux_text::HostTextReaders {
        meminfo: ram.as_mut().map(|f| f as &mut dyn std::io::Read),
        memory_pressure: memory.as_mut().map(|f| f as &mut dyn std::io::Read),
        io_pressure: io.as_mut().map(|f| f as &mut dyn std::io::Read),
        ..Default::default()
    };
    linux_text::collect_host_with_clock(
        readers,
        deadline,
        &mut || cancel.load(Ordering::Acquire),
        &mut Instant::now,
    )
    .ok()
}

fn open_report(root: &File, name: &str) -> Option<File> {
    let fd = openat2(
        root,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS
            | ResolveFlags::NO_XDEV,
    )
    .ok()?;
    let file = File::from(fd);
    file.metadata().ok()?.is_file().then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn refuses_expired_cancelled_and_non_proc_sources() {
        let start = Instant::now();
        let later = start + Duration::from_secs(2);
        let cancel = AtomicBool::new(false);
        assert!(observe(start, &cancel).is_none());
        assert!(observe_with_pressure(start, &cancel).is_none());
        assert!(from_proc(&File::open(".").unwrap(), later, &cancel, true).is_none());
        cancel.store(true, Ordering::Release);
        assert!(observe(later, &cancel).is_none());
        assert!(observe_with_pressure(later, &cancel).is_none());
    }
}
