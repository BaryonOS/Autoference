//! W05.2 deterministic, headless software fixtures. No GPU, display, audio
//! device, media codec, file, process, real application or clock access.
//! These primitives are not yet integrated into the scenario executor.
use super::mix;

pub const MAX_PROXY_UNITS: u32 = 4096;
const MAX_PERIOD_NS: u64 = 1_000_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaProxy {
    FrameComposite,
    GameSimulation,
    AssetChunk,
    AudioBlock,
    VideoLuma,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendIntent {
    HeadlessFixture,
    NativeGraphics,
    NativeAudio,
    NativeVideoCodec,
}

impl BackendIntent {
    /// Implementation availability of this module, not hardware discovery.
    pub fn supported_by_fixture(self) -> bool {
        self == Self::HeadlessFixture
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameWindow {
    pub release_ns: u64,
    pub deadline_ns: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Completion {
    Unobserved,
    OnTime,
    MissedDeadline,
    Dropped,
    InvalidBeforeRelease,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    Unobserved,
    CompletedAt(u64),
    Dropped,
}

/// Bounded intended relative frame or audio-block schedule. The caller must
/// provide actual timing evidence; this type never reads a clock or sleeps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PacingPlan {
    count: u32,
    period_ns: u64,
    deadline_offset_ns: u64,
}

impl PacingPlan {
    pub fn new(count: u32, period_ns: u64, deadline_offset_ns: u64) -> Option<Self> {
        if count == 0 || count > MAX_PROXY_UNITS || period_ns == 0 || period_ns > MAX_PERIOD_NS
            || deadline_offset_ns == 0 || deadline_offset_ns > period_ns {
            return None;
        }
        Some(Self { count, period_ns, deadline_offset_ns })
    }

    pub fn window(self, index: u32) -> Option<FrameWindow> {
        if index >= self.count { return None; }
        let release_ns = u64::from(index).checked_mul(self.period_ns)?;
        Some(FrameWindow { release_ns, deadline_ns: release_ns.checked_add(self.deadline_offset_ns)? })
    }

    pub fn classify(self, index: u32, observation: Observation) -> Option<Completion> {
        let w = self.window(index)?;
        Some(match observation {
            Observation::Unobserved => Completion::Unobserved,
            Observation::Dropped => Completion::Dropped,
            Observation::CompletedAt(t) if t < w.release_ns => Completion::InvalidBeforeRelease,
            Observation::CompletedAt(t) if t <= w.deadline_ns => Completion::OnTime,
            Observation::CompletedAt(_) => Completion::MissedDeadline,
        })
    }
}

fn unit_seed(seed: u64, ordinal: u32) -> Option<u64> {
    (ordinal < MAX_PROXY_UNITS).then(|| mix(seed ^ u64::from(ordinal).wrapping_mul(0x9e3779b97f4a7c15)))
}
fn byte(seed: u64, index: usize) -> u8 { mix(seed.wrapping_add(index as u64)) as u8 }
fn sample(seed: u64, index: usize) -> i16 {
    (mix(seed.wrapping_add(index as u64)) as u16) as i16
}
fn weighted(bytes: &[u8]) -> u64 {
    bytes.iter().enumerate().map(|(i, b)| (i as u64 + 1) * u64::from(*b)).sum()
}
fn frame_value(s: u64, i: usize) -> u8 {
    ((u16::from(byte(s, i)) + 3 * u16::from(byte(s, i + 64)) + 2) / 4) as u8
}
fn initial(s: u64, i: usize) -> u32 { u32::from(byte(s, i)) * 4 }
fn velocity(s: u64, i: usize) -> u32 { 1 + u32::from(byte(s, i + 8) % 16) }
fn luma_value(s: u64, i: usize) -> u8 {
    let (r, g, b) = (u32::from(byte(s, i * 3)), u32::from(byte(s, i * 3 + 1)), u32::from(byte(s, i * 3 + 2)));
    ((77 * r + 150 * g + 29 * b + 128) / 256) as u8
}
fn audio_check(samples: &[i16]) -> u64 {
    samples.iter().enumerate().map(|(i, s)| {
        (i as u64 + 1) * (i64::from(*s) + 32768) as u64
    }).sum()
}

impl MediaProxy {
    /// Independent reference calculation on generated inputs. All outputs are
    /// small deterministic correctness checks, not performance or quality scores.
    pub fn expected(self, seed: u64, ordinal: u32) -> Option<u64> {
        let s = unit_seed(seed, ordinal)?;
        Some(match self {
            Self::FrameComposite => (0..64).map(|i| (i as u64 + 1) * u64::from(frame_value(s, i))).sum(),
            Self::GameSimulation => (0..8).map(|i| {
                (i as u64 + 1) * u64::from((initial(s, i) + 8 * velocity(s, i)) % 1024)
            }).sum(),
            Self::AssetChunk => (0..128).map(|i| (i as u64 + 1) * u64::from(byte(s, i))).sum(),
            Self::AudioBlock => (0..64).map(|i| {
                let v = (i32::from(sample(s, i)) * 2).clamp(-32768, 32767);
                (i as u64 + 1) * (i64::from(v) + 32768) as u64
            }).sum(),
            Self::VideoLuma => (0..64).map(|i| (i as u64 + 1) * u64::from(luma_value(s, i))).sum(),
        })
    }

    /// Execute only the bounded pure software work unit. No hardware backend,
    /// actual media playback, decoder, GPU frame or measured latency is claimed.
    pub fn fixture(self, backend: BackendIntent, seed: u64, ordinal: u32) -> Option<u64> {
        if !backend.supported_by_fixture() { return None; }
        let s = unit_seed(seed, ordinal)?;
        Some(match self {
            Self::FrameComposite => {
                let mut pixels = [0u8; 64];
                for (i, p) in pixels.iter_mut().enumerate() {
                    let a = u16::from(byte(s, i));
                    let b = u16::from(byte(s, i + 64));
                    *p = ((a + b + b + b + 2) >> 2) as u8;
                }
                weighted(&pixels)
            }
            Self::GameSimulation => {
                let mut positions = [0u32; 8];
                for (i, p) in positions.iter_mut().enumerate() { *p = initial(s, i); }
                for _ in 0..8 {
                    for (i, p) in positions.iter_mut().enumerate() { *p = (*p + velocity(s, i)) & 1023; }
                }
                positions.iter().enumerate().map(|(i,p)| (i as u64+1)*u64::from(*p)).sum()
            }
            Self::AssetChunk => {
                let mut data = [0u8; 128];
                for (i, p) in data.iter_mut().enumerate() { *p = byte(s, i); }
                let mut sum = 0u64;
                let mut ordinal = 1u64;
                for chunk in data.chunks_exact(32) {
                    for &value in chunk { sum += ordinal * u64::from(value); ordinal += 1; }
                }
                sum
            }
            Self::AudioBlock => {
                let mut audio = [0i16; 64];
                for (i, v) in audio.iter_mut().enumerate() { *v = sample(s, i).saturating_mul(2); }
                audio_check(&audio)
            }
            Self::VideoLuma => {
                let mut luma = [0u8; 64];
                for (i,p) in luma.iter_mut().enumerate() {
                    let r = u32::from(byte(s, i*3));
                    let g = u32::from(byte(s, i*3+1));
                    let b = u32::from(byte(s, i*3+2));
                    *p = ((77*r + 150*g + 29*b + 128) >> 8) as u8;
                }
                weighted(&luma)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PROXIES: [MediaProxy; 5] = [MediaProxy::FrameComposite, MediaProxy::GameSimulation,
        MediaProxy::AssetChunk, MediaProxy::AudioBlock, MediaProxy::VideoLuma];

    #[test]
    fn bounded_software_units_match_reference_for_multiple_seeds() {
        for p in PROXIES {
            for s in [0, 1, 17, u64::MAX] {
                for n in [0, 1, MAX_PROXY_UNITS - 1] {
                    assert_eq!(p.fixture(BackendIntent::HeadlessFixture, s, n), p.expected(s, n));
                    assert!(p.expected(s,n).is_some());
                }
            }
            assert_ne!(p.expected(0,0), p.expected(1,0));
            assert_ne!(p.expected(0,0), p.expected(0,1));
            assert!(p.expected(0, MAX_PROXY_UNITS).is_none());
        }
    }

    #[test]
    fn native_paths_abstain_without_faking_capability_or_media_output() {
        for p in PROXIES {
            for b in [BackendIntent::NativeGraphics, BackendIntent::NativeAudio, BackendIntent::NativeVideoCodec] {
                assert!(!b.supported_by_fixture());
                assert!(p.fixture(b, 0, 0).is_none());
            }
        }
    }

    #[test]
    fn deadlines_distinguish_missing_dropped_late_and_invalid_observations() {
        let p = PacingPlan::new(4, 16_666_667, 12_000_000).unwrap();
        let w = p.window(2).unwrap();
        assert_eq!(w.release_ns, 33_333_334);
        assert_eq!(w.deadline_ns, 45_333_334);
        assert_eq!(p.classify(2, Observation::Unobserved), Some(Completion::Unobserved));
        assert_eq!(p.classify(2, Observation::Dropped), Some(Completion::Dropped));
        assert_eq!(p.classify(2, Observation::CompletedAt(w.release_ns-1)), Some(Completion::InvalidBeforeRelease));
        assert_eq!(p.classify(2, Observation::CompletedAt(w.deadline_ns)), Some(Completion::OnTime));
        assert_eq!(p.classify(2, Observation::CompletedAt(w.deadline_ns+1)), Some(Completion::MissedDeadline));
        assert!(p.classify(4, Observation::Unobserved).is_none());
    }

    #[test]
    fn invalid_pacing_limits_refuse() {
        assert!(PacingPlan::new(0, 1, 1).is_none());
        assert!(PacingPlan::new(MAX_PROXY_UNITS+1, 1, 1).is_none());
        assert!(PacingPlan::new(1, 0, 0).is_none());
        assert!(PacingPlan::new(1, 10, 0).is_none());
        assert!(PacingPlan::new(1, 10, 11).is_none());
        assert!(PacingPlan::new(1, u64::MAX, 1).is_none());
        let p = PacingPlan::new(MAX_PROXY_UNITS, MAX_PERIOD_NS, MAX_PERIOD_NS).unwrap();
        assert_eq!(p.window(MAX_PROXY_UNITS-1).unwrap().deadline_ns, u64::from(MAX_PROXY_UNITS)*MAX_PERIOD_NS);
    }
    #[test]
    fn independently_calculated_seed_zero_reference_values() {
        let expected = [267630, 15280, 1061102, 64198931, 271691];
        for (proxy, check) in PROXIES.into_iter().zip(expected) {
            assert_eq!(proxy.expected(0, 0), Some(check));
            assert_eq!(proxy.fixture(BackendIntent::HeadlessFixture, 0, 0), Some(check));
        }
    }

}
