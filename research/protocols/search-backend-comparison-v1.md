# SB-P1 — Search backend comparison at matched budgets

Date: 2026-12-23. Status: proposed, not frozen; no result exists. It serves register task O06.1 and decision 4 of [ADR-010](../../docs/architecture/adr-010-rust-native-product-runtime.md), and authorizes no run. Code was read at commit `80f0936b`.

## 1. Question and hypothesis

Can the built-in kernel surrogate replace the optional Optuna backend without a relevant loss in the result of a session?

H0: it loses the margin of section 8 or more. H1: it loses less. The test is one-sided (non-inferiority), because a better replacement is also acceptable.

## 2. Behaviour that shapes the design

- `Search.mode` deals 20 slots: 7 exploit, 4 interaction, 4 novelty, 3 random, 2 verify. Only exploit turns consult the backend. `ResearchProgress.protected_retry` can add random or novelty rounds.
- `ModelSearch.proposals` returns at most 12 configurations. `Search.choose` puts them in a pool. On every second exploit turn, with at least four distinct measured configurations and no plateau, the pool holds only these proposals. On other exploit turns the engine adds its own candidates. `Surrogate.utility` ranks the pool in both cases.
- With the `fallback` backend, `proposals` returns an empty list. A differs from B only through the Optuna proposals.
- Failed, timed-out and unsafe attempts never train the surrogate. An unsafe attempt ends the session.

## 3. Arms

| Arm | Definition | Role |
|---|---|---|
| A | Python with Optuna TPE, version pinned in `pyproject.toml` | Current research baseline |
| B | Python with the kernel surrogate, `fallback` | First verdict, against A |
| C | Rust port of the surrogate; does not exist yet | Later verdict, against B and A |
| Manual | The named primary reference, without search | Comparator |
| Random | `Search.choose` with `strategy_override='random'` on every turn | Comparator and control |
| One-factor | One setting at a time from the base configuration, best level kept; not implemented | Comparator |

The first verdict needs only A and B; Random shows whether the tasks can separate methods. Comparators get the same estimate and interval, without a verdict.

## 4. Contract tests

Every backend passes these first. They address the shared interface (`proposals` and `Search.choose`), not TPE internals.

- At most `count` proposals; an empty list is valid.
- Values lie in the declared domain; inactive settings keep the base value.
- Equal input and seed give equal output within one implementation.
- An expired deadline stops proposals; an error leads to the recorded fallback.
- Outside verify turns, `choose` returns an admitted, untried configuration or none.

Python draws with Mersenne Twister, the Rust selection code (`next_random`) with SplitMix64. Equal seeds therefore give different trajectories in B and C. For the selector alone, both rank one recorded candidate pool with the same history; the order must agree within a declared numerical tolerance.

## 5. Tasks

**Stage 1, replay.** A task is one hardware class, model, KV precision and measurement protocol with a frozen response surface (Eggensperger et al., 2015). It returns status, duration, screen metrics and final metrics, and gives both sessions of a pair the same answer for the same configuration. Recorded configurations give *replayed* values. Others give *predicted* values from a model frozen beforehand. That model is neither a kernel surrogate nor a Parzen estimator, since either would favour an arm.

Entry rule: a qualified reference; a randomized sample with screen and final measurements, failures included; and a held-out rank correlation whose one-sided 95 % lower bound is at least 0.8 (proposed, open until the pilot). A surface can rank well overall and still misplace the few best configurations, which decide the outcome. So among the held-out configurations, the one that the surface predicts as best must also measure within `delta_task` of the best measured one, in `ln(score)` (proposed, open). The [evidence registry](../results/evidence.md) lists no physical result, so no eligible task is known today.

**Stage 2, physical.** The same comparison produces *measured* values. It needs its own authorization and an exclusive measurement window. Arm order is randomized within pairs, and reference runs track drift. After the search, the chosen configuration and the reference each get one fresh final measurement, which decides `y`. Its time is charged equally to both arms. Every value keeps its label; stage 1 and stage 2 results are never pooled.

**Domain.** A and B use the full domain of the task. Comparisons with C use the common domain only: `cpu_screen_pool` draws affinity, threads, batch threads, batch and micro-batch. That result says nothing about other settings, and does not exercise conditional ones.

## 6. Pairing, budgets and deadlines

A pair shares task, seed, budget and references; imported hypotheses are empty. A and B also diverge under equal seeds, because they consume the shared random stream differently. Pairs are compared on outcome per budget only.

- **Primary budget:** elapsed time of an `extended` session, 240 minutes (proposed, open). Secondary: 45 and 1,440 minutes.
- **Charged:** every attempt in the reference, screen, verify and final phases at full duration, including failed and timed-out attempts.
- **Second axis:** screened configurations, counting failed and timed-out attempts.
- **Replay deadlines:** a virtual clock replaces host time. `choose` receives `deadline=None`, and each selection round costs every arm the same fixed time. Otherwise the faster backend would get more proposals.
- **Physical deadlines:** the product limits apply; truncated rounds are counted.

## 7. Outcomes

**Primary:** `y = ln(score)`, where `score` compares the final metrics of the best configuration that passes `final_validation_pass` with those of the reference. The reference is itself eligible, so a session without a better qualified configuration, or ended by an unsafe attempt before one, has `y = 0`. In stage 2 the metrics come only from the fresh confirmation run of both (section 5): the measurement that selected a configuration favours lucky noise. A chosen configuration that fails its confirmation has `y = 0` and is counted as such. The paired difference is `d = y(B) - y(A)`. In stage 2 a session whose reference fails qualification has no `y`; the pair is reported as missing with its reason, and the verdict must also hold when every missing `d` takes the lowest value observed in its task.

**Secondary, for every arm:**

