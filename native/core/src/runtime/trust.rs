//! R04 runtime trust (ADR-009). Before any external inference runtime is
//! executed, its closure (the executable plus every shared library in its
//! directory) is bound to one content identity, and that identity must carry
//! a recorded trust decision. Backend-neutral: nothing here parses
//! llama.cpp output or flags.
//!
//! shortcut: system libraries outside the runtime directory (libc, libstdc++,
//! drivers) are trusted as operating-system components, and the executable's
//! RUNPATH is not parsed, so a runtime that loads libraries from elsewhere is
//! not covered. Upgrade by parsing the dynamic section and binding every
//! resolved library once a reviewed ELF reader exists.
use super::{RuntimeError, REVIEWED_REVISION};
use autoference_contracts::file_identity::{digest_ordered_shards, FileStamp};
use serde_json::json;
use std::fs::File;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Domain separation for the closure identity; bump on any format change.
const CLOSURE_DOMAIN: &str = "autoference-runtime-closure-v1";

/// The four trust states. Only `Verified` and `LocallyTrusted` admit
/// execution; a missing decision is `Unverified`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrustState {
    /// A checked signature or attestation met the verified trust policy.
    /// Reserved: no checked signature path exists yet, so nothing grants it
    /// and a content hash never does.
    Verified,
    /// The user explicitly authorised this exact closure identity.
    LocallyTrusted,
    /// The default: no automatic execution.
    Unverified,
    /// Terminal: execution is prohibited.
    Revoked,
}

/// Why a runtime closure was refused. Carries no path or file name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosureError {
    /// The directory contains a symbolic link.
    Symlink,
    /// The directory or a member is not owned by the effective user, or is
    /// group- or world-writable.
    Ownership,
    /// The directory's or a member's access ACL grants write to someone
    /// other than the owner.
    Acl,
    /// An ancestor directory up to `/` is owned by another user (not root).
    AncestorOwner,
    /// An ancestor directory is group-writable.
    AncestorGroupWritable,
    /// An ancestor directory is world-writable (sticky included).
    AncestorWorldWritable,
    /// Import: a soname link leaves the source directory, or the link chain
    /// is too long or dangling.
    LinkEscapes,
    /// Import: a copied file is not a well-formed 64-bit little-endian ELF.
    NotElf,
    /// Refused when running as root.
    RootRefused,
    /// The executable is not exactly one entry of the directory.
    ExecutableNotMember,
    /// A member name is not UTF-8.
    InvalidName,
    /// The member set, an entry, a stamp or a digest changed.
    Changed,
    /// The running runtime maps a file that is neither a member, a held
    /// model file, nor a root-owned file without group or world write.
    UnmappedLibrary,
    /// Autoference's own folder can be read or entered by others (not 0700);
    /// it is refused, never changed.
    NotPrivate,
    /// No storage check exists for this platform yet: fail closed.
    Unsupported,
    Io,
}

impl ClosureError {
    /// Every reason, for exhaustive checks.
    pub const ALL: [Self; 16] = [
        Self::Symlink, Self::Ownership, Self::Acl, Self::AncestorOwner, Self::AncestorGroupWritable,
        Self::AncestorWorldWritable, Self::RootRefused, Self::ExecutableNotMember, Self::InvalidName,
        Self::Changed, Self::UnmappedLibrary, Self::LinkEscapes, Self::NotElf, Self::NotPrivate,
        Self::Unsupported, Self::Io,
    ];

    /// A stable reason code the UI can explain; never a path or file name.
    pub fn code(self) -> &'static str {
        self.reason().0
    }

    /// A plain explanation of what was found, naming the kind of file
    /// (never its path or name), for the user interface.
    pub fn explanation(self) -> &'static str {
        self.reason().1
    }

    fn reason(self) -> (&'static str, &'static str) {
        match self {
            Self::Symlink => ("runtime-symlink", "The runtime folder contains a symbolic link."),
            Self::Ownership => ("runtime-ownership", "The runtime folder or one of its files is owned by another user, or others can change it."),
            Self::Acl => ("runtime-acl", "An access control list lets someone other than you change the runtime folder or one of its files."),
            Self::AncestorOwner => ("runtime-ancestor-owner", "A parent directory is owned by another user."),
            Self::AncestorGroupWritable => ("runtime-ancestor-group-writable", "A parent directory is group-writable."),
            Self::AncestorWorldWritable => ("runtime-ancestor-world-writable", "A parent directory is world-writable."),
            Self::RootRefused => ("runtime-root", "Autoference does not run a runtime as the administrator (root)."),
            Self::ExecutableNotMember => ("runtime-executable-not-member", "The runtime program is not in the selected runtime folder."),
            Self::InvalidName => ("runtime-invalid-name", "A runtime file name is not valid text."),
            Self::Changed => ("runtime-changed", "The runtime changed after it was checked."),
            Self::UnmappedLibrary => ("runtime-unmapped-library", "The running runtime loaded a library from outside its checked folder."),
            Self::LinkEscapes => ("runtime-link-escapes", "A library link points outside the runtime folder."),
            Self::NotElf => ("runtime-not-elf", "A runtime file is not a 64-bit Linux program or library."),
            Self::NotPrivate => ("runtime-not-private", "Autoference's folder can be opened by other users."),
            Self::Unsupported => ("runtime-unsupported", "Autoference cannot check its folder on this system yet."),
            Self::Io => ("runtime-io", "A runtime file could not be read."),
        }
    }
}

/// Autoference's own folder for imported runtimes, trust decisions and the run
/// journal, held open only when every ancestor passes the ADR-009 walk. Parts
/// missing below the deepest existing ancestor are created 0700 through held
/// descriptors, so nothing is created under a refused chain. The folder is
/// never a symbolic link, is the effective user's, mode 0700 (refused, never
/// changed, otherwise) and carries no write ACL. A relative path is refused.
#[cfg(target_os = "linux")]
pub fn private_folder(path: &std::path::Path) -> Result<File, RuntimeError> {
    linux::private_folder(path)
}

/// The same checks for a folder already held, as the supervisor receives it.
#[cfg(target_os = "linux")]
pub fn check_private_folder(folder: &File) -> Result<(), RuntimeError> {
    linux::check_private(folder)
}

/// The `private_folder` checks for a status report: creates nothing, and
/// passes a missing folder only when it would be created below a passing chain
/// (not as root, not through a dangling link, in a parent the user can write).
#[cfg(target_os = "linux")]
pub fn probe_private_folder(path: &std::path::Path) -> Result<(), RuntimeError> {
    linux::probe_private(path).map(drop)
}

/// No storage adapter on this system yet, so the folder is refused.
#[cfg(not(any(target_os = "linux", windows)))]
pub fn private_folder(_: &std::path::Path) -> Result<File, RuntimeError> {
    Err(RuntimeError::Closure(ClosureError::Unsupported))
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn probe_private_folder(_: &std::path::Path) -> Result<(), RuntimeError> {
    Err(RuntimeError::Closure(ClosureError::Unsupported))
}

#[cfg(windows)]
pub fn private_folder(path: &std::path::Path) -> Result<File, RuntimeError> {
    private_folder_at(path).map(|(held, _)| held)
}

/// For a status report: creates nothing, and a missing folder passes.
#[cfg(windows)]
pub fn probe_private_folder(path: &std::path::Path) -> Result<(), RuntimeError> {
    match path.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => private_folder_at(path).map(drop),
    }
}

/// Autoference's own folder on Windows, held open so that nobody can move or
/// delete it, and the path read back from it.
#[cfg(windows)]
pub fn private_folder_at(path: &std::path::Path) -> Result<(File, std::path::PathBuf), RuntimeError> {
    autoference_windows_fs::private_folder(path).map_err(private_folder_error)
}

