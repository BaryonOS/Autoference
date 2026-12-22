//! Offline participation lifecycle fixture; not a legal consent record,
//! access restriction, compute authorization, or transmission capability.
use std::sync::Arc;

const MAX_FIXTURE_GRANT_SECONDS: u64 = 3600;

/// Bind an explicit preview to its precise prospective notice and example.
/// Digests are local content references, never participant/device identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Disclosure {
    terms_revision: u32,
    schema_revision: u32,
    notice_digest: [u8; 32],
    sample_digest: [u8; 32],
}

impl Disclosure {
    pub fn new(terms_revision: u32, schema_revision: u32,
        notice_digest: [u8; 32], sample_digest: [u8; 32]) -> Option<Self> {
        if terms_revision == 0 || schema_revision == 0
            || notice_digest == [0; 32] || sample_digest == [0; 32] {
            return None;
        }
        Some(Self { terms_revision, schema_revision, notice_digest, sample_digest })
    }
    pub fn terms_revision(&self) -> u32 { self.terms_revision }
    pub fn schema_revision(&self) -> u32 { self.schema_revision }
    pub fn notice_digest(&self) -> [u8; 32] { self.notice_digest }
    pub fn sample_digest(&self) -> [u8; 32] { self.sample_digest }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    AwaitingPreview,
    Previewed,
    Declined,
    FixtureAccepted,
    Expired,
    Withdrawn,
    ClockInvalid,
}

/// How results may leave the device (ADR-011). The choice never changes which
/// local functions are available; without a grant nothing is sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transmission {
    None,
    PerContribution,
    Automatic,
}

/// Opaque, process-local preview ticket; not a persistent identifier.
#[derive(Clone, Debug)]
pub struct FixturePreview {
    disclosure: Disclosure,
    ticket: Arc<()>,
}
impl FixturePreview {
    pub fn disclosure(&self) -> Disclosure { self.disclosure }
}

