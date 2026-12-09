# Track S — S04.1 inert staging fixture

Checkpoint: 2026-12-09, main `7beb79b97baf9007f100fccf814d5bc89291a5b3`. S01.1 and S02.1 formally done after #125; S01.2/C05.1 remain open, so full S04.1 is not eligible. Separate offline fixture allowed under WORKFLOW.md: [control review](../architecture/security-inert-staging-controls.md) and `tests/test_security_inert_staging_contract.py` enforce the current declared closed-development boundary only. No live cloud interaction, secret, config change, independent review, backup, rotation or activation. Coordinate C05.1 #143 (timed signing fixture) and P/L/F; no duplicate implementation.

Branch `security/s04-1-inert-staging-controls`: verify actual exact-head CI/review and protected queue, then merge and append evidence. #134 corrected paired-rate inventory head `cf7a6ad29c90e004eaa075bf1233acd9666c1fcb` has successful software run 48184196594; native and CodeQL were in progress at inspection. #137 draft while recovering historical failed group with preceding #134; do not re-enqueue unchanged failing group. Reconcile current states. No score/register change. Full S04.1 and independent production review remain gated.

## Protected staging integration and incident preflight

#153 merged at `37065f93c5abb76cd0b6f76ea1d714504f06f62d`; exact head `851dfd9674c2dad658b1d4c2390565d19373cd67` software/native/CodeQL runs 48184896434, 48184896480, 48184896426 successful. Protected group runs 48187670782, 48187670665, 48187670571 successful; group optuna job 147906912378 passed five inert staging tests and three privacy inventory tests. No operational acceptance.

S04.2 independent preparatory branch `security/s04-2-incident-boundary-preflight`, source `e1b38e4a9b244b4fb05b1cc1e4dc9e1f6386051e`: authored two cross-boundary Rust regressions and [incident exercise preflight](../architecture/security-incident-exercise-preflight.md). Exact-head CI and protected queue pending. S04.1/S03.2/C06.3/P02.2, authorized scoped exercise and independent review remain prerequisites. No credentials, real data, deployment, revocation or exercise. See append-only assessments.