- attempts by status; failures are never dropped and never recorded as zero throughput;
- search cost: elapsed time, attempts, and measured selection time;
- quality: pass rate of the seven smoke checks, which show no general quality;
- fidelity rank transfer: rank correlation between the 512-token screen and the weighted final result on the randomized sample;
- energy per session. The engine records none; it stays missing, not zero, until a validated meter exists.

## 8. Margin

Proposed: `delta = 0.02` over all tasks (about 2 %) and `delta_task = 0.05` for each task. The Autoference Builder workstream confirmed them as proposed values. They are frozen after the pilot.

The [hypothesis register](../questions/hypotheses.md) uses 5 % as the practical effect threshold. The overall margin must be clearly smaller, and at most half the advantage of A over Random in the pilot; otherwise a backend that loses most of the benefit could pass. If the pilot shows a smaller advantage, the tasks are unfit; the margin does not move. Noise raises the number of pairs, never the margin.

The pilot runs A against A and A against Random, never B. Its seeds are not reused.

## 9. Analysis

- **Estimate:** the mean over tasks of the mean `d` per task.
- **Interval:** percentile bootstrap that resamples pairs within each task, 10,000 resamples (Agarwal et al., 2021).
- **Pass:** the one-sided 95 % lower bound lies above `-delta`, and that of every task above `-delta_task`.
- **Equivalence** is claimed only if the 90 % interval also lies within `±delta` (Schuirmann, 1987).
- **Assumptions:** pairs are independent, tasks are fixed, and there are enough pairs for a percentile interval.
- **Controls:** A against A uses different listed seeds in the two sessions, because equal seeds would replay the same session. It fails if the two-sided 95 % interval of its mean `d` excludes zero. Without any defect that happens in about 5 % of cases, and the report states this rate. Random against A must not pass.

**Sensitivity analyses, not confirmatory:**

1. Pool step off: on every exploit turn with at least four distinct measured configurations, A returns the first admitted Optuna proposal, without surrogate ranking or engine candidates. B is unchanged, because it has no proposals of its own. The product has no such switch; the harness must add it.
2. Each arm is charged its own measured selection time.

**Sample size:** the verdict needs the overall bound and every task bound together, so `N` is the smallest number of pairs that gives the joint verdict 90 % power when the true difference is zero. It is found by simulation with the pilot spread of each task, the planned bootstrap and the planned number of tasks; the script and its seed are frozen with the protocol. A power of 90 % for each bound alone is not enough, because the joint power falls with every task.

A normal approximation gives the starting point: `(1.645 + 1.282)² s² / delta² = 8.6 s² / delta²` pairs in total for the overall bound, the same with `delta_task` for each task, and `(1.645 + 1.645)² = 10.8` instead of 8.6 for equivalence (Julious, 2004). `s` is the within-task standard deviation of `d`, unknown today. The upper 80 % confidence limit from the A against A pilot is used (Browne, 1995). If B varies more, the interval widens; `N` does not change.

**Stopping rule:** `N` is fixed in advance and analysed once. Runs stop early only for safety or a harness defect. Stage 2 is sized from its own pilot. If the window cannot hold that number, it reports estimates and intervals without a verdict.

## 10. Exclusions and deviations

No run is excluded because of its outcome. A pair is replaced only for a harness defect or a contaminated window, judged without seeing outcomes; both records stay. An arm A session that falls back to the surrogate stays in arm A and is counted.

Deviations are dated and give the reason and the data already seen. Margins, tasks and seeds do not change after the first run of A against B; a change needs a new version.

## 11. What each result leads to

| Result | Consequence |
|---|---|
| Contract test fails | Repair first; no verdict |
| A control fails | No verdict; these tasks and budgets cannot support one |
| Primary passes | Port the surrogate; no Rust TPE. Python search is retired only after C passes |
| Primary passes, pool-off analysis does not | As above, and the report states plainly that Optuna contributes little in this loop, without calling the methods equal |
| Upper one-sided 95 % bound of `d` below `-delta` | The surrogate is worse by more than the margin; a Rust TPE becomes a candidate |
| Anything else | Inconclusive: evidence of neither difference nor equivalence. Optuna stays; no Rust TPE on this basis |

If B shows a kind of unsafe attempt that A does not, replacement waits for review whatever `y` shows.

## 12. Open before freezing

- Harness with virtual clock, all phases, pool-off switch and one-factor arm.
- Eligible tasks, their number, and the pilot values for `s` and the margin check.
- Fixed selection cost, numerical tolerance, primary budget and energy meter.
- Simulation script for `N`, and the checks of the response surface.

Freezing is a commit with task hashes, seeds, `N`, margins, versions and the hash of the analysis script. Results cite it.

## 13. Limits

- Predicted values are not measurements; the report gives their share per arm, also among the reported best configurations.
- A replay verdict does not complete O06.1, which needs independent physical runs with the native arm.
- The result holds for the listed tasks, one Optuna version and one objective, not for several objectives or changing workloads.
- No speed-up is promised. All eligible attempts and negative or inconclusive results are kept and reported.

## References

Bibliographic details were checked against public indexes; the full texts were not reread.

- Agarwal, R., et al. (2021). Deep reinforcement learning at the edge of the statistical precipice. arXiv:2108.13264
- Browne, R. H. (1995). On the use of a pilot sample for sample size determination. doi:10.1002/sim.4780141709
- Eggensperger, K., et al. (2015). Efficient benchmarking of hyperparameter optimizers via surrogates. doi:10.1609/aaai.v29i1.9375
- Julious, S. A. (2004). Sample sizes for clinical trials with normal data. doi:10.1002/sim.1783
- Schuirmann, D. J. (1987). A comparison of the two one-sided tests procedure and the power approach. doi:10.1007/BF01068419
