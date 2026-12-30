//! ADR-009 secure import, Windows: copy a program and the libraries it loads
//! from its own folder into a new folder that only this user can open. The
//! source is only read. The copy has its own identity and no trust decision.
use super::{pe, trust::ClosureError, RuntimeError};
use autoference_windows_fs::program::RemovalTarget;
use autoference_contracts::file_identity::IdentityError;
use std::collections::{BTreeMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const FILE_SHARE_READ: u32 = 1;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

/// The folder of the copy and its program, both held.
pub struct ImportedRuntime {
    pub directory: File,
    pub executable: File,
}

/// As many as the content check takes.
const MAX_FILES: usize = 128;

fn refuse(error: ClosureError) -> RuntimeError {
    RuntimeError::Closure(error)
}

fn io<E>(_: E) -> RuntimeError {
    refuse(ClosureError::Io)
}

/// Open a regular file to read, never through a link, so that nobody can write
/// or delete it while it is open.
pub fn open_fixed(path: &Path) -> Result<File, RuntimeError> {
    let file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path).map_err(io)?;
    let found = file.metadata().map_err(io)?;
    if found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(refuse(ClosureError::Symlink));
    }
    if !found.is_file() { return Err(io(())); }
    Ok(file)
}

/// `open_fixed` for a file that is already open: `path` must still be that file.
pub(crate) fn open_fixed_again(held: &File, path: &Path) -> Result<File, RuntimeError> {
    let file = open_fixed(path)?;
    if !autoference_windows_fs::program::same_file(held, &file).map_err(io)? {
        return Err(RuntimeError::Identity(IdentityError::Changed));
    }
    Ok(file)
}

/// Copy the program `name` of the folder `source` and, transitively, every
/// library it names that lies beside it into a new folder below `destination`,
/// a held private folder. A library that is not there is left to Windows. A
/// build that loads its processor backend when it starts gets those copied too,
/// and no other. At most `max_bytes` in total. On refusal cleanup is
/// best effort for verified entries. Returns the new folder, held, and its path; inspect it next.
pub fn import_runtime(
    source: &Path,
    name: &str,
    destination: &Path,
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<(File, PathBuf), RuntimeError> {
    import_checked(source, name, destination, max_bytes, cancel, |_, _| Ok(()))
        .map(|(held, folder, ())| (held, folder))
}

/// Keep the new copy only if the caller's inspection also succeeds.
pub fn import_checked<T>(
    source: &Path,
    name: &str,
    destination: &Path,
    max_bytes: u64,
    cancel: &AtomicBool,
    inspect: impl FnOnce(&File, &Path) -> Result<T, RuntimeError>,
) -> Result<(File, PathBuf, T), RuntimeError> {
    let mut stage = stage_folder(source, name, destination, max_bytes, cancel)?;
    let checked = inspect(stage.directory(), &stage.path)?;
    Ok((stage.keep(), std::mem::take(&mut stage.path), checked))
}

/// Close the executable before discarding the private folder on refusal.
pub struct StagedRuntime {
    executable: File,
    folder: StagedFolder,
}

impl StagedRuntime {
    pub fn keep(mut self) -> ImportedRuntime {
        ImportedRuntime { directory: self.folder.keep(), executable: self.executable }
    }
}

/// Retain the inspected copy only after a successful trust grant.
pub fn stage_checked<T>(
    source: &Path,
    name: &str,
    destination: &Path,
    max_bytes: u64,
    cancel: &AtomicBool,
    inspect: impl FnOnce(&File, &Path) -> Result<(File, T), RuntimeError>,
) -> Result<(StagedRuntime, T), RuntimeError> {
    let folder = stage_folder(source, name, destination, max_bytes, cancel)?;
    let (executable, checked) = inspect(folder.directory(), &folder.path)?;
    Ok((StagedRuntime { executable, folder }, checked))
}

struct StagedFolder {
    held: Option<(File, RemovalTarget)>,
    path: PathBuf,
    copied: Vec<(String, RemovalTarget)>,
}

impl StagedFolder {
    fn directory(&self) -> &File { &self.held.as_ref().expect("pending import").0 }
    fn keep(&mut self) -> File { self.held.take().expect("pending import").0 }
}

impl Drop for StagedFolder {
    fn drop(&mut self) {
        let Some((held, folder)) = self.held.take() else { return };
        for (name, target) in self.copied.drain(..) {
            let _ = target.discard(&self.path.join(name));
        }
        drop(held);
        let _ = folder.discard(&self.path);
    }
}

fn stage_folder(
    source: &Path, name: &str, destination: &Path, max_bytes: u64, cancel: &AtomicBool,
) -> Result<StagedFolder, RuntimeError> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(io)?;
    let folder = destination.join(format!("runtime-{:016x}", u64::from_le_bytes(random)));
    let (held, path) = autoference_windows_fs::create_private_folder(&folder).map_err(super::trust::private_folder_error)?;
    let target = RemovalTarget::capture(&held, &path).map_err(io)?;
    let mut stage = StagedFolder { held: Some((held, target)), path, copied: Vec::new() };
    copy_closure(source, name, &stage.path, max_bytes, cancel, &mut stage.copied)?;
    Ok(stage)
}

