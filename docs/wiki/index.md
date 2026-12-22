# Autoference project wiki

This page is the reading guide to the technical documentation. The wiki also holds short development procedures and lessons tied to verified source revisions.

- To orient yourself, open the [execution roadmap](../ROADMAP.md) and [specialist delivery workflow](../roadmap/WORKFLOW.md).
- To make sense of the architecture, start with the [general adaptive optimization decision](../architecture/adr-005-general-adaptive-optimization.md) and [Essential native foundation](../architecture/essential-native-foundation.md).
- For accepted work and its evidence, use the [progress register](../PROGRESS.md) and the [Foundation handover](../development/foundation-handover.md).

## Find a subject

Many of these documents describe one development step or a test with artificial data, not a finished product function. The [progress register](../PROGRESS.md) records what has been accepted. The [architecture folder](../architecture) holds the documents that are not listed here.

### Use and safety

- [Installation and operation](../usage.md)
- [Safety and quality rules](../safety-and-quality.md)
- [Architecture and compatibility of the research software](../architecture.md)
- [Live research dashboard](../live-dashboard.md)
- [Orbitaal terminal interface](../orbitaal-tui.md)

### Research method

- [Research questions and hypotheses](../../research/questions/hypotheses.md)
- [Search methodology](../../research/methodology/search.md)
- [Design of controlled studies](../architecture/controlled-study-design-v1.md)
- [Persistent sessions and campaigns](../architecture/persistent-research-v019.md)
- [Final validation of candidates](../architecture/validation-scheduling-v018.md)

### Generated workloads

- [Decision on autonomous workload research](../architecture/adr-003-autonomous-workload-research.md)
- [Workload registry](../architecture/generated-workload-registry-v1.md)
- [Bounded scenario execution](../architecture/bounded-scenario-execution-fixture-v1.md)
- [Trust model for general workloads](../architecture/security-general-workload-trust-model.md)

### Native application

- [Native foundation](../architecture/essential-native-foundation.md)
- [Rust-native product runtime](../architecture/adr-010-rust-native-product-runtime.md)
- [Model advisor and its evidence policy](../architecture/essential-model-advisor.md)
- [Model file plans and private staging](../architecture/essential-model-staging.md)
- [Hardware and compute discovery](../architecture/essential-rocm-discovery.md)

### Running a model safely

- [Runtime CPU placement](../architecture/adr-007-runtime-cpu-placement.md)
- [Runtime launch readiness](../architecture/adr-008-runtime-launch-readiness.md)
- [Runtime trust](../architecture/adr-009-runtime-trust.md)
- [Supervision of owned workloads](../architecture/essential-owned-workload-supervision.md)
- [Runtime recovery](../architecture/essential-runtime-recovery-intent.md)

### Collective research

- [Decision on collective optimization](../architecture/adr-002-collective-adaptive-optimization.md)
- [Closed research loop](../architecture/collective-closed-loop.md)
- [Anonymous contribution data flow](../architecture/anonymous-contribution-dataflow.md)
- [Staging environment](../architecture/cloudflare-staging.md)

### Relation to Baryon OS

- [System optimization reserved for Baryon OS](../architecture/adr-006-baryonos-exclusive-adaptive-engine.md)

### Security

- [Threats and data purposes](../architecture/security-threat-and-data-inventory.md)
- [Dependency advisories](../architecture/security-dependency-controls.md)
- [Code scanning coverage](../architecture/security-codeql-coverage.md)

### Builds and releases

- [Development builds](../development/essential-development-build.md)
- [Release trust](../architecture/essential-release-trust.md)
- [Reproducible build evidence](../architecture/essential-reproducible-build-evidence.md)
- [Build bill of materials](../architecture/essential-release-sbom.md)

### Development

- [Automatic merge queue](../development/automatic-merge-queue.md)
- [Translating Autoference](../development/localisation.md)

## Operations

- [Verify Foundation contracts and protected integration](operations/foundation-verification.md)
  <!-- [[foundation-verification]] -->

[Wiki maintenance](CLAUDE.md) · [Change log](log.md)
