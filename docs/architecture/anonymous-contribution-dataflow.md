# Anonymous contribution data flow (C02)

Status: implemented as an on-device projector with unit tests. Production
collection remains disabled; nothing in this slice transmits, stores or
schedules a contribution.

- Code: `native/core/src/anonymous_contribution.rs`
- Field-access contract: `native/core/anonymous-contribution-fields.json`

The projector lives in `autoference-core` because the metric and workload
registries it references are defined there, and `autoference-contracts`
cannot depend on core.

## Read, transformed, emitted

The projector reads one narrow input per finished experiment. The contract
lists every field with its necessity reason. Tests compare both lists with the
code.

| Read on the device | Transformation | Emitted |
|---|---|---|
| OS family | none (enum) | `linux`, `windows` or `macos` |
| Physical cores, logical threads | power-of-two bucket, capped at 128 | for example `8-15` |
| RAM bytes | rounded to the nearest GiB, then power-of-two bucket, capped | `<1` … `128-255`, `≥256` |
| VRAM bytes | rounded to the nearest GiB, then up to the next tier | `0`, `≤4`, `8`, `12`, `16`, `24`, `32`, `48`, `>48` |
| Accelerator kind, backend family | none (enums) | `none`/`integrated`/`discrete`; `cpu`/`vulkan`/`rocm`/`cuda`/`metal` |
| CPU and GPU model strings | exact lookup in a reviewed const registry | a static class, `other`, or `none` for no GPU |
| Workload | existing registry id and generator version | for example `cpu-integer`, `1` |
| Worker threads, memory budget | share of the device's own threads or RAM, in quarters | `≤25%` … `≤100%`, or null |
| Per-metric samples | median at two significant figures (non-finite refused); range/median band; repetition band 1, 2-4, 5-9, 10+ | metric, unit, median, spread band, repetitions |
| Completion time | UTC calendar day | `YYYY-MM-DD` |
| (none) | 128 bits from the OS CSPRNG, fresh per projection | `experiment_id` |
| (derived) | lowest per-metric class from repetitions and spread | `confidence` |

The model strings never leave the module. No digest of a model name is
formed. Every emitted string other than `experiment_id` and `day` is a static
label. Each experiment yields exactly one record. A record has no parent,
previous or chain field, and its identifier is never derived from device data
or reused. Projecting the same input twice yields two records that differ only
in `experiment_id`.

Context and cell keys (`context_key`, `cell_key`) are digests computed only
from the bucketed fields: hardware classes for the context, plus the workload
reference and configuration bands for the cell. A test changes each raw input
within its bucket and asserts that both keys are unchanged. These keys must
not reuse the raw-hardware `identity()` digest of the collective empirical
contract.

The field contract also documents the two server tokens a client holds during
an upload, `attempt` and `lease` from the closed ledger. They are short-lived,
reservation-scoped and never part of a contribution.

## Model-class admission

A registry class may only describe a widely sold hardware tier spanning
several retail models. It never describes a single model or a self-built
combination, and everything outside the registry maps to `other`. Each class
records an `admission` reason, a named `owner` and the kind of admission
`evidence`, for example market-share or shipment data. A class with missing
evidence, or with fewer than two listed models, is refused and its models map
to `other`. Both tables are empty in this slice; no source has been reviewed.
The server's release rule applies to the `other` bucket in the same way as to
every named class.

## Residual risks

- **Rare-class combinations.** Each field is coarse, but the combination of OS
  family, core, thread, RAM and VRAM buckets, backend and class can still
  describe a rare configuration. A rare cell filled by a single device is a
  residual risk accepted under the admission rule above. Mitigation belongs to
  the server's release rule, not to finer buckets on the device.
- **A server-side "k" counts contributions, not devices.** No contributor
  identifier exists, so the server cannot tell whether k records came from k
  devices or from one. Such a threshold is therefore not k-anonymity, and no
  per-device threshold is introduced: it cannot be enforced without a device
  identifier.
- **Uniform outcomes disclose the outcome.** A cell whose records all share one
  outcome discloses that outcome for anyone known to be in the cell. For a
  registered class this describes hardware, not a person, and such negative
  results are kept and released. A single-outcome `other` cell is generalized
  first. This is a release-tier rule, not projector code.
- **Timestamp and day correlation.** The UTC day and the arrival time of an
  upload can correlate records from one device, or link a record to a known
  session. The planned random batching delay reduces, but does not remove,
  this.
- **Network metadata.** Addresses, TLS and timing metadata on the upload path
  are out of scope here. The Worker design and the legal assessment cover them.
- **Energy and thermal results.** The existing metric registry has no energy or
  thermal metrics, so the projector cannot emit them yet. Stability is
  represented only by registry metrics such as deadline misses and dropped
  units.

## Data tiers

1. **Coordination:** experiment identity, attempt, lease and result tokens.
   Ephemeral, deleted once the receipt is read, never published.
2. **Internal scientific store:** projected records only (contract fields, no
   receipt time or request metadata, never joined with transport data). Used for
   deduplication, search and qualification, with no record-level export. Rare
   hardware and negative results are kept; a record that cannot yet be released
   stays here as unreleased evidence. No experiment is run to fill a cell.
