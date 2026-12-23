//! The model, the runtime copy and the last comparison the person used, so a
//! restart does not ask for them again. One file in Autoference's private
//! folder on this computer; it is never part of a result or a contribution.
//!
//! Remembering gives no authority: a changed model is not restored, and the
//! supervisor inspects the runtime copy and asks the trust store at every run.
use autoference_core::runtime::import::ImportedRuntime;
use rustix::fs::{openat2, Mode, OFlags, ResolveFlags};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const FILE: &str = "last-choice-v1.json";
const SCHEMA: &str = "essential-last-choice-v1";
const MAX_BYTES: u64 = 64 << 10;

#[derive(Default)]
pub struct LastChoice {
    pub model: Option<File>,
    pub runtime: Option<ImportedRuntime>,
    /// Under which `runtime` was trusted; the trust store decides, this only names it.
    pub identity: Option<String>,
    pub comparison: Option<Value>,
}

/// Where a held file or folder is now. The kernel marks a removed one, which
/// then fails to open on restore.
fn location(file: &File) -> Option<String> {
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()?.to_str().map(str::to_owned)
}

/// The last part of the path, for display.
pub fn name(file: &File) -> Option<String> {
    Path::new(&location(file)?).file_name()?.to_str().map(str::to_owned)
}

fn stamp(file: &File) -> Option<Value> {
    let meta = file.metadata().ok().filter(|meta| meta.is_file() || meta.is_dir())?;
    // The change time also moves when the modification time was set back.
    Some(json!([meta.ino(), meta.len(), meta.mtime(), meta.mtime_nsec(), meta.ctime(), meta.ctime_nsec()]))
}

fn below(folder: &File, name: &str) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", folder.as_raw_fd())).join(name)
}

/// Replace what is remembered in `folder`, the open private folder.
pub fn save(folder: &File, choice: &LastChoice) -> std::io::Result<()> {
    let model = choice.model.as_ref().and_then(|file| Some(json!({"path": location(file)?, "stamp": stamp(file)?})));
    let runtime = choice.runtime.as_ref().and_then(|copy| Some(json!(
        [name(&copy.directory)?, name(&copy.executable)?, stamp(&copy.directory)?, stamp(&copy.executable)?])));
    let value = json!({"schema": SCHEMA, "model": model, "runtime": runtime, "identity": choice.identity, "comparison": choice.comparison});
    let staged = below(folder, &format!("{FILE}.new"));
    let _ = std::fs::remove_file(&staged);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&staged)?;
    file.write_all(value.to_string().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&staged, below(folder, FILE))
}

/// What is remembered and still there; anything missing or changed is left out.
pub fn load(folder: &File) -> LastChoice {
    let mut text = String::new();
    let read = open(folder, FILE, OFlags::empty()).and_then(|file| file.take(MAX_BYTES).read_to_string(&mut text).ok());
    let Some(value) = read.and_then(|_| serde_json::from_str::<Value>(&text).ok()).filter(|v| v["schema"] == SCHEMA) else {
        return LastChoice::default();
    };
    let (model, runtime) = (model(&value["model"]), runtime(folder, &value["runtime"]));
    LastChoice {
        // A result without its model and copy would be shown for another one.
        comparison: value.get("comparison").filter(|v| v.is_object() && model.is_some() && runtime.is_some()).cloned(),
        identity: value["identity"].as_str().filter(|_| runtime.is_some()).map(str::to_owned),
        model,
        runtime,
    }
}

