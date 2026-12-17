//! Explicit one-use loopback metadata discovery. No port scanning or runtime verification.
use super::{Inventory, Provider};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

pub mod selected_path;

/// A conservative in-memory presentation freshness bound, not an admission TTL.
const METADATA_MAX_AGE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    NotAuthorized,
    InvalidEndpoint,
}

pub(super) fn allowed_endpoint(endpoint: SocketAddr) -> bool {
    match endpoint {
        SocketAddr::V4(address) => *address.ip() == Ipv4Addr::LOCALHOST && address.port() != 0,
        SocketAddr::V6(address) => *address.ip() == Ipv6Addr::LOCALHOST && address.port() != 0
            && address.scope_id() == 0 && address.flowinfo() == 0,
    }
}

/// The trusted native caller must obtain a fresh affirmative decision for the
/// exact provider and endpoint. This is not a renderer-controlled URL parser.
pub struct AuthorizedLoopbackInspection {
    provider: Provider,
    endpoint: SocketAddr,
}

impl AuthorizedLoopbackInspection {
    pub fn from_selection(
        affirmative: bool,
        provider: Provider,
        endpoint: SocketAddr,
    ) -> Result<Self, SelectionError> {
        if !affirmative {
            return Err(SelectionError::NotAuthorized);
        }
        if !allowed_endpoint(endpoint) {
            return Err(SelectionError::InvalidEndpoint);
        }
        Ok(Self { provider, endpoint })
    }

    /// Consumes the approval. Uses the same bounded, no-proxy/no-redirect
    /// metadata-only transport as default discovery. Never retries or scans ports.
    pub fn inspect(self) -> MetadataObservation {
        let started_at = Instant::now();
        #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
        let inventory = super::desktop::inspect_custom(self.provider, self.endpoint);
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        let inventory = {
            let _ = self.endpoint;
            Inventory::unavailable(self.provider, "unsupported")
        };
        MetadataObservation { started_at, inventory }
    }
}

/// A fresh response may still be a proxy, stale provider metadata, or a
/// failed request. It never establishes installation, execution locality,
/// identity, compatibility, manageability or permission to start inference.
pub struct MetadataObservation {
    started_at: Instant,
    inventory: Inventory,
}

impl MetadataObservation {
    /// Returns only current presentation hints. The caller must replace the
    /// preceding observation on a new inspection, including on failure.
    /// No persistent cache, background polling or fallback to stale success.
    pub fn current(&self) -> Option<&Inventory> {
        self.current_at(Instant::now())
    }

    fn current_at(&self, now: Instant) -> Option<&Inventory> {
        let age = now.checked_duration_since(self.started_at)?;
        (age < METADATA_MAX_AGE).then_some(&self.inventory)
    }
}

// Shared private refresh state for metadata and tree observations. Separate
// public ticket types keep selection kinds distinct. This is native
// presentation state, not authorization or a stable identifier.
struct RefreshSlot<T> {
    observation: Option<T>,
    pending: Option<std::sync::Arc<()>>,
}

impl<T> Default for RefreshSlot<T> {
    fn default() -> Self { Self { observation: None, pending: None } }
}

impl<T> RefreshSlot<T> {
    fn begin(&mut self) -> std::sync::Arc<()> {
        self.invalidate();
        let identity = std::sync::Arc::new(());
        self.pending = Some(identity.clone());
        identity
    }

    fn finish(&mut self, ticket: std::sync::Arc<()>, observation: Option<T>) -> bool {
        if !self.pending.as_ref().is_some_and(|p| std::sync::Arc::ptr_eq(p, &ticket)) {
            return false;
        }
        self.pending = None;
        self.observation = observation;
        true
    }

    fn invalidate(&mut self) {
        self.pending = None;
        self.observation = None;
    }
}

/// A one-use process-local ticket for a particular metadata refresh.
/// It carries no endpoint authorization and is not serializable.
#[must_use]
pub struct MetadataRefreshTicket(std::sync::Arc<()>);

/// A single in-memory observation slot. Begin clears old data before a
/// blocking worker is dispatched; only its own current ticket can publish.
#[derive(Default)]
pub struct MetadataSlot {
    refresh: RefreshSlot<MetadataObservation>,
}

