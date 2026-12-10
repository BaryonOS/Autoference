//! Process-local time source for the closed fixture cache.
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Recheck wall time for every fixture lookup. Wall time accounts for suspend;
/// elapsed time prevents a slow wall clock from extending a fixture lifetime.
pub struct FixtureCacheClock {
    started: Instant,
    observations: Mutex<Observations>,
}

struct Observations {
    initial_wall: Duration,
    latest_wall: Duration,
    latest_elapsed: Duration,
}

impl Observations {
    fn new(wall: Duration) -> Self {
        Self {
            initial_wall: wall,
            latest_wall: wall,
            latest_elapsed: Duration::ZERO,
        }
    }

    fn observe(&mut self, wall: Duration, elapsed: Duration) -> Option<u64> {
        if wall < self.latest_wall || elapsed < self.latest_elapsed {
            return None;
        }
        let elapsed_floor = self.initial_wall.checked_add(elapsed)?;
        self.latest_wall = wall;
        self.latest_elapsed = elapsed;
        Some(wall.max(elapsed_floor).as_secs())
    }
}

impl FixtureCacheClock {
    pub fn from_local_time() -> Option<Self> {
        let started = Instant::now();
        let wall = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            started,
            observations: Mutex::new(Observations::new(wall)),
        })
    }

    /// Refuse a backward observation until both clocks catch up. The time
    /// guard exists only for this process and stores no observations on disk.
    pub fn now(&self) -> Option<u64> {
        // Sample under the lock so concurrent queries cannot reorder readings.
        let mut observations = self.observations.lock().ok()?;
        let wall = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        observations.observe(wall, Instant::now().checked_duration_since(self.started)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_clock_that_has_advanced_further() {
        let sec = Duration::from_secs;
        let mut clock = Observations::new(sec(100));
        assert_eq!(clock.observe(sec(102), sec(4)), Some(104));
        assert_eq!(clock.observe(sec(200), sec(4)), Some(200));
        assert_eq!(clock.observe(sec(201), sec(5)), Some(201));
    }

    #[test]
    fn refuses_rollback_even_within_the_same_wall_second() {
        let ms = Duration::from_millis;
        let mut clock = Observations::new(ms(100_000));
        assert_eq!(clock.observe(ms(101_500), ms(1_500)), Some(101));
        assert_eq!(clock.observe(ms(101_499), ms(1_600)), None);
        assert_eq!(clock.observe(ms(101_000), ms(1_700)), None);
        assert_eq!(clock.observe(ms(101_500), ms(2_000)), Some(102));
        assert_eq!(clock.observe(ms(101_600), ms(1_999)), None);
        assert_eq!(clock.observe(ms(101_600), ms(2_001)), Some(102));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn signed_fixture_expires_across_a_wall_time_jump_and_refuses_rollback() {
        use crate::collective_fixture::{
            FixtureCacheMiss, FixtureCacheScope, FixtureFreshnessCheck,
        };

        let mut policy =
            include_str!("../../../tools/fixtures/essential-offline-collective-timed/policy.txt")
                .lines();
        let pin = policy.next().unwrap();
        let manifest = policy.next().unwrap();
        let request: Vec<f64> = policy
            .next()
            .unwrap()
            .split_whitespace()
            .map(|value| value.parse().unwrap())
            .collect();
        let request: [f64; 6] = request.try_into().unwrap();
        let issued = policy.next().unwrap().parse::<u64>().unwrap();
        let expires = policy.next().unwrap().parse::<u64>().unwrap();
        let sec = Duration::from_secs;
        let mut clock = Observations::new(sec(issued));
        let check = |trusted_local_now| {
            FixtureCacheScope {
            allowed_manifest: manifest,
            independently_pinned_spki: pin,
            local_request: &request,
            trusted_local_now,
        }.verify(
            include_bytes!("../../../tools/fixtures/essential-offline-collective-timed/recommendation.json"),
            include_bytes!("../../../tools/fixtures/essential-offline-collective-timed/bundle.json"),
        )
        };

        assert!(check(clock.observe(sec(issued), Duration::ZERO)).is_ok());
        // Model a suspend where wall time advances to expiry with no elapsed time.
        assert_eq!(
            check(clock.observe(sec(expires), Duration::ZERO)),
            Err(FixtureCacheMiss::Refused(FixtureFreshnessCheck::Expired))
        );
        assert_eq!(
            check(clock.observe(sec(expires - 1), sec(1))),
            Err(FixtureCacheMiss::Refused(
                FixtureFreshnessCheck::InvalidLocalTime
            ))
        );
        assert_eq!(
            check(clock.observe(sec(expires), sec(2))),
            Err(FixtureCacheMiss::Refused(FixtureFreshnessCheck::Expired))
        );
    }
}
