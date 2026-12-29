//! The production delegated cgroup v2 parent for one supervised run. It
//! replaces the development harness `tools/delegated_scope.py`.
//!
//! The application runs a role of its own executable through
//! `scope_command`, a transient `systemd-run --user --scope -p Delegate=yes`.
//! Inside, `acquire` proves the scope from `/proc/self/cgroup` and the cgroup2
//! mount. It requires `cpu memory pids` to be delegated, moves the process into
//! `<scope>/sup`, creates `<scope>/work` and enables the controllers there.
//! `work` is the parent handed to scope preparation.
//!
//! It is never root and makes no persistent host change: systemd removes the
//! transient scope with `sup` when the last process exits. Every refusal is a
//! stable, path-free code, and there is no fallback to an unbounded run.
use rustix::process::geteuid;
use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Absolute, from a fixed system location; never looked up in `PATH`.
pub const SYSTEMD_RUN: &str = "/usr/bin/systemd-run";
/// Controllers that must be delegated. `cpuset` is enabled as well when it is
/// delegated; without it placement falls back to quota plus affinity (ADR-007).
pub const REQUIRED_CONTROLLERS: [&str; 3] = ["cpu", "memory", "pids"];
const SUPERVISOR: &str = "sup";
const WORK: &str = "work";
const MAX_READ: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeRefusal {
    Root,
    /// `/proc/self/cgroup` is not a single cgroup v2 (`0::`) entry.
    NotUnified,
    /// The process is not in a transient `.scope` unit.
    NotTransientScope,
    /// No single cgroup2 mount of the hierarchy root.
    NoCgroup2Mount,
    /// The scope directory is not owned by us or is group- or world-writable.
    Ownership,
    /// Another process shares the scope.
    NotSoleMember,
    /// `cpu memory pids` are not all delegated to the scope.
    NotDelegated,
    /// The enabled controllers did not read back as written.
    Readback,
    Io,
}

impl ScopeRefusal {
    /// A stable reason code for the user interface; never a path.
    pub fn code(self) -> &'static str {
        match self {
            Self::Root => "reference_scope_root",
            Self::NotUnified => "reference_scope_not_unified",
            Self::NotTransientScope => "reference_scope_not_transient",
            Self::NoCgroup2Mount => "reference_scope_no_cgroup2",
            Self::Ownership => "reference_scope_ownership",
            Self::NotSoleMember => "reference_scope_not_sole",
            Self::NotDelegated => "reference_scope_not_delegated",
            Self::Readback => "reference_scope_readback",
            Self::Io => "reference_scope_io",
        }
    }
}

/// `systemd-run` with a transient, delegated, collected user scope, ready for
/// the program's own arguments. The scope runs the program in place (same
/// PID, the caller stays its parent); it ends when its last process exits.
pub fn scope_command(program: &Path) -> Command {
    let mut command = Command::new(SYSTEMD_RUN);
    command.args(["--user", "--scope", "--quiet", "--collect", "-p", "Delegate=yes", "--"]).arg(program);
    command
}

/// The proven scope. `work` is the delegated parent for scope preparation.
#[derive(Debug)]
pub struct DelegatedScope {
    work: PathBuf,
    cpuset: bool,
}

impl DelegatedScope {
    /// A fresh handle on `<scope>/work` for `prepare_linux_scope`.
    pub fn work(&self) -> Result<File, ScopeRefusal> {
        File::open(&self.work).map_err(|_| ScopeRefusal::Io)
    }

    /// The scope itself. It and everything started in it end together.
    pub fn directory(&self) -> &Path {
        self.work.parent().unwrap_or(&self.work)
    }

    /// Whether `cpuset` is delegated and enabled (otherwise affinity placement).
    pub fn cpuset(&self) -> bool {
        self.cpuset
    }

    /// Remove the empty `work` directory; systemd removes the rest of the
    /// scope when the process exits.
    pub fn release(self) -> Result<(), ScopeRefusal> {
        fs::remove_dir(&self.work).map_err(|_| ScopeRefusal::Io)
    }
}

