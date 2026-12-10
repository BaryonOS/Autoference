# Track H — H04.1 generated component characterization

## Independent component-probe contract fixture (2026-12-09 local)

H02.1 physical topology evidence and H03.1 actual resource sources remain incomplete. This is a separate interface/fixture slice under WORKFLOW.md, not integrated physical characterization, W workload execution or R admission.

- Branch `h/h04-1-component-probe-fixtures`, source `d681186364efeea52a35c23057a5de3991e303e5`. Native `hardware::characterization` wraps the existing W-generated CPU/cache/memory scenario, registry capability checks, content reference and declared metric reference. It requires one isolated fixed-work software-fixture phase, explicit structural work/time/worker/working-set limits and available declared capabilities. No second workload registry, digest implementation, model identity, real user activity, or physical assertion.
- Fixture-only result checking reuses the W deterministic output oracle and consumes R's existing stop reasons plus a minimal aggregate interference decision. Missing/observed interference, cancellation, deadline, controller loss and incorrect output stop crediting checked work; terminal outcomes and bounded work counts are retained. The API does not acquire interference data, run a benchmark, measure latency/bandwidth, or verify cleanup.
- Four regression tests authored for deterministic identity, scope/limits/capabilities, correctness and cancellation/interference. No local execution; exact-head GitHub Actions required. No dependencies or workflows changed.
- Device transfer remains explicitly unsupported by this fixture until W provides a reviewed registry/backend and R supplies verified device association and independent enforcement. CPU memory access is not a GPU transfer or calibrated physical latency measurement. H04.2 remains separately physical-authorized.
- Next: verify current head and protected integration. Coordinate actual device-transfer and generated workload execution contracts with W/R; do not implement a competing executor or persistent OS control. Formal score unchanged.
