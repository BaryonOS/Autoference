//! W05.3 bounded generated I/O and schedule fixtures.
//! Memory-only owned scratch; no filesystem, socket, process, clock, host
//! inventory, energy/thermal observation, or admission authority.
use super::mix;
use std::net::IpAddr;

pub const BLOCK_BYTES: usize = 256;
pub const MAX_BLOCKS: u16 = 64;
pub const MAX_MESSAGES: u16 = 256;
pub const MAX_INTERVALS: u16 = 4096;
const MAX_PERIOD_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScratchPlan {
    seed: u64,
    blocks: u16,
}

impl ScratchPlan {
    pub fn new(seed: u64, blocks: u16) -> Option<Self> {
        (blocks > 0 && blocks <= MAX_BLOCKS).then_some(Self { seed, blocks })
    }

    pub fn declared_bytes(self) -> usize { usize::from(self.blocks) * BLOCK_BYTES }

    pub fn block(self, index: u16) -> Option<[u8; BLOCK_BYTES]> {
        if index >= self.blocks { return None; }
        let mut bytes = [0; BLOCK_BYTES];
        for (i, b) in bytes.iter_mut().enumerate() {
            let offset = u64::from(index) * BLOCK_BYTES as u64 + i as u64;
            *b = mix(self.seed.wrapping_add(offset)) as u8;
        }
        Some(bytes)
    }
}

/// A fixture-owned allocation, not an actual scratch-file adapter or measured
/// storage backend. No arbitrary paths or external bytes enter through its API.
pub struct MemoryScratch {
    plan: ScratchPlan,
    bytes: Option<Vec<u8>>,
    written: [bool; MAX_BLOCKS as usize],
}

impl MemoryScratch {
    pub fn new(plan: ScratchPlan) -> Self {
        Self { plan, bytes: Some(vec![0; plan.declared_bytes()]), written: [false; MAX_BLOCKS as usize] }
    }

    fn range(&self, index: u16) -> Option<std::ops::Range<usize>> {
        if index >= self.plan.blocks { return None; }
        let start = usize::from(index) * BLOCK_BYTES;
        Some(start..start + BLOCK_BYTES)
    }

    pub fn write_generated(&mut self, index: u16) -> Option<()> {
        let expected = self.plan.block(index)?;
        let range = self.range(index)?;
        self.bytes.as_mut()?.get_mut(range)?.copy_from_slice(&expected);
        self.written[usize::from(index)] = true;
        Some(())
    }

    /// Exact byte verification, not just a checksum; uninitialized/closed or
    /// invalid blocks have no result and never masquerade as zero throughput.
    pub fn verify(&self, index: u16) -> Option<bool> {
        let expected = self.plan.block(index)?;
        let range = self.range(index)?;
        if !self.written[usize::from(index)] { return None; }
        Some(self.bytes.as_ref()?.get(range)? == expected.as_slice())
    }

    pub fn allocated_bytes(&self) -> usize {
        self.bytes.as_ref().map_or(0, Vec::len)
    }

    /// Release only this fixture's allocation; invalidate further access.
    /// No secure-erasure or physical cleanup claim.
    pub fn close(&mut self) {
        self.bytes.take();
        self.written.fill(false);
    }
}

/// Declarative loopback scope. This type does not bind or connect a socket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoopbackIntent(IpAddr);

impl LoopbackIntent {
    pub fn new(addr: IpAddr) -> Option<Self> {
        addr.is_loopback().then_some(Self(addr))
    }

    pub fn address(self) -> IpAddr { self.0 }
}

/// Generated fixed-size message plan for future owned IPC/loopback adapters.
/// No actual transport, arbitrary payload, endpoint resolution or network use.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MessagePlan {
    seed: u64,
    count: u16,
}

impl MessagePlan {
    pub fn new(seed: u64, count: u16) -> Option<Self> {
        (count > 0 && count <= MAX_MESSAGES).then_some(Self { seed, count })
    }

    pub fn message(self, ordinal: u16) -> Option<[u8; BLOCK_BYTES]> {
        if ordinal >= self.count { return None; }
        let mut bytes = [0u8; BLOCK_BYTES];
        bytes[..2].copy_from_slice(&ordinal.to_le_bytes());
        for (i, b) in bytes[2..].iter_mut().enumerate() {
            *b = mix(self.seed ^ (u64::from(ordinal) << 32) ^ i as u64) as u8;
        }
        Some(bytes)
    }

    pub fn verify(self, ordinal: u16, received: &[u8]) -> Option<bool> {
        let expected = self.message(ordinal)?;
        Some(received == expected.as_slice())
    }
}

/// Finite intended activity/idle windows, not observed scheduling or load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DutyPlan {
    intervals: u16,
    period_ms: u64,
    active_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DutyWindow {
    pub start_ms: u64,
    pub active_end_ms: u64,
    pub period_end_ms: u64,
}

impl DutyPlan {
    pub fn new(intervals: u16, period_ms: u64, active_ms: u64) -> Option<Self> {
        if intervals == 0 || intervals > MAX_INTERVALS || period_ms == 0
            || period_ms > MAX_PERIOD_MS || active_ms > period_ms {
            return None;
        }
        Some(Self { intervals, period_ms, active_ms })
    }