/// Prove the transient scope and create `sup` and `work`. Call it first in the
/// supervisor role, while the process is still alone in its scope.
pub fn acquire() -> Result<DelegatedScope, ScopeRefusal> {
    let euid = geteuid();
    if euid.is_root() {
        return Err(ScopeRefusal::Root);
    }
    let relative = scope_path(&read(Path::new("/proc/self/cgroup"))?)?.to_owned();
    let mount = cgroup2_mount(&read(Path::new("/proc/self/mountinfo"))?)?.to_owned();
    let scope = Path::new(&mount).join(relative.trim_start_matches('/'));
    let metadata = fs::metadata(&scope).map_err(|_| ScopeRefusal::Io)?;
    if !owned(metadata.is_dir(), metadata.uid(), metadata.mode(), euid.as_raw()) {
        return Err(ScopeRefusal::Ownership);
    }
    sole_member(&read(&scope.join("cgroup.procs"))?, std::process::id())?;
    let cpuset = delegated(&read(&scope.join("cgroup.controllers"))?)?;
    let enable = enabled(cpuset);
    let (supervisor, work) = (scope.join(SUPERVISOR), scope.join(WORK));
    // A leftover directory is not ours to reuse: create both fresh, 0755
    // whatever the umask, as scope preparation refuses a group-writable parent.
    let mut fresh = fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut fresh, 0o755);
    fresh.create(&supervisor).map_err(|_| ScopeRefusal::Io)?;
    fresh.create(&work).map_err(|_| ScopeRefusal::Io)?;
    // Leave the scope's own node empty first (no internal processes rule).
    fs::write(supervisor.join("cgroup.procs"), std::process::id().to_string()).map_err(|_| ScopeRefusal::Io)?;
    for directory in [&scope, &work] {
        fs::write(directory.join("cgroup.subtree_control"), &enable).map_err(|_| ScopeRefusal::Io)?;
        read_back(&read(&directory.join("cgroup.subtree_control"))?, cpuset)?;
    }
    Ok(DelegatedScope { work, cpuset })
}

fn read(path: &Path) -> Result<String, ScopeRefusal> {
    use std::io::Read;
    let mut text = String::new();
    File::open(path).and_then(|file| file.take(MAX_READ).read_to_string(&mut text)).map_err(|_| ScopeRefusal::Io)?;
    Ok(text)
}

/// The scope's path below the cgroup2 root, from `/proc/self/cgroup`: exactly
/// one `0::/…​.scope` line, absolute, with no `.` or `..` component.
fn scope_path(cgroup: &str) -> Result<&str, ScopeRefusal> {
    let mut lines = cgroup.lines().filter(|line| !line.is_empty());
    let (Some(line), None) = (lines.next(), lines.next()) else { return Err(ScopeRefusal::NotUnified) };
    let path = line.strip_prefix("0::").ok_or(ScopeRefusal::NotUnified)?;
    let clean = path.starts_with('/') && path.split('/').skip(1).all(|part| !matches!(part, "" | "." | ".."));
    if !clean || !path.ends_with(".scope") {
        return Err(ScopeRefusal::NotTransientScope);
    }
    Ok(path)
}

/// The mount point of the one cgroup2 mount of the hierarchy root, from
/// `/proc/self/mountinfo`. An escaped (`\NNN`) mount point is refused.
fn cgroup2_mount(mountinfo: &str) -> Result<&str, ScopeRefusal> {
    let mut found = mountinfo.lines().filter_map(|line| {
        let (fields, rest) = line.split_once(" - ")?;
        let fields: Vec<&str> = fields.split(' ').collect();
        (rest.split(' ').next() == Some("cgroup2") && fields.get(3) == Some(&"/")).then(|| fields.get(4).copied())?
    });
    match (found.next(), found.next()) {
        (Some(mount), None) if mount.starts_with('/') && !mount.contains('\\') => Ok(mount),
        _ => Err(ScopeRefusal::NoCgroup2Mount),
    }
}

