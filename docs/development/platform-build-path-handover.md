# P02.1 — Build-path reproducibility probe

Checkpoint 2026-12-08; main `2d742a013e5caaea47fac51316dc903b1c3d66d7`. This is a separate, development-only slice while #102 and #112 undergo protected merge-group verification. Do not edit their in-flight heads or claim their integration prematurely.

## Observed evidence

#102 exact head `2bd8881eef4b9e35a48faf5d447014c9c532b6ff`: all 13 observed CI checks passed (software [48176845073](https://github.com/BaryonOS/Autoference/actions/runs/48176845073), native [48176844971](https://github.com/BaryonOS/Autoference/actions/runs/48176844971), CodeQL [48176845009](https://github.com/BaryonOS/Autoference/actions/runs/48176845009), package [48176845045](https://github.com/BaryonOS/Autoference/actions/runs/48176845045)). ECC four passed/two neutral; Graphify 5/5, no issues reported. Actual queue admission 22:40:08Z, event 38683734543. Group `c15e3db16126611bc07d5b7dfaa0ad7e154e9b83`: software 48179467880 and native 48179467870 successful; CodeQL 48179467928 incomplete at observation.

Actual #102 Linux package job compared builds from checked-out source `f66f5711909695dc82da9102c5783b60c134bcd9`: no added/removed archive members, equal member order, differing raw control/data/package/executable digests. Control: control mtime and md5sums mtime/hash differed. Data: many mtimes differed; application executable differed in mtime/hash/size. This is negative reproducibility evidence. The report localizes differences but does not establish a causal mechanism or quantify compiler path effects.

#112 exact head `c080ade34338f0b8740718707889172361e84351`: 10 successful checks, 5/5 native fixture tests on each of Linux, Windows and macOS (15 executions). Software 48176047073, native 48176047314, CodeQL 48176047244. ECC 3 passed/1 neutral, Graphify 5/5. Actual admission 22:35:16Z, event 38683287450. Group `841afeaa6e43fee70d6bd247cef4fcb31e37745a`: software 48179156650 and native 48179156621 succeeded; CodeQL 48179156634 incomplete. No merge observed for either at this checkpoint.

## Independent helper

The helper accepts explicit existing, disjoint checkout roots and trusted build outputs, verifies bounded x86-64 ELF header scope, counts raw checkout-prefix and stable remapped-prefix bytes, and binds counts to exact executable SHA-256 and length. It does not parse ELF sections completely, infer a cause from count, expose local paths, rewrite output, run an executable or establish privacy/reproducibility guarantees. The flag subcommand emits one Rust compiler argument for CARGO_ENCODED_RUSTFLAGS; it is not installed with Essential. No dependency or lockfile changes.

Local Python 3.13.5: 6/6 targeted software tests passed (0.008 s), source blobs 35444d262591d8adc85071fd0dfaad8a58296d49 and bab0b2b223000408535b5d04b24f2a09166bb790. Verify committed blobs before using this evidence. Additional local fixture: Debian GCC 14.2.0 compiled two synthetic ELF files containing __FILE__ from distinct directories, without executing them. Each file had exactly one corresponding checkout prefix, zero other checkout/remapped prefixes, distinct SHA-256 and equal sizes of 15952 bytes. This establishes probe behavior on actual synthetic ELF output, not Rust remap effectiveness or the actual Essential executable.

Rust compiler unavailable locally. Rustc documents best-effort remapping (https://doc.rust-lang.org/rustc/remap-source-paths.html); Cargo documents the single-argument encoding and precedence (https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags). The prospective Linux experiment will configure equivalent logical prefixes before each independently built package, rather than modifying a published or observed artifact. The existing diagnostic reports must remain intact. Absolute-prefix counts do not measure other path encodings, build-script/linker paths or all nondeterminism.

## Next

After #102 integrates, wire the helper into the existing package job with both independently built checkout roots, compare unmodified executable bytes, and bind the JSON report to existing digests. Use a scoped prospective Rust path-remapping trial, preserve the prior negative evidence and state the actual result (no causal or cross-runner claim). Do not override ambient compiler flags silently. Coordinate package-path trigger parity with F; no shared controller or rules edits. Keep timestamp differences visible; address separately.

Verify #102/#112 queue and integrated source blobs, reconcile current main and current PR evidence. L's #82 merged but the shared release-domain verifier boundary requires coordination (comment on #82); do not fork its cryptographic implementation. P02.1 is the only formally eligible unfinished P task in the live register; P03/P04 and physical/official release depend on recorded gates. No production trust root, real signing, installation authority, persistent third-party OS policy, physical test or score change.

Direct expected-head queue mutation is not available in the current GitHub connector, and local gh/cargo/rustc are absent. Existing actual protected admission was observed, not initiated by this session. No repository-wide watcher or bypass. Continue checking own PRs only.
