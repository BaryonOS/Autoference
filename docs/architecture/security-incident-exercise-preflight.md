# S04.2 — incident exercise preflight (offline, not accepted)

Source: `e1b38e4a9b244b4fb05b1cc1e4dc9e1f6386051e`. S04.1, S03.2, C06.3 and P02.2 remain prerequisites. This is a preparatory independent software slice, not an exercise, authorization, independent review, or evidence of live recovery.

## Implemented trust boundaries

- `native/contracts/src/collective_fixture.rs` and `native/contracts/src/collective_fixture/signature.rs`: closed synthetic wire, independently supplied public pin and local time; historical v1 authentication is not signed freshness, and an absent pin is not trust.
- `native/contracts/src/collective_empirical.rs`: structurally valid preview is a claim only, not provenance or authority.
- `tools/essential_release_evidence_fixture.py`: ephemeral fixture signing, not distribution credentials or revocation.
- `native/core/src/research_selection/incumbent.rs`: local proposal/CAS boundary; fixture recommendations must not replace qualified incumbents.
- `tests/test_security_inert_staging_contract.py`: inert declaration and cross-resource scope; no observed cloud deployment.

`native/core/tests/security_incident_boundary.rs` exercises the existing parsers against synthetic vectors, attempts relabeling, and checks historical fixture signatures with an independent fixture pin or absent pin. No new parser, credentials, network, actual data or activation. Exact-head and protected group CI required.

## Prospective exercise and required evidence

| Scenario | Expected refusal / containment | Evidence to collect with separate approval |
|---|---|---|
| Poisoned contribution or non-public origin | Quarantine disputed results, deny training/promotion until provenance and qualification revalidated; preserve known-good incumbent | Scoped audit trail, negative admission, verified restored dataset/version |
| Stale or compromised signing key | Stop affected publication/consumption; independently approved revocation and trust replacement; deny replay | Key inventory, independent pin, rotation/revocation evidence, signed recovery verification |
| Withdrawal while upload or receipt is in flight | No further authorized submission; process pending receipt under reviewed retention/deletion rules | Race tests, verified processor response, independently reviewed retention and recovery obligations |
| Outage or administrative kill switch | Stop new work and preserve local autonomy; no unsafe restart | Authorized stop and restart exercise, recovery observations and bounded failure behavior |
| Unsafe update or rollback | Verify artifact identity and provenance independently; deny stale/untrusted release; preserve last verified compatible state | Target-specific update and rollback exercise; signed evidence |
| Restore after revocation or withdrawal | Do not resurrect superseded authorization, revoked trust or deleted records from backup | Approved backup scope, recovery-point/retention policy, restoration and post-restore checks |
| Physical experiment safety event | Stop owned workload under independent safety enforcement; never actuate unrelated host state | Explicit device/workload authorization, independent safety observations and verified stop/restore |

No actual exercise performed. Approval must name scope, roles, run/artifact IDs, isolation, credentials handling, stop conditions, and independent reviewer. Unavailable evidence remains open rather than self-certified. Do not equate synthetic refusal with production rollback, legal deletion, revocation or safety acceptance.