3. **Public release:** aggregates only. A cell that does not meet the release
   rule (at least k contributions, counted as experiments) is generalized up the
   class hierarchy, then suppressed. Dates are coarsened to at least an ISO
   week. Cumulative releases are tested against differencing and against public
   benchmark datasets. k, date coarsening and any noise on public aggregates are
   set by the independent privacy reviewer.

## Results of the local experiment record (`workload-contribution-v1`)

`native/storage/src/contribution.rs` turns one attempt of the local experiment
record into the exact bytes that would be contributed, as canonical JSON with
one SHA-256 digest. Nothing is sent. The constant `FIELDS` lists every field
with its scientific need, and a test compares it with the output: schema,
engine version, question reference, outcome, and for each phase the metric, the
median and whether the passes were steady. The kind of work is left out because
the question reference already says it.

The C02 record above does not fit these results:

- it needs core, thread, memory and graphics facts, thread and memory settings
  and raw samples, and the experiment record holds none of them;
- it emits the day and a random identifier, which this contribution leaves out;
- it has no outcome, so a negative result cannot be expressed;
- it has no question reference: sequential and scattered memory reads would look
  the same;
- its spread band 5-20% hides the limit of 12 percent that decides whether a
  result is steady;
- its fractional median has no canonical form in `canonical_json`.

`collective-empirical-preview-v1` needs exact core, thread and memory counts.
The outbox holds one closed fixture and no contribution.

The field table of the
[legal pre-assessment](../legal/collective-pilot-legal-preassessment.md) does
not allow these fields yet. Its section 5.1 proposes a row for each of them,
with what must be solved first; approval belongs to the activation proposal. A question reference
is the digest of a public, released scenario. The local engine version separates
the Cargo optimization level and debug assertion mode of the workload core.
An untagged result or a different build mode cannot supply a new preview.
These settings do not identify an official release or capture every compiler
option. Official release eligibility remains a separate requirement.

**Outcomes.** Complete, failed, wrong output and over the fixed time are
contributed; the last three have no phases and no cause. The time limit belongs
to the reviewed question, not to the person: leaving these attempts out would
remove slow computers from the evidence. A test runs every question on the present reviewed
list, so in practice only a refused memory allocation is left as a reason for
`failed`: without its cause it can still hint at a computer that is short of
memory. Refused are attempts that were stopped for any
other reason, interrupted, unmeasured or unreadable, attempts ended by the memory limit that
the person chose, other engine versions, work that is not on the reviewed list,
rates outside 10 to 10^15 per second, and more than 1024 bytes.

**Rounding.** A median is rounded in steps of at most 10 percent: 10, 11 … 20,
22 … 50, 55 … 100, and so on. That leaves 35 values for each factor of ten; two
significant figures have 90, and a scale that just keeps every step within 12
percent has 21, but no round numbers. The spread is reduced to within or above
12 percent. An example with invented rates per second:

| Computer | Rate | Contributed | Real difference from A | Contributed difference |
| --- | --- | --- | --- | --- |
| A | 183,400,000 | 180,000,000 | | |
| B | 186,900,000 | 190,000,000 | 1.9% | 5.6% |
| C | 215,000,000 | 220,000,000 | 17.2% | 22.2% |

Rounding alone never puts two nearly equal results more than 10 percent apart,
and results that differ by 12 percent or more never get the same value. A single pair can look up
to about 10 percent closer or further apart than it is, so a difference near 12
percent needs more than two contributions.

**What rounding does not solve.**

- Rare hardware: a computer that is much faster or slower than all others
  stands out by its median, also after rounding.
- Repeated contributions: one computer tends to give the same rounded median
  again, and several questions together form a profile. The fields hold no
  reference between contributions, but they do not prevent this inference.
- A rarely used engine version makes a small group.
- Wrong output is rare and points to faulty hardware, and over the fixed time
  points to a slow or busy computer, so either can single out one computer.
- A spread above 12 percent can hint that the computer was in use.
- Transport data: address, time of arrival and contributions that arrive
  together are outside these bytes.

**No hardware class.** The local record keeps a coarse one: the processor type,
and the cores, threads and memory each rounded up to a power of two, with
one last step for all large computers. It is not shared. The classes above
combine up to nine fields with empty model registries. Medians from different
computers therefore show how much rates vary, but not why. Sharing a class needs
its own review.

**Local log.** `ContributionLog` keeps the previewed bytes, the digest and one of
two decisions: kept back, or chosen to send and not sent because sharing is
closed. It holds no time, attempt or session. An entry is no permission to send
later. Under "no transmission", the only choice that can be stored today, nothing
is prepared for sending and no entry may be made (ADR-011, section 3). Participation
builds the text only to show it, and keeps nothing of it. The person can list and delete entries.

## Not built yet

- the upload channel and its consent flow;
- client batching with a random delay;
- the internal store, release rule, generalization and suppression, and the
  differencing and matching tests.
