# Research and development roadmap

This is a prioritized research plan, not a claim of implementation or delivery dates.

1. **Physical feasibility and instrumentation.** On explicitly authorized Linux hardware, verify cgroup enforcement, model identity, actual allocations, log and counter semantics, GPU placement, abort recovery and MTP. Retain negative results and refuse unsafe configurations. No performance claim until repeat measurements exist.
2. **Reproducible reference studies.** Freeze a comparable Q8_0 baseline and measured workload set. Compare the hybrid policy with manual, random and one-factor-at-a-time baselines under equal wall budgets and paired seeds. Establish effects and uncertainty across independent runs; retain all attempted trials.
3. **Interaction and screening validity.** Quantify pair coverage, factorial aliasing, workload-dependent rank reversals and the cost of model reloads. Add more occupancy levels only when safe; distinguish capacity from occupancy. Establish a separate general-quality/non-inferiority protocol.
4. **Portable execution and data.** Introduce a namespaced adapter interface without weakening supervision. Test other Linux devices before additional OS backends, then define equivalent isolation requirements for Windows/macOS. Implement sanitized schema export, reproducible figures and measurement validation.
5. **Optimization comparisons.** Evaluate BOHB, SMAC, formal QD/MAP-Elites, Sobol sampling, calibrated uncertainty, empirical bottleneck selection and transfer learning against the current approach. Compare discovery cost, not just winning score.
6. **Archival publication.** Freeze immutable versioned software and reviewed datasets, validate citation metadata, verify rights and obtain approval before registering a DOI or external archival service. Seek independent replication; publish negative findings and methodological limitations.

Open uncertainties and current evidence are tracked in [research registry](research/results/evidence.md). Priorities can change in response to evidence, not merely attractive benchmark scores.