#[cfg(windows)]
pub(super) fn private_folder_error(error: autoference_windows_fs::InspectError) -> RuntimeError {
    use autoference_windows_fs::InspectError;
    RuntimeError::Closure(match error {
        InspectError::NonPrivate => ClosureError::NotPrivate,
        InspectError::UnsupportedVolume => ClosureError::Unsupported,
        _ => ClosureError::Io,
    })
}

/// A recorded decision. `claimed_revision` is what the user declared when
/// trusting the runtime, not evidence that the binary is that revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrustDecision {
    pub state: TrustState,
    pub claimed_revision: Option<String>,
}

/// The trust store's answer for one closure identity.
pub trait TrustLookup {
    /// A missing record answers `Unverified`; `Err` means the store could
    /// not answer, and the runtime is refused either way.
    fn decision(&self, identity: &str) -> Result<TrustDecision, RuntimeError>;
}

/// One member: a regular file of the runtime directory, held open.
struct Member {
    name: String,
    executable: bool,
    stamp: FileStamp,
    sha256: String,
    #[cfg(target_os = "linux")]
    id: (u64, u64),
}

/// The sorted names of everything in a copied runtime's folder.
#[cfg(windows)]
fn windows_names(path: &std::path::Path) -> Result<Vec<String>, RuntimeError> {
    let io = |_| RuntimeError::Closure(ClosureError::Io);
    let mut names = std::fs::read_dir(path).map_err(io)?
        .map(|entry| entry.map_err(io)?.file_name().into_string().map_err(|_| RuntimeError::Closure(ClosureError::InvalidName)))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort();
    Ok(names)
}

/// The executable and the shared libraries beside it, each held open with
/// its stamp and digest, plus the directory handle used to re-list them.
pub struct RuntimeClosure {
    directory: Option<File>,
    #[cfg(windows)]
    path: std::path::PathBuf,
    files: Vec<File>,
    members: Vec<Member>,
    identity: String,
    max_bytes: u64,
}

