# Cloudflare collective staging

Status: maintainer-authorized, closed development infrastructure; no operational participant collection or access enforcement. This is not a production research service. The live Worker returns a fixed HTTP 503 for every request and does not read requests, access bindings, perform inference or submit messages.

## Provisioned resources

On 2026-12-08 the Cloudflare management API confirmed the following dedicated resources, independent of other projects:

| Resource | Name | Verified configuration |
| --- | --- | --- |
| D1 | autoference-collective-dev | EU jurisdiction, replication disabled, zero application tables |
| Queue | autoference-collective-dev | EU jurisdiction, retention 3600 seconds, one producer binding and zero consumers |
| Worker | autoference-collective-dev | Version 1 deployed, workers.dev and previews disabled, no custom domains, no baryonos.org Worker routes, no schedules, no inbound service references |
| R2 | autoference-collective-dev (planned) | Not created; the available API client cannot supply the required jurisdiction header |

The deployed source is [worker.mjs](../../collective/cloudflare/worker.mjs); the [deployment contract](../../collective/cloudflare/deployment-contract.json) documents the intended settings without credentials, private account identifiers or deployment tokens. A binding is not evidence that a runtime path has been exercised. The source does not use either binding. The production/participant service is not activated.

Worker observability, logs and traces are disabled at their effective enable switches to minimize metadata and avoid costs. This is a closed staging choice, not a production observability policy. Platform-level administrative, security and transport processing is not asserted absent. EU database and queue jurisdiction does not establish that all Worker execution or network metadata remain in the EU.

## Cost boundary

No new paid subscription, account-wide billing setting, domain, DNS change, tunnel or external server is required. The account-level plan, remaining free allowances and spending policies could not be verified because the connected API lacks Billing Read scope. Do not start public traffic, data uploads, background processing, scheduled tasks or load tests until the cost boundary is independently verified. Do not change the account-wide limit without reviewing other projects. Empty resources and no invocations minimize expected marginal charges; do not claim a verified zero invoice.

See [Workers limits](https://developers.cloudflare.com/workers/platform/limits/), [D1 pricing](https://developers.cloudflare.com/d1/platform/pricing/), [Queues pricing](https://developers.cloudflare.com/queues/platform/pricing/), and [R2 bucket creation](https://developers.cloudflare.com/api/resources/r2/subresources/buckets/methods/create/). R2 needs an explicit EU jurisdiction, not merely a location hint; use Standard storage and disable public access. Verify free capacity and billing before use.

## Offline coordination fixture

The SQL in collective/cloudflare/fixtures is a disposable SQLite exercise of atomic conditional claims and exact-receipt replay with expiring leases. It operates only on synthetic fixture identifiers and never enters D1 or the empirical corpus. It is not a new experiment identity, scientific data schema, approved contribution format or complete production coordinator. Tests exercise competing local SQLite connections, expiry, completed-cell exclusion and conflicting receipt rejection. D1 concurrency and service integration require separate testing. The future shared P0 identity, eligibility, provenance and incumbent contracts remain authoritative; do not adapt local-only exploration digests into collective identifiers without privacy review. Add Durable Objects only if the reviewed coordinator needs them; do not create a second coordination authority.

## Verification and release gates

Run the offline Node and Python tests documented by the CI workflow. No CI deploy, credential, hosted load test, real participant submission or physical inference is needed. A private disabled deployment is not proof of working research API, physical safety, anonymity, operational cost, or general quality.

Production activation must satisfy [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-003](adr-003-autonomous-workload-research.md), [ADR-004](adr-004-mandatory-reciprocal-participation.md), and [CR-001](reciprocal-research-participation.md). Shared scientific schema, transactional incumbent preservation, verified local consent and transmission behavior, privacy review, provenance, contribution validation, withdrawal, transport security, signed declarative recommendations, operational backups/recovery and budget/load verification remain prerequisites. Do not attach public ingress or enable a queue consumer merely by merging this change.

## Recovery

To keep the environment inert, retain the disabled Worker version and disabled ingress. If staging resources must be removed, verify no additional versions, bindings, records, messages or dependents have been introduced; remove the dedicated Worker first, then its dedicated queue and database only after explicit deletion authorization. Never remove unrelated resources. Do not change the BaryonOS operating-system repository or existing local research behavior.
