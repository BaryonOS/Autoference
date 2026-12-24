//! Domain-neutral, local owned-workload supervision protocol (v1).
//! The protocol itself is a pure contract. Only the Linux `launch` module
//! executes a process; nothing here grants filesystem, network or OS policy.
//! A trusted independent supervisor establishes its own monotonic deadline;
//! renderer, optimizer and workload messages cannot extend the budget.

/// Linux cgroup-v2 readback and safety policy; no actuation authority.
pub mod linux_limits;
/// Gated in-place launch of a verified runtime handle; Linux only.
#[cfg(target_os = "linux")]
pub mod launch;
/// ADR-008 owned loopback listener observation; Linux only, read-only.
#[cfg(target_os = "linux")]
pub mod owned_listener;
/// The same on Windows, by program number and moment of opening.
#[cfg(windows)]
pub mod owned_listener {
    pub use autoference_windows_fs::listener::{
        prove_listener as prove_owned_listener, Listener as OwnedLoopbackListener, ListenerError as OwnedListenerError,
    };
}
/// Held start of the checked runtime copy inside an owned job; Windows only.
#[cfg(windows)]
pub mod launch_windows;
/// The transient delegated user scope of one supervised run; Linux only.
#[cfg(target_os = "linux")]
pub mod user_scope;

use std::time::{Duration, Instant};

/// Provisional upper bound on a start frame the application's launcher role
/// accepts; the supervisor's own budget stays authoritative. Not owner-set.
pub const LAUNCHER_CEILING: Duration = Duration::from_secs(60 * 60);

pub const START_FRAME_LEN: usize = 44;
pub const STOP_FRAME_LEN: usize = 36;
/// The launcher refused before exec (EOF, short or invalid frame, key, setup).
/// Also the answer of a platform without a verified launch adapter.
pub const LAUNCH_REFUSED: i32 = 4;
/// The launcher found an inherited descriptor above 2 without close-on-exec
/// (or an unreadable descriptor table); the entry point did not sanitize it.
pub const LAUNCH_INHERITED_DESCRIPTOR: i32 = 6;
/// ADR-008: the fixed first argument that selects the application's hidden
/// launcher role. Only argv selects it; no IPC or renderer command does.
pub const LAUNCHER_ROLE: &str = "--autoference-runtime-launcher";

/// Application entry: `Some(runtime arguments)` only when `argv[1]` is exactly
/// `LAUNCHER_ROLE`. Pure, so `main` can dispatch before any initialisation.
pub fn launcher_role(argv: impl Iterator<Item = std::ffi::OsString>) -> Option<Vec<std::ffi::OsString>> {
    role(argv, LAUNCHER_ROLE)
}

/// The fixed first argument that selects the application's hidden reference
/// supervisor role, run inside a transient delegated user scope. Only argv
/// selects it; no IPC or renderer command does.
pub const SUPERVISOR_ROLE: &str = "--autoference-reference-supervisor";

/// `Some(supervisor arguments)` only when `argv[1]` is exactly `SUPERVISOR_ROLE`.
pub fn supervisor_role(argv: impl Iterator<Item = std::ffi::OsString>) -> Option<Vec<std::ffi::OsString>> {
    role(argv, SUPERVISOR_ROLE)
}

fn role(mut argv: impl Iterator<Item = std::ffi::OsString>, name: &str) -> Option<Vec<std::ffi::OsString>> {
    argv.next()?;
    if argv.next()? != name {
        return None;
    }
    Some(argv.collect())
}

const START_MAGIC: &[u8; 4] = b"AFG1";
const STOP_MAGIC: &[u8; 4] = b"STOP";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolError {
    InvalidFrame,
    InvalidBudget,
    InvalidToken,
    DeadlineOverflow,
}

/// Ephemeral local capability, provisioned by a trusted caller. This type
/// validates shape, not entropy or channel authenticity. Never log or persist it.
pub struct StopToken([u8; 32]);

impl StopToken {
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, ProtocolError> {
        if bytes == [0; 32] {
            return Err(ProtocolError::InvalidToken);
        }
        Ok(Self(bytes))
    }

    pub fn stop_frame(&self) -> [u8; STOP_FRAME_LEN] {
        let mut frame = [0; STOP_FRAME_LEN];
        frame[..4].copy_from_slice(STOP_MAGIC);
        frame[4..].copy_from_slice(&self.0);
        frame
    }
}

/// A single immutable, bounded relative budget. The maximum is supplied by
/// trusted local policy, not by an untrusted request or a remote recommendation.
pub struct GuardBudget {
    millis: u64,
    token: StopToken,
}

impl GuardBudget {
    pub fn new(millis: u64, token: StopToken, ceiling: Duration) -> Result<Self, ProtocolError> {
        let duration = Duration::from_millis(millis);
        if duration.is_zero() || duration > ceiling {
            return Err(ProtocolError::InvalidBudget);
        }
        Ok(Self { millis, token })
    }

    pub fn start_frame(&self) -> [u8; START_FRAME_LEN] {
        let mut frame = [0; START_FRAME_LEN];
        frame[..4].copy_from_slice(START_MAGIC);
        frame[4..12].copy_from_slice(&self.millis.to_be_bytes());
        frame[12..].copy_from_slice(&self.token.0);
        frame
    }

