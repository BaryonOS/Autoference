//! Ephemeral Linux character node metadata. No device I/O or runtime selection.
use crate::hardware::component_io::attribute;
use rustix::fs::{
    accessat, fstat, major, minor, openat2, Access, AtFlags, FileType, Mode, OFlags, ResolveFlags,
    CWD,
};
use rustix::io::Errno;
use std::os::fd::AsRawFd;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    ReadWrite,
    Denied,
    Missing,
    Unknown,
    Mixed,
}

#[derive(Default)]
pub struct NodePermissions {
    pub kfd: Option<Permission>,
    pub render: Option<Permission>,
    pub accel: Option<Permission>,
}

fn merge(slot: &mut Option<Permission>, sample: Permission) {
    use Permission::*;
    *slot = Some(match *slot {
        Some(previous) if previous == sample => sample,
        Some(Unknown | Missing) => Unknown,
        Some(_) if matches!(sample, Unknown | Missing) => Unknown,
        Some(_) => Mixed,
        _ => sample,
    });
}

impl NodePermissions {
    pub(super) fn observe(&mut self, entry: &Path) {
        // Class membership already restricts names to a known prefix and decimal suffix.
        let Some(name) = entry.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        let (slot, directory) = if name.starts_with("renderD") {
            (&mut self.render, "/dev/dri")
        } else if name.starts_with("accel") {
            (&mut self.accel, "/dev/accel")
        } else {
            return;
        };
        merge(slot, check(entry, &Path::new(directory).join(name)));
    }
}

pub(super) fn kfd() -> Option<Permission> {
    let entry = Path::new("/sys/class/kfd/kfd");
    match entry.try_exists() {
        Ok(false) => None,
        Err(_) => Some(Permission::Unknown),
        Ok(true) => Some(check(entry, Path::new("/dev/kfd"))),
    }
}

fn check(entry: &Path, path: &Path) -> Permission {
    let Some(expected) = attribute(entry, "dev") else {
        return Permission::Unknown;
    };
    let number = expected.strip_suffix('\n').unwrap_or(&expected);
    let Some((major, minor)) = number.split_once(':') else {
        return Permission::Unknown;
    };
    if ![major, minor]
        .iter()
        .all(|n| n.parse::<u32>().is_ok_and(|v| v.to_string() == *n))
    {
        return Permission::Unknown;
    }
    let result = check_node(path, number);
    if attribute(entry, "dev").as_ref() != Some(&expected) {
        return Permission::Unknown;
    }
    result
}

fn check_node(path: &Path, expected: &str) -> Permission {
    // O_PATH only pins metadata. Never open a GPU or NPU for reading or writing.
    let fd = match openat2(
        CWD,
        path,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Permission::Missing,
        Err(_) => return Permission::Unknown,
    };
    let Ok(stat) = fstat(&fd) else {
        return Permission::Unknown;
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::CharacterDevice
        || format!("{}:{}", major(stat.st_rdev), minor(stat.st_rdev)) != expected
    {
        return Permission::Unknown;
    }
    // rustix 1.1.6 rejects AT_EMPTY_PATH here. Check the pinned object via
    // our own proc descriptor and refuse a missing or inconsistent view.
    let pinned = format!("/proc/self/fd/{}", fd.as_raw_fd());
    let Ok(target) = rustix::fs::stat(&pinned) else {
        return Permission::Unknown;
    };
    if (target.st_dev, target.st_ino, target.st_rdev) != (stat.st_dev, stat.st_ino, stat.st_rdev) {
        return Permission::Unknown;
    }
    permission_result(accessat(
        CWD,
        &pinned,
        Access::READ_OK | Access::WRITE_OK,
        AtFlags::EACCESS,
    ))
}

fn permission_result(result: rustix::io::Result<()>) -> Permission {
    match result {
        Ok(()) => Permission::ReadWrite,
        Err(Errno::ACCESS | Errno::PERM) => Permission::Denied,
        Err(_) => Permission::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_aggregation_does_not_infer_access_across_nodes() {
        assert_eq!(permission_result(Err(Errno::ACCESS)), Permission::Denied);
        assert_eq!(permission_result(Err(Errno::PERM)), Permission::Denied);
        assert_eq!(permission_result(Err(Errno::NOSYS)), Permission::Unknown);
        assert_eq!(permission_result(Err(Errno::INVAL)), Permission::Unknown);
        let mut slot = None;
        merge(&mut slot, Permission::ReadWrite);
        merge(&mut slot, Permission::ReadWrite);
        assert_eq!(slot, Some(Permission::ReadWrite));
        merge(&mut slot, Permission::Denied);
        merge(&mut slot, Permission::ReadWrite);
        assert_eq!(slot, Some(Permission::Mixed));
    }

    #[test]
    fn incomplete_node_checks_cannot_be_reported_as_mixed_access() {
        use Permission::*;
        for incomplete in [Unknown, Missing] {
            for other in [ReadWrite, Denied, Mixed, Unknown, Missing] {
                for (first, next) in [(incomplete, other), (other, incomplete)] {
                    let mut slot = Some(first);
                    merge(&mut slot, next);
                    assert_eq!(slot, Some(if first == next { first } else { Unknown }));
                }
            }
        }
    }

    #[test]
    fn require_a_matching_character_node_without_symlinks() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("autoference-node-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("dev");
        std::fs::write(&file, "1:3\n").unwrap();
        let link = root.join("alias");
        symlink("/dev/null", &link).unwrap();
        assert_eq!(check(&root, &link), Permission::Unknown);
        assert_eq!(check(&root, &file), Permission::Unknown);
        assert_eq!(
            check_node(Path::new("/dev/null"), "1:5"),
            Permission::Unknown
        );
        assert_eq!(
            check_node(Path::new("/dev/null"), "1:3junk"),
            Permission::Unknown
        );
        assert_eq!(
            check_node(Path::new("/dev/null"), "1:3"),
            Permission::ReadWrite
        );
        assert_eq!(check(&root, &root.join("missing")), Permission::Missing);
        std::fs::write(&file, "1:3junk\n").unwrap();
        assert_eq!(check(&root, &root.join("missing")), Permission::Unknown);
        std::fs::remove_dir_all(root).unwrap();
    }
}
