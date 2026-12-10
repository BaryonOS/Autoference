# Track L — participation lifecycle handover

2026-12-08. L03.1 offline fixture state/UX contract slice. Inspected main `43e852012086111142ce19077af146b99c81d9e3`. Prerequisite S01.1 threat/data inventory is merged through PR #61 at `292d9323d0ea5fc4c71fef1196e90fc3576fbe5e`, with successful merge-group software/native/CodeQL; its fixed-register task remains open and independent review is not claimed. Source inventory B1/B5/T06/T07, ADR-004 and CR-001 justify only the offline simulation, not operational authority.

- Source: `native/core/src/participation.rs` and one additive module declaration in `native/core/src/lib.rs`. Coordination posted to U #62, S #66 and F #72. No change to existing UI, storage, lockfiles, workflows, legal terms or network.
- Explicit version/digest-bound preview; process-local tickets; decline, withdrawal, expiry, version change, outage, in-flight refusal and clock rollback; restart defaults to refusal. The fixture state cannot mutate an incumbent/model/user asset, enforce a licence or authorize compute or actual research transmission. The fixture TTL is a software-test bound, not a product entitlement or policy. Actual notice and exact payload rendering, durable reviewed authorization and real send cancellation belong to U/L02/L03.2/S review.
- Rust tests added; not locally executed (no Rust toolchain). Obtain fresh exact-head CI and protected integration evidence, inspect review threads and enqueue only the completed fixture slice. No independent review, physical, live, or formal score claim. L03.1 remains in progress.
- Separate active L01.1 handover: `docs/development/track-l-handover.md`, #57 merged; #68 duplicate-key follow-up remains separately owned. Do not mix PR scopes or edit the shared register.

## CI and integration reconciliation

Prior exact head `f0c1a1bc5f3762752c8693d1c5f8e00a2d8b56de` passed software/research run 48168299029, CodeQL 48168299280 and three-platform native run 48168299092, including all three participation tests (Linux job 147839070136). ECC: two pass/two neutral; no unresolved review threads. PR #74 marked ready; auto-merge enabled but concurrent core module declarations conflicted, no queue admission. This branch merge preserves all current main declarations at `831197d67241f50861c7d882ad94b1e5f210b2f2` and adds only `pub mod participation;` plus the original L-owned files. Fresh exact-head checks required. No independent review or formal task acceptance.

## Protected integration and actual incumbent preservation test

PR #74 merged at `afa831ae303197f7a1a59ee550183c086f6defba`, verified as an ancestor of main. Exact head `ca68df6bc196e0f7f535439cf5cd9c6c57a92772` passed software 48169918590, native 48169917823 and CodeQL 48169917813. GitHub recorded actual queue admission 2026-12-08 21:55:48Z, merge 21:59:21Z. Merge-group software 48170743842 and native 48170743849 passed; CodeQL 48170743840 failed in Rust SARIF upload after the ephemeral queue ref had been removed (job 147847714634, extraction completed with zero extraction errors). Post-merge push native 48171325747 and software 48171325430 passed; CodeQL 48171325442 was cancelled. Do not present the entire merge group or post-merge CodeQL as green. No independent review or formal task acceptance.

Follow-up from main `1839889538b8186f509bb68b6f8336192849241c`: a standalone integration test in `native/storage/tests/participation_preserves_incumbent.rs` reuses the existing engine-generated disposable SQLite fixture and existing CI filter. It asserts the same stored incumbent inventory and byte-for-byte unchanged database through decline, interrupted request/outage, expiry, withdrawal and restart. No storage implementation, schema, production DB, UI, transport or workflow changes; coordination posted on #55. New test authored, not locally executed. Fresh exact-head CI must run the ignored engine-fixture test, then review and protected integration. L03.1 remains a software-only slice pending separate evidence-based reconciliation; no legal or operational approval.

## Review correction — read-only lifecycle adapter

Initial #116 head `85b0e306209d956260ba7559395204d0ef21d9ef` passed the actual engine-generated incumbent preservation test (native run 48175976848, Linux job 147865966568) and software 48175977189. Graphify P3 finding (discussion 4848683455) correctly noted that the test only read storage independently of core transitions. Reverted PR to draft; implement a narrow storage-backed fixture lifecycle boundary, `native/storage/src/participation.rs`, composing existing core state and existing bounded read-only inspect(), with typed refusal/outage/disclosure/clock events and unconditionally available local inventory projection. Regression now uses this actual adapter and compares the same engine-generated database bytes after each event. No storage writes, schema, transport, IPC, operational consent or eligibility logic; no application wiring claim. O coordination posted on #55. New tests require fresh exact-head CI and genuine review resolution; the earlier passing test is not evidence for the corrected adapter. Current base main `283f30f02f48a02efa7d349a6dbe2594d497650f` preserved; no competing edits. No task/score acceptance.

## Protected integration of the storage-backed lifecycle boundary