    pub fn decode(frame: &[u8], ceiling: Duration) -> Result<Self, ProtocolError> {
        if frame.len() != START_FRAME_LEN || &frame[..4] != START_MAGIC {
            return Err(ProtocolError::InvalidFrame);
        }
        let mut millis = [0; 8];
        millis.copy_from_slice(&frame[4..12]);
        let mut token = [0; 32];
        token.copy_from_slice(&frame[12..]);
        Self::new(u64::from_be_bytes(millis), StopToken::from_bytes(token)?, ceiling)
    }

    /// The receiving supervisor supplies its own monotonic clock, not a
    /// serialized wall-clock timestamp or a clock value from the controller.
    pub fn begin(self, now: Instant) -> Result<GuardSession, ProtocolError> {
        let deadline = now
            .checked_add(Duration::from_millis(self.millis))
            .ok_or(ProtocolError::DeadlineOverflow)?;
        Ok(GuardSession { deadline, token: self.token })
    }
}

/// Events from a bounded, private controller channel. Neither the wire frame
/// nor a channel disconnect authorizes any action on an unowned process.
pub enum ControllerEvent {
    Stop([u8; STOP_FRAME_LEN]),
    ControllerLost,
    ProtocolFault,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StopReason {
    Cancelled,
    ControllerLost,
    Deadline,
    ProtocolFault,
}

pub struct GuardSession {
    deadline: Instant,
    token: StopToken,
}

impl GuardSession {
    pub fn remaining(&self, now: Instant) -> Duration {
        self.deadline.saturating_duration_since(now)
    }

    /// Returns a terminal decision; the independent process owner must perform
    /// and verify cleanup. A wrong token fails closed instead of being ignored.
    pub fn stop_reason(&self, now: Instant, event: Option<ControllerEvent>) -> Option<StopReason> {
        if now >= self.deadline {
            return Some(StopReason::Deadline);
        }
        match event? {
            ControllerEvent::ControllerLost => Some(StopReason::ControllerLost),
            ControllerEvent::ProtocolFault => Some(StopReason::ProtocolFault),
            ControllerEvent::Stop(frame) => {
                if frame == self.token.stop_frame() {
                    Some(StopReason::Cancelled)
                } else {
                    Some(StopReason::ProtocolFault)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token() -> StopToken {
        StopToken::from_bytes([7; 32]).unwrap()
    }

    #[test]
    fn exact_version_and_bounded_budget() {
        let ceiling = Duration::from_secs(2);
        let frame = GuardBudget::new(1000, token(), ceiling).unwrap().start_frame();
        assert!(GuardBudget::decode(&frame, ceiling).is_ok());
        assert!(GuardBudget::decode(&frame[..43], ceiling).is_err());
        let mut wrong = frame;
        wrong[3] = b'2';
        assert!(matches!(GuardBudget::decode(&wrong, ceiling), Err(ProtocolError::InvalidFrame)));
        assert!(matches!(GuardBudget::new(0, token(), ceiling), Err(ProtocolError::InvalidBudget)));
        assert!(matches!(GuardBudget::new(2001, token(), ceiling), Err(ProtocolError::InvalidBudget)));
        assert!(matches!(StopToken::from_bytes([0; 32]), Err(ProtocolError::InvalidToken)));
    }

    #[test]
    fn immutable_deadline_and_stop_decisions() {
        let start = Instant::now();
        let limit = Duration::from_secs(1);
        let session = GuardBudget::new(1000, token(), limit).unwrap().begin(start).unwrap();
        assert_eq!(session.remaining(start), limit);
        assert_eq!(session.stop_reason(start, None), None);
        assert_eq!(session.stop_reason(start, Some(ControllerEvent::Stop(token().stop_frame()))), Some(StopReason::Cancelled));
        assert_eq!(session.stop_reason(start, Some(ControllerEvent::Stop([0; STOP_FRAME_LEN]))), Some(StopReason::ProtocolFault));
        assert_eq!(session.stop_reason(start, Some(ControllerEvent::ControllerLost)), Some(StopReason::ControllerLost));
        assert_eq!(session.stop_reason(start + limit, None), Some(StopReason::Deadline));
        assert_eq!(session.remaining(start + limit), Duration::ZERO);
    }

    #[test]
    fn only_an_exact_first_argument_selects_the_launcher_role() {
        let argv = |args: &[&str]| args.iter().map(std::ffi::OsString::from).collect::<Vec<_>>().into_iter();
        let rest = launcher_role(argv(&["app", LAUNCHER_ROLE, "--host", "127.0.0.1"])).unwrap();
        assert_eq!(rest, ["--host", "127.0.0.1"]);
        assert_eq!(launcher_role(argv(&["app", LAUNCHER_ROLE])), Some(vec![]));
        for args in [&["app"][..], &[], &["app", "--x", LAUNCHER_ROLE], &["app", "--autoference-runtime-launcher=1"]] {
            assert_eq!(launcher_role(argv(args)), None, "{args:?}");
        }
        assert_eq!(supervisor_role(argv(&["app", SUPERVISOR_ROLE, "7"])).unwrap(), ["7"]);
        // The roles never select each other.
        assert_eq!(supervisor_role(argv(&["app", LAUNCHER_ROLE])), None);
        assert_eq!(launcher_role(argv(&["app", SUPERVISOR_ROLE])), None);
    }
}
