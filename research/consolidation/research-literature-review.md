# Consolidated scientific foundation

**Status:** editorially checked, reconstructed research supplement; prospective and not independently peer reviewed. Autoference-specific empirical conclusions remain unvalidated.

## 1. Scope and inference boundaries

The programme addresses local heterogeneous AI inference as a constrained optimization problem. Performance is not a single device property: prefill, decode, model initialization, cache reuse, context occupancy, memory placement, transfer, synchronization and task completion can have distinct bottlenecks. The selected model, tokenizer, context capacity, decoding semantics, system integrity and safety define constraints, not negotiable objective terms. A published improvement for a different workload is not an Autoference result. No physical measurements are supplied by this package.

The original independent investigation and collective-learning supplement are available as narratives, not as the reported original archives. The completed consolidation retained eight core references; this reconstruction additionally retains directly relevant records from the earlier narratives to preserve scientific rationale. The 21 retained works were checked against available primary publication records, author manuscripts or original abstracts during a bounded editorial pass on 7 December 2026. The [source verification register](reference-verification.csv) records the access level, corrections and limitations. The [canonical bibliography](../literature/references.md) remains authoritative for existing repository material; the present review is supplementary. No systematic search or independent replication is claimed.

## 2. Memory, execution and hardware heterogeneity

FlashAttention demonstrates that IO-aware tiling can reduce movement between memory hierarchy levels while computing exact attention in mathematical terms (Dao et al., 2022). Numerical equivalence in finite precision and availability for a particular engine/backend remain separate questions. The evidence supports investigating memory traffic and kernel selection, not importing published speedups.

The independent report also identified KV allocation and fragmentation as serving-level bottlenecks (Kwon et al., 2023), tensor placement across GPU/CPU/storage with workload-specific scheduling (Sheng et al., 2023), and activation-locality-dependent CPU–GPU cooperation (Song et al., 2024). These sources motivate candidate families. The final PowerInfer paper was substituted for its earlier preprint. FlexGen also describes low-bit compression; its overall system performance must not be attributed to unchanged-precision placement alone. Datacentre batch throughput, latency-insensitive offload and model-specific sparsity cannot be directly extrapolated to interactive consumer inference.

Prefix reuse may reduce repeated prompt computation when the full cache identity and actual shared prefix are valid; the definitive SGLang paper motivates investigating the reuse of state across related requests (Zheng et al., 2024). A cache hit is not intrinsically a decode acceleration or evidence of equivalent output. Reuse must satisfy the full cache identity and model-quality requirements. Speculative sampling is conceptually distinct from model pruning: its correction procedure recovers the target distribution under the specified correction algorithm and assumptions, subject to finite-precision effects (Chen et al., 2023). The proposed protocol therefore records acceptance, rejected draft work, verification, actual emitted tokens and end-to-end cost. Approximate attention, quantization changes, lossy cache formats and altered routing must be separated from exactness claims.

A capability-oriented representation should distinguish physical presence, theoretical feasibility, software support, experimental validation, unsupported and unknown capabilities. Shared memory does not imply free synchronization; an exposed ISA does not imply optimized kernels; peer-access availability does not imply useful bandwidth. Engine-specific source/version discovery must precede any executable configuration. The compatibility matrix is an investigative inventory, not an endorsement of hardware support.

## 3. Experimental search and organized serendipity

Random search is an essential independent comparator. Bergstra and Bengio (2012) demonstrated why grids can waste trials in a space dominated by a subset of dimensions. This finding does not establish that random search universally wins under a conditional hardware-constrained objective. The recommended prospective hybrid uses feasibility filtering, interaction coverage, conditional model-based search, protected random/novelty exploration and confirmatory validation. Conditional TPE or forest surrogates, design-based screening and Pareto selection are candidates rather than validated project capabilities.

Hyperband and BOHB provide precedents for resource allocation across fidelities (Falkner et al., 2018; Li et al., 2018). For local inference the short-context, short-output or low-repetition surrogate may rank candidates differently from a long-context workload. Consequently, early elimination requires empirical proxy validation; the mere existence of a multifidelity method cannot justify pruning.

Novelty search and quality-diversity provide conceptual precedents for retaining interesting alternatives rather than a single scalar winner (Lehman & Stanley, 2011; Mouret & Clune, 2015). The original report treated them as indirect evidence. Organized serendipity is a project-specific principle, not an established claim of scientific novelty. Safe settings with weak predicted effects, and settings that failed individually, remain eligible for protected exploration and controlled interaction tests. A safety-incompatible candidate is never eligible for exploration.

## 4. Measurement and quality

Systems-performance variability and adaptive selection justify randomized or counterbalanced repeated measurements, relative effects and independent confirmation. The earlier report cited Georges et al. (2007), Kalibera and Jones (2013), and Russo and Zou (2016) as methodological precedents. These do not prescribe a universal repetition count or inference-effect threshold. Failed and aborted runs remain in the denominator of search-cost analyses. An observed performance gain on optimization workloads alone does not establish generalization.

