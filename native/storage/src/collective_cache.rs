//! One app-owned slot for verified synthetic pairs, separate from the engine database.
use autoference_core::collective_fixture::{
    CachedFixtureAdvice, FixtureCacheMiss, FixtureCacheScope, MAX_FIXTURE_PAIR_BYTES,
};
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant};

const APPLICATION_ID: i64 = 0x41464346;
const VERSION: i64 = 1;
const MAX_DB_BYTES: i64 = 3 * 1024 * 1024;

fn open(path: &Path, flags: OpenFlags) -> rusqlite::Result<Connection> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() <= MAX_DB_BYTES as u64 => {}
        Err(error)
            if error.kind() == ErrorKind::NotFound
                && flags.contains(OpenFlags::SQLITE_OPEN_CREATE) => {}
        _ => return Err(rusqlite::Error::InvalidQuery),
    }
    let mut connection =
        Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    connection.busy_timeout(Duration::from_millis(250))?;
    connection.execute_batch("PRAGMA trusted_schema=OFF;")?;
    let deadline = Instant::now() + Duration::from_millis(350);
    connection.progress_handler(1000, Some(move || Instant::now() >= deadline))?;
    Ok(connection)
}

fn identity(connection: &Connection) -> rusqlite::Result<(i64, i64)> {
    Ok((
        connection.pragma_query_value(None, "application_id", |row| row.get(0))?,
        connection.pragma_query_value(None, "user_version", |row| row.get(0))?,
    ))
}

