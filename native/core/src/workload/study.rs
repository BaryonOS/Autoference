//! GR-P1 prospective component applicability and bounded factorial designs.
//! No actuation, selection authority, empirical admission or causal conclusion.
use super::{mix, DeclaredEnvironment, Metric, Workload, SCENARIO_VERSION};

pub const MAX_FACTORS: usize = 3;
pub const MAX_ATTEMPTS: u64 = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Component {
    Cpu,
    Cache,
    Memory,
    Accelerator,
    Interconnect,
}

/// Research hypotheses, not an actuator/parameter value registry. O owns
/// effective parameter projection and W06/R own authorized experiment controls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dimension {
    OwnedWorkerCount,
    OwnedCpuPlacement,
    OwnedMemoryPlacement,
    OwnedIpcBatching,
    InferenceThreads,
    InferenceDevicePlacement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Factor {
    pub dimension: Dimension,
    pub component: Component,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Requirement {
    ExplicitBoundedAuthorization,
    IndependentSupervisor,
    VerifiedCapability,
    OwnedWorkloadOnly,
    ReversibleScope,
    ExistingModelQualityGate,
}

const OWNED: &[Requirement] = &[
    Requirement::ExplicitBoundedAuthorization,
    Requirement::IndependentSupervisor,
    Requirement::VerifiedCapability,
    Requirement::OwnedWorkloadOnly,
    Requirement::ReversibleScope,
];
const INFERENCE: &[Requirement] = &[
    Requirement::ExplicitBoundedAuthorization,
    Requirement::IndependentSupervisor,
    Requirement::VerifiedCapability,
    Requirement::OwnedWorkloadOnly,
    Requirement::ReversibleScope,
    Requirement::ExistingModelQualityGate,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Applicability {
    Relevant(&'static [Requirement]),
    Irrelevant,
    Unreviewed,
}

/// Prospective relevance only, not a claim that a setting is supported,
/// beneficial, permitted, or scientifically qualified. Newly registered
/// workloads abstain until an explicit applicability review.
pub fn applicability(factor: Factor, workload: Workload) -> Applicability {
    use Component as C;
    use Dimension as D;
    use Workload as W;
    // W05.1's headless compute proxies have explicit CPU hypotheses.
    // Memory/cache placement is not assumed irrelevant merely because the
    // initial generated units are small; leave it unreviewed until a study
    // establishes an applicable placement definition.
    if matches!(workload, W::OfficeLayout | W::BrowserLayout
        | W::BrowserImageDecode | W::DevelopmentCompileLink) {
        return match (factor.dimension, factor.component) {
            (D::OwnedWorkerCount | D::OwnedCpuPlacement, C::Cpu) =>
                Applicability::Relevant(OWNED),
            (D::OwnedCpuPlacement, C::Cache) |
            (D::OwnedMemoryPlacement, C::Memory | C::Cache) =>
                Applicability::Unreviewed,
            _ => Applicability::Irrelevant,
        };
    }
    let generated = matches!(workload, W::CpuInteger | W::CacheAccess | W::MemoryAccess
        | W::Wakeup | W::IpcEcho | W::Responsiveness);
    if !generated && workload != W::InferenceV6 {
        return Applicability::Unreviewed;
    }
    let relevant = match factor.dimension {
        D::OwnedWorkerCount => generated && factor.component == C::Cpu,
        D::OwnedCpuPlacement => generated && (factor.component == C::Cpu
            || (factor.component == C::Cache && matches!(workload, W::CpuInteger | W::CacheAccess))),
        D::OwnedMemoryPlacement => matches!(workload, W::CacheAccess | W::MemoryAccess)
            && (factor.component == C::Memory
                || (factor.component == C::Cache && workload == W::CacheAccess)),
        D::OwnedIpcBatching => workload == W::IpcEcho
            && matches!(factor.component, C::Cpu | C::Memory),
        D::InferenceThreads => workload == W::InferenceV6 && factor.component == C::Cpu,
        D::InferenceDevicePlacement => workload == W::InferenceV6
            && matches!(factor.component, C::Accelerator | C::Interconnect | C::Memory),
    };
    if !relevant {
        Applicability::Irrelevant
    } else if workload == W::InferenceV6 {
        Applicability::Relevant(INFERENCE)
    } else {
        Applicability::Relevant(OWNED)
    }
}

/// Exact declared study stratum. The opaque reference must be bound by the
/// future shared identity/qualification owner to a verified comparable context.
/// Equality here is not scientific compatibility or admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope {
    pub workload: Workload,
    pub scenario_version: u16,
    pub generator_version: u16,
    pub environment: DeclaredEnvironment,
    pub metric: Metric,
    pub comparable_reference: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cost {
    pub elapsed_ms: u64,
    pub work_units: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StudyRequest {
    pub scope: Scope,
    pub factors: Vec<Factor>,
    pub blocks: u16,
    pub replicates_per_cell: u16,
    pub order_seed: u64,
    /// Explicit practical margin in the declared metric's integer units.
    /// No universal threshold is selected by the planner.
    pub margin_units: u64,
    /// Reference to the prospective objective/direction, analysis, comparator,
    /// confounder controls and margin protocol; not a signature or proof.
    pub analysis_reference: [u8; 32],
    pub per_attempt_cap: Cost,
    pub total_cap: Cost,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StudyError {
    Scope,
    Analysis,
    Factors,
    Applicability,
    Budget,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellKind {
    Reference,
    Isolated,
    Interaction,
}

/// One planned attempt, not a measurement or an independent physical device.
/// Factor bit 0 means the frozen reference level; 1 means candidate level.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Trial {
    pub block: u16,
    pub replicate: u16,
    pub cell_mask: u8,
}

impl Trial {
    pub fn kind(self) -> CellKind {
        match self.cell_mask.count_ones() {
            0 => CellKind::Reference,
            1 => CellKind::Isolated,
            _ => CellKind::Interaction,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StudyPlan {
    request: StudyRequest,
    trials: Vec<Trial>,
    declared_total: Cost,
}

impl StudyRequest {
    /// Bounded prospective full two-level factorial within each block/repeat.
    /// No hidden exclusion based on previous effects; no actual execution.
    pub fn plan(self) -> Result<StudyPlan, StudyError> {
        let definition = self.scope.workload.definition();
        if self.scope.scenario_version != SCENARIO_VERSION
            || self.scope.generator_version != definition.generator_version
            || !definition.metrics.contains(&self.scope.metric)
            || self.scope.comparable_reference == [0; 32]
        {
            return Err(StudyError::Scope);
        }
        if self.margin_units == 0 || self.analysis_reference == [0; 32] {
            return Err(StudyError::Analysis);
        }
        if self.factors.is_empty() || self.factors.len() > MAX_FACTORS {
            return Err(StudyError::Factors);
        }
        for (i, factor) in self.factors.iter().enumerate() {
            if self.factors[..i].iter().any(|other| other.dimension == factor.dimension) {
                return Err(StudyError::Factors);
            }
            if !matches!(applicability(*factor, self.scope.workload), Applicability::Relevant(_)) {
                return Err(StudyError::Applicability);
            }
        }
        if self.blocks == 0 || self.replicates_per_cell == 0
            || self.per_attempt_cap.elapsed_ms == 0 || self.per_attempt_cap.work_units == 0
        {
            return Err(StudyError::Budget);
        }
        let cells = 1_u8 << self.factors.len();
        let attempts = u64::from(cells) * u64::from(self.blocks) * u64::from(self.replicates_per_cell);
        if attempts > MAX_ATTEMPTS {
            return Err(StudyError::Budget);
        }
        let declared_total = Cost {
            elapsed_ms: self.per_attempt_cap.elapsed_ms.checked_mul(attempts).ok_or(StudyError::Budget)?,
            work_units: self.per_attempt_cap.work_units.checked_mul(attempts).ok_or(StudyError::Budget)?,
        };
        if declared_total.elapsed_ms > self.total_cap.elapsed_ms
            || declared_total.work_units > self.total_cap.work_units
        {
            return Err(StudyError::Budget);
        }
        let mut trials = Vec::with_capacity(attempts as usize);
        for block in 0..self.blocks {
            for replicate in 0..self.replicates_per_cell {
                let tag = (u64::from(block) << 32) | u64::from(replicate);
                let block_seed = mix(self.order_seed ^ tag);
                let mut order: Vec<_> = (0..cells).collect();
                // Reproducible seeded permutation of the complete cell set.
                // Not a security RNG or independent-random-device evidence.
                order.sort_unstable_by_key(|mask| mix(block_seed ^ u64::from(*mask)));
                trials.extend(order.into_iter().map(|cell_mask| Trial { block, replicate, cell_mask }));
            }
        }
        Ok(StudyPlan { request: self, trials, declared_total })
    }
}

impl StudyPlan {
    pub fn trials(&self) -> &[Trial] {
        &self.trials
    }

    pub fn request(&self) -> &StudyRequest {
        &self.request
    }

    pub fn declared_total(&self) -> Cost {
        self.declared_total
    }

    /// Reject mismatched declared scope. Actual evidence qualification,
    /// completeness, provenance and independence remain external gates.
    pub fn same_declared_scope(&self, evidence_scope: &Scope) -> bool {
        &self.request.scope == evidence_scope
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn factor(dimension: Dimension, component: Component) -> Factor {
        Factor { dimension, component }
    }

    fn study() -> StudyRequest {
        StudyRequest {
            scope: Scope {
                workload: Workload::CacheAccess, scenario_version: SCENARIO_VERSION,
                generator_version: 1, environment: DeclaredEnvironment::SoftwareFixture,
                metric: Metric::AccessLatencyNs, comparable_reference: [1; 32],
            },
            factors: vec![
                factor(Dimension::OwnedWorkerCount, Component::Cpu),
                factor(Dimension::OwnedMemoryPlacement, Component::Memory),
            ],
            blocks: 2, replicates_per_cell: 2, order_seed: 17,
            margin_units: 1, analysis_reference: [2; 32],
            per_attempt_cap: Cost { elapsed_ms: 10, work_units: 4 },
            total_cap: Cost { elapsed_ms: 160, work_units: 64 },
        }
    }

    #[test]
    fn typed_relevance_is_not_authorization() {
        let owned = factor(Dimension::OwnedIpcBatching, Component::Cpu);
        assert!(matches!(applicability(owned, Workload::IpcEcho), Applicability::Relevant(req)
            if req.contains(&Requirement::IndependentSupervisor) && req.contains(&Requirement::ReversibleScope)));
        assert_eq!(applicability(owned, Workload::CpuInteger), Applicability::Irrelevant);
        let ai = factor(Dimension::InferenceThreads, Component::Cpu);
        assert_eq!(applicability(ai, Workload::MemoryAccess), Applicability::Irrelevant);
        assert!(matches!(applicability(ai, Workload::InferenceV6), Applicability::Relevant(req)
            if req.contains(&Requirement::ExistingModelQualityGate)));
        assert_eq!(applicability(factor(Dimension::OwnedWorkerCount, Component::Accelerator),
            Workload::CpuInteger), Applicability::Irrelevant);
    }

    #[test]
    fn complete_factorial_distinguishes_isolated_and_interaction_cells() {
        let request = study();
        let plan = request.clone().plan().unwrap();
        assert_eq!(plan, request.plan().unwrap());
        assert_eq!(plan.trials().len(), 16);
        assert_eq!(plan.declared_total(), Cost { elapsed_ms: 160, work_units: 64 });
        for block in 0..2 {
            for replicate in 0..2 {
                let group: Vec<_> = plan.trials().iter()
                    .filter(|t| t.block == block && t.replicate == replicate).collect();
                assert_eq!(group.len(), 4);
                assert_eq!(group.iter().map(|t| t.cell_mask).collect::<BTreeSet<_>>(),
                    BTreeSet::from([0, 1, 2, 3]));
                for t in group {
                    assert_eq!(t.kind(), match t.cell_mask {
                        0 => CellKind::Reference,
                        1 | 2 => CellKind::Isolated,
                        _ => CellKind::Interaction,
                    });
                }
            }
        }
    }

    #[test]
    fn malformed_irrelevant_and_overbudget_designs_are_refused() {
        let mut s = study();
        s.factors[1] = s.factors[0];
        assert_eq!(s.plan(), Err(StudyError::Factors));
        let mut s = study();
        s.factors[1] = factor(Dimension::InferenceThreads, Component::Cpu);
        assert_eq!(s.plan(), Err(StudyError::Applicability));
        let mut s = study();
        s.margin_units = 0;
        assert_eq!(s.plan(), Err(StudyError::Analysis));
        let mut s = study();
        s.analysis_reference = [0; 32];
        assert_eq!(s.plan(), Err(StudyError::Analysis));
        let mut s = study();
        s.scope.metric = Metric::DecodeTokensPerSecond;
        assert_eq!(s.plan(), Err(StudyError::Scope));
        let mut s = study();
        s.total_cap.elapsed_ms -= 1;
        assert_eq!(s.plan(), Err(StudyError::Budget));
        let mut s = study();
        s.per_attempt_cap.elapsed_ms = u64::MAX;
        assert_eq!(s.plan(), Err(StudyError::Budget));
        let mut s = study();
        s.blocks = u16::MAX;
        assert_eq!(s.plan(), Err(StudyError::Budget));
    }

    #[test]
    fn declared_scope_mismatches_are_not_comparable() {
        let plan = study().plan().unwrap();
        let scope = plan.request().scope;
        assert!(plan.same_declared_scope(&scope));
        for other in [
            Scope { environment: DeclaredEnvironment::BareMetal, ..scope },
            Scope { workload: Workload::MemoryAccess, ..scope },
            Scope { metric: Metric::ElapsedNs, ..scope },
            Scope { comparable_reference: [3; 32], ..scope },
            Scope { generator_version: 2, ..scope },
        ] {
            assert!(!plan.same_declared_scope(&other));
        }
    }
    #[test]
    fn merged_productivity_hypotheses_abstain_on_unreviewed_placement() {
        for workload in [Workload::OfficeLayout, Workload::BrowserLayout,
            Workload::BrowserImageDecode, Workload::DevelopmentCompileLink] {
            let workers = factor(Dimension::OwnedWorkerCount, Component::Cpu);
            let placement = factor(Dimension::OwnedCpuPlacement, Component::Cpu);
            assert!(matches!(applicability(workers, workload), Applicability::Relevant(req)
                if req.contains(&Requirement::IndependentSupervisor)
                    && req.contains(&Requirement::ReversibleScope)));
            assert!(matches!(applicability(placement, workload), Applicability::Relevant(_)));
            assert_eq!(applicability(factor(Dimension::OwnedMemoryPlacement, Component::Memory), workload),
                Applicability::Unreviewed);
            assert_eq!(applicability(factor(Dimension::OwnedCpuPlacement, Component::Cache), workload),
                Applicability::Unreviewed);
            assert_eq!(applicability(factor(Dimension::InferenceThreads, Component::Cpu), workload),
                Applicability::Irrelevant);
            let mut s = study();
            s.scope.workload = workload;
            s.scope.metric = Metric::CompletionLatencyNs;
            s.factors = vec![workers];
            assert_eq!(s.clone().plan().unwrap().trials().len(), 8);
            s.factors.push(factor(Dimension::OwnedMemoryPlacement, Component::Memory));
            assert_eq!(s.plan(), Err(StudyError::Applicability));
        }
    }

}