impl RuntimeClosure {
    /// Bind `executable` to the shared libraries of `directory`, its own
    /// directory opened `O_DIRECTORY | O_NOFOLLOW`. Members are the regular
    /// files named `*.so` or `*.so.*` plus the executable's own entry; other
    /// entries are ignored, and any symbolic link refuses the closure. The
    /// directory and every member must be owned by the effective user (not
    /// root) without group or world write. Linux only.
    #[cfg(target_os = "linux")]
    pub fn inspect(
        directory: File,
        executable: &File,
        max_bytes: u64,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self, RuntimeError> {
        let wanted = linux::file_id(executable)?;
        let entries = linux::members(&directory, wanted)?;
        let mut files = Vec::with_capacity(entries.len());
        let mut members = Vec::with_capacity(entries.len());
        for (name, id, file) in entries {
            members.push(Member {
                stamp: FileStamp::capture(&file)?,
                executable: id == wanted,
                name,
                sha256: String::new(),
                id,
            });
            files.push(file);
        }
        Self::hashed(Some(directory), files, members, max_bytes, deadline, cancel)
    }

    /// Bind a copy made by `import_windows`: its held folder and the path read
    /// back from it. Every file in it is a member, held so that nobody can
    /// write or delete it; a link or a folder in it refuses the closure.
    #[cfg(windows)]
    pub fn inspect_copy(
        directory: File,
        path: std::path::PathBuf,
        executable: &str,
        max_bytes: u64,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self, RuntimeError> {
        let (mut files, mut members) = (Vec::new(), Vec::new());
        for name in windows_names(&path)? {
            let file = super::import_windows::open_fixed(&path.join(&name))?;
            members.push(Member {
                stamp: FileStamp::capture(&file)?, executable: name.eq_ignore_ascii_case(executable), name, sha256: String::new(),
            });
            files.push(file);
        }
        if !members.iter().any(|member| member.executable) {
            return Err(RuntimeError::Closure(ClosureError::ExecutableNotMember));
        }
        let closure = Self::hashed(Some(directory), files, members, max_bytes, deadline, cancel)?;
        Ok(Self { path, ..closure })
    }

    fn hashed(
        directory: Option<File>,
        mut files: Vec<File>,
        mut members: Vec<Member>,
        max_bytes: u64,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self, RuntimeError> {
        let content = digest_ordered_shards(&mut files, max_bytes, deadline, cancel)?;
        for ((member, file), sha256) in members.iter_mut().zip(&files).zip(content.shard_sha256) {
            member.stamp.verify(file)?;
            member.sha256 = sha256;
        }
        let listed: Vec<_> = members.iter().map(|m| json!({
            "name": m.name, "executable": m.executable, "bytes": m.stamp.byte_len(), "sha256": m.sha256,
        })).collect();
        let identity = autoference_contracts::digest(&json!({"domain": CLOSURE_DOMAIN, "members": listed}))
            .ok_or(RuntimeError::Closure(ClosureError::Io))?;
        Ok(Self {
            directory, files, members, identity, max_bytes,
            #[cfg(windows)]
            path: Default::default(),
        })
    }

    /// SHA-256 over the canonical sorted (name, executable, size, SHA-256)
    /// member list with a domain prefix. Content identity, not provenance.
    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// The executable member's raw file SHA-256 (the historical
    /// single-binary `server_sha256` contract field).
    pub fn executable_sha256(&self) -> &str {
        &self.members[self.executable_index()].sha256
    }

    /// The held directory, absent only for single-file test fixtures.
    #[cfg(windows)]
    pub(crate) fn names(&self) -> Vec<&str> {
        self.members.iter().map(|member| member.name.as_str()).collect()
    }

    pub(crate) fn directory(&self) -> Option<&File> {
        self.directory.as_ref()
    }

    pub(crate) fn executable(&self) -> &File {
        &self.files[self.executable_index()]
    }

    fn executable_index(&self) -> usize {
        // `inspect` admits exactly one executable member.
        self.members.iter().position(|m| m.executable).unwrap_or_default()
    }

    /// Re-list the directory (same member names, each still the held inode,
    /// still no symbolic link, ownership unchanged), then re-verify every
    /// held member's stamp and digest. Refuses on any difference.
    pub fn recheck(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), RuntimeError> {
        #[cfg(target_os = "linux")]
        if let Some(directory) = &self.directory {
            let wanted = self.members[self.executable_index()].id;
            let listed = linux::members(directory, wanted)?;
            if listed.len() != self.members.len()
                || listed.iter().zip(&self.members).any(|((name, id, _), m)| *name != m.name || *id != m.id)
            {
                return Err(RuntimeError::Closure(ClosureError::Changed));
            }
        }
        #[cfg(windows)]
        if self.directory.is_some() && windows_names(&self.path)?.iter().ne(self.members.iter().map(|m| &m.name)) {
            return Err(RuntimeError::Closure(ClosureError::Changed));
        }
        for (member, file) in self.members.iter().zip(&self.files) {
            member.stamp.verify(file)?;
        }
        let content = digest_ordered_shards(&mut self.files, self.max_bytes, deadline, cancel)?;
        if content.shard_sha256.iter().ne(self.members.iter().map(|m| &m.sha256)) {
            return Err(RuntimeError::Closure(ClosureError::Changed));
        }
        for (member, file) in self.members.iter().zip(&self.files) {
            member.stamp.verify(file)?;
        }
        Ok(())
    }

    /// ADR-009, Linux: every file-backed mapping of the running process `pid`
    /// is a member, one of `also` (the held model files, which the runtime
    /// may map), or a root-owned file without group or world write (system
    /// libraries), or the node of `card`, never executable. Detects a library the loader took from outside the
    /// closure (an absolute `RUNPATH`, `dlopen`); its initialisers have run.
    #[cfg(target_os = "linux")]
    pub(crate) fn check_mappings(&self, pid: u32, also: &[File],
        card: Option<crate::hardware::graphics_card::GraphicsCard>) -> Result<(), RuntimeError> {
        let mut allowed: Vec<_> = self.members.iter().map(|m| m.id).collect();
        for file in also {
            allowed.push(linux::file_id(file)?);
        }
        linux::foreign_mapping(pid, &allowed, card)
    }

    /// The only way to a `TrustedRuntime`: look up this closure's own
    /// identity. Refuses `Unverified` and `Revoked`, and a record whose
    /// claimed revision is not `REVIEWED_REVISION` (incompatible).
    // shortcut: storage depends on core, so visibility cannot restrict
    // `TrustLookup` to the SQLite trust store; any crate can implement it.
    // Seal the trait once the store moves into a crate core can depend on.
    pub fn trust(self, store: &impl TrustLookup) -> Result<TrustedRuntime, RuntimeError> {
        let decision = store.decision(&self.identity)?;
        if !matches!(decision.state, TrustState::LocallyTrusted | TrustState::Verified) {
            return Err(RuntimeError::Untrusted(decision.state));
        }
        if decision.claimed_revision.as_deref() != Some(REVIEWED_REVISION) {
            return Err(RuntimeError::RevisionMismatch);
        }
        Ok(TrustedRuntime { closure: self, state: decision.state })
    }
}

/// A closure whose identity carries a `LocallyTrusted` or `Verified`
/// decision for the reviewed revision. The only input to `ObservedRuntime`.
pub struct TrustedRuntime {
    pub(crate) closure: RuntimeClosure,
    state: TrustState,
}

impl TrustedRuntime {
    pub fn state(&self) -> TrustState {
        self.state
    }

    pub fn identity(&self) -> &str {
        self.closure.identity()
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{ClosureError, RuntimeError};
    use rustix::fd::AsFd;
    use rustix::fs::{accessat, chmodat, fgetxattr, fstat, mkdirat, openat, openat2, statat, Access, AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags, Stat, CWD};
    use rustix::io::Errno;
    use rustix::process::geteuid;
    use std::fs::File;

    fn refuse(error: ClosureError) -> RuntimeError {
        RuntimeError::Closure(error)
    }

    // Field widths of `Stat` differ by architecture.
    #[allow(clippy::useless_conversion)]
    fn id(stat: &Stat) -> (u64, u64) {
        (u64::from(stat.st_dev), u64::from(stat.st_ino))
    }

    pub(super) fn file_id(file: &File) -> Result<(u64, u64), RuntimeError> {
        Ok(id(&fstat(file).map_err(|_| refuse(ClosureError::Io))?))
    }

    /// The `check_owner` rule of scope preparation, for any file type.
    fn owned(stat: &Stat) -> Result<(), RuntimeError> {
        let owner = geteuid();
        if owner.is_root() {
            return Err(refuse(ClosureError::RootRefused));
        }
        if stat.st_uid != owner.as_raw() || stat.st_mode & 0o022 != 0 {
            return Err(refuse(ClosureError::Ownership));
        }
        Ok(())
    }

    /// Refuses an access ACL granting write beyond the owner: a named user or
    /// group, the owning group, or others, with write the mask (if any) does
    /// not remove. Checked before the mode, so an ACL is its own reason
    /// (with an ACL the mode's group bits show the mask). Read through the
    /// held descriptor; no ACL support or no ACL passes.
    fn acl(file: impl AsFd) -> Result<(), RuntimeError> {
        const USER: u16 = 0x02;
        const GROUP_OBJ: u16 = 0x04;
        const GROUP: u16 = 0x08;
        const MASK: u16 = 0x10;
        const OTHER: u16 = 0x20;
        let refused = || refuse(ClosureError::Acl);
        let mut value = [0u8; 4 + 8 * 1024];
        let len = match fgetxattr(file, "system.posix_acl_access", &mut value[..]) {
            Ok(len) => len,
            Err(Errno::NODATA | Errno::NOTSUP) => return Ok(()),
            Err(_) => return Err(refused()),
        };
        let value = &value[..len];
        if len < 4 || (len - 4) % 8 != 0 || value[..4] != 2u32.to_le_bytes() {
            return Err(refused());
        }
        let entries = value[4..].as_chunks::<8>().0.iter().map(|e| (u16::from_le_bytes([e[0], e[1]]), u16::from_le_bytes([e[2], e[3]])));
        let mask = entries.clone().find(|(tag, _)| *tag == MASK).map(|(_, perm)| perm);
        let mask_writes = mask.is_none_or(|perm| perm & 2 != 0);
        if entries.clone().any(|(tag, perm)| perm & 2 != 0 && (tag == OTHER || (mask_writes && matches!(tag, USER | GROUP_OBJ | GROUP)))) {
            return Err(refused());
        }
        Ok(())
    }

    /// Walks `..` from the held directory to `/`: each ancestor is owned by
    /// the effective user or root and not group- or world-writable, with no
    /// sticky-bit exception. Defense in depth: identity is bound to content.
    fn ancestors(directory: &File, stat: &Stat) -> Result<(), RuntimeError> {
        let io = |_| refuse(ClosureError::Io);
        let parent = |dir: &dyn AsFd| openat(dir, "..", OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty());
        let (mut below, mut held) = (id(stat), parent(directory).map_err(io)?);
        for _ in 0..4096 {
            let stat = fstat(&held).map_err(io)?;
            ancestor(&stat)?;
            if id(&stat) == below {
                return Ok(()); // `/` is its own parent.
            }
            below = id(&stat);
            held = parent(&held).map_err(io)?;
        }
        Err(refuse(ClosureError::AncestorOwner))
    }

    /// One ancestor: the effective user's or root's, not group- or world-writable.
    fn ancestor(stat: &Stat) -> Result<(), RuntimeError> {
        if stat.st_uid != geteuid().as_raw() && stat.st_uid != 0 {
            return Err(refuse(ClosureError::AncestorOwner));
        }
        if stat.st_mode & 0o002 != 0 {
            return Err(refuse(ClosureError::AncestorWorldWritable));
        }
        if stat.st_mode & 0o020 != 0 {
            return Err(refuse(ClosureError::AncestorGroupWritable));
        }
        Ok(())
    }

    pub(super) fn check_private(folder: &File) -> Result<(), RuntimeError> {
        let stat = fstat(folder).map_err(|_| refuse(ClosureError::Io))?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
            return Err(refuse(ClosureError::Io));
        }
        acl(folder)?;
        owned(&stat)?;
        // Exactly 0700: a folder the owner cannot write or enter is no usable store either.
        if stat.st_mode & 0o777 != 0o700 {
            return Err(refuse(ClosureError::NotPrivate));
        }
        ancestors(folder, &stat)
    }

    pub(super) fn private_folder(path: &std::path::Path) -> Result<File, RuntimeError> {
        walk(path, true)?.ok_or(refuse(ClosureError::Io))
    }

    /// The same walk without creating anything: `None` when the folder is
    /// missing but would be created below a passing chain.
    pub(super) fn probe_private(path: &std::path::Path) -> Result<Option<File>, RuntimeError> {
        walk(path, false)
    }

    fn walk(path: &std::path::Path, create: bool) -> Result<Option<File>, RuntimeError> {
        let io = |_| refuse(ClosureError::Io);
        if !path.is_absolute() {
            return Err(refuse(ClosureError::Io));
        }
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        // The deepest existing part; the folder itself is never opened through a link.
        let (mut missing, mut existing) = (Vec::new(), path);
        let mut held = loop {
            let link = if missing.is_empty() { OFlags::NOFOLLOW } else { OFlags::empty() };
            match openat(CWD, existing, flags | link, Mode::empty()) {
                Ok(fd) => break File::from(fd),
                Err(Errno::NOENT) => {
                    missing.push(existing.file_name().ok_or(refuse(ClosureError::Io))?);
                    existing = existing.parent().ok_or(refuse(ClosureError::Io))?;
                }
                // With O_DIRECTORY a final link fails ENOTDIR (or ELOOP); say which.
                Err(Errno::LOOP | Errno::NOTDIR) if missing.is_empty() => {
                    let link = statat(CWD, existing, AtFlags::SYMLINK_NOFOLLOW)
                        .is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::Symlink);
                    return Err(refuse(if link { ClosureError::Symlink } else { ClosureError::Io }));
                }
                Err(_) => return Err(refuse(ClosureError::Io)),
            }
        };
        if !missing.is_empty() {
            let stat = fstat(&held).map_err(io)?;
            // Refused before anything is created; `check_private` would refuse the folder anyway.
            if geteuid().is_root() {
                return Err(refuse(ClosureError::RootRefused));
            }
            ancestor(&stat)?;
            ancestors(&held, &stat)?;
            // A dangling link where the first missing part goes: creating it fails, so say why.
            let first = missing.last().ok_or(refuse(ClosureError::Io))?;
            if statat(&held, *first, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::Symlink) {
                return Err(refuse(ClosureError::Symlink));
            }
            if !create {
                // `mkdirat` below needs write and search in the deepest existing part (`Io` there too).
                accessat(&held, ".", Access::WRITE_OK | Access::EXEC_OK, AtFlags::EACCESS).map_err(io)?;
                return Ok(None);
            }
            for name in missing.into_iter().rev() {
                // Another process may create it first; the opened folder is still checked below.
                match mkdirat(&held, name, Mode::from_raw_mode(0o700)) {
                    // The umask may have cleared bits; only a folder created here is ever set.
                    Ok(()) => chmodat(&held, name, Mode::from_raw_mode(0o700), AtFlags::empty()).map_err(io)?,
                    Err(Errno::EXIST) => {}
                    Err(error) => return Err(io(error)),
                }
                held = File::from(openat(&held, name, flags | OFlags::NOFOLLOW, Mode::empty()).map_err(io)?);
            }
        }
        check_private(&held)?;
        Ok(Some(held))
    }

    fn library(name: &[u8]) -> bool {
        name.ends_with(b".so") || name.windows(4).any(|w| w == b".so.")
    }

    /// Name, (dev, ino) and a held handle of each member.
    type Listing = Vec<(String, (u64, u64), File)>;

    /// Sorted members; exactly one is `executable`.
    pub(super) fn members(directory: &File, executable: (u64, u64)) -> Result<Listing, RuntimeError> {
        let io = |_| refuse(ClosureError::Io);
        let stat = fstat(directory).map_err(io)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
            return Err(refuse(ClosureError::Io));
        }
        acl(directory)?;
        owned(&stat)?;
        ancestors(directory, &stat)?;
        let mut members = Vec::new();
        for entry in Dir::read_from(directory).map_err(io)? {
            let entry = entry.map_err(io)?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            let stat = statat(directory, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Symlink => return Err(refuse(ClosureError::Symlink)),
                FileType::RegularFile => {}
                _ => continue,
            }
            if !library(name.to_bytes()) && id(&stat) != executable {
                continue;
            }
            let name = name.to_str().map_err(|_| refuse(ClosureError::InvalidName))?;
            let file = open_member(directory, name, id(&stat))?;
            members.push((name.to_owned(), id(&stat), file));
        }
        members.sort_by(|a, b| a.0.cmp(&b.0));
        if members.iter().filter(|(_, member, _)| *member == executable).count() != 1 {
            return Err(refuse(ClosureError::ExecutableNotMember));
        }
        Ok(members)
    }

    /// Fail closed: a mapping whose path no longer names the mapped inode
    /// (deleted, replaced, `memfd`, anonymous inode) refuses.
    // shortcut: compares the path's (st_dev, st_ino) after matching the maps inode
    // number, because maps prints the superblock device, which differs from
    // st_dev on btrfs subvolumes; a same-user path swap between mapping and
    // stat is out of scope (ADR-009). Upgrade to map_files once unprivileged.
    pub(super) fn foreign_mapping(pid: u32, allowed: &[(u64, u64)],
        card: Option<crate::hardware::graphics_card::GraphicsCard>) -> Result<(), RuntimeError> {
        let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).map_err(|_| refuse(ClosureError::Io))?;
        let mut seen = std::collections::HashSet::new();
        let mut on_card = false;
        for line in maps.lines() {
            // address perms offset dev inode, then the path (may hold spaces).
            let (mut fields, mut rest) = ([""; 5], line);
            for field in &mut fields {
                rest = rest.trim_start();
                (*field, rest) = rest.split_at(rest.find(' ').unwrap_or(rest.len()));
            }
            let inode: u64 = fields[4].parse().map_err(|_| refuse(ClosureError::Io))?;
            let path = rest.trim_start().replace("\\012", "\n");
            let executable = fields[1].contains('x');
            if inode == 0 || !seen.insert((path.clone(), executable)) {
                continue;
            }
            let unmapped = || refuse(ClosureError::UnmappedLibrary);
            let stat = rustix::fs::stat(path.as_str()).map_err(|_| unmapped())?;
            let (dev, ino) = id(&stat);
            if ino != inode {
                return Err(unmapped());
            }
            if !executable && card.is_some_and(|card| card.is_node(&stat)) {
                on_card = true;
                continue;
            }
            if !allowed.contains(&(dev, ino)) && (stat.st_uid != 0 || stat.st_mode & 0o022 != 0) {
                return Err(unmapped());
            }
        }
        // A run asked for the card that never opened it is not a run on it.
        if card.is_some() && !on_card {
            return Err(refuse(ClosureError::UnmappedLibrary));
        }
        Ok(())
    }