    pub fn window(self, index: u16) -> Option<DutyWindow> {
        if index >= self.intervals { return None; }
        let start_ms = u64::from(index).checked_mul(self.period_ms)?;
        Some(DutyWindow { start_ms, active_end_ms: start_ms.checked_add(self.active_ms)?,
            period_end_ms: start_ms.checked_add(self.period_ms)? })
    }
}

/// Fixture has no H-provided measurement source. Missing telemetry is not zero
/// and must not qualify energy/power/thermal claims.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureTelemetry {
    pub energy_microjoules: Option<u64>,
    pub temperature_millicelsius: Option<i64>,
}

pub fn fixture_telemetry() -> FixtureTelemetry {
    FixtureTelemetry { energy_microjoules: None, temperature_millicelsius: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_generation_is_bounded_and_exact() {
        assert!(ScratchPlan::new(0,0).is_none());
        assert!(ScratchPlan::new(0,MAX_BLOCKS+1).is_none());
        let p = ScratchPlan::new(u64::MAX, MAX_BLOCKS).unwrap();
        assert_eq!(p.declared_bytes(), usize::from(MAX_BLOCKS)*BLOCK_BYTES);
        assert!(p.block(MAX_BLOCKS).is_none());
        assert_eq!(p.block(3), p.block(3));
        assert_ne!(p.block(3), p.block(4));
        assert_ne!(p.block(3), ScratchPlan::new(1, MAX_BLOCKS).unwrap().block(3));
        let mut s = MemoryScratch::new(p);
        assert_eq!(s.verify(0), None);
        for i in [3,0,MAX_BLOCKS-1] {
            s.write_generated(i).unwrap();
            assert_eq!(s.verify(i), Some(true));
        }
        assert!(s.write_generated(MAX_BLOCKS).is_none());
        let offset = 3*BLOCK_BYTES;
        s.bytes.as_mut().unwrap()[offset] ^= 1;
        assert_eq!(s.verify(3), Some(false));
        s.write_generated(3).unwrap();
        assert_eq!(s.verify(3), Some(true));
    }

    #[test]
    fn close_invalidates_only_owned_scratch() {
        let p = ScratchPlan::new(17, 1).unwrap();
        let mut first = MemoryScratch::new(p);
        let mut second = MemoryScratch::new(p);
        first.write_generated(0).unwrap();
        second.write_generated(0).unwrap();
        first.close();
        first.close();
        assert_eq!(first.allocated_bytes(), 0);
        assert!(first.verify(0).is_none());
        assert!(first.write_generated(0).is_none());
        assert_eq!(second.verify(0), Some(true));
    }

    #[test]
    fn loopback_only_and_message_integrity() {
        for addr in ["127.0.0.1", "::1"] {
            let parsed = addr.parse::<IpAddr>().unwrap();
            assert_eq!(LoopbackIntent::new(parsed).unwrap().address(), parsed);
        }
        for addr in ["0.0.0.0", "192.168.1.1", "8.8.8.8", "::", "2001:db8::1"] {
            assert!(LoopbackIntent::new(addr.parse().unwrap()).is_none());
        }
        assert!(MessagePlan::new(0,0).is_none());
        assert!(MessagePlan::new(0,MAX_MESSAGES+1).is_none());
        let plan = MessagePlan::new(42,MAX_MESSAGES).unwrap();
        let msg = plan.message(0).unwrap();
        assert_eq!(plan.verify(0,&msg),Some(true));
        assert_eq!(plan.verify(1,&msg),Some(false));
        assert_eq!(plan.verify(0,&msg[..BLOCK_BYTES-1]),Some(false));
        assert!(plan.verify(MAX_MESSAGES,&msg).is_none());
        let mut corrupt = msg;
        corrupt[BLOCK_BYTES-1] ^= 1;
        assert_eq!(plan.verify(0,&corrupt),Some(false));
    }

    #[test]
    fn finite_duty_windows_and_unknown_telemetry() {
        let idle = DutyPlan::new(3,100,0).unwrap();
        assert_eq!(idle.window(2).unwrap(), DutyWindow {start_ms:200,active_end_ms:200,period_end_ms:300});
        assert!(idle.window(3).is_none());
        let bg = DutyPlan::new(MAX_INTERVALS,MAX_PERIOD_MS,500).unwrap();
        let last = bg.window(MAX_INTERVALS-1).unwrap();
        assert_eq!(last.active_end_ms-last.start_ms,500);
        assert_eq!(last.period_end_ms,u64::from(MAX_INTERVALS)*MAX_PERIOD_MS);
        assert!(DutyPlan::new(1,1,2).is_none());
        assert!(DutyPlan::new(0,1,0).is_none());
        assert!(DutyPlan::new(MAX_INTERVALS+1,1,1).is_none());
        assert!(DutyPlan::new(1,u64::MAX,1).is_none());
        assert_eq!(fixture_telemetry(),FixtureTelemetry {energy_microjoules:None,temperature_millicelsius:None});
    }
}
