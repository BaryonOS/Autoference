//! Read-only projection of the existing conservative advisor decision.
//! The caller must supply independently qualified native evidence. This
//! module never upgrades a hypothesis, evaluates a workload, or authorizes
//! downloading or running a model.
use super::{recommend,Advice,Assessment,Candidate,Interval,Reason,ResourceEnvelope};
use crate::requirements::Requirements;

/// Costs and bounds are conditional on the supplied validated comparison
/// scope, not predictions for other workloads or a general quality score.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct EligibleEvidence {
    pub installed:bool,
    pub required_host_bytes:u64,
    pub required_accelerator_bytes:u64,
    pub additional_disk_bytes:u64,
    pub throughput_milli_tokens_per_second:Interval,
    pub task_quality_basis_points:Interval,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct CandidateExplanation {
    /// Index into the supplied bounded candidate list.
    pub index:usize,
    pub assessment:Assessment,
    /// Never expose unqualified or out-of-scope numbers as recommendations.
    pub eligible_evidence:Option<EligibleEvidence>,
}

#[derive(Clone,Debug,Eq,PartialEq)]
pub struct ExplainedAdvice {
    pub selected:Option<usize>,
    pub reason:Reason,
    /// Includes all assessed alternatives, not only the selected model.
    /// Empty for a globally invalid context or oversized candidate list.
    pub candidates:Vec<CandidateExplanation>,
}

/// Compute and project in one operation; do not accept separately supplied
/// Advice from a renderer or a stale candidate list. Keep the decision and
/// uncertainty intervals unchanged; do not calculate a midpoint, combine
/// unrelated capacities, or invent a scalar for a speed/quality tradeoff.
pub fn recommend_explained(needs:&Requirements,resources:&ResourceEnvelope<'_>,
    candidates:&[Candidate<'_>])->ExplainedAdvice {
    let Advice{selected,reason,assessments}=recommend(needs,resources,candidates);
    let candidates=assessments.into_iter().zip(candidates.iter()).enumerate()
        .map(|(index,(assessment,candidate))|{
            let eligible_evidence=if assessment==Assessment::Eligible {
                candidate.evidence.map(|e|EligibleEvidence{
                    installed:candidate.installed,
                    required_host_bytes:e.required_host_bytes,
                    required_accelerator_bytes:e.required_accelerator_bytes,
                    additional_disk_bytes:e.additional_disk_bytes,
                    throughput_milli_tokens_per_second:e.throughput_milli_tokens_per_second,
                    task_quality_basis_points:e.task_quality_basis_points,
                })
            }else{None};
            CandidateExplanation{index,assessment,eligible_evidence}
        }).collect();
    ExplainedAdvice{selected,reason,candidates}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advisor::{CandidateEvidence,MAX_CANDIDATES};
    const MODEL:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const RUNTIME:&str="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const ASSESSMENT:&str="cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
    const SCOPE:&str="dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
    const OTHER:&str="eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
    fn needs()->Requirements {
        Requirements::parse(["coding","nl","balanced","text","30","high"]).unwrap()
    }
    fn budget()->ResourceEnvelope<'static>{
        ResourceEnvelope{comparison_scope_sha256:SCOPE,responsiveness:"high",host_bytes:Some(100),
            accelerator_bytes:None,disk_bytes:Some(100),user_additional_storage_bytes:Some(80),
            minimum_quality_basis_points:7000}
    }
    fn evidence()->CandidateEvidence<'static>{
        CandidateEvidence{model_sha256:MODEL,runtime_sha256:RUNTIME,assessment_sha256:ASSESSMENT,
            comparison_scope_sha256:SCOPE,task:"coding",language:"nl",modality:"text",
            responsiveness:"high",numerical_representation:"Q4_K_M",runtime_compatible:true,
            task_quality_qualified:true,resource_bounds_verified:true,required_host_bytes:50,
            required_accelerator_bytes:0,additional_disk_bytes:10,
            throughput_milli_tokens_per_second:Interval{lower:100,upper:120},
            task_quality_basis_points:Interval{lower:8000,upper:8100}}
    }
    fn candidate(e:CandidateEvidence<'static>,installed:bool)->Candidate<'static>{
        Candidate{installed,evidence:Some(e)}
    }

    #[test]
    fn alternatives_preserve_qualified_bounds_and_installed_reuse_reason(){
        let a=evidence();
        let b=CandidateEvidence{model_sha256:OTHER,required_host_bytes:70,
            throughput_milli_tokens_per_second:Interval{lower:200,upper:220},..a};
        let candidates=[candidate(a,true),candidate(b,false)];
        let explained=recommend_explained(&needs(),&budget(),&candidates);
        assert_eq!(explained.selected,Some(0));assert_eq!(explained.reason,Reason::InstalledReuse);
        assert_eq!(explained.candidates.len(),2);
        let alt=explained.candidates[1];assert_eq!(alt.index,1);
        assert_eq!(alt.assessment,Assessment::Eligible);
        let e=alt.eligible_evidence.unwrap();assert!(!e.installed);
        assert_eq!(e.required_host_bytes,70);assert_eq!(e.additional_disk_bytes,10);
        assert_eq!(e.throughput_milli_tokens_per_second,b.throughput_milli_tokens_per_second);
        assert_eq!(e.task_quality_basis_points,b.task_quality_basis_points);
    }
    #[test]
    fn abstention_keeps_comparable_alternatives_but_never_unqualified_numbers(){
        let a=evidence();let b=CandidateEvidence{model_sha256:OTHER,
            throughput_milli_tokens_per_second:Interval{lower:110,upper:130},..a};
        let candidates=[candidate(a,true),candidate(b,true),
            candidate(CandidateEvidence{resource_bounds_verified:false,..a},true),
            candidate(CandidateEvidence{required_accelerator_bytes:1,..a},true),
            Candidate{installed:true,evidence:None}];
        let explained=recommend_explained(&needs(),&budget(),&candidates);
        assert_eq!(explained.selected,None);assert_eq!(explained.reason,Reason::AmbiguousComparison);
        assert_eq!(explained.candidates.iter().map(|c|c.assessment).collect::<Vec<_>>(),
            vec![Assessment::Eligible,Assessment::Eligible,Assessment::UnverifiedResourceBounds,
                Assessment::UnknownResources,Assessment::MissingEvidence]);
        assert!(explained.candidates[..2].iter().all(|c|c.eligible_evidence.is_some()));
        assert!(explained.candidates[2..].iter().all(|c|c.eligible_evidence.is_none()));
    }
    #[test]
    fn invalid_context_and_candidate_limit_do_not_expose_metrics(){
        let a=candidate(evidence(),true);
        let invalid=ResourceEnvelope{responsiveness:"dedicated",..budget()};
        let result=recommend_explained(&needs(),&invalid,&[a]);
        assert_eq!(result.reason,Reason::InvalidContext);assert!(result.candidates.is_empty());
        let oversized=vec![a;MAX_CANDIDATES+1];
        let result=recommend_explained(&needs(),&budget(),&oversized);
        assert_eq!(result.reason,Reason::CandidateLimit);assert!(result.candidates.is_empty());
        assert!(result.selected.is_none());
    }
}