fn copy_closure(source: &Path, name: &str, folder: &Path, mut budget: u64, cancel: &AtomicBool,
    copied: &mut Vec<(String, RemovalTarget)>) -> Result<(), RuntimeError> {
    // Windows ignores case in names, so a library is found by its lower-case name.
    let mut beside = BTreeMap::new();
    for entry in std::fs::read_dir(source).map_err(io)? {
        if let Ok(found) = entry.map_err(io)?.file_name().into_string() {
            beside.insert(found.to_ascii_lowercase(), found);
        }
    }
    let name = name.to_ascii_lowercase();
    if !beside.contains_key(&name) { return Err(refuse(ClosureError::ExecutableNotMember)); }
    let mut queue = VecDeque::from([name]);
    let mut linked_only = true;
    loop {
        // Only once the linked libraries are known.
        if queue.is_empty() && std::mem::take(&mut linked_only) {
            let linked = |library: &str| copied.iter().any(|(name, _)| name.starts_with(library));
            if linked("ggml.dll") && !linked("ggml-cpu") {
                queue.extend(beside.keys().filter(|name| name.starts_with("ggml-cpu") && name.ends_with(".dll")).cloned());
            }
        }
        let Some(wanted) = queue.pop_front() else { return Ok(()) };
        if cancel.load(Ordering::Acquire) { return Err(RuntimeError::Identity(IdentityError::Cancelled)); }
        if copied.iter().any(|(name, _)| name == &wanted) { continue; }
        let Some(found) = beside.get(&wanted) else { continue };  // A library of Windows itself.
        if copied.len() == MAX_FILES { return Err(refuse(ClosureError::Io)); }
        let mut bytes = Vec::new();
        open_fixed(&source.join(found))?.take(budget.saturating_add(1)).read_to_end(&mut bytes).map_err(io)?;
        budget = budget.checked_sub(bytes.len() as u64).ok_or(io(()))?;
        queue.extend(pe::needed(&bytes)?.iter().map(|name| name.to_ascii_lowercase()));
        let target = folder.join(&wanted);  // One spelling, one identity.
        let mut copy = OpenOptions::new().write(true).create_new(true).share_mode(0).open(&target).map_err(io)?;
        copied.push((wanted, RemovalTarget::capture(&copy, &target).map_err(io)?));
        copy.write_all(&bytes).and_then(|()| copy.sync_all()).map_err(io)?;
        drop(copy);
        let mut back = Vec::with_capacity(bytes.len());
        open_fixed(&target)?.read_to_end(&mut back).map_err(io)?;
        if back != bytes { return Err(refuse(ClosureError::Changed)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::trust::{private_folder_at, RuntimeClosure};
    use pe::image;
    use std::fs;
    use std::time::{Duration, Instant};

    const NEVER: AtomicBool = AtomicBool::new(false);

    struct Folder(PathBuf);
    impl Folder {
        fn new(test: &str) -> Self {
            let path = std::env::temp_dir().join(format!("autoference-import-{}-{test}", std::process::id()));
            fs::create_dir_all(path.join("source")).unwrap();
            Self(path)
        }
        fn put(&self, name: &str, bytes: &[u8]) { fs::write(self.0.join("source").join(name), bytes).unwrap(); }
        fn import(&self, max_bytes: u64) -> Result<(File, PathBuf), RuntimeError> {
            let (_held, own) = private_folder_at(&self.0.join("own")).unwrap();
            import_runtime(&self.0.join("source"), "llama-server.exe", &own, max_bytes, &NEVER)
        }
        fn copies(&self) -> usize { fs::read_dir(self.0.join("own")).unwrap().count() }
    }
    impl Drop for Folder {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
    fn inspect(copy: (File, PathBuf)) -> Result<RuntimeClosure, RuntimeError> {
        RuntimeClosure::inspect_copy(copy.0, copy.1, "llama-server.exe", 1 << 20, Instant::now() + Duration::from_secs(60), &NEVER)
    }

    #[test]
    fn only_a_confirmed_stage_survives_and_replacements_are_preserved() {
        let folder = Folder::new("trust-stage");
        let program = "llama-server.exe";
        folder.put(program, &image(&["llama.dll"], &[]));
        folder.put("llama.dll", &image(&[], &[]));
        let source = folder.0.join("source");
        let (_held, own) = private_folder_at(&folder.0.join("own")).unwrap();
        let stage = || stage_checked(&source, program, &own, 1 << 20, &NEVER, |directory, path| {
            let closure = inspect((directory.try_clone().map_err(io)?, path.to_owned()))?;
            Ok((open_fixed(&path.join(program))?, closure.identity().to_owned()))
        }).unwrap();
        let (first, identity) = stage();
        let accepted = first.folder.path.clone();
        let kept = first.keep();
        let (second, repeated) = stage();
        assert_eq!(identity, repeated);
        assert_eq!(folder.copies(), 2);
        drop(second);
        assert_eq!(folder.copies(), 1);
        assert!(open_fixed_again(&kept.executable, &accepted.join(program)).is_ok());
        assert_eq!(names(&source), ["llama-server.exe", "llama.dll"]);

        let (changed, _) = stage();
        let path = changed.folder.path.clone();
        fs::rename(path.join("llama.dll"), path.join("moved.dll")).unwrap();
        fs::write(path.join("llama.dll"), b"replacement").unwrap();
        drop(changed);
        assert_eq!(names(&path), ["llama.dll", "moved.dll"]);
        assert_eq!(fs::read(path.join("llama.dll")).unwrap(), b"replacement");
    }

    #[test]
    fn the_program_its_libraries_and_processor_backends_are_copied_and_no_other() {
        let folder = Folder::new("whole");
        folder.put("llama-server.exe", &image(&["LLAMA.dll", "KERNEL32.dll"], &[]));
        folder.put("llama.dll", &image(&["ggml.dll"], &["late.dll"]));
        for name in ["ggml.dll", "late.dll", "ggml-cpu-x64.dll", "ggml-rpc.dll", "ggml-vulkan.dll", "unused.dll"] {
            folder.put(name, &image(&[], &[]));
        }
        let copy = folder.import(1 << 20).unwrap();
        let path = copy.1.clone();
        assert_eq!(names(&path), ["ggml-cpu-x64.dll", "ggml.dll", "late.dll", "llama-server.exe", "llama.dll"]);
        let mut closure = inspect(copy).unwrap();
        // The same content in another copy is the same runtime.
        let again = inspect(folder.import(1 << 20).unwrap()).unwrap();
        assert_eq!(closure.identity(), again.identity());
        assert_ne!(closure.executable_sha256(), "");

        // While it is held nobody can change, replace or remove a file, and an added one is seen.
        let deadline = Instant::now() + Duration::from_secs(60);
        assert_eq!(closure.recheck(deadline, &NEVER), Ok(()));
        assert!(fs::write(path.join("llama.dll"), b"other").is_err());
        assert!(fs::remove_file(path.join("llama.dll")).is_err());
        assert!(fs::rename(path.join("llama.dll"), path.join("other.dll")).is_err());
        fs::write(path.join("added.dll"), b"added").unwrap();
        assert_eq!(closure.recheck(deadline, &NEVER), Err(refuse(ClosureError::Changed)));
    }

    #[test]
    fn a_refusal_leaves_no_copy_behind() {
        let folder = Folder::new("refused");
        assert_eq!(folder.import(1 << 20).err(), Some(refuse(ClosureError::ExecutableNotMember)));
        let program = image(&["llama.dll"], &[]);
        folder.put("llama-server.exe", &program);
        folder.put("llama.dll", b"not a library");
        assert_eq!(folder.import(1 << 20).err(), Some(refuse(ClosureError::NotElf)));
        folder.put("llama.dll", &image(&[], &[]));
        assert_eq!(folder.import(program.len() as u64).err(), Some(refuse(ClosureError::Io)));
        assert_eq!(folder.copies(), 0);
        let (_, imported) = folder.import(1 << 20).unwrap();
        assert!(autoference_windows_fs::create_private_folder(&imported).is_err());
        assert_eq!(fs::read(imported.join("llama-server.exe")).unwrap(), program);
    }

    #[test]
    fn a_stop_too_many_files_and_a_link_are_refused_and_spelling_does_not_matter() {
        let folder = Folder::new("limits");
        folder.put("llama-server.exe", &image(&["LLAMA.dll"], &[]));
        folder.put("Llama.DLL", &image(&[], &[]));
        let first = inspect(folder.import(1 << 20).unwrap()).unwrap();
        fs::remove_file(folder.0.join("source").join("Llama.DLL")).unwrap();
        folder.put("llama.dll", &image(&[], &[]));
        assert_eq!(first.identity(), inspect(folder.import(1 << 20).unwrap()).unwrap().identity());

        let (_held, own) = private_folder_at(&folder.0.join("stopped")).unwrap();
        let stopped = import_runtime(&folder.0.join("source"), "llama-server.exe", &own, 1 << 20, &AtomicBool::new(true));
        assert_eq!(stopped.err(), Some(RuntimeError::Identity(IdentityError::Cancelled)));
        assert_eq!(names(&own).len(), 0);

        let many: Vec<_> = (0..MAX_FILES).map(|i| format!("{i}.dll")).collect();
        for name in &many { folder.put(name, &image(&[], &[])); }
        folder.put("llama-server.exe", &image(&many.iter().map(String::as_str).collect::<Vec<_>>(), &[]));
        assert_eq!(folder.import(1 << 24).err(), Some(refuse(ClosureError::Io)));

        let link = folder.0.join("source").join("linked.dll");
        std::os::windows::fs::symlink_file(folder.0.join("source").join("0.dll"), &link).unwrap();
        folder.put("llama-server.exe", &image(&["linked.dll"], &[]));
        assert_eq!(folder.import(1 << 20).err(), Some(refuse(ClosureError::Symlink)));
    }

    #[test]
    fn a_folder_open_to_others_or_with_a_folder_in_it_is_not_a_runtime() {
        let folder = Folder::new("open");
        folder.put("llama-server.exe", &image(&[], &[]));
        assert_eq!(private_folder_at(&folder.0.join("source")).err(), Some(refuse(ClosureError::NotPrivate)));
        let copy = folder.import(1 << 20).unwrap();
        fs::create_dir(copy.1.join("inner")).unwrap();
        assert_eq!(inspect(copy).err(), Some(refuse(ClosureError::Io)));
    }

    #[test]
    fn another_file_in_the_place_of_the_chosen_one_is_refused() {
        let folder = Folder::new("again");
        folder.put("model.gguf", b"chosen");
        let path = folder.0.join("source").join("model.gguf");
        let held = File::open(&path).unwrap();
        assert!(open_fixed_again(&held, &path).is_ok());
        fs::rename(&path, path.with_extension("old")).unwrap();
        folder.put("model.gguf", b"chosen");
        assert_eq!(open_fixed_again(&held, &path).unwrap_err(), RuntimeError::Identity(IdentityError::Changed));
    }
}