A mathematically equivalent algorithm, a numerically equivalent kernel and empirically bounded quality preservation are distinct propositions. A lack of statistically significant degradation is insufficient to establish equivalence. Quality margins, endpoints and decision rules must be declared before confirmation. The candidate must retain model identity, actual context, task semantics and truthful token accounting; a separately authorized lossy investigation must be labeled accordingly.

## 5. Collective learning and transfer limits

In the studied adaptation setting with labeled source and unlabeled target data, covariate shift does not by itself guarantee successful learning; source–target assumptions are necessary (Ben-David et al., 2010). Controlled negative-transfer studies show that source information can harm target outcomes (Wang et al., 2019). These establish the importance of an explicit evidence-compatibility decision, not a numerical hardware-similarity threshold.

Transfer-HPO studies provide a rationale for exploring warm starts (Perrone et al., 2018). Hardware-adaptive meta-learning in neural architecture search indicates that few-shot latency adaptation to unseen devices is an investigable direction (H. Lee et al., 2021). Neither demonstrates successful transfer for Autoference across engine, driver, model and context regimes. Calibration may fail under covariate shift (Park et al., 2020); point accuracy must therefore be evaluated separately from predictive coverage, selective risk and abstention.

A zero-history system must retain local-only operation. Historical data is not automatically beneficial; eligible evidence can be sparse, imbalanced, correlated or stale following software/firmware changes. Private Mode is default. Opt-in, provenance, compatibility, uncertainty and local authorization are gates. A distributed coordinator may propose declarative candidates but may not run arbitrary remote code. Neither legal anonymity nor a deployed collective service is established here.

## 6. Cost and energy

Cost-aware optimization motivates charging the full cost of heterogeneous evaluations rather than merely counting completed trials (E. H. Lee et al., 2021). Energy-reporting work motivates defined instrumentation and measurement boundaries (Henderson et al., 2020). Both records were checked at the primary abstract and metadata level; they motivate measurement boundaries but establish no Autoference savings. Equal-budget validated utility and cost to an equal validated target are distinct estimands. Account separately for local participant overhead and amortized programme-level cost; a local reduction does not guarantee a programme-level reduction. TDP multiplied by elapsed time is not measured energy. Report missing counters as unavailable.

## 7. Appraisal and contradiction

The evidence supports studying these mechanisms. It does not establish universal acceleration, a superior search method, reliable low-fidelity ranking, successful collective learning or an empirical reduction in energy. Short-context versus long-context performance, decode versus prefill, local versus amortized costs and transfer versus negative transfer are potentially conflicting outcomes requiring prospective testing. The evidence register classifies claims independently of publication prestige and distinguishes formal results from empirical evidence and project requirements. The review does not infer unavailable sample sizes, confidence intervals, conflicts, independent replication or source-code pins. Full methodological appraisal and complete retraction/correction checks remain incomplete; the corrected benchmarking manuscript and unresolved pagination discrepancy are documented in the verification register. No empirical claim is assigned E1 or E2 solely from the current source-access level. Formal claims are distinguished from empirical results.


## References

Ben-David, S., Lu, T., Luu, T., & Pál, D. (2010). Impossibility theorems for domain adaptation. In Y. W. Teh & M. Titterington (Eds.), *Proceedings of the Thirteenth International Conference on Artificial Intelligence and Statistics* (Vol. 9, pp. 129–136). PMLR. https://proceedings.mlr.press/v9/david10a.html

Bergstra, J., & Bengio, Y. (2012). Random search for hyper-parameter optimization. *Journal of Machine Learning Research, 13*(10), 281–305. https://jmlr.org/papers/v13/bergstra12a.html

Chen, C., Borgeaud, S., Irving, G., Lespiau, J.-B., Sifre, L., & Jumper, J. (2023). *Accelerating large language model decoding with speculative sampling* [Preprint]. arXiv. https://arxiv.org/abs/2302.01318

Dao, T., Fu, D. Y., Ermon, S., Rudra, A., & Ré, C. (2022). FlashAttention: Fast and memory-efficient exact attention with IO-awareness. In *Advances in Neural Information Processing Systems* (Vol. 35, pp. 16344–16359). NeurIPS. https://doi.org/10.52202/068431-1189

Falkner, S., Klein, A., & Hutter, F. (2018). BOHB: Robust and efficient hyperparameter optimization at scale. In J. Dy & A. Krause (Eds.), *Proceedings of the 35th International Conference on Machine Learning* (Vol. 80, pp. 1437–1446). PMLR. https://proceedings.mlr.press/v80/falkner18a.html

Georges, A., Buytaert, D., & Eeckhout, L. (2007). Statistically rigorous Java performance evaluation. *ACM SIGPLAN Notices, 42*(10), 57–76. https://doi.org/10.1145/1297105.1297033

Henderson, P., Hu, J., Romoff, J., Brunskill, E., Jurafsky, D., & Pineau, J. (2020). Towards the systematic reporting of the energy and carbon footprints of machine learning. *Journal of Machine Learning Research, 21*(248), 1–43. https://jmlr.org/papers/v21/20-312.html

