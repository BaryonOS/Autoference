use super::super::local_copy::{copy_local, CopyOutcome::*};
use super::*;

#[cfg(unix)]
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
fn copy_recovers_only_a_private_empty_staging_database() {
    interrupted_schema(DB, true);
    interrupted_schema(DB, false);
}

#[test]
fn copy_recovers_only_a_private_empty_publication_database() {
    interrupted_schema("model-publication.sqlite3", false);
}

fn interrupted_schema(name: &str, orphan: bool) {
    use super::super::local_copy::manifest;
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = complete_set::synthetic_gguf(None);
    let input = f.parent.join("selected");
    fs::write(&input, &bytes).unwrap();
    let files = || vec![File::open(&input).unwrap()];
    let digests = [sha(&bytes)];
    let q = JournaledQuarantine::provision(&f.root).unwrap();
    let empty = |path: &Path| {
        #[cfg(windows)]
        q.root.create(path.file_name().unwrap().to_str().unwrap()).unwrap();
        fs::write(path, []).unwrap();
        #[cfg(unix)]
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    };
    if orphan {
        let ticket = manifest(&files(), &digests).unwrap().authorize(true, StorageBudget {
            free_bytes: Some(1024), reserve_bytes: 0, authorized_additional_bytes: 1024,
        }).unwrap().into_tickets().remove(0);
        empty(&q.path.join(leaf(&ticket)));
    }
    let db = q.path.join(name);
    let copy = |approve| copy_local(&f.root, files(), &digests, 1024, approve, deadline(), &AtomicBool::new(false));
    empty(&db);
    assert!(copy(false).is_err());
    assert_eq!(fs::metadata(&db).unwrap().len(), 0);
    fs::write(&db, b"foreign").unwrap();
    assert!(copy(true).is_err());
    assert_eq!(fs::read(&db).unwrap(), b"foreign");
    empty(&db);
    let sidecar = q.path.join(format!("{name}-journal"));
    empty(&sidecar);
    assert!(copy(true).is_err());
    assert_eq!(fs::metadata(&db).unwrap().len(), 0);
    fs::remove_file(sidecar).unwrap();
    assert_eq!(copy(true), Ok(Saved));
    assert_eq!(copy(true), Ok(Reused));
    assert_eq!(fs::read(input).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn saved_picker_rechecks_exact_files_and_record_without_external_sources() {
    use super::super::local_copy::{prepare_local_store, saved::saved_copies};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let app = f.root.canonicalize().unwrap().join("private-models");
    let c = AtomicBool::new(false);
    let list = || saved_copies(&app, true, deadline(), &c, None).map(|page| page.copies);
    assert!(list().is_err() && !app.exists());
    let store = prepare_local_store(&app, true).unwrap();
    let (parts, _) = split_fixture();
    let digests = parts.iter().map(|b| sha(b)).collect::<Vec<_>>();
    let originals = [f.parent.join("original"), f.parent.join("second")];
    let open = |paths: &[PathBuf]| paths.iter().map(|p| File::open(p).unwrap()).collect::<Vec<_>>();
    for (p, bytes) in originals.iter().zip(&parts) { fs::write(p, bytes).unwrap(); }
    assert_eq!(copy_local(&store, open(&originals), &digests, 1024, true, deadline(), &c), Ok(Saved));
    assert!(saved_copies(&app, false, deadline(), &c, None).is_err());
    assert!(saved_copies(&app, true, Instant::now(), &c, None).is_err());
    let copies = list().unwrap();
    assert_eq!(copies.len(), 1);
    let copy = &copies[0];
    assert!(copy.verify(&open(&originals), &digests, 1024, true, deadline(), &c).is_err());
    for p in originals { fs::remove_file(p).unwrap(); }
    let files = open(copy.paths());
    assert!(!files.is_empty());
    assert!(copy.verify(&files, &digests, 1024, false, deadline(), &c).is_err());
    copy.verify(&files, &digests, 1024, true, deadline(), &c).unwrap();
    assert!(copy.verify(&files, &digests, copy.bytes() - 1, true, deadline(), &c).is_err());
    let lock = File::open(&store).unwrap();
    flock(&lock, FlockOperation::NonBlockingLockExclusive).unwrap();
    assert!(matches!(copy.verify(&files, &digests, 1024, true, deadline(), &c),
        Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::LockUnavailable)))));
    drop(lock);
    assert!(copy.check_selection(&files, deadline(), &AtomicBool::new(true)).is_err());
    let path = &copy.paths()[0];
    let moved = app.join("moved");
    fs::rename(&store, &moved).unwrap();
    symlink(&moved, &store).unwrap();
    assert!(copy.verify(&files, &digests, 1024, true, deadline(), &c).is_err());
    fs::remove_file(&store).unwrap();
    fs::rename(&moved, &store).unwrap();
    let installed = path.parent().unwrap();
    fs::rename(installed, &moved).unwrap();
    fs::create_dir(installed).unwrap();
    fs::set_permissions(installed, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(copy.check_selection(&files, deadline(), &c).is_err());
    fs::remove_dir(installed).unwrap();
    fs::rename(&moved, installed).unwrap();
    fs::rename(path, &moved).unwrap();
    fs::copy(&moved, path).unwrap();
    let replacement = open(copy.paths());
    assert!(copy.verify(&replacement, &digests, 1024, true, deadline(), &c).is_err());
    fs::remove_file(path).unwrap();
    fs::rename(&moved, path).unwrap();
    let fresh = list().unwrap();
    let copy = &fresh[0];
    copy.verify(&files, &digests, 1024, true, deadline(), &c).unwrap();
    let mut bad = parts[0].clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(path, &bad).unwrap();
    assert!(copy.verify(&files, &digests, 1024, true, deadline(), &c).is_err());
    assert!(list().unwrap()[0].verify(&files, &digests, 1024, true, deadline(), &c).is_err());
    fs::write(path, &parts[0]).unwrap();
    let restored = list().unwrap();
    let copy = &restored[0];
    copy.verify(&files, &digests, 1024, true, deadline(), &c).unwrap();
    fs::remove_file(store.join(ROOT).join("model-publication.sqlite3")).unwrap();
    assert!(copy.verify(&files, &digests, 1024, true, deadline(), &c).is_err());
    fs::remove_file(path).unwrap();
    symlink(&copy.paths()[1], path).unwrap();
    let page = saved_copies(&app, true, deadline(), &c, None).unwrap();
    assert!(page.copies.is_empty() && page.unreadable);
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
            #[cfg(unix)]
            fs::write(&stage, b"changed").unwrap();
            // Windows lets nobody change the stage while the question is open.
            #[cfg(windows)]
            assert!(fs::write(&stage, b"changed").is_err());
            cfg!(unix)
        }).is_err());
    #[cfg(unix)]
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
    // Only the digest check may refuse here; a storage error must not pass.
    assert_eq!(
        copy_local(&f.root, files, &digests, 1024, true, deadline(), &AtomicBool::new(false)),
        Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
            StageError::HashMismatch
        ))))
    );
    assert!(!f.root.join(ROOT).join("model-publication.sqlite3").exists());
    assert_eq!(fs::read(&path).unwrap(), bad);
}


