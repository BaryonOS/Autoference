//! Bounded readiness frame contract for the R01.2 fake runtime.
//! No process, socket, network endpoint selection or admission authority.
//! A trusted future caller must provide authentic private channels and
//! ephemeral randomness; these fixture frames are not production authentication.

use std::net::{Ipv4Addr, SocketAddrV4};

pub const READY_FRAME_LEN: usize = 38;
pub const PEER_FRAME_LEN: usize = 36;
pub const MAX_FIXTURE_LOG_BYTES: u64 = 4096;

const READY_MAGIC: &[u8; 4] = b"AFR1";
const PEER_MAGIC: &[u8; 4] = b"AFP1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadinessError {
    InvalidNonce,
    InvalidFrame,
    InvalidPort,
    NonceMismatch,
    PeerMismatch,
    LogLimit,
}

/// Local ephemeral fixture challenge. Never persist or expose it in logs.
/// This is not a cryptographic peer-authentication mechanism.
pub struct ReadinessNonce([u8; 32]);

impl ReadinessNonce {
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, ReadinessError> {
        if bytes == [0; 32] {
            return Err(ReadinessError::InvalidNonce);
        }
        Ok(Self(bytes))
    }

    pub fn ready_frame(&self, port: u16) -> Result<[u8; READY_FRAME_LEN], ReadinessError> {
        if port == 0 {
            return Err(ReadinessError::InvalidPort);
        }
        let mut frame = [0; READY_FRAME_LEN];
        frame[..4].copy_from_slice(READY_MAGIC);
        frame[4..6].copy_from_slice(&port.to_be_bytes());
        frame[6..].copy_from_slice(&self.0);
        Ok(frame)
    }

    /// The frame contains no host, path, command, PID or arbitrary URL.
    /// The caller must receive it through the owned child's private pipe.
    pub fn verify_ready(&self, frame: &[u8]) -> Result<SocketAddrV4, ReadinessError> {
        if frame.len() != READY_FRAME_LEN || &frame[..4] != READY_MAGIC {
            return Err(ReadinessError::InvalidFrame);
        }
        if frame[6..] != self.0 {
            return Err(ReadinessError::NonceMismatch);
        }
        let port = u16::from_be_bytes([frame[4], frame[5]]);
        if port == 0 {
            return Err(ReadinessError::InvalidPort);
        }
        Ok(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
    }

    /// The fake server sends its proof first. The client must not disclose
    /// its nonce to an unverified endpoint or follow a redirect.
    pub fn peer_frame(&self) -> [u8; PEER_FRAME_LEN] {
        let mut frame = [0; PEER_FRAME_LEN];
        frame[..4].copy_from_slice(PEER_MAGIC);
        frame[4..].copy_from_slice(&self.0);
        frame
    }

    pub fn verify_peer(&self, frame: &[u8]) -> Result<(), ReadinessError> {
        if frame == self.peer_frame() {
            Ok(())
        } else {
            Err(ReadinessError::PeerMismatch)
        }
    }
}

/// A capped byte count only. Fixture logs are drained/discarded, never kept
/// as empirical evidence or returned to the renderer.
pub fn check_fixture_log_size(bytes: u64) -> Result<(), ReadinessError> {
    if bytes > MAX_FIXTURE_LOG_BYTES {
        Err(ReadinessError::LogLimit)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_private_frame_and_loopback_only() {
        let nonce = ReadinessNonce::from_bytes([7; 32]).unwrap();
        assert!(matches!(ReadinessNonce::from_bytes([0; 32]), Err(ReadinessError::InvalidNonce)));
        assert_eq!(nonce.ready_frame(0), Err(ReadinessError::InvalidPort));
        let frame = nonce.ready_frame(32123).unwrap();
        assert_eq!(nonce.verify_ready(&frame).unwrap(), SocketAddrV4::new(Ipv4Addr::LOCALHOST, 32123));
        assert_eq!(nonce.verify_ready(&frame[..37]), Err(ReadinessError::InvalidFrame));
        let mut wrong = frame;
        wrong[0] = b'X';
        assert_eq!(nonce.verify_ready(&wrong), Err(ReadinessError::InvalidFrame));
        wrong = frame;
        wrong[37] ^= 1;
        assert_eq!(nonce.verify_ready(&wrong), Err(ReadinessError::NonceMismatch));
        wrong = frame;
        wrong[4..6].fill(0);
        assert_eq!(nonce.verify_ready(&wrong), Err(ReadinessError::InvalidPort));
        assert_eq!(nonce.verify_peer(&nonce.peer_frame()), Ok(()));
        assert_eq!(nonce.verify_peer(&[0; PEER_FRAME_LEN]), Err(ReadinessError::PeerMismatch));
        assert_eq!(check_fixture_log_size(MAX_FIXTURE_LOG_BYTES), Ok(()));
        assert_eq!(check_fixture_log_size(MAX_FIXTURE_LOG_BYTES + 1), Err(ReadinessError::LogLimit));
    }
}
