# Collective evidence compatibility and evaluation

**Status:** prospective architecture and protocol refinement, not implemented, deployed or empirically validated. This supplement extends the reported reciprocal-participation architecture; no operational service, telemetry, database, registration, participant transmission or remote execution is authorized by this document.

## 1. Architecture and responsibilities

Private Mode is default. Local open-source capability remains unrestricted. Explicit, informed opt-in is required before any collective contribution or separately hosted reciprocal service participation. Local consent, privacy minimization and user authorization remain independent of recommendations. Consent must be revocable for future transmission; define retention/withdrawal implications transparently before any pilot. No legal anonymity or legal approval is asserted. Do not collect persistent machine identifiers, raw private prompts, credentials, or unnecessary device serials. Study-scoped pseudonymous cluster identifiers may remain personal data; assess disclosure risk and governance before participation.

| Responsibility | Proposed interface and failure behavior |
|---|---|
| Consent Manager / Privacy Engine | Gate and minimize authorized contribution; default deny transmission; local-only on absent consent |
| Contribution Validator / Research Database | Validate source, schema, execution lineage and allowed fields; separate empirical, synthetic, external references and quarantine; transactional provenance |
| Evidence Compatibility Service | Return target-specific eligibility state, reasons, rule/model version and uncertainty; refuse unsupported or insufficiently relevant evidence |
| Hardware Similarity / Transfer Engine | Fit representations only on allowed training environments; treat similarity as a predictor, not evidence of transfer |
| Global Surrogate / Predictive API | Versioned declarative predictions with calibrated uncertainty, applicability, constraints and abstention |
| Distributed Coordinator | Optional authorized candidate scheduling; never arbitrary remote code execution; no bypass of local safety/quality |
| Governance / Exporter | Consent and provenance review, retention, versioned dataset releases, subgroup and uncertainty reports; controlled research export |
| Local optimizer and independent supervisor | Validate every suggested configuration against local capabilities, safety, model quality and authorization; local-only fallback |

Evidence flow: consent → provenance/origin → schema and protocol compatibility → environment/model/workload compatibility → drift/OOD assessment → coverage and contributor weighting → calibration → eligible prediction or abstention → local feasibility/safety/quality gates → user authorization. An eligible source is not proof of target performance. Unsupported, missing or incompatible critical information causes abstention, not imputed eligibility. The local optimizer remains available without the service.

## 2. Evidence Compatibility Service contract

Inputs: target capability envelope, effective software/engine/model identities, workload and protocol, consent scope, eligible historical record metadata and frozen compatibility policy. Required origin: demonstrably executed by Autoference with version/build and run/protocol lineage. The initial physical dataset excludes all predecessor scripts (including `baryon_ai_benchmark.py`), manually assembled or unrelated benchmarks and synthetic fixtures. External literature may inform hypotheses only; explicitly authorized external configuration ideas carry no old scores. No legacy performance measurement can enter initial empirical, predictive training, evaluation or published datasets. Reuse earlier Autoference measurements locally only under applicable explicit resume and comparability rules.

Proposed states:

| State | Meaning / action |
|---|---|
| eligible | Comparable for the specific declared target and use; still validate locally |
| conditionally_eligible | Relevant only for restricted use or after specified revalidation |
| quarantined | Provenance, integrity, consent, version or quality unresolved; exclude from fitting/ranking |
| superseded | A newer validated revision replaces evidence for a specific use; preserve history |
| incompatible | Relevant mismatch or prohibited origin; exclude |

Version changes include engine build, OS/kernel, drivers, firmware, model architecture/weights, tokenizer, execution provider and protocol semantics. Age alone is neither a validity nor invalidity criterion. Store eligibility decisions separately from immutable observations, with policy version, reason, target scope and evaluation date. A version change triggers review/revalidation; unknown compatibility cannot silently pass. Detect covariate/outcome drift using version strata, reference measurements and prospective change alarms. Select thresholds on training/validation data only; never infer a universal similarity or drift threshold from these proposals.

Proposed envelope fields: schema version, Autoference version/revision, adapter/engine build, effective configuration digest, study/run/retry/resume lineage, environment capability fingerprint limited to research-relevant fields, model/tokenizer/workload/protocol digests, physical vs synthetic origin, timing and telemetry scope, quality/safety validity, consent scope and study-scoped cluster labels, compatibility decision reference. This is a data contract proposal, not a deployed schema or runtime compatibility guarantee.

## 3. Prospective operational hypotheses

