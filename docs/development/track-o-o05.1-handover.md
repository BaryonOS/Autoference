# Track O — O05.1 prospective numerical parity

Base: `e1b38e4a9b244b4fb05b1cc1e4dc9e1f6386051e`. Independent software-only slice. Reuses the existing v6 complete-final structural gate and the fixed 20/30/50 workload weights; computes descriptive generation/prefill/combined observed ranges matching the Python local profile store, using the reported validated point and per-workload minima/maxima. A shared synthetic JSON vector is checked by Python and Rust; negative Rust cases reject missing workload, inconsistent point, failed reference quality and unsupported objective. No empirical claim, new identity, storage schema, persistence, transaction, promotion, activation or task/score acceptance. Exact-head remote CI pending.

Remaining: F-owned canonical evidence digest parity (including floating-point/timestamp source records), complete trusted native source/current-environment binding, O02.2/O03.2/O07.2 and W04.1 scope qualification, same authoritative database transactions. Do not equate arithmetic with source admission or implement a second profile store.

## Desktop inventory of existing profiles

At `ba2fce393242bc1e89c6137e634907265b013b42`, the read-only inventory requires positive integer candidate and reference IDs, matching `LocalProfileStore._row`. A successful SQLite join alone admitted zero, negative or type-coerced identifiers. Linux storage tests covered matching but invalid sources and read the engine-generated database without mutation. This structural check leaves the v6 store intact. Full evidence requalification and transactional promotion remain open.
