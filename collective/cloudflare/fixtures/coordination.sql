-- Disposable SQLite fixture only; not a scientific data model or D1 migration.
-- The synthetic cell identifier is intentionally not an Autoference identity.
CREATE TABLE fixture_cells (
    cell_key TEXT PRIMARY KEY CHECK (cell_key GLOB 'fixture-*' AND length(cell_key) BETWEEN 9 AND 80),
    lease_digest TEXT NOT NULL CHECK (length(lease_digest) = 64 AND lease_digest NOT GLOB '*[^0-9a-f]*'),
    expires_at INTEGER NOT NULL CHECK (expires_at > 0),
    receipt_digest TEXT CHECK (receipt_digest IS NULL OR (length(receipt_digest) = 64 AND receipt_digest NOT GLOB '*[^0-9a-f]*'))
) STRICT;
