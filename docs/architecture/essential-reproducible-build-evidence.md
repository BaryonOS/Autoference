# Essential unsigned development build pinning and repeat evidence

P02.1 software-only slice, 2026-12-08. The existing three-target package workflow now selects and checks Rust 1.100.1 and Node 22.23.5 with npm 10.9.9, keeps Cargo/npm locks and unsigned packaging, disables incremental compilation and automatic npm caching, and uses the immutable setup-node action commit 8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce (v7.2.0). Rust version was observed in the three #79 native job logs; Node/npm were listed in the matching Linux runner image inventory (ubuntu24/20261129.29), and npm 10.9.9 is confirmed in the Node v22.23.5 source tree. No global user toolchain change.

Since 2026-12-23 the workflow selects Node 26.15.1 with npm 11.21.3.

Linux derives SOURCE_DATE_EPOCH from the checked-out commit and sets UTC. The existing manifest binds source and locked inputs to actual package bytes. Generate the same source's lockfile-scope SBOM and bind both metadata files, checksums and runner environment inventory in evidence-inputs.sha256. This is unsigned evidence, not cryptographic release trust or an installed SBOM. The package binary is not uploaded; only metadata is retained for seven days as ordinary CI evidence.

A second build from a clean independent local checkout of the exact source commit uses a separate Cargo target directory and npm install from lock, on the same ephemeral runner. It repeats the package layout and unprivileged preservation probe and compares SHA-256 of both actual packages, uncompressed control/data tar streams and extracted application binaries. This isolates build-directory effects without independent runner replication. Shared download caches and host dependencies remain common. The report retains differences, including negative reproducibility evidence; a mismatch does not falsely label the unsigned development package as reproduced or approve a release. Build, audit and evidence-generation errors still fail the job. No normalization or deletion of original artifacts to conceal differences.

The hosted OS image revisions, compiler/linker system components, apt resolution and all bundler inputs are not fully pinned. Runner package inventory is build-environment evidence, not an installed-component SBOM. No official reproducible release, cross-runner or Windows/macOS bit-equivalence, production signing, configured installation, physical operation or authorization inferred. The queue controller and workflow filters/job names are unchanged; coordinate broader coverage with F. Record observed repeat results after CI rather than assuming byte identity.

## Manual checkout-path crossover

The [Debian checkout crossover workflow](../../.github/workflows/essential-checkout-trial.yml) runs only on explicit dispatch. Protocol `P02.1-DEB-PATH-01` builds four clean unsigned Debian packages on one Linux runner in order A/B, then B/A. A is a stable path under the original workspace parent and B is a stable path under the runner temporary directory. The source commit and epoch, locked inputs, toolchains and logical Cargo target path remain fixed. Each cell recreates its checkout and target contents. The effective compiler path remap uses the same destination and derives its input prefix from each checkout.

The report records all four package and executable digests and per-section hashes, then contrasts the two paths at each within-round position and both positions at each path. Whole-file inequality remains visible when section names and hashes match. Location labels omit raw runner paths. The workflow retains only checksummed metadata. Shared package download caches and other sequential state can warm, and one crossover cannot separate arbitrary time drift or establish cross-runner reproducibility. Standard package checks continue on their existing workflow.

## Manual fixed-path archive comparison

Protocol `P02.1-DEB-ARCHIVE-01` selects `fixed_path` on the same manual workflow. It compares two builds with independently recreated contents at one checkout path and one target path. Source, lockfiles, toolchains, remapping, source epoch and runner are held constant. The report compares the original packages, extracted executable sections, and uncompressed control and data archives. The archive comparison records digest and member order, additions, removals and changed fields, including modification times and member content hashes. It reports differences even when the extracted executables match, without altering the observed packages. Only checksummed metadata is retained. The result is a same-runner observation on unsigned development packages.

## Local double-build development package

On an unprivileged x86-64 Linux builder with the pinned tools and development
dependencies, start in a clean checkout. Use a new output directory outside
that checkout. The command performs two independent builds at the same paths.

```sh
work="$(mktemp -d)"
python3 -m tools.essential_rebuild_checkout_trial --runner-temp "$work" \
  --fixed-path --package-output "$work/verified" > "$work/observations.json"
(cd "$work/verified" && sha256sum --check SHA256SUMS)
```

The optional output uses the existing audited Debian reassembly procedure
on each original with the source commit epoch, deterministic gzip, root
archive ownership and one compression thread. Both payloads must retain
their audited original semantics and pass the isolated lifecycle probe.
The original package, executable and archive digests remain in the report.
A difference in executable or reassembled bytes prevents export and leaves
the negative comparison on standard output. The tool checks the checkout,
lockfiles and artifact hashes again before returning one unsigned package,
manifest, checksum and comparison. It refuses to overwrite an existing
directory. The ordinary fixed-path and crossover diagnostics stay unchanged.

Equal reassembled bytes here cover only the same builder, checkout and target
paths within this invocation. Separate runs can have different temporary paths.
Independent paths, other hosts, raw Tauri output, installation, signing and
release acceptance require separate evidence.

### Linux package privacy

The checkout trial and unsigned Linux build remap the Cargo registry root
as well as the checkout. The Debian lifecycle and rebuild comparison inspect
both control and data members before installation or retention. They refuse
embedded home-directory prefixes in payloads and member metadata, including
UTF-16 paths in either byte order. The scanner hashes each regular member
while inspecting blocks of at most 1 MiB, retaining normalized prefix
overlap across short reads. The outer Debian archive extraction still uses
buffered subprocess output. Diagnostics omit untrusted member values.
The remapping trial requires an existing resolvable Cargo directory when
using an explicit Cargo home or its default under the home directory.
For a symlinked Cargo home it remaps both the configured and resolved
directory names. Both prefixes must be safe compiler arguments. An absent
directory, parent traversal or an unsafe alias stops the trial.
The one known Tauri media
plugin contains generic upstream hosted runner paths. Only the matching
filename and exact SHA-256 in the audit permit that payload. Review any
replacement before changing the digest.

The earlier local fixed-path pair matched but retained a local Cargo prefix.
Keep that negative result private and exclude those builds from distribution.
Matching hashes alone cannot establish privacy. This check covers common
path encodings in uncompressed members. It cannot certify arbitrary embedded
formats, signing, or the absence of all identifying data.