#[cfg(unix)]
#[test]
fn saved_picker_pages_large_libraries_without_retaining_all_handles() {
    use super::super::{local_copy::{prepare_local_store, saved::saved_copies}, publication::part_name};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let app = f.root.canonicalize().unwrap().join("paged-models");
    let store = prepare_local_store(&app, true).unwrap();
    let q = JournaledQuarantine::provision(&store).unwrap();
    for i in (0..129u32).rev() {
        let installed = q.path.join(format!("installed-{i:064x}"));
        fs::create_dir(&installed).unwrap();
        fs::set_permissions(&installed, fs::Permissions::from_mode(0o700)).unwrap();
        let part = installed.join(part_name(0, 1));
        fs::write(&part, [1u8]).unwrap();
        fs::set_permissions(&part, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let c = AtomicBool::new(false);
    let first = saved_copies(&app, true, deadline(), &c, None).unwrap();
    assert_eq!(first.copies.len(), 128);
    assert_eq!(first.next_after.as_deref(), Some(format!("{:064x}", 127).as_str()));
    let cursor = first.next_after.unwrap();
    drop(first.copies);
    let second = saved_copies(&app, true, deadline(), &c, Some(&cursor)).unwrap();
    assert_eq!(second.copies.len(), 1);
    assert!(second.next_after.is_none());
    assert!(second.copies[0].paths()[0].starts_with(q.path.join(format!("installed-{:064x}", 128))));
    assert!(saved_copies(&app, true, deadline(), &c, Some("invalid")).is_err());
}

#[cfg(unix)]
#[test]
fn saved_picker_skips_empty_installed_folder() {
    use super::super::{local_copy::{prepare_local_store, saved::saved_copies}, publication::part_name};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let app = f.root.canonicalize().unwrap().join("empty-models");
    let store = prepare_local_store(&app, true).unwrap();
    let q = JournaledQuarantine::provision(&store).unwrap();
    for i in 0..2u32 {
        let installed = q.path.join(format!("installed-{i:064x}"));
        fs::create_dir(&installed).unwrap();
        fs::set_permissions(&installed, fs::Permissions::from_mode(0o700)).unwrap();
        if i == 1 {
            let part = installed.join(part_name(0, 1));
            fs::write(&part, [1u8]).unwrap();
            fs::set_permissions(&part, fs::Permissions::from_mode(0o600)).unwrap();
        }
    }
    let c = AtomicBool::new(false);
    let page = saved_copies(&app, true, deadline(), &c, None).unwrap();
    assert_eq!(page.copies.len(), 1);
    assert!(page.copies[0].paths()[0].starts_with(q.path.join(format!("installed-{:064x}", 1))));
}

/// Issue 336: a changed source leaves a full-size `Pending` stage. Once the
/// source is restored, the same plan must recover through the approved tail
/// repair instead of failing its digest forever.
#[test]
fn restored_source_repairs_a_full_size_pending_copy() {
    use super::super::local_copy::copy_local_with_repair;
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = complete_set::synthetic_gguf(None);
    let size = bytes.len() as u64;
    let path = f.parent.join("selected");
    let digests = [sha(&bytes)];
    let cancel = AtomicBool::new(false);
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&path, &bad).unwrap();
    let files = || vec![File::open(&path).unwrap()];
    let mismatch = Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
        StageError::HashMismatch))));
    assert_eq!(copy_local(&f.root, files(), &digests, 1024, true, deadline(), &cancel), mismatch);
    let (q, stage, id) = pending(&f, &files(), &digests);
    let entry = || journal::load(&q.path.join(DB), &id).unwrap().unwrap();
    assert_eq!((entry().state, entry().checkpoint.offset), (State::Pending, 0));
    assert_eq!(fs::read(&stage).unwrap(), bad);
    // The source is still wrong: the approved repair copies it again and the digest refuses again.
    assert_eq!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
        |part, kept, dropped| (part, kept, dropped) == (1, 0, size)), mismatch);
    let before = entry();
    assert_eq!(before.state, State::Pending);
    assert_eq!(fs::read(&stage).unwrap(), bad);
    fs::write(&path, &bytes).unwrap();
    let unchanged = || {
        assert_eq!(fs::read(&stage).unwrap(), bad);
        assert_eq!(entry(), before);
    };
    // Without a repair decision nothing is discarded; the refusal is the one a partial stage gets.
    assert_eq!(copy_local(&f.root, files(), &digests, 1024, true, deadline(), &cancel),
        Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(StageError::NotAuthorized)))));
    unchanged();
    // Declining, or cancelling between the offer and the repair, leaves the stage as it was.
    for stop in [false, true] {
        let mut asked = 0;
        assert!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
            |part, kept, dropped| {
                assert_eq!((part, kept, dropped), (1, 0, size));
                asked += 1;
                cancel.store(stop, Ordering::Release);
                stop
            }).is_err());
        assert_eq!(asked, 1);
        unchanged();
        cancel.store(false, Ordering::Release);
    }
    // A deadline that passes while the decision is pending stops the approved repair.
    let soon = Instant::now() + std::time::Duration::from_millis(300);
    assert!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, soon, &cancel,
        |_, _, _| { std::thread::sleep(std::time::Duration::from_millis(350)); true }).is_err());
    unchanged();
    // A deadline that has passed refuses before anything is read or offered.
    assert!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, Instant::now(), &cancel,
        |_, _, _| panic!("no offer after the deadline")).is_err());
    unchanged();
    assert_eq!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
        |part, kept, dropped| (part, kept, dropped) == (1, 0, size)), Ok(Saved));
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

