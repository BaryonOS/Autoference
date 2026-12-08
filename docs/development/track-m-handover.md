# Autoference track M — specialist handover

2026-12-08. Reconciled initial main: 84a16e7fc3a5ada14546d15ae71f579dada076e8. M01.1, M02.1 and M03.1 are accepted in the existing register. Earlier C7/C8 work (#44/#45) is merged. Main push native, software and CodeQL workflows succeeded ([native](https://github.com/BaryonOS/Autoference/actions/runs/48159075885), [software](https://github.com/BaryonOS/Autoference/actions/runs/48159075912), [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48159075784)). Existing shared Essential handover is historical; avoid rewriting it or the acceptance register. Proposed scope ADR-005/006 (#48/#49) preserves exclusive BaryonOS system adaptation.

## M04.1 ownership slice

Branch: track-m/m04-1-private-quarantine. See [quarantine boundary](../architecture/essential-model-quarantine.md). Adds Linux/macOS descriptor-relative no-follow acquisition and advisory exclusive lock retained through existing prefix/readback staging. Local environment cannot clone/compile; exact-head CI and central protected review required. No done proposal, physical test or installation claim.

Next: bind acquired handle and observed prefix to the existing AUMJ CAS journal under the same lock; implement explicit crash reconciliation and fault tests; add secure Windows counterpart, validate native app directory acquisition, and verify exact-head CI. M04.2 remains blocked on M04.1. M06.1 can proceed independently on its own branch. Keep the central guard responsible for formal acceptance and score changes.
