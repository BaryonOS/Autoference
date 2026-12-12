use super::publication::{self, PublicationStep::*};
use super::*;
use journal::publication::Recovery::*;
use std::os::unix::fs::DirBuilderExt;

fn staged(f: &Fixture) -> PinnedModelManifest {
    let (bytes, manifest) = split_fixture();
    let owner = JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
    let c = AtomicBool::new(false);
    for (ticket, data) in plan(&manifest).into_tickets().into_iter().zip(bytes) {
        owner
            .begin(ticket, deadline(), &c)
            .unwrap()
            .stage(&mut Cursor::new(data), deadline(), &c, |_, _| {})
            .unwrap();
    }
    manifest
}

fn plan(manifest: &PinnedModelManifest) -> AuthorizedModelTransfer {
    manifest
        .clone()
        .authorize(
            true,
            StorageBudget {
                free_bytes: Some(1024),
                reserve_bytes: 0,
                authorized_additional_bytes: 1024,
            },
        )
        .unwrap()
}

fn step(
    f: &Fixture,
    manifest: &PinnedModelManifest,
    action: publication::PublicationStep,
) -> Result<journal::publication::Recovery, VerifiedSetError> {
    let q = JournaledQuarantine::from_trusted_directory(&f.root)?;
    q.publication_step(plan(manifest), action, true, deadline(), &AtomicBool::new(false))
}

#[test]
fn restart_between_every_step_and_after_partial_gather() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let m = staged(&f);
    let execute = |action| step(&f, &m, action);
    let plan_id = m.plan_sha256();
    let source = f.root.join(format!(".pending-{plan_id}"));
    let target = f.root.join(format!("installed-{plan_id}"));
    let first = || plan(&m).into_tickets().remove(0);
    let old = f.root.join(leaf(&first()));
    let name = "model-00001-of-00002.gguf";
    let c = AtomicBool::new(false);
    let owner = JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
    assert!(owner
        .publication_step(plan(&m), Prepare, false, deadline(), &c)
        .is_err());
    assert!(owner
        .publication_step(plan(&m), Prepare, true, Instant::now(), &c)
        .is_err());
    assert!(owner
        .publication_step(plan(&m), Prepare, true, deadline(), &AtomicBool::new(true))
        .is_err());
    assert!(execute(Rename).is_err());
    assert!(execute(Record).is_err());
    assert!(!f.root.join("model-publication.sqlite3").exists());
    let held = owner.reopen_verified(first(), deadline(), &c).unwrap();
    assert!(execute(Prepare).is_err());
    drop(held);
    assert_eq!(execute(Prepare), Ok(ReadyToReauthorizeRename));
    assert!(execute(Prepare).is_err());
    assert_eq!(execute(Inspect), Ok(ReadyToReauthorizeRename));
    assert!(!target.exists());
    fs::DirBuilder::new().mode(0o700).create(&source).unwrap();
    fs::rename(&old, source.join(name)).unwrap();
    assert_eq!(execute(Inspect), Ok(ReadyToReauthorizeRename));
    assert!(owner.begin(first(), deadline(), &c).is_err());
    assert!(!old.exists());
    assert_eq!(execute(Rename), Ok(ReadyToReauthorizeRecord));
    assert!(!source.exists());
    assert!(execute(Rename).is_err());
    let helper = f.root.join("model-publication.sqlite3-wal");
    symlink(f.parent.join("absent"), &helper).unwrap();
    assert!(execute(Record).is_err());
    assert!(!f.parent.join("absent").exists());
    fs::remove_file(helper).unwrap();
    assert_eq!(execute(Inspect), Ok(ReadyToReauthorizeRecord));
    assert_eq!(fs::read(target.join(name)).unwrap(), split_fixture().0[0]);
    assert_eq!(
        fs::read(target.join("model-00002-of-00002.gguf")).unwrap(),
        split_fixture().0[1]
    );
    assert_eq!(execute(Record), Ok(RecordedAndObserved));
    assert_eq!(execute(Inspect), Ok(RecordedAndObserved));
    assert!(execute(Record).is_err());
    assert!(owner.begin(first(), deadline(), &c).is_err());
    assert!(!old.exists());
    let mut bad = split_fixture().0[0].clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(target.join(name), &bad).unwrap();
    assert!(execute(Inspect).is_err());
    assert_eq!(fs::read(target.join(name)).unwrap(), bad);
}

#[test]
fn publish_the_whole_directory_without_partial_gather_or_provider_names() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let m = staged(&f);
    let execute = |action| step(&f, &m, action);
    let ticket = plan(&m).into_tickets().remove(0);
    let old = f.root.join(leaf(&ticket));
    let target = f.root.join(format!("installed-{}", m.plan_sha256()));
    assert_eq!(execute(Prepare), Ok(ReadyToReauthorizeRename));
    let locked = File::open(&f.root).unwrap();
    flock(&locked, FlockOperation::NonBlockingLockShared).unwrap();
    assert!(execute(Rename).is_err());
    assert!(old.exists());
    assert!(!target.exists());
    drop(locked);
    assert_eq!(execute(Rename), Ok(ReadyToReauthorizeRecord));
    assert!(!old.exists());
    assert!(!target.join(&ticket.spec().filename).exists());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2);
    assert_eq!(execute(Record), Ok(RecordedAndObserved));
    fs::write(target.join("unknown"), b"extra").unwrap();
    assert!(execute(Inspect).is_err());
}

#[test]
fn no_replacement_no_alias_and_no_visibility_for_ambiguous_sets() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let m = staged(&f);
    let execute = |action| step(&f, &m, action);
    let plan_id = m.plan_sha256();
    let source = f.root.join(format!(".pending-{plan_id}"));
    let target = f.root.join(format!("installed-{plan_id}"));
    let db = f.root.join("model-publication.sqlite3");
    let external = f.parent.join("external");
    fs::write(&external, b"unchanged").unwrap();
    symlink(&external, &db).unwrap();
    assert!(execute(Prepare).is_err());
    fs::remove_file(&db).unwrap();
    assert_eq!(execute(Prepare), Ok(ReadyToReauthorizeRename));
    fs::DirBuilder::new().mode(0o700).create(&target).unwrap();
    assert!(execute(Rename).is_err());
    assert!(execute(Record).is_err());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    fs::remove_dir(&target).unwrap();
    symlink(&f.parent, &source).unwrap();
    assert!(execute(Rename).is_err());
    fs::remove_file(&source).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&source).unwrap();
    fs::write(source.join("unexpected"), b"extra").unwrap();
    assert!(execute(Rename).is_err());
    assert_eq!(fs::read(source.join("unexpected")).unwrap(), b"extra");
    fs::remove_file(source.join("unexpected")).unwrap();
    assert_eq!(execute(Rename), Ok(ReadyToReauthorizeRecord));
    let part = target.join("model-00001-of-00002.gguf");
    let alias = f.parent.join("alias");
    fs::hard_link(&part, &alias).unwrap();
    assert!(execute(Record).is_err());
    fs::remove_file(&alias).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&source).unwrap();
    assert!(execute(Record).is_err());
    fs::remove_dir(&source).unwrap();
    fs::rename(&part, &alias).unwrap();
    assert!(execute(Record).is_err());
    fs::rename(&alias, &part).unwrap();
    assert_eq!(execute(Inspect), Ok(ReadyToReauthorizeRecord));
    assert_eq!(fs::read(external).unwrap(), b"unchanged");
}