/// The journaled prefix decides what a full-size pending stage may keep:
/// intact, only the tail is offered for repair; altered, nothing is offered.
#[test]
fn full_size_pending_copy_keeps_only_a_verified_prefix() {
    use super::super::local_copy::copy_local_with_repair;
    let _serial = serial_fixture();
    let bytes = complete_set::synthetic_gguf(None);
    let size = bytes.len() as u64;
    let digests = [sha(&bytes)];
    let cancel = AtomicBool::new(false);
    let mut bad_tail = bytes.clone();
    *bad_tail.last_mut().unwrap() ^= 1;
    let mut bad_prefix = bad_tail.clone();
    bad_prefix[0] ^= 1;
    // (stage content, repair offered and approved, expected result)
    for (content, offered) in [(&bad_prefix, false), (&bad_tail, true), (&bytes, false)] {
        let f = Fixture::new();
        let path = f.parent.join("selected");
        fs::write(&path, &bytes).unwrap();
        let files = || vec![File::open(&path).unwrap()];
        let (q, stage, id) = pending(&f, &files(), &digests);
        let ticket = ticket(&files(), &digests);
        assert!(q.begin(ticket, deadline(), &cancel).unwrap()
            .stage_fixture_prefix(&bytes[..2], deadline(), &cancel).is_err());
        fs::write(&stage, content).unwrap();
        let before = journal::load(&q.path.join(DB), &id).unwrap().unwrap();
        assert_eq!((before.state, before.checkpoint.offset), (State::Pending, 2));
        let mut asked = 0;
        let result = copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
            |part, kept, dropped| {
                assert_eq!((part, kept, dropped), (1, 2, size - 2));
                asked += 1;
                true
            });
        assert_eq!(asked, usize::from(offered));
        if content[0] == bytes[0] {
            // A correct digest commits as before; an intact prefix is repaired from the source.
            assert_eq!(result, Ok(Saved));
        } else {
            assert_eq!(result, Err(VerifiedSetError::Binding(BindingError::Ownership(
                OwnershipError::Staging(StageError::ResumeMismatch)))));
            assert_eq!(&fs::read(&stage).unwrap(), content);
            assert_eq!(journal::load(&q.path.join(DB), &id).unwrap().unwrap(), before);
        }
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

/// The realistic large-model case: the source changed before the last
/// checkpoint, so the journaled prefix itself holds changed bytes. It matches
/// the stage but not the restored source, and must not be kept.
#[test]
fn restored_source_replaces_a_checkpointed_prefix_that_no_longer_matches_it() {
    use super::super::local_copy::copy_local_with_repair;
    let _serial = serial_fixture();
    let bytes = complete_set::synthetic_gguf(None);
    let size = bytes.len() as u64;
    let digests = [sha(&bytes)];
    let mut bad = bytes.clone();
    bad[0] ^= 1;
    for interrupted in [false, true] {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let path = f.parent.join("selected");
        fs::write(&path, &bytes).unwrap();
        let files = || vec![File::open(&path).unwrap()];
        let (q, stage, id) = pending(&f, &files(), &digests);
        assert!(q.begin(ticket(&files(), &digests), deadline(), &cancel).unwrap()
            .stage_fixture_prefix(&bad[..2], deadline(), &cancel).is_err());
        fs::write(&stage, &bad).unwrap();
        let load = || journal::load(&q.path.join(DB), &id).unwrap().unwrap();
        let before = load();
        assert_eq!(before.checkpoint.offset, 2);
        // Declined, or cancelled while the decision is pending: nothing changes.
        for approve in [false, true] {
            assert!(copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
                |part, kept, dropped| {
                    assert_eq!((part, kept, dropped), (1, 0, size));
                    cancel.store(approve, Ordering::Release);
                    approve
                }).is_err());
            cancel.store(false, Ordering::Release);
            assert_eq!(fs::read(&stage).unwrap(), bad);
            assert_eq!(load(), before);
        }
        if interrupted {
            // Stop right after the approved discard: the journal forgot the prefix
            // too, so the next copy starts at the first byte without another offer.
            let mut preview = q.read_complete(ticket(&files(), &digests), State::Pending, true,
                deadline(), &cancel).unwrap().err().unwrap();
            let mut source = File::open(&path).unwrap();
            preview.restart_unless_prefix_of(&mut source, deadline(), &cancel).unwrap();
            drop(preview.confirm(true, deadline(), &cancel).unwrap());
            assert_eq!(fs::metadata(&stage).unwrap().len(), 0);
            assert_eq!((load().state, load().checkpoint), (State::Pending, Checkpoint::empty()));
        }
        let mut offers = Vec::new();
        let result = copy_local_with_repair(&f.root, files(), &digests, 1024, true, deadline(), &cancel,
            |part, kept, dropped| { offers.push((part, kept, dropped)); true });
        assert_eq!(offers, if interrupted { vec![] } else { vec![(1, 0, size)] });
        assert_eq!(result, Ok(Saved));
    }
}

fn ticket(files: &[File], digests: &[String]) -> ArtifactTicket {
    super::super::local_copy::manifest(files, digests).unwrap().authorize(true, StorageBudget {
        free_bytes: Some(1024), reserve_bytes: 0, authorized_additional_bytes: 1024,
    }).unwrap().into_tickets().remove(0)
}

fn pending(f: &Fixture, files: &[File], digests: &[String]) -> (JournaledQuarantine, std::path::PathBuf, JournalKey) {
    let ticket = ticket(files, digests);
    let q = JournaledQuarantine::provision(&f.root).unwrap();
    let (stage, id) = (q.path.join(leaf(&ticket)), key(&ticket).unwrap());
    (q, stage, id)
}