/// A simulated request ticket, not a network credential or send permission.
#[derive(Debug)]
pub struct FixtureRequest(Arc<()>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureView {
    pub phase: Phase,
    /// Joining opens local research; it is not consent to transmission.
    pub local_research_available: bool,
    pub transmission: Transmission,
    pub fixture_service_available: bool,
    pub fixture_request_pending: bool,
    pub research_transmission_enabled: bool,
    pub current_licence_enforced: bool,
    pub preserve_local_assets: bool,
}

/// In-memory only. Dropping/restarting this state cannot restore authorization.
/// No actual data, files, model handles, user information, network ports,
/// persistent identities, or execution policy are held or controlled here.
#[derive(Debug)]
pub struct FixtureParticipation {
    disclosure: Disclosure,
    joined: bool,
    phase: Phase,
    transmission: Transmission,
    preview: Option<Arc<()>>,
    expires: Option<u64>,
    pending: Option<Arc<()>>,
    last_time: Option<u64>,
    available: bool,
}

impl FixtureParticipation {
    pub fn new(disclosure: Disclosure) -> Self {
        Self {
            disclosure, joined: false, phase: Phase::AwaitingPreview,
            transmission: Transmission::None, preview: None,
            expires: None, pending: None, last_time: None, available: false,
        }
    }

    fn invalidate(&mut self, phase: Phase) {
        self.phase = phase;
        self.transmission = Transmission::None;
        self.preview = None;
        self.expires = None;
        self.pending = None;
    }

    // Injected monotonic fixture time, not an approved production clock.
    // Rollback invalidates the grant/tickets and requires fresh preview.
    fn observe(&mut self, now: u64) -> bool {
        if self.last_time.is_some_and(|last| now < last) {
            self.invalidate(Phase::ClockInvalid);
            self.available = false;
            return false;
        }
        self.last_time = Some(now);
        if self.expires.is_some_and(|expires| now >= expires) {
            self.invalidate(Phase::Expired);
        }
        true
    }

    pub fn replace_disclosure(&mut self, disclosure: Disclosure) {
        if disclosure != self.disclosure {
            self.disclosure = disclosure;
            self.invalidate(Phase::AwaitingPreview);
        }
    }

    /// The UI must present the exact notice/example matching these digests.
    /// This simulation does not establish that a real notice was displayed.
    pub fn preview_fixture(&mut self, now: u64) -> Option<FixturePreview> {
        if !self.observe(now) { return None; }
        self.invalidate(Phase::Previewed);
        let ticket = Arc::new(());
        self.preview = Some(Arc::clone(&ticket));
        Some(FixturePreview { disclosure: self.disclosure, ticket })
    }

    /// Join the programme. This authorizes no transmission.
    pub fn join(&mut self) { self.joined = true; }

    /// End participation: local research stops and any grant ends. Local
    /// assets and earlier results are not touched here.
    pub fn leave(&mut self) {
        self.joined = false;
        self.invalidate(Phase::Withdrawn);
    }

    /// Refuse or withdraw transmission only; the participant stays joined.
    pub fn decline(&mut self) { self.invalidate(Phase::Declined); }
    pub fn withdraw(&mut self) { self.invalidate(Phase::Withdrawn); }

    /// Explicit fixture acknowledgement; the test TTL is not an entitlement
    /// limit or a decision about actual participation terms.
    pub fn accept_fixture(&mut self, preview: &FixturePreview, now: u64, ttl: u64) -> bool {
        self.accept(preview, now, ttl, Transmission::Automatic)
    }

    /// The same acknowledgement for exactly one contribution. The grant ends
    /// when that contribution is acknowledged; the next one needs a new preview.
    pub fn accept_fixture_once(&mut self, preview: &FixturePreview, now: u64, ttl: u64) -> bool {
        self.accept(preview, now, ttl, Transmission::PerContribution)
    }

    fn accept(&mut self, preview: &FixturePreview, now: u64, ttl: u64, transmission: Transmission)
        -> bool {
        if !self.observe(now) || !self.joined || self.phase != Phase::Previewed
            || preview.disclosure != self.disclosure
            || !self.preview.as_ref().is_some_and(|ticket| Arc::ptr_eq(ticket, &preview.ticket))
            || !(1..=MAX_FIXTURE_GRANT_SECONDS).contains(&ttl) {
            return false;
        }
        let Some(expires) = now.checked_add(ttl) else { return false; };
        self.invalidate(Phase::FixtureAccepted);
        self.transmission = transmission;
        self.expires = Some(expires);
        true
    }

    /// Outage cancels simulated in-flight work without revoking an otherwise
    /// fresh grant. Recovery never starts a send on its own.
    pub fn set_fixture_service_available(&mut self, now: u64, available: bool) {
        if !self.observe(now) { return; }
        self.available = available;
        if !available { self.pending = None; }
    }

    pub fn begin_fixture_request(&mut self, now: u64) -> Option<FixtureRequest> {
        if !self.observe(now) || self.phase != Phase::FixtureAccepted
            || !self.available || self.pending.is_some() {
            return None;
        }
        let ticket = Arc::new(());
        self.pending = Some(Arc::clone(&ticket));
        Some(FixtureRequest(ticket))
    }

    /// Acknowledge only the current simulated ticket. Late completion after
    /// outage/expiry/withdrawal/version change cannot restore authorization.
    pub fn finish_fixture_request(&mut self, now: u64, request: &FixtureRequest) -> bool {
        if !self.observe(now) || self.phase != Phase::FixtureAccepted || !self.available
            || !self.pending.as_ref().is_some_and(|ticket| Arc::ptr_eq(ticket, &request.0)) {
            return false;
        }
        self.pending = None;
        if self.transmission == Transmission::PerContribution {
            self.invalidate(Phase::AwaitingPreview);
        }
        true
    }

    pub fn view(&mut self, now: u64) -> FixtureView {
        self.observe(now);
        FixtureView {
            phase: self.phase,
            local_research_available: self.joined,
            transmission: self.transmission,
            fixture_service_available: self.available,
            fixture_request_pending: self.pending.is_some(),
            research_transmission_enabled: false,
            current_licence_enforced: false,
            preserve_local_assets: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disclosure(version: u32) -> Disclosure {
        Disclosure::new(version, 1, [1; 32], [2; 32]).unwrap()
    }
    fn assert_boundary(state: &mut FixtureParticipation, now: u64, phase: Phase) {
        let v = state.view(now);
        assert_eq!(v.phase, phase);
        assert!(!v.research_transmission_enabled);
        assert!(!v.current_licence_enforced);
        assert!(v.preserve_local_assets);
    }
    fn authorize(state: &mut FixtureParticipation, now: u64) {
        let preview = state.preview_fixture(now).unwrap();
        assert!(state.accept_fixture(&preview, now, 10));
        state.set_fixture_service_available(now, true);
    }

    #[test]
    fn default_decline_and_preview_binding() {
        assert!(Disclosure::new(0, 1, [1;32], [2;32]).is_none());
        assert!(Disclosure::new(1, 0, [1;32], [2;32]).is_none());
        assert!(Disclosure::new(1, 1, [0;32], [2;32]).is_none());
        let mut a = FixtureParticipation::new(disclosure(1));
        a.join();
        let mut b = FixtureParticipation::new(disclosure(1));
        b.join();
        assert_boundary(&mut a, 1, Phase::AwaitingPreview);
        a.set_fixture_service_available(1, true);
        assert!(a.begin_fixture_request(1).is_none());
        let first = a.preview_fixture(2).unwrap();
        let other = b.preview_fixture(2).unwrap();
        assert_eq!(first.disclosure(), disclosure(1));
        assert!(!a.accept_fixture(&other, 2, 10));
        assert!(!a.accept_fixture(&first, 2, 0));
        assert!(!a.accept_fixture(&first, 2, MAX_FIXTURE_GRANT_SECONDS + 1));
        a.decline();
        assert_boundary(&mut a, 2, Phase::Declined);
        assert!(!a.accept_fixture(&first, 2, 10));
        let new = a.preview_fixture(3).unwrap();
        assert!(!a.accept_fixture(&first, 3, 10));
        assert!(a.accept_fixture(&new, 3, 10));
        assert!(!a.accept_fixture(&new, 3, 10));
        assert_boundary(&mut a, 3, Phase::FixtureAccepted);
    }

    #[test]
    fn joining_authorizes_no_transmission_and_transmission_changes_no_local_function() {
        let mut state = FixtureParticipation::new(disclosure(1));
        assert!(!state.view(1).local_research_available);
        // Not joined: no grant is possible.
        let early = state.preview_fixture(1).unwrap();
        assert!(!state.accept_fixture(&early, 1, 10) && !state.accept_fixture_once(&early, 1, 10));

        state.join();
        state.set_fixture_service_available(1, true);
        let none = state.view(1);
        assert_eq!((none.local_research_available, none.transmission), (true, Transmission::None));
        assert!(state.begin_fixture_request(1).is_none());

        let preview = state.preview_fixture(1).unwrap();
        assert!(state.accept_fixture(&preview, 1, 10));
        let automatic = state.view(1);
        assert_eq!((automatic.local_research_available, automatic.transmission),
            (true, Transmission::Automatic));
        for _ in 0..2 {
            let request = state.begin_fixture_request(1).unwrap();
            assert!(state.finish_fixture_request(1, &request));
        }

        // Withdrawing during a send ends the send and keeps local research.
        let request = state.begin_fixture_request(1).unwrap();
        state.withdraw();
        assert!(!state.finish_fixture_request(1, &request));
        let withdrawn = state.view(1);
        assert_eq!((withdrawn.local_research_available, withdrawn.transmission),
            (true, Transmission::None));

        state.leave();
        assert!(!state.view(1).local_research_available);
        assert!(state.view(1).preserve_local_assets);
    }

    #[test]
    fn a_grant_per_contribution_covers_exactly_one() {
        let mut state = FixtureParticipation::new(disclosure(1));
        state.join();
        let preview = state.preview_fixture(1).unwrap();
        assert!(state.accept_fixture_once(&preview, 1, 10));
        state.set_fixture_service_available(1, true);
        assert_eq!(state.view(1).transmission, Transmission::PerContribution);
        // An outage does not use up the choice; the same contribution may retry.
        let lost = state.begin_fixture_request(1).unwrap();
        state.set_fixture_service_available(1, false);
        assert!(!state.finish_fixture_request(1, &lost));
        state.set_fixture_service_available(1, true);
        let request = state.begin_fixture_request(1).unwrap();
        assert!(state.finish_fixture_request(1, &request));
        assert_eq!(state.view(1).transmission, Transmission::None);
        assert!(state.begin_fixture_request(1).is_none());
        assert!(!state.accept_fixture_once(&preview, 1, 10));
    }

    #[test]
    fn outage_and_withdrawal_cancel_only_simulated_requests() {
        let mut s = FixtureParticipation::new(disclosure(1));
        s.join();
        authorize(&mut s, 10);
        let first = s.begin_fixture_request(11).unwrap();
        assert!(s.begin_fixture_request(11).is_none());
        s.set_fixture_service_available(12, false);
        assert_boundary(&mut s, 12, Phase::FixtureAccepted);
        assert!(!s.view(12).fixture_request_pending);
        assert!(s.begin_fixture_request(12).is_none());
        s.set_fixture_service_available(13, true);
        assert!(!s.view(13).fixture_request_pending);
        let next = s.begin_fixture_request(13).unwrap();
        assert!(!s.finish_fixture_request(14, &first));
        assert!(s.finish_fixture_request(14, &next));
        let pending = s.begin_fixture_request(15).unwrap();
        s.withdraw();
        assert_boundary(&mut s, 15, Phase::Withdrawn);
        assert!(!s.finish_fixture_request(16, &pending));
        assert!(s.begin_fixture_request(16).is_none());
    }

    #[test]
    fn material_change_expiry_clock_rollback_and_restart_refuse() {
        let mut s = FixtureParticipation::new(disclosure(1));
        s.join();
        authorize(&mut s, 20);
        let pending = s.begin_fixture_request(21).unwrap();
        s.replace_disclosure(Disclosure::new(1, 1, [1;32], [3;32]).unwrap());
        assert_boundary(&mut s, 21, Phase::AwaitingPreview);
        assert!(!s.finish_fixture_request(21, &pending));
        authorize(&mut s, 22);
        let pending = s.begin_fixture_request(23).unwrap();
        assert_boundary(&mut s, 32, Phase::Expired);
        assert!(!s.finish_fixture_request(32, &pending));
        authorize(&mut s, 40);
        let pending = s.begin_fixture_request(41).unwrap();
        assert_boundary(&mut s, 39, Phase::ClockInvalid);
        assert!(s.preview_fixture(39).is_none());
        assert!(!s.finish_fixture_request(41, &pending));
        assert_boundary(&mut s, 41, Phase::ClockInvalid);
        authorize(&mut s, 42);
        let pending = s.begin_fixture_request(43).unwrap();
        let mut restarted = FixtureParticipation::new(disclosure(1));
        assert_boundary(&mut restarted, 43, Phase::AwaitingPreview);
        restarted.join();
        authorize(&mut restarted, 43);
        let current = restarted.begin_fixture_request(43).unwrap();
        assert!(!restarted.finish_fixture_request(43, &pending));
        assert!(restarted.finish_fixture_request(43, &current));
    }
}
