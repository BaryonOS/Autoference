# Scientific and technical references

This is an initial methodological reference set, not a systematic literature review or a novelty assessment. The methods have been applied in other domains; their published performance does not establish Autoference's inference performance. Versions and revisions of the local engine must be recorded with each future experiment; mutable upstream documentation links do not establish the revision used by the original implementation.

## Optimization and experimental design

Akiba, T., Sano, S., Yanase, T., Ohta, T., & Koyama, M. (2019). Optuna: A next-generation hyperparameter optimization framework. In *Proceedings of the 25th ACM SIGKDD International Conference on Knowledge Discovery & Data Mining* (pp. 2623–2631). https://doi.org/10.1145/3292500.3330701

Bergstra, J. S., Bardenet, R., Bengio, Y., & Kégl, B. (2011). Algorithms for hyper-parameter optimization. *Advances in Neural Information Processing Systems, 24*. https://proceedings.neurips.cc/paper/2011/hash/86e8f7ab32cfd12577bc2619bc635690-Abstract.html

Bergstra, J., & Bengio, Y. (2012). Random search for hyper-parameter optimization. *Journal of Machine Learning Research, 13*, 281–305. https://jmlr.org/papers/v13/bergstra12a.html

Falkner, S., Klein, A., & Hutter, F. (2018). BOHB: Robust and efficient hyperparameter optimization at scale. *Proceedings of Machine Learning Research, 80*, 1437–1446. https://proceedings.mlr.press/v80/falkner18a.html

Kuhn, D. R., Kacker, R. N., & Lei, Y. (2010). *Practical combinatorial testing* (NIST SP 800-142). National Institute of Standards and Technology. https://doi.org/10.6028/NIST.SP.800-142

Lehman, J., & Stanley, K. O. (2011). Abandoning objectives: Evolution through the search for novelty alone. *Evolutionary Computation, 19*(2), 189–223. https://doi.org/10.1162/EVCO_a_00025

Li, L., Jamieson, K., DeSalvo, G., Rostamizadeh, A., & Talwalkar, A. (2018). Hyperband: A novel bandit-based approach to hyperparameter optimization. *Journal of Machine Learning Research, 18*(185), 1–52. https://jmlr.org/papers/v18/16-558.html

Lindauer, M., Eggensperger, K., Feurer, M., Biedenkapp, A., Deng, D., Benjamins, C., Ruhkopf, T., Sass, R., & Hutter, F. (2022). SMAC3: A versatile Bayesian optimization package for hyperparameter optimization. *Journal of Machine Learning Research, 23*(54), 1–9. https://jmlr.org/papers/v23/21-0888.html

Mouret, J.-B., & Clune, J. (2015). *Illuminating search spaces by mapping elites* [Preprint]. arXiv. https://arxiv.org/abs/1504.04909

National Institute of Standards and Technology. (n.d.). Fractional factorial designs. In *NIST/SEMATECH e-handbook of statistical methods*. https://itl.nist.gov/div898/handbook/pri/section3/pri334.htm

## Research software and reproducibility

Barker, M., Chue Hong, N. P., Katz, D. S., Lamprecht, A.-L., Martinez-Ortiz, C., Psomopoulos, F., Harrow, J., Castro, L. J., Gruenpeter, M., Martinez, P. A., & Honeyman, T. (2022). Introducing the FAIR Principles for research software. *Scientific Data, 9*, Article 622. https://doi.org/10.1038/s41597-022-01710-x

Smith, A. M., Katz, D. S., Niemeyer, K. E., & FORCE11 Software Citation Working Group. (2016). Software citation principles. *PeerJ Computer Science, 2*, e86. https://doi.org/10.7717/peerj-cs.86

Citation File Format contributors. (n.d.). *Guide to Citation File Format schema version 1.2.0*. https://github.com/citation-file-format/citation-file-format/blob/main/schema-guide.md

Zenodo. (n.d.). *CITATION.cff file*. https://help.zenodo.org/docs/github/describe-software/citation-file/

FAIR4RS and Software Citation Principles motivate accessible versioned metadata, clear licensing, provenance and qualified references. Autoference does not claim formal compliance or a registered DOI; future archival requires maintainer authorization.

## Primary technical documentation

- ggml-org. (n.d.). *llama.cpp server documentation*. https://github.com/ggml-org/llama.cpp/tree/master/tools/server
- ggml-org. (n.d.). *Speculative decoding documentation*. https://github.com/ggml-org/llama.cpp/blob/master/docs/speculative.md
- ggml-org. (n.d.). *Speculative decoding implementation*. https://github.com/ggml-org/llama.cpp/blob/master/common/speculative.cpp
- ggml-org. (n.d.). *Model loading*. https://github.com/ggml-org/llama.cpp/blob/master/src/llama-model.cpp
- ggml-org. (n.d.). *GGUF specification*. https://github.com/ggml-org/ggml/blob/master/docs/gguf.md
- Optuna contributors. (n.d.). *TPESampler*. https://optuna.readthedocs.io/en/stable/reference/samplers/generated/optuna.samplers.TPESampler.html (software integration tested with 4.8.0; this is a mutable documentation link).
- Linux kernel developers. (n.d.). *Control group v2*. https://docs.kernel.org/admin-guide/cgroup-v2.html
- systemd developers. (n.d.). *systemd.resource-control*. https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html

The technical links above are retained from the inspected original release. Local help, runtime evidence and source revision remain necessary for compatibility decisions.
