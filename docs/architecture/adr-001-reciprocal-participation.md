# ADR-001: Reciprocal participation and local authority

- **Date:** 2026-12-07
- **Status:** accepted as a maintainer-directed design principle; implementation and operational access policy deferred.
- **Scope:** future collective research infrastructure. No change to Autoference 0.1.2's runtime, experimental protocol or release readiness.

## Context

A local optimization session can duplicate measurements already obtained elsewhere. Shared scientific observations may inform new experiments, but participation can introduce privacy, access, scientific-integrity and remote-control risks. The open-source local implementation must not become conditional on participation.

## Decision

Adopt the [CR-001 specification](reciprocal-research-participation.md) as the authoritative requirements record. Preserve complete free local operation, introduce a proposed voluntary Community Research Mode, and permit investigation of reciprocal access to separately hosted collective services. All contributions and suggestions remain subordinate to informed authorization and local validation. Public scientific conclusions and licence rights remain unrestricted by hosted participation terms.

Alternatives considered are mandatory collection, a paid or feature-restricted local edition, unconditional access to all hosted resources, and purely local research. The first two conflict with user autonomy and the project principle. Purely local operation remains the default; unconditional hosted access and different eligibility policies remain viable evaluation comparators, not rejected on untested efficiency or legal grounds.

## Consequences

The design creates a future research programme, not an operational service or a promise of performance improvement. Evidence, privacy, security, ethical and legal gates are required before collection or deployment. No contribution frequency, access expiry, authentication design, hosting architecture, central model or data retention period is selected. Private users cannot be penalized. Independent protected exploration and local safety authority are mandatory. Current local implementation and validation proceed without waiting for an operational hosted service. [ADR-002](adr-002-collective-adaptive-optimization.md) supersedes the deferred sequencing of the offline knowledge architecture, which is now a foundational development priority. Participation rights and operational approval gates in this decision remain unchanged.

## Verification and follow-up

Future design changes must trace back to CR-001, the [collective research register](../../research/questions/collective-learning.md) and the [prospective protocol](../../research/protocols/collective-learning-v1.md). Changes to rights, participation conditions or operational data flow require a separate reviewed decision and explicit maintainer authorization.