pub fn clear(folder: &File) -> std::io::Result<()> {
    match std::fs::remove_file(below(folder, FILE)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn model(value: &Value) -> Option<File> {
    let path = Path::new(value["path"].as_str()?);
    // Without NONBLOCK a named pipe put in its place would hang the start.
    let file = std::fs::OpenOptions::new().read(true)
        .custom_flags((OFlags::NONBLOCK | OFlags::NOCTTY).bits() as i32).open(path.is_absolute().then_some(path)?).ok()?;
    (stamp(&file)? == value["stamp"]).then_some(file)
}

fn runtime(folder: &File, value: &Value) -> Option<ImportedRuntime> {
    let [directory, executable] = [value[0].as_str()?, value[1].as_str()?];
    if [directory, executable].iter().any(|name| name.contains('/') || [".", ".."].contains(name)) {
        return None;
    }
    let directory = open(folder, &format!("runtimes/{directory}"), OFlags::DIRECTORY)?;
    let executable = open(&directory, executable, OFlags::empty())?;
    // A replaced program or a file added beside it makes it another copy than the one compared.
    (executable.metadata().ok()?.is_file() && stamp(&directory)? == value[2] && stamp(&executable)? == value[3])
        .then_some(ImportedRuntime { directory, executable })
}

fn open(folder: &File, name: &str, flags: OFlags) -> Option<File> {
    openat2(folder, name, OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | flags, Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS).ok().map(File::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    fn folder(label: &str) -> (Folder, File) {
        let path = std::env::temp_dir().join(format!("last-choice-{label}-{}", std::process::id()));
        std::fs::create_dir_all(path.join("runtimes/runtime-1")).unwrap();
        std::fs::write(path.join("runtimes/runtime-1/llama-server"), "x").unwrap();
        std::fs::write(path.join("model.gguf"), "weights").unwrap();
        let open = File::open(&path).unwrap();
        (Folder(path), open)
    }
    fn chosen(root: &Path) -> LastChoice {
        let directory = File::open(root.join("runtimes/runtime-1")).unwrap();
        let executable = File::open(root.join("runtimes/runtime-1/llama-server")).unwrap();
        LastChoice { model: Some(File::open(root.join("model.gguf")).unwrap()),
            runtime: Some(ImportedRuntime { directory, executable }), identity: Some("trusted".into()), comparison: Some(json!({"better": null})) }
    }

    #[test]
    fn a_restart_finds_the_same_choice_until_it_is_forgotten() {
        let (root, open) = folder("same");
        assert!(load(&open).model.is_none());
        save(&open, &chosen(&root.0)).unwrap();
        save(&open, &chosen(&root.0)).unwrap();
        assert_eq!(std::fs::metadata(root.0.join(FILE)).unwrap().mode() & 0o777, 0o600);
        let found = load(&open);
        assert_eq!(found.model.as_ref().and_then(name).as_deref(), Some("model.gguf"));
        assert_eq!(found.runtime.and_then(|copy| name(&copy.executable)).as_deref(), Some("llama-server"));
        assert_eq!((found.identity.as_deref(), found.comparison), (Some("trusted"), Some(json!({"better": null}))));
        clear(&open).unwrap();
        clear(&open).unwrap();
        let none = load(&open);
        assert!(none.model.is_none() && none.runtime.is_none() && none.comparison.is_none());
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
            let found = load(&open);
            assert!(found.model.is_some() && found.runtime.is_none() && found.identity.is_none() && found.comparison.is_none(), "{file}");
        }
    }

    #[test]
    fn a_changed_model_a_missing_copy_or_another_place_is_not_restored() {
        let (root, open) = folder("changed");
        save(&open, &chosen(&root.0)).unwrap();
        // The same length and modification time, but not the same file.
        let model = root.0.join("model.gguf");
        let modified = std::fs::metadata(&model).unwrap().modified().unwrap();
        std::fs::write(&model, "WEIGHTS").unwrap();
        File::options().write(true).open(&model).unwrap().set_modified(modified).unwrap();
        std::fs::remove_file(root.0.join("runtimes/runtime-1/llama-server")).unwrap();
        let found = load(&open);
        assert!(found.model.is_none() && found.runtime.is_none() && found.identity.is_none() && found.comparison.is_none());
        for runtime in [json!(["..", "model.gguf"]), json!(["runtime-1/..", "x"]), json!(["runtime-1", "../../model.gguf"]), json!(7)] {
            std::fs::write(root.0.join(FILE), json!({"schema": SCHEMA, "runtime": runtime}).to_string()).unwrap();
            assert!(load(&open).runtime.is_none(), "{runtime}");
        }
        std::fs::write(root.0.join(FILE), "{").unwrap();
        assert!(load(&open).comparison.is_none());
    }
}