All CLHYP refinements are linked to existing canonical identifiers in [identifier-mapping.json](identifier-mapping.json). No new top-level identifiers or preregistration claims are made. For each comparison, H0 is absence of the specified protective/efficiency improvement or failure to meet a prespecified practical margin; H1 is improvement meeting the margin under the declared constraints. Define margins, primary metrics, sample size and analysis on pilot/training/validation data before confirmation. Treat missing or inconclusive evidence as unresolved, not support. Hard consent, safety and quality gates apply to all arms.

### CLHYP-001: Cold start (RQ-18/H-18)

Requirement: CLREQ-001. Comparison: Empty/sparse/full eligible-history conditions vs local-only; same local search and budget.

Primary assessment: Zero history must abstain. Estimate validated performance and time-to-target across history levels; no monotonicity assumption. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-002: Negative transfer (RQ-11/H-11)

Requirement: CLREQ-002. Comparison: Gated and calibrated warm start vs unconditional warm start and local-only; matched budgets.

Primary assessment: Harmful-transfer rate, excess regret and abstention; reject protective benefit if no improvement within prespecified margins. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-003: Architecture selection bias (RQ-19/H-19)

Requirement: CLREQ-003. Comparison: Natural coverage vs architecture-stratified sampling/weighting; held-out families.

Primary assessment: Worst-stratum error, coverage, regret; report aggregate and stratum estimates. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-004: Contributor imbalance (RQ-19/H-19)

Requirement: CLREQ-004. Comparison: Observation-weighted vs study-participant-capped/reweighted training.

Primary assessment: Held-out participant calibration/error and influence of dominant clusters. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-005: Concept drift (RQ-20/H-20)

Requirement: CLREQ-005. Comparison: Pooled history vs version-aware eligibility and revalidation after changes.

Primary assessment: Post-change regret, calibration, harmful-transfer rate and recovery cost. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-006: Uncertainty calibration (RQ-21/H-21)

Requirement: CLREQ-006. Comparison: Calibrated vs uncalibrated predictor on untouched environments.

Primary assessment: Interval coverage, width and risk–coverage; benefit not inferred from point accuracy. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-007: Evidence obsolescence (RQ-20/H-20)

Requirement: CLREQ-007. Comparison: Compatibility-filtered vs indiscriminate history.

Primary assessment: Regret and incompatible-evidence uses; age alone is not eligibility. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-008: Unseen hardware (RQ-11/H-11)

Requirement: CLREQ-008. Comparison: Collective vs local-only on strictly held-out device configurations/families.

Primary assessment: Validated outcome, time-to-target, uncertainty and negative-transfer rate. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-009: Equal-budget benefit (RQ-13/H-13)

Requirement: CLREQ-009. Comparison: Matched end-to-end wall-clock and computational budget, same local optimizer and gates.

Primary assessment: Difference in independently validated utility and feasibility; all overhead charged. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

### CLHYP-010: Cost and energy reduction (RQ-22/H-22)

Requirement: CLREQ-010. Comparison: Cost to a fixed independently validated target plus marginal and amortized accounting.

Primary assessment: Actual duration, device-seconds, measured joules and cost; missing data explicitly unavailable. Controls: common target eligibility, workload, protocol, reference, local optimizer, protected exploration and budget accounting. Confounding: correlated trials, hardware/software distribution, candidate costs and adaptive selection; handle at the study design and analysis levels. Status: prospective; no measurements, effect thresholds or empirical support specific to Autoference supplied.

## 4. Leakage-resistant study design

Deduplicate equivalent exported observations and link retries, resumes and correlated measurements before splitting; retain intentional independent repetitions and failed trials. Use study-scoped participant/environment cluster IDs rather than permanent machine identifiers. Ensure all records sharing participant or dependent lineage remain together where required. Reserve entire hardware configurations; for architecture claims, reserve complete families. Hold out software/version combinations and temporal cohorts. If grouping constraints cannot produce adequately independent splits, report the limitation and narrow the claim. Use outer independent test groups and inner training/validation splits for model fitting, representation, feature selection, similarity metrics, thresholds, hyperparameter selection, uncertainty calibration and model selection. No test target observations, including outcomes of failed trials, may affect any pre-target choice.

Distinguish three phases. (1) Pre-target prediction: model, compatibility rules and candidate-selection policy frozen before held-out target outcomes. A zero-shot claim permits target capability descriptors as inference inputs only, not outcome-based tuning. (2) Explicit target-local adaptation: both arms receive a defined equivalent target measurement budget; adaptation is allowed only for a separately labeled few-shot/local-search claim. (3) Independent confirmation: freeze final candidates and evaluate on untouched workloads/blocks; confirmation outcomes do not influence candidate selection. Do not call few-shot results zero-shot or reuse test data for a new training round without a new held-out evaluation.

