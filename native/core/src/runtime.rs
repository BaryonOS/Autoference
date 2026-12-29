//! R01.1: reviewed llama.cpp reference contract, not execution admission.
//! Only a trusted local manifest and explicitly opened artifacts enter this
//! interface. Discovery hints, renderer assertions and remote recommendations
//! cannot establish a trusted runtime. No command execution; the only networking
//! is the loopback-only client in `loopback` (ADR-008).

pub mod loopback;
#[cfg(any(target_os = "linux", windows))]
pub mod owned_session;
pub mod readiness;
pub mod stream;
pub mod trust;
#[cfg(target_os = "linux")]
pub mod import;
#[cfg(windows)]
pub mod import_windows;
#[cfg(windows)]
pub use import_windows as import;
#[cfg(any(windows, test))]
mod pe;

use crate::hardware::graphics_card::GraphicsCard;
use crate::local_model::{AuthorizedLocalSelection, LocalModelObservation, ObservationError};
use autoference_contracts::file_identity::IdentityError;
use std::ffi::OsString;
use std::fs::File;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use trust::{ClosureError, TrustState, TrustedRuntime};

/// The upstream revision reviewed for v6 evidence logging. A revision string
/// alone does not authenticate a binary or establish native compatibility.
pub const REVIEWED_REVISION: &str = "aace1f59402c58ada651eb08b736b2edaac597d0";
pub const REFERENCE_CONTEXT: u32 = 524_288;
/// The context sizes a person can measure with. Only the last is the v6
/// reference; the others fit ordinary models and never qualify as v6.
pub const CONTEXTS: [u32; 5] = [4_096, DEFAULT_CONTEXT, 32_768, 131_072, REFERENCE_CONTEXT];
/// What a measurement starts with, and what a chosen model is checked against.
pub const DEFAULT_CONTEXT: u32 = 8_192;

/// This checks a positive model declaration only. Allocation and occupancy
/// require separate observations from the supervised runtime.
pub fn declares_context(reported: Option<u64>, context: u32) -> bool {
    reported.is_some_and(|tokens| tokens >= u64::from(context))
}

const REQUIRED: &[&str] = &[
    "--model", "--host", "--port", "--api-key", "--no-webui", "--ctx-size",
    "--parallel", "--threads", "--threads-batch", "--batch-size", "--ubatch-size",
    "--device", "--no-kv-offload", "--cache-type-k", "--cache-type-v",
    "--no-context-shift", "--no-repack", "--lazy-mode", "--flash-attn", "--cache-ram",
    "--fit", "--spec-type", "--no-op-offload",
];
const GPU_LAYER_FLAGS: &[&str] = &["--n-gpu-layers", "--gpu-layers"];
const CHECKPOINT_FLAGS: &[&str] = &["--ctx-checkpoints", "--swa-checkpoints"];
const LOG_FLAGS: &[&str] = &["--verbosity", "--log-verbosity", "-lv"];
const LOAD_FLAGS: &[&str] = &["--load-mode", "--mmap"];

/// The flag spellings reviewed in upstream `common/arg.cpp` at
/// `REVIEWED_REVISION`, one per group. Every `REQUIRED` flag is defined there;
/// the alias groups resolve as follows. `--gpu-layers` is an alias of
/// `-ngl`/`--n-gpu-layers`. `--ctx-checkpoints` is an alias of `-ctxcp`
/// (`--swa-checkpoints` is the third spelling). `--verbosity` is an alias of
/// `-lv`/`--log-verbosity`. `--load-mode` (`-lm`) takes `mmap`; that revision
/// defines no `--mmap` flag, so the `--mmap` spelling is never reviewed.
const REVIEWED_FLAGS: &[&str] = &[
    "--model", "--host", "--port", "--api-key", "--no-webui", "--ctx-size",
    "--parallel", "--threads", "--threads-batch", "--batch-size", "--ubatch-size",
    "--device", "--no-kv-offload", "--cache-type-k", "--cache-type-v",
    "--no-context-shift", "--no-repack", "--lazy-mode", "--flash-attn", "--cache-ram",
    "--fit", "--spec-type", "--no-op-offload",
    "--gpu-layers", "--ctx-checkpoints", "--verbosity", "--load-mode",
];

