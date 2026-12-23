# Experimental search methodology

## Research philosophy

The principal premise is that parameter interactions can yield useful outcomes that marginal tests miss. Existing knowledge is a starting point, not a prohibition on falsifiable inquiry. Individually unsuccessful configurations remain eligible in other combinations; unexpected positive and negative observations are investigated rather than discarded. Independent exploration is protected from the performance predictor. A discovery requires repetition, control of confounding factors and, where possible, independent replication. System stability, model quality and data integrity remain hard constraints. The efficiency of discovery itself is an objective. This project-specific interpretation of organized serendipity is an experimental policy, not an established algorithm or evidence of research novelty.

## Implemented policy in the 0.1.2 audit revision

`catalog.Search` interleaves a 20-attempt policy with targets of 35% exploitation, 20% interaction, 20% novelty, 15% random and 10% verification. Attempts are not elapsed-time shares; a blocked or short run can leave categories unrepresented. Canonicalization and constraints remove technical incompatibilities and repeat configurations, not parameters solely because their marginal effects are poor. The scheduler accounts for model load, warm-up, evaluation and cleanup; an independent budget and safety filter take precedence.

The optional Optuna integration constructs a study from completed, comparable observations, uses `TPESampler(multivariate=True, group=True)` where supported, a fixed base seed and four startup trials, and requests categorical and stable integer proposals conditional on active parents. Numerical design levels are expanded through global samples, interval midpoints and local neighbors of both high and low observations; numerical domains remain bounded by the recorded hardware/context-derived limits. The internal study is reconstructed each fit; the persistent training source is SQLite, not serialized sampler state. Candidate utility additionally uses a mixed numeric/categorical kernel model: normalized numeric distance and categorical mismatch, exponential kernel weighting, median-aggregated log throughput and log cost, local variance/distance-based uncertainty, normal-approximation improvement and novelty bonus divided by predicted elapsed seconds. The uncertainty estimate is heuristic, not calibrated posterior uncertainty or measured information gain. Invalid proposals are not fabricated observations.

The interaction policy generates pair-coverage candidates and a two-level Walsh-contrast fractional-factorial candidate set (up to 32 rows), crossover and mutation, including configurations from low-performing observations. Constraints and adaptive selection may break orthogonality and balance. Novelty uses configuration distance; random search accepts the first valid sampled configuration without performance-score filtering. This is protected random sampling conditional on feasibility, not uniform sampling over every possible canonical feasible combination. Independent repeat checks reload the model. Pareto reporting preserves generation/prefill trade-offs; the optimizer is not a formal multi-objective Bayesian optimizer. The final score uses observed multi-context workloads; it is not a proof of an absolute optimum.

## Method status matrix

| Method | Status and evidence boundary |
| --- | --- |
| Adaptive hyperparameter/configuration search | Implemented; synthetic search tests passed; not physically compared |
| Multivariate grouped TPE / model-based optimization | Implemented through optional Optuna, pinned at 5.1.0 in `pyproject.toml`; the `optuna` leg of the `verify` CI job installs that extra and runs the test suite; no hardware convergence evidence |
| Mixed numeric/categorical surrogate modelling | Implemented and tested; heuristic uncertainty and expected improvement per elapsed second |
| DoE and fractional factorial designs | Partial: systematic candidate generation; actual orthogonality, resolution and balance not guaranteed |
| Covering arrays / combinatorial testing | Partial: uncovered-pair scoring; no complete constrained covering-array guarantee |
| Taguchi orthogonal arrays | Proposed; no formal design or analysis implemented |
| Random search | Implemented and protected; also a future standalone comparison baseline |
| Quasi-random / Sobol / Latin hypercube | Proposed; no verified implementation |
| Evolutionary optimization | Partial: mutation/crossover; not a full population-based evolutionary algorithm |
| Novelty Search | Partial: parameter-space distance heuristic, not a formal behavior-space novelty archive |
| Quality Diversity / MAP-Elites | Proposed; Pareto reporting is not an elite-cell archive |
| Surprise-driven exploration / active learning / information gain | Partial motivation: heuristic uncertainty/novelty, not formal surprise or entropy acquisition |
| Successive Halving / Hyperband / BOHB | Proposed comparators; current short-to-long promotion is not any of these algorithms |
| SMAC | Proposed comparator; not installed or implemented by the software |
| Multi-fidelity experimentation | Implemented adaptive promotion with 512/2,048/8,192 prompts; synthetic ranking regression passed; recall untested |
| Pareto optimization | Implemented non-dominance reporting for generation and prefill; no formal Pareto search guarantee |
| Transfer/meta-learning | Partial: explicit resume of exact-signature Autoference observations and opt-in external unscored configuration hypotheses; cross-environment transfer untested |
| Hardware-aware bottleneck analysis | Partial discovery and safety telemetry; explicit performance bottleneck model proposed |

Compare under equal end-to-end wall budgets, including failed attempts, setup, warm-up and final verification, against manual profile, OFAT, pure random, grid where feasible, and a separately specified Bayesian baseline. Report best validated result versus budget, coverage, repeatability, failure rate, and uncertainty. BOHB and SMAC are relevant future baselines (Falkner et al., 2018; Lindauer et al., 2022), not implemented alternatives. The [references](../literature/references.md) provide background; performance improvements in their original domains are not evidence of improved inference here.

## Prospective collective learning

The [CR-001 specification](../../docs/architecture/reciprocal-research-participation.md) establishes collective learning as a separate future research direction. Similarity-based retrieval, hardware embeddings, transfer/multitask and meta-learning, hierarchical optimization, global surrogates, active learning, distributed design and federated alternatives remain proposed; the current local resume mechanism is not their implementation. Compare methods against strong cold-start local policies and exact-profile retrieval on held-out environments, including full prior-evidence and communication costs, negative transfer, uncertainty, calibration and privacy risk. Protected exploration remains independent of shared predictions. Assess zero-history and sparse-history cold starts, transfer failures, hardware and participant imbalance, stale/incompatible evidence, software-version drift, and calibrated abstention. Compare source-selection and weighting strategies on disjoint hardware/environment and temporal strata; keep prior observations outside held-out evaluation. Include equal-budget local-only comparators and fixed-target cost comparisons; measure actual elapsed time, device-seconds, energy and specified infrastructure costs rather than using throughput alone. Use the zero-history local optimizer as a fallback whenever shared evidence is insufficient or adverse. Predecessor-script measurements are excluded from the initial collective corpus, predictive training and published Autoference results; separately opted-in unscored configuration hypotheses are not empirical training data. The [research questions](../questions/collective-learning.md) and [prospective protocol](../protocols/collective-learning-v1.md) specify candidate evaluations and evidence boundaries; no collective performance finding is asserted.