#[test]
fn a_damaged_saved_copy_is_written_again_only_after_a_yes() {
    use super::super::local_copy::{copy_local_with_repair, prepare_local_store, saved};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let bytes = complete_set::synthetic_gguf(None);
    let path = f.parent.join("selected");
    fs::write(&path, &bytes).unwrap();
    // The temporary folder of macOS lies behind a link, which the library refuses.
    #[cfg(unix)]
    let app = f.parent.canonicalize().unwrap().join("damaged-app");
    #[cfg(windows)]
    let app = f.parent.join("damaged-app");
    let store = prepare_local_store(&app, true).unwrap();
    let asked = std::cell::Cell::new(0);
    let save = |yes: bool| copy_local_with_repair(&store, vec![File::open(&path).unwrap()], &[sha(&bytes)], 1 << 20, true,
        deadline(), &AtomicBool::new(false), |part, keep, tail| {
            assert_eq!((part, keep, tail), (1, 0, bytes.len() as u64));
            asked.set(asked.get() + 1);
            yes
        });
    assert_eq!(save(false), Ok(Saved));
    let part = saved::saved_copies(&app, true, deadline(), &AtomicBool::new(false), None).unwrap().copies[0].paths()[0].clone();
    let mut changed = bytes.clone();
    *changed.last_mut().unwrap() ^= 1;
    for damage in [changed, bytes[..9].to_vec(), Vec::new(), [&bytes[..], b"more"].concat()] {
        fs::write(&part, &damage).unwrap();
        asked.set(0);
        assert_eq!(save(false), Err(StageError::NotAuthorized.into()));
        assert_eq!((asked.get(), fs::read(&part).unwrap() == damage), (1, true));
        assert_eq!(save(true), Ok(Saved));
        assert_eq!((asked.get(), fs::read(&part).unwrap() == bytes), (2, true));
        // Whole again: nothing to ask.
        assert_eq!((save(true), asked.get()), (Ok(Reused), 2));
    }
    assert_eq!(fs::read(&path).unwrap(), bytes);
    // The old bytes stay when the source is no longer the checked one.
    fs::write(&part, &bytes[..9]).unwrap();
    fs::write(&path, vec![0; bytes.len()]).unwrap();
    assert_eq!(save(true), Err(StageError::Changed.into()));
    assert_eq!((asked.get(), fs::read(&part).unwrap() == bytes[..9]), (2, true));
    fs::write(&path, &bytes).unwrap();
    assert_eq!(save(true), Ok(Saved));
    let other = [&bytes[..], b"other"].concat();
    let second = f.parent.join("second");
    fs::write(&second, &other).unwrap();
    let c = AtomicBool::new(false);
    assert_eq!(copy_local(&store, vec![File::open(&second).unwrap()], &[sha(&other)], 1 << 20, true, deadline(), &c), Ok(Saved));
    // An unknown file is not damage that new bytes can repair. Its folder is
    // left out of the list, and the other copy stays in it.
    fs::write(part.with_file_name("extra"), b"x").unwrap();
    fs::write(&part, &bytes[..9]).unwrap();
    assert_eq!(save(true), Err(OwnershipError::UnsafeArtifact.into()));
    assert_eq!((asked.get(), fs::read(&part).unwrap() == bytes[..9]), (3, true));
    let page = saved::saved_copies(&app, true, deadline(), &c, None).unwrap();
    assert_eq!((page.unreadable, page.copies.len(), page.copies[0].bytes()), (true, 1, other.len() as u64));
    // The other copy can still be used.
    let files = page.copies[0].paths().iter().map(|path| File::open(path).unwrap()).collect::<Vec<_>>();
    page.copies[0].verify(&files, &[sha(&other)], 1 << 20, true, deadline(), &c).unwrap();
}

#[test]
fn a_repair_asks_for_each_part_and_looks_again_after_the_answer() {
    use super::super::local_copy::{copy_local_with_repair, prepare_local_store, saved};
    let _serial = serial_fixture();
    let f = Fixture::new();
    #[cfg(unix)]
    let app = f.parent.canonicalize().unwrap().join("parts-app");
    #[cfg(windows)]
    let app = f.parent.join("parts-app");
    let store = prepare_local_store(&app, true).unwrap();
    let (parts, _) = split_fixture();
    let digests = parts.iter().map(|bytes| sha(bytes)).collect::<Vec<_>>();
    let originals = [f.parent.join("part-one"), f.parent.join("part-two")];
    for (path, bytes) in originals.iter().zip(&parts) { fs::write(path, bytes).unwrap(); }
    let c = AtomicBool::new(false);
    let save = |answer: &mut dyn FnMut(usize) -> bool| copy_local_with_repair(&store,
        originals.iter().map(|path| File::open(path).unwrap()).collect(), &digests, 1 << 20, true, deadline(), &c,
        |part, _, _| answer(part));
    assert_eq!(save(&mut |_| false), Ok(Saved));
    let copies = saved::saved_copies(&app, true, deadline(), &c, None).unwrap().copies[0].paths().to_vec();
    for path in &copies { fs::write(path, b"damaged").unwrap(); }
    // Yes to the first part and no to the second: only the first is written.
    assert_eq!(save(&mut |part| part == 1), Err(StageError::NotAuthorized.into()));
    assert_eq!((fs::read(&copies[0]).unwrap() == parts[0], fs::read(&copies[1]).unwrap()), (true, b"damaged".to_vec()));
    // A stop during the question is a stop, not a no.
    assert_eq!(save(&mut |_| { c.store(true, std::sync::atomic::Ordering::Release); false }), Err(StageError::Cancelled.into()));
    c.store(false, std::sync::atomic::Ordering::Release);
    // The original changes during the question: the old bytes stay.
    assert_eq!(save(&mut |_| { fs::write(&originals[1], b"other").unwrap(); true }), Err(StageError::Changed.into()));
    fs::write(&originals[1], &parts[1]).unwrap();
    // The same when an unknown file appears during it.
    let extra = copies[0].with_file_name("extra");
    assert!(save(&mut |_| { fs::write(&extra, b"x").unwrap(); true }).is_err());
    assert_eq!(fs::read(&copies[1]).unwrap(), b"damaged");
    fs::remove_file(&extra).unwrap();
    // So does a part that was moved away during it. Windows does not let it move.
    #[cfg(unix)]
    {
        let moved = f.parent.join("moved-part");
        assert!(save(&mut |_| { fs::rename(&copies[1], &moved).unwrap(); true }).is_err());
        assert_eq!(fs::read(&moved).unwrap(), b"damaged");
        fs::rename(&moved, &copies[1]).unwrap();
    }
    let mut asked = Vec::new();
    assert_eq!(save(&mut |part| { asked.push(part); true }), Ok(Saved));
    assert_eq!((asked, fs::read(&copies[1]).unwrap() == parts[1]), (vec![2], true));
}

