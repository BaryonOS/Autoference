# O05.2 — Reversible advice for paired settings

At `a1db3e4275e6b81ed3947348209f3073ef1df14d`, the native saved-setting comparison uses the MIT, dependency-free `autoference_parameter_domain::paired::recommend_v1` interface. It compares a candidate directly with the incumbent in the same rounds. Missing samples, insufficient improvement or excessive warm slowdown leave the incumbent unchanged.

Use comparable, bounded measurements and revision-bound setting identities. A recommendation proposes the candidate only against its original baseline. Rollback returns the baseline only while the proposed setting remains current and the caller confirms that restoration is still eligible. The caller owns consent, locking, verification, persistence and enforcement. The interface requires no service, network or boot hook.

The domain and saved-setting tests passed. A standalone disposable UEFI fixture exercised both directions with synthetic settings under QEMU. An intentionally wrong restoration expectation failed. This does not establish operating-system integration, physical performance or production recovery. The next integration step is to revalidate current compatibility and admission before activation.
