//! AW-P1 workload definitions and deterministic input planning.
//! Planning has no adapter, measurement, admission, process, policy or transmission
//! authority; `executor` alone runs bounded in-process generated work, and
//! `session` chooses and guards a series of such runs.

pub mod execution_fixture;
pub mod executor;
pub mod productivity;
pub mod media;
pub mod session;
pub mod reviewed;
pub mod change;

/// Structural parser/planner limit, not a physical resource recommendation.
pub const MAX_PHASES: usize = 64;
pub const SCENARIO_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Domain {
    Cpu,
    Cache,
    Memory,
    Scheduling,
    Ipc,
    Responsiveness,
    AiInference,
    OfficeProductivity,
    BrowserLike,
    Development,
    Gaming,
    Graphics,
    Media,
    Storage,
    Networking,
    IdleBackground,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Workload {
    CpuInteger,
    CacheAccess,
    MemoryAccess,
    Wakeup,
    IpcEcho,
    Responsiveness,
    InferenceV6,
    OfficeLayout,
    BrowserLayout,
    BrowserImageDecode,
    DevelopmentCompileLink,
    MediaFrameComposite,
    GameSimulation,
    MediaAssetChunk,
    AudioBlock,
    VideoLuma,
    StorageScratchFixture,
    LoopbackMessageFixture,
    IdleWindowFixture,
    BackgroundDutyFixture,
    SustainedDutyFixture,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    PortableGenerated,
    ExistingInferenceV6,
    HeadlessMediaFixture,
    HeadlessIoFixture,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    IntegerCompute,
    AddressableMemory,
    MonotonicClock,
    OwnedIpc,
    ExistingInferenceV6,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityState {
    Available,
    Unsupported,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Metric {
    CorrectWork,
    ElapsedNs,
    CorrectWorkPerSecond,
    BytesPerSecond,
    AccessLatencyNs,
    ReleaseToRunNs,
    RoundTripNs,
    DeadlineMisses,
    PrefillTokensPerSecond,
    DecodeTokensPerSecond,
    CompletionLatencyNs,
    DroppedUnits,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputCheck {
    IntegerTransform,
    MemoryReadback,
    ReleaseToken,
    IpcEcho,
    ExistingInferenceQualityGate,
    GeneratedProxyChecksum,
    GeneratedScratchReadback,
    GeneratedMessageIntegrity,
    GeneratedDutyWindow,
}

/// Registry metadata; listed metrics are applicable, not available or measured.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Definition {
    pub domain: Domain,
    pub generator_version: u16,
    pub backend: Backend,
    pub capabilities: &'static [Capability],
    pub metrics: &'static [Metric],
    pub output_check: OutputCheck,
}

impl Workload {
    pub const ALL: [Self; 21] = [
        Self::CpuInteger,
        Self::CacheAccess,
        Self::MemoryAccess,
        Self::Wakeup,
        Self::IpcEcho,
        Self::Responsiveness,
        Self::InferenceV6,
        Self::OfficeLayout,
        Self::BrowserLayout,
        Self::BrowserImageDecode,
        Self::DevelopmentCompileLink,
        Self::MediaFrameComposite,
        Self::GameSimulation,
        Self::MediaAssetChunk,
        Self::AudioBlock,
        Self::VideoLuma,
        Self::StorageScratchFixture,
        Self::LoopbackMessageFixture,
        Self::IdleWindowFixture,
        Self::BackgroundDutyFixture,
        Self::SustainedDutyFixture,
    ];

    pub fn definition(self) -> Definition {
        use Capability as C;
        use Metric as M;
        use OutputCheck as O;
        let (domain, backend, capabilities, metrics, output_check): (
            Domain, Backend, &'static [Capability], &'static [Metric], OutputCheck,
        ) = match self {
            Self::CpuInteger => (
                Domain::Cpu, Backend::PortableGenerated,
                &[C::IntegerCompute, C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::CorrectWorkPerSecond],
                O::IntegerTransform,
            ),
            Self::CacheAccess | Self::MemoryAccess => (
                if self == Self::CacheAccess { Domain::Cache } else { Domain::Memory },
                Backend::PortableGenerated,
                &[C::AddressableMemory, C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::BytesPerSecond, M::AccessLatencyNs],
                O::MemoryReadback,
            ),
            Self::Wakeup | Self::Responsiveness => (
                if self == Self::Wakeup { Domain::Scheduling } else { Domain::Responsiveness },
                Backend::PortableGenerated,
                &[C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::ReleaseToRunNs, M::DeadlineMisses],
                O::ReleaseToken,
            ),
            Self::IpcEcho => (
                Domain::Ipc, Backend::PortableGenerated,
                &[C::OwnedIpc, C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::RoundTripNs],
                O::IpcEcho,
            ),
            Self::InferenceV6 => (
                Domain::AiInference, Backend::ExistingInferenceV6,
                &[C::ExistingInferenceV6, C::MonotonicClock],
                &[M::ElapsedNs, M::PrefillTokensPerSecond, M::DecodeTokensPerSecond],
                O::ExistingInferenceQualityGate,
            ),
            Self::OfficeLayout | Self::BrowserLayout | Self::BrowserImageDecode
            | Self::DevelopmentCompileLink => (
                match self {
                    Self::OfficeLayout => Domain::OfficeProductivity,
                    Self::DevelopmentCompileLink => Domain::Development,
                    _ => Domain::BrowserLike,
                },
                Backend::PortableGenerated,
                &[C::IntegerCompute, C::AddressableMemory, C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::CompletionLatencyNs, M::CorrectWorkPerSecond],
                O::GeneratedProxyChecksum,
            ),
            Self::MediaFrameComposite | Self::GameSimulation | Self::AudioBlock | Self::VideoLuma => (
                match self {
                    Self::MediaFrameComposite => Domain::Graphics,
                    Self::GameSimulation => Domain::Gaming,
                    _ => Domain::Media,
                },
                Backend::HeadlessMediaFixture,
                &[C::IntegerCompute, C::AddressableMemory, C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::CompletionLatencyNs, M::CorrectWorkPerSecond,
                    M::DeadlineMisses, M::DroppedUnits],
                O::GeneratedProxyChecksum,
            ),
            Self::MediaAssetChunk => (
                Domain::Gaming, Backend::HeadlessMediaFixture,
                &[C::IntegerCompute, C::AddressableMemory, C::MonotonicClock],
                &[M::CorrectWork, M::ElapsedNs, M::CompletionLatencyNs, M::CorrectWorkPerSecond],
                O::GeneratedProxyChecksum,
            ),
            Self::StorageScratchFixture => (
                Domain::Storage, Backend::HeadlessIoFixture,
                &[C::AddressableMemory, C::MonotonicClock],
                &[M::CorrectWork], O::GeneratedScratchReadback,
            ),
            Self::LoopbackMessageFixture => (
                Domain::Networking, Backend::HeadlessIoFixture,
                &[C::AddressableMemory, C::MonotonicClock],
                &[M::CorrectWork], O::GeneratedMessageIntegrity,
            ),
            Self::IdleWindowFixture | Self::BackgroundDutyFixture | Self::SustainedDutyFixture => (
                Domain::IdleBackground, Backend::HeadlessIoFixture,
                &[C::MonotonicClock], &[M::CorrectWork], O::GeneratedDutyWindow,
            ),
        };
        // Version 1 of the memory work read one word per unit.
        let generator_version = if self.is_memory() { 2 } else { 1 };
        Definition { domain, generator_version, backend, capabilities, metrics, output_check }
    }

    /// Map only the explicitly registered headless media workloads.
    pub fn media_proxy(self) -> Option<media::MediaProxy> {
        Some(match self {
            Self::MediaFrameComposite => media::MediaProxy::FrameComposite,
            Self::GameSimulation => media::MediaProxy::GameSimulation,
            Self::MediaAssetChunk => media::MediaProxy::AssetChunk,
            Self::AudioBlock => media::MediaProxy::AudioBlock,
            Self::VideoLuma => media::MediaProxy::VideoLuma,
            _ => return None,
        })
    }

    fn is_io_fixture(self) -> bool {
        matches!(self, Self::StorageScratchFixture | Self::LoopbackMessageFixture
            | Self::IdleWindowFixture | Self::BackgroundDutyFixture | Self::SustainedDutyFixture)
    }

    fn is_memory(self) -> bool {
        matches!(self, Self::CacheAccess | Self::MemoryAccess)
    }

    fn is_productivity(self) -> bool {
        matches!(self, Self::OfficeLayout | Self::BrowserLayout
            | Self::BrowserImageDecode | Self::DevelopmentCompileLink)
    }
}

/// Intended environment only. A manifest is never proof of an execution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeclaredEnvironment {
    SoftwareFixture,
    VirtualMachine,
    BareMetal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScenarioFamily {
    Component,
    Scheduling,
    Inference,
    Mixed,
    Office,
    Browser,
    Development,
    GamingGraphics,
    Media,
    StorageNetworking,
    IdleBackground,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Locality {
    None,
    Sequential,
    Strided { words: u32 },
    Scattered,
}

pub mod io_fixture;

/// Distinct measurement regimes. Fixed time still has a finite work cap.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arrival {
    FixedWork,
    FixedTime,
    Periodic { period_ms: u64, deadline_ms: u64 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Phase {
    pub workload: Workload,
    pub generator_version: u16,
    /// Earlier phase indices; strictly increasing, no duplicates.
    pub depends_on: Vec<usize>,
    /// Relative to the end of scenario warmup.
    pub start_ms: u64,
    pub duration_ms: u64,
    /// Total work cap across all workers, not a per-worker count.
    pub max_units: u32,
    pub workers: u16,
    /// Total declared phase working set, shared or partitioned by its adapter.
    pub working_set_bytes: u64,
    pub locality: Locality,
    pub arrival: Arrival,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Envelope {
    pub max_elapsed_ms: u64,
    pub max_workers: u16,
    pub max_working_set_bytes: u64,
    pub max_work_units: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scenario {
    pub version: u16,
    pub family: ScenarioFamily,
    pub seed: u64,
    pub replicate: u32,
    pub environment: DeclaredEnvironment,
    pub warmup_ms: u64,
    pub cooldown_ms: u64,
    pub phases: Vec<Phase>,
    pub envelope: Envelope,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanError {
    Version,
    PhaseCount,
    InvalidPhase,
    Dependency,
    Locality,
    Arrival,
    Family,
    Budget,
    Index,
    ExistingProtocol,
    Environment,
    FixtureAdapterRequired,
}

/// Prospective applicability and controlled study planning only.
pub mod study;

/// A structurally checked plan. It conveys no authorization or admission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedScenario(Scenario);

/// Aggregate declared activity at one instant of a software fixture.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FixtureActivity {
    pub workers: u16,
    pub working_set_bytes: u64,
}

fn active_resources(phases: &[Phase], phase_time_ms: u64) -> Option<FixtureActivity> {
    let mut activity = FixtureActivity::default();
    for phase in phases {
        if phase_time_ms.checked_sub(phase.start_ms).is_some_and(|offset| offset < phase.duration_ms) {
            activity.workers = activity.workers.checked_add(phase.workers)?;
            activity.working_set_bytes = activity.working_set_bytes.checked_add(phase.working_set_bytes)?;
        }
    }
    Some(activity)
}

/// A unit of memory work reads this many words. With one word per unit, reading
/// the list of units would take more time than the work.
pub const READS_PER_UNIT: u32 = 512;

/// Deterministically generated input and expected output, not performance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratedItem {
    pub operand: u64,
    pub expected_output: u64,
    /// Memory work: the order of its reads, and how many the units before it made.
    pub reads: Option<(Locality, u64)>,
    pub release_ms: Option<u64>,
}

impl GeneratedItem {
    pub fn matches_output(self, observed: u64) -> bool {
        self.expected_output == observed
    }
}

/// Prospective experimental policy declarations, never actuation authority.
pub mod policy_fixture;

impl Scenario {
    pub fn validate(self) -> Result<ValidatedScenario, PlanError> {
        if self.version != SCENARIO_VERSION {
            return Err(PlanError::Version);
        }
        if self.phases.is_empty() || self.phases.len() > MAX_PHASES {
            return Err(PlanError::PhaseCount);
        }
        let mut ends = Vec::with_capacity(self.phases.len());
        let mut total_units = 0_u64;
        for (index, phase) in self.phases.iter().enumerate() {
            if phase.generator_version != phase.workload.definition().generator_version {
                return Err(PlanError::Version);
            }
            if phase.duration_ms == 0 || phase.max_units == 0 || phase.workers == 0 {
                return Err(PlanError::InvalidPhase);
            }
            let end = phase.start_ms.checked_add(phase.duration_ms).ok_or(PlanError::Budget)?;
            let mut previous = None;
            if phase.depends_on.len() > index {
                return Err(PlanError::Dependency);
            }
            for &dep in &phase.depends_on {
                if dep >= index || previous.is_some_and(|p| p >= dep) || ends[dep] > phase.start_ms {
                    return Err(PlanError::Dependency);
                }
                previous = Some(dep);
            }
            ends.push(end);
            total_units = total_units.checked_add(u64::from(phase.max_units)).ok_or(PlanError::Budget)?;
            if phase.workload.is_memory() {
                if phase.working_set_bytes < 8 || phase.working_set_bytes % 8 != 0
                    || matches!(phase.locality, Locality::None | Locality::Strided { words: 0 })
                {
                    return Err(PlanError::Locality);
                }
            } else if phase.locality != Locality::None {
                return Err(PlanError::Locality);
            }
            if phase.workload.is_productivity()
                && phase.working_set_bytes < productivity::DECLARED_SCRATCH_PER_WORKER
                    * u64::from(phase.workers)
            {
                return Err(PlanError::Budget);
            }
            if phase.workload.media_proxy().is_some() {
                if self.environment != DeclaredEnvironment::SoftwareFixture {
                    return Err(PlanError::Environment);
                }
                if phase.max_units > media::MAX_PROXY_UNITS
                    || phase.working_set_bytes < media::DECLARED_SCRATCH_PER_WORKER
                        * u64::from(phase.workers)
                {
                    return Err(PlanError::Budget);
                }
                if phase.workload == Workload::MediaAssetChunk {
                    if matches!(phase.arrival, Arrival::Periodic { .. }) {
                        return Err(PlanError::Arrival);
                    }
                } else if media::phase_pacing(phase).is_none() {
                    return Err(PlanError::Arrival);
                }
            }
            if phase.workload.is_io_fixture() {
                if self.environment != DeclaredEnvironment::SoftwareFixture {
                    return Err(PlanError::Environment);
                }
                // Validate without allocating buffers or using an execution seed.
                io_fixture::plan_for_phase(phase, 0)?;
            }
            if matches!(phase.workload, Workload::Wakeup | Workload::Responsiveness)
                && !matches!(phase.arrival, Arrival::Periodic { .. })
            {
                return Err(PlanError::Arrival);
            }
            if let Arrival::Periodic { period_ms, deadline_ms } = phase.arrival {
                let last = u64::from(phase.max_units - 1)
                    .checked_mul(period_ms)
                    .and_then(|offset| offset.checked_add(deadline_ms));
                if period_ms == 0 || deadline_ms == 0 || deadline_ms > period_ms
                    || last.is_none_or(|value| value > phase.duration_ms)
                {
                    return Err(PlanError::Arrival);
                }
            }
            let domain = phase.workload.definition().domain;
            let belongs = match self.family {
                ScenarioFamily::Component => matches!(domain, Domain::Cpu | Domain::Cache | Domain::Memory),
                ScenarioFamily::Scheduling => matches!(domain, Domain::Scheduling | Domain::Ipc | Domain::Responsiveness),
                ScenarioFamily::Inference => domain == Domain::AiInference,
                ScenarioFamily::Mixed => true,
                ScenarioFamily::Office => domain == Domain::OfficeProductivity,
                ScenarioFamily::Browser => domain == Domain::BrowserLike,
                ScenarioFamily::Development => domain == Domain::Development,
                ScenarioFamily::GamingGraphics => matches!(domain, Domain::Gaming | Domain::Graphics),
                ScenarioFamily::Media => domain == Domain::Media,
                ScenarioFamily::StorageNetworking => matches!(domain, Domain::Storage | Domain::Networking),
                ScenarioFamily::IdleBackground => domain == Domain::IdleBackground,
            };
            if !belongs {
                return Err(PlanError::Family);
            }
        }
        if self.family == ScenarioFamily::Mixed
            && self.phases.iter().all(|p| p.workload.definition().domain == self.phases[0].workload.definition().domain)
        {
            return Err(PlanError::Family);
        }
        let elapsed = self.warmup_ms.checked_add(*ends.iter().max().ok_or(PlanError::PhaseCount)?)
            .and_then(|time| time.checked_add(self.cooldown_ms)).ok_or(PlanError::Budget)?;
        if elapsed > self.envelope.max_elapsed_ms || total_units > self.envelope.max_work_units {
            return Err(PlanError::Budget);
        }
        // Every increase in simultaneous declared use occurs at a phase start.
        // Half-open intervals permit reuse at an exact phase boundary.
        for phase in &self.phases {
            let activity = active_resources(&self.phases, phase.start_ms).ok_or(PlanError::Budget)?;
            if activity.workers > self.envelope.max_workers
                || activity.working_set_bytes > self.envelope.max_working_set_bytes
            {
                return Err(PlanError::Budget);
            }
        }
        Ok(ValidatedScenario(self))
    }
}

impl ValidatedScenario {
    pub fn manifest(&self) -> &Scenario {
        &self.0
    }

    /// Fixture runner projection for elapsed time since scenario start.
    /// Pass only this value to the fixture policy, keeping the plan private.
    pub fn fixture_activity_at(&self, elapsed_ms: u64) -> Option<FixtureActivity> {
        let scenario = &self.0;
        if scenario.environment != DeclaredEnvironment::SoftwareFixture {
            return None;
        }
        // Validation bounds the complete interval, including warmup and cooldown.
        let last_phase_end = scenario.phases.iter().map(|p| p.start_ms + p.duration_ms).max()?;
        if elapsed_ms >= scenario.warmup_ms + last_phase_end + scenario.cooldown_ms {
            return None;
        }
        match elapsed_ms.checked_sub(scenario.warmup_ms) {
            Some(phase_time) => active_resources(&scenario.phases, phase_time),
            None => Some(FixtureActivity::default()),
        }
    }

    /// Check reported capabilities separately from structural resource planning.
    /// Even all Available is not independent transient admission.
    pub fn check_capabilities(
        &self,
        mut state: impl FnMut(Capability) -> CapabilityState,
    ) -> Result<(), (Capability, CapabilityState)> {
        for phase in &self.0.phases {
            for &capability in phase.workload.definition().capabilities {
                let observed = state(capability);
                if observed != CapabilityState::Available {
                    return Err((capability, observed));
                }
            }
        }
        Ok(())
    }

    fn phase_seed(&self, phase_index: usize) -> u64 {
        let tag = (u64::from(self.0.replicate) << 32) | phase_index as u64;
        mix(self.0.seed.wrapping_add(0x9e3779b97f4a7c15) ^ tag)
    }

    /// The immutable initial value of a generated memory word. Repeated accesses
    /// to the same index must expect the same value regardless of access order.
    /// No allocation, memory access, or physical measurement occurs here.
    pub fn initial_word(&self, phase_index: usize, word_index: u64) -> Result<u64, PlanError> {
        let phase = self.0.phases.get(phase_index).ok_or(PlanError::Index)?;
        if !phase.workload.is_memory() || word_index >= phase.working_set_bytes / 8 {
            return Err(PlanError::Index);
        }
        Ok(mix(self.phase_seed(phase_index) ^ 0xd1b54a32d192ed03 ^ word_index))
    }

    /// Typed memory-only I/O and schedule fixture plan, never an executor.
    pub fn io_plan(&self, phase_index: usize) -> Result<io_fixture::FixturePlan, PlanError> {
        let phase = self.0.phases.get(phase_index).ok_or(PlanError::Index)?;
        if self.0.environment != DeclaredEnvironment::SoftwareFixture {
            return Err(PlanError::Environment);
        }
        io_fixture::plan_for_phase(phase, self.phase_seed(phase_index))
    }

    /// O(1) random access to a bounded input, no allocation of the working set.
    /// The inference descriptor deliberately delegates to the existing protocol.
    pub fn item(&self, phase_index: usize, ordinal: u32) -> Result<GeneratedItem, PlanError> {
        let phase = self.0.phases.get(phase_index).ok_or(PlanError::Index)?;
        if ordinal >= phase.max_units {
            return Err(PlanError::Index);
        }
        if phase.workload == Workload::InferenceV6 {
            return Err(PlanError::ExistingProtocol);
        }
        if phase.workload.is_io_fixture() {
            return Err(PlanError::FixtureAdapterRequired);
        }
        let operand = mix(self.phase_seed(phase_index).wrapping_add(u64::from(ordinal)));
        let reads = phase.workload.is_memory()
            .then(|| (phase.locality, u64::from(ordinal) * u64::from(READS_PER_UNIT)));
        let release_ms = match phase.arrival {
            Arrival::Periodic { period_ms, .. } => Some(phase.start_ms + u64::from(ordinal) * period_ms),
            _ => None,
        };
        let (operand, expected_output) = match reads {
            Some((locality, first)) => {
                let (words, mut sum) = (phase.working_set_bytes / 8, 0_u64);
                let wide = u128::from(words);
                for offset in 0..u64::from(READS_PER_UNIT) {
                    let read = first + offset;
                    let index = match locality {
                        Locality::Sequential => read % words,
                        Locality::Strided { words: stride } => (u128::from(read) * u128::from(stride) % wide) as u64,
                        Locality::Scattered => ((u128::from(mix(operand.wrapping_add(offset))) * wide) >> 64) as u64,
                        Locality::None => return Err(PlanError::Locality),
                    };
                    sum = sum.wrapping_add(self.initial_word(phase_index, index)?);
                }
                (operand, sum)
            }
            None if phase.workload == Workload::CpuInteger => (operand, mix(operand)),
            None if phase.workload.is_productivity() => (
                operand, productivity::expected_output(phase.workload, operand)
                    .ok_or(PlanError::InvalidPhase)?,
            ),
            None if phase.workload.media_proxy().is_some() => (
                operand, phase.workload.media_proxy().ok_or(PlanError::InvalidPhase)?
                    .expected(operand, 0).ok_or(PlanError::InvalidPhase)?,
            ),
            None => (operand, operand),
        };
        Ok(GeneratedItem { operand, expected_output, reads, release_ms })
    }
}

pub mod identity;

/// Local experiment identity fixtures, not empirical admission.
pub mod experiment_fixture;

/// SplitMix64 finalizer, fixed wrapping integer operations; not a security RNG.
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase(workload: Workload) -> Phase {
        Phase {
            workload, generator_version: workload.definition().generator_version, depends_on: vec![], start_ms: 0,
            duration_ms: 20, max_units: 4, workers: 1, working_set_bytes: 0,
            locality: Locality::None, arrival: Arrival::FixedWork,
        }
    }

    fn scenario(phases: Vec<Phase>) -> Scenario {
        Scenario {
            version: 1, family: ScenarioFamily::Component, seed: 0, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture,
            warmup_ms: 2, cooldown_ms: 3, phases,
            envelope: Envelope { max_elapsed_ms: 100, max_workers: 2, max_working_set_bytes: 64, max_work_units: 16 },
        }
    }

    #[test]
    fn registry_is_model_less_except_the_existing_inference_reference() {
        for workload in Workload::ALL {
            let definition = workload.definition();
            assert!(!definition.metrics.is_empty());
            assert!(definition.capabilities.contains(&Capability::MonotonicClock));
            assert_eq!(definition.domain == Domain::AiInference, workload == Workload::InferenceV6);
        }
        let mut s = scenario(vec![phase(Workload::InferenceV6)]);
        s.family = ScenarioFamily::Inference;
        let plan = s.validate().unwrap();
        assert_eq!(plan.item(0, 0), Err(PlanError::ExistingProtocol));
        assert_eq!(Workload::InferenceV6.definition().output_check, OutputCheck::ExistingInferenceQualityGate);
    }

    #[test]
    fn deterministic_inputs_and_correctness_not_performance() {
        let s = scenario(vec![phase(Workload::CpuInteger)]);
        let plan = s.clone().validate().unwrap();
        let item = plan.item(0, 0).unwrap();
        assert_eq!(mix(0x9e3779b97f4a7c15), 0xe220a8397b1dcdaf);
        assert_eq!(item, s.clone().validate().unwrap().item(0, 0).unwrap());
        assert_ne!(item, plan.item(0, 1).unwrap());
        assert!(item.matches_output(mix(item.operand)));
        assert!(!item.matches_output(item.expected_output ^ 1));
        assert_eq!(plan.item(0, 4), Err(PlanError::Index));
        assert_eq!(plan.item(1, 0), Err(PlanError::Index));
        let mut repeat = s.clone();
        repeat.replicate = 1;
        assert_ne!(item, repeat.validate().unwrap().item(0, 0).unwrap());
        let mut different_seed = s;
        different_seed.seed = 1;
        assert_ne!(item, different_seed.validate().unwrap().item(0, 0).unwrap());
    }

    #[test]
    fn environment_is_explicit_and_never_attested_by_generation() {
        let fixture = scenario(vec![phase(Workload::CpuInteger)]);
        let item = fixture.clone().validate().unwrap().item(0, 0).unwrap();
        for environment in [DeclaredEnvironment::VirtualMachine, DeclaredEnvironment::BareMetal] {
            let mut other = fixture.clone();
            other.environment = environment;
            let plan = other.validate().unwrap();
            assert_ne!(plan.manifest(), &fixture);
            assert_eq!(plan.item(0, 0).unwrap(), item);
        }
    }

    /// Room for more words than one unit reads.
    fn memory_plan(phase: &Phase) -> ValidatedScenario {
        let mut memory = scenario(vec![phase.clone()]);
        memory.envelope.max_working_set_bytes = 8 * 1024;
        memory.validate().unwrap()
    }

    #[test]
    fn memory_reads_follow_their_order_and_the_declared_working_set_is_bounded() {
        let mut p = phase(Workload::CacheAccess);
        p.working_set_bytes = 8 * 1021;
        p.locality = Locality::Sequential;
        let sums = |p: &Phase| [0, 1, 2].map(|unit| memory_plan(p).item(0, unit).unwrap().expected_output);
        let of = |index: fn(u64) -> u64| [0, 1, 2].map(|unit| (0..512).fold(0_u64, |sum, offset|
            sum.wrapping_add(memory_plan(&p).initial_word(0, index(unit * 512 + offset)).unwrap())));
        let (in_order, by_three) = (of(|read| read % 1021), of(|read| read * 3 % 1021));
        assert_eq!(sums(&p), in_order);
        p.locality = Locality::Strided { words: 3 };
        assert_eq!(sums(&p), by_three);
        p.locality = Locality::Scattered;
        let plan = memory_plan(&p);
        for unit in [0, 1, 2].map(|unit| plan.item(0, unit).unwrap()) {
            // The place of a random number among 1021 equal parts of its range.
            let place = |number: u64| ((number >> 32) * 1021 + (((number & 0xffff_ffff) * 1021) >> 32)) >> 32;
            let sum = (0..512).fold(0_u64, |sum, offset| sum.wrapping_add(
                plan.initial_word(0, place(mix(unit.operand.wrapping_add(offset)))).unwrap()));
            assert_eq!(unit.expected_output, sum);
        }
        p.locality = Locality::Strided { words: 0 };
        assert_eq!(scenario(vec![p.clone()]).validate(), Err(PlanError::Locality));
        p.locality = Locality::Sequential;
        p.working_set_bytes = 31;
        assert_eq!(scenario(vec![p]).validate(), Err(PlanError::Locality));
    }

    #[test]
    fn memory_words_depend_only_on_their_place() {
        let mut p = phase(Workload::MemoryAccess);
        p.working_set_bytes = 8 * 1024;
        p.workers = 2;
        p.locality = Locality::Sequential;
        let plan = memory_plan(&p);
        let [first, second, repeated] = [0, 1, 2].map(|unit| plan.item(0, unit).unwrap().expected_output);
        assert_eq!(first, repeated);
        assert_ne!(first, second);
        assert_ne!(plan.initial_word(0, 0), plan.initial_word(0, 1));
        assert_eq!(plan.initial_word(0, 1024), Err(PlanError::Index));
        assert_eq!(plan.initial_word(1, 0), Err(PlanError::Index));
        let cpu = scenario(vec![phase(Workload::CpuInteger)]).validate().unwrap();
        assert_eq!(cpu.initial_word(0, 0), Err(PlanError::Index));
    }

    #[test]
    fn mixed_scenarios_require_distinct_domains_and_bounded_phase_count() {
        let cpu = phase(Workload::CpuInteger);
        let mut wakeup = phase(Workload::Wakeup);
        wakeup.arrival = Arrival::Periodic { period_ms: 5, deadline_ms: 5 };
        let mut s = scenario(vec![cpu.clone(), wakeup]);
        s.family = ScenarioFamily::Mixed;
        assert!(s.clone().validate().is_ok());
        s.phases[1] = cpu.clone();
        assert_eq!(s.validate(), Err(PlanError::Family));
        let s = scenario(vec![cpu; MAX_PHASES + 1]);
        assert_eq!(s.validate(), Err(PlanError::PhaseCount));
        assert_eq!(scenario(vec![]).validate(), Err(PlanError::PhaseCount));
    }

    fn overlapping_fixture() -> Scenario {
        let mut cpu = phase(Workload::CpuInteger);
        cpu.working_set_bytes = 8;
        let mut memory = phase(Workload::MemoryAccess);
        memory.start_ms = 5;
        memory.working_set_bytes = 32;
        memory.locality = Locality::Sequential;
        let mut s = scenario(vec![cpu, memory]);
        s.family = ScenarioFamily::Mixed;
        s
    }

    #[test]
    fn fixture_activity_tracks_half_open_overlap_and_idle_windows() {
        let plan = overlapping_fixture().validate().unwrap();
        for (elapsed, workers, working_set_bytes) in [
            (0, 0, 0), (1, 0, 0), (2, 1, 8), (6, 1, 8), (7, 2, 40),
            (21, 2, 40), (22, 1, 32), (26, 1, 32), (27, 0, 0), (29, 0, 0),
        ] {
            assert_eq!(
                plan.fixture_activity_at(elapsed),
                Some(FixtureActivity { workers, working_set_bytes }),
            );
        }
        assert_eq!(plan.fixture_activity_at(30), None);
        assert_eq!(plan.fixture_activity_at(u64::MAX), None);

        let mut with_gap = overlapping_fixture();
        with_gap.phases[1].start_ms = 25;
        let plan = with_gap.validate().unwrap();
        assert_eq!(plan.fixture_activity_at(22), Some(FixtureActivity::default()));
        assert_eq!(plan.fixture_activity_at(26), Some(FixtureActivity::default()));
        assert_eq!(plan.fixture_activity_at(27), Some(FixtureActivity { workers: 1, working_set_bytes: 32 }));
    }

    #[test]
    fn fixture_activity_hides_future_resources_and_refuses_other_environments() {
        let base = overlapping_fixture();
        let plan = base.clone().validate().unwrap();
        let mut changed = base.clone();
        changed.phases[1].working_set_bytes = 48;
        changed.phases[1].duration_ms += 1;
        let changed = changed.validate().unwrap();
        for elapsed in 0..7 {
            assert_eq!(plan.fixture_activity_at(elapsed), changed.fixture_activity_at(elapsed));
        }
        assert_ne!(plan.fixture_activity_at(7), changed.fixture_activity_at(7));

        for environment in [DeclaredEnvironment::BareMetal, DeclaredEnvironment::VirtualMachine] {
            let mut other = base.clone();
            other.environment = environment;
            assert_eq!(other.validate().unwrap().fixture_activity_at(7), None);
        }
    }

    #[test]
    fn periodic_releases_and_deadlines_are_checked() {
        let mut p = phase(Workload::Responsiveness);
        p.start_ms = 7;
        let mut s = scenario(vec![p.clone()]);
        s.family = ScenarioFamily::Scheduling;
        assert_eq!(s.clone().validate(), Err(PlanError::Arrival));
        p.arrival = Arrival::Periodic { period_ms: 5, deadline_ms: 5 };
        s.phases[0] = p.clone();
        let plan = s.clone().validate().unwrap();
        assert_eq!(plan.item(0, 0).unwrap().release_ms, Some(7));
        assert_eq!(plan.item(0, 3).unwrap().release_ms, Some(22));
        p.duration_ms = 19;
        s.phases[0] = p.clone();
        assert_eq!(s.clone().validate(), Err(PlanError::Arrival));
        p.arrival = Arrival::Periodic { period_ms: u64::MAX, deadline_ms: 1 };
        s.phases[0] = p;
        assert_eq!(s.validate(), Err(PlanError::Arrival));
    }

    #[test]
    fn dependency_graph_and_parallel_envelopes_fail_closed() {
        let a = phase(Workload::CpuInteger);
        let mut b = a.clone();
        b.depends_on = vec![0];
        let mut s = scenario(vec![a.clone(), b.clone()]);
        assert_eq!(s.clone().validate(), Err(PlanError::Dependency));
        s.phases[1].start_ms = 20;
        s.envelope.max_workers = 1;
        assert!(s.clone().validate().is_ok());
        s.phases[1].depends_on = vec![1];
        assert_eq!(s.clone().validate(), Err(PlanError::Dependency));
        s.phases[1].depends_on.clear();
        s.phases[1].start_ms = 19;
        assert_eq!(s.clone().validate(), Err(PlanError::Budget));
        s.phases[1].start_ms = u64::MAX;
        assert_eq!(s.validate(), Err(PlanError::Budget));
        b.depends_on.clear();
        let mut memory = phase(Workload::MemoryAccess);
        memory.working_set_bytes = 40;
        memory.locality = Locality::Sequential;
        assert_eq!(scenario(vec![memory.clone(), memory]).validate(), Err(PlanError::Budget));
        let mut s = scenario(vec![a, b]);
        s.envelope.max_work_units = 7;
        assert_eq!(s.validate(), Err(PlanError::Budget));
    }

    #[test]
    fn unknown_versions_families_and_capabilities_are_not_assumed() {
        let mut s = scenario(vec![phase(Workload::CpuInteger)]);
        s.version = 2;
        assert_eq!(s.clone().validate(), Err(PlanError::Version));
        s.version = 1;
        s.phases[0].generator_version = 2;
        assert_eq!(s.clone().validate(), Err(PlanError::Version));
        s.phases[0].generator_version = 1;
        s.family = ScenarioFamily::Inference;
        assert_eq!(s.clone().validate(), Err(PlanError::Family));
        s.family = ScenarioFamily::Component;
        let plan = s.validate().unwrap();
        assert_eq!(plan.check_capabilities(|_| CapabilityState::Unknown), Err((Capability::IntegerCompute, CapabilityState::Unknown)));
        assert_eq!(plan.check_capabilities(|_| CapabilityState::Unsupported), Err((Capability::IntegerCompute, CapabilityState::Unsupported)));
        assert!(plan.check_capabilities(|_| CapabilityState::Available).is_ok());
    }
}
