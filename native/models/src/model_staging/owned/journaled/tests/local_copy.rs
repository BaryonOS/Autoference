use super::super::local_copy::{copy_local, CopyOutcome::*};
use super::*;

#[test]
fn private_library_never_follows_or_repairs_shared_locations() {
    use super::super::local_copy::prepare_local_store;
    let _serial = serial_fixture();
    let f = Fixture::new();
    let parent = f.root.canonicalize().unwrap();
    let app = parent.join("test-app");
    assert!(prepare_local_store(&app, false).is_err());
    assert!(!app.exists());
    symlink(&f.parent, &app).unwrap();
    assert!(prepare_local_store(&app, true).is_err());
    fs::remove_file(&app).unwrap();
    fs::create_dir(&app).unwrap();
    fs::set_permissions(&app, fs::Permissions::from_mode(0o770)).unwrap();
    assert!(prepare_local_store(&app, true).is_err());
    assert_eq!(fs::metadata(&app).unwrap().permissions().mode() & 0o777, 0o770);
    fs::remove_dir(&app).unwrap();
    let store = prepare_local_store(&app, true).unwrap();
    assert_eq!(fs::metadata(store).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn local_copy_resumes_the_exact_journaled_prefix() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = complete_set::synthetic_gguf(None);
    let path = f.parent.join("selected");
    fs::write(&path, &bytes).unwrap();
    let files = vec![File::open(&path).unwrap()];
    let digests = [sha(&bytes)];
    let cancel = AtomicBool::new(false);
    let manifest = super::super::local_copy::manifest(&files, &digests).unwrap();
    let ticket = manifest
        .authorize(
            true,
            StorageBudget {
                free_bytes: Some(1024),
                reserve_bytes: 0,
                authorized_additional_bytes: 1024,
            },
        )
        .unwrap()
        .into_tickets()
        .remove(0);
    let q = JournaledQuarantine::provision(&f.root).unwrap();
    assert_eq!(
        q.begin(ticket, deadline(), &cancel)
            .unwrap()
            .stage_fixture_prefix(&bytes[..2], deadline(), &cancel)
            .err(),
        Some(StageError::SourceTooShort.into())
    );
    drop(q);
    assert_eq!(
        copy_local(&f.root, files, &digests, 1024, true, deadline(), &cancel),
        Ok(Saved)
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn interrupted_private_copy_requires_a_fresh_locked_repair_decision() {
    use super::super::local_copy::{copy_local_with_repair, manifest};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = complete_set::synthetic_gguf(None);
    let path = f.parent.join("selected");
    fs::write(&path, &bytes).unwrap();
    let files = || vec![File::open(&path).unwrap()];
    let digests = [sha(&bytes)];
    let cancel = AtomicBool::new(false);
    let ticket = manifest(&files(), &digests).unwrap().authorize(true, StorageBudget {
        free_bytes: Some(1024), reserve_bytes: 0, authorized_additional_bytes: 1024,
    }).unwrap().into_tickets().remove(0);
    let q = JournaledQuarantine::provision(&f.root).unwrap();
    let stage = q.path.join(leaf(&ticket));
    let id = key(&ticket).unwrap();
    assert!(q.begin(ticket, deadline(), &cancel).unwrap()
        .stage_fixture_prefix(&bytes[..2], deadline(), &cancel).is_err());
    let mut partial = bytes[..2].to_vec();
    partial.extend(b"bad");
    fs::write(&stage, &partial).unwrap();
    let before = journal::load(&q.path.join(DB), &id).unwrap().unwrap();
    assert_eq!(before.checkpoint.offset, 2);
    assert!(copy_local(&f.root, files(), &digests, 1024, true, deadline(), &cancel).is_err());
    for stop in [false, true] {
        let mut asked = 0;
        let result = copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
            |part, keep, drop_bytes| {
                assert_eq!((part, keep, drop_bytes), (1, 2, 3));
                asked += 1;
                cancel.store(stop, Ordering::Release);
                stop
            });
        assert!(result.is_err());
        assert_eq!(asked, 1);
        assert_eq!(fs::read(&stage).unwrap(), partial);
        assert_eq!(journal::load(&q.path.join(DB), &id).unwrap().unwrap(), before);
        cancel.store(false, Ordering::Release);
    }
    assert!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
        |_, _, _| {
            fs::write(&stage, b"changed").unwrap();
            true
        }).is_err());
    assert_eq!(fs::read(&stage).unwrap(), b"changed");
    assert_eq!(journal::load(&q.path.join(DB), &id).unwrap().unwrap(), before);
    fs::write(&stage, &partial).unwrap();
    assert_eq!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
        |part, keep, drop_bytes| (part, keep, drop_bytes) == (1, 2, 3)), Ok(Saved));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn explicit_local_copy_reuses_content_and_protects_external_sources() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let (parts, _) = split_fixture();
    let digests = parts.iter().map(|b| sha(b)).collect::<Vec<_>>();
    let total = parts.iter().map(|b| b.len() as u64).sum::<u64>();
    let paths = [f.parent.join("original"), f.parent.join("part")];
    for (p, b) in paths.iter().zip(&parts) {
        fs::write(p, b).unwrap();
    }
    let c = AtomicBool::new(false);
    let save = |limit, approved| {
        copy_local(
            &f.root,
            paths.iter().map(|p| File::open(p).unwrap()).collect(),
            &digests,
            limit,
            approved,
            deadline(),
            &c,
        )
    };
    assert!(save(total, false).is_err());
    assert!(save(total - 1, true).is_err());
    assert_eq!(fs::read_dir(&f.root).unwrap().count(), 0);
    assert_eq!(save(total, true), Ok(Saved));
    let old = f.parent.join("moved");
    fs::rename(&paths[0], &old).unwrap();
    fs::copy(&old, &paths[0]).unwrap();
    assert_eq!(save(total, true), Ok(Reused));
    assert_eq!(fs::read(&old).unwrap(), parts[0]);
    assert_eq!(fs::read(&paths[1]).unwrap(), parts[1]);
    let other = complete_set::synthetic_gguf(None);
    let extra = f.parent.join("extra");
    fs::write(&extra, &other).unwrap();
    let more = |budget| {
        copy_local(
            &f.root,
            vec![File::open(&extra).unwrap()],
            &[sha(&other)],
            budget,
            true,
            deadline(),
            &c,
        )
    };
    assert!(more(total).is_err());
    assert_eq!(more(total + other.len() as u64), Ok(Saved));
}

#[test]
fn changed_local_source_cannot_be_recorded_or_requested_from_a_hub() {
    use crate::hub_artifacts::transfer::{PolicyError, RequestPolicy};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = complete_set::synthetic_gguf(None);
    let path = f.parent.join("original");
    fs::write(&path, &bytes).unwrap();
    let files = vec![File::open(&path).unwrap()];
    let digests = [sha(&bytes)];
    let plan = super::super::local_copy::manifest(&files, &digests).unwrap();
    let ticket = plan
        .authorize(
            true,
            StorageBudget {
                free_bytes: Some(1024),
                reserve_bytes: 0,
                authorized_additional_bytes: 1024,
            },
        )
        .unwrap()
        .into_tickets()
        .remove(0);
    assert_eq!(
        RequestPolicy::from_ticket(&ticket, 0).err(),
        Some(PolicyError::InvalidUrl)
    );
    let mut bad = bytes;
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&path, &bad).unwrap();
    assert!(copy_local(
        &f.root,
        files,
        &digests,
        1024,
        true,
        deadline(),
        &AtomicBool::new(false)
    )
    .is_err());
    assert!(!f.root.join(ROOT).join("model-publication.sqlite3").exists());
    assert_eq!(fs::read(&path).unwrap(), bad);
}
