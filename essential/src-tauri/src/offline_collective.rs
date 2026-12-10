//! Native launch-time fixture provider and read-only Essential cache observation.
use autoference_core::collective_fixture::FixtureCacheScope;
use std::path::PathBuf;
use std::time::Instant;

pub(crate) struct OfflineCache(Option<Scope>);

struct Scope {
    path: PathBuf,
    pin: String,
    manifest: String,
    request: [f64; 6],
    clock_at_launch: u64,
    launched: Instant,
}

impl Scope {
    fn current(&self) -> FixtureCacheScope<'_> {
        FixtureCacheScope {
            allowed_manifest: &self.manifest,
            independently_pinned_spki: &self.pin,
            local_request: &self.request,
            trusted_local_now: self
                .clock_at_launch
                .checked_add(self.launched.elapsed().as_secs()),
        }
    }

    #[cfg(debug_assertions)]
    fn from_launch(directory: PathBuf) -> Option<Self> {
        use std::env::var;

        let pin = var("AUTOFERENCE_FIXTURE_CACHE_PIN").ok()?;
        let manifest = var("AUTOFERENCE_FIXTURE_CACHE_MANIFEST").ok()?;
        let request = var("AUTOFERENCE_FIXTURE_CACHE_REQUEST").ok()?;
        if pin.len() != 59 || manifest.len() != 64 || request.len() > 256 {
            return None;
        }
        let clock_at_launch = if var("AUTOFERENCE_STARTUP_PROBE").as_deref() == Ok("1") {
            var("AUTOFERENCE_FIXTURE_CACHE_CLOCK").ok()?.parse().ok()?
        } else {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs()
        };
        let scope = Self {
            path: directory.join("collective-fixture-v1.sqlite3"),
            pin,
            manifest,
            request: serde_json::from_str(&request).ok()?,
            clock_at_launch,
            launched: Instant::now(),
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
        #[cfg(debug_assertions)]
        let scope = directory.and_then(Scope::from_launch);
        #[cfg(not(debug_assertions))]
        let scope = {
            let _ = directory;
            None
        };
        Self(scope)
    }

    pub(crate) fn state(&self) -> &'static str {
        let Some(scope) = &self.0 else {
            return "unconfigured";
        };
        match autoference_storage::collective_cache::lookup(&scope.path, &scope.current()) {
            Ok(_) => "fixture_match",
            Err(_) => "local_fallback",
        }
    }
}
