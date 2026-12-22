//! S01.2 offline cross-boundary regression tests using existing C and L APIs.
//! All inputs are fabricated; no real export, public registry or consent record.

use autoference_contracts::{
    canonical_json, digest,
    collective_fixture::{
        check_fixture_receipt_lookup, check_fixture_submit_receipt, FixtureReceiptLookup,
    },
    collective_empirical::{PreviewIdentities, UnverifiedPreview},
};
use autoference_core::participation::{Disclosure, FixtureParticipation, Phase};
use serde_json::{json, Value};

fn synthetic_record() -> Value {
    let fixtures: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    assert_eq!(fixtures["synthetic_contract_vectors_only"], true);
    fixtures["vectors"][0]["record"].clone()
}

fn parse(row: &Value) -> Option<UnverifiedPreview> {
    UnverifiedPreview::parse(canonical_json(row)?.as_bytes())
}

fn identities(row: &Value) -> PreviewIdentities {
    parse(row).unwrap().identities().unwrap()
}

fn disclosure(row: &Value) -> Disclosure {
    // Bind the fixture's sample digest to the actual canonical example bytes.
    // The local notice digest is intentionally a fabricated constant.
    let sample = digest(row).unwrap();
    let mut bytes = [0u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&sample[2 * index..2 * index + 2], 16).unwrap();
    }
    Disclosure::new(1, 1, [1; 32], bytes).unwrap()
}

fn assert_inert(state: &mut FixtureParticipation, now: u64, phase: Phase, pending: bool) {
    let view = state.view(now);
    assert_eq!(view.phase, phase);
    assert_eq!(view.fixture_request_pending, pending);
    assert!(!view.research_transmission_enabled);
    assert!(!view.current_licence_enforced);
    assert!(view.preserve_local_assets);
}

#[test]
fn structural_digest_acceptance_cannot_establish_public_origin() {
    let mut row = synthetic_record();
    // An invented private-origin descriptor, not a real path or device identity.
    let private_reference = digest(&json!({"fixture": "not-a-public-definition"})).unwrap();
    row["context"]["workload"]["scenario_sha256"] = json!(private_reference);
    let initial = identities(&row);
    let mut other = row.clone();
    other["context"]["hardware"]["memory_mib"] = json!(65536);
    let changed = identities(&other);
    assert_ne!(initial.context, changed.context);
    assert_ne!(initial.record, changed.record);
    assert_eq!(row["context"]["workload"]["scenario_sha256"],
               other["context"]["workload"]["scenario_sha256"]);
    // The actual parser accepts both digest-shaped claims. They are still
    // linkable through the supplied reference, irrespective of context identity.
    // Never use structural validity as a public-reference resolution decision.
    other["context"]["workload"]["scenario_sha256"] = json!("not-a-digest");
    assert!(parse(&other).is_none());
}

#[test]
fn structurally_valid_repetition_does_not_establish_independence_or_authority() {
    let row = synthetic_record();
    let initial = identities(&row);
    assert_eq!(initial, identities(&row));
    let mut repeated = row.clone();
    repeated["attempt"]["purpose"] = json!("confirmatory");
    repeated["attempt"]["ordinal"] = json!(1);
    let changed = identities(&repeated);
    assert_eq!(initial.context, changed.context);
    assert_eq!(initial.cell, changed.cell);
    assert_ne!(initial.record, changed.record);
    // A distinct record is not an independent machine, authorization or
    // verified execution. Both examples remain structurally valid fixtures.
    let mut state = FixtureParticipation::new(disclosure(&row));
    state.join();
    state.set_fixture_service_available(1, true);
    assert!(state.begin_fixture_request(1).is_none());
    assert_inert(&mut state, 1, Phase::AwaitingPreview, false);
}

