//! The model, the runtime copy and the last comparison the person used, so a
//! restart does not ask for them again. One file in Autoference's private
//! folder on this computer; it is never part of a result or a contribution.
//!
//! Remembering gives no authority: a changed model is not restored, and the
//! supervisor inspects the runtime copy and asks the trust store at every run.
use autoference_core::runtime::import::ImportedRuntime;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use system::{below, create, location, open, open_folder, open_model, stamp};

const FILE: &str = "last-choice-v1.json";
const SCHEMA: &str = "essential-last-choice-v1";
const MAX_BYTES: u64 = 64 << 10;

#[derive(Default)]
pub struct LastChoice {
    pub model: Option<File>,
    /// The SHA-256 that `model` had when it was checked; every run compares it.
    pub digest: Option<String>,
    pub runtime: Option<ImportedRuntime>,
    /// Under which `runtime` was trusted; the trust store decides, this only names it.
    pub identity: Option<String>,
    pub comparison: Option<Value>,
    /// What the last single measurement of this model with this copy showed.
    pub speeds: Option<Value>,
}

/// The last part of the path, for display.
pub fn name(file: &File) -> Option<String> {
    location(file)?.file_name()?.to_str().map(str::to_owned)
}

/// Replace what is remembered in `folder`, the open private folder.
pub fn save(folder: &File, choice: &LastChoice) -> std::io::Result<()> {
    let model = choice.model.as_ref().and_then(|file| Some(json!({"path": location(file)?.to_str()?, "stamp": stamp(file)?, "sha256": choice.digest})));
    let runtime = choice.runtime.as_ref().and_then(|copy| Some(json!(
        [name(&copy.directory)?, name(&copy.executable)?, stamp(&copy.directory)?, stamp(&copy.executable)?])));
    let value = json!({"schema": SCHEMA, "model": model, "runtime": runtime, "identity": choice.identity, "comparison": choice.comparison, "speeds": choice.speeds});
    let bytes = value.to_string();
    if bytes.len() as u64 > MAX_BYTES {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let staged = below(folder, &format!("{FILE}.new"))?;
    let _ = std::fs::remove_file(&staged);
    let mut file = create(&staged)?;
    file.write_all(bytes.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&staged, below(folder, FILE)?)
}

/// What is remembered and still there; anything missing or changed is left out.
pub fn load(folder: &File) -> LastChoice {
    load_with_status(folder).0
}

/// The flag reports an unreadable record or an incomplete selection.
/// A missing record and a discarded comparison alone do not require reselection.
pub fn load_with_status(folder: &File) -> (LastChoice, bool) {
    let Some(file) = open(folder, FILE) else {
        // Only offer Forget for an observed entry. Never reopen it via a
        // less restrictive path or follow a rejected link to its target.
        let present = below(folder, FILE).and_then(std::fs::symlink_metadata)
            .is_ok_and(|entry| !entry.is_dir());
        return (LastChoice::default(), present);
    };
    let mut text = String::new();
    // A valid JSON prefix at the limit is not proof of EOF.
    // Linux can open a directory read-only. Forget only removes a file.
    if file.metadata().is_ok_and(|entry| entry.is_dir()) {
        return (LastChoice::default(), false);
    }
    let read = file.take(MAX_BYTES + 1).read_to_string(&mut text).ok()
        .filter(|&size| size as u64 <= MAX_BYTES);
    let Some(value) = read.and_then(|_| serde_json::from_str::<Value>(&text).ok()).filter(|v| v["schema"] == SCHEMA) else {
        return (LastChoice::default(), true);
    };
    let (model, runtime) = (model(&value["model"]), runtime(folder, &value["runtime"]));
    // Before 2026-12-24 only the result named the model digest.
    let digest = value["model"]["sha256"].as_str().or(value["comparison"]["model_sha256"].as_str())
        .filter(|_| model.is_some());
    let identity = value["identity"].as_str().filter(|_| runtime.is_some());
    let comparison = digest.zip(identity).and_then(|(model, runtime)| {
        restore_comparison(&value["comparison"], model, runtime)
    });
    let speeds = digest.zip(identity).and_then(|(model, runtime)| speeds_of(&value["speeds"], model, runtime));
    let incomplete = (!value["model"].is_null() && digest.is_none())
        || (!value["runtime"].is_null() && identity.is_none());
    let choice = LastChoice { model, runtime, comparison, speeds, digest: digest.map(str::to_owned), identity: identity.map(str::to_owned) };
    (choice, incomplete)
}

/// Speeds are only shown with the model and the copy that they were measured with.
pub fn speeds_of(value: &Value, model: &str, runtime: &str) -> Option<Value> {
    (value["model_sha256"] == model && value["runtime_identity"] == runtime).then(|| value.clone())
}

fn restore_comparison(value: &Value, model: &str, runtime: &str) -> Option<Value> {
    let checked = crate::reference_compare::replay(value, model, runtime)?;
    let mut result = value.clone();
    result["better"] = checked.better;
    Some(result)
}

pub fn clear(folder: &File) -> std::io::Result<()> {
    match std::fs::remove_file(below(folder, FILE)?) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn model(value: &Value) -> Option<File> {
    let path = Path::new(value["path"].as_str()?);
    // Where nobody could choose one, or without the digest every run compares.
    if cfg!(windows) && !(on_a_drive(path) && value["sha256"].is_string()) { return None; }
    let file = open_model(path.is_absolute().then_some(path)?)?;
    (stamp(&file)? == value["stamp"]).then_some(file)
}

/// `C:\...` and nothing else, as a person could choose it. A letter can still stand for a network folder.
fn on_a_drive(path: &Path) -> bool {
    path.to_str().is_some_and(|path| path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && path.as_bytes().get(1..3) == Some(b":\\"))
}

fn runtime(folder: &File, value: &Value) -> Option<ImportedRuntime> {
    let [directory, executable] = [value[0].as_str()?, value[1].as_str()?];
    if [directory, executable].iter().any(|name| name.is_empty() || name.contains('/')
        || (cfg!(windows) && name.contains(['\\', ':'])) || [".", ".."].contains(name)) {
        return None;
    }
    let directory = open_folder(folder, directory)?;
    let executable = open(&directory, executable)?;
    // A replaced program or a file added beside it makes it another copy than the one compared.
    (executable.metadata().ok()?.is_file() && stamp(&directory)? == value[2] && stamp(&executable)? == value[3])
        .then_some(ImportedRuntime { directory, executable })
}

#[cfg(target_os = "linux")]
mod system {
    use rustix::fs::{openat2, Mode, OFlags, ResolveFlags};
    use serde_json::{json, Value};
    use std::fs::{File, OpenOptions};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    /// Where a held file or folder is now. The kernel marks a removed one, which
    /// then fails to open on restore.
    pub fn location(file: &File) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
    }

    pub fn stamp(file: &File) -> Option<Value> {
        let meta = file.metadata().ok().filter(|meta| meta.is_file() || meta.is_dir())?;
        // The change time also moves when the modification time was set back.
        Some(json!([meta.ino(), meta.len(), meta.mtime(), meta.mtime_nsec(), meta.ctime(), meta.ctime_nsec()]))
    }

    pub fn below(folder: &File, name: &str) -> std::io::Result<PathBuf> {
        Ok(PathBuf::from(format!("/proc/self/fd/{}", folder.as_raw_fd())).join(name))
    }

    pub fn create(path: &Path) -> std::io::Result<File> {
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
    }

    pub fn open_model(path: &Path) -> Option<File> {
        // Without NONBLOCK a named pipe put in its place would hang the start.
        OpenOptions::new().read(true).custom_flags((OFlags::NONBLOCK | OFlags::NOCTTY).bits() as i32).open(path).ok()
    }

    pub fn open(folder: &File, name: &str) -> Option<File> { beneath(folder, name, OFlags::empty()) }

    pub fn open_folder(folder: &File, name: &str) -> Option<File> { beneath(folder, &format!("runtimes/{name}"), OFlags::DIRECTORY) }

    fn beneath(folder: &File, name: &str, flags: OFlags) -> Option<File> {
        openat2(folder, name, OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | flags, Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS).ok().map(File::from)
    }
}

/// The private folder is held without sharing deletion, so its path stays right.
#[cfg(windows)]
mod system {
    use autoference_core::runtime::{import::open_fixed, trust::private_folder};
    use autoference_windows_fs::program::path_of;
    use serde_json::{json, Value};
    use std::fs::File;
    use std::os::windows::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    pub fn location(file: &File) -> Option<PathBuf> { path_of(file).ok() }

    /// A changed file whose times were all set back passes here. The
    /// remembered digest then refuses the result of the next run.
    pub fn stamp(file: &File) -> Option<Value> {
        let meta = file.metadata().ok().filter(|meta| meta.is_file() || meta.is_dir())?;
        Some(json!([meta.file_size(), meta.creation_time(), meta.last_write_time()]))
    }

    pub fn below(folder: &File, name: &str) -> std::io::Result<PathBuf> { Ok(path_of(folder)?.join(name)) }

    /// The access list comes from the folder.
    pub fn create(path: &Path) -> std::io::Result<File> { File::create_new(path) }

    pub fn open_model(path: &Path) -> Option<File> { File::open(path).ok() }

    pub fn open(folder: &File, name: &str) -> Option<File> { open_fixed(&below(folder, name).ok()?).ok() }

    pub fn open_folder(folder: &File, name: &str) -> Option<File> {
        let path = below(folder, "runtimes").ok()?.join(name);
        // Asking for it would make a missing one.
        path.is_dir().then(|| private_folder(&path).ok()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_core::runtime::trust::private_folder;
    use std::path::PathBuf;

    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    fn folder(label: &str) -> (Folder, File) {
        let path = std::env::temp_dir().join(format!("last-choice-{label}-{}", std::process::id()));
        #[cfg(windows)]
        for part in ["", "runtimes", "runtimes/runtime-1"] { private_folder(&path.join(part)).unwrap(); }
        #[cfg(unix)]
        std::fs::create_dir_all(path.join("runtimes/runtime-1")).unwrap();
        std::fs::write(path.join("runtimes/runtime-1/llama-server"), "x").unwrap();
        std::fs::write(path.join("model.gguf"), "weights").unwrap();
        let open = hold(&path);
        (Folder(path), open)
    }
    fn hold(folder: &Path) -> File {
        if cfg!(windows) { private_folder(folder).unwrap() } else { File::open(folder).unwrap() }
    }
    fn chosen(root: &Path) -> LastChoice {
        let directory = hold(&root.join("runtimes/runtime-1"));
        let executable = File::open(root.join("runtimes/runtime-1/llama-server")).unwrap();
        let comparison = crate::reference_compare::compare(std::time::Duration::from_secs(60), false,
            |setting, _, _| {
                let phase = json!({"metrics":{"wall":{"median":([10.0, 8.0, 11.0][setting])}}});
                Ok(json!({"model_sha256":"a".repeat(64), "runtime_identity":"b".repeat(64),
                    "placement":"cpuset", "settings":3, "context":8192, "card":false,
                    "threads":([[4,8],[4,4],[2,8]][setting]),
                    "measurement":{"results":{"cold":phase,"warm":phase}}}))
            }, |_, _| ()).unwrap();
        LastChoice { model: Some(File::open(root.join("model.gguf")).unwrap()), digest: Some("a".repeat(64)),
            runtime: Some(ImportedRuntime { directory, executable }), identity: Some("b".repeat(64)), comparison: Some(comparison),
            speeds: Some(json!({"model_sha256":"a".repeat(64), "runtime_identity":"b".repeat(64), "context":8192})) }
    }

    #[test]
    fn a_directory_is_not_a_saved_choice() {
        let (root, open) = folder("directory-entry");
        let entry = root.0.join(FILE);
        std::fs::create_dir(&entry).unwrap();
        let other = entry.join("other");
        std::fs::write(&other, "unchanged").unwrap();
        let (choice, incomplete) = load_with_status(&open);
        assert!(!incomplete && choice.model.is_none() && choice.runtime.is_none());
        assert!(clear(&open).is_err());
        assert_eq!(std::fs::read_to_string(other).unwrap(), "unchanged");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn refused_entry_can_be_forgotten_without_following_it() {
        let (root, open) = folder("unreadable");
        let target = root.0.join("other");
        save(&open, &chosen(&root.0)).unwrap();
        std::fs::rename(root.0.join(FILE), &target).unwrap();
        let original = std::fs::read(&target).unwrap();
        std::os::unix::fs::symlink(&target, root.0.join(FILE)).unwrap();
        let (choice, incomplete) = load_with_status(&open);
        assert!(incomplete && choice.model.is_none() && choice.runtime.is_none());
        clear(&open).unwrap();
        assert!(!load_with_status(&open).1);
        assert_eq!(std::fs::read(&target).unwrap(), original);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_restart_restores_linux_runtime_names_verbatim() {
        let (root, open) = folder("linux-name");
        let choice = chosen(&root.0);
        let directory = root.0.join("runtimes/runtime-1");
        let unusual = r"llama:server\local";
        std::fs::rename(directory.join("llama-server"), directory.join(unusual)).unwrap();
        save(&open, &choice).unwrap();
        let found = load(&open);
        assert_eq!(found.runtime.and_then(|copy| name(&copy.executable)).as_deref(), Some(unusual));
        assert_eq!(found.identity, choice.identity);
        assert_eq!(found.comparison, choice.comparison);
    }

    #[test]
    fn a_restart_restores_speeds_only_for_their_own_model_and_copy() {
        let (root, open) = folder("speeds");
        let mut choice = chosen(&root.0);
        save(&open, &choice).unwrap();
        assert!(choice.speeds.is_some());
        assert_eq!(load(&open).speeds, choice.speeds);
        for key in ["model_sha256", "runtime_identity"] {
            let measured = choice.speeds.clone();
            choice.speeds.as_mut().unwrap()[key] = json!("c".repeat(64));
            save(&open, &choice).unwrap();
            let (found, incomplete) = load_with_status(&open);
            assert!(found.speeds.is_none() && found.comparison.is_some() && !incomplete);
            choice.speeds = measured;
        }
    }

    #[test]
    fn a_restart_refuses_an_oversized_file_even_with_a_valid_prefix() {
        let (root, open) = folder("prefix");
        save(&open, &chosen(&root.0)).unwrap();
        let path = root.0.join(FILE);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.resize(MAX_BYTES as usize, b' ');
        std::fs::write(&path, &bytes).unwrap();
        assert!(load(&open).comparison.is_some());
        for extra in [b'!', b' '] {
            bytes.push(extra);
            std::fs::write(&path, &bytes).unwrap();
            let (none, incomplete) = load_with_status(&open);
            assert!(incomplete);
            assert!(none.model.is_none() && none.runtime.is_none() && none.comparison.is_none());
            bytes.pop();
        }
    }

    #[test]
    fn an_oversized_save_preserves_the_previous_choice_at_the_limit() {
        let (root, open) = folder("limit");
        let mut choice = chosen(&root.0);
        let path = root.0.join(FILE);
        choice.comparison.as_mut().unwrap()["padding"] = json!("");
        save(&open, &choice).unwrap();
        let room = MAX_BYTES - std::fs::metadata(&path).unwrap().len();
        choice.comparison.as_mut().unwrap()["padding"] = json!("x".repeat(room as usize));
        save(&open, &choice).unwrap();
        let previous = std::fs::read(&path).unwrap();
        assert_eq!(previous.len() as u64, MAX_BYTES);
        choice.comparison.as_mut().unwrap()["padding"] = json!("x".repeat(room as usize + 1));
        assert_eq!(save(&open, &choice).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
        assert!(std::fs::read(path).unwrap() == previous);
        assert!(load(&open).comparison.is_some());
    }

    #[test]
    fn a_restart_finds_the_same_choice_until_it_is_forgotten() {
        let (root, open) = folder("same");
        let (absent, incomplete) = load_with_status(&open);
        assert!(absent.model.is_none() && !incomplete);
        save(&open, &chosen(&root.0)).unwrap();
        save(&open, &chosen(&root.0)).unwrap();
        assert_eq!(load(&open).digest, Some("a".repeat(64)));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::MetadataExt::mode(&std::fs::metadata(root.0.join(FILE)).unwrap()) & 0o777, 0o600);
        let (found, incomplete) = load_with_status(&open);
        assert!(!incomplete);
        assert_eq!(found.model.as_ref().and_then(name).as_deref(), Some("model.gguf"));
        assert_eq!(found.runtime.and_then(|copy| name(&copy.executable)).as_deref(), Some("llama-server"));
        assert_eq!(found.identity, Some("b".repeat(64)));
        assert_eq!(found.comparison.unwrap()["better"]["setting"], 1);
        clear(&open).unwrap();
        clear(&open).unwrap();
        let (none, incomplete) = load_with_status(&open);
        assert!(!incomplete);
        assert!(none.model.is_none() && none.runtime.is_none() && none.comparison.is_none());
    }

    #[test]
    fn replay_uses_the_measured_margin_and_preserves_no_winner_and_card_results() {
        let (root, open) = folder("replay");
        let mut choice = chosen(&root.0);
        let mut result = choice.comparison.take().unwrap();
        let replay = |value: &Value| restore_comparison(value, &"a".repeat(64), &"b".repeat(64)).unwrap();
        let measured = result["better"].clone();
        result["better"]["least_saving"] = json!(0.99);
        assert_eq!(replay(&result)["better"], measured);
        result["settings"][1]["seconds"][0][0] = json!(12.0);
        result["better"] = Value::Null;
        assert!(replay(&result)["better"].is_null());
        let mut card = result["settings"][0].clone();
        card["card"] = json!(true);
        card["seconds"] = json!([[5,5],[5,5],[5,5]]);
        result["settings"].as_array_mut().unwrap().push(card);
        result["card_refused"] = Value::Null;
        result["better"] = json!({"setting":3, "least_saving":0.5});
        choice.comparison = Some(result.clone());
        save(&open, &choice).unwrap();
        assert_eq!(load(&open).comparison, Some(result.clone()));
        result["settings"] = json!([]);
        result["better"] = Value::Null;
        result["recalled"] = json!(true);
        assert_eq!(replay(&result), result);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn legacy_cpu_results_supply_the_digest_and_omit_the_card_flag() {
        let (root, open) = folder("legacy");
        let mut choice = chosen(&root.0);
        choice.digest = None;
        for row in choice.comparison.as_mut().unwrap()["settings"].as_array_mut().unwrap() {
            row.as_object_mut().unwrap().remove("card");
        }
        save(&open, &choice).unwrap();
        let (found, incomplete) = load_with_status(&open);
        assert!(!incomplete);
        assert_eq!(found.digest, Some("a".repeat(64)));
        assert_eq!(found.comparison, choice.comparison);
    }

    #[test]
    fn a_restart_discards_inconsistent_results_but_keeps_the_files() {
        let (root, open) = folder("inconsistent");
        let mut choice = chosen(&root.0);
        let original = choice.comparison.take().unwrap();
        for (path, replacement) in [
            ("/model_sha256", json!("c".repeat(64))),
            ("/runtime_identity", json!("d".repeat(64))),
            ("/better/setting", json!(2)),
            ("/settings/1/seconds/0/0", json!(12.0)),
            ("/settings/1/seconds/1/1", json!(0.0)),
            ("/settings/1/seconds/2", Value::Null),
            ("/settings/1/threads", json!([4,8])),
            ("/settings/1/card", json!(true)),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(path).unwrap() = replacement;
            choice.comparison = Some(changed);
            save(&open, &choice).unwrap();
            let (found, incomplete) = load_with_status(&open);
            assert!(!incomplete);
            assert!(found.model.is_some() && found.runtime.is_some());
            assert!(found.comparison.is_none(), "{path}");
        }
    }

    #[test]
    fn only_remembered_files_need_restorable_identities() {
        let (root, open) = folder("selection-status");
        let mut choice = chosen(&root.0);
        choice.comparison = None;
        let runtime = choice.runtime.take();
        let identity = choice.identity.take();
        save(&open, &choice).unwrap();
        assert!(!load_with_status(&open).1);
        choice.digest = None;
        save(&open, &choice).unwrap();
        assert!(load_with_status(&open).1);
        choice.model = None;
        choice.runtime = runtime;
        save(&open, &choice).unwrap();
        let (copy, incomplete) = load_with_status(&open);
        assert!(incomplete && copy.runtime.is_some() && copy.identity.is_none());
        choice.identity = identity;
        save(&open, &choice).unwrap();
        assert!(!load_with_status(&open).1);
    }

    #[test]
    fn a_replaced_program_or_library_is_not_restored() {
        let (root, open) = folder("replaced");
        let copy = root.0.join("runtimes/runtime-1");
        for file in ["llama-server", "libllama.so"] {
            save(&open, &chosen(&root.0)).unwrap();
            assert!(load(&open).comparison.is_some());
            std::fs::write(copy.join("new"), "y").unwrap();
            std::fs::rename(copy.join("new"), copy.join(file)).unwrap();
            let (found, incomplete) = load_with_status(&open);
            assert!(incomplete);
            assert!(found.model.is_some() && found.runtime.is_none() && found.identity.is_none() && found.comparison.is_none(), "{file}");
        }
    }

    #[test]
    fn only_a_path_on_a_drive_of_this_computer_counts() {
        assert!(on_a_drive(Path::new(r"C:\models\a.gguf")));
        for path in [r"\\server\share\a.gguf", r"\\?\C:\a.gguf", r"C:a.gguf", "/a.gguf", ""] { assert!(!on_a_drive(Path::new(path)), "{path}"); }
    }

    #[cfg(windows)]
    #[test]
    fn a_model_without_its_digest_is_not_restored() {
        let (root, open) = folder("digest");
        save(&open, &LastChoice { digest: None, ..chosen(&root.0) }).unwrap();
        assert!(load(&open).model.is_none());
    }

    #[test]
    fn a_changed_model_a_missing_copy_or_another_place_is_not_restored() {
        let (root, open) = folder("changed");
        save(&open, &chosen(&root.0)).unwrap();
        // The same modification time, and on Linux the same length, but not the same file.
        let model = root.0.join("model.gguf");
        let modified = std::fs::metadata(&model).unwrap().modified().unwrap();
        std::fs::write(&model, if cfg!(windows) { "longer weights" } else { "WEIGHTS" }).unwrap();
        File::options().write(true).open(&model).unwrap().set_modified(modified).unwrap();
        let (partial, incomplete) = load_with_status(&open);
        assert!(incomplete && partial.model.is_none() && partial.digest.is_none());
        assert!(partial.runtime.is_some() && partial.identity.is_some());
        drop(partial);
        std::fs::remove_file(root.0.join("runtimes/runtime-1/llama-server")).unwrap();
        let found = load(&open);
        assert!(found.model.is_none() && found.runtime.is_none() && found.identity.is_none() && found.comparison.is_none());
        for runtime in [json!(["..", "model.gguf"]), json!(["runtime-1/..", "x"]), json!(["runtime-1", "../../model.gguf"]), json!(["runtime-1", "..\\..\\model.gguf"]), json!(["C:", "x"]), json!(7)] {
            std::fs::write(root.0.join(FILE), json!({"schema": SCHEMA, "runtime": runtime}).to_string()).unwrap();
            assert!(load(&open).runtime.is_none(), "{runtime}");
        }
        for bad in [b"{".as_slice(), b"{}", &[0xff]] {
            std::fs::write(root.0.join(FILE), bad).unwrap();
            let (choice, incomplete) = load_with_status(&open);
            assert!(incomplete && choice.model.is_none() && choice.runtime.is_none() && choice.comparison.is_none());
        }
        clear(&open).unwrap();
        assert!(!load_with_status(&open).1);
    }
}
