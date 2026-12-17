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

## Not built yet

- the upload channel and its consent flow;
- client batching with a random delay;
- the internal store, release rule, generalization and suppression, and the
  differencing and matching tests.