#[test]
fn changed_sample_and_withdrawal_invalidate_pending_fixture_request() {
    let row = synthetic_record();
    let mut changed = row.clone();
    changed["attempt"]["metric"]["value"] = json!(123457);
    assert_ne!(identities(&row).record, identities(&changed).record);
    let old = disclosure(&row);
    let new = disclosure(&changed);
    assert_ne!(old.sample_digest(), new.sample_digest());
    let mut state = FixtureParticipation::new(old);
    state.join();
    state.set_fixture_service_available(1, true);
    let previous = state.preview_fixture(1).unwrap();
    assert!(state.accept_fixture(&previous, 1, 10));
    let pending = state.begin_fixture_request(2).unwrap();
    assert_inert(&mut state, 2, Phase::FixtureAccepted, true);

    // Material change to the actual sample bytes invalidates existing tickets
    // even if the notice and schema revision numbers are unchanged.
    state.replace_disclosure(new);
    assert_inert(&mut state, 2, Phase::AwaitingPreview, false);
    assert!(!state.finish_fixture_request(2, &pending));
    assert!(!state.accept_fixture(&previous, 2, 10));
    assert!(state.begin_fixture_request(2).is_none());

    let fresh = state.preview_fixture(3).unwrap();
    assert_eq!(fresh.disclosure(), new);
    assert!(state.accept_fixture(&fresh, 3, 10));
    let request = state.begin_fixture_request(3).unwrap();
    assert!(!state.finish_fixture_request(3, &pending));
    assert_inert(&mut state, 3, Phase::FixtureAccepted, true);
    state.withdraw();
    assert!(!state.finish_fixture_request(3, &request));
    assert!(state.begin_fixture_request(3).is_none());
    assert_inert(&mut state, 3, Phase::Withdrawn, false);

    // Restart is not restoration of a grant or evidence of remote deletion.
    let mut restarted = FixtureParticipation::new(new);
    restarted.join();
    restarted.set_fixture_service_available(4, true);
    assert!(restarted.begin_fixture_request(4).is_none());
    assert!(!restarted.finish_fixture_request(4, &request));
    assert_inert(&mut restarted, 4, Phase::AwaitingPreview, false);
}

#[test]
fn matching_closed_fixture_receipt_cannot_complete_withdrawn_request() {
    // The closed service generated these bodies in #247. Receipt matching
    // and participation use independent fixture inputs and identities.
    let vector: Value = serde_json::from_str(include_str!(
        "../../contracts/src/collective_fixture/fixtures/closed-receipt-vector.json"
    ))
    .unwrap();
    let expected = vector["expected"].as_str().unwrap();
    let wire = |field: &str| vector[field].as_str().unwrap().as_bytes();

    let mut state = FixtureParticipation::new(disclosure(&synthetic_record()));
    state.join();
    state.set_fixture_service_available(1, true);
    let preview = state.preview_fixture(1).unwrap();
    assert!(state.accept_fixture(&preview, 1, 10));
    let current = state.begin_fixture_request(2).unwrap();
    assert!(check_fixture_submit_receipt(wire("submit"), expected));
    assert!(state.finish_fixture_request(2, &current));

    let withdrawn = state.begin_fixture_request(3).unwrap();
    state.withdraw();
    assert!(check_fixture_submit_receipt(wire("replay"), expected));
    assert_eq!(
        check_fixture_receipt_lookup(wire("lookup"), expected),
        Some(FixtureReceiptLookup::MatchesExpected)
    );
    assert!(!state.finish_fixture_request(4, &withdrawn));
    assert!(state.begin_fixture_request(4).is_none());
    assert_inert(&mut state, 4, Phase::Withdrawn, false);

    let fresh_preview = state.preview_fixture(5).unwrap();
    assert!(state.accept_fixture(&fresh_preview, 5, 10));
    let fresh = state.begin_fixture_request(5).unwrap();
    assert!(!state.finish_fixture_request(5, &withdrawn));
    assert_inert(&mut state, 5, Phase::FixtureAccepted, true);
    assert!(state.finish_fixture_request(5, &fresh));
}
