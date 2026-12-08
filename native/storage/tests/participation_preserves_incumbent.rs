//! Software-only preservation test against the existing engine-generated
//! disposable profile-index database. No live participation or activation.
use autoference_core::participation::{Disclosure, FixtureParticipation, Phase};
use autoference_storage::{inspect, Inventory};
use std::path::{Path, PathBuf};

fn assert_preserved(path: &Path, before: &[u8], state: &mut FixtureParticipation,
    now: u64, phase: Phase) {
    let view = state.view(now);
    assert_eq!(view.phase, phase);
    assert!(view.preserve_local_assets);
    assert!(!view.research_transmission_enabled);
    assert!(!view.current_licence_enforced);
    assert_eq!(inspect(path), Inventory::Stored { generation: 1, prefill: 0, combined: 0 });
    assert_eq!(std::fs::read(path).unwrap().as_slice(), before);
}

/// Selected by the existing Engine-generated SQLite contract test CI step.
/// The caller provides a disposable engine fixture, never a production DB.
#[test]
#[ignore = "requires engine-generated contract fixture"]
fn reads_engine_contract_without_mutation_after_fixture_participation() {
    let path = PathBuf::from(std::env::var_os("AUTOFERENCE_CONTRACT_DB")
        .expect("disposable engine contract fixture"));
    let before = std::fs::read(&path).unwrap();
    let disclosure = Disclosure::new(1, 1, [1; 32], [2; 32]).unwrap();
    let mut state = FixtureParticipation::new(disclosure);
    assert_preserved(&path, &before, &mut state, 1, Phase::AwaitingPreview);

    let declined = state.preview_fixture(2).unwrap();
    state.decline();
    assert!(!state.accept_fixture(&declined, 2, 10));
    assert_preserved(&path, &before, &mut state, 2, Phase::Declined);

    let preview = state.preview_fixture(3).unwrap();
    assert!(state.accept_fixture(&preview, 3, 10));
    state.set_fixture_service_available(3, true);
    let interrupted = state.begin_fixture_request(4).unwrap();
    state.set_fixture_service_available(5, false);
    assert!(!state.finish_fixture_request(5, &interrupted));
    assert_preserved(&path, &before, &mut state, 5, Phase::FixtureAccepted);
    state.set_fixture_service_available(6, true);
    let expired = state.begin_fixture_request(6).unwrap();
    assert_preserved(&path, &before, &mut state, 13, Phase::Expired);
    assert!(!state.finish_fixture_request(13, &expired));

    let preview = state.preview_fixture(14).unwrap();
    assert!(state.accept_fixture(&preview, 14, 10));
    let pending = state.begin_fixture_request(15).unwrap();
    state.withdraw();
    assert!(!state.finish_fixture_request(15, &pending));
    assert_preserved(&path, &before, &mut state, 15, Phase::Withdrawn);

    let mut restarted = FixtureParticipation::new(disclosure);
    assert_preserved(&path, &before, &mut restarted, 16, Phase::AwaitingPreview);
    assert!(restarted.begin_fixture_request(16).is_none());
}