PR #116 final head `57166042ae239469c02c8984b7d35193ffb65976` passed [software](https://github.com/BaryonOS/Autoference/actions/runs/48177134002), [native](https://github.com/BaryonOS/Autoference/actions/runs/48177133911) and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48177134121). Actual engine-generated SQLite fixture regression `reads_engine_contract_without_mutation_after_fixture_participation` executed successfully (Linux job 147870042341, not merely the ignored default test). The corrected adapter applies fixture lifecycle events and returns the existing read-only incumbent inventory; test verifies phase, inventory and unchanged database bytes. Graphify 5/5, earlier P3 corrected and resolved; ECC two pass/two neutral; no independent security/legal approval claimed.

GitHub recorded actual protected admission 2026-12-08 22:39:29Z, merged at `12b7ee792da595710b0d462e161a39d43965e53d`. All exact merge-group workflows passed: [software](https://github.com/BaryonOS/Autoference/actions/runs/48179362656), [native](https://github.com/BaryonOS/Autoference/actions/runs/48179362337), [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48179362368). Main ancestry verified at `f6f4024dc214ba50c8594b564cbe13417bf23051`. This provides fresh successful integrated software evidence after the earlier #74 queue-ref SARIF upload failure; retain that historical negative result. Do not equate read-only fixture preservation with actual legal consent, production authorization or integration of a live application UI. S01.1 register reconciliation is independently owned in #125 and was not yet merged at inspection; leave shared register unchanged. L03.1 software evidence is ready for separate prerequisite/acceptance reconciliation after #125. L03.2 remains blocked on C05.1, L02.1, S03.2 and L03.1 acceptance. Other L work: #126 agreed signed fixture validity, actual timed C-owned publication pending. No new operational authority or score change.

## Task-only acceptance proposal

2026-12-09. Current main `6a6085dac59801318250c9a41ba43b7d08834bd5` contains #74, #116 and #136; #116 and #136 verified as ancestors, S01.1 is done in the fixed register following #125. Re-read native core/storage and engine fixture test. Protected #116 native run 48179362337 job 147877852848 log confirms all three lifecycle tests, and the separately invoked engine-generated SQLite test actually passed after initial ignored default invocation. #136 was integrated at `4b54eb7b0985b842f27296825b3760cb9e738ea0` after regenerated green group; the prior shared inventory failure is preserved in #142 history. This separate task reconciliation proposes L03.1 done only, based on the stated software acceptance clauses; all L gates and score remain unchanged. Actual consent rendering, operational transport and legal approval remain out of scope. L03.2 still requires L02.1, S03.2 and C05.1; no production activation. No competing shared register PR was found at pre-creation inspection.

## 2026-12-10 — L02.2 Essential offline outbox

Track L, branch `codex/l02-2-essential-offline-outbox`, base
`ecb73f3813e30cca2d3c678e51b9fbada348630a`. L02.1, L01.3 and
C03.2 remain open. This isolated closed fixture uses the existing
participation state and receipt contract. The proposed #283 projection
remains closed.

- Goal: persist one synthetic intent, leased claim and receipt disposition
  in an app-owned SQLite file. The durable record is bound to the fixture
  disclosure; authorization and claim ownership remain process-local.
- Write set: `native/storage/src/{lib,collective_outbox}.rs`,
  `native/storage/tests/collective_outbox.rs`,
  `essential/src-tauri/src/{lib,offline_outbox}.rs`,
  `tools/essential_startup_probe.py`, application and Track L handovers,
  and one append-only L02.2 assessment. No new dependencies or workflows.
- A restarted process observes the saved slot. A new claim requires fresh
  fixture acknowledgement and the previous lease's expiry. Receipt lookup
  and submit use the existing bounded response shapes. An absent receipt
  preserves the claim. An exact repeated receipt leaves the terminal state
  unchanged. Withdrawal commits a tombstone with the binding and lease
  cleared, cancels the local ticket, and refuses late valid receipts from
  other sessions. The outbox holds no contribution payload or device ID.
- Essential registers the outbox in native startup. Only the explicit
  debug startup probe can perform fixture actions. The existing
  `local_knowledge_summary` command returns status alone. The fixture
  leaves the engine profile database untouched.
- Local locked native workspace tests exited 0 (534 passed, nine ignored).
  The five outbox tests include a child that flushes an uncommitted
  receipt update and exits without closing SQLite. Recovery restored the
  committed claim. Local Python tests exited 0 (345 discovered, five
  skipped), as did the register, repository, and whitespace checks.
  Full local Tauri check exited 101 during D-Bus dependency discovery.
- Existing hosted Linux WebView smoke now drives separate native
  processes for enqueue, SIGKILL after the durable claim, restart,
  receipt lookup and duplicate, and withdrawal of an in-flight claim
  in a separate app directory. The smoke also compares the engine
  fixture database before and after. Exact-head and protected group
  evidence must exercise this path. Process interruption evidence does
  not establish power-loss durability, platform support, legal
  authorization, empirical eligibility or live reconciliation.

The first macOS PR job exposed a path alias issue. SQLite's NOFOLLOW
rejected the temporary app directory through its symlinked ancestor.
The locked Linux regression reproduced the refusal against the initial
adapter. The corrected outbox resolves the trusted app directory before
opening the leaf with NOFOLLOW. Its new regression passes for an aliased
directory and verifies that a symlink at the database leaf is refused
without modifying its target. Fresh exact-head platform checks required.
