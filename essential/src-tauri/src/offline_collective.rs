//! Native launch-time fixture provider and read-only Essential cache observation.
#[cfg(debug_assertions)]
use autoference_core::{
    collective_cache_clock::FixtureCacheClock, collective_fixture::FixtureCacheScope,
};
use std::path::PathBuf;
#[cfg(debug_assertions)]
use std::time::Instant;

pub(crate) struct OfflineCache {
    #[cfg(debug_assertions)]
    scope: Option<Scope>,
}

#[cfg(debug_assertions)]
struct Scope {
    path: PathBuf,
    pin: String,
    manifest: String,
    request: [f64; 6],
    clock: CacheClock,
}

#[cfg(debug_assertions)]
enum CacheClock {
    System(FixtureCacheClock),
    Probe { start: u64, launched: Instant },
}

#[cfg(debug_assertions)]
impl CacheClock {
    fn now(&self) -> Option<u64> {
        match self {
            Self::System(clock) => clock.now(),
            Self::Probe { start, launched } => {
                let elapsed = Instant::now().checked_duration_since(*launched)?;
                start.checked_add(elapsed.as_secs())
            }
        }
    }
}

#[cfg(debug_assertions)]
impl Scope {
    fn current(&self) -> FixtureCacheScope<'_> {
        FixtureCacheScope {
            allowed_manifest: &self.manifest,
            independently_pinned_spki: &self.pin,
            local_request: &self.request,
            trusted_local_now: self.clock.now(),
        }
    }

    fn from_launch(directory: PathBuf) -> Option<Self> {
        use std::env::var;

        let pin = var("AUTOFERENCE_FIXTURE_CACHE_PIN").ok()?;
        let manifest = var("AUTOFERENCE_FIXTURE_CACHE_MANIFEST").ok()?;
        let request = var("AUTOFERENCE_FIXTURE_CACHE_REQUEST").ok()?;
        if pin.len() != 59 || manifest.len() != 64 || request.len() > 256 {
            return None;
        }
        let clock = if var("AUTOFERENCE_STARTUP_PROBE").as_deref() == Ok("1") {
            CacheClock::Probe {
                start: var("AUTOFERENCE_FIXTURE_CACHE_CLOCK").ok()?.parse().ok()?,
                launched: Instant::now(),
            }
        } else {
            CacheClock::System(FixtureCacheClock::from_local_time()?)
        };
        let scope = Self {
            path: directory.join("collective-fixture-v1.sqlite3"),
            pin,
            manifest,
            request: serde_json::from_str(&request).ok()?,
            clock,
        };
        // Import a complete pair once at native startup. An invalid or partial
        // import leaves the existing slot for normal revalidation.
        if let (Ok(recommendation), Ok(bundle)) = (
            var("AUTOFERENCE_FIXTURE_CACHE_RECOMMENDATION"),
            var("AUTOFERENCE_FIXTURE_CACHE_BUNDLE"),
        ) {
            let _ = autoference_storage::collective_cache::publish(
                &scope.path,
                &scope.current(),
                recommendation.as_bytes(),
                bundle.as_bytes(),
            );
        }
        Some(scope)
    }
}

impl OfflineCache {
    pub(crate) fn from_launch(directory: Option<PathBuf>) -> Self {
        #[cfg(not(debug_assertions))]
        let _ = directory;
        Self {
            #[cfg(debug_assertions)]
            scope: directory.and_then(Scope::from_launch),
        }
    }

    pub(crate) fn state(&self) -> &'static str {
        #[cfg(debug_assertions)]
        if let Some(scope) = &self.scope {
            return match autoference_storage::collective_cache::lookup(
                &scope.path,
                &scope.current(),
            ) {
                Ok(_) => "fixture_match",
                Err(_) => "local_fallback",
            };
        }
        "unconfigured"
    }
}