/// Values reviewed in upstream source at `REVIEWED_REVISION`. Source review
/// only; no binary of that revision was executed for this manifest.
const REVIEWED_VALUES: DeclaredCpuValues = DeclaredCpuValues {
    // `common/arg.cpp`: the KV cache types include `q8_0` and `f16`.
    // `src/llama-context.cpp`: a quantized V cache requires flash attention
    // on, which the projection sets for Q8_0 (`--flash-attn` accepts on|off).
    q8_0_k_and_v: true,
    f16_k_and_v: true,
    flash_off: true,
    // `common/arg.cpp` `parse_device_list`: the single name `none` means no
    // offload device.
    device_none: true,
    // `common/arg.cpp`: `--fit` accepts on|off.
    fit_off: true,
    // `common/speculative.cpp`: the name `none` maps to the NONE type alone,
    // and a NONE entry creates no speculative implementation. The handler
    // appends it to the default `{NONE}`; `common/arg.cpp` then no longer sees
    // the default and skips inferring a type from a draft model, of which
    // the projection passes none.
    speculative_none: true,
    // `common/arg.cpp`: `--load-mode mmap`.
    mmap: true,
    // `common/arg.cpp`: `-lv` takes N; 4 is accepted and labelled "trace".
    // What the runtime then logs at that level is not established here.
    evidence_log4: true,
    // `common/arg.cpp`: `--api-key` is declared with `set_env("LLAMA_API_KEY")`
    // for the server example, and environment values are applied through the
    // same handler before argv. Source-level alias; not yet observed in a run.
    api_key_env_alias: true,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeError {
    /// The pin or the trust record names another upstream revision.
    RevisionMismatch,
    UnknownFlag,
    DuplicateFlag,
    MissingFlag(&'static str),
    MissingDeclaredValue,
    UnsupportedPrecision,
    InvalidConfiguration,
    /// ADR-009: the closure's trust state does not admit execution.
    Untrusted(TrustState),
    /// ADR-009: the trust store could not answer.
    TrustUnavailable,
    /// ADR-009: the runtime closure was refused or changed.
    Closure(ClosureError),
    Identity(IdentityError),
    Model(ObservationError),
    ModelContextUnestablished,
    /// ADR-008: a model of more than one shard has no launch channel yet.
    SplitModelUnsupported,
}

impl RuntimeError {
    /// An interrupted identity check is distinct from a changed file.
    pub const IDENTITY_CANCELLED: Self = Self::Identity(IdentityError::Cancelled);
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
    /// `--api-key`. Confirmed in upstream source at `REVIEWED_REVISION`, not
    /// yet observed in a physical run; without it no launch.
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
    /// One of `CONTEXTS`.
    pub context: u32,
    /// Every layer on this card; `None` uses the processor only.
    pub card: Option<GraphicsCard>,
}

impl CpuReferenceConfig {
    pub fn on_card(&self) -> bool {
        self.card.is_some()
    }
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

/// The reviewed flag projection and declared values for one upstream
/// revision. It binds no artifact: the executed bytes are bound by the
/// trusted runtime closure (ADR-009), never by this pin.
pub struct RuntimePin {
    flags: FlagProjection,
    values: DeclaredCpuValues,
}

impl RuntimePin {
    /// The single production constructor: the const manifest reviewed in
    /// upstream source at `REVIEWED_REVISION`.
    pub fn reviewed_reference() -> Result<Self, RuntimeError> {
        Self::review(REVIEWED_REVISION, REVIEWED_FLAGS, REVIEWED_VALUES, true)
    }

    /// Tests only. The original manifest shape attests only to flash-off
    /// support; it cannot establish the flash-on requirement for Q8_0.
    #[cfg(test)]
    pub(crate) fn from_reviewed_manifest(
        revision: &str,
        selected_flags: &[&str],
        values: DeclaredCpuValues,
    ) -> Result<Self, RuntimeError> {
        Self::review(revision, selected_flags, values, false)
    }

    /// Tests only, with reviewed evidence for the explicit "on" value.
    #[cfg(test)]
    pub(crate) fn from_reviewed_manifest_with_flash_on(
        revision: &str,
        selected_flags: &[&str],
        values: DeclaredCpuValues,
    ) -> Result<Self, RuntimeError> {
        Self::review(revision, selected_flags, values, true)
    }

    fn review(
        revision: &str,
        selected_flags: &[&str],
        mut values: DeclaredCpuValues,
        flash_on: bool,
    ) -> Result<Self, RuntimeError> {
        if revision != REVIEWED_REVISION {
            return Err(RuntimeError::RevisionMismatch);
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
        Ok(Self { flags, values })
    }

    fn project(
        &self,
        config: CpuReferenceConfig,
        trusted_thread_ceiling: u32,
    ) -> Result<Vec<PlannedOption>, RuntimeError> {
        if config.threads == 0 || config.threads_batch == 0
            || config.threads > trusted_thread_ceiling || config.threads_batch > trusted_thread_ceiling
            || !CONTEXTS.contains(&config.context)
            || config.batch == 0 || config.batch > config.context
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
            Value("--ctx-size", config.context.to_string()),
            fixed("--parallel", "1"),
            Value("--threads", config.threads.to_string()),
            Value("--threads-batch", config.threads_batch.to_string()),
            Value("--batch-size", config.batch.to_string()),
            Value("--ubatch-size", config.ubatch.to_string()),
            // The runtime sees one card only (`launch::CARD_ENV`), so it is the
            // first. More layers than any model has means all of them.
            fixed("--device", if config.on_card() { "Vulkan0" } else { "none" }),
            fixed(self.flags.gpu_layers, if config.on_card() { "9999" } else { "0" }),
            fixed("--cache-type-k", precision),
            fixed("--cache-type-v", precision),
            Switch("--no-context-shift"),
            Switch("--no-repack"),
            fixed("--lazy-mode", "auto"),
            fixed("--flash-attn", if config.precision == KvPrecision::Q8_0 { "on" } else { "off" }),
            fixed("--cache-ram", "0"),
            fixed(self.flags.checkpoints, "0"),
            fixed(self.flags.verbosity, "4"),
            fixed("--fit", "off"),
            fixed("--spec-type", "none"),
            Switch("--no-webui"),
        ];
        if !config.on_card() {
            options.extend([Switch("--no-kv-offload"), Switch("--no-op-offload")]);
        }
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

/// Local observation of a trusted runtime closure (ADR-009): the held
/// executable and library handles with their stamps and digests. Never
/// reopens an executable path, executes a probe, or implies authenticated
/// provenance; `LocallyTrusted` is a user decision, not a signature.
pub struct ObservedRuntime {
    runtime: TrustedRuntime,
    pin: RuntimePin,
}

impl ObservedRuntime {
    /// Only a `TrustedRuntime` enters; the closure is rechecked at once.
    pub fn inspect(
        runtime: TrustedRuntime,
        pin: RuntimePin,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self, RuntimeError> {
        let mut observed = Self { runtime, pin };
        observed.recheck(deadline, cancel)?;
        Ok(observed)
    }

    /// Re-list and re-hash the whole closure.
    pub fn recheck(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), RuntimeError> {
        self.runtime.closure.recheck(deadline, cancel)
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
        #[cfg(windows)]
        self.model.hold_in_place()?;
        let spec = (self.config.precision, self.config.batch, self.config.ubatch, self.config.context);
        let (model, memory) = self.model.observe_for_precision(deadline, cancel, Some(spec))?;
        self.runtime.recheck(deadline, cancel)?;
        if !declares_context(model.context_length_reported, self.config.context) {
            return Err(RuntimeError::ModelContextUnestablished);
        }
        let observation = RuntimeObservation {
            binary_sha256: self.runtime.runtime.closure.executable_sha256().to_owned(),
            runtime_identity: self.runtime.runtime.identity().to_owned(),
            config: self.config,
            model,
        };
        Ok((observation, memory, self.into_hold()))
    }

    /// As `observe`, with the handles for the start and the memory the whole
    /// checked model needs at its peak.
    #[cfg(windows)]
    pub fn observe_and_hold(self, deadline: Instant, cancel: &AtomicBool)
        -> Result<(RuntimeObservation, Option<u64>, LaunchHold), RuntimeError> {
        let (observation, memory, hold) = self.observe_with_memory(deadline, cancel)?;
        Ok((observation, memory.and_then(|memory| memory.required_host(false)), hold))
    }

    fn into_hold(self) -> LaunchHold {
        LaunchHold {
            api_key_env_alias: self.runtime.pin.values.api_key_env_alias,
            runtime: self.runtime.runtime,
            model: self.model,
            options: self.options,
            card: self.config.card,
        }
    }
}

/// ADR-008 model channel: the runtime and model handles an observation
/// verified, kept open so the runtime later opens the same inodes. Drop it
/// only after the keyed readiness proof. Exposes no path and no handle
/// other than duplicates of the executable for `launch::spawn_launcher`.
/// The whole trusted closure stays held for the post-admission recheck.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct LaunchHold {
    runtime: TrustedRuntime,
    model: AuthorizedLocalSelection,
    options: Vec<PlannedOption>,
    card: Option<GraphicsCard>,
    api_key_env_alias: bool,
}

impl LaunchHold {
    /// ADR-008: the runtime's argv, the plan's options plus `--port P` and
    /// `--model /proc/<supervisor>/fd/N`, and nothing secret. The model path is
    /// this process's own verified handle, so no user path reaches argv and no
    /// descriptor is inherited. Refuses without the reviewed `LLAMA_API_KEY`
    /// alias record, a split model, and any option that would put a key, a
    /// second port or a model on argv; the key travels only in the launcher's
    /// closed environment. On Windows, which opens models by name only, it is
    /// the path read back from that handle. `observe` opened it so that nobody
    /// can write, rename or replace the file while it is held.
    #[cfg(any(target_os = "linux", windows))]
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
        #[cfg(target_os = "linux")]
        let model = format!("/proc/{}/fd/{}", std::process::id(), std::os::fd::AsRawFd::as_raw_fd(model));
        #[cfg(windows)]
        let model = autoference_windows_fs::program::path_of(model).map_err(|_| RuntimeError::Identity(IdentityError::Io))?;
        args.extend(["--port".into(), port.to_string().into(), "--model".into(), model.into()]);
        #[cfg(target_os = "linux")]
        let library = self.runtime.closure.directory().map(LaunchArgs::handle_path);
        #[cfg(windows)]
        let library = None; // Windows looks beside the program first.
        #[cfg(target_os = "linux")]
        let card = self.card.map(|card| card.product());
        #[cfg(windows)]
        let card = match self.card { None => None, Some(_) => return Err(RuntimeError::InvalidConfiguration) };
        Ok(LaunchArgs(args, library, card))
    }

    /// A close-on-exec duplicate of the closure's held executable handle;
    /// the launcher executes it and never reopens a path.
    pub fn runtime_handle(&self) -> Result<File, RuntimeError> {
        self.runtime.closure.executable().try_clone().map_err(|_| RuntimeError::Identity(IdentityError::Io))
    }

    /// The held program of the checked copy, by its plain path.
    #[cfg(windows)]
    pub fn program(&self) -> Result<std::path::PathBuf, RuntimeError> {
        autoference_windows_fs::program::path_of(self.runtime.closure.executable()).map_err(|_| RuntimeError::Identity(IdentityError::Io))
    }

    /// ADR-009 on Windows: every library the running program loaded is a
    /// checked member of the copy or lies where only administrators can write.
    #[cfg(windows)]
    pub fn mapped(&self, child: &std::process::Child) -> Result<(), RuntimeError> {
        let program = self.program()?;
        let names = self.runtime.closure.names();
        let known = program.parent().is_some_and(|folder| autoference_windows_fs::program::libraries_known(child, folder, &names).is_ok_and(|known| known));
        known.then_some(()).ok_or(RuntimeError::Closure(ClosureError::UnmappedLibrary))
    }

    /// ADR-009: recheck the whole closure, for example after keyed
    /// admission, when the runtime has loaded its libraries.
    pub fn recheck(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), RuntimeError> {
        self.runtime.closure.recheck(deadline, cancel)
    }

    /// ADR-009, after keyed admission of the runtime `pid`: recheck the
    /// closure, then its mappings (`mapped`).
    #[cfg(target_os = "linux")]
    pub fn admitted(&mut self, pid: u32, deadline: Instant, cancel: &AtomicBool) -> Result<(), RuntimeError> {
        self.recheck(deadline, cancel)?;
        self.mapped(pid)
    }

    /// ADR-009: every file-backed mapping of the runtime `pid` is a closure
    /// member, the held model, or a root-owned, not group- or world-writable
    /// file, or the node of the one chosen card, never executable.
    /// Detection: refuses after the fact, so the caller tears down.
    #[cfg(target_os = "linux")]
    pub fn mapped(&self, pid: u32) -> Result<(), RuntimeError> {
        self.runtime.closure.check_mappings(pid, self.model.files(), self.card)
    }
}

/// ADR-008: runtime argv composed by `LaunchHold::launch_args`, the
/// only production constructor; `launch::spawn_launcher` accepts nothing else.
#[derive(Debug, Eq, PartialEq)]
pub struct LaunchArgs(Vec<OsString>, Option<OsString>, Option<u16>);

impl LaunchArgs {
    pub fn as_slice(&self) -> &[OsString] {
        &self.0
    }

    /// ADR-009: the closure directory as this process's
    /// `/proc/<pid>/fd/N`, the runtime's only `LD_LIBRARY_PATH` entry. It
    /// ranks above a RUNPATH (an upstream build's points at its source
    /// directory), not above a legacy `DT_RPATH`; the mapping check
    /// refuses what either loads from elsewhere.
    pub fn library_path(&self) -> Option<&std::ffi::OsStr> {
        self.1.as_deref()
    }

    /// The product number of the one card the runtime may see.
    pub fn card(&self) -> Option<u16> {
        self.2
    }

    #[cfg(target_os = "linux")]
    fn handle_path(directory: &File) -> OsString {
        format!("/proc/{}/fd/{}", std::process::id(), std::os::fd::AsRawFd::as_raw_fd(directory)).into()
    }

    /// Fixtures only, like `unreviewed_fixture`: pin the runtime's library
    /// search to the held `directory`.
    #[cfg(target_os = "linux")]
    #[doc(hidden)]
    pub fn with_library_directory(mut self, directory: &File) -> Self {
        self.1 = Some(Self::handle_path(directory));
        self
    }

    /// Fixtures only: a stand-in runtime under the libtest harness cannot
    /// accept the plan's options. Never for production; `spawn_launcher`
    /// still checks key, host and port on this argv.
    // shortcut: public so integration tests can drive the gated launcher; any crate could
    // skip the alias record with it. Gate it behind a test-only feature once one exists.
    #[doc(hidden)]
    pub fn unreviewed_fixture(args: Vec<OsString>) -> Self {
        Self(args, None, None)
    }
}

/// Local observation only; it holds no handle. The handles stay open only in
/// the `LaunchHold` returned beside it, if any. Future launch requires
/// separately established immutable ownership and fresh admission.
pub struct RuntimeObservation {
    /// The executable member's raw file SHA-256 (the historical
    /// `server_sha256` contract field); it alone is not the runtime identity.
    pub binary_sha256: String,
    /// ADR-009 closure identity: executable plus directory libraries.
    pub runtime_identity: String,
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

    use trust::fixture::trusted;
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
        RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, &flags(), values()).unwrap()
    }
    fn config() -> CpuReferenceConfig {
        CpuReferenceConfig { threads: 2, threads_batch: 2, batch: 256, ubatch: 128, precision: KvPrecision::Q8_0, context: REFERENCE_CONTEXT, card: None }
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
            assert!(!declares_context(value, REFERENCE_CONTEXT));
        }
        assert!(declares_context(Some(524_288), REFERENCE_CONTEXT));
        assert!(declares_context(Some(524_289), REFERENCE_CONTEXT));
    }

    #[test]
    fn exact_revision_flags_and_values_required() {
        assert!(matches!(RuntimePin::from_reviewed_manifest(&REVIEWED_REVISION[..12], &flags(), values()), Err(RuntimeError::RevisionMismatch)));
        let mut unknown = flags();
        unknown.push("--rpc");
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, &unknown, values()), Err(RuntimeError::UnknownFlag)));
        let mut duplicate = flags();
        duplicate.push("--host");
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, &duplicate, values()), Err(RuntimeError::DuplicateFlag)));
        let mut missing = flags();
        missing.retain(|flag| *flag != "--api-key");
        assert!(matches!(RuntimePin::from_reviewed_manifest(REVIEWED_REVISION, &missing, values()), Err(RuntimeError::MissingFlag("--api-key"))));
        let mut unsupported = values();
        unsupported.fit_off = false;
        assert!(matches!(RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, &flags(), unsupported), Err(RuntimeError::MissingDeclaredValue)));
    }

    #[test]
    fn q8_requires_flash_on_evidence_and_off_only_stays_f16() {
        let both = DeclaredCpuValues { f16_k_and_v: true, ..values() };
        let off = RuntimePin::from_reviewed_manifest(
            REVIEWED_REVISION, &flags(), both,
        ).unwrap();
        assert_eq!(off.project(config(), 4), Err(RuntimeError::UnsupportedPrecision));
        let f16 = CpuReferenceConfig { precision: KvPrecision::F16, ..config() };
        let on = RuntimePin::from_reviewed_manifest_with_flash_on(
            REVIEWED_REVISION, &flags(), DeclaredCpuValues { flash_off: false, ..both },
        ).unwrap();
        assert!(on.project(config(), 4).is_ok());
        assert_eq!(on.project(f16, 4), Err(RuntimeError::UnsupportedPrecision));
        let options = off.project(f16, 4).unwrap();
        assert!(options.contains(&PlannedOption::Value("--flash-attn", "off".into())));
        assert!(matches!(RuntimePin::from_reviewed_manifest(
            REVIEWED_REVISION, &flags(), values(),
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
        // A smaller context only from the fixed list.
        let options = pin.project(CpuReferenceConfig { context: 8_192, ..config() }, 4).unwrap();
        assert!(options.contains(&PlannedOption::Value("--ctx-size", "8192".into())));
        assert_eq!(pin.project(CpuReferenceConfig { context: 8_191, ..config() }, 4), Err(RuntimeError::InvalidConfiguration));
        wrong = config();
        wrong.precision = KvPrecision::F16;
        assert_eq!(pin.project(wrong, 4), Err(RuntimeError::UnsupportedPrecision));
    }

    #[test]
    fn the_reviewed_reference_is_the_reviewed_manifest() {
        let pin = RuntimePin::reviewed_reference().unwrap();
        assert!(pin.values.api_key_env_alias);
        let options = pin.project(config(), 4).unwrap();
        assert!(options.contains(&PlannedOption::Value("--load-mode", "mmap".into())));
        assert!(options.contains(&PlannedOption::Value("--flash-attn", "on".into())));
        let f16 = pin.project(CpuReferenceConfig { precision: KvPrecision::F16, ..config() }, 4).unwrap();
        assert!(f16.contains(&PlannedOption::Value("--flash-attn", "off".into())));
        // The upstream revision defines no `--mmap`.
        assert!(!options.contains(&PlannedOption::Switch("--mmap")));
    }

    #[test]
    fn the_observation_rechecks_the_trusted_bytes_and_reports_both_digests() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let mut runtime = ObservedRuntime::inspect(trusted(f.file("right", b"fixture-runtime-alpha")), pin(), deadline(), &cancel).unwrap();
        runtime.recheck(deadline(), &cancel).unwrap();
        assert_ne!(runtime.runtime.identity(), runtime.runtime.closure.executable_sha256());
        fs::write(f.dir.join("right"), b"fixture-runtime-omega").unwrap();
        assert!(runtime.recheck(deadline(), &cancel).is_err());
    }

    #[test]
    fn byte_budget_and_cancel_fail_closed() {
        let f = Fixture::new();
        let right = f.file("right", b"fixture-runtime-alpha");
        assert!(matches!(trust::fixture::closure(right, 1), Err(RuntimeError::Identity(IdentityError::Limit))));
        let cancelled = f.file("cancelled", b"fixture-runtime-alpha");
        assert!(matches!(ObservedRuntime::inspect(trusted(cancelled), pin(), deadline(), &AtomicBool::new(true)), Err(RuntimeError::Identity(IdentityError::Cancelled))));
    }

    #[test]
    fn approved_model_handle_uses_existing_observer_not_execution() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let runtime = ObservedRuntime::inspect(trusted(f.file("runtime", b"fixture-runtime-alpha")), pin(), deadline(), &cancel).unwrap();
        let model = AuthorizedLocalSelection::from_open_files(true, vec![f.file("model", b"not a GGUF")], 100).unwrap();
        let plan = runtime.plan_cpu(model, config(), 4).unwrap();
        assert!(!plan.options().is_empty());
        assert!(matches!(plan.observe(deadline(), &cancel), Err(RuntimeError::Model(_))));
    }

    /// ADR-009: a real closure's held directory becomes the runtime's only
    /// library search path, as this process's own handle.
    #[cfg(target_os = "linux")]
    #[test]
    fn launch_args_pin_the_library_search_to_the_held_closure_directory() {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|dir| dir.is_dir());
        let base = base.unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned());
        let dir = base.join(format!("autoference-launch-pin-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        fs::write(dir.join("server"), b"fixture-runtime-alpha").unwrap();
        fs::set_permissions(dir.join("server"), fs::Permissions::from_mode(0o700)).unwrap();
        let cancel = AtomicBool::new(false);
        let closure = trust::RuntimeClosure::inspect(fs::File::open(&dir).unwrap(), &fs::File::open(dir.join("server")).unwrap(), 1024, deadline(), &cancel);
        let model = fs::File::open(dir.join("server")).unwrap();
        let result = (|| {
            let runtime = closure?.trust(&trust::fixture::Trusting(TrustState::LocallyTrusted, REVIEWED_REVISION))?;
            let pin = RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, &flags(), values())?;
            let runtime = ObservedRuntime::inspect(runtime, pin, deadline(), &cancel)?;
            let model = AuthorizedLocalSelection::from_open_files(true, vec![model], 100).map_err(|_| RuntimeError::InvalidConfiguration)?;
            let hold = runtime.plan_cpu(model, config(), 4)?.into_hold();
            let path = hold.launch_args(50_000)?.library_path().map(|path| path.to_owned());
            Ok::<_, RuntimeError>((path, hold))
        })();
        let _ = fs::remove_dir_all(&dir);
        // The hold keeps the directory open, so its handle path resolves.
        let (path, hold) = result.unwrap();
        let (path, held) = (path.unwrap(), hold.runtime.closure.directory().unwrap().metadata().unwrap());
        assert!(path.to_str().unwrap().starts_with(&format!("/proc/{}/fd/", std::process::id())), "{path:?}");
        let via_proc = fs::metadata(&path).unwrap();
        assert_eq!((via_proc.dev(), via_proc.ino()), (held.dev(), held.ino()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn launch_args_add_only_the_port_and_the_model_handle() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let plan_shards = |values: DeclaredCpuValues, name: &str, shards: usize| {
            let pin = RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION, &flags(), values).unwrap();
            let runtime = ObservedRuntime::inspect(trusted(f.file(name, b"fixture-runtime-alpha")), pin, deadline(), &cancel).unwrap();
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

    #[test]
    #[cfg(target_os = "linux")]
    fn a_card_changes_only_where_the_work_runs() {
        let project = |card| pin().project(CpuReferenceConfig { card, ..config() }, 2).unwrap();
        let (processor, card) = (project(None), project(Some(GraphicsCard::fixture())));
        let only = |a: &[PlannedOption], b: &[PlannedOption]| a.iter().filter(|o| !b.contains(o)).cloned().collect::<Vec<_>>();
        use PlannedOption::{Switch, Value};
        assert_eq!(only(&processor, &card), [Value("--device", "none".into()), Value("--gpu-layers", "0".into()),
            Switch("--no-kv-offload"), Switch("--no-op-offload")]);
        assert_eq!(only(&card, &processor), [Value("--device", "Vulkan0".into()), Value("--gpu-layers", "9999".into())]);
    }
}

/// Read-only external integration policy; no provider execution or control.
pub mod external;
