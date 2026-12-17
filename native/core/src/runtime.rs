//! R01.1: reviewed llama.cpp reference contract, not execution admission.
//! Only a trusted local manifest and explicitly opened artifacts enter this
//! interface. Discovery hints, renderer assertions and remote recommendations
//! cannot establish a trusted runtime. No command execution; the only networking
//! is the loopback-only client in `loopback` (ADR-008).

pub mod loopback;
#[cfg(target_os = "linux")]
pub mod owned_session;
pub mod readiness;
pub mod stream;

use crate::local_model::{AuthorizedLocalSelection, LocalModelObservation, ObservationError};
use autoference_contracts::file_identity::{digest_ordered_shards, FileStamp, IdentityError};
use std::ffi::OsString;
use std::fs::File;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// The upstream revision reviewed for v6 evidence logging. A revision string
/// alone does not authenticate a binary or establish native compatibility.
pub const REVIEWED_REVISION: &str = "aace1f59402c58ada651eb08b736b2edaac597d0";
pub const REFERENCE_CONTEXT: u32 = 524_288;

/// This checks a positive model declaration only. Allocation and occupancy
/// require separate observations from the supervised runtime.
pub fn declares_reference_context(reported: Option<u64>) -> bool {
    reported.is_some_and(|tokens| tokens >= u64::from(REFERENCE_CONTEXT))
}