#[test]
fn a_first_save_without_enough_budget_leaves_an_empty_list() {
    use super::super::local_copy::{prepare_local_store, saved::saved_copies};
    let _serial = serial_fixture();
    let f = Fixture::new();
    // The temporary folder of macOS lies behind a link, which the library refuses.
    #[cfg(unix)]
    let app = f.parent.canonicalize().unwrap().join("refused-app");
    #[cfg(windows)]
    let app = f.parent.join("refused-app");
    let store = prepare_local_store(&app, true).unwrap();
    let bytes = complete_set::synthetic_gguf(None);
    let path = f.parent.join("selected");
    fs::write(&path, &bytes).unwrap();
    let c = AtomicBool::new(false);
    assert_eq!(copy_local(&store, vec![File::open(&path).unwrap()], &[sha(&bytes)], 1, true, deadline(), &c),
        Err(StageError::InsufficientStorage.into()));
    let page = saved_copies(&app, true, deadline(), &c, None).unwrap();
    assert!(page.copies.is_empty() && page.next_after.is_none());
}

#[cfg(windows)]
#[test]
fn the_private_library_is_made_once_and_used_again() {
    use super::super::local_copy::prepare_local_store;
    let _serial = serial_fixture();
    let f = Fixture::new();
    let app = f.parent.join("test-app");
    assert!(prepare_local_store(&app, false).is_err());
    assert!(!app.exists());
    let store = prepare_local_store(&app, true).unwrap();
    assert_eq!(prepare_local_store(&app, true).unwrap(), store);
    let bytes = complete_set::synthetic_gguf(None);
    let path = f.parent.join("selected");
    fs::write(&path, &bytes).unwrap();
    let save = || copy_local(&store, vec![File::open(&path).unwrap()], &[sha(&bytes)], 1024, true,
        deadline(), &AtomicBool::new(false));
    assert_eq!(save(), Ok(Saved));
    assert_eq!(save(), Ok(Reused));
    // An open folder is never taken for the library.
    let open = f.parent.join("open");
    fs::create_dir(&open).unwrap();
    assert!(prepare_local_store(&open, true).is_err());
    // Behind a link nothing is made.
    let link = f.parent.join("link");
    let plain = |path: &Path| path.to_str().unwrap().trim_start_matches(r"\\?\").to_owned();
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J", &plain(&link), &plain(&open)])
        .status().unwrap().success());
    assert!(prepare_local_store(&link.join("app"), true).is_err());
    assert!(!open.join("app").exists());
    fs::remove_dir(link).unwrap();
}

#[cfg(windows)]
#[test]
fn a_saved_copy_is_offered_and_checked_while_its_files_are_open() {
    use std::{fs::OpenOptions, io::Write};
    use super::super::{local_copy::{prepare_local_store, saved::saved_copies}, publication::part_name};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let app = f.parent.join("saved-app");
    let c = AtomicBool::new(false);
    let list = || saved_copies(&app, true, deadline(), &c, None).map(|page| page.copies);
    assert!(list().is_err() && !app.exists(), "looking made a folder");
    let store = prepare_local_store(&app, true).unwrap();
    let (parts, _) = split_fixture();
    let digests = parts.iter().map(|b| sha(b)).collect::<Vec<_>>();
    let originals = [f.parent.join("original"), f.parent.join("second")];
    let open = |paths: &[PathBuf]| paths.iter().map(|p| File::open(p).unwrap()).collect::<Vec<_>>();
    for (p, bytes) in originals.iter().zip(&parts) { fs::write(p, bytes).unwrap(); }
    assert_eq!(copy_local(&store, open(&originals), &digests, 1024, true, deadline(), &c), Ok(Saved));
    assert!(saved_copies(&app, false, deadline(), &c, None).is_err());
    let copies = list().unwrap();
    assert_eq!(copies.len(), 1);
    let copy = &copies[0];
    // The originals hold the same bytes, but they are not the saved files.
    assert!(copy.verify(&open(&originals), &digests, 1024, true, deadline(), &c).is_err());
    let files = open(copy.paths());
    assert!(copy.verify(&files, &digests, 1024, false, deadline(), &c).is_err());
    copy.verify(&files, &digests, 1024, true, deadline(), &c).unwrap();
    assert!(copy.verify(&files, &digests, copy.bytes() - 1, true, deadline(), &c).is_err());
    // An open window keeps the folder that it offers in its place.
    let path = &copy.paths()[0];
    let installed = path.parent().unwrap();
    assert!(fs::rename(installed, f.parent.join("moved")).is_err());
    let q = JournaledQuarantine::provision(&store).unwrap();
    let held = q.root.lock_store().unwrap();
    assert!(matches!(copy.verify(&files, &digests, 1024, true, deadline(), &c),
        Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::LockUnavailable)))));
    drop(held);
    // A writer beside the check, and changed bytes of the same length, are refused.
    let writer = OpenOptions::new().write(true).open(path).unwrap();
    assert!(copy.verify(&files, &digests, 1024, true, deadline(), &c).is_err());
    drop(writer);
    let mut bytes = fs::read(path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(path, bytes).unwrap();
    assert!(copy.check_selection(&files, deadline(), &c).is_err());
    let again = list().unwrap();
    assert!(again[0].verify(&open(again[0].paths()), &digests, 1024, true, deadline(), &c).is_err());
    // A list has pages, and an empty folder hides nothing.
    for i in 0..130u32 {
        let dir = q.root.create_child(&format!("installed-{i:064x}")).unwrap();
        if i > 0 { dir.open_locked(&part_name(0, 1), true, 1).unwrap().write_all(&[1]).unwrap(); }
    }
    let first = saved_copies(&app, true, deadline(), &c, None).unwrap();
    assert_eq!((first.copies.len(), first.next_after.is_some()), (127, true));
    let second = saved_copies(&app, true, deadline(), &c, first.next_after.as_deref()).unwrap();
    assert_eq!((second.copies.len(), second.next_after.is_none()), (3, true));
}

