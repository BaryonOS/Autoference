//! Retained scratch filesystem and aggregate Linux CPU thermal observations.
use super::{linux_text, ByteCapacity, ThermalObservation, Timed};
use rustix::fs::{
    fstatfs, fstatvfs, openat2, Dir, Mode, OFlags, ResolveFlags, StatVfsMountFlags, CWD,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub(crate) fn disk(
    directory: &File,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Option<Timed<ByteCapacity>> {
    linux_text::collect_disk_fixture(
        || {
            let meta = directory.metadata().ok()?;
            if !meta.is_dir() || meta.nlink() == 0 {
                return None;
            }
            let v = fstatvfs(directory).ok()?;
            Some(linux_text::DiskBlockReport {
                fragment_bytes: v.f_frsize,
                total_blocks: v.f_blocks,
                free_blocks: v.f_bfree,
                available_blocks: v.f_bavail,
                read_only: v.f_flag.contains(StatVfsMountFlags::RDONLY),
            })
        },
        deadline,
        || cancel.load(Ordering::Acquire),
    )
    .ok()
    .flatten()
}

// Linux UAPI linux/magic.h. Only class links beneath the retained sysfs
// root may be followed. Attributes must be regular files on that mount.
const SYSFS_MAGIC: u32 = 0x6265_6572;
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::DIRECTORY);
const CONFINED: ResolveFlags = ResolveFlags::BENEATH
    .union(ResolveFlags::NO_MAGICLINKS)
    .union(ResolveFlags::NO_XDEV);

struct Scan<'a> {
    deadline: Instant,
    cancel: &'a AtomicBool,
}

impl Scan<'_> {
    fn check(&self) -> Option<()> {
        (!self.cancel.load(Ordering::Acquire) && Instant::now() < self.deadline).then_some(())
    }

    fn names(&self, directory: &File) -> Option<BTreeSet<String>> {
        self.check()?;
        let mut names = BTreeSet::new();
        for (index, entry) in Dir::read_from(directory).ok()?.enumerate() {
            self.check()?;
            if index >= 1024 {
                return None;
            }
            let entry = entry.ok()?;
            let name = entry.file_name().to_str().ok()?;
            if name != "." && name != ".." && !names.insert(name.to_owned()) {
                return None;
            }
        }
        Some(names)
    }

    fn attribute(&self, directory: &File, name: &str) -> Option<String> {
        self.check()?;
        let mut file = File::from(
            openat2(
                directory,
                name,
                OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                Mode::empty(),
                CONFINED | ResolveFlags::NO_SYMLINKS,
            )
            .ok()?,
        );
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        // One extra byte distinguishes an oversized field from exact EOF.
        let mut bytes = [0; 65];
        let mut length = 0;
        while length < bytes.len() {
            self.check()?;
            let count = file.read(&mut bytes[length..]).ok()?;
            self.check()?;
            if count == 0 {
                let value = std::str::from_utf8(&bytes[..length]).ok()?;
                return Some(value.strip_suffix('\n').unwrap_or(value).to_owned());
            }
            length += count;
        }
        None
    }

    /// Repeat a call the kernel asks to repeat, until the scan's deadline.
    fn retry<T>(&self, mut call: impl FnMut() -> rustix::io::Result<T>) -> Option<T> {
        loop {
            self.check()?;
            match call() {
                Err(rustix::io::Errno::AGAIN) => std::thread::yield_now(),
                result => return result.ok(),
            }
        }
    }

    fn controllers(&self, root: &File) -> Option<BTreeMap<String, File>> {
        self.check()?;
        let class = File::from(
            openat2(
                root,
                "class/hwmon",
                DIRECTORY,
                Mode::empty(),
                CONFINED | ResolveFlags::NO_SYMLINKS,
            )
            .ok()?,
        );
        let mut controllers = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for name in self.names(&class)? {
            self.check()?;
            let index = name.strip_prefix("hwmon")?.parse::<u16>().ok()?;
            if name != format!("hwmon{index}") || seen.len() >= 128 {
                return None;
            }
            // The class link holds "..", so the kernel answers AGAIN when a
            // rename or mount elsewhere races the confined walk (openat2(2)).
            let file = File::from(self.retry(|| {
                openat2(
                    root,
                    format!("class/hwmon/{name}"),
                    DIRECTORY,
                    Mode::empty(),
                    CONFINED,
                )
            })?);
            if !seen.insert(file.metadata().ok()?.ino()) {
                return None;
            }
            controllers.insert(name, file);
        }
        Some(controllers)
    }

    fn maximum(&self, root: &File) -> Option<i32> {
        let controllers = self.controllers(root)?;
        let mut maximum = None;
        for device in controllers.values() {
            let driver = self.attribute(device, "name")?;
            if !matches!(
                driver.as_str(),
                "coretemp" | "k10temp" | "x86_pkg_temp" | "cpu_thermal"
            ) {
                continue;
            }
            let names = self.names(device)?;
            let mut found = false;
            for name in &names {
                if let Some((channel, _)) = name.split_once('_') {
                    if channel
                        .strip_prefix("temp")
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                        && !names.contains(&format!("{channel}_input"))
                    {
                        return None;
                    }
                }
                let Some(channel) = name
                    .strip_suffix("_input")
                    .filter(|s| s.starts_with("temp"))
                else {
                    continue;
                };
                let index = channel.strip_prefix("temp")?.parse::<u16>().ok()?;
                if index == 0 || channel != format!("temp{index}") {
                    return None;
                }
                for (suffix, expected) in [
                    ("fault", "0"),
                    ("enable", "1"),
                    ("alarm", "0"),
                    ("max_alarm", "0"),
                    ("crit_alarm", "0"),
                    ("emergency_alarm", "0"),
                ] {
                    let flag = format!("{channel}_{suffix}");
                    if names.contains(&flag) && self.attribute(device, &flag)? != expected {
                        return None;
                    }
                }
                let value = linux_text::parse_millidegrees_celsius(&self.attribute(device, name)?)?;
                if !(0..=150_000).contains(&value) {
                    return None;
                }
                maximum = Some(maximum.unwrap_or(value).max(value));
                found = true;
            }
            if !found || self.names(device)? != names || self.attribute(device, "name")? != driver {
                return None;
            }
        }
        let after = self.controllers(root)?;
        if after.len() != controllers.len() {
            return None;
        }
        for (name, file) in controllers {
            if file.metadata().ok()?.ino() != after.get(&name)?.metadata().ok()?.ino() {
                return None;
            }
        }
        self.check()?;
        maximum
    }
}

