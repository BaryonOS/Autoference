//! Single-use Linux host memory observation for a local, approved inspection.
//! A host report cannot establish a process or cgroup allowance.
use super::{linux_text, ByteCapacity, Timed};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags, CWD, PROC_SUPER_MAGIC};
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// The caller also bounds the wait and concurrency. A kernel read in flight
/// cannot be preempted by a cooperative deadline.
pub fn observe(deadline: Instant, cancel: &AtomicBool) -> Option<Timed<ByteCapacity>> {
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
    from_proc(&File::from(root), deadline, cancel)
}

fn from_proc(root: &File, deadline: Instant, cancel: &AtomicBool) -> Option<Timed<ByteCapacity>> {
    if fstatfs(root).ok()?.f_type != PROC_SUPER_MAGIC
        || cancel.load(Ordering::Acquire)
        || Instant::now() >= deadline
    {
        return None;
    }
    let fd = openat2(
        root,
        "meminfo",
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS
            | ResolveFlags::NO_XDEV,
    )
    .ok()?;
    let mut file = File::from(fd);
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let sample = linux_text::read_source(
        Some(&mut file),
        linux_text::MAX_MEMINFO_BYTES,
        deadline,
        &mut || cancel.load(Ordering::Acquire),
        &mut Instant::now,
    )
    .ok()??;
    let value = linux_text::parse_meminfo(&sample.value)?;
    if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
        return None;
    }
    Some(Timed {
        observed_at: sample.observed_at,
        value,
    })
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
        assert!(from_proc(&File::open(".").unwrap(), later, &cancel).is_none());
        cancel.store(true, Ordering::Release);
        assert!(observe(later, &cancel).is_none());
    }
}