/// The copy stopped after the move and before the record, and the person then
/// chooses the moved files themselves. They stay open while they are recorded.
#[test]
fn a_moved_copy_is_recorded_while_its_own_files_are_chosen() {
    use super::super::{local_copy::manifest, publication::{part_name, PublicationStep}};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let c = AtomicBool::new(false);
    let (parts, _) = split_fixture();
    let digests = parts.iter().map(|b| sha(b)).collect::<Vec<_>>();
    let originals = [f.parent.join("original"), f.parent.join("second")];
    for (p, bytes) in originals.iter().zip(&parts) { fs::write(p, bytes).unwrap(); }
    let open = |paths: &[PathBuf]| paths.iter().map(|p| File::open(p).unwrap()).collect::<Vec<_>>();
    let set = manifest(&open(&originals), &digests).unwrap();
    let approved = || set.clone().authorize(true, StorageBudget {
        free_bytes: Some(1024), reserve_bytes: 0, authorized_additional_bytes: 1024,
    }).unwrap();
    let q = JournaledQuarantine::provision(&f.root).unwrap();
    for (ticket, data) in approved().into_tickets().into_iter().zip(&parts) {
        q.begin(ticket, deadline(), &c).unwrap()
            .stage(&mut std::io::Cursor::new(data), deadline(), &c, |_, _| {}).unwrap();
    }
    for step in [PublicationStep::Prepare, PublicationStep::Rename] {
        q.publication_step(approved(), step, true, deadline(), &c).unwrap();
    }
    let installed = q.path.join(format!("installed-{}", set.plan_sha256()));
    let moved = [installed.join(part_name(0, 2)), installed.join(part_name(1, 2))];
    let chosen = open(&moved);
    drop(q);
    assert_eq!(copy_local(&f.root, open(&moved), &digests, 1024, true, deadline(), &c), Ok(Saved));
    drop(chosen);
}

/// Three models in one library: one of two parts and two of one part.
struct Library { app: PathBuf, store: PathBuf, sources: Vec<Vec<PathBuf>>, c: AtomicBool }

impl Library {
    fn new(f: &Fixture, name: &str) -> Self {
        #[cfg(unix)]
        let app = f.parent.canonicalize().unwrap().join(name);
        #[cfg(windows)]
        let app = f.parent.join(name);
        let store = super::super::local_copy::prepare_local_store(&app, true).unwrap();
        let (two, _) = split_fixture();
        let one = complete_set::synthetic_gguf(None);
        let other = [&one[..], b"other"].concat();
        let sources = [two.to_vec(), vec![one], vec![other]].iter().enumerate().map(|(model, parts)| {
            parts.iter().enumerate().map(|(part, bytes)| {
                let path = f.parent.join(format!("{name}-source-{model}-{part}"));
                fs::write(&path, bytes).unwrap();
                path
            }).collect()
        }).collect();
        Self { app, store, sources, c: AtomicBool::new(false) }
    }
    fn files(&self, model: usize) -> Vec<File> { self.sources[model].iter().map(|path| File::open(path).unwrap()).collect() }
    fn digests(&self, model: usize) -> Vec<String> { self.sources[model].iter().map(|path| sha(&fs::read(path).unwrap())).collect() }
    fn save_within(&self, model: usize, budget: u64) -> Result<super::super::local_copy::CopyOutcome, VerifiedSetError> {
        copy_local(&self.store, self.files(model), &self.digests(model), budget, true, deadline(), &self.c)
    }
    fn save(&self, model: usize) -> Result<super::super::local_copy::CopyOutcome, VerifiedSetError> { self.save_within(model, 1 << 20) }
    fn plan(&self, model: usize) -> String {
        super::super::local_copy::manifest(&self.files(model), &self.digests(model)).unwrap().plan_sha256()
    }
    fn folder(&self, kind: &str, model: usize) -> PathBuf { self.store.join(ROOT).join(format!("{kind}{}", self.plan(model))) }
    fn copies(&self) -> Vec<super::super::local_copy::saved::SavedCopy> {
        let page = super::super::local_copy::saved::saved_copies(&self.app, true, deadline(), &self.c, None).unwrap();
        assert!(!page.unreadable);
        page.copies
    }
    fn copy(&self, model: usize) -> Option<super::super::local_copy::saved::SavedCopy> {
        let folder = self.folder("installed-", model);
        self.copies().into_iter().find(|copy| copy.paths()[0].parent().unwrap().file_name() == folder.file_name())
    }
    fn remove(&self, model: usize) -> Result<(), BindingError> { self.copy(model).unwrap().remove(true, deadline(), &self.c) }
    fn has_rows(&self, model: usize) -> bool {
        let plan = self.plan(model);
        // The two journals hold the plan as text in their only table.
        let found = |name: &str| fs::read(self.store.join(ROOT).join(name)).unwrap().windows(64).any(|text| text == plan.as_bytes());
        let id = key(&ticket(&self.files(model), &self.digests(model))).unwrap();
        let staged = journal::load(&self.store.join(ROOT).join(DB), &id).unwrap().is_some();
        assert!(!staged || (found(DB) && found("model-publication.sqlite3")));
        staged
    }
    /// Every name and every byte of the private folder.
    fn all(&self) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut seen = std::collections::BTreeMap::new();
        let mut folders = vec![self.store.join(ROOT)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let entry = entry.unwrap();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() { folders.push(entry.path()); }
                seen.insert(entry.path(), kind.is_file().then(|| fs::read(entry.path()).unwrap()));
            }
        }
        seen
    }
    fn leftovers(&self) -> usize {
        self.all().keys().filter(|path| path.file_name().unwrap().to_str().unwrap().starts_with(".removing-")).count()
    }
}

#[test]
fn a_removed_copy_is_gone_and_can_be_saved_again() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let l = Library::new(&f, "remove-app");
    let sources = || l.sources.iter().flatten().map(|path| fs::read(path).unwrap()).collect::<Vec<_>>();
    let originals = sources();
    for model in [0, 1] { assert_eq!(l.save(model), Ok(Saved)); }
    let before = l.all();
    assert_eq!(l.copy(0).unwrap().remove(false, deadline(), &l.c), Err(StageError::NotAuthorized.into()));
    assert_eq!(l.copy(0).unwrap().remove(true, Instant::now(), &l.c), Err(StageError::Deadline.into()));
    assert_eq!(l.copy(0).unwrap().remove(true, deadline(), &AtomicBool::new(true)), Err(StageError::Cancelled.into()));
    assert!(l.all() == before);
    for _ in 0..2 {
        assert_eq!(l.remove(0), Ok(()));
        assert!(!l.folder("installed-", 0).exists() && l.leftovers() == 0);
        assert_eq!((l.has_rows(0), l.has_rows(1), l.copies().len()), (false, true, 1));
        let other = l.folder("installed-", 1);
        assert!(l.all().iter().filter(|(path, _)| path.starts_with(&other)).eq(before.iter().filter(|(path, _)| path.starts_with(&other))));
        let copy = l.copy(1).unwrap();
        let files = copy.paths().iter().map(|path| File::open(path).unwrap()).collect::<Vec<_>>();
        copy.verify(&files, &l.digests(1), 1 << 20, true, deadline(), &l.c).unwrap();
        assert!(sources() == originals);
        drop((copy, files));
        assert_eq!((l.save(0), l.save(0)), (Ok(Saved), Ok(Reused)));
    }
}

