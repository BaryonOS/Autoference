//! Software-only preservation test through the read-only participation
//! adapter, using the existing disposable engine-generated profile index.
use autoference_core::participation::{Disclosure, FixtureParticipation, Phase};
use autoference_storage::{
    participation::{apply_fixture_lifecycle, FixtureLifecycleAction as Action},
    Inventory,
};
use std::path::{Path, PathBuf};

fn assert_preserved(path: &Path, before: &[u8], state: &mut FixtureParticipation,
    action: Action, now: u64, phase: Phase) {
    // Exercise the actual storage-backed lifecycle boundary: a refusal or
    // service outage must still project the same local stored incumbent.
    let result = apply_fixture_lifecycle(state, action, now, path);
    assert_eq!(result.lifecycle.phase, phase);
    assert!(result.lifecycle.preserve_local_assets);
    assert!(!result.lifecycle.research_transmission_enabled);
    assert!(!result.lifecycle.current_licence_enforced);
    assert_eq!(result.incumbents, Inventory::Stored { generation: 1, prefill: 0, combined: 0 });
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
    state.join();
    assert_preserved(&path, &before, &mut state, Action::Observe, 1, Phase::AwaitingPreview);

    let declined = state.preview_fixture(2).unwrap();
    assert_preserved(&path, &before, &mut state, Action::Decline, 2, Phase::Declined);
    assert!(!state.accept_fixture(&declined, 2, 10));

    let preview = state.preview_fixture(3).unwrap();
    assert!(state.accept_fixture(&preview, 3, 10));
    assert_preserved(&path, &before, &mut state, Action::ServiceAvailable(true), 3, Phase::FixtureAccepted);
    let interrupted = state.begin_fixture_request(4).unwrap();
    assert_preserved(&path, &before, &mut state, Action::ServiceAvailable(false), 5, Phase::FixtureAccepted);
    assert!(!state.finish_fixture_request(5, &interrupted));
    assert_preserved(&path, &before, &mut state, Action::ServiceAvailable(true), 6, Phase::FixtureAccepted);
    let expired = state.begin_fixture_request(6).unwrap();
    assert_preserved(&path, &before, &mut state, Action::Observe, 13, Phase::Expired);
    assert!(!state.finish_fixture_request(13, &expired));

    let preview = state.preview_fixture(14).unwrap();
    assert!(state.accept_fixture(&preview, 14, 10));
    let pending = state.begin_fixture_request(15).unwrap();
    assert_preserved(&path, &before, &mut state, Action::Withdraw, 15, Phase::Withdrawn);
    assert!(!state.finish_fixture_request(15, &pending));

    let changed = Disclosure::new(2, 1, [3; 32], [2; 32]).unwrap();
    assert_preserved(&path, &before, &mut state, Action::ReplaceDisclosure(changed), 16, Phase::AwaitingPreview);
    let mut restarted = FixtureParticipation::new(changed);
    restarted.join();
    assert_preserved(&path, &before, &mut restarted, Action::Observe, 17, Phase::AwaitingPreview);
    assert!(restarted.begin_fixture_request(17).is_none());
}
