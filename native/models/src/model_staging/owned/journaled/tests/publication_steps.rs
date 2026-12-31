use super::publication::{self, PublicationStep::*};
use super::*;
use journal::publication::Recovery::*;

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
    folder(&source);
    fs::rename(&old, source.join(name)).unwrap();
    assert_eq!(execute(Inspect), Ok(ReadyToReauthorizeRename));
    assert!(owner.begin(first(), deadline(), &c).is_err());
    assert!(!old.exists());
    assert_eq!(execute(Rename), Ok(ReadyToReauthorizeRecord));
    assert!(!source.exists());
    assert!(execute(Rename).is_err());
    let helper = f.root.join("model-publication.sqlite3-wal");
    link(&f.parent.join("absent"), &helper);
    assert!(execute(Record).is_err());
    assert!(!f.parent.join("absent").exists());
    unlink(&helper);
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
    let other = JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
    let locked = other.root.lock_names(false).unwrap();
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
    link(&external, &db);
    assert!(execute(Prepare).is_err());
    unlink(&db);
    assert_eq!(execute(Prepare), Ok(ReadyToReauthorizeRename));
    folder(&target);
    assert!(execute(Rename).is_err());
    assert!(execute(Record).is_err());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    fs::remove_dir(&target).unwrap();
    link(&f.parent, &source);
    assert!(execute(Rename).is_err());
    unlink(&source);
    folder(&source);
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
    folder(&source);
    assert!(execute(Record).is_err());
    fs::remove_dir(&source).unwrap();
    fs::rename(&part, &alias).unwrap();
    assert!(execute(Record).is_err());
    fs::rename(&alias, &part).unwrap();
    assert_eq!(execute(Inspect), Ok(ReadyToReauthorizeRecord));
    assert_eq!(fs::read(external).unwrap(), b"unchanged");
}

/// Trial branch only: one real public model, on a temporary hosted computer.
#[test]
#[ignore = "downloads 639 MB from the public internet"]
fn walk_one_public_model() {
    use crate::hub_artifacts::transfer::journaled::download_stage;
    let bytes = 639_446_688;
    let m = PinnedModelManifest::new(
        "Qwen/Qwen3-0.6B-GGUF".into(),
        "23749fefcc72300e3a2ad315e1317431b06b590a".into(),
        vec![ArtifactSpec {
            filename: "Qwen3-0.6B-Q8_0.gguf".into(),
            bytes,
            expected_sha256: "9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031".into(),
        }],
    )
    .unwrap();
    walk(m, 200_000_000, |stage, until, c, report| download_stage(stage, until, c, report));
}

/// The same walk with bytes from memory, so that the real one is tried only once.
#[test]
fn walk_one_model_without_a_network() {
    use crate::hub_artifacts::transfer::journaled::TransferError;
    let mut data = complete_set::synthetic_gguf(None);
    data.resize(150_000_000, 0);
    let m = PinnedModelManifest::new("example/walk".into(), "a".repeat(40), vec![ArtifactSpec {
        filename: "walk.gguf".into(), bytes: data.len() as u64, expected_sha256: sha(&data),
    }]).unwrap();
    walk(m, 80_000_000, |stage, until, c, report| {
        let from = stage.offset() as usize;
        stage.stage(&mut Cursor::new(&data[from..]), until, c, report).map_err(|error| {
            if c.load(Ordering::Relaxed) { TransferError::Cancelled } else { TransferError::Staging(error) }
        })
    });
}

fn walk(m: PinnedModelManifest, stop: u64, fetch: impl for<'a, 'b> Fn(JournaledStage<'a>, Instant, &AtomicBool,
    &'b mut dyn FnMut(u64, u64)) -> Result<StagedArtifact, crate::hub_artifacts::transfer::journaled::TransferError>)
{
    use crate::hub_artifacts::transfer::journaled::{download_set_with, PartAction, SetTransferError, TransferError};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = m.total_bytes();
    let plan = || {
        m.clone()
            .authorize(true, StorageBudget {
                free_bytes: Some(4 << 30),
                reserve_bytes: 1 << 30,
                authorized_additional_bytes: bytes,
            })
            .unwrap()
    };
    let until = || Instant::now() + std::time::Duration::from_secs(600);
    let began = Instant::now();
    let c = AtomicBool::new(false);
    {
        let q = JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let stopped = download_set_with(&q, plan(), &[PartAction::Fresh], true, until(), &c, |done, _| {
            if done > stop { c.store(true, Ordering::Relaxed); }
        }, |stage, report| fetch(stage, until(), &c, report));
        assert_eq!(stopped.err(), Some(SetTransferError::Transfer(TransferError::Cancelled)));
    }
    let q = JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
    let id = key(&plan().into_tickets().remove(0)).unwrap();
    let kept = journal::load(&q.path.join(DB), &id).unwrap().unwrap().checkpoint.offset;
    println!("stopped after {kept} bytes, {:?}", began.elapsed());
    assert!(kept > 0 && kept < bytes);
    let c = AtomicBool::new(false);
    // Bytes after the last checkpoint are dropped only after a yes.
    let tail = q.prepare_pending_tail(plan().into_tickets().remove(0), until(), &c).unwrap();
    println!("keeps {} bytes, drops {}", tail.resume_offset(), tail.discarded_bytes());
    assert_eq!(tail.resume_offset(), kept);
    drop(tail.confirm(true, until(), &c).unwrap());
    let mut first = None;
    drop(download_set_with(&q, plan(), &[PartAction::Resume], true, until(), &c, |done, _| {
        first.get_or_insert(done);
    }, |stage, report| fetch(stage, until(), &c, report)).unwrap());
    println!("resumed from {first:?}, whole after {:?}", began.elapsed());
    assert!(first.unwrap() >= kept);
    drop(q);
    let run = |action| {
        let q = JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let result = q.publication_step(plan(), action, true, until(), &AtomicBool::new(false));
        println!("{result:?} after {:?}", began.elapsed());
        result
    };
    assert_eq!(run(Prepare), Ok(ReadyToReauthorizeRename));
    assert_eq!(run(Rename), Ok(ReadyToReauthorizeRecord));
    assert_eq!(run(Record), Ok(RecordedAndObserved));
    assert_eq!(run(Inspect), Ok(RecordedAndObserved));
}
