# Essential application — persistent development handover

## M05.1 Exact model sizes · 2027-01-02

Native Linux and Windows model questions group the exact byte count in the
selected app language. Check the grouping separator and four-digit threshold
against Intl.NumberFormat when adding languages. An isolated Linux debug
trial showed the same size in the picker, inspection and deletion prompts.
Cancelling preserved the synthetic copy. Windows interaction remains untested.

## M05.1 Native deletion feedback · 2027-01-01

Closing a deletion result clears the pending inspection status. Cancelling
the picker still reports cancellation. If the Windows result dialog cannot
open, the status area shows the same
localised outcome using a fixed message key.

An unsigned Linux package from d444906f was installed into an isolated
dpkg root using host libraries. With synthetic pending copies, Enter
cancelled safely, unknown content blocked deletion, and recovery survived
an unrelated unreadable entry. Closing the final result left no stale
status. Restart confirmed the empty list after removing the last copy.
This trial did not cover a clean machine, live model or physical power loss.

## M05.1 Finish interrupted deletion without a new save · 2027-01-01

After a confirmed deletion leaves a pending directory, open Saved copies
on Linux or the model picker on Windows. Finish deletion retries all
previously requested removals, even if the last copy has left the list.
Cancel is the default. Listing alone never starts cleanup. The Linux
learning path does not offer this action. Cleanup and the start of a
reference measurement exclude each other without clearing the current
selection. The existing save and deletion recovery paths remain available.

Unknown entries block removal of their directory. An incomplete retry
reports failure, even if another pending directory was removed. The
storage tests inject interruptions at four steps. They do not simulate
a physical power cut. All 23 translations received model assessment and
blind back-translation. Human language review remains open.

## M05.1 Write access when deleting a copy · 2027-01-01

For a storage I/O error during removal, Linux and Windows ask the person
to check whether the copy or its storage is read-only. This is a possible
cause. Lock failures still suggest closing other programs. Both messages
retain the recovery guidance for copies no longer listed. The application
does not change permissions. A Windows test sets the read-only attribute
on a temporary model part and checks that removal preserves it and the
copy. The translations received model assessment and blind back-translation.
Human review remains open.

## M05.1 Unrecognised records when deleting a copy · 2027-01-01

On a journal format mismatch before removal, Linux and Windows suggest
checking for an update and warn against manual deletion. A newer format
is one possible cause. No update is started. Changed selections still
require reselection. Other failures, including open files, retain the
previous guidance. The translations received model assessment and blind
back-translation. Human language review remains open.

## M05.1 Reselect a changed copy before deletion · 2027-01-01

When deletion reports a changed selection, the Linux and Windows dialogs
ask the person to select the copy again before another attempt. The app
does not retry or reuse consent. Other failures retain the previous advice
about open files and recovery. The translations received model assessment
and blind back-translation, with no human language review.

## M05.1 Storage guidance when saving a model · 2027-01-01

When a model fits the selected budget but the store reports insufficient
space, the Linux and Windows dialogs can show an optional route through
Saved copies to Delete this copy. The budget and 2 GiB reserve remain visible.
An unset budget, a model larger than the budget, unknown capacity or a failure
while inspecting an existing copy gives no deletion suggestion. The hint
requires a selectable copy. The metadata check skips empty picker pages and
shares one second across all pages within the original deadline. A failed
lookup leaves the original storage advice intact.
It exposes no names and removal still requires a separate choice and confirmation.

The 23 translations went through separate model assessment, blind back-translation
and comparison. A GTK layout check covered all 24 languages. No human language
review, interactive Windows trial or physical full disk was involved.

## M05.1 Deleting a saved model copy · 2027-01-01