Kalibera, T., & Jones, R. (2013). Rigorous benchmarking in reasonable time. In *Proceedings of the 2013 International Symposium on Memory Management* (pp. 63–74). Association for Computing Machinery. https://doi.org/10.1145/2464157.2464160

Kwon, W., Li, Z., Zhuang, S., Sheng, Y., Zheng, L., Yu, C. H., Gonzalez, J. E., Zhang, H., & Stoica, I. (2023). Efficient memory management for large language model serving with PagedAttention. In *Proceedings of the 29th Symposium on Operating Systems Principles* (pp. 611–626). Association for Computing Machinery. https://doi.org/10.1145/3600006.3613165

Lee, E. H., Eriksson, D., Perrone, V., & Seeger, M. (2021). A nonmyopic approach to cost-constrained Bayesian optimization. In C. de Campos & M. H. Maathuis (Eds.), *Proceedings of the Thirty-Seventh Conference on Uncertainty in Artificial Intelligence* (Vol. 161, pp. 568–577). PMLR. https://proceedings.mlr.press/v161/lee21a.html

Lee, H., Lee, S., Chong, S., & Hwang, S. J. (2021). Hardware-adaptive efficient latency prediction for NAS via meta-learning. In *Advances in Neural Information Processing Systems* (Vol. 34, pp. 27016–27028). NeurIPS. https://proceedings.neurips.cc/paper/2021/hash/e3251075554389fe91d17a794861d47b-Abstract.html

Lehman, J., & Stanley, K. O. (2011). Abandoning objectives: Evolution through the search for novelty alone. *Evolutionary Computation, 19*(2), 189–223. https://doi.org/10.1162/EVCO_a_00025

Li, L., Jamieson, K., DeSalvo, G., Rostamizadeh, A., & Talwalkar, A. (2018). Hyperband: A novel bandit-based approach to hyperparameter optimization. *Journal of Machine Learning Research, 18*(185), 1–52. https://jmlr.org/papers/v18/16-558.html

Mouret, J.-B., & Clune, J. (2015). *Illuminating search spaces by mapping elites* [Preprint]. arXiv. https://doi.org/10.48550/arXiv.1504.04909

Park, S., Bastani, O., Weimer, J., & Lee, I. (2020). Calibrated prediction with covariate shift via unsupervised domain adaptation. In S. Chiappa & R. Calandra (Eds.), *Proceedings of the Twenty Third International Conference on Artificial Intelligence and Statistics* (Vol. 108, pp. 3219–3229). PMLR. https://proceedings.mlr.press/v108/park20b.html

Perrone, V., Jenatton, R., Seeger, M. W., & Archambeau, C. (2018). Scalable hyperparameter transfer learning. In *Advances in Neural Information Processing Systems* (Vol. 31, pp. 6845–6855). NeurIPS. https://proceedings.neurips.cc/paper/2018/hash/14c879f3f5d8ed93a09f6090d77c2cc3-Abstract.html

Russo, D., & Zou, J. (2016). Controlling bias in adaptive data analysis using information theory. In A. Gretton & C. C. Robert (Eds.), *Proceedings of the 19th International Conference on Artificial Intelligence and Statistics* (Vol. 51, pp. 1232–1240). PMLR. https://proceedings.mlr.press/v51/russo16.html

Sheng, Y., Zheng, L., Yuan, B., Li, Z., Ryabinin, M., Chen, B., Liang, P., Re, C., Stoica, I., & Zhang, C. (2023). FlexGen: High-throughput generative inference of large language models with a single GPU. In A. Krause, E. Brunskill, K. Cho, B. Engelhardt, S. Sabato, & J. Scarlett (Eds.), *Proceedings of the 40th International Conference on Machine Learning* (Vol. 202, pp. 31094–31116). PMLR. https://proceedings.mlr.press/v202/sheng23a.html

Song, Y., Mi, Z., Xie, H., & Chen, H. (2024). PowerInfer: Fast large language model serving with a consumer-grade GPU. In *Proceedings of the ACM SIGOPS 30th Symposium on Operating Systems Principles* (pp. 590–606). Association for Computing Machinery. https://doi.org/10.1145/3694715.3695964

Wang, Z., Dai, Z., Póczos, B., & Carbonell, J. (2019). Characterizing and avoiding negative transfer. In *Proceedings of the IEEE/CVF Conference on Computer Vision and Pattern Recognition* (pp. 11293–11302). https://openaccess.thecvf.com/content_CVPR_2019/papers/Wang_Characterizing_and_Avoiding_Negative_Transfer_CVPR_2019_paper.pdf

Zheng, L., Yin, L., Xie, Z., Sun, C., Huang, J., Yu, C. H., Cao, S., Kozyrakis, C., Stoica, I., Gonzalez, J. E., Barrett, C., & Sheng, Y. (2024). SGLang: Efficient execution of structured language model programs. In *Advances in Neural Information Processing Systems* (Vol. 37, pp. 62557–62583). NeurIPS. https://doi.org/10.52202/079017-2000