#[test]
fn a_copy_that_changed_or_is_in_use_is_not_removed() {
    let _serial = serial_fixture();
    let f = Fixture::new();
    let l = Library::new(&f, "changed-app");
    assert_eq!(l.save(0), Ok(Saved));
    let parts = l.copy(0).unwrap().paths().to_vec();
    let bytes = fs::read(&parts[1]).unwrap();
    let extra = parts[0].with_file_name("extra");
    let outside = f.parent.join("outside");
    fs::write(&outside, b"outside").unwrap();
    let refused = |change: &dyn Fn(), undo: &dyn Fn(), error: BindingError| {
        let copy = l.copy(0).unwrap();
        change();
        let before = l.all();
        assert_eq!(copy.remove(true, deadline(), &l.c), Err(error));
        assert!(l.all() == before);
        undo();
    };
    let changed = || StageError::Changed.into();
    let restore = || fs::write(&parts[1], &bytes).unwrap();
    let mut other = bytes.clone();
    *other.last_mut().unwrap() ^= 1;
    refused(&|| fs::write(&parts[1], &other).unwrap(), &restore, changed());
    refused(&|| fs::write(&parts[1], b"short").unwrap(), &restore, changed());
    refused(&|| fs::rename(&parts[1], &outside).unwrap(), &|| fs::rename(&outside, &parts[1]).unwrap(), changed());
    fs::write(&outside, b"outside").unwrap();
    refused(&|| fs::write(&extra, b"x").unwrap(), &|| fs::remove_file(&extra).unwrap(), changed());
    refused(&|| fs::create_dir(&extra).unwrap(), &|| fs::remove_dir(&extra).unwrap(), changed());
    refused(&|| link(&outside, &extra), &|| unlink(&extra), changed());
    refused(&|| fs::hard_link(&parts[1], f.parent.join("second-name")).unwrap(),
        &|| fs::remove_file(f.parent.join("second-name")).unwrap(), changed());
    assert_eq!(fs::read(&outside).unwrap(), b"outside");
    // A journal of a newer version: its version number is at byte 60.
    for name in [DB, "model-publication.sqlite3"] {
        let path = l.store.join(ROOT).join(name);
        let version = |value: u8| {
            let mut all = fs::read(&path).unwrap();
            all[63] = value;
            fs::write(&path, all).unwrap();
        };
        refused(&|| version(2), &|| version(1), JournalError::WrongSchema.into());
    }
    #[cfg(windows)]
    {
        let original = fs::metadata(&parts[1]).unwrap().permissions();
        let mut protected = original.clone();
        protected.set_readonly(true);
        refused(&|| fs::set_permissions(&parts[1], protected.clone()).unwrap(),
            &|| {
                assert!(fs::metadata(&parts[1]).unwrap().permissions().readonly());
                fs::set_permissions(&parts[1], original.clone()).unwrap();
            }, OwnershipError::Io.into());
    }
    // Someone uses a part. Windows refuses an open file, Unix a locked one.
    let copy = l.copy(0).unwrap();
    let held = File::open(&parts[1]).unwrap();
    held.try_lock().unwrap();
    assert_eq!(copy.remove(true, deadline(), &l.c), Err(OwnershipError::LockUnavailable.into()));
    drop(held);
    assert_eq!(fs::read(&parts[1]).unwrap(), bytes);
    // A second list shows the same copy. On Windows it holds the folder.
    let (first, second) = (l.copy(0).unwrap(), l.copy(0).unwrap());
    #[cfg(windows)]
    {
        assert_eq!(first.remove(true, deadline(), &l.c), Err(OwnershipError::LockUnavailable.into()));
        assert_eq!((fs::read(&parts[1]).unwrap() == bytes, l.has_rows(0)), (true, true));
        assert_eq!(second.remove(true, deadline(), &l.c), Ok(()));
    }
    #[cfg(unix)]
    {
        assert_eq!(first.remove(true, deadline(), &l.c), Ok(()));
        let before = l.all();
        assert_eq!(second.remove(true, deadline(), &l.c), Err(changed()));
        assert!(l.all() == before);
    }
    assert_eq!((l.copies().len(), l.leftovers()), (0, 0));
}

#[test]
fn an_interrupted_removal_is_finished_by_the_next_save_or_removal() {
    use super::super::local_copy::STOP;
    let _serial = serial_fixture();
    let f = Fixture::new();
    // After the new name, after each of the two parts and after the records.
    for stop in 1..=4 {
        for next in 0..4 {
            let l = Library::new(&f, &format!("stop-{stop}-{next}"));
            for model in [0, 1] { assert_eq!(l.save(model), Ok(Saved)); }
            STOP.set(stop);
            assert_eq!(l.remove(0), Err(BindingError::RecoveryRequired));
            assert_eq!((l.copies().len(), l.leftovers(), l.has_rows(0)), (1, 1, stop < 4));
            assert_eq!(fs::read_dir(l.folder(".removing-", 0)).unwrap().count(), 3usize.saturating_sub(stop));
            match next {
                0 => assert_eq!((l.save(0), l.save(0)), (Ok(Saved), Ok(Reused))),
                1 => assert_eq!(l.save(2), Ok(Saved)),
                2 => assert_eq!(l.remove(1), Ok(())),
                _ => {
                    let live = l.copy(1).unwrap().paths().to_vec();
                    assert_eq!(super::super::local_copy::saved::resume_removals(&l.app, true, deadline(), &l.c), Ok(()));
                    assert_eq!(l.copy(1).unwrap().paths(), live.as_slice());
                    for (path, digest) in live.iter().zip(l.digests(1)) {
                        assert_eq!(sha(&fs::read(path).unwrap()), digest);
                    }
                }
            }
            assert_eq!((l.leftovers(), l.has_rows(0), l.has_rows(1)), (0, next == 0, next != 2));
            assert_eq!(l.copies().len(), match next { 2 => 0, 3 => 1, _ => 2 });
            assert_eq!(l.save(0), Ok(if next == 0 { Reused } else { Saved }));
        }
    }
}