/// A recorded same-boot scope is gone only if its current cgroup2 path is
/// absent. Do not follow a final symlink or treat access failures as absence.
pub fn recorded_scope_gone(path: &Path) -> bool {
    use rustix::fs::{openat2, Mode, OFlags, ResolveFlags, CWD};
    use std::os::fd::AsRawFd;

    let Ok(mounts) = read(Path::new("/proc/self/mountinfo")) else { return false; };
    let Ok(root) = cgroup2_mount(&mounts) else { return false; };
    // A mount on an ancestor can hide the listed cgroup2 mount. Check the
    // visible mount ID and keep that directory pinned through the lookup.
    let Ok(dir) = openat2(CWD, root, OFlags::PATH | OFlags::CLOEXEC | OFlags::DIRECTORY, Mode::empty(),
        ResolveFlags::NO_SYMLINKS) else { return false; };
    let Ok(info) = read(Path::new(&format!("/proc/self/fdinfo/{}", dir.as_raw_fd()))) else { return false; };
    let Some(id) = info.lines().find_map(|line| line.strip_prefix("mnt_id:"))
        .and_then(|value| value.trim().parse::<u64>().ok()) else { return false; };
    if !recorded_scope_under_root(path, &mounts, id) { return false; }
    let Ok(relative) = path.strip_prefix(root) else { return false; };
    matches!(openat2(&dir, relative, OFlags::PATH | OFlags::CLOEXEC, Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV),
        Err(rustix::io::Errno::NOENT))
}

fn recorded_scope_under_root(path: &Path, mounts: &str, visible_mount: u64) -> bool {
    // A capped read can end on a line boundary and omit another root.
    if mounts.len() as u64 >= MAX_READ || !mounts.ends_with('\n') {
        return false;
    }
    let (Some(raw), Ok(root)) = (path.to_str(), cgroup2_mount(mounts)) else { return false; };
    let Some(relative) = raw.strip_prefix(root) else { return false; };
    // Path::strip_prefix would silently normalize repeated separators and dots.
    if raw.bytes().any(|b| b.is_ascii_control()) || raw.ends_with("/.scope")
        || scope_path(&format!("0::{relative}")).is_err()
        || scope_path(&format!("0::{raw}")).is_err()
    {
        return false;
    }
    // A second mount covering the hierarchy or a parent of the recorded scope
    // can hide a live directory even when the cgroup2 root itself is unique.
    let mut covering = 0;
    for line in mounts.lines() {
        let Some((fields, rest)) = line.split_once(" - ") else { return false; };
        let mut fields = fields.split_whitespace();
        let Some(id) = fields.next().and_then(|s| s.parse::<u64>().ok()) else { return false; };
        let Some(point) = fields.nth(3) else { return false; };
        if fields.next().is_none() || rest.split_whitespace().count() < 3 {
            return false;
        }
        if Path::new(point).starts_with(root) && path.starts_with(point) {
            if id != visible_mount { return false; }
            covering += 1;
        }
    }
    covering == 1
}

/// `check_owner` of scope preparation: a directory of ours, not group- or
/// world-writable.
fn owned(is_dir: bool, uid: u32, mode: u32, euid: u32) -> bool {
    is_dir && uid == euid && mode & 0o022 == 0
}

fn sole_member(procs: &str, pid: u32) -> Result<(), ScopeRefusal> {
    let members: Vec<&str> = procs.split_whitespace().collect();
    if members != [pid.to_string()] {
        return Err(ScopeRefusal::NotSoleMember);
    }
    Ok(())
}

