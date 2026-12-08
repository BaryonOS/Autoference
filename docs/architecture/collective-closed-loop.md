# Closed collective research loop — implementation ledger

Status: repository implementation and controlled integration verification; not live Cloudflare operation or approved empirical ingestion. This slice belongs to the hosted infrastructure owner. Native PRs #22, #25 and #31 retain their local Rust/Tauri and identity scope; this fixture wire protocol does not replace the local v6 identity or define an approved collective identity.

## Actual preflight (2026-12-08)

Main inspected at 67e55abf57dbbe9cdcfbf98b5ecb2b852542ad2d. Management readback: EU D1 has zero application tables, EU Queue has one producer and zero consumers, Worker v2 is deployed at 100%, workers.dev and previews are disabled, no custom domains or schedules. The existing EU R2 binding is configured; direct jurisdictional bucket settings and actual object access remain unverified. Billing Read is absent (HTTP 403 on subscriptions). DNSSEC pending. No new cloud resources, live migration, object operations, credentials, network routes, production uploads or scheduled jobs are authorized by this change.

## Implemented closed path

| Boundary | Code | Failure behavior |
| --- | --- | --- |
| Versioned synthetic schema and normalized descriptor | collective/cloudflare/closed/contracts.mjs | Strict allowlist; fixture-only; no actual hardware, arbitrary source claims or identifiers |
| D1-compatible transactional ledger and migrations | collective/cloudflare/closed/schema.sql, ledger.mjs | Conditional claims, hashed temporary leases, expiry, idempotent receipts, separate attempts, repeat reason, negative outcome retention; results plus outbox commit atomically |
| Closed ingestion service | service.mjs | Scoped ephemeral fixture bearer credential, bounded streaming JSON, fixed paths, safe errors; no public ingress or production mode |
| Queue wake-up | ledger.flush, orchestrator.consume | Coalesced messages, durable result authority, bounded retries, lease-based recovery; no exactly-once physical execution claim |
| Automatic eligibility and training job | ledger.reconcile/claimJob | Frozen holdout and immutable digest, minimum 12 new fixture cells, one active job, four new jobs per UTC day, two execution tries, 600-second lease |
| Provider-independent training and independent logical evaluation | closed_executor.py and orchestrator.mjs | Reuse existing kernel predictor; evaluator recomputes expected model and metrics from frozen input; trainer cannot assert promotion |
| Immutable archive and publication | orchestrator.mjs | Conditional object creation, readback digest, signed manifest, transactional generation-guarded pointer, previous versions retained |
| Recommendations and complement selection | service.mjs, orchestrator.mjs, ledger.suggest | Explicit fixture-only flag and local authorization requirement, abstention outside calibration, bounded unknown-cell suggestion |
| Client state prototype | client.mjs | Explicit fixture authorization, bounded pending items, outage, expiry and withdrawal checks; preserve prior cached recommendation |

The SQL uses parameterized D1 statements and D1 batch transactions, not SQL BEGIN/COMMIT in a Worker. Reference: https://developers.cloudflare.com/d1/worker-api/d1-database/ and https://developers.cloudflare.com/queues/reference/delivery-guarantees/. The integration harness uses Node's built-in SQLite with a D1-shaped adapter, local filesystem immutable object adapter, a simulated at-least-once queue, real independent subprocesses for training/evaluation and an ephemeral Ed25519 key. It is not Miniflare or a cloud runtime test. It exercises the service's Request/Response contract without a network server. The currently deployed worker.mjs stays fail-closed and does not import this module. The local coordinator advance function is bounded; a future approved production executor can pull claimed snapshots using a separately authenticated transport, not arbitrary supplied code.

Initial decisions are conservative fixture thresholds only: 1,024 cells, 2,048 attempts, request 4 KiB, snapshot 512 KiB, artifact 256 KiB, queue batches 32, no permanent device ID, no real records. The deterministic study groups are generated fixture classes, not participant identifiers. Fixed heldout groups (8–11) prevent group reassignment. Repetition evidence is retained but excluded from the fixture training set; interrupted and failed attempts remain review outcomes. Model promotion requires improved fallback-inclusive heldout MAE versus training-median reference and incumbent, nondecreasing coverage and interval coverage, and minimum 50% interval coverage. These are intentionally illustrative software-test rules, not approved scientific thresholds. Separate evaluator execution is logical authority separation, not an independent human or external scientific assessment. The fixture signer is test-only; production key custody and attestation remain unresolved.

## Verification command

From a repository checkout with Node 22+ and Python 3.10+:

    node --test collective/cloudflare/closed/integration.test.mjs

The staging workflow additionally verifies the unchanged live-deny worker and existing SQLite claim fixtures. Standard public GitHub runner only; no external data, cloud service requests, persistent Actions artifact or model downloads.

## Next steps and external gates

Do not claim production completion from fixture tests. Replace the fixture admission contract only after shared versioned domain contracts, minimization/linkability review, provenance and anti-poisoning design, actual independent review and maintainer authorization. The current schema is deliberately staging-prefixed; a reviewed production empirical migration is still required. Required actual Cloudflare tests: verify EU R2 settings (private, Standard, jurisdiction), D1 migration and concurrency behavior, Queue consumer/durable recovery, bounded R2 read/write/recovery, separate management/executor identity, signed client verification, and exact quotas/cost controls. Current connection lacks billing:read, so remote data-plane operations remain blocked. No public endpoints, queue consumers or cron triggers may be enabled just by merging this code. Obtain GitHub confirmation that operational training is permitted under the additional product terms (https://docs.github.com/en/site-policy/github-terms/github-terms-for-additional-products-and-features); executor remains provider-independent. The ordinary CI path is software development/testing, not a production server.

Consolidated release requirements: independent legal/rights/licensing, privacy/ethics, security and scientific evidence-admission review; approved retention/deletion, withdrawal, fair participation and applicable jurisdiction decisions under ADR-004/CR-001; tested operational authentication and permission separation, protected publication signing, privacy-preserving provenance, production data contract, actual cost boundary, end-to-end remote acceptance and explicit maintainer release approval. Native client wiring and persistent offline verified cache/outbox remain to be coordinated with the native developer; the JS fixture client is a test reference only. Neither synthetic results nor fixture models are eligible for empirical or production publication.