    /// Open one listed member beneath the held directory, never following a
    /// link, and confirm it is still the listed inode, with no write ACL
    /// and the ownership rule.
    fn open_member(directory: &File, name: &str, listed: (u64, u64)) -> Result<File, RuntimeError> {
        let fd = openat2(
            directory,
            name,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
        )
        .map_err(|_| refuse(ClosureError::Changed))?;
        let stat = fstat(&fd).map_err(|_| refuse(ClosureError::Io))?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile || id(&stat) != listed {
            return Err(refuse(ClosureError::Changed));
        }
        acl(&fd)?;
        owned(&stat)?;
        Ok(File::from(fd))
    }
}

/// Unit-test fixtures: a single-file closure without a directory listing,
/// so cross-platform tests can reach `ObservedRuntime`. Not visible outside
/// this crate's test build.
#[cfg(test)]
pub(crate) mod fixture {
    use super::*;

    pub(crate) struct Trusting(pub TrustState, pub &'static str);
    impl TrustLookup for Trusting {
        fn decision(&self, _: &str) -> Result<TrustDecision, RuntimeError> {
            Ok(TrustDecision { state: self.0, claimed_revision: Some(self.1.to_owned()) })
        }
    }

    pub(crate) fn closure(executable: File, max_bytes: u64) -> Result<RuntimeClosure, RuntimeError> {
        let member = Member {
            name: "runtime".into(),
            executable: true,
            stamp: FileStamp::capture(&executable)?,
            sha256: String::new(),
            #[cfg(target_os = "linux")]
            id: (0, 0),
        };
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        RuntimeClosure::hashed(None, vec![executable], vec![member], max_bytes, deadline, &AtomicBool::new(false))
    }

    pub(crate) fn trusted(executable: File) -> TrustedRuntime {
        closure(executable, 1024).unwrap().trust(&Trusting(TrustState::LocallyTrusted, REVIEWED_REVISION)).unwrap()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, DirBuilderExt, OpenOptionsExt, PermissionsExt};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    /// A private runtime directory: 0700, members 0755 / 0644.
    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            Self::within(&private_base())
        }
        fn within(base: &Path) -> Self {
            let path = base.join(format!(
                "autoference-trust-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            let dir = Self(path);
            dir.write("server", b"runtime-stub", 0o755);
            dir.write("libengine.so.1.2.0", b"engine-v1", 0o644);
            dir.write("libbackend.so", b"backend-v1", 0o644);
            dir.write("notes.txt", b"ignored", 0o644);
            dir
        }
        fn write(&self, name: &str, bytes: &[u8], mode: u32) {
            let path = self.0.join(name);
            let _ = std::fs::remove_file(&path);
            std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&path).unwrap();
            std::fs::write(&path, bytes).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        fn inspect_with(&self, max_bytes: u64, deadline: Instant, cancel: &AtomicBool) -> Result<RuntimeClosure, RuntimeError> {
            let executable = File::open(self.0.join("server")).unwrap();
            RuntimeClosure::inspect(File::open(&self.0).unwrap(), &executable, max_bytes, deadline, cancel)
        }
        fn inspect(&self) -> Result<RuntimeClosure, RuntimeError> {
            self.inspect_with(1 << 20, deadline(), &AtomicBool::new(false))
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A test base whose ancestors pass the ADR-009 walk: the per-user runtime
    /// directory where set (`/tmp` is world-writable), else beside the test binary.
    fn private_base() -> PathBuf {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_dir());
        runtime.unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned())
    }

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    /// Test lookup: exactly the listed identities carry a decision.
    struct Store(Vec<(String, TrustState, &'static str)>);
    impl TrustLookup for Store {
        fn decision(&self, identity: &str) -> Result<TrustDecision, RuntimeError> {
            Ok(match self.0.iter().find(|(id, _, _)| id == identity) {
                Some((_, state, revision)) => TrustDecision { state: *state, claimed_revision: Some((*revision).into()) },
                None => TrustDecision { state: TrustState::Unverified, claimed_revision: None },
            })
        }
    }
    fn trusting(identity: &str) -> Store {
        Store(vec![(identity.to_owned(), TrustState::LocallyTrusted, REVIEWED_REVISION)])
    }

    #[test]
    fn the_closure_covers_the_executable_and_every_library_but_nothing_else() {
        let dir = Dir::new();
        let closure = dir.inspect().unwrap();
        let names: Vec<_> = closure.members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["libbackend.so", "libengine.so.1.2.0", "server"]);
        let trusted = closure.trust(&trusting(&dir.inspect().unwrap().identity)).unwrap();
        assert_eq!(trusted.state(), TrustState::LocallyTrusted);
        // An unrelated file changes nothing.
        dir.write("notes.txt", b"changed", 0o644);
        assert_eq!(dir.inspect().unwrap().identity, trusted.identity());
    }

    #[test]
    fn a_changed_library_or_executable_is_a_new_unverified_identity() {
        let dir = Dir::new();
        let store = trusting(&dir.inspect().unwrap().identity);
        dir.write("libengine.so.1.2.0", b"engine-v2", 0o644);
        let library = dir.inspect().unwrap();
        assert!(matches!(library.trust(&store), Err(RuntimeError::Untrusted(TrustState::Unverified))));
        dir.write("libengine.so.1.2.0", b"engine-v1", 0o644);
        dir.write("server", b"runtime-stub-2", 0o755);
        assert!(matches!(dir.inspect().unwrap().trust(&store), Err(RuntimeError::Untrusted(TrustState::Unverified))));
        dir.write("server", b"runtime-stub", 0o755);
        assert!(dir.inspect().unwrap().trust(&store).is_ok());
    }

    #[test]
    fn unknown_revoked_and_wrong_revision_records_refuse() {
        let dir = Dir::new();
        let id = dir.inspect().unwrap().identity;
        assert!(matches!(dir.inspect().unwrap().trust(&Store(vec![])), Err(RuntimeError::Untrusted(TrustState::Unverified))));
        let revoked = Store(vec![(id.clone(), TrustState::Revoked, REVIEWED_REVISION)]);
        assert!(matches!(dir.inspect().unwrap().trust(&revoked), Err(RuntimeError::Untrusted(TrustState::Revoked))));
        let other = Store(vec![(id, TrustState::LocallyTrusted, "0123456789abcdef0123456789abcdef01234567")]);
        assert!(matches!(dir.inspect().unwrap().trust(&other), Err(RuntimeError::RevisionMismatch)));
    }

    #[test]
    fn a_symlink_anywhere_in_the_directory_is_refused() {
        let dir = Dir::new();
        symlink("libengine.so.1.2.0", dir.0.join("libengine.so.1")).unwrap();
        assert!(matches!(dir.inspect(), Err(RuntimeError::Closure(ClosureError::Symlink))));
    }

    #[test]
    fn group_writable_members_or_directory_are_refused() {
        let dir = Dir::new();
        std::fs::set_permissions(dir.0.join("libbackend.so"), std::fs::Permissions::from_mode(0o664)).unwrap();
        assert!(matches!(dir.inspect(), Err(RuntimeError::Closure(ClosureError::Ownership))));
        std::fs::set_permissions(dir.0.join("libbackend.so"), std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(dir.inspect().is_ok());
        std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o770)).unwrap();
        assert!(matches!(dir.inspect(), Err(RuntimeError::Closure(ClosureError::Ownership))));
    }

    #[test]
    fn an_executable_outside_the_directory_is_refused() {
        let (dir, other) = (Dir::new(), Dir::new());
        let executable = File::open(other.0.join("server")).unwrap();
        let refused = RuntimeClosure::inspect(File::open(&dir.0).unwrap(), &executable, 1 << 20, deadline(), &AtomicBool::new(false));
        assert!(matches!(refused, Err(RuntimeError::Closure(ClosureError::ExecutableNotMember))));
    }

    #[test]
    fn recheck_refuses_changed_stamps_added_libraries_and_renamed_members() {
        let cancel = AtomicBool::new(false);
        let dir = Dir::new();
        let mut closure = dir.inspect().unwrap();
        closure.recheck(deadline(), &cancel).unwrap();
        // Same bytes, new stamp: the held inode was touched.
        let held = std::fs::OpenOptions::new().write(true).open(dir.0.join("libbackend.so")).unwrap();
        held.set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
        assert!(matches!(closure.recheck(deadline(), &cancel), Err(RuntimeError::Identity(_))));

        let mut closure = dir.inspect().unwrap();
        dir.write("libggml-extra.so", b"late backend", 0o644);
        assert!(matches!(closure.recheck(deadline(), &cancel), Err(RuntimeError::Closure(ClosureError::Changed))));
        std::fs::remove_file(dir.0.join("libggml-extra.so")).unwrap();

        // Group write granted after inspection: same inode, same bytes.
        let mut closure = dir.inspect().unwrap();
        std::fs::set_permissions(dir.0.join("libengine.so.1.2.0"), std::fs::Permissions::from_mode(0o664)).unwrap();
        assert!(matches!(closure.recheck(deadline(), &cancel), Err(RuntimeError::Closure(ClosureError::Ownership))));
        std::fs::set_permissions(dir.0.join("libengine.so.1.2.0"), std::fs::Permissions::from_mode(0o644)).unwrap();

        // Rename-replace leaves the held inode untouched; the entry changed.
        let mut closure = dir.inspect().unwrap();
        dir.write("staged", b"engine-v1", 0o644);
        std::fs::rename(dir.0.join("staged"), dir.0.join("libengine.so.1.2.0")).unwrap();
        assert!(matches!(closure.recheck(deadline(), &cancel), Err(RuntimeError::Closure(ClosureError::Changed))));
    }

    #[test]
    fn cancel_deadline_and_budget_are_honoured_while_hashing() {
        let dir = Dir::new();
        let refused = |result: Result<RuntimeClosure, RuntimeError>| result.err();
        assert_eq!(refused(dir.inspect_with(1 << 20, deadline(), &AtomicBool::new(true))),
            Some(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Cancelled)));
        assert_eq!(refused(dir.inspect_with(1 << 20, Instant::now(), &AtomicBool::new(false))),
            Some(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Deadline)));
        assert_eq!(refused(dir.inspect_with(8, deadline(), &AtomicBool::new(false))),
            Some(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Limit)));
        let mut closure = dir.inspect().unwrap();
        assert_eq!(closure.recheck(deadline(), &AtomicBool::new(true)),
            Err(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Cancelled)));
    }

    #[test]
    fn a_mapped_file_outside_the_closure_refuses_unless_held_or_system() {
        let dir = Dir::new();
        let closure = dir.inspect().unwrap();
        // This test binary is mapped, user-owned and not a member.
        assert_eq!(closure.check_mappings(std::process::id(), &[], None),
            Err(RuntimeError::Closure(ClosureError::UnmappedLibrary)));
        // Held (as the model is), it passes; the system libraries are root-owned.
        let own = File::open(std::env::current_exe().unwrap()).unwrap();
        let own = [own];
        assert_eq!(closure.check_mappings(std::process::id(), &own, None), Ok(()));
        // Asked for a card this process never opened.
        assert_eq!(closure.check_mappings(std::process::id(), &own, Some(crate::hardware::graphics_card::GraphicsCard::fixture())),
            Err(RuntimeError::Closure(ClosureError::UnmappedLibrary)));
    }

    const MAIN_C: &str = r#"
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>
int mark(void);
int main(int argc, char **argv) {
    if (argc > 1 && mmap(0, 1, PROT_READ, MAP_PRIVATE, open(argv[1], O_RDONLY), 0) == MAP_FAILED) return 2;
    char c;
    if (write(1, "r", 1) != 1 || read(0, &c, 1) < 0) return 3;
    return mark();
}
"#;

    fn cc(args: &[&std::ffi::OsStr]) {
        let status = std::process::Command::new("cc").args(args).status().expect("a C compiler (cc)");
        assert!(status.success(), "cc failed");
    }

    /// An upstream-shaped build: `server` in the closure directory B needs
    /// `libmark.so` and carries `RUNPATH runpath`; a same-named library sits
    /// in a second directory A beside a user-owned `model`. Built with `cc`
    /// at test time; modes set explicitly, since the umask may add group write.
    fn runpath_build(runpath: impl Fn(&Path) -> String) -> (Dir, Dir) {
        let b = Dir::new();
        let a = Dir(b.0.with_extension("a"));
        std::fs::DirBuilder::new().mode(0o700).create(&a.0).unwrap();
        std::fs::write(a.0.join("main.c"), MAIN_C).unwrap();
        std::fs::write(a.0.join("mark.c"), "int mark(void) { return 0; }\n").unwrap();
        a.write("model", b"model-bytes", 0o600);
        for dir in [&a.0, &b.0] {
            let lib = dir.join("libmark.so");
            cc(&["-shared".as_ref(), "-fPIC".as_ref(), "-o".as_ref(), lib.as_os_str(), a.0.join("mark.c").as_os_str()]);
            std::fs::set_permissions(&lib, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let server = b.0.join("server");
        std::fs::remove_file(&server).unwrap();
        let (search, rpath) = (format!("-L{}", b.0.display()), format!("-Wl,-rpath,{}", runpath(&a.0)));
        cc(&["-o".as_ref(), server.as_os_str(), a.0.join("main.c").as_os_str(), search.as_ref(), "-lmark".as_ref(),
            "-Wl,--enable-new-dtags".as_ref(), rpath.as_ref()]);
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
        (b, a)
    }

    /// Runs `server model` until it reports its libraries loaded and the
    /// model mapped, then applies `check` to its PID and lets it exit.
    fn while_running<R>(b: &Dir, model: &Path, check: impl FnOnce(u32) -> R) -> R {
        run_with(&b.0.join("server"), Some(model), None, check)
    }

    /// Runs `server [model]` with `LD_LIBRARY_PATH` exactly `library` (or
    /// none) until it reports its libraries loaded, applies `check` to its
    /// PID and lets it exit.
    fn run_with<R>(server: &Path, model: Option<&Path>, library: Option<String>, check: impl FnOnce(u32) -> R) -> R {
        use std::io::{Read, Write};
        use std::process::{Command, Stdio};
        let mut command = Command::new(server);
        command.args(model).env_remove("LD_LIBRARY_PATH").stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(library) = library {
            command.env("LD_LIBRARY_PATH", library);
        }
        let mut child = command.spawn().unwrap();
        let mut ready = [0; 1];
        child.stdout.take().unwrap().read_exact(&mut ready).unwrap();
        let result = check(child.id());
        child.stdin.take().unwrap().write_all(b"x").unwrap();
        assert!(child.wait().unwrap().success());
        result
    }

    #[test]
    fn a_library_loaded_through_an_absolute_runpath_outside_the_closure_refuses() {
        let unmapped = Err(RuntimeError::Closure(ClosureError::UnmappedLibrary));
        let held = |model: &Path| vec![File::open(model).unwrap()];
        // RUNPATH names A: B's member is listed and hashed while the loader
        // maps A's same-named copy.
        let (b, a) = runpath_build(|a| a.display().to_string());
        let model = a.0.join("model");
        let closure = b.inspect().unwrap();
        assert_eq!(while_running(&b, &model, |pid| closure.check_mappings(pid, &held(&model), None)), unmapped);
        // Control: the loader takes the member from B; the held model may be mapped.
        let (b, a) = runpath_build(|_| "$ORIGIN".into());
        let model = a.0.join("model");
        let closure = b.inspect().unwrap();
        assert_eq!(while_running(&b, &model, |pid| closure.check_mappings(pid, &held(&model), None)), Ok(()));
        assert_eq!(while_running(&b, &model, |pid| closure.check_mappings(pid, &[], None)), unmapped);
    }

    /// `setfacl -m spec path`; false when the tool or ACL support is absent.
    fn setfacl(spec: &str, path: &Path) -> bool {
        let status = std::process::Command::new("setfacl").args(["-m", spec]).arg(path).status();
        status.is_ok_and(|status| status.success())
    }

    #[test]
    fn a_write_grant_in_an_access_acl_refuses_member_or_directory() {
        let acl = Some(RuntimeError::Closure(ClosureError::Acl));
        let dir = Dir::new();
        let library = dir.0.join("libbackend.so");
        // A named user's write that the mask removes grants nothing: accepted.
        if !setfacl("u:65534:rw,m::r", &library) {
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "skip: setfacl or ACL support is absent");
            return;
        }
        assert!(dir.inspect().is_ok());
        // Unmasked, it refuses as an ACL, not by the mode it also changes.
        assert!(setfacl("u:65534:rw", &library));
        assert_eq!(dir.inspect().err(), acl);
        let dir = Dir::new();
        assert!(setfacl("g:65534:rwx", &dir.0));
        assert_eq!(dir.inspect().err(), acl);
    }

    #[test]
    fn a_writable_ancestor_refuses_even_with_the_sticky_bit() {
        let outer = Dir(private_base().join(format!("autoference-trust-outer-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))));
        std::fs::DirBuilder::new().mode(0o700).create(&outer.0).unwrap();
        let dir = Dir::within(&outer.0);
        assert!(dir.inspect().is_ok());
        for (mode, kind) in [
            (0o777, ClosureError::AncestorWorldWritable),
            (0o1777, ClosureError::AncestorWorldWritable),
            (0o720, ClosureError::AncestorGroupWritable),
        ] {
            std::fs::set_permissions(&outer.0, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(dir.inspect().err(), Some(RuntimeError::Closure(kind)), "{mode:o}");
        }
    }

    #[test]
    fn the_private_folder_is_created_only_below_a_safe_chain_and_never_changed() {
        let outer = Dir(private_base().join(format!("autoference-root-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))));
        std::fs::DirBuilder::new().mode(0o700).create(&outer.0).unwrap();
        let mode = |path: &Path| std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777;
        let root = outer.0.join("data").join("autoference");
        // A status probe passes the missing folder and creates nothing.
        assert_eq!(probe_private_folder(&root), Ok(()));
        assert!(!outer.0.join("data").exists(), "created by a probe");
        let held = private_folder(&root).unwrap();
        assert_eq!((mode(&outer.0.join("data")), mode(&root)), (0o700, 0o700));
        assert_eq!(check_private_folder(&held), Ok(()));
        assert!(private_folder(&root).is_ok(), "an existing folder reopens");
        // Below the held descriptor, as the application imports into it.
        let through = PathBuf::from(format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&held))).join("runtimes");
        assert_eq!(probe_private_folder(&through), Ok(()));
        assert!(private_folder(&through).is_ok() && root.join("runtimes").is_dir());
        // A group-writable ancestor: refused, and nothing is created below it.
        std::fs::set_permissions(&outer.0, std::fs::Permissions::from_mode(0o720)).unwrap();
        let other = outer.0.join("other");
        assert_eq!(private_folder(&other.join("autoference")).err(), Some(RuntimeError::Closure(ClosureError::AncestorGroupWritable)));
        assert_eq!(probe_private_folder(&other.join("autoference")).err(), Some(RuntimeError::Closure(ClosureError::AncestorGroupWritable)));
        assert!(!other.exists(), "created under a refused chain");
        assert_eq!(private_folder(&root).err(), Some(RuntimeError::Closure(ClosureError::AncestorGroupWritable)));
        assert_eq!(check_private_folder(&held).err(), Some(RuntimeError::Closure(ClosureError::AncestorGroupWritable)));
        std::fs::set_permissions(&outer.0, std::fs::Permissions::from_mode(0o700)).unwrap();
        // Readable by others: refused, and the mode is left as found.
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o750)).unwrap();
        assert_eq!(private_folder(&root).err(), Some(RuntimeError::Closure(ClosureError::NotPrivate)));
        assert_eq!(probe_private_folder(&root).err(), Some(RuntimeError::Closure(ClosureError::NotPrivate)));
        assert_eq!(mode(&root), 0o750);
        // Owner-only but not 0700 is refused too.
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o500)).unwrap();
        assert_eq!(private_folder(&root).err(), Some(RuntimeError::Closure(ClosureError::NotPrivate)));
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        // The folder itself is never a symbolic link; a relative path is refused.
        symlink(&root, outer.0.join("link")).unwrap();
        assert_eq!(private_folder(&outer.0.join("link")).err(), Some(RuntimeError::Closure(ClosureError::Symlink)));
        assert_eq!(probe_private_folder(&outer.0.join("link")).err(), Some(RuntimeError::Closure(ClosureError::Symlink)));
        assert!(private_folder(Path::new("relative/autoference")).is_err());
        // The probe agrees with creation: a dangling link where a missing part goes,
        // and a parent the user cannot write, are refused by both.
        symlink(outer.0.join("nowhere"), outer.0.join("dangling")).unwrap();
        let below = outer.0.join("dangling").join("autoference");
        assert_eq!(probe_private_folder(&below).err(), Some(RuntimeError::Closure(ClosureError::Symlink)));
        assert_eq!(private_folder(&below).err(), Some(RuntimeError::Closure(ClosureError::Symlink)));
        assert!(!outer.0.join("nowhere").exists(), "created through a dangling link");
        let locked = outer.0.join("locked");
        std::fs::DirBuilder::new().mode(0o500).create(&locked).unwrap();
        let below = locked.join("data").join("autoference");
        assert_eq!(probe_private_folder(&below).err(), Some(RuntimeError::Closure(ClosureError::Io)));
        assert_eq!(private_folder(&below).err(), Some(RuntimeError::Closure(ClosureError::Io)));
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!locked.join("data").exists(), "created in an unwritable parent");
    }

    #[test]
    fn every_refusal_has_its_own_path_free_reason_code() {
        let codes: std::collections::HashSet<_> = ClosureError::ALL.iter().map(|e| e.code()).collect();
        assert_eq!(codes.len(), ClosureError::ALL.len());
        assert!(codes.iter().all(|code| code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')));
        let texts: std::collections::HashSet<_> = ClosureError::ALL.iter().map(|e| e.explanation()).collect();
        assert_eq!(texts.len(), ClosureError::ALL.len());
        assert!(texts.iter().all(|text| !text.contains('/')), "an explanation names a path");
    }

    /// An upstream-shaped shared build in a 0775 directory: `server` needs
    /// `libmark.so.1`, which needs `libbase.so.1`, each a soname chain
    /// (`libX.so -> libX.so.1 -> libX.so.1.2.0`) of 0775 files, and each
    /// object's RUNPATH names the build directory itself, as CMake does.
    fn upstream_build() -> Dir {
        use std::os::unix::fs::symlink;
        let source = Dir(private_base().join(format!("autoference-trust-build-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))));
        std::fs::DirBuilder::new().mode(0o700).create(&source.0).unwrap();
        let at = |name: &str| source.0.join(name);
        std::fs::write(at("main.c"), MAIN_C).unwrap();
        std::fs::write(at("base.c"), "int base(void) { return 0; }\n").unwrap();
        std::fs::write(at("mark.c"), "int base(void);\nint mark(void) { return base(); }\n").unwrap();
        let search = format!("-L{}", source.0.display());
        let rpath = format!("-Wl,-rpath,{}", source.0.display());
        for (lib, extra) in [("base", vec![]), ("mark", vec![search.as_str(), "-lbase"])] {
            let (file, soname) = (format!("lib{lib}.so.1.2.0"), format!("lib{lib}.so.1"));
            let mut args: Vec<std::ffi::OsString> = vec!["-shared".into(), "-fPIC".into(), format!("-Wl,-soname,{soname}").into(),
                "-o".into(), at(&file).into(), at(&format!("{lib}.c")).into(), "-Wl,--enable-new-dtags".into(), rpath.as_str().into()];
            args.extend(extra.iter().map(|&arg| arg.into()));
            cc(&args.iter().map(|arg| arg.as_os_str()).collect::<Vec<_>>());
            symlink(&file, at(&soname)).unwrap();
            symlink(&soname, at(&format!("lib{lib}.so"))).unwrap();
        }
        cc(&["-o".as_ref(), at("server").as_os_str(), at("main.c").as_os_str(), search.as_ref(), "-lmark".as_ref(),
            "-Wl,--enable-new-dtags".as_ref(), rpath.as_ref()]);
        for name in ["server", "libmark.so.1.2.0", "libbase.so.1.2.0"] {
            std::fs::set_permissions(at(name), std::fs::Permissions::from_mode(0o775)).unwrap();
        }
        std::fs::set_permissions(&source.0, std::fs::Permissions::from_mode(0o775)).unwrap();
        source
    }

    /// Every entry: name, mode and link target or bytes.
    fn snapshot(dir: &Path) -> Vec<(String, u32, Vec<u8>)> {
        use std::os::unix::fs::MetadataExt;
        let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|entry| {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let content = if meta.file_type().is_symlink() {
                std::fs::read_link(&path).unwrap().into_os_string().into_encoded_bytes()
            } else {
                std::fs::read(&path).unwrap()
            };
            (path.file_name().unwrap().to_string_lossy().into_owned(), meta.mode(), content)
        }).collect();
        entries.sort();
        entries
    }

    fn destination() -> Dir {
        let dir = Dir(private_base().join(format!("autoference-trust-import-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))));
        std::fs::DirBuilder::new().mode(0o700).create(&dir.0).unwrap();
        dir
    }

    fn import(source: &Dir, destination: &Dir) -> Result<crate::runtime::import::ImportedRuntime, RuntimeError> {
        crate::runtime::import::import_runtime(
            &File::open(&source.0).unwrap(), "server", &File::open(&destination.0).unwrap(), 1 << 24, &AtomicBool::new(false),
        )
    }

    #[test]
    fn an_upstream_shaped_build_imports_into_an_untrusted_pinned_closure() {
        let source = upstream_build();
        let before = snapshot(&source.0);
        // Refused in place (its 0775 directory, then its links).
        assert_eq!(RuntimeClosure::inspect(File::open(&source.0).unwrap(), &File::open(source.0.join("server")).unwrap(),
            1 << 24, deadline(), &AtomicBool::new(false)).err(), Some(RuntimeError::Closure(ClosureError::Ownership)));
        let destination = destination();
        let imported = import(&source, &destination).unwrap();
        assert_eq!(snapshot(&source.0), before, "the source changed");
        let [folder] = &std::fs::read_dir(&destination.0).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>()[..] else { panic!() };
        let copied: Vec<_> = snapshot(folder).into_iter().map(|(name, mode, _)| (name, mode & 0o7777)).collect();
        assert_eq!(copied, [("libbase.so.1".into(), 0o400), ("libmark.so.1".into(), 0o400), ("server".into(), 0o500)]);
        let closure = RuntimeClosure::inspect(imported.directory, &imported.executable, 1 << 24, deadline(), &AtomicBool::new(false)).unwrap();
        // A new identity with no decision: never trusted by the import itself.
        assert_eq!(RuntimeClosure::inspect(File::open(folder).unwrap(), &File::open(folder.join("server")).unwrap(),
            1 << 24, deadline(), &AtomicBool::new(false)).unwrap().trust(&Store(vec![])).err(),
            Some(RuntimeError::Untrusted(TrustState::Unverified)));
        // Pinned to the held copy the loader maps only members; unpinned,
        // RUNPATH maps the source build's libraries and the check refuses.
        let pinned = format!("/proc/{}/fd/{}", std::process::id(), std::os::fd::AsRawFd::as_raw_fd(closure.directory().unwrap()));
        let server = folder.join("server");
        assert_eq!(run_with(&server, None, Some(pinned), |pid| closure.check_mappings(pid, &[], None)), Ok(()));
        assert_eq!(run_with(&server, None, None, |pid| closure.check_mappings(pid, &[], None)),
            Err(RuntimeError::Closure(ClosureError::UnmappedLibrary)));
    }

    /// The layout of the official downloads: backends beside the program that
    /// nothing links to.
    #[test]
    fn loadable_backends_are_imported_only_when_none_is_linked() {
        let source = upstream_build();
        let at = |name: &str| source.0.join(name);
        let library = |name: &str, needs: &[&str]| {
            let (output, soname, search) = (at(name), format!("-Wl,-soname,{name}"), format!("-L{}", source.0.display()));
            let base = at("base.c");
            let mut args: Vec<&std::ffi::OsStr> = vec!["-shared".as_ref(), "-fPIC".as_ref(), soname.as_ref(), "-o".as_ref(), output.as_ref(),
                base.as_ref(), search.as_ref(), "-Wl,--no-as-needed".as_ref()];
            args.extend(needs.iter().map(|need| std::ffi::OsStr::new(*need)));
            cc(&args);
        };
        let link = |needs: &str| cc(&["-o".as_ref(), at("server").as_os_str(), at("main.c").as_os_str(), format!("-L{}", source.0.display()).as_ref(),
            "-lmark".as_ref(), "-Wl,--no-as-needed".as_ref(), needs.as_ref(), format!("-Wl,-rpath,{}", source.0.display()).as_ref()]);
        let imported = || {
            let destination = destination();
            let folder = import(&source, &destination).unwrap().directory;
            let names = rustix::fs::Dir::read_from(&folder).unwrap().map(|entry| entry.unwrap().file_name().to_str().unwrap().to_owned());
            let mut names: Vec<_> = names.filter(|name| name.starts_with("libggml")).collect();
            names.sort();
            names
        };
        library("libggml-only-vulkan-needs.so.1", &[]);
        library("libggml-vulkan.so", &["-l:libggml-only-vulkan-needs.so.1"]);
        library("libggml-cpu-real.so.1", &[]);
        std::os::unix::fs::symlink("libggml-cpu-real.so.1", at("libggml-cpu-x64.so")).unwrap();
        library("libggml-rpc.so", &[]);
        library("libggml.so.1", &[]);
        // A program without the shared library loads no backends.
        assert_eq!(imported(), [""; 0]);
        link("-l:libggml.so.1");
        assert_eq!(imported(), ["libggml-cpu-x64.so", "libggml-only-vulkan-needs.so.1", "libggml-vulkan.so", "libggml.so.1"]);
        library("libggml-cpu.so.1", &[]);
        library("libggml.so.1", &["-l:libggml-cpu.so.1"]);
        assert_eq!(imported(), ["libggml-cpu.so.1", "libggml.so.1"]);
    }

    #[test]
    fn a_link_leaving_the_source_refuses_the_import_and_leaves_nothing() {
        let source = upstream_build();
        std::fs::remove_file(source.0.join("libmark.so.1")).unwrap();
        std::os::unix::fs::symlink(source.0.join("libmark.so.1.2.0"), source.0.join("libmark.so.1")).unwrap();
        let destination = destination();
        assert_eq!(import(&source, &destination).err(), Some(RuntimeError::Closure(ClosureError::LinkEscapes)));
        assert_eq!(std::fs::read_dir(&destination.0).unwrap().count(), 0);
    }

    #[test]
    fn a_copy_changed_after_import_refuses_at_the_recheck() {
        let source = upstream_build();
        let destination = destination();
        let imported = import(&source, &destination).unwrap();
        let mut closure = RuntimeClosure::inspect(imported.directory, &imported.executable, 1 << 24, deadline(), &AtomicBool::new(false)).unwrap();
        assert_eq!(closure.recheck(deadline(), &AtomicBool::new(false)), Ok(()));
        let folder = std::fs::read_dir(&destination.0).unwrap().next().unwrap().unwrap().path();
        let library = folder.join("libbase.so.1");
        std::fs::set_permissions(&library, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::OpenOptions::new().append(true).open(&library).unwrap().write_all(b"x").unwrap();
        assert!(closure.recheck(deadline(), &AtomicBool::new(false)).is_err());
    }
}
