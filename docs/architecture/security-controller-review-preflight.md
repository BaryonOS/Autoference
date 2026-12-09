# S02.3 — general research controller review preflight

Source `0878179fa7441bb8db64939a01631b9e168068b3`. Preparatory source-bound software regression only. S01.3, W06.3, W03.2 and L02.3 remain prerequisites for full independent S02.3 review; S02.1 is done.

- `native/core/src/workload/policy_fixture.rs`: candidate control is structurally eligible for independent review only. Evidence booleans are test inputs, not authenticated grants. Permanent host policy, scheduler replacement, service management, firmware/privileged settings and security weakening refuse; temporary host settings abstain pending a reviewed adapter.
- `native/core/src/supervision.rs`: immutable bounded monotonic budget and terminal stop decision; token shape is not channel authentication; independent process owner must actually stop and verify cleanup.
- `native/core/src/workload/identity.rs`: declared scenario and metric references are not empirical observations, admission or transmission authority.

`native/core/tests/security_controller_boundary.rs` exercises both actual portable contracts with fabricated evidence, deriving remaining fixture time from the guard's immutable budget. Tests check refusal before an insufficient remaining budget and at deadline, prohibited host controls, wrong stop token, controller loss and cancellation, and absence of cleanup proof. The test intentionally composes these contracts only in the test, not a new runtime adapter. No assertion that a live process stops or that the fixture authenticates evidence.

Independent review of the eventual runner/actuator/portable consumer must inspect actual resource ownership, authenticated local authorization and stop channel, immutable safety bounds, fail-closed platform capability and absence of permanent host changes, restoration observation, user override, qualified incumbent, data minimization and attack recovery. Require target-specific residual risks, actual scoped evidence and resolved release-blocking findings. Third-party operating systems remain bounded experiment-only; no native BaryonOS acceptance. No physical test, cloud transmission, production grant or independent reviewer claimed.