pub(crate) fn thermal(deadline: Instant, cancel: &AtomicBool) -> Option<Timed<ThermalObservation>> {
    let observed_at = Instant::now();
    let scan = Scan { deadline, cancel };
    scan.check()?;
    let root = File::from(
        openat2(
            CWD,
            "/sys",
            DIRECTORY,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
        )
        .ok()?,
    );
    if fstatfs(&root).ok()?.f_type as u32 != SYSFS_MAGIC {
        return None;
    }
    let maximum = scan.maximum(&root)?;
    Some(Timed {
        observed_at,
        value: ThermalObservation {
            cpu_millidegrees_celsius: Some(maximum),
            ..Default::default()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::{fs, os::unix::fs::symlink, path::PathBuf, time::Duration};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "autoference-thermal-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let fixture = Self(root);
            fs::create_dir_all(fixture.0.join("class/hwmon")).unwrap();
            fixture
        }
        fn add(&self, id: u32, name: &str) -> PathBuf {
            let path = self.0.join(format!("device{id}"));
            fs::create_dir(&path).unwrap();
            fs::write(path.join("name"), name).unwrap();
            symlink(
                format!("../../device{id}"),
                self.0.join(format!("class/hwmon/hwmon{id}")),
            )
            .unwrap();
            path
        }
        fn maximum(&self) -> Option<i32> {
            Scan {
                deadline: deadline(),
                cancel: &AtomicBool::new(false),
            }
            .maximum(&File::open(&self.0).unwrap())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(3)
    }

    #[test]
    fn a_raced_walk_is_repeated_only_until_the_deadline() {
        use rustix::io::Errno;
        let cancel = AtomicBool::new(false);
        let scan = |ms| Scan { deadline: Instant::now() + Duration::from_millis(ms), cancel: &cancel };
        let mut calls = 0;
        assert_eq!(scan(5_000).retry(|| { calls += 1; if calls < 3 { Err(Errno::AGAIN) } else { Ok(7) } }), Some(7));
        assert_eq!(calls, 3);
        calls = 0;
        assert_eq!(scan(5_000).retry(|| -> rustix::io::Result<()> { calls += 1; Err(Errno::NOENT) }), None);
        assert_eq!(calls, 1);
        assert_eq!(scan(20).retry(|| -> rustix::io::Result<()> { Err(Errno::AGAIN) }), None);
    }

    #[test]
    fn attribute_requires_exact_bounded_utf8_without_truncation() {
        let f = Fixture::new();
        let root = File::open(&f.0).unwrap();
        let cancel = AtomicBool::new(false);
        let scan = Scan { deadline: deadline(), cancel: &cancel };
        let path = f.0.join("name");
        fs::write(&path, "x".repeat(64)).unwrap();
        assert_eq!(scan.attribute(&root, "name"), Some("x".repeat(64)));
        fs::write(&path, "x".repeat(65)).unwrap();
        assert_eq!(scan.attribute(&root, "name"), None);
        fs::write(&path, [0xff]).unwrap();
        assert_eq!(scan.attribute(&root, "name"), None);
    }

    #[test]
    fn maximum_uses_all_recognized_inputs_without_borrowing_other_devices() {
        let f = Fixture::new();
        let gpu = f.add(0, "amdgpu\n");
        fs::write(gpu.join("temp1_input"), "94000").unwrap();
        assert_eq!(f.maximum(), None);
        let a = f.add(1, "coretemp\n");
        fs::write(a.join("temp1_input"), "57000\n").unwrap();
        fs::write(a.join("temp2_input"), "64000\n").unwrap();
        assert_eq!(f.maximum(), Some(64000));
        let b = f.add(2, "k10temp");
        assert_eq!(f.maximum(), None);
        fs::write(b.join("temp1_input"), "78000").unwrap();
        assert_eq!(f.maximum(), Some(78000));
        fs::write(a.join("temp3_fault"), "1").unwrap();
        assert_eq!(f.maximum(), None);
        fs::remove_file(a.join("temp3_fault")).unwrap();
        fs::write(a.join("temp1_max_alarm"), "1").unwrap();
        assert_eq!(f.maximum(), None);
        fs::remove_file(a.join("temp1_max_alarm")).unwrap();
        for (flag, bad, good) in [
            ("fault", "1", "0"),
            ("enable", "0", "1"),
            ("crit_alarm", "1", "0"),
        ] {
            let path = a.join(format!("temp1_{flag}"));
            fs::write(&path, bad).unwrap();
            assert_eq!(f.maximum(), None);
            fs::write(&path, good).unwrap();
            assert_eq!(f.maximum(), Some(78000));
        }
        for invalid in ["-1", "150001", "47000C", &"1".repeat(65)] {
            fs::write(a.join("temp1_input"), invalid).unwrap();
            assert_eq!(f.maximum(), None);
        }
    }

    #[test]
    fn aliases_escaping_links_and_substituted_attributes_are_unavailable() {
        let f = Fixture::new();
        let device = f.add(0, "cpu_thermal");
        fs::write(device.join("temp1_input"), "65000").unwrap();
        let other = f.0.join("class/hwmon/hwmon1");
        for target in ["../../device0", "../../.."] {
            symlink(target, &other).unwrap();
            assert_eq!(f.maximum(), None);
            fs::remove_file(&other).unwrap();
        }
        symlink("temp1_input", device.join("temp2_input")).unwrap();
        assert_eq!(f.maximum(), None);
    }

    #[test]
    fn storage_observation_requires_retained_directory_and_live_budget() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let directory = File::open(&f.0).unwrap();
        let start = Instant::now();
        let sample = disk(&directory, deadline(), &cancel).unwrap();
        assert!(
            sample.observed_at >= start && sample.value.available_bytes <= sample.value.total_bytes
        );
        let device = f.add(0, "unknown");
        assert!(disk(
            &File::open(device.join("name")).unwrap(),
            deadline(),
            &cancel
        )
        .is_none());
        assert!(disk(&directory, start, &cancel).is_none());
        cancel.store(true, Ordering::Release);
        assert!(disk(&directory, deadline(), &cancel).is_none());
        assert!(thermal(deadline(), &cancel).is_none());
        assert!(Scan {
            deadline: deadline(),
            cancel: &cancel
        }
        .maximum(&directory)
        .is_none());
    }
}
