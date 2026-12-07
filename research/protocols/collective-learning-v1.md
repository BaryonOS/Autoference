# Prospective collective learning evaluation protocol

**Protocol:** CL-P1, revision 1.0, 2026-12-07  
**Status:** proposed design for future offline evaluation and separately authorized pilots; not preregistered for any prior observation. No network, participant collection or remote experiment is authorized. The current [local benchmark protocol](benchmark-v2.md) remains unchanged.

## Objectives and admission

Evaluate [H-09–H-17](../questions/collective-learning.md) under the binding [CR-001 requirements](../../docs/architecture/reciprocal-research-participation.md). The first stage uses synthetic fixtures and offline simulation to test schemas, validation, transfer mechanics, adverse inputs and privacy-risk metrics. A synthetic success is software or simulation evidence only. Real evaluation requires reviewed, rights-cleared, privacy-minimized Autoference evidence and appropriate independent review and authorization. No external benchmark measurements may be reclassified as Autoference evidence; no current private runtime output is an approved contribution.

Define the versioned workload, candidate domain, protocol/engine/model identities, context capacity and actual occupancy, quality and safety gates, relevant hardware capability representation, provenance, uncertainty, costs, and evidence status. Freeze a study-specific data and model cutoff, cohort representation, estimand, comparator, randomization, practical margins, uncertainty and analysis plan before confirmatory measurement. Document privacy transformation and admissible fields without exposing sensitive data.

## Baselines and experimental allocation

Use a strong cold-start local optimizer, exact-profile retrieval, simple capability-distance retrieval and appropriate global or transfer models as comparators. For coordination use an independent local scheduling baseline and a coverage-aware recommendation policy with the same local authorization and constraints. For validation compare schema-only and layered checks. For privacy compare justified, approved representations, not raw private device profiles obtained without permission. Test standalone random, interaction and protected exploration as appropriate. Hold all non-manipulated factors fixed; assign paired seeds and counterbalance runs where physical testing is eventually approved. Local safety, model quality, context requirements and resource limits cannot be experimentally relaxed.

Use a training/validation/test separation based on time, hardware/environment groups and protocol; hold out entire relevant hardware families or versions for cross-device transfer. Never allow the target observations or near-duplicate trials to train or tune the evaluated model. Use appropriate temporary study-level grouping within a controlled evaluation environment, not persistent network machine identifiers. If privacy-preserving grouping is insufficient to exclude leakage, label the evaluation inconclusive. Record repeated requests and trials from one machine as clustered, not independent evidence. For incremental evidence-coverage studies freeze nested subsets and compare sample-size-matched controls; preserve eligible negative and failed outcomes.

A recommendation is a proposed typed configuration. In any future physical experiment independently confirm locally under the same benchmark protocol and supervisor, with fresh safety/quality gates. Record refusals, timeouts, missing values, errors, aborted experiments and negative transfer as distinct outcomes. No model prediction is measured throughput; no failed or censored trial is scored as zero speed.

## Outcomes and costs

| Outcome family | Measures |
| --- | --- |
| Search efficiency | New distinct local attempts and time to a prospectively specified validated target; attainment probability, final validated throughput and Pareto tradeoffs. |
| Collective efficiency | Total device-seconds and wall time, server/communication and inference overhead, setup/warm-up/validation costs, incremental and amortized source-evidence cost, avoidable redundancy and required replication. |
| Prediction and transfer | Held-out absolute/log error by workload and environment, interval coverage/calibration, rank quality, feasibility error, negative-transfer frequency and abstention. |
| Discovery and coverage | Unique feasible configuration/interaction cells, independently verified unexpected improvements, discovery probability in underrepresented strata, required independent repetitions. |
| Reliability and privacy | False acceptance/rejection, integrity failures and quarantine outcomes, performance under controlled poisoning tests, risk under an explicit privacy threat model, utility in rare hardware strata, burden and governance limitations. |

Report distributions and sample counts, paired effect sizes and confidence intervals with clustering/stratification as justified. Use an appropriate prespecified method for censored time-to-target outcomes and failed runs. Include all attempts, not just the winner. Estimate power and practical margins from pilots; predefine multiplicity control when claiming several confirmatory findings. Report privacy and scientific utility together, including uncertainty and potential subgroup disadvantage. Retain the protected exploration policy in all actual participant software. Never report expected speed or prediction gains as established findings.

## Reproducibility and review gates

Retain versioned evidence, configurations, validation decisions, model and feature transformations, dataset hashes, seed schedules, analysis and uncertainty with a documented privacy boundary. Publish independently scrutinizable methods and, where justified, anonymized artifacts under their stated licences. No publication of private logs, external benchmark results as Autoference evidence, or unsanitized profiles is permitted. Preserve legitimate negative outcomes and anomalous observations for independent review. Correction and withdrawal governance must be designed before an operational pilot; public releases require separate approval.

Before any pilot: verify the consent and preview controls, withdrawal and local-mode invariants; assess lawful basis, ethical oversight, security threat model, retention, access and provider boundaries; prove that malformed or compromised hosted recommendations cannot bypass the local supervisor or trigger arbitrary execution; obtain independent review and maintainer authorization. No pilot is required for the initial local release.
