//! Actual temporary-directory rename + durable publication journal fixture.
//! No production publisher, path picker, no-replace API, hardware test or
//! download. Only freshly created disposable fixtures are mutated here.
#![forbid(unsafe_code)]
use autoference_core::local_model::AuthorizedLocalSelection;
use autoference_storage::model_journal::publication::{
    self, Location, Phase, PublicationKey, Recovery,
};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PARTS: [&str; 2] = ["fixture-00001-of-00002.gguf", "fixture-00002-of-00002.gguf"];
const PLAN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MODEL: &str = "074bd787ea89d87166c92f6096fab49f19c78a2ff9f1709c62db59f2ecc72698";
static NEXT: AtomicU64 = AtomicU64::new(0);

fn u32b(v: &mut Vec<u8>, n: u32) { v.extend(n.to_le_bytes()); }
fn u64b(v: &mut Vec<u8>, n: u64) { v.extend(n.to_le_bytes()); }
fn string(v: &mut Vec<u8>, s: &str) { u64b(v, s.len() as u64); v.extend(s.as_bytes()); }
fn integer(v: &mut Vec<u8>, key: &str, n: u32) { string(v, key); u32b(v, 4); u32b(v, n); }

// Reproduce the two tiny ordered synthetic shards from core's independent
// Python golden content-identity vector. No trained weights are involved.
fn shard(index: u32, name: &str) -> Vec<u8> {
    let mut v = b"GGUF".to_vec();
    u32b(&mut v, 3); u64b(&mut v, 1); u64b(&mut v, 6);
    string(&mut v, "general.architecture"); u32b(&mut v, 8); string(&mut v, "llama");
    integer(&mut v, "llama.context_length", 4096);
    integer(&mut v, "llama.block_count", 1);
    integer(&mut v, "split.no", index);
    integer(&mut v, "split.count", 2);
    integer(&mut v, "split.tensors.count", 2);
    string(&mut v, name); u32b(&mut v, 1); u64b(&mut v, 32);
    u32b(&mut v, 2); u64b(&mut v, 0);
    v.resize((v.len() + 31) & !31, 0);
    v.resize(v.len() + 18, 0);
    v
}

fn new_directory(path: &Path) {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).unwrap();
}

fn write_part(path: &Path, bytes: &[u8]) {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).unwrap();
    file.write_all(bytes).unwrap();
    file.sync_all().unwrap();
}

fn sync_directory(path: &Path) {
    // Unix directory durability boundary only. Windows fixture deliberately
    // tests namespace/journal visibility, not durable directory flush.
    #[cfg(unix)]
    File::open(path).unwrap().sync_all().unwrap();
    #[cfg(not(unix))]
    let _ = path;
}

fn read_key(path: &Path) -> Option<PublicationKey> {
    if !fs::symlink_metadata(path).ok()?.file_type().is_dir() { return None; }
    // Read exactly the fixed two fixture names, reject every extra entry.
    let mut entries = fs::read_dir(path).ok()?;
    for _ in PARTS { entries.next()?.ok()?; }
    if entries.next().is_some() { return None; }
    let mut files = Vec::new();
    for name in PARTS {
        let part = path.join(name);
        if !fs::symlink_metadata(&part).ok()?.file_type().is_file() { return None; }
        files.push(File::open(part).ok()?);
    }
    let observation = AuthorizedLocalSelection::from_open_files(true, files, 612).ok()?
        .observe(Instant::now() + Duration::from_secs(5), &AtomicBool::new(false)).ok()?;
    PublicationKey::from_observation(PLAN, &observation).ok()
}

fn location<'a>(path: &Path, expected: &'a PublicationKey) -> Location<'a> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Location::Absent,
        Ok(_) if read_key(path).as_ref() == Some(expected) => Location::Exact(expected),
        _ => Location::Unverified,
    }
}

