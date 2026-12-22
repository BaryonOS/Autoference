# Collective learning compute: GitHub development pipeline

Status: first software implementation. This is not a production training or research ingestion service.

## Responsibilities and cost boundary

Cloudflare is the intended hosted knowledge and coordination environment. GitHub Actions standard public-repository runners provide bounded software development, model training on generated fixtures, and release validation. Standard runners are documented as free for public repositories; Enterprise concurrency is documented as 500 standard jobs. Concurrency is not a guarantee of available resources, permission for excessive use, or a zero invoice for other services. Do not select paid larger runners, upload large artifacts, or run permanent operational compute on GitHub Actions. Review GitHub's applicable terms and obtain confirmation before relying on hosted runners for ongoing production-service training. No additional hosting plan has been authorized.

See [GitHub runner selection](https://docs.github.com/en/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job), [Actions limits](https://docs.github.com/en/actions/reference/limits), and [additional product terms](https://docs.github.com/en/site-policy/github-terms/github-terms-for-additional-products-and-features).

The new workflow uses one standard Ubuntu runner, a five-minute timeout, and path-filtered PR/push plus explicit manual triggers. It trains and validates automatically when the learning implementation changes, without credentials or networked training data. Its fixture model is saved only in the job's temporary workspace; it does not become a release or a permanent cloud model. The same code can run locally or on a separately approved compute host. CodeQL provides separate source/workflow analysis, not a scientific quality, privacy, or deployment gate.

## First implemented algorithm

The dependency-free kernel baseline fits a training-only normalized nearest-neighbor regressor over a bounded artificial feature space with CPU/memory/accelerator and parameter interaction terms in the fixture generator. It compares against the training median, uses disjoint generated groups for calibration and evaluation, reports abstention and error on accepted samples, and keeps unsuccessful observations separate from measured performance. The empirical residual radius and distance threshold are illustrative calibration rules, not calibrated coverage guarantees on real hardware. Fixtures are deterministic fabricated software test data, not Autoference measurements; reports must not enter the empirical corpus or establish performance improvement.

A canonical JSON snapshot includes a training digest, model and evaluation, and a content digest. Integrity checking is not signing or model authenticity. The CLI refuses to overwrite an existing checkpoint. The current model is not a production-qualified incumbent, and the fixture implementation cannot ingest arbitrary user records or train on the scientific corpus. The versioned scientific projection, compatible domain/objective protocols, evidence admissibility and persistence belong to the shared ADR-002/003 contracts, not to this fixture.

## Required production training and submission pathway

Maintainer intent is to enable automatic eligible research contributions and automatic production retraining, within a verified no-additional-cost budget and the reviewed requirements of ADR-004. This pipeline does not authorize or activate those operations. Build the following in sequence with the shared knowledge-store owners:

1. Finalize approved minimized contribution schema, scientific eligibility and provenance, transport/authentication, withdrawal and abuse controls; complete a documented legal, ethical, privacy and rights assessment and an independent security review. No persistent device identifiers or actual behavior data.
2. Connect Cloudflare ingestion to a reviewed quarantine and evidence-admission path. Publish only authorized immutable dataset snapshots to a separately approved training adapter, with bounded size, provenance and digest. Keep raw research data, secrets, and sensitive metadata out of public GitHub logs, repositories and artifacts.
3. Automatically trigger a bounded retraining candidate on a meaningful new eligible evidence snapshot, not each upload or unchanged data. Use one claim per snapshot and training configuration, cancellation/expiry, a reviewed compute-budget ceiling, and a provider-independent executor. Evaluate the latest GitHub terms and free-plan availability; use alternative compute if necessary.
4. Freeze fit, calibration and evaluation groups/protocols; compare against current qualified model and simpler baselines; preserve negative results, quantify uncertainty/negative transfer, and abstain on inadequate evidence. A failed, stale, unqualified or inferior candidate never replaces a qualified incumbent.
5. After approved independent validation, publish a versioned signed non-executable model artifact and evidence manifest through the knowledge store. Activate transactionally, retain rollback, and let the local independent supervisor retain final authority. A prediction never establishes local safety or actual improvement.

Production automation remains disabled until these conditions and the actual cost boundary are verified. No paid upgrade, Cloudflare route change, production credentials, public participant endpoint, or external research transmission is introduced here. See [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-003](adr-003-autonomous-workload-research.md), [ADR-004](adr-004-mandatory-reciprocal-participation.md), and [CR-001](reciprocal-research-participation.md).

## Verification

Run from the checkout: python3 -m collective.learning.baseline; python3 -m unittest discover -s tests -p test_collective_learning.py -v. The tests verify deterministic retraining, held-out partition isolation, fixture-only admission, abstention, and checkpoint integrity. No physical load or large model downloads are required. CodeQL covers Python and GitHub Actions in this first workflow; extend to JavaScript/TypeScript and Rust once the corresponding application branches are integrated. Repository default-setup configuration could not be inspected with the current connector; verify that it does not conflict with the advanced workflow.

## Persistent offline reference pipeline

The same pull request adds collective/learning/pipeline.py: a bounded, generated-fixture-only SQLite pipeline with canonical content-based cells (no device ID), short-lived hashed leases, transactional receipt idempotence, negative-result retention, strict fixture qualification, persistent prior model versions, retraining only for a changed dataset, and quarantine/fallback history. The SQLite schema is intentionally namespaced and the demo refuses non-fixture database names. This is a reference implementation of the control flow, not a second empirical corpus or a new production scientific identity scheme. The fixture store does not connect to Cloudflare and cannot admit actual measurements. The fixture profile method does not constitute real quality qualification.

CI runs the complete reference pipeline in a temporary database twice to exercise persistence and unchanged-snapshot suppression. An immutable model artifact and its input dataset digest are retained locally; no external publication occurs. The eventual reviewed real-data adapter and shared authoritative schema must replace the fixture protocol, not silently convert fixture observations into empirical evidence.
