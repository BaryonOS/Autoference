-- Atomic claim of an unused or expired, uncompleted synthetic cell.
INSERT INTO fixture_cells (cell_key, lease_digest, expires_at, receipt_digest)
SELECT :cell, :lease, :expiry, NULL
WHERE :expiry > :now AND :expiry <= :now + 3600
ON CONFLICT(cell_key) DO UPDATE SET
    lease_digest = excluded.lease_digest,
    expires_at = excluded.expires_at
WHERE fixture_cells.receipt_digest IS NULL
  AND fixture_cells.expires_at <= :now
RETURNING cell_key;
