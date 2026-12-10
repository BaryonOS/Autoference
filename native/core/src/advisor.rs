//! Evidence-only model advice. No discovery, admission, installation or execution authority.
//!
//! The native evidence producer must verify the model, runtime, provenance, resource
//! bounds and common evaluation scope independently. Provider hints and renderer
//! assertions are not evidence. These types are not a security or authorization gate.
use crate::requirements::Requirements;

pub mod preflight;

pub const MAX_CANDIDATES: usize = 1024;

/// Conservative bounds from a common, independently validated evaluation method.
/// These are not inferred from a model name, quantization or parameter count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Interval {
    pub lower: u64,
    pub upper: u64,
}

impl Interval {
    fn valid(self, minimum: u64, maximum: u64) -> bool {
        self.lower >= minimum && self.lower <= self.upper && self.upper <= maximum
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateEvidence<'a> {
    /// Content identities, not device identifiers or provider-supplied names.
    pub model_sha256: &'a str,
    pub runtime_sha256: &'a str,
    pub assessment_sha256: &'a str,
    /// Common hardware/software, workload and metric semantics; excludes candidate identity.
    pub comparison_scope_sha256: &'a str,
    pub task: &'a str,
    pub language: &'a str,
    pub modality: &'a str,
    pub responsiveness: &'a str,
    pub numerical_representation: &'a str,
    pub runtime_compatible: bool,
    pub task_quality_qualified: bool,
    pub resource_bounds_verified: bool,
    pub required_host_bytes: u64,
    /// Zero means verified host-only execution. Never sum unrelated GPU capacities.
    pub required_accelerator_bytes: u64,
    /// Peak additional local storage, including temporary staging where applicable.
    pub additional_disk_bytes: u64,
    pub throughput_milli_tokens_per_second: Interval,
    /// Common task/language/modality-specific quality rubric, 0..=10_000.
    pub task_quality_basis_points: Interval,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Candidate<'a> {
    /// Native verified inventory fact, not a provider loaded-state hint.
    pub installed: bool,
    pub evidence: Option<CandidateEvidence<'a>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceEnvelope<'a> {
    pub comparison_scope_sha256: &'a str,
    pub responsiveness: &'a str,
    /// Current budgets after independent reserve calculation; None is unknown.
    pub host_bytes: Option<u64>,
    /// One verified execution target, not pooled heterogeneous GPUs.
    pub accelerator_bytes: Option<u64>,
    pub disk_bytes: Option<u64>,
    /// Explicit normalized additional-storage budget from the declared preferences.
    pub user_additional_storage_bytes: Option<u64>,
    /// A reviewed rubric-specific floor, not a universal model-quality threshold.
    pub minimum_quality_basis_points: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Assessment {
    Eligible,
    MissingEvidence,
    InvalidEvidence,
    ScopeMismatch,
    RequirementsMismatch,
    UnverifiedCompatibility,
    UnqualifiedQuality,
    UnverifiedResourceBounds,
    BelowQualityFloor,
    UnknownResources,
    ResourceLimit,
    StorageLimit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    OnlyEligible,
    InstalledReuse,
    PriorityDominance,
    NoEligibleEvidence,
    AmbiguousComparison,
    InvalidContext,
    CandidateLimit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Advice {
    /// Index into the supplied bounded candidate list. Not an activation token.
    pub selected: Option<usize>,
    pub reason: Reason,
    pub assessments: Vec<Assessment>,
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && value.bytes().any(|b| b != b'0')
}

fn representation(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn assess(
    candidate: &Candidate<'_>,
    needs: &Requirements,
    resources: &ResourceEnvelope<'_>,
) -> Assessment {
    use Assessment::*;
    let Some(e) = candidate.evidence.as_ref() else { return MissingEvidence; };
    if !digest(e.model_sha256) || !digest(e.runtime_sha256) || !digest(e.assessment_sha256)
        || !digest(e.comparison_scope_sha256) || !representation(e.numerical_representation)
        || e.required_host_bytes == 0 || (!candidate.installed && e.additional_disk_bytes == 0)
        || !e.throughput_milli_tokens_per_second.valid(1, u64::MAX)
        || !e.task_quality_basis_points.valid(0, 10_000)
    {
        return InvalidEvidence;
    }
    if e.comparison_scope_sha256 != resources.comparison_scope_sha256 {
        return ScopeMismatch;
    }
    if e.task != needs.task || e.language != needs.language || e.modality != needs.modality
        || e.responsiveness != needs.responsiveness
    {
        return RequirementsMismatch;
    }
    if !e.runtime_compatible { return UnverifiedCompatibility; }
    if !e.task_quality_qualified { return UnqualifiedQuality; }
    if !e.resource_bounds_verified { return UnverifiedResourceBounds; }
    if e.task_quality_basis_points.lower < resources.minimum_quality_basis_points {
        return BelowQualityFloor;
    }

    // Unknown is never infinite. Zero requirements do not need a corresponding
    // budget (for example, host-only execution and no new local storage).
    let fits = |needed: u64, budget: Option<u64>| {
        if needed == 0 { Some(true) } else { budget.map(|available| needed <= available) }
    };
    match (
        fits(e.required_host_bytes, resources.host_bytes),
        fits(e.required_accelerator_bytes, resources.accelerator_bytes),
    ) {
        (Some(false), _) | (_, Some(false)) => return ResourceLimit,
        (Some(true), Some(true)) => (),
        _ => return UnknownResources,
    }
    match (
        fits(e.additional_disk_bytes, resources.disk_bytes),
        fits(e.additional_disk_bytes, resources.user_additional_storage_bytes),
    ) {
        (Some(false), _) | (_, Some(false)) => return StorageLimit,
        (Some(true), Some(true)) => (),
        _ => return UnknownResources,
    }
    Eligible
}

/// Strict dominance on separated bounds. Balanced mode does not invent a
/// conversion between tokens/s and a task-quality score.
fn dominates(a: &CandidateEvidence<'_>, b: &CandidateEvidence<'_>, priority: &str) -> bool {
    let (a_speed, b_speed) = (a.throughput_milli_tokens_per_second, b.throughput_milli_tokens_per_second);
    let (a_quality, b_quality) = (a.task_quality_basis_points, b.task_quality_basis_points);
    match priority {
        "speed" => a_speed.lower > b_speed.upper,
        "quality" => a_quality.lower > b_quality.upper,
        "balanced" => a_speed.lower >= b_speed.upper && a_quality.lower >= b_quality.upper
            && (a_speed.lower > b_speed.upper || a_quality.lower > b_quality.upper),
        _ => false,
    }
}

/// Prefer verified installed candidates that meet the declared task and quality
/// floor. Otherwise select only a unique evidence-supported priority winner.
/// A recommendation is conditional on the supplied scope and transient budget;
/// it is neither a global optimum nor permission to run or download a model.
pub fn recommend(
    needs: &Requirements,
    resources: &ResourceEnvelope<'_>,
    candidates: &[Candidate<'_>],
) -> Advice {
    let abstain = |reason| Advice { selected: None, reason, assessments: Vec::new() };
    if candidates.len() > MAX_CANDIDATES { return abstain(Reason::CandidateLimit); }
    if Requirements::parse(needs.fields()).is_none()
        || !digest(resources.comparison_scope_sha256)
        || resources.responsiveness != needs.responsiveness
        || !(1..=10_000).contains(&resources.minimum_quality_basis_points)
    {
        return abstain(Reason::InvalidContext);
    }
    let assessments: Vec<_> = candidates.iter().map(|c| assess(c, needs, resources)).collect();
    let eligible: Vec<_> = assessments.iter().enumerate()
        .filter_map(|(i, a)| (*a == Assessment::Eligible).then_some(i)).collect();
    if eligible.is_empty() {
        return Advice { selected: None, reason: Reason::NoEligibleEvidence, assessments };
    }
    let installed: Vec<_> = eligible.iter().copied().filter(|i| candidates[*i].installed).collect();
    let reuse = !installed.is_empty() && installed.len() < eligible.len();
    let pool = if installed.is_empty() { &eligible } else { &installed };
    if pool.len() == 1 {
        return Advice {
            selected: Some(pool[0]),
            reason: if reuse { Reason::InstalledReuse } else { Reason::OnlyEligible },
            assessments,
        };
    }
    let winner = pool.iter().copied().find(|i| {
        let Some(a) = candidates[*i].evidence.as_ref() else { return false; };
        pool.iter().copied().all(|j| {
            j == *i || candidates[j].evidence.as_ref().is_some_and(|b| dominates(a, b, needs.priority))
        })
    });
    Advice {
        selected: winner,
        reason: if winner.is_some() { Reason::PriorityDominance } else { Reason::AmbiguousComparison },
        assessments,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MODEL: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const RUNTIME: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const ASSESSMENT: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
    const SCOPE: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
    const OTHER: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

    fn needs(priority: &str) -> Requirements {
        Requirements::parse(["coding", "nl", priority, "text", "30", "high"]).unwrap()
    }
    fn budget() -> ResourceEnvelope<'static> {
        ResourceEnvelope {
            comparison_scope_sha256: SCOPE, responsiveness: "high", host_bytes: Some(100),
            accelerator_bytes: Some(50), disk_bytes: Some(100), user_additional_storage_bytes: Some(80),
            minimum_quality_basis_points: 7000,
        }
    }
    fn evidence() -> CandidateEvidence<'static> {
        CandidateEvidence {
            model_sha256: MODEL, runtime_sha256: RUNTIME, assessment_sha256: ASSESSMENT,
            comparison_scope_sha256: SCOPE, task: "coding", language: "nl", modality: "text",
            responsiveness: "high", numerical_representation: "Q4_K_M",
            runtime_compatible: true, task_quality_qualified: true, resource_bounds_verified: true,
            required_host_bytes: 50, required_accelerator_bytes: 0, additional_disk_bytes: 10,
            throughput_milli_tokens_per_second: Interval { lower: 100, upper: 120 },
            task_quality_basis_points: Interval { lower: 8000, upper: 8100 },
        }
    }
    fn candidate(e: CandidateEvidence<'static>, installed: bool) -> Candidate<'static> {
        Candidate { installed, evidence: Some(e) }
    }

    #[test]
    fn hints_without_independent_evidence_never_recommend() {
        let advice = recommend(&needs("balanced"), &budget(), &[Candidate { installed: true, evidence: None }]);
        assert_eq!(advice.selected, None);
        assert_eq!(advice.reason, Reason::NoEligibleEvidence);
        assert_eq!(advice.assessments, vec![Assessment::MissingEvidence]);
    }

    #[test]
    fn rejects_scope_identity_requirements_and_unqualified_evidence() {
        let e = evidence();
        let candidates = [
            candidate(CandidateEvidence { model_sha256: "provider-name", ..e }, true),
            candidate(CandidateEvidence { comparison_scope_sha256: OTHER, ..e }, true),
            candidate(CandidateEvidence { language: "en", ..e }, true),
            candidate(CandidateEvidence { runtime_compatible: false, ..e }, true),
            candidate(CandidateEvidence { task_quality_qualified: false, ..e }, true),
            candidate(CandidateEvidence { resource_bounds_verified: false, ..e }, true),
            candidate(CandidateEvidence { task_quality_basis_points: Interval { lower: 6999, upper: 9000 }, ..e }, true),
            candidate(CandidateEvidence { throughput_milli_tokens_per_second: Interval { lower: 121, upper: 120 }, ..e }, true),
        ];
        let advice = recommend(&needs("speed"), &budget(), &candidates);
        assert_eq!(advice.selected, None);
        assert_eq!(advice.assessments, vec![
            Assessment::InvalidEvidence, Assessment::ScopeMismatch, Assessment::RequirementsMismatch,
            Assessment::UnverifiedCompatibility, Assessment::UnqualifiedQuality,
            Assessment::UnverifiedResourceBounds, Assessment::BelowQualityFloor, Assessment::InvalidEvidence,
        ]);
    }

    #[test]
    fn unknown_and_exceeded_budgets_are_distinct_and_no_gpu_pooling() {
        let e = evidence();
        let b = ResourceEnvelope { accelerator_bytes: None, disk_bytes: None, ..budget() };
        let cpu = candidate(CandidateEvidence { additional_disk_bytes: 0, ..e }, true);
        let gpu = candidate(CandidateEvidence { required_accelerator_bytes: 25, additional_disk_bytes: 0, ..e }, true);
        let download = candidate(e, false);
        let advice = recommend(&needs("speed"), &b, &[cpu, gpu, download]);
        assert_eq!(advice.selected, Some(0));
        assert_eq!(advice.assessments, vec![Assessment::Eligible, Assessment::UnknownResources, Assessment::UnknownResources]);
        let limited = [
            candidate(CandidateEvidence { required_accelerator_bytes: 51, ..e }, true),
            candidate(CandidateEvidence { required_host_bytes: 101, ..e }, true),
            candidate(CandidateEvidence { additional_disk_bytes: 81, ..e }, false),
            candidate(CandidateEvidence { additional_disk_bytes: 0, ..e }, false),
        ];
        assert_eq!(recommend(&needs("speed"), &budget(), &limited).assessments, vec![
            Assessment::ResourceLimit, Assessment::ResourceLimit, Assessment::StorageLimit, Assessment::InvalidEvidence,
        ]);
    }

    #[test]
    fn reuses_eligible_installed_model_without_claiming_global_optimum() {
        let e = evidence();
        let faster = CandidateEvidence {
            model_sha256: OTHER, throughput_milli_tokens_per_second: Interval { lower: 200, upper: 220 }, ..e
        };
        let advice = recommend(&needs("speed"), &budget(), &[candidate(e, true), candidate(faster, false)]);
        assert_eq!(advice.selected, Some(0));
        assert_eq!(advice.reason, Reason::InstalledReuse);
    }

    #[test]
    fn priority_requires_separated_comparable_bounds_and_balanced_abstains_on_tradeoff() {
        let a = evidence();
        let b = CandidateEvidence {
            model_sha256: OTHER,
            throughput_milli_tokens_per_second: Interval { lower: 200, upper: 220 },
            task_quality_basis_points: Interval { lower: 7500, upper: 7700 }, ..a
        };
        let pair = [candidate(a, true), candidate(b, true)];
        assert_eq!(recommend(&needs("speed"), &budget(), &pair).selected, Some(1));
        assert_eq!(recommend(&needs("quality"), &budget(), &pair).selected, Some(0));
        let balanced = recommend(&needs("balanced"), &budget(), &pair);
        assert_eq!(balanced.selected, None);
        assert_eq!(balanced.reason, Reason::AmbiguousComparison);
        let overlapping = CandidateEvidence {
            throughput_milli_tokens_per_second: Interval { lower: 110, upper: 130 }, ..b
        };
        assert_eq!(recommend(&needs("speed"), &budget(), &[candidate(a, true), candidate(overlapping, true)]).selected, None);
        let dominant = CandidateEvidence {
            task_quality_basis_points: Interval { lower: 8200, upper: 8300 }, ..b
        };
        assert_eq!(recommend(&needs("balanced"), &budget(), &[candidate(a, true), candidate(dominant, true)]).selected, Some(1));
    }

    #[test]
    fn invalid_context_and_candidate_limit_fail_closed() {
        let bad = ResourceEnvelope { responsiveness: "dedicated", ..budget() };
        assert_eq!(recommend(&needs("speed"), &bad, &[candidate(evidence(), true)]).reason, Reason::InvalidContext);
        let oversized = vec![Candidate { installed: false, evidence: None }; MAX_CANDIDATES + 1];
        assert_eq!(recommend(&needs("speed"), &budget(), &oversized).reason, Reason::CandidateLimit);
    }
}

pub mod explanation;
