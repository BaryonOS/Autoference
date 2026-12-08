//! Known model-directory hints only. Never read weights, manifests or conversations.
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const MAX_ENTRIES: usize = 2048;
const MAX_DEPTH: usize = 8;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheHint {
    pub provider: &'static str,
    pub state: &'static str,
    pub entries: usize,
    pub truncated: bool,
}

#[derive(Clone, Copy)]
enum Kind { Gguf, Manifest }

fn roots(home: &Path) -> Vec<(&'static str, PathBuf, Kind)> {
    let mut roots = vec![
        ("ollama", home.join(".ollama/models/manifests"), Kind::Manifest),
        ("hugging_face", home.join(".cache/huggingface/hub"), Kind::Gguf),
        ("lm_studio", home.join(".lmstudio/models"), Kind::Gguf),
    ];
    #[cfg(target_os = "linux")]
    {
        roots.push(("jan", home.join(".local/share/Jan/data/llamacpp/models"), Kind::Gguf));
        roots.push(("gpt4all", home.join(".local/share/nomic.ai/GPT4All"), Kind::Gguf));
    }
    #[cfg(target_os = "macos")]
    {
        roots.push(("jan", home.join("Library/Application Support/Jan/data/llamacpp/models"), Kind::Gguf));
        roots.push(("gpt4all", home.join("Library/Application Support/nomic.ai/GPT4All"), Kind::Gguf));
    }
    #[cfg(target_os = "windows")]
    {
        roots.push(("jan", home.join("AppData/Roaming/Jan/data/llamacpp/models"), Kind::Gguf));
        roots.push(("gpt4all", home.join("AppData/Local/nomic.ai/GPT4All"), Kind::Gguf));
    }
    roots
}

fn root_is_local_directory(home: &Path, root: &Path) -> Result<bool, std::io::Error> {
    let relative = root.strip_prefix(home).map_err(|_| std::io::ErrorKind::InvalidInput)?;
    let mut parent = home.to_path_buf();
    for component in relative.components() {
        parent.push(component);
        match fs::symlink_metadata(&parent) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => (),
            Ok(_) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

fn scan(home: &Path, provider: &'static str, root: &Path, kind: Kind) -> CacheHint {
    let mut hint = CacheHint { provider, state: "not_found", entries: 0, truncated: false };
    match root_is_local_directory(home, root) {
        Ok(true) => hint.state = "directory_hint",
        Ok(false) => { hint.state = "unavailable"; return hint; }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return hint,
        Err(_) => { hint.state = "unavailable"; return hint; }
    }
    let mut stack = vec![(root.to_path_buf(), 0)];
    let mut visited = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(dir) else { hint.truncated = true; continue; };
        for entry in entries {
            if visited >= MAX_ENTRIES {
                hint.truncated = true;
                return hint;
            }
            visited += 1;
            let Ok(entry) = entry else { hint.truncated = true; continue; };
            let Ok(kind_on_disk) = entry.file_type() else { hint.truncated = true; continue; };
            if kind_on_disk.is_dir() && !kind_on_disk.is_symlink() {
                if depth < MAX_DEPTH { stack.push((entry.path(), depth + 1)); }
                else { hint.truncated = true; }
            } else if kind_on_disk.is_file() || kind_on_disk.is_symlink() {
                // A snapshot GGUF may be a symlink. Count only its directory
                // entry, never follow it or claim the target exists.
                let gguf = entry.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
                if (matches!(kind, Kind::Gguf) && gguf)
                    || (matches!(kind, Kind::Manifest) && kind_on_disk.is_file() && depth >= 3)
                { hint.entries += 1; }
            }
        }
    }
    hint
}

pub fn inventory(home: &Path) -> Vec<CacheHint> {
    if !cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")) || !home.is_absolute() {
        return Vec::new();
    }
    // A caller-supplied renderer path is never accepted by the Tauri adapter.
    roots(home).into_iter().map(|(provider, path, kind)| scan(home, provider, &path, kind)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_unrelated_files_and_counts_only_known_cache_entries() {
        let home = std::env::temp_dir().join(format!("essential-cache-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let model = home.join(".lmstudio/models/org/model");
        fs::create_dir_all(&model).unwrap();
        fs::write(model.join("fixture.gguf"), b"not weights").unwrap();
        fs::write(model.join("readme.txt"), b"ignore").unwrap();
        fs::write(home.join("private.gguf"), b"ignore").unwrap();
        let hints = inventory(&home);
        if cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")) {
            assert_eq!(hints.iter().find(|h| h.provider == "lm_studio").unwrap().entries, 1);
            assert_eq!(hints.iter().find(|h| h.provider == "ollama").unwrap().state, "not_found");
        } else { assert!(hints.is_empty()); }
        fs::remove_dir_all(home).unwrap();
    }
}