const REQUIRED: &[&str] = &[
    "--model", "--host", "--port", "--api-key", "--no-webui", "--ctx-size",
    "--parallel", "--threads", "--threads-batch", "--batch-size", "--ubatch-size",
    "--device", "--no-kv-offload", "--cache-type-k", "--cache-type-v",
    "--no-context-shift", "--no-repack", "--flash-attn", "--cache-ram",
    "--fit", "--spec-type", "--no-op-offload",
];
const GPU_LAYER_FLAGS: &[&str] = &["--n-gpu-layers", "--gpu-layers"];
const CHECKPOINT_FLAGS: &[&str] = &["--ctx-checkpoints", "--swa-checkpoints"];
const LOG_FLAGS: &[&str] = &["--verbosity", "--log-verbosity", "-lv"];
const LOAD_FLAGS: &[&str] = &["--load-mode", "--mmap"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeError {
    RevisionMismatch,
    InvalidDigest,
    UnknownFlag,
    DuplicateFlag,
    MissingFlag(&'static str),
    MissingDeclaredValue,
    UnsupportedPrecision,
    InvalidConfiguration,
    ArtifactMismatch,
    Identity(IdentityError),
    Model(ObservationError),
    ModelContextUnestablished,
    /// ADR-008: a model of more than one shard has no launch channel yet.
    SplitModelUnsupported,
}

impl From<IdentityError> for RuntimeError {
    fn from(error: IdentityError) -> Self {
        Self::Identity(error)
    }
}

impl From<ObservationError> for RuntimeError {
    fn from(error: ObservationError) -> Self {
        Self::Model(error)
    }
}

/// Values declared by a trusted, source-reviewed local manifest, not runtime
/// observations. They must be independently checked before any future launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeclaredCpuValues {
    pub q8_0_k_and_v: bool,
    pub f16_k_and_v: bool,
    pub device_none: bool,
    pub flash_off: bool,
    pub fit_off: bool,
    pub speculative_none: bool,
    pub mmap: bool,
    pub evidence_log4: bool,
    /// ADR-008 decision 2: the binary reads `LLAMA_API_KEY` as the alias of
    /// `--api-key`. In current upstream documentation, unverified at
    /// `REVIEWED_REVISION` until the physical run; without it no launch.
    pub api_key_env_alias: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KvPrecision {
    Q8_0,
    F16,
}

impl KvPrecision {
    fn value(self) -> &'static str {
        match self {
            Self::Q8_0 => "q8_0",
            Self::F16 => "f16",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuReferenceConfig {
    pub threads: u32,
    pub threads_batch: u32,
    pub batch: u32,
    pub ubatch: u32,
    pub precision: KvPrecision,
}

/// Selected, allowlisted flag spellings only. This is not a parser for the
/// complete upstream help text: unrelated advertised flags grant no authority.
struct FlagProjection {
    gpu_layers: &'static str,
    checkpoints: &'static str,
    verbosity: &'static str,
    loading: &'static str,
}

fn select(available: &[&str], group: &[&'static str]) -> Result<&'static str, RuntimeError> {
    group
        .iter()
        .copied()
        .find(|flag| available.contains(flag))
        .ok_or(RuntimeError::MissingFlag(group[0]))
}

impl FlagProjection {
    fn new(flags: &[&str]) -> Result<Self, RuntimeError> {
        let groups = [REQUIRED, GPU_LAYER_FLAGS, CHECKPOINT_FLAGS, LOG_FLAGS, LOAD_FLAGS];
        let count: usize = groups.iter().map(|group| group.len()).sum();
        if flags.len() > count {
            return Err(RuntimeError::UnknownFlag);
        }
        for (i, flag) in flags.iter().enumerate() {
            if !groups.iter().any(|group| group.contains(flag)) {
                return Err(RuntimeError::UnknownFlag);
            }
            if flags[..i].contains(flag) {
                return Err(RuntimeError::DuplicateFlag);
            }
        }
        for flag in REQUIRED {
            if !flags.contains(flag) {
                return Err(RuntimeError::MissingFlag(flag));
            }
        }
        Ok(Self {
            gpu_layers: select(flags, GPU_LAYER_FLAGS)?,
            checkpoints: select(flags, CHECKPOINT_FLAGS)?,
            verbosity: select(flags, LOG_FLAGS)?,
            loading: select(flags, LOAD_FLAGS)?,
        })
    }
}

/// Manifest assertions are accepted only from a future trusted local native
/// source. No shipped binary digest, signature trust store or authentic
/// distribution is established by this type or its synthetic tests.
pub struct RuntimePin {
    binary_sha256: String,
    flags: FlagProjection,
    values: DeclaredCpuValues,
}

impl RuntimePin {
    /// The original manifest shape attests only to flash-off support.
    /// It cannot establish the flash-on requirement for Q8_0.
    pub fn from_reviewed_manifest(
        revision: &str,
        binary_sha256: &str,
        selected_flags: &[&str],
        values: DeclaredCpuValues,
    ) -> Result<Self, RuntimeError> {
        Self::review(revision, binary_sha256, selected_flags, values, false)
    }

    /// Use only with separate reviewed evidence for the explicit "on" value.
    /// The presence of the flag or support for "off" does not establish this.
    pub fn from_reviewed_manifest_with_flash_on(
        revision: &str,
        binary_sha256: &str,
        selected_flags: &[&str],
        values: DeclaredCpuValues,
    ) -> Result<Self, RuntimeError> {
        Self::review(revision, binary_sha256, selected_flags, values, true)
    }

    fn review(
        revision: &str,
        binary_sha256: &str,
        selected_flags: &[&str],
        mut values: DeclaredCpuValues,
        flash_on: bool,
    ) -> Result<Self, RuntimeError> {
        if revision != REVIEWED_REVISION {
            return Err(RuntimeError::RevisionMismatch);
        }
        if binary_sha256.len() != 64
            || !binary_sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(RuntimeError::InvalidDigest);
        }
        let flags = FlagProjection::new(selected_flags)?;
        // Keep only combinations supported by the reference CPU projection.
        values.q8_0_k_and_v &= flash_on;
        values.f16_k_and_v &= values.flash_off;
        if !(values.device_none && values.fit_off && values.speculative_none
            && values.mmap && values.evidence_log4 && (values.q8_0_k_and_v || values.f16_k_and_v))
        {
            return Err(RuntimeError::MissingDeclaredValue);
        }
        Ok(Self { binary_sha256: binary_sha256.to_owned(), flags, values })
    }

    fn project(
        &self,
        config: CpuReferenceConfig,
        trusted_thread_ceiling: u32,
    ) -> Result<Vec<PlannedOption>, RuntimeError> {
        if config.threads == 0 || config.threads_batch == 0
            || config.threads > trusted_thread_ceiling || config.threads_batch > trusted_thread_ceiling
            || config.batch == 0 || config.batch > REFERENCE_CONTEXT
            || config.ubatch == 0 || config.ubatch > config.batch
        {
            return Err(RuntimeError::InvalidConfiguration);
        }
        let precision = match config.precision {
            KvPrecision::Q8_0 if self.values.q8_0_k_and_v => config.precision.value(),
            KvPrecision::F16 if self.values.f16_k_and_v => config.precision.value(),
            _ => return Err(RuntimeError::UnsupportedPrecision),
        };
        use PlannedOption::{Switch, Value};
        let fixed = |flag, value: &str| Value(flag, value.to_owned());
        let mut options = vec![
            fixed("--host", "127.0.0.1"),
            Value("--ctx-size", REFERENCE_CONTEXT.to_string()),
            fixed("--parallel", "1"),
            Value("--threads", config.threads.to_string()),
            Value("--threads-batch", config.threads_batch.to_string()),
            Value("--batch-size", config.batch.to_string()),
            Value("--ubatch-size", config.ubatch.to_string()),
            fixed("--device", "none"),
            fixed(self.flags.gpu_layers, "0"),
            fixed("--cache-type-k", precision),
            fixed("--cache-type-v", precision),
            Switch("--no-kv-offload"),
            Switch("--no-context-shift"),
            Switch("--no-repack"),
            fixed("--flash-attn", if config.precision == KvPrecision::Q8_0 { "on" } else { "off" }),
            fixed("--cache-ram", "0"),
            fixed(self.flags.checkpoints, "0"),
            fixed(self.flags.verbosity, "4"),
            fixed("--fit", "off"),
            fixed("--spec-type", "none"),
            Switch("--no-op-offload"),
            Switch("--no-webui"),
        ];
        options.push(if self.flags.loading == "--load-mode" {
            fixed("--load-mode", "mmap")
        } else {
            Switch("--mmap")
        });
        Ok(options)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlannedOption {
    Switch(&'static str),
    Value(&'static str, String),
}

/// Local observation of the exact approved open regular file. It retains
/// the handle and a transient mutation stamp; never reopens an executable
/// path, executes a probe, or implies immutable/authenticated provenance.
pub struct ObservedRuntime {
    file: File,
    stamp: FileStamp,
    pin: RuntimePin,
    max_bytes: u64,
}

impl ObservedRuntime {
    pub fn inspect(
        file: File,
        pin: RuntimePin,
        max_bytes: u64,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self, RuntimeError> {
        let stamp = FileStamp::capture(&file)?;
        let mut observed = Self { file, stamp, pin, max_bytes };
        observed.recheck(deadline, cancel)?;
        Ok(observed)
    }

    pub fn recheck(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), RuntimeError> {
        self.stamp.verify(&self.file)?;
        let content = digest_ordered_shards(
            std::slice::from_mut(&mut self.file), self.max_bytes, deadline, cancel,
        )?;
        self.stamp.verify(&self.file)?;
        // For a single artifact use its raw file SHA-256, not the existing
        // scientific model identity's SHA-256-of-ordered-hex-digests.
        if content.shard_sha256.first().map(String::as_str) != Some(self.pin.binary_sha256.as_str()) {
            return Err(RuntimeError::ArtifactMismatch);
        }
        Ok(())
    }

    /// Build a non-executable reference plan using the existing M-owned
    /// authorized open-model selection. Thread ceiling is a trusted local
    /// planning bound, not a live resource-admission decision.
    pub fn plan_cpu(
        self,
        model: AuthorizedLocalSelection,
        config: CpuReferenceConfig,
        trusted_thread_ceiling: u32,
    ) -> Result<CpuReferencePlan, RuntimeError> {
        let options = self.pin.project(config, trusted_thread_ceiling)?;
        Ok(CpuReferencePlan { runtime: self, model, config, options })
    }
}

/// Holds the already-open model selection and exact observed runtime artifact.
/// Does not expose executable/model paths, port, secrets or a process API.
pub struct CpuReferencePlan {
    runtime: ObservedRuntime,
    model: AuthorizedLocalSelection,
    config: CpuReferenceConfig,
    options: Vec<PlannedOption>,
}

impl CpuReferencePlan {
    /// Deliberately incomplete arguments: model, owned endpoint port and
    /// authentication key are reserved for later independent launch authority.
    pub fn options(&self) -> &[PlannedOption] {
        &self.options
    }

    /// Consumes the approved model selection using the existing observation
    /// contract. Reported context is a conservative planning filter, not
    /// established actual context capacity, quality or admission.
    pub fn observe(self, deadline: Instant, cancel: &AtomicBool) -> Result<RuntimeObservation, RuntimeError> {
        self.observe_with_memory(deadline, cancel).map(|(observation, _, _)| observation)
    }

    /// As `observe`, and also returns the still-open launch handles. Callers
    /// that drop the `LaunchHold` close them as `observe` does.
    pub(crate) fn observe_with_memory(mut self, deadline: Instant, cancel: &AtomicBool)
        -> Result<(RuntimeObservation, Option<crate::local_model::CpuMemoryEstimate>, LaunchHold), RuntimeError> {
        self.runtime.recheck(deadline, cancel)?;
        let spec = (self.config.precision, self.config.batch, self.config.ubatch);
        let (model, memory) = self.model.observe_for_precision(deadline, cancel, Some(spec))?;
        self.runtime.recheck(deadline, cancel)?;
        if !declares_reference_context(model.context_length_reported) {
            return Err(RuntimeError::ModelContextUnestablished);
        }
        let observation = RuntimeObservation {
            binary_sha256: self.runtime.pin.binary_sha256.clone(),
            config: self.config,
            model,
        };
        Ok((observation, memory, self.into_hold()))
    }

    fn into_hold(self) -> LaunchHold {
        LaunchHold {
            api_key_env_alias: self.runtime.pin.values.api_key_env_alias,
            runtime: Some(self.runtime.file),
            model: self.model,
            options: self.options,
        }
    }
}

/// ADR-008 model channel: the runtime and model handles an observation
/// verified, kept open so the runtime later opens the same inodes. Drop it
/// only after the keyed readiness proof. Exposes no path and no handle
/// other than the runtime file, taken once for `launch::spawn_launcher`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct LaunchHold {
    runtime: Option<File>,
    model: AuthorizedLocalSelection,
    options: Vec<PlannedOption>,
    api_key_env_alias: bool,
}

impl LaunchHold {
    /// ADR-008: the runtime's argv, the plan's options plus `--port P` and
    /// `--model /proc/<supervisor>/fd/N`, and nothing secret. The model path is
    /// this process's own verified handle, so no user path reaches argv and no
    /// descriptor is inherited. Refuses without the reviewed `LLAMA_API_KEY`
    /// alias record, a split model, and any option that would put a key, a
    /// second port or a model on argv; the key travels only in the launcher's
    /// closed environment. Linux only.
    #[cfg(target_os = "linux")]
    pub fn launch_args(&self, port: u16) -> Result<LaunchArgs, RuntimeError> {
        if !self.api_key_env_alias {
            return Err(RuntimeError::MissingDeclaredValue);
        }
        let mut args = Vec::new();
        for option in &self.options {
            let (PlannedOption::Switch(flag) | PlannedOption::Value(flag, _)) = option;
            if flag.starts_with("--api-key") || flag.starts_with("--port") || flag.starts_with("--model") {
                return Err(RuntimeError::InvalidConfiguration);
            }
            args.push(OsString::from(flag));
            if let PlannedOption::Value(_, value) = option {
                args.push(value.into());
            }
        }
        // shortcut: one shard only; the pin finds sibling shards by file name, which a
        // descriptor path does not carry. Split models need their own channel (roadmap).
        let [model] = self.model.files() else { return Err(RuntimeError::SplitModelUnsupported) };
        let model = format!("/proc/{}/fd/{}", std::process::id(), std::os::fd::AsRawFd::as_raw_fd(model));
        args.extend(["--port".into(), port.to_string().into(), "--model".into(), model.into()]);
        Ok(LaunchArgs(args))
    }

    /// The verified runtime handle, once; `None` after it was taken.
    pub fn take_runtime(&mut self) -> Option<File> {
        self.runtime.take()
    }
}

/// ADR-008: runtime argv composed by `LaunchHold::launch_args`, the
/// only production constructor; `launch::spawn_launcher` accepts nothing else.
#[derive(Debug, Eq, PartialEq)]
pub struct LaunchArgs(Vec<OsString>);

impl LaunchArgs {
    pub fn as_slice(&self) -> &[OsString] {
        &self.0
    }

    /// Fixtures only: a stand-in runtime under the libtest harness cannot
    /// accept the plan's options. Never for production; `spawn_launcher`
    /// still checks key, host and port on this argv.
    // shortcut: public so integration tests can drive the gated launcher; any crate could
    // skip the alias record with it. Gate it behind a test-only feature once one exists.
    #[doc(hidden)]
    pub fn unreviewed_fixture(args: Vec<OsString>) -> Self {
        Self(args)
    }
}

/// Local observation only; it holds no handle. The handles stay open only in
/// the `LaunchHold` returned beside it, if any. Future launch requires
/// separately established immutable ownership and fresh admission.
pub struct RuntimeObservation {
    pub binary_sha256: String,
    pub config: CpuReferenceConfig,
    pub model: LocalModelObservation,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, SystemTime};

    const FIXTURE_DIGEST: &str = "15fbedeb749da8b039f86a189f488ed3ae8a404afcba54870d51aa7ef3e7f7bf";
    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn values() -> DeclaredCpuValues {
        DeclaredCpuValues {
            q8_0_k_and_v: true, f16_k_and_v: false, device_none: true, flash_off: true,
            fit_off: true, speculative_none: true, mmap: true, evidence_log4: true,
            api_key_env_alias: true,
        }
    }
    fn flags() -> Vec<&'static str> {
        let mut flags = REQUIRED.to_vec();
        flags.extend(["--gpu-layers", "--swa-checkpoints", "-lv", "--mmap"]);
        flags
    }
    fn pin() -> RuntimePin {
        RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, FIXTURE_DIGEST, &flags(), values()).unwrap()
    }
    fn config() -> CpuReferenceConfig {
        CpuReferenceConfig { threads: 2, threads_batch: 2, batch: 256, ubatch: 128, precision: KvPrecision::Q8_0 }
    }
    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    struct Fixture { dir: PathBuf }
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "autoference-runtime-fixture-{}-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&dir).unwrap();
            Self { dir }
        }
        fn file(&self, name: &str, data: &[u8]) -> File {
            let path = self.dir.join(name);
            let mut file = OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
            file.write_all(data).unwrap();
            file.sync_all().unwrap();
            drop(file);
            File::open(path).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); }
    }

    #[test]
    fn declared_context_uses_the_v6_reference_boundary() {
        for value in [None, Some(0), Some(524_287)] {
            assert!(!declares_reference_context(value));
        }
        assert!(declares_reference_context(Some(524_288)));
        assert!(declares_reference_context(Some(524_289)));
    }

    #[test]
    fn exact_revision_flags_and_values_required() {
        assert!(matches!(RuntimePin::from_reviewed_manifest(&REVIEWED_REVISION[..12], FIXTURE_DIGEST, &flags(), values()), Err(RuntimeError::RevisionMismatch)));
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, "bad", &flags(), values()), Err(RuntimeError::InvalidDigest)));
        let mut unknown = flags();
        unknown.push("--rpc");
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, FIXTURE_DIGEST, &unknown, values()), Err(RuntimeError::UnknownFlag)));
        let mut duplicate = flags();
        duplicate.push("--host");
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, FIXTURE_DIGEST, &duplicate, values()), Err(RuntimeError::DuplicateFlag)));
        let mut missing = flags();
        missing.retain(|flag| *flag != "--api-key");
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, FIXTURE_DIGEST, &missing, values()), Err(RuntimeError::MissingFlag("--api-key"))));
        let mut unsupported = values();
        unsupported.fit_off = false;
        assert!(matches!(RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, FIXTURE_DIGEST, &flags(), unsupported), Err(RuntimeError::MissingDeclaredValue)));
    }

    #[test]
    fn q8_requires_flash_on_evidence_and_off_only_stays_f16() {
        let both = DeclaredCpuValues { f16_k_and_v: true, ..values() };
        let off = RuntimePin::from_reviewed_manifest(
            REVIEWED_REVISION, FIXTURE_DIGEST, &flags(), both,
        ).unwrap();
        assert_eq!(off.project(config(), 4), Err(RuntimeError::UnsupportedPrecision));
        let f16 = CpuReferenceConfig { precision: KvPrecision::F16, ..config() };
        let on = RuntimePin::from_reviewed_manifest_with_flash_on(
            REVIEWED_REVISION, FIXTURE_DIGEST, &flags(), DeclaredCpuValues { flash_off: false, ..both },
        ).unwrap();
        assert!(on.project(config(), 4).is_ok());
        assert_eq!(on.project(f16, 4), Err(RuntimeError::UnsupportedPrecision));
        let options = off.project(f16, 4).unwrap();
        assert!(options.contains(&PlannedOption::Value("--flash-attn", "off".into())));
        assert!(matches!(RuntimePin::from_reviewed_manifest(
            REVIEWED_REVISION, FIXTURE_DIGEST, &flags(), values(),
        ), Err(RuntimeError::MissingDeclaredValue)));
    }

    #[test]
    fn typed_projection_is_bounded_and_never_completes_launch_arguments() {
        let pin = pin();
        let options = pin.project(config(), 4).unwrap();
        for (flag, value) in [
            ("--host", "127.0.0.1"), ("--ctx-size", "524288"), ("--gpu-layers", "0"),
            ("--cache-type-k", "q8_0"), ("--cache-type-v", "q8_0"), ("-lv", "4"),
            ("--flash-attn", "on"),
            ("--swa-checkpoints", "0"), ("--fit", "off"), ("--spec-type", "none"),
        ] {
            assert!(options.contains(&PlannedOption::Value(flag, value.to_owned())));
        }
        assert!(options.contains(&PlannedOption::Switch("--mmap")));
        for option in options {
            let flag = match option { PlannedOption::Switch(f) | PlannedOption::Value(f, _) => f };
            assert!(!["--model", "--port", "--api-key"].contains(&flag));
        }
        let mut wrong = config();
        wrong.ubatch = 257;
        assert_eq!(pin.project(wrong, 4), Err(RuntimeError::InvalidConfiguration));
        assert_eq!(pin.project(config(), 1), Err(RuntimeError::InvalidConfiguration));
        wrong = config();
        wrong.precision = KvPrecision::F16;
        assert_eq!(pin.project(wrong, 4), Err(RuntimeError::UnsupportedPrecision));
    }

    #[test]
    fn exact_open_artifact_bytes_reject_substitution_and_mutation() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let wrong = f.file("wrong", b"fixture-runtime-omega");
        assert!(matches!(ObservedRuntime::inspect(wrong, pin(), 100, deadline(), &cancel), Err(RuntimeError::ArtifactMismatch)));
        let right = f.file("right", b"fixture-runtime-alpha");
        let mut runtime = ObservedRuntime::inspect(right, pin(), 100, deadline(), &cancel).unwrap();
        runtime.recheck(deadline(), &cancel).unwrap();
        fs::write(f.dir.join("right"), b"fixture-runtime-omega").unwrap();
        assert!(runtime.recheck(deadline(), &cancel).is_err());
    }

    #[test]
    fn byte_budget_and_cancel_fail_closed() {
        let f = Fixture::new();
        let right = f.file("right", b"fixture-runtime-alpha");
        assert!(matches!(ObservedRuntime::inspect(right, pin(), 1, deadline(), &AtomicBool::new(false)), Err(RuntimeError::Identity(IdentityError::Limit))));
        let cancelled = f.file("cancelled", b"fixture-runtime-alpha");
        assert!(matches!(ObservedRuntime::inspect(cancelled, pin(), 100, deadline(), &AtomicBool::new(true)), Err(RuntimeError::Identity(IdentityError::Cancelled))));
    }

    #[test]
    fn approved_model_handle_uses_existing_observer_not_execution() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let runtime = ObservedRuntime::inspect(f.file("runtime", b"fixture-runtime-alpha"), pin(), 100, deadline(), &cancel).unwrap();
        let model = AuthorizedLocalSelection::from_open_files(true, vec![f.file("model", b"not a GGUF")], 100).unwrap();
        let plan = runtime.plan_cpu(model, config(), 4).unwrap();
        assert!(!plan.options().is_empty());
        assert!(matches!(plan.observe(deadline(), &cancel), Err(RuntimeError::Model(_))));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn launch_args_add_only_the_port_and_the_model_handle() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let plan_shards = |values: DeclaredCpuValues, name: &str, shards: usize| {
            let pin = RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, FIXTURE_DIGEST, &flags(), values).unwrap();
            let runtime = ObservedRuntime::inspect(f.file(name, b"fixture-runtime-alpha"), pin, 100, deadline(), &cancel).unwrap();
            let files = (0..shards).map(|i| f.file(&format!("{name}-model-{i}"), b"m")).collect();
            let model = AuthorizedLocalSelection::from_open_files(true, files, 100).unwrap();
            runtime.plan_cpu(model, config(), 4).unwrap().into_hold()
        };
        let plan_with = |values: DeclaredCpuValues, name: &str| plan_shards(values, name, 1);
        let mut plan = plan_with(values(), "runtime");
        let args = plan.launch_args(50_000).unwrap();
        let text: Vec<&str> = args.as_slice().iter().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(text.len(), plan.options.iter().map(|o| if matches!(o, PlannedOption::Switch(_)) { 1 } else { 2 }).sum::<usize>() + 4);
        assert!(text.windows(2).any(|pair| pair == ["--host", "127.0.0.1"]));
        assert_eq!(&text[text.len() - 4..text.len() - 1], ["--port", "50000", "--model"]);
        assert_eq!(text.iter().filter(|arg| arg.starts_with("--port") || arg.starts_with("--model")).count(), 2);
        assert!(!text.iter().any(|arg| arg.starts_with("--api-key")));
        // The model argument names this process's own verified handle, not a user path.
        let model = text[text.len() - 1];
        assert!(model.starts_with(&format!("/proc/{}/fd/", std::process::id())), "{model}");
        use std::os::unix::fs::MetadataExt;
        let (via_proc, held) = (std::fs::metadata(model).unwrap(), plan.model.files()[0].metadata().unwrap());
        assert_eq!((via_proc.dev(), via_proc.ino()), (held.dev(), held.ino()));
        // A split model has no channel yet and is refused.
        assert_eq!(plan_shards(values(), "split", 2).launch_args(50_000), Err(RuntimeError::SplitModelUnsupported));
        // A plan that would put a key, a second port or a model on argv is refused.
        for flag in ["--api-key", "--api-key-file", "--port", "--model"] {
            plan.options.push(PlannedOption::Value(flag, "x".into()));
            assert_eq!(plan.launch_args(50_000), Err(RuntimeError::InvalidConfiguration));
            plan.options.pop();
        }
        // Without the reviewed alias record the pin stands but no launch does.
        let unaliased = plan_with(DeclaredCpuValues { api_key_env_alias: false, ..values() }, "unaliased");
        assert_eq!(unaliased.launch_args(50_000), Err(RuntimeError::MissingDeclaredValue));
    }
}

/// Read-only external integration policy; no provider execution or control.
pub mod external;