struct Fixture {
    root: PathBuf,
    source: PathBuf,
    destination: PathBuf,
    journal: PathBuf,
    key: PublicationKey,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "autoference-publication-fs-{}-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        new_directory(&root);
        let root = fs::canonicalize(root).unwrap();
        let source = root.join("pending");
        let destination = root.join("published");
        let journal = root.join("publication.sqlite3");
        new_directory(&source);
        write_part(&source.join(PARTS[0]), &shard(0, "a"));
        write_part(&source.join(PARTS[1]), &shard(1, "b"));
        sync_directory(&source);
        sync_directory(&root);
        let observation = AuthorizedLocalSelection::from_open_files(
            true, PARTS.iter().map(|name| File::open(source.join(name)).unwrap()).collect(), 612,
        ).unwrap().observe(Instant::now() + Duration::from_secs(5), &AtomicBool::new(false)).unwrap();
        assert_eq!(observation.identity.model_sha256, MODEL);
        assert_eq!(observation.identity.total_bytes, 612);
        let key = PublicationKey::from_observation(PLAN, &observation).unwrap();
        Self { root, source, destination, journal, key }
    }
    fn decision(&self) -> Recovery {
        let entry = publication::load_for_recovery(&self.journal, &self.key, true).unwrap().unwrap();
        publication::reconcile(&entry, location(&self.source, &self.key),
            location(&self.destination, &self.key))
    }
    fn rename_fixture(&self) {
        assert!(matches!(location(&self.destination, &self.key), Location::Absent));
        // A single-threaded disposable fixture with absent destination.
        // std rename is NOT a general atomic no-replace publication API.
        fs::rename(&self.source, &self.destination).unwrap();
        sync_directory(&self.root);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); }
}

#[test]
fn actual_rename_and_record_boundaries_require_reobservation() {
    let f = Fixture::new();
    publication::prepare(&f.journal, &f.key, true).unwrap();
    sync_directory(&f.root);
    // Interruption before rename: no installed visibility.
    assert_eq!(f.decision(), Recovery::ReadyToReauthorizeRename);
    assert!(!f.destination.exists());
    f.rename_fixture();
    // Interruption after actual whole-directory rename, before journal commit:
    // namespace exists, but remains unrecorded and not installed.
    assert_eq!(f.decision(), Recovery::ReadyToReauthorizeRecord);
    assert!(!f.source.exists());
    assert_eq!(fs::read(f.destination.join(PARTS[0])).unwrap(), shard(0, "a"));
    assert_eq!(fs::read(f.destination.join(PARTS[1])).unwrap(), shard(1, "b"));
    let pending = publication::load_for_recovery(&f.journal, &f.key, true).unwrap().unwrap();
    let recorded = publication::record(&f.journal, &pending,
        location(&f.source, &f.key), location(&f.destination, &f.key), true).unwrap();
    assert_eq!(recorded.phase(), Phase::Recorded);
    assert_eq!(recorded.generation(), 2);
    // Reopen after commit: both durable intent and exact observed bytes required.
    assert_eq!(f.decision(), Recovery::RecordedAndObserved);
    fs::remove_file(f.destination.join(PARTS[1])).unwrap();
    assert_eq!(f.decision(), Recovery::Blocked);
}

#[test]
fn actual_database_writer_contention_after_rename_preserves_pending_intent() {
    let f = Fixture::new();
    let pending = publication::prepare(&f.journal, &f.key, true).unwrap();
    f.rename_fixture();
    let mut blocker = Connection::open_with_flags(&f.journal,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW).unwrap();
    let held = blocker.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
    assert!(publication::record(&f.journal, &pending,
        location(&f.source, &f.key), location(&f.destination, &f.key), true).is_err());
    drop(held);
    drop(blocker);
    assert_eq!(publication::load_for_recovery(&f.journal, &f.key, true).unwrap(), Some(pending.clone()));
    assert_eq!(f.decision(), Recovery::ReadyToReauthorizeRecord);
    assert!(publication::record(&f.journal, &pending,
        location(&f.source, &f.key), location(&f.destination, &f.key), false).is_err());
    publication::record(&f.journal, &pending, location(&f.source, &f.key),
        location(&f.destination, &f.key), true).unwrap();
    assert_eq!(f.decision(), Recovery::RecordedAndObserved);
}

#[test]
fn changed_missing_extra_and_ambiguous_namespaces_never_record() {
    for fault in 0..4 {
        let f = Fixture::new();
        let pending = publication::prepare(&f.journal, &f.key, true).unwrap();
        f.rename_fixture();
        match fault {
            0 => {
                let mut changed = shard(1, "b");
                *changed.last_mut().unwrap() = 1;
                fs::write(f.destination.join(PARTS[1]), changed).unwrap();
            }
            1 => { fs::remove_file(f.destination.join(PARTS[0])).unwrap(); }
            2 => { write_part(&f.destination.join("extra"), b"foreign"); }
            3 => { new_directory(&f.source); }
            _ => unreachable!(),
        }
        assert_eq!(f.decision(), Recovery::Blocked);
        assert!(publication::record(&f.journal, &pending, location(&f.source, &f.key),
            location(&f.destination, &f.key), true).is_err());
        assert_eq!(publication::load_for_recovery(&f.journal, &f.key, true).unwrap(), Some(pending));
    }
}
