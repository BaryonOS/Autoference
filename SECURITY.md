# Security and safe operation

## Publication checks

The required verification matrix runs the offline publication check on Git
objects before the build. Use the same checks locally with
`git -c core.hooksPath=.githooks commit` and
`git -c core.hooksPath=.githooks push` after reviewing the hooks. Keep any
existing hooks in place and chain these checks if needed. No hook is
installed globally. Use GitHub noreply metadata for publishing.

The checks cover the index, proposed message, Git identities, filenames and
outgoing commits, including intermediate revisions. New remote refs,
unavailable previous commits and manual verification runs scan the entire
reachable history. Shallow checkouts cannot establish this evidence and
are refused. Quoted device fields, common authorization headers and model
repository token markers are checked in addition to private paths and Git
identities. Four exact synthetic test lines exercise Windows paths,
a non-loopback refusal and a forbidden host field. Multiline matches
cannot use a single-line exemption. Both quoted and unquoted access
token and API key markers are checked. Review any
changes to these fixtures. Local refusals report a category only. Inspect
the affected objects privately. Never post raw hits. For an existing
disclosure, suspend the affected publication and use private reporting.
A later deletion cannot remove earlier Git objects.

These are common marker checks with an 8 MiB per-blob limit. They cannot
identify arbitrary names, encoded or compressed secrets, or rare combinations
of research fields. Keep secret scanning, push protection, package inspection
and independent disclosure review in place. No empirical upload is authorized.

## Reporting

Autoference is early-stage research software, not a hardware safety certification. Do not run model experiments as root, use untrusted binaries, or bypass the watchdog/cgroup checks. The local engine is bound to loopback; the code may record ephemeral API credentials and local process arguments in private output. Do not distribute raw outputs without reviewing and redacting them. Unknown runtime flags are not executed automatically.

Report suspected vulnerabilities or unsafe behavior using GitHub private vulnerability reporting if enabled for this repository. If unavailable, contact the repository maintainer through an established private channel. Do not include secrets, raw diagnostic logs, or personal data in public issues. Report the affected Git commit, minimal sanitized reproduction, expected/observed behavior, and whether a real machine was involved. Do not deliberately reproduce an unsafe hardware failure.

There is no guaranteed support or remediation schedule. The [binding safety invariants](docs/safety-and-quality.md) apply even to experiments intended to reproduce a fault.

The [proposed collective architecture](docs/architecture/reciprocal-research-participation.md) introduces no active network service or data transmission. Any future implementation requires independent threat modeling, security/privacy review and explicit authorization. Recommendations must be declarative and locally validated, never executable instructions or a privileged remote control channel. Test compromised services, malformed/replayed contributions, poisoning, withdrawal and offline operation before any separately approved pilot.