/// Persist an entire verified pair atomically. Refusals leave any prior slot intact.
pub fn publish(
    path: &Path,
    scope: &FixtureCacheScope<'_>,
    recommendation: &[u8],
    bundle: &[u8],
) -> Result<(), FixtureCacheMiss> {
    scope.verify(recommendation, bundle)?;
    let parent = path.parent().ok_or(FixtureCacheMiss::Unavailable)?;
    std::fs::create_dir_all(parent).map_err(|_| FixtureCacheMiss::Unavailable)?;
    let result = (|| {
        let mut connection = open(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        connection.execute_batch("PRAGMA synchronous=FULL;")?;
        let page_size: i64 = connection.pragma_query_value(None, "page_size", |r| r.get(0))?;
        let page_limit = MAX_DB_BYTES
            .checked_div(page_size)
            .ok_or(rusqlite::Error::InvalidQuery)?;
        connection.pragma_update(None, "max_page_count", page_limit)?;
        let actual_limit: i64 =
            connection.pragma_query_value(None, "max_page_count", |r| r.get(0))?;
        if actual_limit > page_limit {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match identity(&tx)? {
            (0, 0) => {
                let objects: i64 =
                    tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
                if objects != 0 {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                let (max_recommendation, max_bundle) = MAX_FIXTURE_PAIR_BYTES;
                tx.execute_batch(&format!(
                    "CREATE TABLE fixture_pair(
                        singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                        recommendation BLOB NOT NULL CHECK(length(recommendation) BETWEEN 1 AND {max_recommendation}),
                        bundle BLOB NOT NULL CHECK(length(bundle) BETWEEN 1 AND {max_bundle})
                    ) STRICT;
                    PRAGMA application_id={APPLICATION_ID}; PRAGMA user_version={VERSION};"
                ))?;
            }
            (APPLICATION_ID, VERSION) => {}
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        tx.execute(
            "INSERT INTO fixture_pair VALUES (1,?1,?2)
             ON CONFLICT(singleton) DO UPDATE SET recommendation=excluded.recommendation,bundle=excluded.bundle",
            params![recommendation, bundle],
        )?;
        tx.commit()
    })();
    result.map_err(|_| FixtureCacheMiss::Unavailable)
}

/// Read and reverify the selected pair. No cache miss creates or repairs a database.
pub fn lookup(
    path: &Path,
    scope: &FixtureCacheScope<'_>,
) -> Result<CachedFixtureAdvice, FixtureCacheMiss> {
    let pair = (|| {
        let connection = open(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.execute_batch("PRAGMA query_only=ON;")?;
        if identity(&connection)? != (APPLICATION_ID, VERSION) {
            return Err(rusqlite::Error::InvalidQuery);
        }
        connection.query_row(
            "SELECT recommendation,bundle FROM fixture_pair WHERE singleton=1
             AND typeof(recommendation)='blob' AND length(recommendation) BETWEEN 1 AND ?1
             AND typeof(bundle)='blob' AND length(bundle) BETWEEN 1 AND ?2",
            params![
                MAX_FIXTURE_PAIR_BYTES.0 as i64,
                MAX_FIXTURE_PAIR_BYTES.1 as i64
            ],
            |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?)),
        )
    })()
    .map_err(|_| FixtureCacheMiss::Unavailable)?;
    scope.verify(&pair.0, &pair.1)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use autoference_core::collective_fixture::FixtureFreshnessCheck;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn collective_cache_retains_verified_pair_and_rechecks_after_reopen() {
        let mut policy =
            include_str!("../../../tools/fixtures/essential-offline-collective-timed/policy.txt")
                .lines();
        let pin = policy.next().unwrap();
        let manifest = policy.next().unwrap();
        let request: [f64; 6] = policy
            .next()
            .unwrap()
            .split_whitespace()
            .map(|part| part.parse().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let issued_at = policy.next().unwrap().parse().unwrap();
        let expires_at = policy.next().unwrap().parse().unwrap();
        let scope = FixtureCacheScope {
            allowed_manifest: manifest,
            independently_pinned_spki: pin,
            local_request: &request,
            trusted_local_now: Some(issued_at),
        };
        let recommendation = include_bytes!(
            "../../../tools/fixtures/essential-offline-collective-timed/recommendation.json"
        );
        let bundle = include_bytes!(
            "../../../tools/fixtures/essential-offline-collective-timed/bundle.json"
        );
        let dir = std::env::temp_dir().join(format!(
            "autoference-fixture-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        let path = dir.join("collective-fixture-v1.sqlite3");
        assert_eq!(lookup(&path, &scope), Err(FixtureCacheMiss::Unavailable));
        assert!(!dir.exists());
        assert_eq!(
            publish(&path, &scope, recommendation, b"{}"),
            Err(FixtureCacheMiss::Refused(
                FixtureFreshnessCheck::MalformedBundle
            ))
        );
        assert!(!dir.exists());

        publish(&path, &scope, recommendation, bundle).unwrap();
        let expected = scope.verify(recommendation, bundle).unwrap();
        assert_eq!(lookup(&path, &scope).unwrap(), expected);

        let prior = std::fs::read(&path).unwrap();
        assert_eq!(
            publish(&path, &scope, recommendation, b"{}"),
            Err(FixtureCacheMiss::Refused(
                FixtureFreshnessCheck::MalformedBundle
            ))
        );
        assert_eq!(std::fs::read(&path).unwrap(), prior);
        {
            let mut connection = Connection::open(&path).unwrap();
            let unpublished = connection.transaction().unwrap();
            unpublished.execute("DELETE FROM fixture_pair", []).unwrap();
        }
        assert_eq!(lookup(&path, &scope).unwrap(), expected);

        let expired = FixtureCacheScope {
            trusted_local_now: Some(expires_at),
            ..scope
        };
        assert_eq!(
            lookup(&path, &expired),
            Err(FixtureCacheMiss::Refused(FixtureFreshnessCheck::Expired))
        );

        let changed_manifest = FixtureCacheScope {
            allowed_manifest: &"0".repeat(64),
            ..scope
        };
        assert_eq!(
            lookup(&path, &changed_manifest),
            Err(FixtureCacheMiss::ManifestChanged)
        );

        let foreign = dir.join("unrelated.sqlite3");
        {
            let connection = Connection::open(&foreign).unwrap();
            connection
                .execute_batch("CREATE TABLE unrelated(id INTEGER PRIMARY KEY);")
                .unwrap();
        }
        let prior = std::fs::read(&foreign).unwrap();
        assert_eq!(
            publish(&foreign, &scope, recommendation, bundle),
            Err(FixtureCacheMiss::Unavailable)
        );
        assert_eq!(std::fs::read(&foreign).unwrap(), prior);

        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute("UPDATE fixture_pair SET bundle=x'7B7D'", [])
                .unwrap();
        }
        assert_eq!(
            lookup(&path, &scope),
            Err(FixtureCacheMiss::Refused(
                FixtureFreshnessCheck::MalformedBundle
            ))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
