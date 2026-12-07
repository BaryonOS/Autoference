# Security and safe operation

Autoference is early-stage research software, not a hardware safety certification. Do not run model experiments as root, use untrusted binaries, or bypass the watchdog/cgroup checks. The local engine is bound to loopback; the code may record ephemeral API credentials and local process arguments in private output. Do not distribute raw outputs without reviewing and redacting them. Unknown runtime flags are not executed automatically.

Report suspected vulnerabilities or unsafe behavior using GitHub private vulnerability reporting if enabled for this repository. If unavailable, contact the repository maintainer through an established private channel. Do not include secrets, raw diagnostic logs, or personal data in public issues. Report the affected Git commit, minimal sanitized reproduction, expected/observed behavior, and whether a real machine was involved. Do not deliberately reproduce an unsafe hardware failure.

There is no guaranteed support or remediation schedule. The [binding safety invariants](docs/safety-and-quality.md) apply even to experiments intended to reproduce a fault.
