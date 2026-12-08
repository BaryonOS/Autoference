//! Read-only incumbent projection across explicit offline fixture transitions.
//! No legal consent, production transport, mutation or activation authority.
use crate::{inspect, Inventory};
use autoference_core::participation::{Disclosure, FixtureParticipation, FixtureView};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureLifecycleAction {
    Observe,
    Decline,
    Withdraw,
    ServiceAvailable(bool),
    ReplaceDisclosure(Disclosure),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureLifecycleInventory {
    pub lifecycle: FixtureView,
    pub incumbents: Inventory,
}

/// Compose existing lifecycle transitions and existing bounded, read-only
/// profile inspection at one application-side boundary. Neither refusal
/// nor a fixture grant changes the availability or eligibility of local
/// assets. The caller supplies its established local DB path; this is not
/// an IPC endpoint or permission to inspect arbitrary paths.
pub fn apply_fixture_lifecycle(
    state: &mut FixtureParticipation,
    action: FixtureLifecycleAction,
    now: u64,
    local_db: &Path,
) -> FixtureLifecycleInventory {
    match action {
        FixtureLifecycleAction::Observe => {}
        FixtureLifecycleAction::Decline => state.decline(),
        FixtureLifecycleAction::Withdraw => state.withdraw(),
        FixtureLifecycleAction::ServiceAvailable(available) =>
            state.set_fixture_service_available(now, available),
        FixtureLifecycleAction::ReplaceDisclosure(disclosure) =>
            state.replace_disclosure(disclosure),
    }
    FixtureLifecycleInventory {
        lifecycle: state.view(now),
        incumbents: inspect(local_db),
    }
}
