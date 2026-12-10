//! Descriptive projection of one native advisor evaluation, not an IPC or authority.
use autoference_core::{advisor::{self, Assessment, Candidate, Reason, ResourceEnvelope}, requirements::Requirements};
use serde_json::{json, Value};

fn reason(r: Reason) -> &'static str {
    match r {
        Reason::OnlyEligible => "only_eligible",
        Reason::InstalledReuse => "installed_reuse",
        Reason::PriorityDominance => "priority_dominance",
        Reason::NoEligibleEvidence => "no_eligible_evidence",
        Reason::AmbiguousComparison => "ambiguous_comparison",
        Reason::InvalidContext => "invalid_context",
        Reason::CandidateLimit => "candidate_limit",
    }
}
fn assessment(a: Assessment) -> &'static str {
    match a {
        Assessment::Eligible => "eligible",
        Assessment::MissingEvidence => "missing_evidence",
        Assessment::InvalidEvidence => "invalid_evidence",
        Assessment::ScopeMismatch => "scope_mismatch",
        Assessment::RequirementsMismatch => "requirements_mismatch",
        Assessment::UnverifiedCompatibility => "unverified_compatibility",
        Assessment::UnqualifiedQuality => "unqualified_quality",
        Assessment::UnverifiedResourceBounds => "unverified_resource_bounds",
        Assessment::BelowQualityFloor => "below_quality_floor",
        Assessment::UnknownResources => "unknown_resources",
        Assessment::ResourceLimit => "resource_limit",
        Assessment::StorageLimit => "storage_limit",
    }
}

/// Caller must independently supply verified native evidence and retain the same
/// candidate-list binding. This is not a proof of qualification or a model ID.
/// Preserve exact integer bounds as strings rather than lossy JS numbers.
pub fn advice_view(needs: &Requirements, resources: &ResourceEnvelope<'_>, candidates: &[Candidate<'_>]) -> Value {
    let advice = advisor::explanation::recommend_explained(needs, resources, candidates);
    let mut rows = Vec::with_capacity(advice.candidates.len());
    for row in advice.candidates {
        let evidence = match row.eligible_evidence {
            None => Value::Null,
            Some(e) => {
                let Some(source) = candidates.get(row.index).and_then(|c| c.evidence) else {
                    return json!({"state": "unavailable"});
                };
                json!({
                    "installed": e.installed,
                    "host_bytes": e.required_host_bytes.to_string(),
                    "accelerator_bytes": e.required_accelerator_bytes.to_string(),
                    "additional_disk_bytes": e.additional_disk_bytes.to_string(),
                    "throughput_milli": [e.throughput_milli_tokens_per_second.lower.to_string(), e.throughput_milli_tokens_per_second.upper.to_string()],
                    "quality_bp": [e.task_quality_basis_points.lower.to_string(), e.task_quality_basis_points.upper.to_string()],
                    "model_sha256": source.model_sha256,
                    "runtime_sha256": source.runtime_sha256,
                    "assessment_sha256": source.assessment_sha256,
                    "comparison_scope_sha256": source.comparison_scope_sha256,
                })
            }
        };
        rows.push(json!({"index": row.index, "assessment": assessment(row.assessment), "evidence": evidence}));
    }
    json!({"state": "observed", "reason": reason(advice.reason), "selected": advice.selected, "candidates": rows})
}

#[cfg(test)]
mod tests {
    use super::*;
    use advisor::{CandidateEvidence, Interval};
    const MODEL: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const RUNTIME: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const ASSESS: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
    const SCOPE: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
    fn needs() -> Requirements { Requirements::parse(["coding","nl","balanced","text","30","high"]).unwrap() }
    fn budget() -> ResourceEnvelope<'static> {
        ResourceEnvelope { comparison_scope_sha256:SCOPE, responsiveness:"high",host_bytes:Some(u64::MAX),
            accelerator_bytes:None,disk_bytes:Some(100),user_additional_storage_bytes:Some(80),minimum_quality_basis_points:7000 }
    }
    fn evidence() -> CandidateEvidence<'static> {
        CandidateEvidence { model_sha256:MODEL,runtime_sha256:RUNTIME,assessment_sha256:ASSESS,
            comparison_scope_sha256:SCOPE,task:"coding",language:"nl",modality:"text",responsiveness:"high",
            numerical_representation:"Q4_K_M",runtime_compatible:true,task_quality_qualified:true,resource_bounds_verified:true,
            required_host_bytes:9007199254740993,required_accelerator_bytes:0,additional_disk_bytes:10,
            throughput_milli_tokens_per_second:Interval{lower:12001,upper:14500},task_quality_basis_points:Interval{lower:8000,upper:8100} }
    }
    #[test]
    fn exact_native_decision_and_eligible_provenance_preserved() {
        let e = evidence();
        let data = advice_view(&needs(),&budget(),&[
            Candidate{installed:true,evidence:Some(e)},
            Candidate{installed:false,evidence:Some(e)},
            Candidate{installed:true,evidence:Some(CandidateEvidence{task_quality_qualified:false,..e})},
        ]);
        assert_eq!(data["selected"],0);
        assert_eq!(data["reason"],"installed_reuse");
        assert_eq!(data["candidates"][0]["evidence"]["host_bytes"],"9007199254740993");
        assert_eq!(data["candidates"][0]["evidence"]["throughput_milli"],json!(["12001","14500"]));
        assert_eq!(data["candidates"][1]["evidence"]["assessment_sha256"],ASSESS);
        assert_eq!(data["candidates"][2]["assessment"],"unqualified_quality");
        assert!(data["candidates"][2]["evidence"].is_null());
        assert_eq!(data.as_object().unwrap().len(),4);
    }
    #[test]
    fn native_abstention_exposes_no_unqualified_metrics_or_selection() {
        let data = advice_view(&needs(),&budget(),&[Candidate{installed:true,evidence:None}]);
        assert_eq!(data["reason"],"no_eligible_evidence");
        assert!(data["selected"].is_null());
        assert_eq!(data["candidates"],json!([{"index":0,"assessment":"missing_evidence","evidence":null}]));
        let invalid = ResourceEnvelope{responsiveness:"dedicated",..budget()};
        let data = advice_view(&needs(),&invalid,&[Candidate{installed:true,evidence:Some(evidence())}]);
        assert_eq!(data["reason"],"invalid_context");
        assert_eq!(data["candidates"],json!([]));
        assert!(data["selected"].is_null());
    }
}
