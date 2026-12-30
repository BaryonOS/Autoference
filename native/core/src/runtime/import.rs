//! ADR-009 secure import, Linux: copy a runtime that fails the strict
//! closure rules in place (soname links, group-writable files or
//! ancestors) into a fresh Autoference-owned directory. The source is only
//! read. The copy is a new closure with its own identity and no trust
//! decision: `RuntimeClosure::inspect` on it, then the explicit store call.
use super::trust::ClosureError;
use super::RuntimeError;
use rustix::fs::{mkdirat, openat, openat2, readlinkat, statat, AtFlags, FileType, Mode, OFlags, ResolveFlags};
use rustix::io::Errno;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// The imported directory (mode 0700) and its executable, both held.
pub struct ImportedRuntime {
    pub directory: File,
    pub executable: File,
}

fn refuse(error: ClosureError) -> RuntimeError {
    RuntimeError::Closure(error)
}

fn io<E>(_: E) -> RuntimeError {
    refuse(ClosureError::Io)
}

/// Copy the executable `name` of `source` and, transitively, every
/// `DT_NEEDED` library found in `source` into a new 0700 directory below
/// `destination`. A soname link is followed only to a regular file in
/// `source` (at most 8 links, no `/` in any target) and copied as a plain
/// file under the name the loader asks for. A needed name absent from
/// `source` is left to the system search path, where the mapping check
/// requires a root-owned file. Each file is created `O_EXCL` (executable
/// 0500, libraries 0400), written, synced and re-read through the held
/// descriptor; the copy must equal the bytes read. At most `max_bytes` in
/// total. On refusal the partial directory is removed.
///
/// The official llama.cpp downloads link no processor backend: the program
/// loads the best one beside it when it starts. For those builds the processor
/// and Vulkan backends are copied too, and no other (`rpc`, for one).
pub fn import_runtime(
    source: &File,
    name: &str,
    destination: &File,
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<ImportedRuntime, RuntimeError> {
    import_checked(source, name, destination, max_bytes, cancel, |_, _| Ok(())).map(|(copy, ())| copy)
}

/// Keep the new copy only if the caller's inspection also succeeds.
pub fn import_checked<T>(
    source: &File,
    name: &str,
    destination: &File,
    max_bytes: u64,
    cancel: &AtomicBool,
    inspect: impl FnOnce(&File, &File) -> Result<T, RuntimeError>,
) -> Result<(ImportedRuntime, T), RuntimeError> {
    stage_checked(source, name, destination, max_bytes, cancel, inspect).map(|(copy, checked)| (copy.keep(), checked))
}

/// A fresh Linux import awaiting a decision. Never constructed for a restored copy.
pub struct StagedRuntime {
    runtime: Option<ImportedRuntime>,
    parent: File,
    folder: String,
    written: Vec<(String, File)>,
}

impl StagedRuntime {
    pub fn keep(mut self) -> ImportedRuntime {
        self.runtime.take().expect("a staged copy is consumed once")
    }
}

impl Drop for StagedRuntime {
    fn drop(&mut self) {
        if let Some(copy) = &self.runtime {
            discard(&self.parent, &self.folder, &copy.directory, &self.written);
        }
    }
}

// Only unlink our own entries relative to the pinned directories. Leave
// substitutions, additional files and anything we cannot verify alone.
fn discard(parent: &File, folder: &str, directory: &File, written: &[(String, File)]) {
    let matches = |base: &File, name: &str, held: &File| {
        let Ok(current) = statat(base, name, AtFlags::SYMLINK_NOFOLLOW) else { return false };
        let Ok(original) = rustix::fs::fstat(held) else { return false };
        (current.st_dev, current.st_ino) == (original.st_dev, original.st_ino)
    };
    if !matches(parent, folder, directory) { return; }
    for (name, file) in written {
        if matches(directory, name, file) {
            let _ = rustix::fs::unlinkat(directory, name.as_str(), AtFlags::empty());
        }
    }
    if matches(parent, folder, directory) {
        let _ = rustix::fs::unlinkat(parent, folder, AtFlags::REMOVEDIR);
    }
}

/// Defer retention until the caller accepts the inspected copy.
pub fn stage_checked<T>(
    source: &File,
    name: &str,
    destination: &File,
    max_bytes: u64,
    cancel: &AtomicBool,
    inspect: impl FnOnce(&File, &File) -> Result<T, RuntimeError>,
) -> Result<(StagedRuntime, T), RuntimeError> {
    let parent = destination.try_clone().map_err(io)?;
    let mut random = [0u8; 8];
    rustix::rand::getrandom(&mut random, rustix::rand::GetRandomFlags::empty()).map_err(io)?;
    let folder = format!("runtime-{}", random.iter().map(|b| format!("{b:02x}")).collect::<String>());
    mkdirat(destination, folder.as_str(), Mode::from_raw_mode(0o700)).map_err(io)?;
    let directory = openat2(
        destination,
        folder.as_str(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
    .map(File::from)
    .map_err(io)
    .inspect_err(|_| {
        let _ = rustix::fs::unlinkat(destination, folder.as_str(), AtFlags::REMOVEDIR);
    })?;
    let mut written = Vec::new();
    let copied = copy_closure(source, name, &directory, &mut written, max_bytes, cancel)
        .and_then(|executable| {
            directory.sync_all().map_err(io)?;
            let checked = inspect(&directory, &executable)?;
            Ok((executable, checked))
        });
    let (executable, checked) = copied.inspect_err(|_| discard(&parent, &folder, &directory, &written))?;
    let runtime = Some(ImportedRuntime { directory, executable });
    Ok((StagedRuntime { runtime, parent, folder, written }, checked))
}

fn copy_closure(
    source: &File,
    name: &str,
    directory: &File,
    written: &mut Vec<(String, File)>,
    mut budget: u64,
    cancel: &AtomicBool,
) -> Result<File, RuntimeError> {
    let mut queue = VecDeque::from([name.to_owned()]);
    let mut linked_only = true;
    loop {
        // Only once the linked libraries are known.
        if queue.is_empty() && std::mem::take(&mut linked_only) {
            let linked = |library: &str| written.iter().any(|(name, _)| name.starts_with(library));
            if linked("libggml.so") && !linked("libggml-cpu") {
                queue.extend(loadable_backends(source)?);
            }
        }
        let Some(wanted) = queue.pop_front() else { break };
        if written.iter().any(|(name, _)| name == &wanted) {
            continue;
        }
        if cancel.load(Ordering::Acquire) {
            return Err(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Cancelled));
        }
        let Some(mut file) = resolve(source, &wanted)? else {
            if wanted == name {
                return Err(refuse(ClosureError::ExecutableNotMember));
            }
            continue; // A system library.
        };
        let mut bytes = Vec::new();
        (&mut file).take(budget.saturating_add(1)).read_to_end(&mut bytes).map_err(io)?;
        budget = budget.checked_sub(bytes.len() as u64).ok_or(refuse(ClosureError::Io))?;
        queue.extend(needed(&bytes)?);
        let mode = if wanted == name { 0o500 } else { 0o400 };
        let fd = openat(directory, wanted.as_str(), OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::from_raw_mode(mode))
            .map_err(io)?;
        written.push((wanted, File::from(fd)));
        let copy = &mut written.last_mut().unwrap().1;
        copy.write_all(&bytes).map_err(io)?;
        copy.sync_all().map_err(io)?;
        copy.seek(SeekFrom::Start(0)).map_err(io)?;
        let mut back = Vec::with_capacity(bytes.len());
        copy.read_to_end(&mut back).map_err(io)?;
        if back != bytes {
            return Err(refuse(ClosureError::Changed));
        }
    }
    openat(directory, name, OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty()).map(File::from).map_err(io)
}

/// The names in `source` a build with loadable backends looks for beside itself.
fn loadable_backends(source: &File) -> Result<Vec<String>, RuntimeError> {
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(source).map_err(io)? {
        let entry = entry.map_err(io)?;
        let Ok(name) = entry.file_name().to_str() else { continue };
        if name.ends_with(".so") && ["libggml-cpu", "libggml-vulkan"].iter().any(|backend| name.starts_with(backend)) {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// `name` in `source`, following soname links that stay in `source`, as an
/// open regular file; `None` if `name` does not exist there.
fn resolve(source: &File, name: &str) -> Result<Option<File>, RuntimeError> {
    let escapes = || refuse(ClosureError::LinkEscapes);
    let mut current = name.to_owned();
    for hop in 0..=8 {
        if current.is_empty() || current.contains('/') || current == "." || current == ".." {
            return Err(escapes());
        }
        let stat = match statat(source, current.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(Errno::NOENT) if hop == 0 => return Ok(None),
            Err(_) => return Err(escapes()),
        };
        match FileType::from_raw_mode(stat.st_mode) {
            FileType::Symlink => {
                let target = readlinkat(source, current.as_str(), Vec::new()).map_err(|_| escapes())?;
                current = target.into_string().map_err(|_| refuse(ClosureError::InvalidName))?;
            }
            FileType::RegularFile => {
                let fd = openat2(
                    source,
                    current.as_str(),
                    OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                    Mode::empty(),
                    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
                )
                .map_err(|_| refuse(ClosureError::Changed))?;
                let opened = rustix::fs::fstat(&fd).map_err(|_| refuse(ClosureError::Io))?;
                if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile
                    || (opened.st_dev, opened.st_ino) != (stat.st_dev, stat.st_ino)
                {
                    return Err(refuse(ClosureError::Changed));
                }
                return Ok(Some(File::from(fd)));
            }
            _ => return Err(refuse(ClosureError::Io)),
        }
    }
    Err(escapes())
}

/// The `DT_NEEDED` names of a 64-bit little-endian ELF image; none for a
/// static image. Every offset is bounds-checked; anything else refuses.
fn needed(elf: &[u8]) -> Result<Vec<String>, RuntimeError> {
    let bad = || refuse(ClosureError::NotElf);
    let at = |base: u64, add: u64| base.checked_add(add).ok_or_else(bad);
    let read = |offset: u64, len: usize| -> Result<&[u8], RuntimeError> {
        let start = usize::try_from(offset).map_err(|_| bad())?;
        elf.get(start..start.checked_add(len).ok_or_else(bad)?).ok_or_else(bad)
    };
    let u16_at = |offset| read(offset, 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |offset| read(offset, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let u64_at = |offset| read(offset, 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default()));
    if elf.get(..6) != Some(&[0x7f, b'E', b'L', b'F', 2, 1][..]) {
        return Err(bad());
    }
    let (table, size, count) = (u64_at(0x20)?, u64::from(u16_at(0x36)?), u64::from(u16_at(0x38)?));
    if size < 56 {
        return Err(bad());
    }
    // (type, file offset, virtual address, file size) of each program header.
    let headers = (0..count)
        .map(|i| {
            let header = at(table, i * size)?;
            Ok((u32_at(header)?, u64_at(at(header, 8)?)?, u64_at(at(header, 16)?)?, u64_at(at(header, 32)?)?))
        })
        .collect::<Result<Vec<_>, RuntimeError>>()?;
    let Some(&(_, dynamic, _, length)) = headers.iter().find(|header| header.0 == 2) else {
        return Ok(Vec::new());
    };
    let (mut strtab, mut names) = (None, Vec::new());
    for entry in (0..length / 16).map(|i| at(dynamic, i * 16)) {
        let entry = entry?;
        match (u64_at(entry)?, u64_at(at(entry, 8)?)?) {
            (0, _) => break,
            (1, name) => names.push(name),
            (5, address) => strtab = Some(address),
            _ => {}
        }
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let strtab = strtab.ok_or_else(bad)?;
    let &(_, offset, address, _) = headers
        .iter()
        .find(|header| header.0 == 1 && header.2 <= strtab && strtab - header.2 < header.3)
        .ok_or_else(bad)?;
    let base = at(offset, strtab - address)?;
    names
        .into_iter()
        .map(|name| {
            let start = usize::try_from(at(base, name)?).map_err(|_| bad())?;
            let tail = elf.get(start..).ok_or_else(bad)?;
            let end = tail.iter().position(|&b| b == 0).ok_or_else(bad)?;
            String::from_utf8(tail[..end].to_vec()).map_err(|_| bad())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needed_names_come_from_this_binary_and_truncation_refuses() {
        let own = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let names = needed(&own).unwrap();
        assert!(names.iter().any(|name| name.starts_with("libc.so")), "{names:?}");
        let not_elf = Err(refuse(ClosureError::NotElf));
        assert_eq!(needed(b"#!/bin/sh\n"), not_elf);
        for cut in [5, 0x30, 0x40, 0x200] {
            assert_eq!(needed(&own[..cut]), not_elf, "cut at {cut}");
        }
    }
}
