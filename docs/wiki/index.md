# Autoference project wiki

This page is the reading guide to the technical documentation. The wiki also holds short development procedures and lessons tied to verified source revisions.

- To orient yourself, open the [execution roadmap](../ROADMAP.md) and [specialist delivery workflow](../roadmap/WORKFLOW.md).
- To make sense of the architecture, start with the [general adaptive optimization decision](../architecture/adr-005-general-adaptive-optimization.md) and [Essential native foundation](../architecture/essential-native-foundation.md).
- For accepted work and its evidence, use the [progress register](../PROGRESS.md) and the [Foundation handover](../development/foundation-handover.md).

## Find a subject

Many of these documents describe one development step or a test with artificial data, not a finished product function. The [progress register](../PROGRESS.md) records what has been accepted. Further documents are in the [architecture](../architecture), [development](../development) and [research](../../research) folders.

### Use and safety

- [Installation and operation of the research software](../usage.md)
- [Safety and quality rules](../safety-and-quality.md)
- [Architecture and compatibility of the research software](../architecture.md)
- [Live research dashboard](../live-dashboard.md)
- [Orbitaal terminal interface](../orbitaal-tui.md)

### Research method

- [Research questions and hypotheses](../../research/questions/hypotheses.md)
- [Search methodology](../../research/methodology/search.md)
- [Benchmark protocol](../../research/protocols/benchmark-v2.md)
- [Evidence registry](../../research/results/evidence.md)
- [Design of controlled studies](../architecture/controlled-study-design-v1.md)
- [Persistent sessions and campaigns](../architecture/persistent-research-v019.md)
- [Final validation of candidates](../architecture/validation-scheduling-v018.md)

### Generated workloads

- [Decision on autonomous workload research](../architecture/adr-003-autonomous-workload-research.md)
- [Workload registry](../architecture/generated-workload-registry-v1.md)
- [Test fixture for bounded scenario execution](../architecture/bounded-scenario-execution-fixture-v1.md)
- [Trust model for general workloads](../architecture/security-general-workload-trust-model.md)

### Native application

- [Current state of the native application](../development/essential-handover.md)
- [Native foundation (historical record)](../architecture/essential-native-foundation.md)
- [Rust-native product runtime](../architecture/adr-010-rust-native-product-runtime.md)
- [Model advisor and its evidence policy](../architecture/essential-model-advisor.md)
- [Model file plans and private staging](../architecture/essential-model-staging.md)
- [Hardware and compute discovery](../architecture/essential-rocm-discovery.md)

### Running a model safely

- [Runtime CPU placement](../architecture/adr-007-runtime-cpu-placement.md)
- [Runtime launch readiness](../architecture/adr-008-runtime-launch-readiness.md)
- [Runtime trust](../architecture/adr-009-runtime-trust.md)
- [Supervision of owned workloads: protocol and process fixtures](../architecture/essential-owned-workload-supervision.md)
- [Record of runtime recovery intent](../architecture/essential-runtime-recovery-intent.md)

### Collective research

- [Research questions on collective learning](../../research/questions/collective-learning.md)
- [Decision on collective optimization](../architecture/adr-002-collective-adaptive-optimization.md)
- [Decision on participation and sharing results](../architecture/adr-011-reciprocal-research-programme.md); sending research results is disabled today
- [Closed research loop: local software integration](../architecture/collective-closed-loop.md)
- [Anonymous contribution data flow](../architecture/anonymous-contribution-dataflow.md)
- [Closed Cloudflare staging infrastructure](../architecture/cloudflare-staging.md)

### Relation to BaryonOS

- [Automatic system-wide settings reserved for BaryonOS](../architecture/adr-006-baryonos-exclusive-adaptive-engine.md)

### Security

- [Threats and data purposes](../architecture/security-threat-and-data-inventory.md)
- [Dependency advisories](../architecture/security-dependency-controls.md)
- [Code scanning coverage](../architecture/security-codeql-coverage.md)

### Builds and releases

- [Development builds](../development/essential-development-build.md)
- [Public test version](../development/public-test-version.md)
- [Release trust: development-test contract](../architecture/essential-release-trust.md)
- [Reproducible build evidence](../architecture/essential-reproducible-build-evidence.md)
- [Build bill of materials](../architecture/essential-release-sbom.md)

### Development

- [Automatic merge queue](../development/automatic-merge-queue.md)
- [Translating Autoference](../development/localisation.md)

## Operations

- [Verify Foundation contracts and protected integration](operations/foundation-verification.md)
  <!-- [[foundation-verification]] -->

[Wiki maintenance](CLAUDE.md) · [Change log](log.md)