/// Whether every required controller is listed; `Ok(true)` when `cpuset` is too.
fn delegated(controllers: &str) -> Result<bool, ScopeRefusal> {
    let listed: Vec<&str> = controllers.split_whitespace().collect();
    if !REQUIRED_CONTROLLERS.iter().all(|wanted| listed.contains(wanted)) {
        return Err(ScopeRefusal::NotDelegated);
    }
    Ok(listed.contains(&"cpuset"))
}

/// The enabled set read back must be what was written: all required
/// controllers, and `cpuset` exactly when it was delegated.
fn read_back(subtree_control: &str, cpuset: bool) -> Result<(), ScopeRefusal> {
    if delegated(subtree_control) != Ok(cpuset) {
        return Err(ScopeRefusal::Readback);
    }
    Ok(())
}

fn enabled(cpuset: bool) -> String {
    let extra = if cpuset { &["cpuset"][..] } else { &[] };
    REQUIRED_CONTROLLERS.iter().chain(extra).map(|name| format!("+{name}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: &str = "0::/user.slice/user-1000.slice/app.slice/run-p42-i7.scope\n";

    #[test]
    fn scope_path_accepts_one_unified_scope_line_only() {
        assert_eq!(scope_path(SCOPE), Ok("/user.slice/user-1000.slice/app.slice/run-p42-i7.scope"));
        // A hybrid host lists v1 hierarchies too.
        assert_eq!(scope_path(&format!("12:cpu,cpuacct:/x\n{SCOPE}")), Err(ScopeRefusal::NotUnified));
        assert_eq!(scope_path(""), Err(ScopeRefusal::NotUnified));
        assert_eq!(scope_path("1:name=systemd:/a.scope\n"), Err(ScopeRefusal::NotUnified));
        assert_eq!(scope_path("1::/a.scope\n"), Err(ScopeRefusal::NotUnified));
        // A service or session cgroup is not a transient scope.
        assert_eq!(scope_path("0::/user.slice/user-1000.slice/app.slice/app.service\n"), Err(ScopeRefusal::NotTransientScope));
        for bad in ["0::a.scope", "0::/a/../b.scope", "0::/a//b.scope", "0::/./b.scope", "0::/"] {
            assert_eq!(scope_path(bad), Err(ScopeRefusal::NotTransientScope), "{bad}");
        }
    }

    #[test]
    fn cgroup2_mount_needs_exactly_one_root_mount() {
        let host = "25 1 0:22 / /sys rw - sysfs sysfs rw\n49 47 0:30 / /sys/fs/cgroup rw,nosuid shared:7 - cgroup2 cgroup2 rw,nsdelegate\n";
        assert_eq!(cgroup2_mount(host), Ok("/sys/fs/cgroup"));
        assert_eq!(cgroup2_mount("25 1 0:22 / /sys rw - sysfs sysfs rw\n"), Err(ScopeRefusal::NoCgroup2Mount));
        // A cgroup1 mount and a cgroup2 bind of a subtree do not count.
        let v1 = "30 25 0:26 / /sys/fs/cgroup/cpu rw - cgroup cgroup rw,cpu\n";
        let bind = "51 47 0:30 /user.slice /mnt/sub rw - cgroup2 cgroup2 rw\n";
        assert_eq!(cgroup2_mount(&format!("{v1}{bind}")), Err(ScopeRefusal::NoCgroup2Mount));
        // Two root mounts are ambiguous.
        let second = "52 47 0:30 / /other rw - cgroup2 cgroup2 rw\n";
        assert_eq!(cgroup2_mount(&format!("{host}{second}")), Err(ScopeRefusal::NoCgroup2Mount));
        let escaped = "49 47 0:30 / /sys/fs/cgroup\\040x rw - cgroup2 cgroup2 rw\n";
        assert_eq!(cgroup2_mount(escaped), Err(ScopeRefusal::NoCgroup2Mount));
    }

    #[test]
    fn recorded_scope_requires_visible_cgroup_mount_even_with_mounted_ancestors() {
        let mounts = "1 0 0:1 / / rw - ext4 root rw\n\
            47 1 0:2 / /sys rw - sysfs sysfs rw\n\
            49 47 0:30 / /sys/fs/cgroup rw - cgroup2 cgroup2 rw\n";
        let path = Path::new("/sys/fs/cgroup/user.slice/run-a.scope");
        assert!(recorded_scope_under_root(path, mounts, 49));
        let hidden = format!("{mounts}50 47 0:33 / /sys/fs rw - tmpfs tmpfs rw\n");
        assert!(!recorded_scope_under_root(path, &hidden, 50));
    }

    #[test]
    fn recorded_scope_requires_an_unambiguous_complete_mount_and_clean_path() {
        let mount = "49 47 0:30 / /cg rw - cgroup2 cgroup2 rw\n";
        let path = Path::new("/cg/user.slice/run-a.scope");
        assert!(recorded_scope_under_root(path, mount, 49));
        for bad in ["cg/a.scope", "/cg2/a.scope", "/cg/../a.scope", "/cg/./a.scope",
            "/cg//a.scope", "/cg/.scope", "/cg/a.scope\n", "/cg/a.service", "/cg/a.scope/work"] {
            assert!(!recorded_scope_under_root(Path::new(bad), mount, 49));
        }
        for bad in [mount.trim_end().to_owned(), mount.repeat(2), mount.replace(" / ", " /sub "),
            format!("{mount}50 49 0:33 / /cg/user.slice rw - tmpfs tmpfs rw\n"),
            format!("{mount}50 49 0:33 / /other rw - cgroup2\n"),
            format!("{mount}50 49 0:33 / /other rw - tmpfs tmpfs {}\n", "x".repeat(MAX_READ as usize))] {
            assert!(!recorded_scope_under_root(path, &bad, 49));
        }
    }

    #[test]
    fn controllers_must_include_cpu_memory_and_pids() {
        assert_eq!(delegated("cpu memory pids\n"), Ok(false));
        assert_eq!(delegated("cpuset cpu io memory pids"), Ok(true));
        for missing in ["memory pids", "cpu pids", "cpu memory", "", "cpuset io"] {
            assert_eq!(delegated(missing), Err(ScopeRefusal::NotDelegated), "{missing}");
        }
        assert_eq!(enabled(false), "+cpu +memory +pids");
        assert_eq!(enabled(true), "+cpu +memory +pids +cpuset");
        assert_eq!(read_back("cpu memory pids\n", false), Ok(()));
        assert_eq!(read_back("cpuset cpu memory pids", true), Ok(()));
        for (text, cpuset) in [("cpu memory", false), ("cpu memory pids", true), ("cpuset cpu memory pids", false), ("", false)] {
            assert_eq!(read_back(text, cpuset), Err(ScopeRefusal::Readback), "{text}");
        }
    }

    #[test]
    fn scope_must_be_ours_alone() {
        assert!(owned(true, 1000, 0o40755, 1000));
        assert!(!owned(true, 1001, 0o40755, 1000));
        assert!(!owned(true, 1000, 0o40775, 1000));
        assert!(!owned(true, 1000, 0o40757, 1000));
        assert!(!owned(false, 1000, 0o100644, 1000));
        assert_eq!(sole_member("42\n", 42), Ok(()));
        assert_eq!(sole_member("42\n43\n", 42), Err(ScopeRefusal::NotSoleMember));
        assert_eq!(sole_member("", 42), Err(ScopeRefusal::NotSoleMember));
        assert_eq!(sole_member("43\n", 42), Err(ScopeRefusal::NotSoleMember));
    }

    #[test]
    fn scope_command_uses_the_absolute_systemd_run_and_a_delegated_collected_scope() {
        let command = scope_command(Path::new("/opt/app"));
        assert_eq!(command.get_program(), SYSTEMD_RUN);
        let args: Vec<_> = command.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(args, ["--user", "--scope", "--quiet", "--collect", "-p", "Delegate=yes", "--", "/opt/app"]);
    }
}