Report participant and hardware distribution, unique groups, effective weights, contribution concentration, macro/stratum metrics, worst-group results and sensitivity to dominant contributors. Compare natural observation-weighted training to group-aware capped/reweighted alternatives. Confidence intervals must reflect clustering and independent units rather than raw trial count. Do not artificially populate rare architectures with synthetic or unrelated physical scores. Zero/sparse-history conditions are explicit study strata; performance may improve, stagnate or deteriorate as evidence accumulates.

## 5. Calibrated uncertainty, abstention and negative transfer

Assess prediction error/rank correlation separately from interval coverage and width, calibration by stratum, and selective risk as a function of accepted-prediction coverage. Assess out-of-distribution detection on predefined shifted/held-out environments, using metrics appropriate to the declared labels and prevalence. Select abstention policy on validation only; report abstention rate and overhead. Distinguish invalidity (hard incompatibility) from uncertainty (insufficient evidence). Empty history, critical incompatibility, unknown support, poor calibration or out-of-scope targets must produce local-only fallback. A predictor cannot override the local safety/quality supervisor. Define harmful transfer as a practically meaningful reduction of validated target utility or increase of cost relative to matched local-only, with a predeclared margin and confidence analysis. Evaluate unconditional transfer only within already safe feasible configurations; no unsafe baseline is authorized.

## 6. Matched comparisons and cost accounting

Arm L: local-only optimizer. Arm C: same local optimizer with permitted eligible collective information. Match admissible search space, quality/safety gates, protected exploration, target task, local initialization, seeds/order blocks, wall-clock and computational budgets. Record compute separately by device class and phase (device-seconds and allocation); do not equate heterogeneous device-seconds with identical operations. If a truly equivalent multidimensional budget cannot be enforced, disclose this and analyze the separate resource dimensions. Charge queries, preprocessing, selection, model startup, warming, failed trials, retries, actual benchmark execution, validation, confirmation and cleanup. No free central compute outside accounting.

Study A: compare final independently validated feasible utility at equal total budget. Study B: compare time, device-seconds, measured energy and cost to a prospectively fixed independently validated target. If a target is not reached within budget, record censoring/failure; report attainment probability and use a prespecified time-to-target analysis rather than dropping unsuccessful arms. For higher-is-better utility use signed paired difference C − L; for lower-is-better cost use L − C. Report absolute and relative effects with uncertainty; no ratio for zero or unavailable denominator.

Marginal participant cost includes local execution, query/network, attributable server inference/validation and confirmation. Amortized programme cost additionally allocates central training, data preparation, storage, network infrastructure, revalidation after drift, failed experiments and protected exploration. Specify allocation basis (e.g. per eligible participating study or query), time horizon, usage volume and sensitivity scenarios, and avoid double counting already charged marginal components. Record monetary rates and units only where known. Programme energy and local energy are separate estimands. Use measured wall meter or documented hardware counters with sampling interval, units, scope, calibration uncertainty, counter resets and missing components. A GPU counter is not whole-system energy. Never substitute nominal TDP × time. Report unavailable measurements explicitly and withhold net-savings claims if required boundaries are missing.

## 7. Gates and next action

First document and test synthetic provenance, consent-deny, split and accounting logic; synthetic fixtures cannot train or validate physical inference claims. After initial local physical validation, a separately authorized pilot may estimate variance, representation, calibration and compatibility thresholds. Only then undertake frozen independent multi-environment confirmation and cost/energy evaluation. Collective research remains non-blocking for current software release and local validation. The proposed architecture is not a deployment or legal-approval assertion.

## Relationship to the adopted architecture and registry

The adopted [CR-001 specification](../../docs/architecture/reciprocal-research-participation.md), [collective registry](../questions/collective-learning.md) and [CL-P1 protocol](../protocols/collective-learning-v1.md) remain authoritative. The Evidence Compatibility Service is a proposed responsibility within the existing conceptual architecture, not a separate deployed system or new prerequisite. CLREQ/CLHYP labels are historical supplement-local crosswalks, not additional canonical requirements or hypothesis identifiers. All study-specific thresholds remain prospective. No collection, accounts, remote execution, distribution of participant data, or legal approval is established. Private Mode and local fallback are binding; existing local software remains independent. No predecessor or unrelated benchmark scores, or synthetic fixtures as empirical results, are admitted.
