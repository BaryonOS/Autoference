# Orbitaal TUI foundation (first review slice)

This is the initial dependency-free, local presentation foundation, not a finished replacement for the existing dashboard. It does not start inference or change research. The owner's implementation assignment authorizes adaptation; the upstream ds-1.1 specification remains a **design proposal**, not a native acceptance record. No graphical or human visual acceptance is claimed here.

## Canonical sources

Pinned BaryonOS revision: [5d2fe7a1577c469cb2ad84aae896985fa43144c2](https://github.com/BaryonOS/BaryonOS/tree/5d2fe7a1577c469cb2ad84aae896985fa43144c2). The source JSON's dark, light and contrast theme roles are mapped directly to terminal roles in orbitaal_tui/tokens.json; neutral twins remain optional/provisional. The values were extracted from the upstream base CSS entries; the source commit/blob and mark blob identities are recorded. The high-contrast focus token is yellow; this is the canonical focus exception, not a warning/status hue. Place hues are only for labelled device/NAS/internet indicators. State labels are neutral with shape/text; an executed experiment is not a qualified result. The terminal controls font choice, cell dimensions and terminal palette approximation. No Kern surface is replicated.

The relevant upstream design records are DESIGN-SYSTEM.md (ds-1.1, including finite motion and accessibility axes), BRAND.md (original reconstruction versus refined mark), TYPOGRAPHY.md (reversible Inter selection), CONCEPTS.md (conditional Orbitaal selection and v2), NAMING-AND-IA.md, suite/WORKSPACE-REQUIREMENTS.md (D1, D2, D3, D5), and the Orbitaal v2 concept and system gallery. Neither upstream design files nor OS repository are changed. See the [brand notice](../orbitaal_tui/brand/NOTICE.md).

## Boundaries

The core has a versioned, bounded event envelope and replay projection, neutral status and explicit place semantics, optional theme/density/motion preferences, bounded text sanitation, and a determinate fraction only for a valid numerator/denominator. The event envelope is a proposed presentation API, not an already connected engine transport. Replay gaps are reported, not filled in. Raw data and scientific qualification remain engine-owned.

The records adapter opens the existing SQLite database in read-only URI mode, never calls recovery, never creates a database, uses parameterized search and fixed page sizes, caps detailed text, and applies a query time budget. SQLite may use its normal WAL shared-memory support; no database row is mutated. It does not infer resume eligibility or scientific rankings. Search includes literal SQL wildcard semantics. Truncated detail is an inspection preview, not a replacement for raw records.

The existing dashboard, CLI, watchdog, memory admission, validation scheduling and active persistent-session branch are not modified. No package/dependency configuration is changed in this slice to avoid conflicts with that branch. No network service, participant registration, external data collection or automatic installation is added.

## Verification

Run from checkout: `python -m unittest discover -s tests -p test_orbitaal_foundation.py -v`. The tests use temporary synthetic records and verify bounded replay, neutral semantics, invalid denominators, sanitization and read-only paging. They do not execute inference, prove terminal behavior or validate model quality. Separate interaction/rendering tests, logo source reconciliation, event transport, guarded execution and visual acceptance are still required before replacement of the current application.