#[test]
fn the_last_removal_can_be_finished_without_saving_another_copy() {
    use super::super::local_copy::{saved::{resume_removals, saved_copies_with_pending}, STOP};
    let _serial = serial_fixture();
    let f = Fixture::new();
    for stop in 1..=4 {
        let l = Library::new(&f, &format!("resume-{stop}"));
        let page = || saved_copies_with_pending(&l.app, true, deadline(), &l.c, None).unwrap();
        assert_eq!(l.save(0), Ok(Saved));
        assert!(!page().1);
        STOP.set(stop);
        assert_eq!(l.remove(0), Err(BindingError::RecoveryRequired));
        let before = l.all();
        let (pending, needs_cleanup) = page();
        assert!(needs_cleanup && pending.copies.is_empty());
        assert!(l.all() == before);
        assert_eq!(resume_removals(&l.app, false, deadline(), &l.c), Err(StageError::NotAuthorized.into()));
        assert_eq!(resume_removals(&l.app, true, Instant::now(), &l.c), Err(StageError::Deadline.into()));
        assert_eq!(resume_removals(&l.app, true, deadline(), &AtomicBool::new(true)), Err(StageError::Cancelled.into()));
        assert!(l.all() == before);
        assert_eq!(resume_removals(&l.app, true, deadline(), &l.c), Ok(()));
        assert_eq!((l.leftovers(), l.has_rows(0)), (0, false));
        let (finished, needs_cleanup) = page();
        assert!(!needs_cleanup && finished.copies.is_empty());
    }
}

#[test]
fn an_invalid_installed_name_does_not_hide_or_join_pending_removals() {
    use super::super::local_copy::{saved::{resume_removals, saved_copies, saved_copies_with_pending}, STOP};
    let _serial = serial_fixture();
    let f = Fixture::new();
    let l = Library::new(&f, "mixed-app");
    assert_eq!(l.save(0), Ok(Saved));
    STOP.set(1);
    assert_eq!(l.remove(0), Err(BindingError::RecoveryRequired));
    let odd = l.store.join(ROOT).join("installed-invalid");
    fs::create_dir(&odd).unwrap();
    let unrelated = odd.join("keep");
    fs::write(&unrelated, b"untouched").unwrap();
    let before = l.all();
    assert!(matches!(saved_copies(&l.app, true, deadline(), &l.c, None),
        Err(BindingError::Ownership(OwnershipError::UnsafeArtifact))));
    let (page, pending) = saved_copies_with_pending(&l.app, true, deadline(), &l.c, None).unwrap();
    assert!(pending && page.unreadable && page.copies.is_empty());
    assert!(l.all() == before);
    assert_eq!(resume_removals(&l.app, true, deadline(), &l.c), Ok(()));
    assert_eq!(l.leftovers(), 0);
    assert_eq!(fs::read(unrelated).unwrap(), b"untouched");
}

#[test]
fn finishing_a_removal_stops_at_the_deadline_or_a_cancel() {
    use super::super::local_copy::STOP;
    let _serial = serial_fixture();
    let f = Fixture::new();
    let l = Library::new(&f, "late-app");
    assert_eq!(l.save(0), Ok(Saved));
    STOP.set(1);
    assert_eq!(l.remove(0), Err(BindingError::RecoveryRequired));
    let before = l.all();
    {
        let q = JournaledQuarantine::provision(&l.store).unwrap();
        for plan in [l.plan(0), l.plan(1)] {
            assert_eq!(q.finish_removals(&plan, Instant::now(), &l.c), Err(StageError::Deadline.into()));
            assert_eq!(q.finish_removals(&plan, deadline(), &AtomicBool::new(true)), Err(StageError::Cancelled.into()));
        }
    }
    assert!(l.all() == before);
    assert_eq!((l.save(0), l.leftovers()), (Ok(Saved), 0));
}

#[test]
fn an_unknown_entry_in_an_interrupted_removal_is_kept_and_counted() {
    use super::super::local_copy::STOP;
    let _serial = serial_fixture();
    let f = Fixture::new();
    let l = Library::new(&f, "unknown-app");
    let outside = f.parent.join("outside");
    fs::write(&outside, b"outside").unwrap();
    let size = |model: usize| l.sources[model].iter().map(|path| fs::metadata(path).unwrap().len()).sum::<u64>();
    // Two names that look like a part but are none, a link and a folder.
    for kind in 0..4 {
        assert_eq!(l.save(0), Ok(Saved));
        // On Windows a file made here is not private, so it is not measured either.
        let measured = cfg!(unix) && kind < 2;
        if !measured { assert_eq!(l.save(1), Ok(Saved)); }
        STOP.set(1);
        assert_eq!(l.remove(0), Err(BindingError::RecoveryRequired));
        let left = l.folder(".removing-", 0);
        let odd = left.join(["model-00003-of-00002.gguf", "model-1-of-2.gguf", "model-00001-of-00003.gguf", "model.gguf"][kind]);
        match kind { 0 | 1 => fs::write(&odd, b"x").unwrap(), 2 => link(&outside, &odd), _ => folder(&odd) }
        // As private as a real part, so only the name tells them apart.
        #[cfg(unix)]
        if kind < 2 { fs::set_permissions(&odd, fs::Permissions::from_mode(0o600)).unwrap(); }
        let inside = || l.all().into_iter().filter(|(path, _)| path.starts_with(&left)).collect::<Vec<_>>();
        let before = inside();
        assert!(super::super::local_copy::saved::resume_removals(&l.app, true, deadline(), &l.c).is_err());
        assert!(inside() == before && l.has_rows(0));
        assert_eq!(l.save(0), Err(BindingError::RecoveryRequired.into()));
        if measured {
            // A file takes space, so it counts, but it stops no other model.
            assert_eq!(l.save_within(1, size(0) + size(1) - 1), Err(StageError::InsufficientStorage.into()));
            assert_eq!(l.save_within(1, size(0) + size(1) + 16), Ok(Saved));
        } else {
            // What cannot be measured could exceed the limit, so nothing is saved.
            assert!(l.save(2).is_err() && !l.folder("installed-", 2).exists());
        }
        assert_eq!(l.remove(1), Ok(()));
        assert!(inside() == before && l.has_rows(0));
        assert_eq!(fs::read(&outside).unwrap(), b"outside");
        if kind == 3 { fs::remove_dir(&odd).unwrap() } else { unlink(&odd) }
    }
    assert_eq!(l.save(0), Ok(Saved));
    assert_eq!(l.leftovers(), 0);
}
