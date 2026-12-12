//! Single-use Linux host memory and optional pressure observations for a local, approved inspection.
//! A host report cannot establish a process or cgroup allowance.
use super::{linux_text, ByteCapacity, ResourceSnapshot, Timed};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags, CWD, PROC_SUPER_MAGIC};
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Clone, Copy)]
enum Scope {
    Memory,
    Pressure,
    Supervisor,
}

/// The caller also bounds the wait and concurrency. A kernel read in flight
/// cannot be preempted by a cooperative deadline.
pub fn observe(deadline: Instant, cancel: &AtomicBool) -> Option<Timed<ByteCapacity>> {
    observe_host(deadline, cancel, Scope::Memory)?.host_memory
}

/// Requires confirmation covering both host memory and aggregate memory and I/O pressure.
pub fn observe_with_pressure(deadline: Instant, cancel: &AtomicBool) -> Option<ResourceSnapshot> {
    observe_host(deadline, cancel, Scope::Pressure)
}

/// Only the independent CPU supervisor needs the cumulative swap counters.
pub(crate) fn observe_for_supervisor(
    deadline: Instant,
    cancel: &AtomicBool,
) -> Option<ResourceSnapshot> {
    observe_host(deadline, cancel, Scope::Supervisor)
}

fn observe_host(
    deadline: Instant,
    cancel: &AtomicBool,
    scope: Scope,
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
    from_proc(&File::from(root), deadline, cancel, scope)
}

fn from_proc(
    root: &File,
    deadline: Instant,
    cancel: &AtomicBool,
    scope: Scope,
) -> Option<ResourceSnapshot> {
    if fstatfs(root).ok()?.f_type != PROC_SUPER_MAGIC {
        return None;
    }
    collect(scope, deadline, cancel, |name| open_report(root, name))
}

fn collect<R: std::io::Read>(
    scope: Scope,
    deadline: Instant,
    cancel: &AtomicBool,
    mut report: impl FnMut(&'static str) -> Option<R>,
) -> Option<ResourceSnapshot> {
    let mut open = |name| {
        if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
            return None;
        }
        report(name)
    };
    let pressure = !matches!(scope, Scope::Memory);
    let mut ram = open("meminfo");
    let mut memory = if pressure {
        open("pressure/memory")
    } else {
        None
    };
    let mut io = if pressure { open("pressure/io") } else { None };
    let mut vmstat = if matches!(scope, Scope::Supervisor) {
        open("vmstat")
    } else {
        None
    };
    let page_size_bytes = vmstat.as_ref().map(|_| Timed {
        observed_at: Instant::now(),
        value: rustix::param::page_size() as u64,
    });
    let readers = linux_text::HostTextReaders {
        meminfo: ram.as_mut().map(|f| f as &mut dyn std::io::Read),
        memory_pressure: memory.as_mut().map(|f| f as &mut dyn std::io::Read),
        io_pressure: io.as_mut().map(|f| f as &mut dyn std::io::Read),
        vmstat: vmstat.as_mut().map(|f| f as &mut dyn std::io::Read),
        page_size_bytes,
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
        assert!(observe_for_supervisor(start, &cancel).is_none());
        for scope in [Scope::Memory, Scope::Pressure, Scope::Supervisor] {
            assert!(from_proc(&File::open(".").unwrap(), later, &cancel, scope).is_none());
        }
        cancel.store(true, Ordering::Release);
        assert!(observe(later, &cancel).is_none());
        assert!(observe_with_pressure(later, &cancel).is_none());
        assert!(observe_for_supervisor(later, &cancel).is_none());
    }

    #[test]
    fn only_supervision_opens_swap_and_uses_the_host_page_size() {
        let names = ["meminfo", "pressure/memory", "pressure/io", "vmstat"];
        for (scope, count) in [(Scope::Memory, 1), (Scope::Pressure, 3), (Scope::Supervisor, 4)] {
            let mut opened = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(2);
            let host = collect(scope, deadline, &AtomicBool::new(false), |name| {
                opened.push(name);
                let text = match name {
                    "meminfo" => "MemTotal: 10 kB\nMemAvailable: 4 kB\n",
                    "pressure/memory" | "pressure/io" => "some avg10=1.00\nfull avg10=0.25\n",
                    "vmstat" => "pswpin 2\npswpout 3\n",
                    _ => unreachable!(),
                };
                Some(text.as_bytes())
            }).unwrap();
            assert_eq!(opened, names[..count]);
            assert_eq!(host.host_memory.unwrap().value.available_bytes, 4096);
            assert_eq!(host.pressure.is_some(), count >= 3);
            if matches!(scope, Scope::Supervisor) {
                let bytes = rustix::param::page_size() as u64;
                let swap = host.swap_traffic.unwrap().value;
                assert_eq!((swap.input_bytes, swap.output_bytes), (2 * bytes, 3 * bytes));
            } else {
                assert!(host.swap_traffic.is_none());
            }
        }
    }
}
