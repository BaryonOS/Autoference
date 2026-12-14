# Cloudflare collective staging

Status: maintainer-authorized, closed development infrastructure; no operational participant collection or access enforcement. This is not a production research service. The live Worker returns a fixed HTTP 503 for every request and does not read requests, access bindings, perform inference or submit messages.

## Provisioned resources

On 2026-12-08 the Cloudflare management API confirmed the following dedicated resources, independent of other projects:

| Resource | Name | Verified configuration |
| --- | --- | --- |
| D1 | autoference-collective-dev | EU jurisdiction, replication disabled, zero application tables |
| Queue | autoference-collective-dev | EU jurisdiction, retention 3600 seconds, one producer binding and zero consumers |
| Worker | autoference-collective-dev | Version 2 deployed, workers.dev and previews disabled, no custom domains, no baryonos.org Worker routes, no schedules, no inbound service references |
| R2 | autoference-collective-dev | Maintainer-created bucket; EU-jurisdiction binding RESEARCH_ARCHIVE accepted and deployed in Worker version 2; direct bucket settings not independently verified |

The deployed source is [worker.mjs](../../collective/cloudflare/worker.mjs); the [deployment contract](../../collective/cloudflare/deployment-contract.json) documents the intended settings without credentials, private account identifiers or deployment tokens. A binding is not evidence that a runtime path has been exercised. The source does not use any binding. The production/participant service is not activated.

Worker observability, logs and traces are disabled at their effective enable switches to minimize metadata and avoid costs. This is a closed staging choice, not a production observability policy. Platform-level administrative, security and transport processing is not asserted absent. EU database, queue and archive binding jurisdiction does not establish that all Worker execution or network metadata remain in the EU.

## R2 archive boundary

On 2026-12-08 the maintainer reported creating the dedicated bucket after selecting EU jurisdiction and Standard storage in the dashboard. The management API accepted the explicit EU R2 binding, deployed Worker version 2 at 100%, and returned the expected bucket name and jurisdiction on version readback. The Worker script ETag is unchanged. The earlier disabled version remains available for rollback.

On 2026-12-08 the connector could not send the R2 jurisdiction header; the default-jurisdiction GET returned 404. On 2026-12-14 a jurisdiction-scoped management API readback succeeded. The dedicated bucket reports EU jurisdiction, Standard storage and the EEUR location. Managed public access is disabled, no custom domains are configured, no CORS configuration exists, and the default lifecycle aborts incomplete multipart uploads after seven days. The contract now records `bucket_settings_verified: true`. This is configuration evidence only, not a successful object write/read or retention-policy test.

The same read-only inspection confirmed that the Worker remains bound to the dedicated D1, Queue and R2 resources with research collection disabled, workers.dev and previews disabled, no custom domain, and no Queue consumer. D1 has no application tables. The billing subscription readback returned HTTP 403 (missing Billing Read permission), so `account_billing_verified` remains false. No data was uploaded, no public endpoint or scheduled processing was activated, and no subscription was changed. The remaining billing, privacy/security review, schema, ingestion, and production authorization gates still apply.

R2 is reserved for authorized immutable model snapshots, provenance manifests and reviewed knowledge archives; it is not the primary experiment coordinator or scientific relational store. No archive object was written, read, exported or published. No S3 credentials, public bucket access, CORS rule, event notification, queue consumer, or lifecycle deletion was created by this change. The Worker still rejects all requests without inspecting input or touching bindings. Real uploads and automatic model publication remain subject to the existing review and cost gates.

## Cost boundary

No new paid subscription, account-wide billing setting, domain, DNS change, tunnel or external server is required. The account-level plan, remaining free allowances and spending policies could not be verified because the connected API lacks Billing Read scope. Do not start public traffic, data uploads, background processing, scheduled tasks or load tests until the cost boundary is independently verified. Do not change the account-wide limit without reviewing other projects. Empty resources and no invocations minimize expected marginal charges; do not claim a verified zero invoice.

See [Workers limits](https://developers.cloudflare.com/workers/platform/limits/), [D1 pricing](https://developers.cloudflare.com/d1/platform/pricing/), [Queues pricing](https://developers.cloudflare.com/queues/platform/pricing/), and [R2 bucket creation](https://developers.cloudflare.com/api/resources/r2/subresources/buckets/methods/create/). R2 needs an explicit EU jurisdiction, not merely a location hint; use Standard storage and disable public access. Verify free capacity and billing before use.

## Offline coordination fixture

The SQL in collective/cloudflare/fixtures is a disposable SQLite exercise of atomic conditional claims and exact-receipt replay with expiring leases. It operates only on synthetic fixture identifiers and never enters D1 or the empirical corpus. It is not a new experiment identity, scientific data schema, approved contribution format or complete production coordinator. Tests exercise competing local SQLite connections, expiry, completed-cell exclusion and conflicting receipt rejection. D1 concurrency and service integration require separate testing. The future shared P0 identity, eligibility, provenance and incumbent contracts remain authoritative; do not adapt local-only exploration digests into collective identifiers without privacy review. Add Durable Objects only if the reviewed coordinator needs them; do not create a second coordination authority.

## Verification and release gates

Run the offline Node and Python tests documented by the CI workflow. No CI deploy, credential, hosted load test, real participant submission or physical inference is needed. A private disabled deployment is not proof of working research API, physical safety, anonymity, operational cost, or general quality.

Production activation must satisfy [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-003](adr-003-autonomous-workload-research.md), [ADR-004](adr-004-mandatory-reciprocal-participation.md), and [CR-001](reciprocal-research-participation.md). Shared scientific schema, transactional incumbent preservation, verified local consent and transmission behavior, privacy review, provenance, contribution validation, withdrawal, transport security, signed declarative recommendations, operational backups/recovery and budget/load verification remain prerequisites. Do not attach public ingress or enable a queue consumer merely by merging this change.

## Recovery

To keep the environment inert, retain the disabled Worker version and disabled ingress. If staging resources must be removed, verify no additional versions, bindings, records, messages or dependents have been introduced; remove the dedicated Worker first, then its dedicated queue, database and archive bucket only after explicit deletion authorization. Verify archive retention and data preservation before any deletion. Never remove unrelated resources. Do not change the BaryonOS operating-system repository or existing local research behavior.
