# Contributing

Research contributions and software changes are welcome when they remain proportional to the evidence. Read [AGENTS.md](AGENTS.md), [safety and quality](docs/safety-and-quality.md), and the [benchmark protocol](research/protocols/benchmark-v1.md) before making changes.

For software changes, describe the problem, affected module, exact intended behavior, safety/quality impact, and tests. Include regression tests; install the verification extra (`python3 -m pip install '.[verification]'` in a virtual environment), then run `python3 tools/run_tests.py` and `python3 tools/verify_repository.py` from a checkout. The harness explicitly records the topology-dependent skip on constrained hosts. Small commits and a pull request are preferred; preserve existing history and do not bypass CI. Document any change to data schema, protocol signature, search behavior or hardware requirements.

For research contributions, identify the hypothesis, protocol version, environment, independent/dependent variables, controls, configuration, workload, repetition and uncertainty. Provide sanitized machine-readable evidence. Negative, failed and inconclusive results are as relevant as positive ones. State whether analysis was exploratory or prospectively specified; do not infer general superiority from a single machine or selected winner.

Do not attach unreviewed logs or model weights. Obtain redistribution rights for third-party code and data. By contributing, use the license applicable to the contributed material and explicitly identify third-party exceptions. No external affiliation or independent validation is implied by a contribution. Security concerns should follow [SECURITY.md](SECURITY.md).
