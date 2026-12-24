//! Autoference's own folder on a real Windows computer.
#![cfg(windows)]
use autoference_windows_fs::{private_folder, InspectError};
use std::{fs, path::{Path, PathBuf}, process::Command};

/// A folder of its own for one test, removed afterwards.
struct Parent(PathBuf);
impl Parent {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("autoference-folder-{}-{test}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Parent {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

/// The access list as Windows itself shows it.
fn access(path: &Path) -> String {
    String::from_utf8_lossy(&Command::new("icacls").arg(path).output().unwrap().stdout).into_owned()
}

#[test]
fn a_new_folder_is_closed_to_others_and_opens_again() {
    let parent = Parent::new("new");
    // Everyone may do anything in the parent, and nothing of that may reach the folder.
    assert!(Command::new("icacls").arg(&parent.0).args(["/grant", "*S-1-1-0:(OI)(CI)F"]).status().unwrap().success());
    let root = parent.0.join("Autoference");
    let (held, path) = private_folder(&root).unwrap();
    fs::write(path.join("inside"), b"kept").unwrap();
    // One entry each: this user only, and in the file inherited from the folder.
    for own in [&root, &root.join("inside")] {
        assert_eq!(access(own).matches(":(").count(), 1, "{}", access(own));
        assert!(!access(own).contains("Everyone"));
    }
    drop(held);
    let (_held, again) = private_folder(&root).unwrap();
    assert_eq!(again, path);
    assert_eq!(fs::read(root.join("inside")).unwrap(), b"kept");
}

#[test]
fn nothing_above_a_held_folder_can_be_moved() {
    let parent = Parent::new("held");
    let (above, moved) = (parent.0.join("above"), parent.0.join("moved"));
    fs::create_dir(&above).unwrap();
    let (held, path) = private_folder(&above.join("Autoference")).unwrap();
    assert!(fs::rename(&path, path.with_file_name("other")).is_err());
    assert!(fs::remove_dir(&path).is_err());
    assert!(fs::rename(&above, &moved).is_err());
    drop(held);
    fs::rename(&above, &moved).unwrap();
}

#[test]
fn an_open_folder_a_link_and_a_file_are_refused_unchanged() {
    let parent = Parent::new("refused");
    let open = parent.0.join("open");
    drop(private_folder(&open).unwrap());
    assert!(Command::new("icacls").arg(&open).args(["/grant", "*S-1-1-0:R"]).status().unwrap().success());
    let before = access(&open);
    assert_eq!(private_folder(&open).err(), Some(InspectError::NonPrivate));
    assert_eq!(access(&open), before);

    let (_held, real) = private_folder(&parent.0.join("real")).unwrap();
    let link = parent.0.join("link");
    assert!(Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(parent.0.join("real")).status().unwrap().success());
    assert_eq!(private_folder(&link).err(), Some(InspectError::UnsafeObject));
    // Above the folder a link is followed, and the answer names the real place.
    let (_inner, through) = private_folder(&link.join("inner")).unwrap();
    assert_eq!(through, real.join("inner"));

    let file = parent.0.join("file");
    fs::write(&file, b"kept").unwrap();
    assert_eq!(private_folder(&file).err(), Some(InspectError::UnsafeObject));
    assert_eq!(fs::read(&file).unwrap(), b"kept");
}

#[test]
fn a_missing_parent_and_unusual_names_create_nothing() {
    let parent = Parent::new("names");
    assert_eq!(private_folder(&parent.0.join("missing").join("Autoference")).err(), Some(InspectError::Unavailable));
    for name in ["dot.", "space ", "a:b", "what?"] {
        assert_eq!(private_folder(&parent.0.join(name)).err(), Some(InspectError::UnsafeObject), "{name}");
    }
    assert_eq!(private_folder(Path::new("Autoference")).err(), Some(InspectError::UnsafeObject));
    assert_eq!(fs::read_dir(&parent.0).unwrap().count(), 0);
}
