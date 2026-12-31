//! What an ordinary program may read about the computer. A value Windows does
//! not give is missing, never guessed. There is no processor temperature here:
//! Windows offers ordinary programs none.
use std::mem::size_of;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, FILETIME, GetLastError};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX, RelationAll,
};
use windows_sys::Win32::System::Threading::{GetActiveProcessorGroupCount, GetCurrentProcess, GetProcessAffinityMask, GetSystemTimes};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Memory {
    pub total: u64,
    /// Memory that can be handed out now without writing to disk first.
    pub available: u64,
}

pub fn memory() -> Option<Memory> {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a live structure whose length field is set.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 { return None; }
    (status.ullTotalPhys > 0 && status.ullAvailPhys <= status.ullTotalPhys)
        .then_some(Memory { total: status.ullTotalPhys, available: status.ullAvailPhys })
}

/// Processor time since the start, all processors together.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProcessorTimes { pub all: u64, pub free: u64 }

pub fn processor_times() -> Option<ProcessorTimes> {
    // With more groups (over 64 processors) Windows counts only one of them.
    // SAFETY: no arguments and no failure that matters: zero is not one.
    if unsafe { GetActiveProcessorGroupCount() } != 1 { return None; }
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: three live structures to write to.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 { return None; }
    let [idle, kernel, user] = [idle, kernel, user].map(|t| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime));
    // Kernel time includes idle time.
    Some(ProcessorTimes { all: kernel.checked_add(user)?, free: idle })
}

/// Time since the computer started. Nobody can set it, unlike the clock.
pub fn uptime() -> std::time::Duration {
    // SAFETY: no arguments and no failure.
    std::time::Duration::from_millis(unsafe { GetTickCount64() })
}

/// Whether the computer runs on mains power; `None` when Windows cannot tell.
pub fn on_mains() -> Option<bool> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: a live structure to write to.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 { return None; }
    match status.ACLineStatus { 0 => Some(false), 1 => Some(true), _ => None }
}

/// Bit masks of logical processors: those this program may use, and those of
/// each physical core and each level-3 cache.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Processors { pub allowed: u64, pub cores: Vec<u64>, pub caches: Vec<u64> }

/// Missing on a computer with more than one processor group (over 64).
pub fn processors() -> Option<Processors> {
    let (mut allowed, mut system) = (0usize, 0usize);
    // SAFETY: the pseudo handle of this program and two live values to write to.
    if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) } == 0 || allowed == 0 { return None; }
    let mut length = 0u32;
    // SAFETY: a null buffer of length zero asks for the needed length.
    if unsafe { GetLogicalProcessorInformationEx(RelationAll, std::ptr::null_mut(), &mut length) } != 0
        || unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || length > 1 << 20 { return None; }
    let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
    // SAFETY: an aligned live buffer of at least `length` bytes.
    if unsafe { GetLogicalProcessorInformationEx(RelationAll, buffer.as_mut_ptr().cast(), &mut length) } == 0 { return None; }
    let bytes: Vec<u8> = buffer.iter().flat_map(|part| part.to_ne_bytes()).collect();
    let (cores, caches) = crate::processors::snapshot(bytes.get(..length as usize)?,
        allowed as u64, system as u64)?;
    // TRIAL ONLY, never for main: a free runner has two cores with two threads each, and a
    // measurement needs three. Count every thread as a core so the rest can be tried.
    let cores = cores.iter().flat_map(|core| (0..64).map(|bit| core & (1u64 << bit)).filter(|one| *one != 0)).collect();
    Some(Processors { allowed: allowed as u64, cores, caches })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_gives_plausible_values() {
        let memory = memory().unwrap();
        assert!(memory.available > 0 && memory.total > 1 << 30, "{memory:?}");
        let before = processor_times().unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(300);
        while std::time::Instant::now() < end { std::hint::spin_loop(); }
        let after = processor_times().unwrap();
        let (all, free) = (after.all - before.all, after.free - before.free);
        assert!(all > 0 && free < all, "{all} {free}");
        let _ = on_mains();
    }

    #[test]
    fn every_processor_is_in_exactly_one_core() {
        let found = processors().unwrap();
        let mut seen = 0u64;
        for core in &found.cores {
            assert!(seen & core == 0);
            seen |= core;
        }
        assert!(found.allowed & !seen == 0);
        assert!(found.allowed.count_ones() as usize >= std::thread::available_parallelism().unwrap().get());
    }
}
