-- Closed staging schema v1. Never use as an approved empirical schema.
-- D1 migrations are explicit; no live migration is authorized by this file.
CREATE TABLE IF NOT EXISTS staging_schema(version INTEGER PRIMARY KEY CHECK(version=1));
INSERT OR IGNORE INTO staging_schema VALUES(1);
CREATE TABLE IF NOT EXISTS staging_cells(
  cell TEXT PRIMARY KEY, context TEXT NOT NULL, descriptor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS staging_attempts(
  attempt TEXT PRIMARY KEY, cell TEXT NOT NULL REFERENCES staging_cells(cell),
  purpose TEXT NOT NULL CHECK(purpose IN ('explore','validation','drift')),
  lease_hash TEXT NOT NULL, expires INTEGER NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('leased','expired','complete','review')),
  receipt TEXT UNIQUE
);
CREATE UNIQUE INDEX IF NOT EXISTS staging_one_lease ON staging_attempts(cell) WHERE state='leased';
CREATE INDEX IF NOT EXISTS staging_attempt_lookup ON staging_attempts(cell,purpose,state);
CREATE TABLE IF NOT EXISTS staging_results(
  receipt TEXT PRIMARY KEY, attempt TEXT NOT NULL UNIQUE REFERENCES staging_attempts(attempt),
  cell TEXT NOT NULL REFERENCES staging_cells(cell),
  payload TEXT NOT NULL, outcome TEXT NOT NULL CHECK(outcome IN ('ok','rejected','failed','interrupted')),
  eligibility TEXT NOT NULL CHECK(eligibility IN ('fixture','review','repeat')),
  CHECK(json_valid(payload))
);
CREATE UNIQUE INDEX IF NOT EXISTS staging_unique_exploration ON staging_results(cell) WHERE eligibility='fixture';
CREATE TABLE IF NOT EXISTS staging_events(
  sequence INTEGER PRIMARY KEY, receipt TEXT NOT NULL REFERENCES staging_results(receipt),
  kind TEXT NOT NULL DEFAULT 'observation' CHECK(kind IN ('observation','invalidation')), UNIQUE(receipt,kind)
);
CREATE TABLE IF NOT EXISTS staging_snapshots(
  dataset TEXT PRIMARY KEY, body TEXT NOT NULL, rows INTEGER NOT NULL, holdout TEXT NOT NULL,
  created INTEGER NOT NULL, revision INTEGER NOT NULL, CHECK(json_valid(body))
);
CREATE TABLE IF NOT EXISTS staging_jobs(
  job TEXT PRIMARY KEY, dataset TEXT NOT NULL REFERENCES staging_snapshots(dataset),
  spec TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN ('pending','running','evaluated','published','rejected','failed')),
  tries INTEGER NOT NULL DEFAULT 0, retry_after INTEGER NOT NULL DEFAULT 0, lease_hash TEXT, expires INTEGER,
  publication_tries INTEGER NOT NULL DEFAULT 0, publish_after INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL, artifact TEXT, report TEXT, manifest TEXT, reason TEXT,
  UNIQUE(dataset,spec)
);
CREATE UNIQUE INDEX IF NOT EXISTS staging_one_job ON staging_jobs((1)) WHERE state IN ('pending','running','evaluated');
CREATE TABLE IF NOT EXISTS staging_models(
  manifest TEXT PRIMARY KEY, artifact TEXT NOT NULL, job TEXT NOT NULL UNIQUE REFERENCES staging_jobs(job),
  report TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN ('eligible','quarantined'))
);
CREATE TABLE IF NOT EXISTS staging_active(
  singleton INTEGER PRIMARY KEY CHECK(singleton=1),
  manifest TEXT REFERENCES staging_models(manifest), generation INTEGER NOT NULL
);
INSERT OR IGNORE INTO staging_active VALUES(1,NULL,0);
CREATE TABLE IF NOT EXISTS staging_history(
  generation INTEGER PRIMARY KEY, previous TEXT, current TEXT, reason TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS staging_control(
  singleton INTEGER PRIMARY KEY CHECK(singleton=1),
  ingestion_paused INTEGER NOT NULL CHECK(ingestion_paused IN(0,1)),
  training_paused INTEGER NOT NULL CHECK(training_paused IN(0,1)),
  publication_paused INTEGER NOT NULL CHECK(publication_paused IN(0,1))
);
INSERT OR IGNORE INTO staging_control VALUES(1,0,0,0);

-- Raw result payloads remain immutable; invalidation is separate provenance.
CREATE TABLE IF NOT EXISTS staging_invalidations(
  receipt TEXT PRIMARY KEY REFERENCES staging_results(receipt),
  reason TEXT NOT NULL CHECK(reason IN('fixture_integrity','fixture_drift','fixture_provenance'))
);
CREATE TABLE IF NOT EXISTS staging_snapshot_members(
  dataset TEXT NOT NULL REFERENCES staging_snapshots(dataset),
  receipt TEXT NOT NULL REFERENCES staging_results(receipt),
  PRIMARY KEY(dataset,receipt)
);
CREATE INDEX IF NOT EXISTS staging_snapshot_receipt ON staging_snapshot_members(receipt);
CREATE TABLE IF NOT EXISTS staging_profiles(
  profile TEXT PRIMARY KEY REFERENCES staging_results(receipt),
  context TEXT NOT NULL, cell TEXT NOT NULL REFERENCES staging_cells(cell),
  score REAL NOT NULL CHECK(score>0)
);
CREATE INDEX IF NOT EXISTS staging_profiles_context ON staging_profiles(context,score);
CREATE TABLE IF NOT EXISTS staging_best_profiles(
  context TEXT PRIMARY KEY, profile TEXT REFERENCES staging_profiles(profile)
);
CREATE TABLE IF NOT EXISTS staging_profile_history(
  event TEXT PRIMARY KEY, context TEXT NOT NULL, previous TEXT, current TEXT,
  reason TEXT NOT NULL
);

-- Free-tier hard stop (LIMITS, Ledger.spend). UTC day/month counters roll over,
-- disabled never clears automatically. Kill switch: docs/architecture/cloudflare-staging.md.
CREATE TABLE IF NOT EXISTS staging_free_tier(
  singleton INTEGER PRIMARY KEY CHECK(singleton=1), disabled INTEGER NOT NULL CHECK(disabled IN(0,1)),
  day INTEGER NOT NULL, month INTEGER NOT NULL, requests_day INTEGER NOT NULL, requests_month INTEGER NOT NULL,
  class_a_day INTEGER NOT NULL, class_a_month INTEGER NOT NULL, class_b_day INTEGER NOT NULL,
  class_b_month INTEGER NOT NULL, stored_bytes INTEGER NOT NULL
);
INSERT OR IGNORE INTO staging_free_tier VALUES(1,0,0,0,0,0,0,0,0,0,0);
