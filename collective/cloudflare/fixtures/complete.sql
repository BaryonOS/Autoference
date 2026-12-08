-- Idempotent receipt for the active lease; exact replay can succeed after expiry.
-- Different receipts, stale leases and unclaimed cells cannot complete the cell.
UPDATE fixture_cells SET receipt_digest = :receipt
WHERE cell_key = :cell AND lease_digest = :lease
  AND ((receipt_digest IS NULL AND expires_at > :now)
       OR receipt_digest = :receipt)
RETURNING cell_key;