impl MetadataSlot {
    /// Synchronous convenience only; asynchronous callers use begin/finish.
    pub fn refresh(&mut self, selection: AuthorizedLoopbackInspection) {
        let ticket = self.begin_refresh();
        self.finish_refresh(ticket, selection.inspect());
    }

    pub fn begin_refresh(&mut self) -> MetadataRefreshTicket {
        MetadataRefreshTicket(self.refresh.begin())
    }

    /// Reject foreign, superseded or cancelled completions. Preserve the
    /// request's original observation time, including failed responses.
    pub fn finish_refresh(&mut self, ticket: MetadataRefreshTicket,
        observation: MetadataObservation) -> bool {
        self.refresh.finish(ticket.0, Some(observation))
    }

    pub fn current(&self) -> Option<&Inventory> {
        self.refresh.observation.as_ref()?.current()
    }

    pub fn invalidate(&mut self) { self.refresh.invalidate(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_loopback_and_affirmative_selection_are_required() {
        let provider = Provider::OpenAiCompatible;
        let endpoint = "127.0.0.1:49152".parse().unwrap();
        assert!(matches!(AuthorizedLoopbackInspection::from_selection(false, provider, endpoint),
            Err(SelectionError::NotAuthorized)));
        for bad in ["127.0.0.2:49152", "192.0.2.1:49152", "0.0.0.0:49152",
            "127.0.0.1:0", "[::]:49152", "[::ffff:127.0.0.1]:49152"] {
            assert!(matches!(AuthorizedLoopbackInspection::from_selection(true, provider, bad.parse().unwrap()),
                Err(SelectionError::InvalidEndpoint)));
        }
        assert!(AuthorizedLoopbackInspection::from_selection(true, provider, endpoint).is_ok());
        assert!(AuthorizedLoopbackInspection::from_selection(true, provider, "[::1]:49152".parse().unwrap()).is_ok());
    }

    #[test]
    fn freshness_expires_and_new_failure_is_not_old_success() {
        let start = Instant::now();
        let data = json!({"object":"list","data":[{"object":"model","id":"fixture"}]});
        let first = MetadataObservation {
            started_at: start,
            inventory: super::super::parse_openai_compatible(&data).unwrap(),
        };
        assert_eq!(first.current_at(start).unwrap().models.len(), 1);
        assert!(first.current_at(start + METADATA_MAX_AGE).is_none());
        let next = MetadataObservation {
            started_at: start + Duration::from_secs(1),
            inventory: Inventory::unavailable(Provider::OpenAiCompatible, "unavailable"),
        };
        let mut slot = MetadataSlot { refresh: RefreshSlot { observation: Some(first), pending: None } };
        assert!(slot.refresh.observation.as_ref().unwrap().current_at(start + Duration::from_secs(1)).is_some());
        slot.refresh.observation = Some(next);
        let observed = slot.refresh.observation.as_ref().unwrap().current_at(start + Duration::from_secs(1)).unwrap();
        assert_eq!(observed.state, "unavailable");
        assert!(observed.models.is_empty());
        slot.invalidate();
        assert!(slot.current().is_none());
    }

    fn fixture_observation(started_at: Instant) -> MetadataObservation {
        MetadataObservation {
            started_at,
            inventory: Inventory::unavailable(Provider::OpenAiCompatible, "unavailable"),
        }
    }

    #[test]
    fn refresh_order_rejects_superseded_and_foreign_results() {
        let now = Instant::now();
        let mut a = MetadataSlot::default();
        let mut b = MetadataSlot::default();
        let old = a.begin_refresh();
        let current = a.begin_refresh();
        let foreign = b.begin_refresh();
        assert!(!a.finish_refresh(old, fixture_observation(now)));
        assert!(!a.finish_refresh(foreign, fixture_observation(now)));
        assert!(a.refresh.observation.is_none());
        assert!(a.finish_refresh(current, fixture_observation(now)));
        assert!(a.refresh.observation.is_some());
        assert!(b.refresh.observation.is_none());
    }

    #[test]
    fn refresh_clears_previous_result_and_cancelled_completion_cannot_restore_it() {
        let now = Instant::now();
        let mut slot = MetadataSlot::default();
        let first = slot.begin_refresh();
        assert!(slot.finish_refresh(first, fixture_observation(now)));
        let next = slot.begin_refresh();
        assert!(slot.refresh.observation.is_none());
        slot.invalidate();
        assert!(!slot.finish_refresh(next, fixture_observation(now)));
        assert!(slot.refresh.observation.is_none());
    }

    #[test]
    fn refresh_completion_preserves_original_timestamp() {
        let now = Instant::now();
        let mut slot = MetadataSlot::default();
        let ticket = slot.begin_refresh();
        assert!(slot.finish_refresh(ticket, fixture_observation(now)));
        let stored = slot.refresh.observation.as_ref().unwrap();
        assert_eq!(stored.started_at, now);
        assert!(stored.current_at(now + METADATA_MAX_AGE).is_none());
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    fn fake_response(status: &str, extra_headers: &str, body: &str) -> (SocketAddr, std::thread::JoinHandle<()>) {
        use std::{io::{Read, Write, ErrorKind}, net::TcpListener, thread};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let response = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        let worker = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(4);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline =>
                        thread::sleep(Duration::from_millis(5)),
                    Err(error) => panic!("fixture accept failed: {error}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            socket.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut request = Vec::new();
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                assert!(request.len() < 4096);
                let mut chunk = [0; 512];
                let count = socket.read(&mut chunk).unwrap();
                assert!(count > 0);
                request.extend_from_slice(&chunk[..count]);
            }
            assert!(request.starts_with(b"GET /v1/models "));
            socket.write_all(response.as_bytes()).unwrap();
        });
        (address, worker)
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn approved_custom_port_uses_fixed_metadata_path_without_locality_claim() {
        let (endpoint, worker) = fake_response("200 OK", "",
            r#"{"object":"list","data":[{"object":"model","id":"fixture","endpoint":"https://example.invalid","private_path":"/private/path"}]}"#);
        let observation = AuthorizedLoopbackInspection::from_selection(true, Provider::OpenAiCompatible, endpoint)
            .unwrap().inspect();
        worker.join().unwrap();
        let inventory = observation.current().unwrap();
        assert_eq!(inventory.state, "metadata_responded");
        assert_eq!(inventory.models.len(), 1);
        let value = inventory.to_json();
        assert_eq!(value["manageability"], "not_verified");
        assert_eq!(value["models"][0]["compatibility"], "not_verified");
        assert!(!value.to_string().contains("example.invalid"));
        assert!(!value.to_string().contains("/private/path"));
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn redirects_and_malformed_custom_responses_never_become_inventory() {
        for (status, headers, body, expected) in [
            ("302 Found", "Location: https://example.invalid/\r\n", "", "unavailable"),
            ("200 OK", "", r#"{"object":"unexpected","data":[]}"#, "invalid_response"),
        ] {
            let (endpoint, worker) = fake_response(status, headers, body);
            let observation = AuthorizedLoopbackInspection::from_selection(true, Provider::OpenAiCompatible, endpoint)
                .unwrap().inspect();
            worker.join().unwrap();
            let inventory = observation.current().unwrap();
            assert_eq!(inventory.state, expected);
            assert!(inventory.models.is_empty());
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn missing_custom_responses_never_become_inventory() {
        use std::{io::Read, net::TcpListener, thread};
        let inspect = |endpoint| AuthorizedLoopbackInspection::from_selection(true, Provider::OpenAiCompatible, endpoint)
            .unwrap().inspect();
        // Nothing listening on the approved port.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let observation = inspect(closed);
        assert_eq!(observation.current().unwrap().state, "unavailable");
        assert!(observation.current().unwrap().models.is_empty());
        // The peer reads the request and closes without any response.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let silent = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let _ = socket.read(&mut [0; 2048]);
        });
        let observation = inspect(silent);
        worker.join().unwrap();
        assert_eq!(observation.current().unwrap().state, "unavailable");
        assert!(observation.current().unwrap().models.is_empty());
        // A missing metadata route or an empty body.
        for (status, expected) in [("404 Not Found", "unavailable"), ("200 OK", "invalid_response")] {
            let (endpoint, worker) = fake_response(status, "", "");
            let observation = inspect(endpoint);
            worker.join().unwrap();
            assert_eq!(observation.current().unwrap().state, expected);
            assert!(observation.current().unwrap().models.is_empty());
        }
    }
}