- After choosing a saved copy, the window that asks to inspect it also has "Delete this copy…". A second window asks again, with the focus on Cancel. The way through an existing test session does not offer it.
- `SavedCopy::remove` checks that the copy is the one that was shown, then renames `installed-<plan>` to `.removing-<plan>` in one step. After that it deletes the parts, the records of both journals and the folder, in this order: on a full disk SQLite cannot delete a record until the parts are gone.
- An interruption is finished by the next save or deletion. Finishing stops between two steps at the time limit, and during a save also at Cancel. Something unknown in such a folder stays and stops that model. An unknown private file counts as used storage; what cannot be measured, such as a link, a folder or a file that is not private, also stops every new save, as it does in a saved copy.
- An app from before this change refuses every new save while a `.removing-` folder is left. A newer one repairs that. No version has been released yet.
- At this stage, "Close other programs" was the only advice after a failure. It does not help when a newer version wrote the records, when a part is read-only on Windows, or when the copy changed after it was chosen; choosing it again does help then.
- The texts were translated, assessed and translated back in separate runs of a model. No person read them.
- One [walk](https://github.com/BaryonOS/Autoference/actions/runs/53148125228) through the installed package on hosted Windows, with a generated 200 MB file: Cancel kept the copy, a copy held open by another program stayed whole and the app said so, deleting removed the file, the original did not change, and saving and deleting the same model again worked. Not shown: a full disk, the installed app on Linux, a person's computer.

## P02.1 Fixed runtime files, no WebView2, two versions · 2027-01-01

One [trial run](https://github.com/BaryonOS/Autoference/actions/runs/53139865338) on hosted Windows:

- `essential/windows-runtime.ps1` accepts only the two Visual C++ runtime files of version 14.52.37029.0. With the first ten digits of either hash changed it stopped and named what it found. That computer had three versions side by side, so a newer Visual Studio does not have to remove the fixed one; when it does, the package build stops until someone has reviewed the new files.
- With WebView2 set aside, the installed app showed a window "Error" with "Could not find the WebView2 Runtime." and an OK button. After closing it the app ended. It is a fixed English text of Tauri, also for a person who chose another language.
- Packages 0.1.0 and 0.2.0 were installed over each other, back and forth: each time one entry in the list of apps, the right program version, and the app opened its window. An older package also replaces a newer one. These were silent installations, so what the installer shows a person was not seen. This run saved no choices. That the choice, the trust and the copied files stay with two version numbers was already [seen on 31 December](https://github.com/BaryonOS/Autoference/actions/runs/52948085702) with 0.1.0 and 0.1.1; new here are the runtime files beside the program.

## P02.1 The Windows package fetches nothing · 2027-01-01

On a computer without the WebView2 Runtime the package fetched an installer of Microsoft with PowerShell and ran it, without a question and without checking what came: the standard choice of Tauri, found in the package of [run 53121117073](https://github.com/BaryonOS/Autoference/actions/runs/53121117073). `webviewInstallMode` is now `skip`. Windows 11 has the runtime. Where it is missing, the app says so and does not open; that message comes from Tauri and was later [seen](https://github.com/BaryonOS/Autoference/actions/runs/53139865338).

## S02.2 The small security review, prepared · 2027-01-01

[Files and questions](security-review-brief.md) for a qualified person outside the project: about 13,900 lines and ten questions, for Windows. Nobody was asked; that is the owner's choice. S02.2 stays open.

## O04.3 A real model in the Windows app · 2027-01-01

- `Qwen3-0.6B-Q8_0.gguf` (639 MB, checksum checked) went through the installed app on a hosted Windows computer. The owner allowed at most three downloads; two were used.
- [First run](https://github.com/BaryonOS/Autoference/actions/runs/53123579775): a copy stopped partway, repaired and finished; one measurement of about 20 tokens per second. The comparison stopped after nearly four minutes because the standard time was too short, and the app proposed 17 minutes. The last measurement returned after the app was closed and opened again.
- [Second run](https://github.com/BaryonOS/Autoference/actions/runs/53124781074): with the proposed time the comparison finished in 787 seconds: no setting was clearly faster than the standard one. The walk script then stopped by its own mistake (it pressed a part that unfolds as if it were a button), so opening the app again after this comparison was not seen.
- A second process was refused write access to the saved copy every time it tried, during the first minute of the measurement. The copy was unchanged and no `llama-server` kept running after the measurement (both runs) and after the comparison of the first run; the second run stopped before that check.
- The package was a trial build from main that counts every thread as a core, because that computer has two cores and a measurement needs three. Not shown: a normal build, a person's own computer, a faster setting that is found and saved, a graphics card.

## P02.1 The installed app on Linux and macOS · 2027-01-01

- [One trial run](https://github.com/BaryonOS/Autoference/actions/runs/53058205004) installed the Debian package and unpacked the macOS app on hosted computers. Both started, and Settings shows the two licence files with their right paths. On Linux the texts were read through the accessibility interface, on macOS from a picture. This run is no standing check.
- On macOS the app still said that finding a faster setting works only on Linux. Windows x86-64 can do it too since #456. The sentence now says that it does not work on this kind of computer yet, in 24 languages; macOS and Windows for ARM show it. The sentence about the research tests stays: those do need Linux.

## P02.1 Where a person finds the licence texts · 2026-12-31

- Settings names the licence files of the installed package. `application_status` gives their paths; without a package, as in a development build, the part stays hidden.
- 24 languages. Other runs of a model assessed every translation and translated it back; the Irish sentence was reworded after that and is not marked as verified. No person read them. In a browser with synthetic answers at 500 and 800 px no overflow. A screen reader was not used.
- The release page now also asks for a fixed version and SHA-256 of the two Visual C++ runtime files before the first public release.
- Two trial packages were [installed over each other](https://github.com/BaryonOS/Autoference/actions/runs/53050021902) on hosted Windows, back and forth: the runtime files came and went with the package. Both had version 0.1.0.

## P02.1 Rules for signed releases, proposed · 2026-12-31

[Proposed rules](../architecture/essential-release-contract.md) say what the app
will check about a downloaded version, which keys it knows, and what happens
with an older one. Nothing is built: first an independent reading, then the
owner chooses who keeps the keys. The verifier itself is on main (#589).

## O04.3 First use on Windows, whole walk · 2026-12-31

The Windows package was used as a person would on a hosted computer with
16 GiB: choose and trust AI software, choose a model, measure, compare and
start again. With a generated model of 68 KB all steps worked, and the last
measurement returned after the restart. The package was a trial build that keeps
less memory free (#568) and counts every thread as a core, because that computer
has two cores and a measurement needs three. A normal package refuses there and
says why. After a restart the app offered a context of 8,192 although this model
allows 4,096, so the next measurement was refused; the size of the last
measurement now returns with it. Not shown yet: a real model, a person's own
computer, or a running measurement that stops because the memory really runs
out. That stop is tested with simulated readings only.

## O04.3 Memory kept free on smaller computers · 2026-12-30

Decided by the owner on 2026-12-30. On a hosted
Windows computer with 16 GiB every measurement was refused, also with a model
of 68 KB: about 12.9 GiB was free, while a reserve of 8 GiB and the smallest
estimate need about 13.5 GiB. Below 32 GiB the native part now keeps a quarter
of the memory instead of 8 GiB; from 32 GiB on nothing changes. The estimate,
the stop limits for memory pressure and a stricter configured minimum are the
same. When free memory falls below the reserve during a measurement, it stops
as before and now says that other programs used too much memory, no longer
that no measurement starts. A comparison then waits and tries that run again. If
there is still too little memory at that start, the comparison ends. A graphics
card run is left out at once instead.

## O04.3 Comparing on a busy computer · 2026-12-30

A comparison ended after three repeats with pauses of five seconds, shared by
all its runs. The kernel reports memory and disk pressure as a ten second
average, so after a burst of ten percent it needs about half a minute to fall
below the memory limit of half a percent. The safety limits are unchanged and
still stop every run. A stopped run is now repeated for up to ten minutes
within the chosen maximum time, and the app says that it waits. Time lost to
other programs is reported as such and not as a limit that was too short.
Heat keeps its own two pauses per run. Not measured on Windows, where memory
and disk pressure do not end a run.

## O04.3 Measured speeds after a restart · 2026-12-30

The saved selection now also keeps the speeds of the last single measurement,
with its context size and whether isolation was weaker. They return only with
the same model and the same trusted copy, and forgetting the selection removes
them. A saved comparison is unchanged. Nothing is sent. Next: a comparison
that ends while other programs use the memory or the disk.

## O04.3 Windows runtime cancellation · 2026-12-30

Both desktop pickers now defer retention until the trust grant succeeds.
On Windows each new entry gets an identity handle before payload bytes are
written. On ordinary refusal the executable closes first, then the importer
requests deletion on a matching handle for each entry and the empty folder.
No recursive removal or cleanup by name alone is attempted. Failure to
capture an identity may leave an empty entry. Sharing conflicts or a crash
can leave data behind. Previously accepted copies remain outside this path.

The Windows regression uses generated PE fixtures, including a moved library
with a replacement at its old path. It does not exercise the desktop picker
or execute a model.

## O04.3 Linux runtime cancellation · 2026-12-30

In a temporary profile, cancelling the trust dialog previously left a private
copy. Repeating the selection and confirming left two. Linux now retains a
staged import only after a successful grant. In the debug WebView the same
sequence left zero copies after cancellation and one after confirmation.
Trust could be revoked after restart. The local ELF fixture was never run.

Discard is best effort on normal drop. It checks held directory and member
identities before unlinking, without recursive removal or a scan of previous
imports. It cannot guarantee cleanup after a crash or concurrent filesystem
changes. Revocation keeps the accepted files. Windows is unchanged.

## U02.2 selected folder count · 2026-12-28

Branch `codex/selected-location-count`, implementation `f605b63b`, part of #392.
The selected folder result now formats its validated count when displayed.
A language change preserves the original 30-second expiry and makes no
additional inspection request. Chromium checked all 24 languages at 480
and 1000 pixels with synthetic IPC. The next check is the packaged Linux
file chooser with an explicitly selected test folder. Human language
review remains open.

## H02.1 inventory counts · 2026-12-27

At `76255252`, processor counts require positive safe integers, while local
knowledge totals can be zero. Existing unknown and missing states remain
distinct. WebKitGTK checked six fields with ten synthetic reply sets in all
24 languages at two widths. This covers rendering only. Physical topology and
independent translation review remain open.

## O04.3 stopping between measurements · 2026-12-27

On `codex/stop-waits` (dfd82a00), the desktop wakes a waiting comparison
on cancellation during CPU sampling, resource retries, cooling or rest.
A cancelled wait ends the comparison before another run. Callers without
a cancellation signal keep the original waits.

Linux checks passed for 21 comparison tests, 32 desktop library tests
and a separate software fixture using the production wait callbacks.
Actual inference and hardware qualification remain open.

## O04.2 comparison time and progress · 2026-12-27

On `codex/time-display` (20d71de5), language changes preserve progress
and reformat the remaining time and retry advice. The suggestion must
fit the manual range and exceed the selected limit. Waiting for a delayed
stop reply adds no measurement time.

All 56 JavaScript tests passed. WebKitGTK exercised 192 language changes
across four states and two widths with synthetic time and replies.
Physical timing calibration and human translation review remain open.

## O04.3 supervised results · 2026-12-27

On `codex/supervised-result` (26dacab3), both desktop platforms require
a clean supervisor exit and a complete manifest for the requested
workload, context, card and thread setting. A stop accepted before
publication preserves the previous result. Publication rechecks the
deadline after the selection check. A stop during publication returns
`running=true` and `cancel_requested=false`. Start and stop carry the same
transient `runId` (two unsigned 32-bit integers). A late stop with a
different ID has no effect. After an early stop, the desktop waits for
running progress before one retry. It waits at most one second for a
pending stop reply after measurement ends.

The locked Linux workspace, three delegated fixtures, 31 desktop library
tests, 54 JavaScript tests and WebKitGTK interactions passed locally.
The interactions used delayed synthetic replies. No live model or physical
performance evidence. The general search session still needs its own
qualification and transactional experiment integration before activation.

## O05.2 check before copying · 2026-12-27

On main, #499 (c9e3d2ea) checks capacity on save and #503 (241f69df)
checks recalled options on display. In #507 (`codex/displayed-settings`,
3f24810b and 0f82ce79), Copy also checks the held choice, measurement and live capacity.
The application compares the database version before and after the check.
Only the same visible selection can be copied. A stale response cannot
replace the clipboard. Undo remains available.

Local checks passed for 16 storage tests, 29 desktop library tests, 49
JavaScript tests, nine authority tests and Linux startup. An isolated
WebKitGTK clipboard test used delayed synthetic replies, including a stale
response and simulated copy refusal. A Linux debug build also copied the
exact options on restart through the native bridge. After a second writer
changed the choice, Copy left the clipboard untouched and undo available.
The prior choice was synthetic. No runtime was executed. Next, verify #507
through the protected queue and check the packaged application.

Related review checkpoints on this baseline are #504 (`codex/reference-load`,
013c0067), #505 (`codex/policy-scope`, 1781dc9c) and #506
(`codex/research-choice`, 330a6212). The local comparison, screen identity
and permission tests passed. Integrate the permission fix from #506 before
rechecking the failed Linux storage job in #504. No hardware run is implied.

## O05.2 undo after a concurrent save · 2026-12-27

The desktop retains the SQLite connection that displayed the choice.
Undo checks [data_version](https://www.sqlite.org/pragma.html#pragma_data_version)
on that same connection inside the write transaction. An intervening commit
from another connection or a missing choice refreshes the view without
deletion. A measurement stays in its own context. An empty recalled context
reveals the next saved choice, which requires a separate undo action.
Even an unrelated commit can cause one extra refresh.
No transaction stays open while the view is displayed. The schema and
restart format are unchanged.

## R03.2 late measurement results · 2026-12-27

A single measurement or comparison must still match the selected open files
and measured identities when it returns. A forgotten or reopened choice
cannot inherit a late comparison. Linux tests covered replacement and missing
trust. Native onboarding restored Dutch and saved preferences after restart.
One earlier timeout awaiting translated text remains unexplained. No physical
model or acceleration test was performed.

## R02.3 runtime confirmation · 2026-12-27

Both pickers keep the inspected copy with its one-shot trust offer. Confirmation,
revocation and folder changes serialize through the same lock. Linux exercised
a second pick during confirmation, four refusal paths and WebView startup.
The supervisor still verifies identity at launch. Physical execution and the
full resource admission gate remain separate.

## H05.1 incomplete desktop searches · 2026-12-26

The desktop distinguishes a completed negative PATH check from an unknown
result after a metadata error or truncation. A later executable match still
counts. IPC retains `binary_found` for older readers and adds `presence`.
Linux tests and an isolated Chromium refresh fixture covered the distinction.
File presence alone grants no permission to run a program.

## O05.2 saved settings and undo · 2026-12-26

`codex/atomic-chosen-settings` at `da65fd87` serializes writes and reads
the fallback within the undo transaction. The desktop returns the saved
view without reopening the database. Linux storage and presentation tests,
a synthetic delayed-reply browser check and a native WebView startup probe
passed. Verify protected integration before relying on this change. This
covers saved local settings only. Qualification and revalidation of
profiles remain open.

The W03.1 parameter library and O04.1 planner below reached main in
#459 (`ec05a3be`) and #460 (`06acbe12`). The combined tree passed the
Linux desktop startup and onboarding probes and 1,046 Rust tests with
13 ignored. Both protected groups passed software, native and CodeQL checks.

## W03.1 portable parameter domain · 2026-12-26

`codex/portable-parameter-domain` at `fdd91a1f` extracts the existing research
domain into `native/parameter-domain`. Both Cargo lockfiles use the local
crate. The Rust host tests for research selection and the new exact proposal
check passed. The library built for `x86_64-unknown-none` with an allocator
required at link time. No system settings are applied.

Pending protected integration. Check the C02.1, L01.1 and W04.1 evidence
before binding proposals to versioned, revocable predictions. The earlier
Windows selection and measurement changes reached main in #455 and #456.

## Symbols and order of the places checkpoint · 2026-12-23

`claude/u-autoference-signs`, stacked on `claude/u-research-pages`. Not merged.

- Now is the first place. Overview is gone: its guide, its notice about this build and its text about the purpose are blocks on Now. The design moves the other older places later: Your needs and Local AI into Models, Local knowledge into Research. Until then the order is Now, Device, Your needs, Local AI, Local knowledge, Participation, Settings.
- The 24 symbols are unchanged files of the approved design, drawn as CSS masks in the colour of the text. `NOTICE.md` says what is licensed and what is known about their origin. Your needs has no symbol, because the design has none for it.
- Buttons stay 44 px high, where the design says 36, because a larger target is easier to hit.
- Left out, because the software cannot do it yet: power, graphics card and heat limits, pausing, tests that start by themselves, and using a tested setting.
- Checked in a browser with synthetic answers: all 24 languages at 320 and 800 px without overflow or broken words. Not checked: the native window, forced colours, a screen reader. `essential_onboarding_probe.py` was changed but not run.

## Pages Now and Participation checkpoint · 2026-12-23

`claude/u-research-pages`, stacked on `claude/u-research-service`. Not merged.

- `research-presentation.ts` decides what each answer of the service shows; `app.ts` paints it. The line at the top of every place holds the state and Stop. The state is read again each second only while tests run and the window is visible, and once when a new UTC day begins. Stop is also there when the state cannot be read.
- Participation keeps joining, allowing tests and sharing apart, with nothing chosen beforehand. Only "Share nothing" can be chosen. The texts about participation moved there from Settings and Overview; `research_rules` replaces `policy`, which said that nothing is collected.
- Unreadable choices offer only to store everything as off. Unreadable records offer a start first when tests are allowed, because that can repair them after a crash, and then to delete everything.
- A second click, a held key, and a press within a second after a button appeared or changed its meaning do nothing on these two places. Stop always acts at once.
- Three levels, Light, Middle and Much, set all limits at once; the exact numbers stay behind "Set each limit". `research_choices::levels` calculates them from the memory of the computer and keeps them within the bounds. They are design choices, not measured. Middle is shown until the person chooses. Without a memory reading there are no levels and the exact numbers are open.
- `data-sign` marks the places for symbols. No symbols or new colours are included.
- All 24 languages are complete. The translations were checked by a model, not by a person. See [localisation.md](localisation.md).
- Checked in a browser with synthetic answers, not in the native application. `essential_onboarding_probe.py` was changed but not run.

## Research service checkpoint · 2026-12-23

`claude/u-research-service`, stacked on `claude/w-experiment-record`. Not merged. The service behind the pages "Participation" and "Now"; the pages themselves are not part of it.

- `research_choices.rs` stores membership, tests with their limits, and sharing as three separate choices. None is preselected. Damaged content means that everything is off. Sharing other than `none` is refused with `sharing_closed`.
- `research_service.rs` runs one guarded session at a time on its own thread, with what is left of the minutes of today. One lock covers stopping, saving and the check of a start.
- The time used today is one row with a UTC day, kept with the choices and without history. Before every test one transaction checks that tests are still allowed within the same limits and that the whole estimate fits, and charges that estimate. After the test and at the end of the session the true time replaces it; planning, saving and the first reading count as well. A crash therefore charges at most one test too much; only the moments between two charges can be lost. Removing records gives no time back. `today.used_ms` is this row, so it includes the estimate of the running test.
- A clock that the person sets to another day gives a new day. This is not defended against. The time also starts again when the stored time itself cannot be read and the person switches tests off.
- A session or a reference measurement holds a lock on `research-records-v1.lock` next to the records. A second copy of the application answers `session_running`; within one copy a start answers `measurement_running` and a measurement `reference_busy`. A refusal in the other copy ends the session before its next test.
- State, list and export open the files read-only and create none. After a crash in the middle of a write they call that file unreadable until the next start or change, which undoes the interrupted write and goes on.
- Only the person replaces a file that is damaged: removing everything replaces the records (`removed` is then 0, because the number is not known), and switching tests off replaces the choices with everything off. When only the row of choices cannot be read, switching off makes everything off, membership and sharing included, as the button says; only the time used stays where it is readable. A file with another schema, such as that of a later version, or one that is locked, not accessible or a symbolic link, is unavailable and left alone.
- The guard always keeps 8 GiB free. A computer with no more memory than that could never run a test, so the state says `available: false` with `unavailable: "memory"`, Now and Participation give that reason, and a start is refused. An unknown memory total does not block anything.
- Removing anything is refused with `session_running` while another copy runs a session or a measurement.
- Switching tests off, removing a running kind of work, or tightening a limit beyond what the session was given stops it. The end of the application does too, and waits at most five seconds in all; it asks the session to stop before it waits for anything. The records call each of these stops `person`.
- Every attempt is recorded when it starts and when it ends. When that fails the session ends with `not-recorded` and `saved: false`. An unreadable attempt blocks new sessions until the person removes it; the state names it.
- The work on offer is the reviewed list in `workload/reviewed.rs`. Host readings exist on Linux only; elsewhere the state says `available: false` and nothing starts.
- Open: the pages; the commands were tested without a webview, and the real end of the application was not exercised. The test with real work under the real guard is ignored by default; run it by name with `--ignored` on a quiet computer.

## Translation resources checkpoint · 2026-12-22

#393 moved the text into resource files and is merged. `feat/locales-eu-languages` adds the other languages; part of #392.

- The message table of `app.ts` moved to `locales/<language>.json`; `tools/localisation.py --write` generates `essential/frontend-src/messages.ts`. Format, checks and review rules: [localisation.md](localisation.md).
- All 24 official EU languages hold 385 of 385 messages with status `ai-verified`, pinned to the exact text in `locales/ai-verified.txt`, and are offered in the language menu. The 46 critical messages also went through a blind back-translation and a comparison. No text has been reviewed by a person; the Settings page says so.
- Approval by a person is no longer a condition (project owner, 22 December 2026). A critical message that is not verified appears in English and does not hold the language back.
- The existing Dutch text went through the same check, which corrected 35 messages. The status `imported` is gone.
- `policy` and `research_exchange` state the voluntary, reciprocal research programme that the project owner chose on 22 December 2026.
- The amendment of ADR-004, the roadmap, rule 9 of `AGENTS.md`, CR-001 and `README.md` on participation is in [PR 358](https://github.com/BaryonOS/Autoference/pull/358) (ADR-011), which is under review.
- A review by a subagent of the same workstream with a clean context found six points before the pull request: outdated Dutch text and a fixed menu position in `essential_native_onboarding_probe.py`, the documents above, an incomplete sentence about leaving the programme, a wrong source commit, a verification that would survive a later `critical` mark, and a claim about the origin of the Dutch text. All but the documents are fixed.
- The chat view and the native dialogs read the catalogue. Native commands take a language code; `native_text.rs` is generated and gives English for an unknown code.
- Open: the model advice, transfer and publication views, which the application does not show yet, keep their own English and Dutch tables; the English source still has American spellings; plural forms are not specified; a critical text of a native dialog without a verified translation appears in English without a language mark.
- Reviews: a subagent of the same workstream read each of the first two commits with a clean context. Of the six points on the first commit, four are fixed and two partly (the language mark covers static elements only, and nothing tests the `app.ts` changes). The points on the second commit that concern the code are fixed in the third. The Autoference Builder, owner of Essential, then reviewed the format and asked for four changes: a format marker, an exact description, values and plural forms as reserved, and one catalogue in `locales/` for all front ends. All four are in. A third read-only pass by a subagent of the same workstream then found an outdated section on plural forms in the guide and a test that would have blocked new English text until the Dutch followed; both are removed. The pull request lists the points. These are reviews within the project, not by an independent person.
- Layout: measured by script in a Chromium browser on the fixture page built from `ca43c03f`: English, Dutch and the four new languages, all six views, at 320, 768 and 1440 pixels wide. In these 108 combinations the page never scrolled sideways and no option of a translated menu was wider than its menu. Neither the script nor its output is stored, and CI does not repeat the measurement. The third commit shows critical messages in English for the four new languages; that state was not measured again.
- No test covers the `app.ts` changes. No native webview, assistive-technology or physical-device evidence.
- The language step of `essential_native_onboarding_probe.py` failed at random after #400. With 24 languages the list is long enough to open below the pointer, which stands in the middle of the virtual screen; WebKit then selects the row below the pointer. The probe now moves the pointer away first, and waits for the open list and for the selected language instead of a fixed time. Reproduced outside CI in a plain WebKitGTK window: with the pointer over the list, the open list had another row selected in 8 of 8 attempts and `n`, Return chose Dutch in 1 of 8; with the pointer elsewhere 8 of 8 were right. The complete probe runs in CI only.

## Runtime folder and time limit checkpoint · 2026-12-17 (late evening)

Owner decisions of 2026-12-17. #366 (the application reference run) is merged.

- #367, `codex/runtime-storage`: imported runtimes, the trust store and the run journal moved out of the configuration folder. They now live in one runtime folder, `autoference` below the platform's local data folder (`runtime_trust::runtime_root`).
  - `trust::private_folder` validates the chain before anything is created or copied, and refuses, never changes, a folder others can open (`runtime-not-private`).
  - The supervisor re-checks the folder with `check_private_folder`.
  - Windows and macOS refuse with `runtime-unsupported`.
  - No migration: no release ever wrote the old location.
- `codex/time-limits`, stacked on #367: `reference_limit::TimeLimit` covers Quick 5, Standard 10 (recommended, uncalibrated), Extended 30 and Advanced 1–1440 minutes. The owner confirmed the 1440 bound.
  - `run_reference_measurement` takes `limit` and `minutes`, which are parsed natively. `reference_time_limits` offers them to the panel.
  - `ReferenceInputs::production()` is gone. `for_limit` refuses with `reference_inference_disabled` while `autoference_core::INFERENCE_ENABLED` is false.
  - The supervisor role (`run_supervisor`) checks the same constant first, so with measurement switched off the binary cannot launch from argv either. The R01 independent review found that gap on main.
- Measurement is on since the owner's authorization of 2026-12-23: only a run the person starts, with the model and trusted runtime they chose, within their time limit and the memory reserve. Sending stays off. A first whole comparison with a real `llama-server` of the reviewed revision ran on Linux through `a_real_server_and_model_are_compared_saved_and_undone` (ignored by default, run by hand); its model was synthetic, so it shows that the chain works and says nothing about speed.
- Open:
  - On a host whose home folder is group-writable, the default folder fails the walk. `codex/runtime-folder-choice` (stacked on the time-limit branch) adds a native folder choice, stored as a re-validated hint, and explicit session-only temporary storage under `$XDG_RUNTIME_DIR`. The Tauri glue is compiled by CI only.
    - Review fixes: pending trust offers are bound to their folder; a switch also clears the held measurement copy; the status probes without creating (`trust::probe_private_folder`); temporary storage is validated before it is switched on.
    - Hardening after the #369 security review (`codex/runtime-folder-hardening`): the offer is bound to the held folder's (st_dev, st_ino), kept open until the answer, and the import goes through that held descriptor; `settle_copy` keeps the pending-copy lock while it promotes, which closes the earlier residual of a confirmation in flight during a switch; the probe agrees with `private_folder` as root, through a dangling link and in an unwritable parent. Root is not tested (no seam; nothing runs as root).
    - ETXTBSY checked, not a risk in the application, nothing changed: `import::copy_closure` writes each file through an `O_CLOEXEC` read-write descriptor that is synced and dropped before the next file and before `import_runtime` returns; the executable is handed on through a fresh read-only descriptor. Nothing is executed until the user confirms trust and starts a measurement, and then only by the launcher in the separate supervisor process, through that read-only descriptor (`supervision::launch`). The application never forks without exec, so a child that inherited a write descriptor during the copy has dropped it at its own exec long before. The test failure came from a write followed at once by an exec while other test threads forked.
  - Imports are not reopened after a restart.
  - The comparison panel estimates remaining time from at least two completed
    runs. It hides expired estimates and forecasts beyond the selected budget.
    The estimate does not change the native deadline. The new label uses
    machine translations. Adaptive repetition and profile reuse remain open.

## Application reference run checkpoint · 2026-12-17

Branch `codex/app-reference-run`, stacked on `codex/r04-runtime-trust` (#363). No PR opened yet.

- Native scope acquisition replaces `tools/delegated_scope.py` for the application: `native/core/src/supervision/user_scope.rs`. A fixed `/usr/bin/systemd-run`, never a `PATH` lookup; no root and no persistent host change.
- Supervisor role `--autoference-reference-supervisor` (`native/storage/src/reference_run.rs`, dispatched in `essential/src-tauri/src/main.rs` after descriptors above 2 are closed). Descriptors are handed over, not paths. The key stays inside `run_linux_cpu_reference`. The result is one JSON line of fixed fields.
- Tauri: `run_reference_measurement`, `reference_measurement_progress` and `cancel_reference_measurement` take only the app handle; the authority test pins that. The Local AI panel has a run, stop and progress block with `aria-live` status in English and Dutch.
- The run journal is `runtime-journal-v1.sqlite3`, created on first use beside the trust store in the configuration folder. A journal that needs recovery refuses (`reference_recovery_required`); there is no recovery UI yet.
- Blocking gap: `ReferenceInputs::production()` refuses (`reference_inputs_unavailable`) because no reviewed deadline bounds the run; the request carries only that deadline. The supervisor derives the rest itself: the prompt from the runtime's own `POST /tokenize`, the memory ceiling from the H03.2-groundwork estimate (`observe_with_reference_memory`, `ceil(host / 0.91)`), the CPU set and reserve from the ported `hardware.topology` rule (`hardware/cpu_reserve.rs`, Python vectors in `native/core/tests/fixtures/h03-cpu-reserve-vectors.json`), the quota from the `work` cgroup's `cpu.max` period, and two O03.1 repetitions (`MIN_REPETITIONS`; no Python value exists). Below three allowed physical cores it refuses with `reference_cpu_reserve_unavailable`. Only `native/storage/tests/reference_supervisor.rs` runs the chain, with the fixture runtime.
- Not compiled here: the Tauri crate (glib and webkit development packages are missing on this host). `tsc --noEmit` and the Python authority test pass.
- Open: the held model and runtime copy are lost on restart. A refused preparation ends the job through `finish`, which refuses while a scope remains; only then is the job dropped and recovery required. Like trust confirmation, a compromised WebView could start a run without the user.

## Runtime chain checkpoint · 2026-12-17 (night)

This section supersedes the in-queue list and next steps of the late-evening checkpoint below.

- Merged: #352 (`run_guarded_stream` in core) and #353 (listener proof keeps the socket inode and requires our uid; ADR-008 amended).
- Merged: #354, the composition from gated start to guarded stream (`CpuStart::retain_gated_child`, `OwnedRuntime::admit`, `measure`, `complete`). After its review rounds: a failed or missing measurement blocks completion, attachment is serialized, and cancel is observed during backoff and in the deadline branch.
- This branch, the launcher role:
  - a per-run key and port from the kernel CSPRNG;
  - `spawn_launcher` with a closed environment (`LLAMA_API_KEY`, `LANG=C`, `LC_ALL=C`), an absolute program path and sealed `LaunchArgs`;
  - the app's launcher entry closes inherited descriptors above 2 (one `unsafe` adoption per descriptor, outside core, which stays `forbid(unsafe_code)`), then `run_launcher` refuses a missing key and any inherited descriptor that is not close-on-exec, with code 6;
  - the model channel: `--model /proc/<supervisor pid>/fd/N`, the supervisor's own verified handle; a split model is refused;
  - affinity attachment requires a single-threaded launcher;
  - the app dispatches the hidden role from argv before Tauri starts.
- Preview platforms (owner, 2026-12-17): Linux x86-64, Windows x86-64 and macOS Apple Silicon first. Official support is claimed only after physical verification passes. The other agreed platforms stay in the roadmap with open criteria.
- Run locally only: the delegated-cgroup success path of `run_linux_cpu_reference`, in a transient delegated user scope (from `native/`: `python3 -B ../tools/delegated_scope.py -- cargo test --locked -p autoference-storage`, which also builds the fixture example; see `native/storage/tests/cpu_reference_delegated.rs`; fixture runtime, no model, no GPU, affinity placement). CI skips that test because no workflow provides a delegated parent; whether a hosted runner has a user manager is not verified on CI.
- Found by that run: the kernel page-rounds `memory.max`, and `CgroupBudget` compares the readback exactly. Whoever first builds a production `CgroupBudget` (the planner; `preflight.rs` uses the same unrounded formula) must round the ceiling up to the page size, or the readback refuses with `Mismatch(MemoryMax)`.
- Not run: the attach mutex under real concurrency, and the real Tauri binary in the launcher role. These belong to the physical batch, together with the `LLAMA_API_KEY` alias, the key absent from stderr, `SO_REUSEPORT` and the response-head timing at the pin.
- Next, in this order:
  - Done on `codex/r04-runtime-trust` (ADR-009): runtime trust. `RuntimeClosure` covers the executable and the shared libraries in its directory, `TrustedRuntime` exists only for a `LocallyTrusted` or `Verified` identity whose claimed revision is the reviewed one, and the SQLite `runtime_trust` store records decisions. The closure is rechecked after keyed admission. `RuntimePin::reviewed_reference()` is the source-reviewed manifest. Open: the `Verified` path, Windows and macOS, a user interface, and stock shared builds, which are refused in place because of soname links and group write.
  - Done on `codex/r03-controlled-caller`: `LaunchHold` keeps the runtime and model handles open from observation to completion, and `ControlledJob::run_linux_cpu_reference` composes key, port, launch, attach and release, admission, measurement, completion and teardown (stop, leaf removal, finish). Liveness uses `waitid` with `NOWAIT`, so the probe never reaps. `ControlledJob::drop` now also removes the empty leaf. Its delegated success path is NOT RUN on this host.
  1. Keep the plan's files open until the keyed readiness proof. Today `begin_linux_cpu_watch` consumes the `CpuReferencePlan` during observation and drops its runtime and model handles, so `launch_args` and `spawn_launcher` cannot be called after the watch starts, and a descriptor number taken before it could be reused by a later open.
  2. Done on `codex/r03-head-wait-sampling`: the response-head wait in `LoopbackClient::send_waiting` now samples the CPU watch and observes guard, controller and cancel between read slices, so a first token slower than `maximum_age` no longer faults with `MonitoringGap`. Fixture evidence only; real head timing at the pin stays in the physical batch.
  3. Add the composing caller behind `inference_enabled: false`. It takes the job, not only a `CpuStart`, because `ControlledJob::drop` stops the child but leaves the leaf. It needs a non-reaping liveness check (`waitid` with `NOWAIT`) and a monotonic mapping of progress to planned units.

## Runtime chain checkpoint · 2026-12-17 (late evening)

This section supersedes the merged list and next steps of the evening checkpoint below.

- Merged: #348 (ADR-007 placement modes), #349 (ADR-008 accepted as the software design), #350 (loopback-only HTTP client and `await_ready`, which proves ownership before any request, again right before the key, and after) and #351 (Linux `prove_owned_listener`).
- In this branch: the listener proof keeps the socket inode and requires our effective uid; ADR-008 is amended to match (also: an absent tcp6 table, ownership before each completion, the `SO_REUSEPORT` physical check).
- In the queue: #352, which moves `run_guarded_stream` into core.
- Next: the `ControlledJob` composition (attach and release, `await_ready` with `prove_owned_listener` as `owned`, the running report, `run_guarded_stream` sampled through the Linux CPU watch, ownership before each completion), then the launcher role.

## Runtime chain checkpoint · 2026-12-17 (evening)

This section supersedes the open-PR list and next action in the runtime chain checkpoint below.

- Merged: #339 (R02.2 attach), #341, #342, #343, #344 (O03.1 warm prefix and repetition), #345 (R03.2 start frame released only after attachment), #346 (C06 free-tier guard) and #347 (S03.2 draft terms, not operative).
- Branch `codex/r02-2-placement-modes`: ADR-007 placement modes. The mode is detected when the leaf is prepared (strict cpuset or quota plus affinity), and `attach_and_release_linux` returns the `Placement`. There is no consumer yet.
- Branch `codex/o03-1-guarded-stream-loop` (stacked): `run_guarded_stream` moves the guarded measurement loop from test support into core. A sampler error ends the run. There is still no production caller.
- The installed app measures on Linux and on Windows x86-64; there is no chat path. On Windows it offers one model file and one runtime program, only the processor, and no research sessions. On macOS the preview is limited to inventory and preferences until the P03.4 adapter exists and the GTK-only dialogs are replaced.
- Next, in this order:
  1. ADR-008: how a user-supplied runtime receives its port and API key (not on argv), and how it proves readiness behind the gate.
  2. A `ControlledJob` method that runs attach and release, readiness, running and `run_guarded_stream`. It samples through the existing Linux CPU watch, because ADR-007 requires the running check to reread placement.
  3. A launcher role that is unreachable from IPC.
  4. Its success path needs a delegated cgroup and belongs to the physical batch.
- Open owner questions: whether the runtime is user-installed or bundled, and whether S03.2 approval may precede the S03.1 review.

## Collective pilot checkpoint · 2026-12-17

- Owner decisions: ADR-004 mandatory reciprocal participation stays in force for the preview. The live pilot must run on the Cloudflare free tier only, with a hard stop. The owner approves the participant terms and privacy notice (S03.2) before go-live. S03.1 legal review stays open.
- `codex/c06-free-tier-guard`: the closed fixture service gets a code-level free-tier hard stop (`Ledger.spend`, `staging_free_tier`) that also gates reads, plus a documented D1 kill switch.
  - The Queue path is removed; the submit receipt keeps `wake:false`.
  - Recommendations and snapshots read the model from R2 once.
  - The bounds keep D1 reads and writes near 20% of the shared daily allowances; the coordinator obeys the kill switch.
- Open before live activation: a Cron trigger for `advance`; verification of the account plan; a D1 migration for already-initialised databases; an authorized redeploy and deletion of the provisioned queue; public participant auth instead of the shared bearer secret; the app transport; and owner-approved terms.

## Runtime chain checkpoint · 2026-12-17 (later)

- O03.1 warm and repetition (branch `codex/o03-1-warm-prefix`, stacked on #343): native warm prefix-cache triple and verify-phase repetition match Python-generated vectors; see `docs/progress/assessments/2026-12-17-O03.1-warm-prefix.json`. Still open for O03.1: a production caller of `PrefixRun`, the prefix budget gate, real token occupancy, resource evidence and manifest semantics.

This section supersedes the next actions below; #340 has merged.

- Open, each at an exact head with independent review applied:
  - #339 R02.2: attach the owned runtime child to its prepared cgroup leaf.
  - #341 R03.2: in-place gated launch of an already-open runtime handle.
  - #342 O03.1: measure the guarded fake runtime through `ColdMeasurement`.
  - #343 O03.1: a guarded screen phase checked against Python vectors, plus the acceptance proposal.
- Owner decided CPU placement (2026-12-17, ADR-007,
  `docs/architecture/adr-007-runtime-cpu-placement.md`):
  - Detect strict cpuset isolation when delegated; otherwise use quota plus
    affinity with hard memory and pids limits, and report the weaker guarantee.
  - Any delegation is opt-in and reversible, never required.
  - Topology-aware placement is preserved, and both paths are verified independently.
- Owner decided O03.1 is not accepted until warm and repeated workloads exist.
- Accepted as the software design (integration owner, 2026-12-17; llama-server facts unverified until the physical run): ADR-008 (`docs/architecture/adr-008-runtime-launch-readiness.md`) covers loopback port ownership, the per-run key in `LLAMA_API_KEY`, a closed runtime environment and authenticated readiness for `llama-server`.
- Next action after #339 and #341 merge: `ControlledJob` holds the gate writer
  and releases the start frame only after `attach_linux_child` succeeds. A
  chain test on tmpfs must show that a refused attachment sends no frame, so
  the launcher hits EOF and never execs. After that, an app launcher role that
  is unreachable from IPC, deep links and single-instance arguments.
- Carry into gate wiring:
  - a fixed, supervisor-owned environment allow-list for ROCm and Vulkan;
  - the API key not on argv;
  - a way for model shard handles to reach the runtime beyond the three stdio slots.
- Native sample persistence waits on O05.1. Bring the schema back as a design
  decision bound to what the evidence lookup (O02.2) reads. The engine-owned
  database stays read-only.
- Physical tests stay last, after renewed owner authorization.

## Integration checkpoint · 2026-12-17

This section supersedes the queue positions and next actions below.

- Protected main `5a15842a5f0ace2f45cf689e10b517ec167599af` includes #333 (Rust advisory update), #334
  (controlled CPU watch), #335 (collective wake recovery), #337 (owned model
  publication and saved copies) and #338 (native serde, tokio and rusqlite
  0.44 updates). Each was admitted at its exact head and its merge observed.
- #334, #335 and #337 replace #327, #330 and #326 with identical trees plus
  review fixes; #338 replaces Dependabot #331 and #332. The earlier heads
  failed publication privacy because commit trailers named a non-GitHub email
  address. Commits and PR bodies here carry no such address, and PR bodies
  must not quote runner home paths (the squash message embeds the body).
- Issue #336 (M05.1): a full-size pending copy left by a changed source now
  recovers once the source is restored. `read_complete` keeps the locked
  stage after a full-digest mismatch when the journaled prefix still verifies,
  and the copy step offers the existing approved tail repair from the journal
  checkpoint. An altered prefix is refused and the stage left unchanged; a
  repair that is declined, cancelled or past its deadline before the discard
  starts leaves stage and journal unchanged. When the source had already changed before the last checkpoint,
  the journaled prefix matches the stage but not the restored source; the
  repair then compares the source with the journaled prefix, offers to discard
  the whole stage, and rewinds the journal (`Session::rewind`, journal before
  truncation) before copying from the first byte. Software tests only
  (`restored_source_repairs_a_full_size_pending_copy`,
  `full_size_pending_copy_keeps_only_a_verified_prefix`,
  `restored_source_replaces_a_checkpointed_prefix_that_no_longer_matches_it`,
  `rewind_forgets_the_prefix_only_for_the_current_writer`); no physical
  acceptance. A stop between the rewind and the truncation leaves a full-size
  stage without a recorded prefix, which the next approved repair discards;
  the tests do not inject a fault there, nor a power loss. Limits: the whole
  source is hashed only by the selection step before the copy, not again
  before a discard; the prefix comparison reads the source prefix once more
  before the offer; and the capacity check before the repair still counts the
  bytes the stage already holds, so a nearly full disk refuses a repair that
  would fit.
- An audit of stranded remote branches found no missing product code; only
  unreferenced append-only assessments remain on their branches.
- Ledger tests run from the repository root, because the closed executor is
  invoked as a module.
- [#339](https://github.com/BaryonOS/Autoference/pull/339) adds R02.2 owned
  attachment of the supervisor's own gated child to the prepared leaf, with
  fixture refusals. Its success path needs a delegated cgroup v2 parent.
- Project-owner decision: physical and hardware tests run last, after all
  software work, under separate authorization. The local accelerator is
  currently occupied by another workload.
- Next: the gated launcher role (the child waits for the start frame, then
  execs the verified runtime), then the benchmark and measurement chain.

## Unified recovery checkpoint · 2026-12-12 20:20 UTC

This section supersedes earlier queue positions and next actions.
Keep the integrated delivery order and acceptance register unchanged.

- Protected main `ceaab35fa84f5dedbe038f211166185d02b91a8a` includes
  #305 through #324. AutoQueue is enabled. Its App admitted
  [#324](https://github.com/BaryonOS/Autoference/actions/runs/49019785194)
  at `fa6bbe9` and all nine group jobs passed. #325 `822e8e6` and
  #326 `4a83e10` remain open. #326 depends on #325.
- Pushed [codex/unified-essential](https://github.com/BaryonOS/Autoference/commit/895a1d78dcdcab87a5ab37f149e13d122732cc8a)
  matches the installed build from `2b04895` by tree. It combines the
  protected runtime with #325, #326 at `a1fa79a` and #327 at `a87a02c`. The Linux keyboard probe verified
  private copy refusal, repair, original preservation, reuse, historical
  selection and Dutch restart on synthetic inputs. TS, 12 Node, 654
  workspace (nine ignored), 20 Tauri, two loopback TLS, 424 software
  (five skipped), progress, repository and publication checks passed.
  The unsigned same-host Debian rebuild pair, manifest, SBOM, isolated
  installation and removal passed. One earlier WebView close crash
  remains unexplained after four passing runs and twelve isolated
  close probes.
- #327 `codex/controlled-cpu-watch` at `742131d` includes #324 and #322.
  A second SQLite writer reproduced stale completion on the previous
  implementation. Expiry is now checked after reservation and under the
  controller lock. The 46 focused tests, 641 workspace tests (nine
  ignored), 20 Tauri, TS, 12 Node, 424 software (five skipped), progress,
  repository, Linux keyboard and offline IPC passed. The monitor uses
  injected samples in these tests. No launch or placement authority.
- #326 added saved selection without the external originals. Next
  verify the current #325 checks, finish recovery of interrupted model
  database creation and repeat the combined installed checks.
  Preserve independent placement,
  immutable runtime and model inputs and fail-closed monitoring before
  any launch. Real inference, quality and optimization acceptance, live
  provider access, hardware trials including ROCm, hosted authorization,
  signed packaging and independent platform evidence remain open.

## Earlier status and supporting evidence · 2026-12-12

Protected main `30af879572fe8fb4ff421c5b3f76152598d96c49` includes #305, #306, #308, #309, #310, #311, #312, #315,
[#301](https://github.com/BaryonOS/Autoference/commit/e16df26336e3a3916fc0995159e8fefb9e55cc3d)
and [#299](https://github.com/BaryonOS/Autoference/commit/eca19cdbeb2fc51e9a402d54d186c74839748b56).
One owner integrates all eleven tracks. Treat older assignments and next actions
below as history. Keep every acceptance clause in the [register](../progress.json)
and [roadmap](../ROADMAP.md). No score change.

### Active integration

- #311 `50b3e17` entered the queue at position 1 after twelve PR jobs.
  All nine protected jobs passed for group `91cd9da` including
  [native checks](https://github.com/BaryonOS/Autoference/actions/runs/48986271403)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48986271594).
  Protected main now includes Linux model, runtime and service inspection.
  Default refusal, local file consent and unknown compatibility remain.
- #307 `c4f1a7e` passed 43 package and 23 rebuild tests. Remap both
  configured and canonical Cargo paths after an alias regression. #314 `ab470bf`
  detected four synthetic PID injections after correction. #315 `61eddb9`
  verifies configured and effective CPU placement. A Windows fixture
  directory collision was reproduced with a fixed tick. An atomic sequence
  passed the isolated regression. Require fresh PR and group checks.
- Pushed `codex/unified-essential` at
  `c99d72cd7a3b9d063788fb95c19ff024cda14b3a` combines #307, #311,
  #313 through `2d0a6b0`, #314 through `469fe50` and #315. Locked
  suites (597 workspace passes, nine ignored, 20 Tauri passes), TS, Node,
  410 software tests (five skipped), progress, repository checks,
  fixed-path Debian pair, isolated installation, installed WebView and
  lifecycle probes passed. Unsigned same-host development package only.
- #313 `codex/essential-cpu-workspace` at `79be74c` reconciles all 18
  squash conflicts against `91cd9da`. An independent index and stable
  patch ID verified the original delta. The CPU estimate includes model,
  KV and workspace. Q8_0 requires reviewed Flash Attention support.
  Four Python/Rust vectors cover the 91 percent planning limit. Two
  regressions reproduce the need for the CPU guard reserve and five-second
  freshness limit. Optional runtime SHA-256 comparison, GGUF report field
  checks and limited failure diagnostics passed software checks.
  596 workspace passes (nine ignored), 20 Tauri passes, 398 software tests
  (five skipped), TS, Node, five browser fixtures, native WebView and
  offline restart and recovery passed after integration and after checking
  three-second samples against a two-second limit and six-second samples
  against the five-second guard ceiling with the same reserve.
- [#316](https://github.com/BaryonOS/Autoference/pull/316) `1738fd6`
  protects the reference incumbent and native inventory through source,
  history and range checks. Ten reference and 36 storage tests, synthetic
  SQLite cross-reader, 594 workspace passes (nine ignored), 20 Tauri,
  399 software tests (five skipped), TS, Node, five browser fixtures,
  WebView, offline restart, repository and progress checks passed locally.
  Counts remain unverified. No activation.
- #315 `61eddb9` entered position 1 and merged as `30af879`. The
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48989902893),
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48989902889)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48989902853)
  groups passed. #314 entered position 2 (group `c4a5064`), #318 position
  3 (group `a70c1aa`). Verify both merges before relying on them.
  Reconcile draft #317 `19681b4` against #315. #307 awaits review.
- #313 `f7ab57d` gives the language status its localized accessible name
  after the installed WebView intermittently exposed empty status text.
  Two installed checks failed after restart. A browser regression failed
  before the correction. Five browser fixtures and two native keyboard
  runs passed after it, including restart. TS, Node, both locked suites,
  offline recovery, software, progress and repository checks passed.
  Next rebuild the combined package with the correction and verify the
  installed interface. No physical validation, runtime launch, calibrated
  acceleration or live service approval.

### Earlier verification evidence

- Combined verification on `codex/unified-essential` at
  [4f8ad7f](https://github.com/BaryonOS/Autoference/commit/4f8ad7f7f81eb802d69a74af8ce09516e8c2561f).
  Recovered quality case-ID binding and deterministic stream timing from
  `f56bb22` while retaining a real stalled-stream case. #299 had a failed
  [earlier group](https://github.com/BaryonOS/Autoference/actions/runs/48962894534).
  Five fresh PR workflows passed after removal. Protected group
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48966719708),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48966719749)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48966719643)
  passed all nine jobs.
- [Monitor](https://github.com/BaryonOS/Autoference/actions/runs/48974539187)
  on protected main followed #306 `072e13c`.
  #306 handles delayed Openbox and diagnostic failures. Eight focused tests
  and native onboarding passed. #305 preserves Rust API and limits stale,
  unsupported and ambiguous evidence. Resolved nine review threads after
  fixes or regression checks. #305 and #307 `77375d4` require merged #306.
  #306 passed all twelve PR jobs and Graphify. Its isolation advisory did
  not reproduce on the exact head or any of six combined import orders
  without pyatspi. Protected admission at 12:22:33 UTC, position 1.
  Group `4fcc1fe54f2ab3d7b551780a04a06b0040610131` on `eca19cd` passed
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48973723700),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48973723777)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48973723710).
  Merged at 12:30:27 UTC. Both dependent PRs still reported pre-merge
  `baseRefOid`. Integrated protected main into each, preserving the
  dependency trailer. GitHub now reports `4fcc1fe` as base for #305
  `fc1761c` and #307 `bdb44d9`. Both Linux builds, locked suites,
  WebView, software and repository checks passed. Fresh PR CI required.
  Six follow-up threads on #305 addressed in `c2a8550` and the test
  tuple advisory in `fc1761c`. Keep CPU and accelerator timeouts separate.
  The
  [AutoQueue dry run](https://github.com/BaryonOS/Autoference/actions/runs/48966550679)
  classified all five together as external/untrusted or draft despite same-repo
  member evidence in the owner view. No credentials, permissions or automation
  changes in that run. Automatic admission was disabled. The same REST
  list and predicate accepted three current member PRs in the owner view.
  The original installation payload remains unknown.
- [#309](https://github.com/BaryonOS/Autoference/pull/309) `7ce352e` verifies
  live target ancestry and distinguishes bounded rejection reasons.
  Nine PR jobs and 32 focused tests passed. Admitted in position 1.
  Merged group `9ba134e` on `4fcc1fe` passed
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48976269813),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48976269835)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48976269850).
  [Dry run](https://github.com/BaryonOS/Autoference/actions/runs/48977020479)
  isolated association refusals. [#312](https://github.com/BaryonOS/Autoference/pull/312)
  `b01369e` requires fresh repository collaborator evidence for the same
  author twice when membership is unclear. Missing collaborator records
  withhold trust. All 35 offline tests passed.
  [#310](https://github.com/BaryonOS/Autoference/pull/310) `d9597d4` adds
  Git publication checks and both required software matrix invocations.
  Hooks, full history scan and 382 software tests including five skips passed locally.
  No live-service activation or CI settings change.
- [Earlier integration record](https://github.com/BaryonOS/Autoference/blob/7e4d10f2707d6c9a026146693e9dd0194d64900d/docs/development/essential-handover.md)
  retains each prior result and failure. H05.1 `d720a2b`, `a37f007` and
  `5cd25c5` connect [ordered GGUF inspection](../architecture/essential-local-model-observation.md#local-ai-ordered-file-inspection-on-linux).
  Fixed changed files after confirmation and the pinned split metadata
  layout after two failing Rust tests. Python and Rust agree on the digest
  of the 484-byte synthetic pair. `b59371f` and `9e4fc15` inspect an approved
  folder, runtime file or loopback service. The first HTTP fixture was invalid.
  Corrected it and observed one authorized GET and none on decline.
  `adf6f71` serializes inspections with the task controller.
- H02.1–2 `9b6d509`, `bff1d8c`, `c884f85` and `4e958c1` expose CPU features
  and topology, Linux accelerator GC versions, PCIe, node permissions, hwmon
  input counts and placement summaries. A local WebView test initially
  expected matching unknown NUMA codes to imply a shared node. Corrected
  the test to expect unknown (exit 1 then 0). No runtime binding, device
  I/O or admission.
- Ubuntu 26.04, Rust 1.100.1, Node 22.23.5 and npm 10.9.9 on `4e958c1`.
  `npm run build --prefix essential`, `node --test tests/*.test.mjs` (12),
  `cargo test --locked --manifest-path native/Cargo.toml` (582 passed, nine
  ignored), same command for `essential/src-tauri/Cargo.toml` (17), five
  browser probes, Xvfb native keyboard, offline IPC restart and SIGKILL,
  `python3 tools/run_tests.py` (387 run, five skipped),
  `python3 tools/progress.py --check`, `python3 tools/verify_repository.py`
  and `git diff --check` exited 0.
- #307's [fixed-path command](../architecture/essential-reproducible-build-evidence.md#local-double-build-development-package)
  produced two normalized Debian builds at SHA-256
  `856fb37f9027f6d5039252221fcce65aed8a0dcedc75a4f58a71655dd5ed8438`.
  Manifest, SBOM, isolated dpkg with host GTK/WebKit records, installed
  keyboard flows, same-version replacement, reversion, removal and purge
  with synthetic preferences passed (0). Disjoint-path ELF bytes differed
  on `8fee1f5`. No host install, signing or cross-builder claim.
- M04.1 `1d7458d` fixed a stale session writing all six test bytes and an
  undetected same-offset digest change. Both regressions failed (101) then
  passed. The same local gates as above passed with 586 workspace tests
  and nine ignored. Normalized Debian pair SHA-256
  `364ec6b7985a27c755aa3e4a9dd7f25ae3329f28dcf6c13d94cb49aa895ff87d`.
  [#308](https://github.com/BaryonOS/Autoference/pull/308) `f33bf29`
  isolates this fix against protected main. Local locked suites (555
  workspace with nine ignored, 14 Tauri), native onboarding, Python (368
  run, five skipped), progress and repository checks passed. Twelve PR jobs
  passed. Admitted 12:33:23 UTC in position 1. Group `5bbcb70` on `4fcc1fe`
  started [software](https://github.com/BaryonOS/Autoference/actions/runs/48974726728),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48974726778)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48974726716).
  Withdrew that group before merge during an attribution check. Public
  GitHub attribution remains permitted. Reconciled protected base in
  `217a77d`. Only new verification after removal counts for re-admission.
- Combined `4f8ad7f` passed the same local gates (586 workspace, nine
  ignored, 19 Tauri, 12 Node, five browser, 387 Python including five
  skipped), native startup, keyboard onboarding and isolated package
  lifecycle (0). Normalized pair SHA-256
  `09fc0daca41da11414c05bd159a9688f7f61eed25e1963734432f6a1fd9ad6c6`.
  P02.1-DEB-PATH-HYP-01 on `1d7458d` held remap arguments fixed over
  four builds. Both runs per path agreed on ELF bytes, paths differed
  (`78b3ce5c` vs `f2800d2b`). No raw Debian pair matched.
- Exclude earlier local packages from distribution. A Cargo path survived
  checkout remapping. [#307](https://github.com/BaryonOS/Autoference/pull/307)
  `f2b07b3` refuses that package. `e7cae34` passed two new builds,
  isolated installation, keyboard onboarding, lifecycle, SBOM, manifest
  and a separate path scan. The normalized package SHA-256 is
  `dcc9e24e534968e7817fd937f083cae83ed6a36d8a2b29c4119c83a7fa6b74af`.
  This Linux package does not include the desktop follow-up.
- Desktop branch `codex/essential-linux-integration` originally targeted
  [#305](https://github.com/BaryonOS/Autoference/pull/305) `fc1761c`.
  The original delta at `7607941` reproduces the combined tree at `a362015` except
  the separate #307 and #308 changes and this updated handover. Never
  submit the combined branch as a competing PR. The earlier assembled
  trees `96f2448` and `f56bb22` supplied application and test changes.
  Preserve the [older download records](https://github.com/BaryonOS/Autoference/tree/f56bb2234851cf5e3f27d8cd0802cfda821f3e30/docs/progress/assessments)
  and [optimization records](https://github.com/BaryonOS/Autoference/tree/7a586233cbc1562bdb12bb94c5fab9ffad60e457/docs/progress/assessments).
  Keep the ARM64 workflow experiment `9442622` and earlier build probes
  `85a279b`, `22379ff` separate from required workflows.
  Running Node before TypeScript generation failed (1). After the normal
  build, 12 Node, 582 workspace (nine ignored), 19 Tauri, five browser
  suites, 383 Python (five skipped), native onboarding, restart and
  outbox recovery passed (0). The hardware and model reports remain
  observations only.
- [#311](https://github.com/BaryonOS/Autoference/pull/311) draft integration
  `75b7e31f80d1c83c5279ef88120286ef165b6058` adds optional native per-file
  SHA-256 comparison. Linux synthetic single and split checks, mismatched and
  incomplete checksums, native restart, offline recovery and five browser
  suites passed. TypeScript, Node (12), locked Rust (582 with nine ignored
  separately, 20 Tauri), software (383 with five skips), repository and progress
  checks passed. A match establishes no provenance or runtime permission.
  [Monitor](https://github.com/BaryonOS/Autoference/actions/runs/48977535085)
  observed checks pending for #305, #307, #308, #310 and #312.
- [Combined package source](https://github.com/BaryonOS/Autoference/commit/57da09ff75a37dd16eec66207a0f4de6412c7958)
  includes #305, #307, #308 and #311 through `b9c2926`. Both fixed-path
  builds produced the normalized Linux development package SHA-256
  `64ef54481f9f4352e5ca41667a8e37f2d58cea69f196dd74d803f546aa5cefc3`.
  Manifest, archive checks, isolated dpkg root with host dependencies,
  launch and native synthetic onboarding passed. The wider marker scan
  found adjacent public strings in the executable. No independent rebuild,
  general release, clean OS installation or physical evidence.
- [#311](https://github.com/BaryonOS/Autoference/pull/311) now at
  `1d1af3925595c90371294e5b2348bee539ae1dad` projects dense llama Q8_0 KV
  bytes from authorized GGUF observations. Three Python reference cases,
  native keyboard selection, five browser suites, TS, Node, locked Rust
  (583 workspace, nine ignored, 20 Tauri), 384 software tests with five
  skipped, progress and repository gates passed. No allocation permission.
- #305 passed all twelve PR jobs and entered position 1 on `9ba134e`.
  Group `a9a6d87` started [native checks](https://github.com/BaryonOS/Autoference/actions/runs/48978356197).
  #308 `217a77d` passed all twelve fresh PR jobs including
  [packaging](https://github.com/BaryonOS/Autoference/actions/runs/48975554683)
  and re-entered position 2 at 13:15 UTC. The [Monitor](https://github.com/BaryonOS/Autoference/actions/runs/48979124261)
  confirmed both admissions and pending checks on #307, #310 and #312.
  Group `a743776` on `a9a6d87` started
  [native checks](https://github.com/BaryonOS/Autoference/actions/runs/48978698617).
- Desktop `be4afffd846cf0b6aea0e04709b080853e02b82b` rejects a proposed
  CPU total at or below the cache estimate for the plan's precision. The
  regression failed first (101). After the fix five preflight tests, Python
  parity, locked Rust suites (584 workspace, nine ignored, 20 Tauri),
  native keyboard, recovery, five browser suites and software checks
  (384 with five skips) passed. This remains provisional arithmetic.
- Protected #305 integrated in `a9a6d87` and #308 in `a743776`. All nine
  jobs passed on each group, including [#305 CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48978356185)
  and [#308 CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48978698623).
  #311 now targets main. Reconciled the squash against the original #305
  head and verified an identical desktop patch on both protected bases.
  At `3ce1f4ad3ac9b5ae1d1905ad6308c6ec214b19f8` both locked suites passed
  (588 workspace with nine separately ignored, 20 Tauri). TS, Node, five
  browser suites, native onboarding, restart, outbox recovery, 386 software
  tests with five skipped, repository, progress and privacy checks passed.
- Integrated Linux verification on `codex/unified-essential` at
  `764be14c22ddcda1ee5d024669c48002f71a52fa` combines #311 at `6a91a15`
  and #307 at `622c424`. All 394 software tests finished with five skips.
  Locked Rust, TS, Node, progress and repository gates passed. The two
  fixed-path Debian builds matched. The isolated package database install,
  installed WebView keyboard onboarding and lifecycle probes passed.
  This excludes independent builders, a clean OS install and release approval.
  The package review is addressed. #310 at `d9597d4` entered the protected
  queue at position one after all nine named PR jobs passed.
- #311 on `codex/essential-linux-integration` now includes the approved
  one-shot Linux memory comparison at `ef3729d90b6c81c403f3859572bedfedff5448e2`.
  The locked workspace (590 passed and nine ignored), 20 Tauri tests,
  TS, Node, 386 software tests with five skipped, five browser fixtures,
  native keyboard, startup, SIGKILL recovery and repository gates passed.
  An extra WebView check required a non-null comparison on a synthetic GGUF.
  Neither result authorizes execution or certifies available process memory.
- Review corrections at `61f44cdb095e83d9a3caa020bd21ae91dbb7e1db`
  preserve checksum selections, job snapshot compatibility and explicit
  consent. Unknown geometry and incomplete node checks now abstain.
  The new regressions first failed on both the Rust contract and a transient
  focus error. After correction, the 21 focused Rust cases, locked suites
  (591 workspace passes, nine ignored, 20 Tauri passes), 387 software tests
  with five skips, Node, TS, browser, native and restart probes passed.
  The WebView probe corrected a missing second checksum in the same dialog.
  #310 group `776641d74776376eccb49ada032b6459cc03319c` started
  [verification](https://github.com/BaryonOS/Autoference/actions/runs/48980731546).
- Next verify the #310 group and review the current #311 jobs. Recheck
  #307 and #312 against their published heads. After #312 merges, run the
  main-only AutoQueue dry run. Continue from approved model and runtime observations
  to bounded admission using the independent guard. No real inference,
  accelerator compatibility or scientific transfer is established here.

### O02.2 local learning and reuse

- #323 `242d6ae` on `codex/native-profile-recheck` extends the native
  database checks to the onboarding form. It refuses linked destinations,
  orphan helpers and unexpected schema objects. Both prior regressions
  failed before the fix. A disposable consumer compiled against the old
  and new preference implementations passed a bidirectional v1 read and
  save. The desktop keyboard save and restart, SQLite contract readbacks,
  611 workspace (nine ignored), 20 Tauri, TS, 12 Node, 420 software
  (five skipped), progress and repository gates passed on Linux.
  [All three native jobs](https://github.com/BaryonOS/Autoference/actions/runs/49012578762)
  passed on the preceding `06d2ca9`, including Windows. Repeat on this head.
  Main `45e489b` includes #319. Pushed `codex/unified-essential` at
  `fcc7d93` combines #323 `06d2ca9`, #324 `a8a3820` and #325 `0e72d81`.
  Its unsigned paired Linux build, isolated install, keyboard and removal
  passed. Next integrate the preference checks and verify the installed
  first-use form. All three PRs still require protected integration.

- #323 `a0da65a` on `codex/native-profile-recheck` checks directory
  components before probing for missing databases. Two generated SQLite
  readbacks, live WAL and linked ancestor regressions passed on Linux.
  The [Windows failure](https://github.com/BaryonOS/Autoference/actions/runs/49004923917)
  was at exclusive test directory creation. The same-tick fixture failed
  before the fix and passed after extraction on Linux. The Windows job
  must verify its native context. TS, 12 Node, 609 workspace (nine
  ignored), 20 Tauri, 420 software (five skipped), native desktop and
  offline restart passed. Main `45e489b` includes #319 and #322.
  Next integrate with #324 `a8a3820` and #325 after the API repair.

- #323 `4d61c03` on `codex/native-profile-recheck` unifies three SQLite
  read paths. Symbolic and hard link regressions failed before the fix.
  The Linux test now sees committed WAL data and refuses linked files.
  Both Python-generated SQLite readbacks passed. SQLite created the
  ordinary WAL and shared-memory files without changing database bytes.
  TS, 12 Node, 609 workspace (nine ignored), 20 Tauri and 420 software
  tests (five skipped), native WebView, offline restart, repository and
  progress checks passed. Trusted parent required. No Windows link-count
  guarantee, hostile directory protection or qualification claim.
  Main `00d4bd9` includes #321. [AutoQueue admitted #322](https://github.com/BaryonOS/Autoference/actions/runs/49003916992).
  Pushed `codex/unified-essential` at `974f56a` with the previous #323
  changes plus #319, #322, #324 and #325 (requires #319). Twelve isolated
  close probes passed after a prior Linux WebView crash of unknown cause.
  Next integrate this reader change and repeat the installed WebView test.

- Protected main `f9bf5fd06b6d3afc78cbd21839a028b45eb2e67e` includes
  #320 after all nine group jobs passed. AutoQueue is enabled. #322
  retains its #320 dependency. #319 passed twelve PR jobs and Rust
  scanning returned zero results for merge ref `9b3ca98`. #321 awaits
  review completion. Check current heads before relying on any PR result.
- #323 on `codex/native-profile-recheck` at `058c4ac` adds optional
  ordered model matching to historical analysis. In the actual Linux
  WebView, cancel withheld results, the latest mismatch blocked fallback
  to a matching older session and a match with no measurements reported
  insufficient data. Both the synthetic GGUF and SQLite file were unchanged.
  Five browser suites passed with English and Dutch checks at three widths.
  No live inference, current-device qualification or accuracy claim.
- Locked workspace and Tauri tests passed (608 with nine ignored and 20).
  The generated Python identity and SQLite checks also passed separately,
  as did TS, 12 Node tests, 420 software tests with five skipped, offline
  IPC and recovery, repository verification and progress consistency.
  Next combine this change with the pushed `codex/unified-essential`
  checkpoint `875f827a25610995dc5af000f76cc37eed0e5eb4`, verify the
  installed WebView and track fresh protected checks for #323.
- #323 `307859e` verifies a new invocation, pending state and completion
  for each of six malformed learning replies. Five browser probes, Linux
  WebView, offline restart, TS, 12 Node, 608 workspace (nine ignored),
  20 Tauri and 420 software tests (five skipped) passed. Keep the final
  deadline check and refuse a session with unknown evidence origins.
  Main `00d4bd9` includes #321. Next integrate this regression and #325
  `13a91d0` with the combined desktop at `9c26e20` and recheck admission.
- Protected main `11af634b284b3feab4e220bdc5dcf428f193b2f6` includes #313
  and #316. `codex/native-profile-recheck` at `62785a3` rejects ambiguous
  JSON and unrecognized origins during explicit analysis and CPU reuse.
  Two regressions failed before correction. All 32 focused contract checks,
  six storage checks, separately generated Python vectors and SQLite checks
  passed. The Linux WebView accepted a small synthetic history for inspection
  and rejected both conflicting source keys and an external category.
  No startup access to measurement payloads or new inference authority.
- TS, 12 Node tests, 607 workspace passes (nine ignored), 20 Tauri passes,
  420 software tests (five skipped), native onboarding, offline restart,
  progress and repository checks passed. The separate integrated branch
  [1714ddb](https://github.com/BaryonOS/Autoference/commit/1714ddb63fa19026cf6efe5117221ce099b4f05d)
  includes #322 through `0dd1658`. Its same-host Debian pair and isolated
  installed WebView passed. Next integrate the learning checks and #319
  transport correction, verify the protected gates and repeat installation.

### O05.1 review and integrated installation

- Protected main `91cd9da` includes #305, #306, #308 and #311. The
  [trusted dry run](https://github.com/BaryonOS/Autoference/actions/runs/48989113725)
  reached the merge-state check for #307, #313, #314, #315 and #316.
  None entered the queue in that run.
- Pushed `codex/unified-essential` at
  `a7cef36747914a88b69fad5b49e23cf8edbc1721` combines #307 `c4f1a7e`,
  #313 `bf38c9c`, #314 `ab470bf`, #315 `61eddb9` and #316 `1738fd6`.
  Independent tree comparison, locked Rust suites (601 workspace passes,
  nine ignored, 20 Tauri passes), TS, 12 Node, 416 software tests (five
  skipped), repository and progress checks passed. Fixed-path normalized
  Debian pair, manifest, SBOM, isolated installation, installed WebView
  and removal passed. Same-host unsigned development evidence only.
- [#316](https://github.com/BaryonOS/Autoference/pull/316)
  `codex/local-incumbent-integrity` follow-up `7fd8045` preserves explicit
  quarantine with malformed sources or broken history. No implicit
  replacement on stale evidence. Three reproduced failures now pass.
  Thirteen reference tests, synthetic SQLite readback, 594 workspace
  passes (nine ignored), 20 Tauri passes, TS, 12 Node, 402 software tests
  (five skipped), native WebView, offline restart, repository and progress
  checks passed. Inventory remains unverified.
- #316 `f49a796` excludes quarantined sources from explicit analysis and
  selected CPU reuse. Two tests reproduced acceptance before correction.
  The native Linux WebView recognized a synthetic session as too small,
  then refused it as incompatible after quarantine. All 38 storage unit
  tests, separate SQLite cross-reader, 596 workspace tests (nine ignored),
  20 Tauri tests, 12 Node tests, TS, 402 software tests (five skipped),
  keyboard and restart probes, repository and progress checks passed.
  This does not establish full native evidence digest parity.
  Next combine this head with #313 `ba76a6c` and repeat installation.

### M04.3 verified quarantine recovery

- #326 `5ed1025` recovered interrupted initialization of both private
  databases. Both regressions returned WrongSchema before the change.
  66 model tests, two loopback TLS cases, 638 workspace tests (nine
  ignored), 20 Tauri, TS, 12 Node, 424 software (five skipped), progress,
  repository, Linux keyboard and offline IPC passed. #325 was
  [automatically admitted](https://github.com/BaryonOS/Autoference/actions/runs/49021657408)
  at position one. Group `6279c5a` matches the local merge with
  protected `ceaab35`. Verify main before reconciling its squash.
  This tests synthetic interruption points, not physical power loss.

- #326 `b31a041` on `codex/owned-model-publication` reopens a saved
  copy through the native picker without an external source. Replaced
  parents previously survived the preview. The regression now passes
  with retained directories, file metadata checks and the shared budget
  and lock. The Linux WebView probe removed its own two external files,
  cancelled selection, then reopened and verified both private parts.
  64 staging and transfer tests, two loopback TLS cases, 636 workspace
  tests (nine ignored), 20 Tauri, TS, 12 Node, 424 software (five skipped),
  progress, repository, keyboard and offline IPC passed. Protected main
  reached `ceaab35` via #324. #325 `822e8e6` is still required. Next
  combine with the #327 freshness correction and test the installed
  build. No activation or live inference evidence.

- 2026-12-12 19:54 UTC. Protected main `59b8f5a` includes #305–323.
  AutoQueue remains enabled. #324 `fa6bbe9` awaits Graphify. #325
  `822e8e6` and dependent #326 were mergeable after conflict resolution,
  with fresh checks required. No queue admission inferred.
  Pushed `codex/unified-essential` at
  [d50632e](https://github.com/BaryonOS/Autoference/commit/d50632eff2e03e31cc4b2df7417996d49095ad83)
  matched protected main plus those changes through #326 `cb7bfca`.
  648 workspace tests (nine ignored), 20 Tauri, TS, 12 Node, 424
  software (five skipped), progress, repository, TLS, unsigned Debian
  rebuild pair, manifest, isolated installation, keyboard, Dutch
  restart and removal passed on one Linux host.
- #326 `94a2bdc` adds per-part native approval before discarding
  uncommitted private bytes. Locked preview refusal, cancellation,
  stale data and confirmed recovery passed with synthetic inputs.
  The GTK keyboard test verified refusal followed by explicit repair.
  63 staging and transfer tests, two isolated TLS cases, 635 workspace
  tests (nine ignored), 20 Tauri, TS, 12 Node, 424 software (five
  skipped), progress, repository, WebView and offline restart passed.
  Next integrate this delta, repeat installed verification and connect
  the CPU safety watch to the retained child. No live model downloads,
  inference, accelerator qualification, transmission or signed release.

- #326 `ffb7c5b` on `codex/owned-model-publication` incorporates
  #325 `822e8e6` and protected #323 `59b8f5a`. The real Linux dialog
  offers private copy on inspection only. The keyboard probe checks
  that the training dialog omits it. Both choices keep default refusal.
  The pending repair reserve checks remain in the publication path.
  Locally 62 staging and transfer tests, two isolated TLS probes, 634
  workspace tests (nine ignored), 20 Tauri, TS, 12 Node, 424 software
  (five skipped), progress, repository, native keyboard and offline
  restart passed. Hosted checks and #325 merge remain required.
  Next reassemble with #324 and add separate approval for interrupted
  private copies with bytes beyond their last checked prefix.

- Protected main `59b8f5a` includes #323 after
  [AutoQueue admission](https://github.com/BaryonOS/Autoference/actions/runs/49017098146)
  and nine successful group jobs. Pushed `codex/unified-essential` at
  `f6a1bbd` has the same tree as `dd40618`. The latter combined #324
  `fa6bbe9`, #325 `8173698` and #326 `6cfbe74` with historical selection.
  The unsigned Debian rebuild pair, manifest, isolated installation,
  installed WebView, Dutch restart and removal passed on one Linux host.
- #325 `4c42b8a` on `codex/recover-verified-shards` merges #323,
  preserves the two native selection probes, enforces reserve checks
  on pending repair and reports stops consistently. Both regressions
  failed before correction. Locally 55 staging and transfer tests,
  two loopback TLS cases, 627 workspace tests (nine ignored), 20 Tauri,
  TS, 12 Node, 424 software (five skipped), progress, repository,
  Linux WebView and offline restart passed. Synthetic models only.
  Next merge this head into dependent #326, verify the copy decision
  stays absent during training and check fresh hosted results.

- #326 `104a68c` on `codex/owned-model-publication` adds a separately
  approved private local model copy in the Linux GGUF dialog. The
  keyboard test covers refusal, wrong checksum, two-part publication,
  unchanged originals and reuse. Unsafe directories were refused in
  the initial probe. A dedicated private model root now passes without
  changing WebView storage permissions. 61 staging and transfer tests,
  two isolated TLS probes, 627 workspace (nine ignored), 20 Tauri,
  12 Node, TS, 424 software (five skipped), repository, progress and
  offline restart passed. No provider, hardware or inference evidence.
  At protected main `45e489b`, #323 is in a merge group at `59b8f5a`.
  #324 `fa6bbe9` is in pushed `codex/unified-essential` at `0619105`
  with 643 workspace tests passed. #326 depends on #325 `8173698`.
  Next reconcile the native selector with #323, ensure analysis cannot
  request copying, then repeat installation and keyboard verification.
  Interrupted uncommitted tails still require separate repair approval.

- `codex/owned-model-publication` at `b0fe72c` depends on #325
  `8173698`. The Unix adapter binds explicit prepare, rename, record
  and inspection to the staging locks, ordered observer and publication
  intent. Linux synthetic restart, partial gather, lock, ambiguous
  location, unsafe helper, altered bytes and extra entry checks passed.
  57 staging and transfer tests, two isolated TLS probes, the exhaustive
  caller, 623 workspace (nine ignored), 20 Tauri, TS, 12 Node, 424
  software (five skipped), Linux WebView, offline restart, repository
  and progress passed. No provider, physical durability or activation
  evidence. Protected main remains `45e489b`. AutoQueue is enabled.
  Pushed `codex/unified-essential` at `de5caca` combines #323 `61211ee`,
  #324 `a8a3820` and #325 `8173698` with both desktop probe changes.
  639 workspace tests and paired Debian builds, isolated installation,
  keyboard and removal checks passed there. Next verify the publisher
  in the combined app, reconcile the shared probe on protected merge
  and connect approved native model selection to the installation checks.

- #325 `14cd043` on `codex/recover-verified-shards` joins approved
  transfers to ordered observation. After an interrupted synthetic
  split transfer, the loopback TLS probe requested only the suffix
  of the second part. Cancellation prevented opening the next part.
  Two TLS probes, the exhaustive caller, 620 workspace tests (nine
  ignored), 20 Tauri, TS, 12 Node, 424 software (five skipped),
  progress, repository, Linux WebView and offline restart passed.
  No live transfer, installation of weights or inference was tested.
  Protected main `45e489b` includes #305 through #322. AutoQueue is on.
  #323 `61211ee` and #324 `a8a3820` passed native CI on three platforms
  and await review. The previous #325 head `0e72d81` and both changes
  are in pushed `codex/unified-essential` at `d04d633`. Its two Linux
  package builds matched and isolated install, keyboard and removal
  passed. Next integrate this worker, repeat package verification and
  bind the owned publisher to the existing publication intent journal.

- #325 `728dd7a` on `codex/recover-verified-shards` incorporates
  protected main `45e489b` (#319 merged). The original exhaustive
  BindingError caller failed with E0004 and now compiles unchanged.
  Complete-set recovery distinguishes lock contention from a manifest
  mismatch. Fifty-three staging and transfer tests, two isolated TLS
  checks, 619 workspace (nine ignored), 20 Tauri, TS, 12 Node, 424
  software (five skipped), Linux WebView, offline restart, repository
  and progress checks passed. Synthetic models only.
  Pushed `codex/unified-essential` at `f0b0f5c` includes the #324
  process changes and passed the same-host Debian rebuild, isolated
  installation, keyboard and removal checks. Next combine #323
  `06d2ca9` and this repair and check the fresh PR results.

- On protected main `00d4bd9`, `codex/recover-verified-shards` at
  `07011c3` accepts a fresh authorized ticket for already verified bytes.
  The former pending-only recovery returned a refusal. After reopening,
  the synthetic GGUF produced the same ordered publication key, retained
  its lock and preserved the journal generation. Tampering, cancellation,
  insufficient reserve and discarded records failed closed. No installation.
- Forty staging checks (two ignored), fourteen journal checks, both locked
  suites (614 workspace passes with nine ignored and 20 Tauri passes),
  TS, 12 Node, 424 software tests with five skipped, WebView and offline
  restart passed. Integration depends on #319. Next verify the combined
  transfer, restart and complete-set observation before atomic publication.
- Pushed `codex/unified-essential` at
  [cf6c1af](https://github.com/BaryonOS/Autoference/commit/cf6c1afdb3b1fc19c96fb779f638fd944e0e8f12)
  includes #322's corrected count and #324. The combined build passed
  621 workspace tests (nine ignored), 20 Tauri, TS, 12 Node, 424 software
  tests (five skipped), progress and repository gates. Same-host unsigned
  Debian pair, manifest, SBOM, isolated installation, installed keyboard
  checks, Dutch restart and removal passed. #322 needs reconciliation
  with the squash of #320. Neither branch is a protected release.
- #325 `dcf521e` addresses the [macOS fixture failure](https://github.com/BaryonOS/Autoference/actions/runs/49000253857).
  A linked temporary ancestor reproduced SQLite refusal on Linux. Discard
  now uses the quarantine's checked database path in the test. The negative
  checks, 614 workspace tests (nine ignored), 20 Tauri, TS, 12 Node, 424
  software tests (five skipped), native onboarding and offline restart
  passed locally. Verify hosted macOS and #319 before admission.
- Pushed `codex/unified-essential` at
  [cad5ed8](https://github.com/BaryonOS/Autoference/commit/cad5ed852cf00cc8d73fc02afe40728f5b835b95)
  joins #319 `0a614d3`, #322 `5121130`, #323 `c0b3afe`, #324 `8825ac4`
  and #325 `caf16f7` on protected `00d4bd9`. All seven histories passed
  publication checks. TS, 12 Node, 624 workspace (nine ignored), 20 Tauri,
  424 software (five skipped), both local HTTPS cases and repository gates
  passed. The unsigned Debian rebuild pair, isolated installation, installed
  WebView, Dutch restart and removal passed. #322 reconciled #320. One
  earlier WebView close on #322 crashed. Four serialized runs passed
  without identifying its cause. Recheck redirect deadlines on #319 next.
- #325 `6b13364` adds complete-plan restart observation. Synthetic ordered
  shards produced the original key and retained both locks. Missing, busy,
  cancelled or changed sets failed closed. Both snapshots must agree.
  Staging (41 passes, two ignored), journal (15), workspace (616 passes,
  nine ignored), Tauri (20), TS, 12 Node, 424 software (five skipped),
  native keyboard, offline restart, repository and progress checks passed.
  [Hosted macOS](https://github.com/BaryonOS/Autoference/actions/runs/49001179041)
  passed at `89be757`. Verify again on the current head.
- Combined `codex/unified-essential` at
  [9c26e20](https://github.com/BaryonOS/Autoference/commit/9c26e20261a4a9abab99481069fd2be44d965591)
  contains #319 `d9c2b6a` and #325 `89be757`. Both TLS tests, 624 workspace
  tests (nine ignored), 20 Tauri and all other local gates above passed
  including the unsigned Debian pair, isolated installation, installed
  WebView and removal. Main remains `00d4bd9`. Next integrate the set
  checks and test publication recovery before any install command.

### Integrated delivery order

**M04.2 and combined verification update (2026-12-12 UTC).** Protected
main `a70c1aa` includes #314 and #318. After all twelve PR jobs passed,
#307 `c4f1a7e` entered position 1 in group `22c24d6`. The
[main-only dry run](https://github.com/BaryonOS/Autoference/actions/runs/48991165069)
no longer reported a trust refusal on ready PRs. Verify group completion
and recheck #313 `ba76a6c`, #316 `83684cf` and #317 `03f063f` for admission.

- Pushed `codex/unified-essential` at
  [8cf71a6](https://github.com/BaryonOS/Autoference/commit/8cf71a624754655dbf4bee52435df4ebd3a9ad50)
  combines those four PRs on that main tree. TS, 12 Node, 605 workspace
  (nine ignored), 20 Tauri and 420 software tests (five skipped), progress
  and repository checks passed. Same-host fixed-path Debian pair, isolated
  installation, installed keyboard and Dutch restart checks twice, refusal of
  quarantined synthetic history and removal passed. Unsigned development only.
- `codex/journaled-transfer` at `aa81799` joins approved HTTPS transfer to
  locked native storage. Both local TLS cases passed with interrupted
  tail recovery and exact resume. TS, 12 Node tests, both locked suites
  (593 workspace passes, nine ignored, 20 Tauri passes), 398 software tests
  (five skipped), progress, repository, native keyboard and offline IPC
  recovery passed. Next bind the approved plan to a native controller and
  verify the public provider separately. No public model request, desktop
  download command, accelerator execution or live research service.
- #307 merged into protected main at `22c24d6`. All nine group jobs passed
  including [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48991812008).
  The [hosted dry run](https://github.com/BaryonOS/Autoference/actions/runs/48992874708)
  found #317 eligible. It entered position 1 in group `5017517`. Check the
  result before counting that integration. #313 and #316 await review.
- Pushed `codex/unified-essential` at `dce41ac` including #319 `a24f1cc`.
  Same-host Debian pair, isolated installation, installed WebView and
  removal passed. #319 follow-up `6d372a7` fixes a reproduced body-read
  error classification. Local TLS probes verified paced reads beyond one
  wait, stalled and truncated responses, and refusal of a digest mismatch
  on transfer and recovery. Locked suites, TS, Node, software, repository,
  progress, native onboarding and offline recovery passed. Next combine
  the reviewed change with the current desktop and repeat package checks.
- #319 `d873ebb` discards raw HTTP errors at the shared sending boundary.
  The isolated TLS diagnostic test reproduced destination disclosure with
  synthetic data, then passed with the correction. Both TLS cases, TS,
  12 Node, 593 workspace passes (nine ignored), 20 Tauri, 398 software
  tests (five skipped), native onboarding, offline restart, repository and
  progress checks passed. Verify the fresh CodeQL analysis before admission.
  Protected main `11af634` includes #313 and #316. Integrate with #320
  through #323 on the verified desktop branch after `1714ddb`.
- #319 `a97fc55` on `codex/journaled-transfer` fixes a reproduced redirect
  wait that reused time spent on a previous request. The two local HTTPS
  checks now pass including a shrinking redirect budget, paced reads beyond
  one wait, a stalled stream, truncated body and diagnostic redaction.
  TS, 12 Node, 593 workspace (nine ignored), 20 Tauri, 398 software (five
  skipped), native WebView, offline restart, repository and progress checks
  passed. The deadline remains cooperative. No provider or model contact.
  Protected main `00d4bd9` includes #320 and #321. Combined `cad5ed8` also
  contains #319 through #325 before this change and #325's fixture repair.
  Rebuild with both fixes and verify the hosted checks before integration.

| Dependency | Canonical implementation and remaining acceptance |
| --- | --- |
| F01–04, P01–02, U01–02 | Keep the locked Tauri build, real WebView and package gates green. Verify reproducibility and isolated installation, upgrades and removal. |
| H01–05, M01–06, R01–02 | Bind core hardware and runtime discovery to current resource evidence, model storage, verified GGUF acquisition, independent enforcement and restoration. Verify CPU and each [compute path](https://github.com/BaryonOS/Autoference/blob/caa7111511ed7b82c46091a66c80d53c7619e661/docs/architecture/essential-rocm-discovery.md) separately, including provider selection, translation, model formats, accelerator placement and fallback. |
| R03–06, U03–04 after admission | Connect the managed controller, owned transport, cancellation and restart to native chat, then verify physical reference and adapter behavior. |
| O01–07 with H/R/M, W01–08 in parallel | Preserve Python protocol and Rust contract parity. Connect guarded generated workloads, reference quality, comparable search, incumbent storage and rollback, then test performance, transfer and portable policy evidence. |
| C01–07, L01–04, S01–04 | Join the closed Cloudflare fixtures to the native cache, outbox, preview and withdrawal. Require privacy, rights and security review and explicit approvals before live participation or empirical trials. |
| P02–04 after target gates | Verify signed, source-bound artifacts and platform-specific lifecycle, accessibility, safety and physical acceptance. Keep native BaryonOS actuation separate. |

### Linux supervisor observations (2026-12-12 UTC)

- #322 at `8879aeb` excludes supervisor CPUs outside the allowed and
  reserved sets from projected capacity. Both excess-affinity cases failed
  before the correction. All 80 focused tests, 614 workspace passes (nine
  ignored), 20 Tauri passes, TS, 12 Node tests, 420 software tests (five
  skipped), native onboarding, offline restart, progress and repository
  checks passed. Synthetic masks establish no physical isolation.
  #320 and #321 merged through protected main `00d4bd9`. Reconciliation
  commit `1634f4b` retains the tested `ecf3241` tree with that main as
  its second parent. Next combine the corrected count and #324, verify
  fresh protected checks and repeat the isolated installation.
- #322 follow-up `332705b` checks the actual retained CPU plan against the
  prepared leaf before fresh sampling. All 97 focused tests, 613 workspace
  passes (nine ignored), 20 Tauri passes, TS, 12 Node tests, 420 software
  tests (five skipped), native keyboard and offline IPC checks passed.
  The earlier [combined tree](https://github.com/BaryonOS/Autoference/commit/f2d382ee2ae876e8f96b519d8d5bc622120e4bea)
  contains #319 through #322 at `9438a18`, `854f553`, `cd1ce9c`, `4d0994c`.
  Both clean fixed-path Debian builds matched locally. Isolated installation,
  installed onboarding, restart and removal passed. Unsigned development
  evidence only. Rebuild with the plan check and verify protected admission
  after #320. Launch and calibration remain blocked.

- By 16:09 UTC the [App admitted #313](https://github.com/BaryonOS/Autoference/actions/runs/48994469092)
  and [#316](https://github.com/BaryonOS/Autoference/actions/runs/48994682034).
  Both are now on protected main. The #313 group `dc302e5` passed
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48994535364),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48994535176)
  and [scanning](https://github.com/BaryonOS/Autoference/actions/runs/48994535250).
  The #316 group `11af634b284b3feab4e220bdc5dcf428f193b2f6` passed
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48994737297),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48994737249)
  and [scanning](https://github.com/BaryonOS/Autoference/actions/runs/48994737195).
- `codex/sampled-cpu-guard` at `bad4f0f` requires #320. It samples host
  resources between retained leaf checks. The cancellation regression
  failed before the additional check and passed afterward. Local results
  include 70 focused tests, 612 workspace passes (nine ignored), 20 Tauri
  passes, TS, 12 Node passes, 420 software tests (five skipped), native
  keyboard and offline recovery, progress and repository checks. No live
  delegated cgroup, inference, safety certification or physical acceptance.
  Next verify the combined package from `codex/unified-essential` after
  `4cb45ae`, check #319 through #321 and bind fresh post-hash capacity to
  the CPU plan before any future launch decision.

- `codex/linux-cpu-observations` at `7396a51` binds the planned CPU sets
  to stable supervisor affinity, retained scratch space and the highest
  reported CPU sensor input. The Linux tests use synthetic sensor
  trees, fake masks and disposable storage. The 42 focused checks,
  598 workspace passes (nine ignored), 20 Tauri passes, TS, 12 Node tests,
  398 software tests (five skipped), native keyboard and offline restart
  probes, progress and repository checks passed. No workload execution.
- Protected main `22c24d6` includes #307. #317 entered the queue at
  position 1, group `5017517`. Check the merge result. #313, #316 and
  #319 remain separate integration work. Next join the observations to
  #313 memory and pressure, measured swap deltas and #317 monitoring.
  Keep missing observations terminal. No accelerator or physical evidence.
- The combined #313 and #320 build failed on a private proc reader.
  #320 follow-up `08e2bb4` keeps the descriptor-based sensor reader
  independent. Exact EOF, overlength and invalid UTF-8 tests passed.
  The combined tree passed 611 workspace tests (nine ignored), 20 Tauri
  tests, TS, 12 Node tests, 420 software tests (five skipped), progress
  and repository checks. #320 separately passed 43 focused checks and
  the native keyboard and offline IPC probes. Verify the installed build.

## Objective and binding decisions

Deliver a nontechnical-user install → onboarding → existing AI discovery → evidence-based model recommendation → reuse/install → qualified configuration retrieval → supervised optimization → local AI workflow → approved collective participation. Rust portable backend, Tauri 2 native application, TypeScript/HTML/CSS presentation only, canonical Orbitaal styling/branding. No permanent Python runtime; the independent Python scientific engine, watchdog, CLI and schema remain intact. Share SQLite, scientific identity, compatibility and qualification contracts; never activate from unverified metadata. Retain qualified incumbents, negative results, protected exploration, content-based deduplication and rollback. Preserve existing MIT rights.

Essential owns application UX, discovery, model management, native supervision/optimization, local chat, application-side collective integration and packages. Hosted infrastructure, Cloudflare D1/R2/Queues, collective training/publication and the BaryonOS operating system are separate tracks. Follow [AGENTS.md](../../AGENTS.md), [native architecture](../architecture/essential-native-foundation.md), [ADR-002](../architecture/adr-002-collective-adaptive-optimization.md), [ADR-003](../architecture/adr-003-autonomous-workload-research.md), [ADR-004](../architecture/adr-004-mandatory-reciprocal-participation.md) and [CR-001](../architecture/reciprocal-research-participation.md).

## Merged application slices

| PR | Integration commit | Implemented and bounded |
| --- | --- | --- |
| [#16](https://github.com/BaryonOS/Autoference/pull/16) | `9895b03c61100ceb7ca887fd5f551278c27644ca` | Portable Rust/Tauri foundation and local status. |
| [#25](https://github.com/BaryonOS/Autoference/pull/25) | `1c2461614f43d0f6994cb782366090623ea5d6bb` | Includes #22; read-only SQLite inventory, bilingual presentation, hardware/resource distinction, bounded cache hints, local preferences, Linux startup/IPC. #22 is closed and must not be separately merged. |
| [#31](https://github.com/BaryonOS/Autoference/pull/31) | `534fb476c28c984cf567e536b249365d60b125dd` | Native scientific identity/projection, qualification and Python-generated comparison tests; not an activation path. |
| [#32](https://github.com/BaryonOS/Autoference/pull/32) | `ed94d21a450850650c18d63f63086bf1d757008e` | Bounded fixed-loopback Ollama, LM Studio and OpenAI-compatible metadata inspection; offline Hub metadata parser. No verified recommendation or execution. |
| [#34](https://github.com/BaryonOS/Autoference/pull/34) | `3cded962fdc596395b4a3589d4a29cc17d03a935` | Locked unsigned Debian, MSI, macOS app development packages, release binary settings, Linux extracted-package window smoke and overhead probe. |
| [#37](https://github.com/BaryonOS/Autoference/pull/37) | `cb887d3b1e250df7bd22bf30beda3f61b810cd6b` | Evidence-gated Rust advisor policy; six regression tests; all eight current-head CI checks passed. Not yet connected to runtime/UI or verified model acquisition. |
| [#38](https://github.com/BaryonOS/Autoference/pull/38) | `f4e7e13787d9da6d274eddae73d8fd47bbee044c` | Bounded local provider-reported characteristics and bilingual Orbitaal inventory. Two regression tests; eight current-head CI checks passed. Not qualified compatibility evidence. |
| [#39](https://github.com/BaryonOS/Autoference/pull/39) | `2c60378628616925e07f0ec0c806e8c4b68181af` | Bounded native GGUF inspection and ordered content identity; eight checks passed on final PR head `7437eaeef5f74effc429ea8bdebf83d038a42126`, CodeRabbit skipped. Not admission or immutable snapshot proof. |
| [#40](https://github.com/BaryonOS/Autoference/pull/40) | `289ef78e89edc32fed185b43ba9a7c4bc9e70b00` | Public Hub request preview and explicit one-use authorization marker, bounded offline metadata projection; initial head had eight successful checks. No transport, TLS or recommendation. |
| [#41](https://github.com/BaryonOS/Autoference/pull/41) | `fb8a36f71ae02bbd378a725225b3925edf74e116` | Approved ordered local GGUF handles, bounded topology checks and scientific digest observation. Final head `ee70444af31f6b254de19278c54bfb57919a6b92` passed eight checks and all three merge-group workflows; no immutable snapshot or activation proof. |
| [#43](https://github.com/BaryonOS/Autoference/pull/43) | `ea39bf474c53873f085eeda2cf417d98fc9f9885` | Authorized bounded desktop public catalogue TLS; isolated fixture evidence; eight final-head checks and three merge-group workflows succeeded. No production network activation. |

Separate track: [#33](https://github.com/BaryonOS/Autoference/pull/33), merged at `64f53d586afb8fc80df0cd45c83f69f960d97b89`, provides a closed fixture-only collective lifecycle and Rust wire interoperability; [contract ledger](../architecture/collective-closed-loop.md). Do not duplicate its backend or mistake synthetic fixtures for actual participant data.

## Latest verified package and CI evidence

PR #34 head `7c0afbe3c6aca3b76d4b0629d40dca65af59142c` integrated the preceding main. All 11 listed check runs succeeded: three native, three package, two Python verification, two CodeQL analysis jobs and aggregate CodeQL. All four workflow runs succeeded. Seven required contexts from the active Protect main ruleset and CodeQL were satisfied; no unresolved review threads; regular protected squash merge succeeded. Evidence: [package workflow 48126373692](https://github.com/BaryonOS/Autoference/actions/runs/48126373692), [native 48126373620](https://github.com/BaryonOS/Autoference/actions/runs/48126373620), [research verification 48126373441](https://github.com/BaryonOS/Autoference/actions/runs/48126373441), [CodeQL 48126373552](https://github.com/BaryonOS/Autoference/actions/runs/48126373552).

Latest packaging log measurements (not the older b0436ef checkpoint):
- Linux amd64 Debian 4,536,252 bytes; release executable 11,282,296 bytes. Extracted package window visible after 1.458 s; three observed processes, RSS 539,344 KiB, PSS 362,560 KiB, CPU 3.49% of one core over 2.008 s shortly after startup. RSS may double-count shared pages. CPU sample is not a settled idle benchmark.
- Windows x64 MSI 4,702,208 bytes; executable 12,982,272 bytes. Package structure only, no installation/startup test.
- macOS app 10,120 KiB on disk, executable 10,351,200 bytes; valid Info.plist and executable. Architecture-specific launch and installation not established.
- No release signing, distribution, physical inference, optimization or physical safety established by these jobs. No production research transport. Linux real WebView IPC exercised by native CI, distinct from release package window mapping.

## Work in progress and ownership

#26–29 and #35 are separate merged dependency updates. C5 #41 initially failed locked Tauri checks because its local contracts package entry was absent; the corrected head passed, as did the protected merge group. C6 #43's read-only temporary resolver run [48147267994](https://github.com/BaryonOS/Autoference/actions/runs/48147267994) generated the two lockfiles and passed isolated TLS fixtures; its temporary workflow was removed before integration. C6 reconciled head `d033185331656cbd8825b26e75cfb3d1a6287133` passed eight checks and all merge-group workflows ([native 48150666091](https://github.com/BaryonOS/Autoference/actions/runs/48150666091), [research 48150666034](https://github.com/BaryonOS/Autoference/actions/runs/48150666034), [CodeQL 48150666109](https://github.com/BaryonOS/Autoference/actions/runs/48150666109)). This does not establish a live provider request or package support.

- [#44 C7](https://github.com/BaryonOS/Autoference/pull/44), `essential/c7-pinned-model-staging`: pinned manifest, storage/authorization checks, one-use artifact staging and readback verification. Original head `8d031fad6d22778dc0760b388d6bac94d57c89b9` passed eight checks. Later refinements bind a versioned domain-separated complete-plan digest (independent Python vector), select exact public revision GGUF metadata requiring matching LFS and file sizes and SHA-256, and emit synchronized incrementally read-back verified prefix checkpoints. This reconciliation preserves C5/C6 locks and adds only the existing pinned sha2 edge, extends the C6 TLS transport to separately approved public revision metadata (1 MiB cap; selected names stay local), extends the isolated TLS fixture, and makes changed dependency manifests/locks trigger existing package verification. Actual new-head checks and package results are required. No live provider request, path acquisition, artifact download, journal binding or installation.
- [#45 C8](https://github.com/BaryonOS/Autoference/pull/45), `essential/c8-model-staging-journal`: app-owned SQLite checkpoint journal with generation-checked resume and non-destructive discard. Reconciled head `9b494db097525109576bfdf5082e7145289626db` CI was in progress at last observation; reconcile after C6/C7. No research database modifications or file deletion.
- #42 is separately owned CI automation; do not duplicate or modify that track.

## Remaining implementation, in dependency order

1. **Model Advisor:** native evidence model and conservative ranking/abstention, use declared requirements plus hardware and transient resources; normalize actual model task/language/modality, representation, storage, runtime and qualified performance/uncertainty. Prefer a compatible installed model. Extend public Hugging Face and Ollama catalogue access with explicit, minimal, bounded, documented requests and verified transport; do not send local inventory, hardware, preferences, prompts or user identifiers. No recommendation based on unverified names or sizes alone.
2. **Model management:** explicit download authorization, pinned revisions and verified digests, storage checks, bounded progress/cancel/resume, deduplication, safe installation and non-destructive removal. No repository code execution or silent system installation.
3. **Runtime and independent safety:** reviewed native adapters and independent owned-process enforcement; reserve, thermal/pressure telemetry, identity, deadlines, cancellation, fail-closed missing evidence. Linux cgroup-equivalent evidence and separate Windows/macOS/mobile guarantees. No physical tests without authorization.
4. **Optimization:** source-lineage evidence re-verification, current compatibility, reference, exploratory deduplication, bounded adaptive search, mandatory quality/safety, incumbent preservation and transactional promotion, reversible activation and recovery.
5. **Local AI:** selection, streaming/cancellation, privacy, resource and execution-location status, controlled shutdown and actionable errors; no terminal required.
6. **Collective application client:** versioned compatible lookup, verified snapshots, complementary suggestions, contribution preparation/validation, participation/withdrawal, bounded pending data and offline recovery. Closed synthetic staging only until reviewed approval; no production transmission or enforcement.
7. **Platform completion:** explicit architecture evidence for Linux and Windows x86-64/ARM64, macOS Intel/Apple Silicon, Android/iOS/iPadOS, ChromeOS supported environments and future native BaryonOS. Verify native lifecycle, permissions, thermal/memory/storage and installation separately. No store publication or developer memberships without authorization.

**Exact next action:** verify the reconciled #44 head including new TLS fixtures and unsigned packaging, and #45 current-head checks; integrate through protected review and merge queue without dropping either change. Bind the staging prefix callback to the local journal, implement trusted private file ownership/acquisition, pinned artifact transfer and installation recovery; then connect actual compatibility evidence and the advisor UI. Preserve all remaining implementation and release gates.

**R04.1 checkpoint, 2026-12-10:** [#188](https://github.com/BaryonOS/Autoference/pull/188) merged through the protected queue as `6292448419cc77ee84d9daf0ac5525b28592934c`. Essential now registers one process-lifetime native task controller. The bounded status projection is available to native Rust callers. The reviewed renderer permissions remain at the existing baseline. See the [R04.1 handover](track-r-r04.1-managed-status-handover.md) for exact-head and merge-group evidence and the remaining renderer review and guard-backed lifecycle work.

## Verification and release gates

Run the locked native workspace tests, locked Tauri build/check, TypeScript compilation, engine-generated cross-language fixtures and real Linux startup probe using [native CI](../../.github/workflows/essential-verify.yml); verify required contexts on the actual PR head. Use the existing packaging workflow for package-affecting changes; distinguish generated package, startup, inference, optimization and safety. Keep routine CI software-only. No branch protection bypass, force push or concurrent duplicate PR. Continue independent work while checks are pending, record actual results, and update this ledger.

No ordinary code implementation requires new maintainer authorization. Genuine gates: physical testing on authorized hardware; production licensing/rights, legal/privacy/ethical/security and scientific review; separately approved research transmission/restrictions; signing and paid store accounts if required. Current desktop aggregate hardware/provider data and short package probes do not establish native safety. Local compile tools were unavailable in the takeover chat (no Rust toolchain, GitHub DNS unavailable in its isolated shell); GitHub connector read/write and Actions evidence were available. Treat this as session-specific, not a repository defect.

Do not collect actual app usage, personal content, prompts, device identifiers or identifying fingerprints. Do not claim unattended work after the execution session ends.

## C8 staging journal checkpoint (2026-12-08)

- Observed main `fb8a36f71ae02bbd378a725225b3925edf74e116`: C5 #41 is merged after all eight current-head checks and all three merge-group workflows succeeded. #28 is merged separately.
- [#43 C6](https://github.com/BaryonOS/Autoference/pull/43) at `d033185331656cbd8825b26e75cfb3d1a6287133`: reconciled TLS lock graph; eight checks passed, merge-group native workflow [48150666091](https://github.com/BaryonOS/Autoference/actions/runs/48150666091) in progress at observation.
- [#44 C7](https://github.com/BaryonOS/Autoference/pull/44) at `5ed68dfbfca27f48dcd7598083d1e4364090a5fb`: original head passed eight checks; newer complete-plan identity, exact pinned Hub metadata and synchronized readback-prefix checkpoint additions are not yet verified. Resolve shared lock/manifest/handover changes against merged C6; current branch conflict prevents PR workflows from starting. No live transfer or installation.
- [#45 C8](https://github.com/BaryonOS/Autoference/pull/45), `essential/c8-model-staging-journal`: separate local AUMJ SQLite v1 schema, approved begin/resume, CAS generations, strictly increasing exact durable-prefix checkpoint, verified-bytes completion and non-destructive discard. Six synthetic tests; this branch is reconciled with merged C5, no current-head CI evidence yet. The future trusted caller must provide an app-owned private path, exclusive file ownership, complete-plan digest and independently verified readback. The journal stores no file paths, user/device IDs or research data; it cannot authorize runtime, delete files or assert immutable provenance.
- Exact next action: verify #45 independently, integrate #43/#45 through protected checks and queue in a conflict-free order, reconcile and test #44, then bind the staging callback to the journal and establish trusted private file acquisition and pinned download transport. Do not duplicate #42 CI automation or external research service work.


**L02.2 offline outbox checkpoint, 2026-12-10.** Essential's native
startup now owns a one-slot SQLite outbox for an explicit closed
debug fixture. The existing local knowledge command exposes status.
See the [Track L participation handover](track-l-participation-handover.md)
for the scope, restart and withdrawal checks, and operational gates.

**L01.2 offline cache clock.** The fixture cache refreshes local wall
time on each verification, bounds it with elapsed time, and falls
back when a clock moves backward. See the [Track L cache handover](track-l-fixture-client-handover.md)
for the signed regression and remaining production trust limits.

## ROCm / HIP discovery continuation (2026-12-11)

- Reconciled source base `b7961c62977b331c0b89522b49a3a0d1fe23ed7a` and
  [hosted Monitor #466](https://github.com/BaryonOS/Autoference/actions/runs/48861823772).
  Open #299, #301 and #304 retain their ownership; none supplies ROCm discovery.
  Work is isolated on `codex/essential-rocm-discovery-20261211`.
- Added bounded native Linux/Windows HIP runtime, ROCm tool and llama.cpp HIP
  backend file observations, an additive projection through the existing runtime
  inventory command, and English/Dutch presentation in Local AI. No paths or
  device IDs leave discovery; no binary is loaded or executed. The existing nine
  renderer commands and CPU-only admission policy are unchanged.
- Local software verification: 22 discovery tests, two tests of the actual JSON
  projection, TypeScript compilation and four frontend contract/status tests
  passed. A separate read-only review found one misleading completeness label
  for unknown observations; the corrected label has a regression test. These
  checks do not establish physical support, GPU execution or protected merge.
- See the [ROCm inventory contract](../architecture/essential-rocm-discovery.md)
  for count bounds, unknown/absent distinctions and the remaining R/H/F runtime
  requirements. Do not describe this as an operational ROCm inference backend.
- Exact next action: verify this head using native/software/CodeQL and applicable
  package jobs, address actual review findings, and use the protected queue when
  eligible. Include this change in the isolated consolidated development build;
  record its exact source and actual package results. Production ROCm launch,
  selected-device verification, GPU safety and physical validation remain open.

### ROCm review follow-up (2026-12-11)

Initial source `0f61f78bff8ed31b5e8f51efe5250033205e77a8` passed all four
applicable PR workflows: [software](https://github.com/BaryonOS/Autoference/actions/runs/48863540890),
[native](https://github.com/BaryonOS/Autoference/actions/runs/48863540973),
[packages](https://github.com/BaryonOS/Autoference/actions/runs/48863540962) and
[CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48863540974).
Review identified an empty configured ROCm root being treated as a relative
location and outdated PATH-only section wording. The follow-up treats empty
roots as unset, retains unknown for nonempty relative roots and corrects both
languages plus the fallback HTML. The suggested removal or increase of the
library-enumeration limit is not adopted: uncommon filenames beyond it remain
unknown, with existing truncation regression coverage. No false absence or
compatibility claim is introduced. Fresh exact-head checks and protected
integration remain required for this follow-up; prior checks are not relabeled.
The focused local discovery run passed 23 tests, including the new Linux/Windows
empty-root regression; TypeScript compilation and the progress check passed.

### H02.2 PATH and WebView follow-up · 2026-12-12

On #305 from `0729a5c`, relative and empty PATH entries now consume the same
bounded slots as in desktop discovery without affecting results for absolute
locations. Explicit relative HIP roots still prevent negative observations.
Ubuntu 26.04 x86-64 locked Rust workspace (560 passed, nine ignored),
Tauri debug build, TypeScript build and four Node ROCm presentation tests
exited 0. The isolated Xvfb onboarding probe verified the synthetic HIP file
status in English and Dutch through the native WebView and the disabled GPU
execution notice. No runtime was loaded. Recheck protected CI and integrate
with the other recovered changes before building the next package.

### H02.2 compute files · 2026-12-12

From #305 `518fb3e`, Local AI displays the [desktop file matrix](../architecture/essential-rocm-discovery.md#additional-local-compute-files)
and separates GGML modules, NPU components and translation layers. Local Linux
locked Rust workspace (561 passed, nine ignored), TypeScript, seven Node tests,
locked Tauri build and isolated native onboarding exited 0. Keyboard checks
matched synthetic HIP, Vulkan GGML, libtpu, ONNX Runtime and QNN HTP observations
to their labels, switched to Dutch and reopened SQLite choices. Windows and
macOS file layouts were simulated. No hardware support was qualified. Rebuild
the integrated package with the #306 X11 fix, then bind reviewed executables
and actual devices to independent supervision before testing inference.

### H02.2 Linux device observations · 2026-12-12

From #305 `750f025`, Device now displays the existing bounded Linux interface
snapshot without correlating independent inventories by position. Local locked
workspace tests (563 passed, nine ignored), 14 Tauri tests, TypeScript, eight
Node tests, native build and Xvfb onboarding exited 0. An extra local AT-SPI
check observed the kernel driver and pool labels in a real row. No identifiers,
runtime selection or accelerator use. Next verify packaging and independent
resource and runtime bindings. Keep the CPU reference isolated.

### H05.1 service inventory refresh · 2026-12-12

From #305 `caa7111`, reproduced three stale service cards after device
refresh. The renderer now invalidates outstanding replies and checks the
[metadata contract](../architecture/essential-model-shortlist.md#refresh-and-service-metadata-integrity).
Five sandboxed Chrome fixture suites, eight Node tests, TypeScript, locked
Tauri build and isolated Linux WebView onboarding and restart exited 0.
No live provider, model inference or physical validation. Rebuild the
combined Debian package and verify the installed executable. Keep #306
as a prerequisite for protected integration.

## 2026-12-11 — Consolidated executable development snapshot

The requested application snapshot starts from observed main
`b7961c62977b331c0b89522b49a3a0d1fe23ed7a` and includes the exact open
development heads #299 (`4af44a1e318e612011fbaaeab1a9f0ff0eb7dc13`) and #301
(`6a5bfd4feab1732bfd249539047655b1c3793c45`) through ordinary merges on
`codex/essential-consolidated-app-20261211`. This is a separate build source;
it does not claim that either original PR has completed protected integration.
Older diagnostic branches and historical squash-integrated work are not merged
again. The snapshot also corrects the case-label fixture coupling and the
guarded-runtime fixture's startup/deadline timing race, without expanding
production runtime or renderer authority.

The existing package verification workflow now retains explicitly requested
manual development downloads after its platform checks succeed. The
[development build guide](essential-development-build.md) describes the exact
package selection, source/target receipts, checksums and remaining limitations.
The app's reviewed nine-command boundary is unchanged. Current usable functions
include bilingual onboarding, preferences, hardware/runtime/cache inventory,
explicit local-provider metadata discovery and model hypotheses, local research
inventory, and historical learning. Inference, automatic optimization, model
installation, profile activation and production research transport remain
unfinished application workflows.

Initial local verification compiled the locked TypeScript presentation and
passed the four renderer-boundary tests. Local full software checks exposed
environment limitations in isolated dpkg ownership changes; native workspace
execution exposed unavailable Unix-domain socket binding in two existing model
discovery fixtures. These are recorded negative local observations, not waived
checks. The final consolidated source must complete the existing hosted software,
native and package workflows before an executable download is described as
verified. No physical model execution or production service activation is part
of this snapshot.

## 2026-12-11 — Verified snapshot downloads and packaging review follow-up

The immutable consolidated build source
`96f2448519dd9d936b46aa3e11b44639e90756b1` completed the hosted
[package workflow 48778034514](https://github.com/BaryonOS/Autoference/actions/runs/48778034514)
on Linux, Windows and macOS, the
[native workflow 48778204649](https://github.com/BaryonOS/Autoference/actions/runs/48778204649)
on all three platforms, and the
[software workflow 48778454043](https://github.com/BaryonOS/Autoference/actions/runs/48778454043)
with fallback and Optuna. These results belong to that snapshot, not to the
subsequent packaging-only PR #304 head. The original #299/#301 integration status
and required protected PR/merge-group checks remain separate.

The concrete downloaded platform archives were checked against their workflow
artifact digests and their contained checksum lists. ELF, PE and Mach-O headers
confirmed the reported Linux x86-64, Windows x86-64 and macOS ARM64 architectures.
The delivered archive digests are:

| Archive | SHA-256 |
| --- | --- |
| `Autoference-Essential-0.1.0-Linux-x64-20261211.zip` | `97f221aa4343e02e525b203ac3d8054ec2f933845fd4f6246620e9373f7f81d2` |
| `Autoference-Essential-0.1.0-Windows-x64-20261211.zip` | `c1786931425165ca98f1926950e2fec8cb2f11392de05eb1a56ba50655ba54d4` |
| `Autoference-Essential-0.1.0-macOS-arm64-20261211.zip` | `bdcd529cbaadfa332ad26a13049ef45aaf12d062dc053bb91e4503c5ad397585` |

The Linux release executable extracted from the Debian package displayed its
window under the Ubuntu 24.04 runner's virtual display. Separate native Linux
checks passed actual webview IPC, onboarding and preference recovery. The
isolated package lifecycle preserved synthetic user assets. Windows/macOS
evidence establishes builds and package structure; installer execution and
application startup on those platforms remain unverified. The Linux repeat
build produced unequal package and executable bytes; bit-identical
reproducibility remains unestablished. The Linux evidence archive preserves that
negative result and the manifest, build-input SBOM and test-signature evidence.
No production signing, physical inference or complete optimization workflow is
claimed.

The packaging review follow-up requires a clean Git index and working tree,
including nonignored untracked inputs, before collection and before emitting a
receipt. The current TypeScript-generated JavaScript filenames are explicitly
ignored as build outputs. Regression tests cover unstaged, staged, offsetting
index/worktree edits, untracked source and a source change during copying.
Source cleanliness cannot prove that a stale binary came from HEAD; the fresh
hosted checkout and build steps provide that context. This follow-up does not
relabel or replace the already-built snapshot and downloads. Its own current-head
verification, review resolution and protected integration remain required.


### Packaging review follow-up (2026-12-11, second pass)

On PR #304, a missing required package directory or executable now raises a
consistent validation error; other I/O failures remain distinct. All 16 local
synthetic collector tests passed, including Windows executable and macOS app
executable refusal with incomplete-output cleanup. A collector source check
intentionally excludes ignored build outputs: rejecting all such outputs would
reject every valid build. The existing receipt/README limitation remains
explicit: source cleanliness does not authenticate preexisting binaries. The
fresh hosted checkout, build and verification steps provide that context. This
is the reasoned disposition of the ignored-output review finding, not a new
provenance guarantee. Exact-new-head CI and protected integration remain pending.

## Generated Tauri output collection recovery (2026-12-11)

- PR #304 merged at `4f6e5024a7d9dd581e04bcdbd91f4cc646dc196a`.
  The separately dispatched consolidated source
  `32fbbad0e2a67ef7d580dbfbfe8d445663a945e8` failed collection on all three
  platforms in [manual package run 48864468669](https://github.com/BaryonOS/Autoference/actions/runs/48864468669),
  after platform build/verification steps succeeded. Its generic collector
  error did not expose a cause; preserve that negative observation.
- Source review of pinned [tauri-build 2.8.0](https://docs.rs/crate/tauri-build/latest/source/src/acl.rs)
  and [tauri-utils 2.11.0](https://docs.rs/crate/tauri-utils/latest/source/src/acl/build.rs)
  established a concrete mismatch: the reviewed nine AppManifest commands
  generate nine `permissions/autogenerated/<command>.toml` files in the source
  tree. They were neither tracked nor ignored, so the clean-source check refused
  normal generated output. These nine exact filenames are now ignored; no whole
  permission directory or unknown command is exempted.
- The collector retains both clean-source checks and emits the closed diagnostic
  `source_checkout_dirty` for this failure, without exposing local paths or
  filenames. Other errors retain the previous generic diagnostic. This does not
  authenticate preexisting binaries or weaken the documented fresh-build
  provenance requirement.
- All 18 local synthetic collector tests passed. New regressions use the actual
  ignore rules, allow the nine generated files, refuse unknown/manual permission
  files and check the actual CLI's path-free failure. Progress and whitespace
  checks passed. A fresh exact-source manual three-platform package run is still
  required to verify the real collector and downloads; routine PR packaging
  alone does not execute this manual-only step. No physical GPU execution.

## O04.1 protected CPU reservations · 2026-12-26

`codex/protected-reservation` at `da7afb63` adapts the retained reservation
work to the shared CPU admission checks. The planning interface requires
complete prior history and the current artifacts. Failed screens consume
their reservation and cannot authorize final validation. All 516 core
library tests passed on Linux with a private runtime directory. Protected
integration is pending. Before live use, verify O03.1 and connect a complete
attempt snapshot and independently guarded execution.

### Restoring a measured choice (O05.1)

A restart checks the recorded model and runtime identities, context and candidate
sequence and replays the cold and warm rounds with the original decision rule.
An inconsistent comparison is dropped while independently reopened files remain
available. A saved context without measurements stays a recall only. This check
establishes internal consistency, not authenticity or current hardware performance.

### Storage bounds on restart (O05.2 and O02.2, 2026-12-27)

On `codex/remembered-limit`, e34e3c0b checks the same 64 KiB limit before
saving and while restoring. An oversized save leaves the prior file intact.
The direct historical CPU contracts in 82bb111e now use the same positive
signed experiment IDs as SQLite. The combined Linux run passed 242 storage
and 65 contract tests with four ignored. Synthetic boundary tests cover the
last accepted value and the first rejected value. Next, verify the protected
package and native checks, including Windows file replacement. These checks
do not establish live inference performance.

### Saved choices after restart (O05.2)

When a measurement is unavailable or the last session only recalled a choice,
the desktop looks up the current saved context for the reopened model and
runtime in SQLite. A prior undo takes effect even if the session file is stale.
The recalled choice offers no measured improvement or activation authority.

### Measurement deadline (O04.2)

The desktop checks the reply time for a single measurement and every
comparison run, including the last one. A late success produces no result.
Cancellation and teardown failures retain their own messages. This check
does not bound the time required for safe cleanup.

### Portable CPU reserve (H03.1)

The Linux topology reader and Windows affinity masks use the MIT
`native/cpu-reserve` library. Its `no_std` planner requires an allocator.
Every allowed logical processor must be in exactly one physical core.
Cache groups guide placement. Local processor IDs stay within the host.
Only the runtime supervisor can apply and verify a placement.

Both locks add the same local package and the core dependency. External
resolution is unchanged. The source guard permits only this exact local
edge. A bare-target build proves compilation, not execution on another OS.

### Load between reference runs (H03.1, 2026-12-27)

In #504 (`codex/reference-load`, 013c0067), the desktop samples aggregate
processor time between runs. A measured load above 100 per mille remains
advisory. Missing or inconsistent readings stop the comparison before the
next step. Existing boolean callers get a conservative busy result.
`load_above_v1` requires fresh total and idle counters over the same
processors and time unit. The caller must establish those conditions.

Local checks passed for 19 comparison and six reserve tests. A Linux
process without the counter source refused the first step. A standalone
UEFI fixture passed the threshold boundaries and failed a deliberately
wrong assertion. The combined unsigned Linux package also passed startup,
the restart size boundary and copy refusal after a competing writer.
These used synthetic files and no live inference. Next, verify #504 against
the integrated permission fix and retain the independent supervisor gates.

### Replacing a measured setting (O05.2)

The desktop replays a comparison before saving. Under the same immediate
transaction as the write, the winner must also beat any different saved
choice for that model, runtime and context. This uses the existing cold and
warm criteria on the same rounds. An absent GPU result cannot displace a
saved GPU choice. Identical choices add no undo step. The low-level manual
choice API is unchanged. The check establishes consistency of the comparison,
without establishing that the hardware is still available.

### Save availability after comparison and undo (O05.2)

After [#470](https://github.com/BaryonOS/Autoference/pull/470), the desktop
could still offer a replacement that the store would refuse. At
`f81ea45efc50beb9100eda16031798cbe7256571` the store reports whether the measured winner
can replace the current choice. The desktop preserves the result against the
standard and identifies a different saved choice separately. A missing decision
disables saving. Undo refreshes the decision. Saving still rechecks the latest
choice under the write lock.

The Linux workspace, desktop and presentation suites passed. An offline
Chromium fixture verified refusal, undo, save and undo. Physical inference
remains unverified. Next verify the protected integration and the same sequence
during an authorized hardware run.

### CPU consistency across comparison rounds (O03.1)

At `cc39acec14bfec7453ef4c9eeba5149d70c7abc3` the Linux and Windows supervisors report
the standard thread counts to the comparison for each measured setting.
The first measurement fixes the candidate list for both CPU and card runs.
If either count changes or a selected pair differs from the original plan,
the application stops the comparison without a verdict. The standalone
measurement and stored comparison keep their previous fields. Equal counts
cannot establish that the same physical processors remained available.

The two original regressions failed before the change. The targeted storage
tests passed. The Linux fixture independently checked memory refusal before
journal creation. The runtime success and cancellation paths need a host
with enough available memory above the reserve. Next verify protected
integration and exercise the supervised fixture with that headroom.

### Available processors during generated research (W04.3)

At `9f5487f9075b133032137fcafaaf49715f4bc017` the service checks available
parallelism when listing and planning tests, before charging each attempt,
during safety sampling and when recording the outcome. A change invalidates
the cached review. Previously allowed kinds remain visible for withdrawal.
If the required workers no longer fit, the attempt cannot supply a completed
measurement. A simultaneous guard stop keeps its specific cause.

Two regression tests reproduced stale review and false completion. A Linux
probe changed the affinity of one disposable process from one processor to
two and back. The same service updated its offers at each step. Sampling
can miss a change reversed between checks. This does not identify individual
processors or establish physical inference performance.

### Refreshing the research review (W04.3)

Source `feb0a186976a73af27a2fdf947068cdc7bafdc8d` on `codex/review-refresh`
compares the validated planner inputs before reusing a displayed verdict.
The service reloads local history on each refresh, including older changes
that preserve counts, the newest identifier and the file timestamp.
A failed read drops the cached review. Start independently checks the records.

The 46 local research service tests passed, including changes from another
connection, write-ahead logging, equal timestamps and recovery after deletion.
Verify the protected merge group for #479 next. These checks cover local
storage and admission. Refresh cost grows with the size of the history.

### Reusing generated results after a hardware change (W04.3)

At `da6d69c834dca2a89e1bbc66cb859f75ff67e401` the desktop planner
uses the same computer class for selecting prior evidence and recording
the new session. The review cache includes the class when complete results
exist. Unknown or different classes retain their replicate ordinals and
remain in history and export. Their rates and prior failures do not steer
the new session. Equal coarse classes do not prove identical hardware.

A Linux restart probe completed three generated attempts, reopened the
store and substituted a different architecture in the disposable records.
Before the change the next attempt was a replication. After the change
the planner treated the question as new and retained all six results.
The Linux delegated fixtures also exercised launch, cancellation and
teardown. Physical model inference remains unverified.

### Available research actions (W04.3)

At `4902339e331af8874cd0593959e920c65b0f328c` the service derives
the lowest usable memory ceiling from the scenarios that fit the available
processors. A previously selected kind without such a scenario remains
visible for withdrawal. Now offers Start when at least one selected kind
fits. Otherwise it directs the user to test selection or limits. If the
native service refuses a stale start, the desktop refreshes the state
without repeating the request. The service still checks every admission.

A Linux probe captured service responses for a restricted child process
and a low memory ceiling. Three offline Chromium tests used those responses
with a simulated desktop bridge. They checked navigation, editable choices
and refresh after refusal. Physical inference remains unverified.

### Consistent generated rates (W04.3)

The planner, local records, comparison and offline contribution preview
check that the measured range can contain the median. Combined rates must
remain finite. A rejected completion leaves the started record interrupted.
A damaged completion remains available for export and deletion.

Source `08af0c67c950cb4cdbad68aaece4866b728e08f4` on `codex/rate-evidence`
passed the native workspace and offline desktop startup checks. A local
SQLite probe verified refusal, export, deletion and recovery with a synthetic
record. Five workspace checks skipped their runtime paths due to missing
delegation or insufficient memory. Verify protected integration next.
Physical model inference remains unverified.

### Session repetition counts (W04.3)

Source `4df5ec1285a183bfe92eb02f1d022cbc890aaab3` on `codex/session-repetitions`
checks that each phase has the repetition count declared by the current
engine. An executor response with the wrong phase order, length or count
records a protocol fault. An inconsistent completed record remains available
for export and deletion. Earlier engines retain their own counts. Standalone
executor limits and the set of fields in the offline preview are unchanged.

The native workspace and offline desktop startup passed locally. A temporary
SQLite fixture exercised refusal, export, deletion and recovery through the
desktop service. The checks establish consistency of the recorded count.
They cannot independently attest how many passes took place. Verify the
protected merge group next. Physical inference remains unverified.

### Independent workload repetitions (W04.3)

Source `e8f4dcc775dc2621dab65c648b1b980b6cf9755f` on `codex/distinct-replicates`
checks replicate ordinals across comparable complete results for one
question. When an ordinal appears more than once, neither copy contributes
to the steady count or the number of independent sessions. Recent copies
still participate in the range agreement check. The next ordinal continues
to account for every attempt.

All 37 session tests passed locally. A synthetic catalog sweep checked 240
distinct histories and 432 repeated histories. A SQLite restart probe
retained all five rows and requested fresh ordinals 2 and 3 after 0, 1, 1.
These checks cover local planning. Verify the protected merge group next.
Physical model inference remains unverified.

## Negative research records

At `3ea8cbf019e0c6062958e48c212c7359dd80d858`, the shared reader checks the scenario reference, replicate and ordered workload phases of incomplete attempts against the reviewed catalog. A mismatched failure can no longer guide planning or produce a contribution preview. Listing, export and deletion remain available. Four local SQLite reopen cycles covered changes to the replicate, scenario reference and workload, and a missing phase. Each deletion restored service availability. Custom questions still lack a catalog manifest. No external transmission or hardware inference was exercised.

## Workload build compatibility

At `22aafcfe61b1c1a8843f1dcfba068295c71afb37`, the planner, status and local preview use the same build-specific engine version. The core build script reads only Cargo's optimization level. The core also records whether debug assertions are enabled. Untagged attempts remain available for export and reserve their original ordinals. They retain the protocol's repetition checks.

A local SQLite probe reopened three synthetic results with a different package optimization level and then with debug assertions disabled. Both required a fresh measurement at ordinal 3 and refused preview. The original build still judged the question sufficiently examined. This checks compatibility, not measured speed or official release identity.

## Phase measurement compatibility

At `606c7c47ebf588900e2e0c5b9b59fcf7abb83990`, each measured phase must report the planned units of verified work and the registered rate metric used by the executor. A mismatched live response marks the attempt as stopped with a protocol fault. Further attempts remain subject to the session limits. Recording an inconsistent completion leaves the started attempt interrupted. The database format is unchanged.

A local synthetic check stored and reopened all 24 reviewed scenarios. Across 160 phases the admission check rejected 640 variants with too few or too many units, elapsed time in place of a rate, or the wrong rate dimension. The unit count is checked before storage. Earlier records cannot independently establish the original count. Verify the protected merge group next.

## Runtime import and restart

After #487–#489 reached main at `4543aa15e6eb47efe2432fe1784505c2e731093e`, branch `codex/runtime-copy` addresses #457 at `86725bd807f01461530e351366aa3df963b4cbb6`. The copy remains provisional through inspection. On failure each adapter attempts to remove only the files it created. Windows requires a newly created private directory. Linux restores literal colons and backslashes in names. A saved choice grants no trust.

The Linux regression tests failed before the change and passed afterwards. A separate process restored the same identity after ten expired inspections with one copy left. Workspace, desktop and offline startup checks passed with five internal workspace skips. Verify the Windows deadline and existing-directory tests in hosted CI and confirm the protected merge. Filesystem failures can still prevent cleanup. No physical inference was attempted.

## Windows private folder creation outcome

The protected merge of #490 at `54c35b9a5281731f907257094f1228d294b5270f` closed #457 after #491. The Windows merge-group job passed the failed-import tests. A later review identified the same cleanup requirement for folders opened with permission to create them when missing.

On `codex/create-outcome`, `57f9a747d28aa334382f427bbd53578613e51d84` preserves the creation result returned by Windows. A failed check attempts non-recursive removal only for a newly created folder. Existing directories remain in place. Eight portable tests passed on Linux. Verify both modes in the Windows job and confirm protected integration. Filesystem errors can prevent cleanup.

## O04.3 supervised Linux CPU phases · 2026-12-29

On top of #534 (`a0610fa7`), #535 (`codex/cold-supervised`, implementation
`a3ba652c`) adds `run_supervised_cold`. The supervisor checks the CPU plan and
artifact identities. The parent accepts the bound screen or final only after
cleanup, end of output and successful exit. The synthetic final retained a
failed arithmetic verdict. Linux checks passed for qualification (17),
reference units (19), supervisor integration (5) and 311 other storage tests.
Clippy exited successfully with warnings outside the changed lines.
Hosted review and protected integration were pending at this checkpoint.

Next, pass the remaining session deadline into the supervisor from
`next_placed_phase` and `final_placed_phase`. Verify cancellation and missing
cleanup evidence before desktop use. Only the all-work-CPU placement is
supported here. Neither live model nor GPU qualification was run. Synthetic
results cannot authorize activation.

The first queue run reached the comparison fixture deadline on Windows.
The fixture now budgets two full final slots without changing production
limits. Review follow-up `87433d53` checks the prepared CPU configuration before
launch. The comparison, plan mismatch and delegated two-phase tests passed
locally on Linux. Recheck Windows and the protected merge group before landing.

## O04.3 session limits · 2026-12-29

The protected queue merged #535 at `3830800f` with nine successful jobs.
On `codex/session-supervisor`, `38b5d622` adds `supervised_cpu_launch` for
both placed phases. The remaining deadline includes scope startup and exit.
A late stop cannot hide a teardown failure. Linux passed 52 session and
reference tests and five supervisor tests including both synthetic phases.
Two live tests were excluded. Protected integration is pending.

Next, bind a desktop-authorized selection to the session manifest and verify
the no-model and cancellation paths. Keep activation unavailable without
live qualification and a separate, verified rollback path.

Review follow-up `4d6d0ab0` passes the absolute Linux monotonic cutoff through the local request. The supervisor subtracts startup time. The 53 targeted Linux tests and five applicable supervisor tests passed.

## O04.3 inspected desktop selection · 2026-12-29

The protected queue merged #536 at `b4ff72bc` with nine successful jobs.
On `codex/held-selection`, `bda24540` binds each reference run to the
inspected GGUF and trusted runtime. Recheck a legacy choice without a digest.
A pending inspection cannot restore a forgotten choice. Linux passed 33
desktop tests, 23 reference units, six supervisor tests and the isolated
WebView startup probe. Build the frontend before compiling the application
so embedded assets include the generated scripts. Windows and protected
integration were pending at this checkpoint.

Next, derive the cold session manifest from the checked selection and
observed hardware. Normal reference comparisons still use their own workload.
No live model, quality qualification or profile activation is established.

### Linux CPU session inputs, 2026-12-29

Desktop selection #537 landed at 142b837a. On codex/cpu-manifest,
287d63656278b1a21649643331c3d0fa7cfd691e derives the private v1 ledger
manifest and exact CPU configurations from the inspected selection and
observed platform. The build identifier is the verified closure digest.
It makes no upstream version claim. The child checks the selected identity
again. Only local synthetic tests ran (8 topology, 56 session and reference,
6 supervisor). Integration was pending at this checkpoint.

Next, exercise a complete ledger attempt through the supervisor fixture
before connecting the desktop scheduler. Keep inference disabled when
unavailable. No live model qualification, activation or export was tested.

Review update 8a56426aa2b418150fb7de4e1fa62f5214874cf9 moves platform checks ahead of
attempt creation and distinguishes platform displays from PCI cards.
A local ledger probe observed zero attempts on early cancellation and
an unsafe row for synthetic supervisor evidence. No physical score was
accepted. The next step is desktop scheduling with explicit authorization.

### Linux CPU ledger, 2026-12-29

CPU plan #538 landed at de6bde58. On codex/cpu-ledger,
6a04e39ad297841bdae8b285887459e1839af0c9 checks the private state directory
and opens cold-cpu.sqlite3 for the authorized engine. Only a newly created
file is initialized. The v1 schema checks and creation share table definitions.
Local tests covered 48 recording cases and 6 synthetic supervisor cases.
Cancellation before launch left zero attempts after reopening the database.
Protected integration was pending at this checkpoint.

Next, connect the desktop scheduler to this dedicated connection with explicit
local authorization, time limits and recovery. No live model or GPU was used.

### Linux desktop CPU comparison, 2026-12-29

Ledger #539 landed at dd4f4fb1. On codex/cold-desktop,
0b8bc57b98b03fcf7b4049a8f5dad8d31c655180 adds an explicit comparison of the
standard and first distinct CPU setting at 524288 tokens. The selected
limit includes inspection. After a 30 s cleanup reserve each screen gets
at most a tenth of the remainder and each final three tenths, capped by
the launcher. These caps provide no prediction of completion. Results
are descriptive. No profile is changed and no data is sent.

Linux passed 50 recording and 9 desktop measurement tests. The debug
WebView startup path and a separate offline browser fixture ran locally.
No live GGUF run, physical speed claim or human translation review.
Critical text falls back to English pending review. Next verify interruption
recovery with independent cleanup evidence before resuming interrupted work.
Do not infer cleanup from a released lock. Protected integration pending.

### Linux desktop interrupted CPU sessions, 2026-12-29

Desktop comparison #540 landed at 39946191. On codex/cold-recovery,
b78856874abd02eb24ce5daf5714342a5e77fa33 reconciles a single interrupted CPU
session on an explicit fresh comparison. The writer transaction and
supervisor lock cover recovery. An attempted run needs a clean journal or
evidence of a reboot or the disappearance of its validated cgroup scope.
The supervisor persists its scope before recording launch intent. A pending
legacy intent with no marker now requires separate recovery. No process
is stopped and no interrupted work is automatically replayed.

Local Linux tests covered 59 session and reference cases. Review follow-up
covered seven scope and ten ledger and recovery cases, including a hidden
mount and a database opened while the state directory was replaced.
The local Linux user manager delegated CPU, memory and process control.
All six synthetic supervisor tests executed without a prerequisite skip.
The screen fixture reached the reopening assertions introduced at
c30a3c54c966b4fb62af5f2d0fa87f35bbbcc739. Reopening the same private state
after interruption before a first attempt succeeded. A cancelled request
and a different state directory were refused. The two real-model tests
were ignored. Hosted integration and physical interruption remain open.
Next validate interruption during a launched phase without scoring it.

### Confirmed cancellation of Linux CPU comparisons, 2026-12-29

At 42bc5222, a stopped cold phase can return only its original binding
and a cancellation marker after successful teardown and scope release.
The parent requires matching local cancellation, terminal EOF and a clean
exit. No measurement or quality observation survives cancellation.
Missing proof still vetoes reuse, including an unsafe baseline.

After building storage examples, run the delegated Linux fixture with
`cargo test --locked --manifest-path native/Cargo.toml -p autoference-storage --test reference_supervisor -- cancelled_baseline_is_unscored_and_can_be_started_again --ignored --exact`.
It verified interruption after launch, teardown, no score and fresh
admission. The 77 recording and reference tests and six regular supervisor
tests passed. A controller loss or abrupt process death is a separate
case. Real model, hardware and end-user trials remain open.

### Prompt and generation rates for Linux CPU comparisons, 2026-12-29

At aa0672f9 the desktop and its bundled frontend use
`essential-cold-comparison-v2`. Both settings carry generation and prompt
processing ranges in tokens per second. The first alternative can change
only the number of prompt threads. Both metrics therefore use the same
two checked finals in one transaction. The original optimisation objective
and stored records are unchanged. Neither metric authorises activation.

The 36 session tests and ten desktop measurement tests passed. An offline
IPC fixture checked English and Dutch rendering, rejection of malformed
ranges and layout at 320, 768 and 1440 pixels. Live model performance,
physical hardware and human review remain unverified.

### Comparison results and selection changes, 2026-12-29

At 951fa16b completed rates disappear when the context, model or
runtime folder changes or the inventory is refreshed. A late successful
reply cannot restore a previous comparison. The stored history is unchanged.
An offline Chromium check reproduced the context issue before the fix.
The `probe_cold_rates` regression verified the corrected transitions with synthetic IPC. Changing language alone reformats results
without a measurement request. A live model switch remains unverified.

## O04.3 displayed comparison revision · 2026-12-29

Implementation `684772b9`. Save and undo echo the displayed revision.
Refreshing the comparison or completing either action invalidates earlier requests.
The storage connection checks for other writers inside the write transaction.
Copy still checks the current options independently. The revision is local
to the process and grants no permissions. The Linux host and synthetic browser
checks do not cover a packaged desktop run with a real model.

## O04.3 reload saved setting · 2026-12-30

Implementation `64013035` uses the existing serialised read to recover from
a stale or unreadable choice. A failed reload keeps retry available. A new
revision restores the actions authorised by the native view. Offline Chromium
covered keyboard recovery at 480 CSS pixels in 24 languages using synthetic
IPC. A packaged run with a concurrent writer remains to be checked.

## O04.3 skipped undo · 2026-12-30

Implementation `5dcc35ec` separates the committed deletion from switching
context. A skipped undo shows the refreshed choice with a notice, even for
an identical replacement. A second action targets the new revision. SQLite
writer tests, desktop host tests and offline Chromium covered this path.
The packaged application with concurrent writers still needs a trial.

## O04.3 profile details · 2026-12-30

Implementation `fe0c1109` shows the saved and faster settings from the
existing native comparison. Device and CPU thread counts distinguish
prompt processing from generation. The same setting appears once.
Offline Chromium covered save, undo and stale results at 480 CSS pixels
in 24 languages. A packaged run with a real comparison remains open.

## O04.3 paired savings · 2026-12-30

Implementation `4e8a05e2` separates the minimum saving over the standard
setting from the saving over a saved setting. The latter requires a
qualifying paired replay against the actual choice. The native transaction
still revalidates the choice before a write. Synthetic Chromium covered
both percentages, save and a refusal in 24 languages. A packaged trial
with an authorised local model remains open.

### O04.3 — Preview before undo

Essential displays the prior device and thread counts or a return to the
standard setting for the displayed context. The preview reads one earlier
entry for the exact model and runtime, then checks the displayed database
revision. A missing preview leaves the existing guarded undo available.
A recalled view also identifies the next visible context when undo removes
the final entry for this one. The preview supplies no command options
or activation authority.
Storage and desktop tests cover revision changes and context isolation.
Synthetic Chromium checks covered save and undo in 24 languages at 480 CSS
pixels. A packaged trial with a live model and human language review remain open.

### O04.3 — Browse saved contexts

The saved-setting menu offers other saved token counts for the held model
and runtime and a return to the last comparison, including an unsaved one.
Browsing leaves the next measurement size and undo history alone. The read
uses a displayed revision and a supported size. Combining it with forget
is refused. A reload retains a still-saved browsing position while the
original comparison remains available for resume.

Storage tests use a read-only connection and concurrent replacement.
Desktop tests cover reload and obsolete view IDs. Synthetic Chromium checks
covered switching, delayed replies and keyboard focus at 480 CSS pixels
in 24 languages. A packaged live-model trial and human review remain open.

### O04.3 — Measured times per round

The desktop shows the original paired wall-time medians after a successful
native replay. The tables identify the standard, the winner if any, and
the saved choice by device and both thread counts. A saved choice outside
the comparison is explicitly identified as unmeasured. Rounded display
values never determine a recommendation. No extra run or persisted field
is required. Recalled settings without measurements have no timing table.

Storage tests cover valid, tied, malformed and recalled comparisons.
Synthetic keyboard and layout checks covered 24 languages at 480 CSS
pixels. Live-model and physical-device performance remain unverified.

### O04.3 — Prepare a comparison

Separate actions transfer an offered context from the displayed setting
or a bounded estimate from an incomplete comparison into the measurement
controls. Each moves focus to the edited input. Neither starts a run.
Changing the limit or context discards the old estimate. A mismatched or
recalled reply cannot replace a completed measurement.

Synthetic Chromium checks covered keyboard use and explicit start in
24 languages, changed limits and context, disabled inference and a
mismatched reply. These checks do not measure live inference or establish
whether a particular model will finish within the estimate.

### O04.3 — Unconfirmed stop requests

A missing stop acknowledgement releases the stop control after three
seconds. A malformed or rejected reply releases it immediately. Only an
explicit retry can send a new request after this notice. The existing
single early retry still requires a running measurement. Each attempt
ignores late replies from previous attempts within the same run. A refused
stop during publication waits for the final outcome. A stop request never
establishes that a model has actually stopped.

Fake timers and synthetic Chromium checks covered a lost acknowledgement,
late replies, keyboard retry and refusal. Physical interruption of a live
model remains unverified.

### O04.3 — Measurement control after reload

A window keeps just the random two-integer run ID in session storage.
After a reload, the native progress command checks whether that ID still
matches the active measurement. The reply never provides the ID. Only a
confirmed, still cancellable measurement regains the stop button. Refresh
can retry an unavailable status. Recovery starts independently of the
device inventory. An initial idle reply can precede native dispatch, so
the window checks again for three seconds and keeps the ID for manual
checks until observation or replacement. The disappearance of a run establishes
neither successful completion nor cancellation. The window reads the
available choices again without starting another run.

This is same-window recovery while the native process survives. Blocked
session storage leaves the original page controls intact. Desktop tests
cover ID matching and phase transitions. Chromium reload and keyboard
checks used synthetic IPC. A live-model interruption remains unverified.

### O04.3 — Missing measurement inputs

When the native command reports a missing model or runtime, focus moves
to the corresponding existing control if the user has not moved away.
Opening a chooser and granting trust remain separate user actions. Only
single-file GGUF inspection can provide a model for this measurement.
Successful inspection of a split model does not resolve that requirement.

Linux WebKitGTK under Xvfb verified the missing-model path through AT-SPI
with a fresh profile. Synthetic Chromium IPC covered both controls,
an unrelated runtime failure and focus moved during a pending request.
No model execution or physical device results are inferred.

### O04.3 — Continue after model inspection

A successful single-file GGUF check meeting the reference minimum now
offers a navigation button when inference is enabled. A refused Linux
runtime folder takes priority over reviewing a runtime. If the current
choice contains a trusted runtime, the button goes to measurement settings.
Forgetting a selection leaves revocation available. It does not keep the
runtime selected. Navigation grants no trust and starts no work.

Linux WebKitGTK with AT-SPI checked a synthetic file through the native
picker and confirmation dialog in disposable profiles with refused and
usable storage. Chromium with synthetic IPC also checked a split model,
selection after forgetting, focus, keyboard navigation and 24 languages.
These checks do not establish model quality or runtime compatibility.

### O04.3 — Current selection and forgetting

An inspection now clears the old selection display before reading the
native choice. The returned names remain visible and can be forgotten
without reloading. The display makes no persistence claim. Each basename
is isolated in a list. A path or directional override uses the unknown
label. A refused removal keeps the selection and reports the error beside
the action.

Linux WebKitGTK with AT-SPI checked inspection and forgetting of a
synthetic GGUF with usable and refused storage. Both paths preserved the
original file byte for byte. Chromium with synthetic IPC exercised long
names, path suppression, refusal, retry and keyboard focus at 480 CSS
pixels. This is host evidence without inference.

### O04.3 — Forget an unrestored selection

The optional boolean `incomplete` in the v1 remembered-choice response
keeps Forget available when a saved model or runtime cannot be restored.
The response lists only current names. No stale path is returned. An
invalid record or a refused file still visible in the private folder
also permits forgetting. The presence check does not follow a link at
the record name. A discarded comparison
alone does not require file reselection.

A Linux WebKitGTK test selected a synthetic GGUF, replaced the file at
the same path between app launches, and cleared the old record. The
replacement stayed unchanged and required a fresh inspection. Chromium
with synthetic IPC checked partial restoration, refusal and retry.
No runtime or model was executed.

## M04 private stage on Windows · 2026-12-31

`PrivateQuarantine` and `LockedStage` now also work on Windows. The writing,
hashing and checking code is the same as on Linux; `owned/windows.rs` holds
what differs. A new stage is created relative to the held private folder,
readable for its user only, and never replaces a name. While it is held nobody
else can open its content. Resuming hashes the kept bytes first and never cuts
them off. `moves::move_new` moves a file or folder without replacing anything.

Tested on hosted Windows: write, hold, resume, verify, wrong prefix, wrong
content and a second name (run 52947754345); the checkpoint and a file someone
else has open are tested by the Windows check of pull request 578. Not built on
Windows: the journal, publication and recovery after an interruption. Nothing in the app calls this
yet, and no model was downloaded.

An update was also tried on hosted Windows (branch `claude/win-walk`, workflow
`win-walk.yml`, 31 December 2026) with two trial packages: 0.1.0,
0.1.1 over it, back, forward, over an open app, removal and a new installation.
The choice, the trust and the copied files stayed each time, and a measurement
worked after the update. Removing the app keeps these files. Until a model has
been measured, a restart forgets its own context limit; the app then asks for a
smaller size.

An older version over a newer one (31 December 2026): no database has a second format
yet, so this is tested with a changed number only. Every store refuses a higher
`user_version` and writes nothing. One case went wrong: when the newer tables use words
that the older SQLite does not know, SQLite calls the file corrupt, and switching the
tests off or deleting all records then removed it. `newer_format` asks SQLite only for
the number, which works without knowing the tables, and `remove_private` now keeps such
a file. The app says so on every page, names its folders for a person who wants to
delete everything by hand, and offers no deletion of such records or choices. A
damaged file that is not newer can now always be replaced, whatever SQLite says about
it, unless it cannot be written at that moment. The first release needs this, because an old
version cannot learn it later. The rules
for later formats are in [Saved data](../architecture/essential-saved-data-formats.md).

## M04 journal, publication and transfer on Windows · 2026-12-31

The journal, the steps that put a finished model in place, and the authorised
transfer now build on Windows from the shared code. `PrivateQuarantine` has the
same methods on each system; only their bodies differ.

- Windows cannot lock a folder. An empty private file, `model-names.lock`, holds
  that lock beside the journal.
- Windows moves no open file and no folder with an open file in it. The step
  therefore notes the identity of every part, releases them, moves them, opens
  the folder again and compares. Another program of the same user could change a
  part in between. Recording is a later step and hashes every part again, so a
  changed part is refused and never recorded.
- The tests of the journal and of publication are the same as on Linux,
  including a restart between all steps and after half of the parts moved. Three tests that break into a held file assert
  on Windows that the system refuses this.

If another program changes a part between the release and the move, the model is
never recorded, but its folder stays until a person removes it.

The tests of the connection run on Windows against a local server: an unknown
certificate, a wrong name, redirects, short and stalled answers, and resuming.

Not done: a test that kills the process inside a move, power loss, and a
transfer of a real model. The app does not call the Windows code yet.

## M04 private copy and saved models on Windows · 2026-12-31

Copying a chosen model into the private library, continuing a broken copy, and
offering saved copies again now use the shared code on Windows too.

- The library is `local-models-v1` in a private folder of the app. Looking for
  saved copies makes nothing.
- One program at a time saves or checks a whole model. Windows cannot lock a
  folder, so `model-copy.lock` in the quarantine holds that lock.
- The step that only inspects opens the parts for reading and lets others read
  them, because the chosen files are the same files and are still open. A
  program that has a part open for writing makes the check refuse, and none can
  open it to write while a part is held. This probably does not cover a program
  of the same user that mapped the file for writing earlier and closed it.
- The list is a preview. It notes the identity, size and time of each part. On
  Windows that is the time of the last write, which a program can set back.
  `verify` therefore hashes every part and compares it with the record; the
  folder name and the list alone never count as proof. The result covers the
  bytes at that moment, so the program that loads the model must itself keep
  the parts closed to writers from this check until loading is done.

Windows and Linux run the same copy tests. Windows has its own test for the
private folder and for a saved model whose files are open.

## M04 saving and choosing a copy in the Windows app · 2026-12-31

"Choose GGUF file" first lists the saved copies, if there are any; one button
goes on to the file window. The question before the check has a third button,
"Keep a copy…". Saving asks once more and tells how it ended. Checking and
saving share `saved_models.rs` with Linux; only the windows differ.

- `dialog::ask` makes the question window: a text, a list of any length and up
  to three buttons in the language of the app. Cancel is the standard button,
  except where there is a list. A window that cannot open counts as Cancel.
- Recording a moved copy now opens its parts only for reading. A person can
  choose those very files after a stop between the move and the record.
- If another program holds a part of a saved copy, the page says to try again
  later. While saving, the window says that the copy could not be confirmed.
- A saved copy that cannot be checked for lack of storage budget is no longer
  called damaged, on Linux too: the window about the budget appears instead.
- If a saved copy cannot be read, a window says so first. The other copies stay
  in the list.
- Saving the good original again repairs a damaged saved copy. Each damaged part
  needs its own yes in the existing repair question. The original is hashed
  before the old bytes go, and both files are looked at again after the answer.
  The part is written in its place, and the whole set
  is checked again. A missing part or an unknown file is refused before the
  question, and nothing is written. The free space is checked before every block. An
  unknown file also blocks saving, because the storage budget cannot count it.

A walk through the installed development package on a hosted Windows computer,
with a small generated model, showed: no storage budget (refused, nothing
made), saving, choosing the saved copy, no second copy of the same model, one
changed byte (refused), and Cancel. Not shown: a real model, a screen reader, a
person's Windows computer.

One real transfer ran on a hosted Windows computer (run 52989761455, on a trial
branch, with the owner's approval): a public model of 639,446,688 bytes. It was
cancelled after about 200 MB, went on from the saved 201,333,641 bytes, matched
its pinned SHA-256, was published and was recorded, in 236 seconds. Nothing was
kept. It called the transfer code directly; the app has no download screen on
Windows, and the model was not started.

Checking, saving and copying a runtime now run behind a window with a Cancel
button. The window closes when the work ends. Cancel stops the work at its next
step, and after the last step the choice is dropped. Saving the same model again
continues the copy. A question about a repair belongs to that window, so only one of
the two can be answered at a time.

On 31 December 2026 the installed package measured on a hosted Windows computer
with only a saved copy (run 52998034531): a made-up model of 639,446,688 bytes was
saved, the chosen file was removed, and the copy was chosen and measured. No other
program could open the copy for writing while the runtime ran, the copy did not
change, and the last result was there after a restart. That computer has two
cores, so a trial package counted every thread as a core; its speeds mean nothing.
A real model was not started this way yet.

The same walk with the Cancel button (run 53005888527, before the last change of
which message a late Cancel shows): Cancel after 104,857,600 bytes stopped the copy
and the app said so. Saving the same file again kept the 67,108,864 verified bytes,
asked before it wrote the rest again, and the finished copy was chosen and measured.

Known limits: a damaged part with holes, or a disk that reports freed space late, can
make a repair stop for lack of space with that part empty; the original stays. A held
Enter key may press Cancel in the window that opens next. The search
for saved copies has no Cancel button and stops after 10 seconds a page. The question
about a repair counts in the 30 minutes. The list tells
copies apart only by number and size, as on Linux. The file window still takes
one file, so a model in several files cannot be chosen.
