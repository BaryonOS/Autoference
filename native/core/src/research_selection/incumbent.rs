//! O07.2 prospective reference contract for the existing local profile store.
//! Structural declarations are NOT qualification or actual comparison identity.
//! No database, persistent key, execution, activation or wire/export authority.
use super::{Interval, ObjectiveScope};
use crate::workload::{identity, Metric, ValidatedScenario};
use serde_json::Value;
use std::collections::BTreeSet;

pub type Reference = [u8;32];
const MAX_HISTORY: usize = 4096;

/// Local software-only comparison declaration. The W-owned scenario content
/// address is not a canonical compatibility key; the other references must
/// ultimately be resolved/revalidated by the shared scientific store.
#[derive(Clone, Debug, PartialEq)]
pub struct DeclaredScope {
    scenario: String,
    phase: usize,
    objective: ObjectiveScope,
    comparison_reference: Reference,
    qualification_reference: Reference,
    policy_reference: Option<Reference>,
    inference_identity: Option<String>,
}

impl DeclaredScope {
    pub fn new(
        scenario: &ValidatedScenario,
        phase: usize,
        objective: ObjectiveScope,
        metrics: &[Metric],
        comparison_reference: Reference,
        qualification_reference: Reference,
        policy_reference: Option<Reference>,
        inference_manifest: Option<&Value>,
    ) -> Option<Self> {
        if !objective.valid() || objective.metrics.len()!=metrics.len()
            || comparison_reference==[0;32] || qualification_reference==[0;32]
            || policy_reference==Some([0;32])
        {return None;}
        let content=identity::scenario_content(scenario)?;
        let phase_content=content["phases"].as_array()?.get(phase)?;
        if phase_content["domain"].as_str()!=Some(objective.domain.as_str())
            || phase_content["workload"].as_str()!=Some(objective.workload.as_str())
        {return None;}
        for (metric,declared) in metrics.iter().zip(&objective.metrics) {
            let reference=identity::phase_metric(scenario,phase,*metric)?;
            if reference.metric!=declared.name || reference.unit!=declared.unit {
                return None;
            }
        }
        let inference_identity=match (content["inference_extension_required"].as_bool()?,inference_manifest) {
            (false,None)=>None,
            (true,Some(meta)) if !meta["measurement_identity"].is_null()=>
                Some(autoference_contracts::identity_consistent(meta)?["signature"].as_str()?.to_owned()),
            _=>return None,
        };
        Some(Self {scenario:identity::scenario_content_reference(scenario)?,
            phase,objective,comparison_reference,qualification_reference,
            policy_reference,inference_identity})
    }
}

/// A declaration to exercise the decision contract, never a proof that a
/// source has passed independent qualification. The production integration
/// must reconstruct this from verified original evidence and its comparator,
/// not accept a submitted status or renderer/hosted flag.
#[derive(Clone, Debug, PartialEq)]
pub enum DeclaredOutcome {
    Qualified { reference: Reference, observed: Vec<Interval> },
    Screened,
    Negative,
    Aborted,
    Invalid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeclaredRecord {
    pub scope: DeclaredScope,
    pub evidence: Reference,
    pub configuration: Reference,
    pub outcome: DeclaredOutcome,
}

impl DeclaredRecord {
    fn valid(&self,scope:&DeclaredScope)->bool {
        &self.scope==scope && self.evidence!=[0;32] && self.configuration!=[0;32]
            && match &self.outcome {
                DeclaredOutcome::Qualified{reference,observed}=>
                    *reference!=[0;32] && scope.objective.assess(observed).is_some(),
                _=>true,
            }
    }
    fn dominates(&self, older: &Self) -> Option<bool> {
        let objective = &self.scope.objective;
        objective.assess(self.qualified()?)?.dominates(&objective.assess(older.qualified()?)?)
    }
    fn qualified(&self)->Option<&[Interval]> {
        match &self.outcome {
            DeclaredOutcome::Qualified{observed,..}=>Some(observed),
            _=>None,
        }
    }
}

/// Read from one future authoritative transaction. Prior promotions are in
/// reverse promotion order, excluding current. A real store must requalify
/// original evidence and independently verify this history; absence is not
/// proof of unexplored cells. An empty current pointer requires all listed
/// prior promotions to be invalidated.
pub struct Snapshot<'a> {
    pub revision: u64,
    pub current: Option<&'a DeclaredRecord>,
    pub prior_promotions: &'a [DeclaredRecord],
    pub recorded: &'a [Reference],
    pub invalidated: &'a [Reference],
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Refusal {
    Scope,
    Stale,
    History,
    InvalidRecord,
    Duplicate,
    RevisionLimit,
}

/// CAS proposal only. The existing store must atomically recheck scope,
/// revision and current pointer, revalidate evidence, append the original
/// record/invalidation, update pointer/history or roll back the entire change.
/// Never apply this to OS settings or treat it as an activation grant.
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct Transition {
    pub expected_revision: u64,
    pub next_revision: u64,
    pub previous: Option<Reference>,
    pub next: Option<Reference>,
    pub append_evidence: Reference,
    pub invalidate: Option<Reference>,
}

fn history_valid(scope:&DeclaredScope,s:&Snapshot<'_>)->bool {
    if [s.recorded.len(),s.invalidated.len(),s.prior_promotions.len()]
        .iter().any(|n|*n>MAX_HISTORY) {return false;}
    let recorded:BTreeSet<_>=s.recorded.iter().copied().collect();
    let invalidated:BTreeSet<_>=s.invalidated.iter().copied().collect();
    if recorded.len()!=s.recorded.len()||invalidated.len()!=s.invalidated.len()
        ||recorded.contains(&[0;32])||!invalidated.is_subset(&recorded)
    {return false;}
    let mut promoted=BTreeSet::new();
    if let Some(current)=s.current {
        if !current.valid(scope)||current.qualified().is_none()
            ||!recorded.contains(&current.evidence)||invalidated.contains(&current.evidence)
        {return false;}
        promoted.insert(current.evidence);
    }
    let mut newer = s.current;
    for old in s.prior_promotions {
        if !old.valid(scope)||old.qualified().is_none()||!recorded.contains(&old.evidence)
            ||!promoted.insert(old.evidence)
        {return false;}
        if !invalidated.contains(&old.evidence) {
            if newer.and_then(|record| record.dominates(old)) != Some(true) {
                return false;
            }
            newer = Some(old);
        }
    }
    true
}

fn start(scope:&DeclaredScope,s:&Snapshot<'_>,expected:u64,evidence:Reference)
    ->Result<Transition,Refusal> {
    if s.revision!=expected {return Err(Refusal::Stale);}
    // Every transition appends evidence, including invalidation events.
    if s.recorded.len() >= MAX_HISTORY || !history_valid(scope,s) {return Err(Refusal::History);}
    if evidence==[0;32] {return Err(Refusal::InvalidRecord);}
    if s.recorded.contains(&evidence) {return Err(Refusal::Duplicate);}
    let previous=s.current.map(|r|r.evidence);
    Ok(Transition{expected_revision:expected,
        next_revision:expected.checked_add(1).ok_or(Refusal::RevisionLimit)?,
        previous,next:previous,append_evidence:evidence,invalidate:None})
}

/// Keep failed, invalid, aborted and screened observations as records without
/// replacing the incumbent. A qualified declaration proposes replacement only
/// if conservative observed ranges dominate in the exact declared scope.
/// These intervals are descriptive, not confidence or causality claims.
pub fn propose_record(scope:&DeclaredScope,s:&Snapshot<'_>,expected:u64,
    candidate:&DeclaredRecord)->Result<Transition,Refusal> {
    if &candidate.scope!=scope {return Err(Refusal::Scope);}
    let mut plan=start(scope,s,expected,candidate.evidence)?;
    if !candidate.valid(scope) {return Err(Refusal::InvalidRecord);}
    if candidate.qualified().is_some() {
        let promote=match s.current {
            None=>true,
            Some(old)=>candidate.dominates(old).ok_or(Refusal::InvalidRecord)?,
        };
        if promote {plan.next=Some(candidate.evidence);}
    }
    Ok(plan)
}

/// Preserve invalidated evidence. Only a previously promoted, same-scope,
/// non-invalidated entry may be proposed as rollback; otherwise abstain.
/// Its current source eligibility is an external revalidation obligation.
pub fn propose_invalidation(scope:&DeclaredScope,s:&Snapshot<'_>,expected:u64,
    event:Reference,target:Reference)->Result<Transition,Refusal> {
    let mut plan=start(scope,s,expected,event)?;
    if !s.recorded.contains(&target)||s.invalidated.contains(&target) {
        return Err(Refusal::InvalidRecord);
    }
    plan.invalidate=Some(target);
    if plan.previous==Some(target) {
        plan.next=s.prior_promotions.iter()
            .find(|r|r.evidence!=target&&!s.invalidated.contains(&r.evidence))
            .map(|r|r.evidence);
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research_selection::{Direction,Metric as ObjectiveMetric};
    use crate::workload::{Arrival,DeclaredEnvironment,Envelope,Locality,Phase,
        Scenario,ScenarioFamily,Workload,SCENARIO_VERSION};

    fn scenario(workload:Workload)->ValidatedScenario {
        Scenario{version:SCENARIO_VERSION,
            family:if workload==Workload::InferenceV6{ScenarioFamily::Inference}else{ScenarioFamily::Component},
            seed:1,replicate:0,environment:DeclaredEnvironment::SoftwareFixture,
            warmup_ms:1,cooldown_ms:1,phases:vec![Phase{workload,
                generator_version:workload.definition().generator_version,depends_on:vec![],
                start_ms:0,duration_ms:10,max_units:4,workers:1,working_set_bytes:0,
                locality:Locality::None,arrival:Arrival::FixedWork}],
            envelope:Envelope{max_elapsed_ms:100,max_workers:1,max_working_set_bytes:64,max_work_units:10}}
            .validate().unwrap()
    }
    fn objective(s:&ValidatedScenario,metric:Metric,direction:Direction)->ObjectiveScope {
        let content=identity::scenario_content(s).unwrap();
        let m=identity::phase_metric(s,0,metric).unwrap();
        ObjectiveScope{domain:content["phases"][0]["domain"].as_str().unwrap().into(),
            workload:m.workload.into(),protocol:"fixture-v1".into(),objective:"declared-v1".into(),
            metrics:vec![ObjectiveMetric{name:m.metric.into(),unit:m.unit.into(),direction,limit:None}]}
    }
    fn scope(direction:Direction)->DeclaredScope {
        let s=scenario(Workload::CpuInteger);
        DeclaredScope::new(&s,0,objective(&s,Metric::ElapsedNs,direction),
            &[Metric::ElapsedNs],[1;32],[2;32],None,None).unwrap()
    }
    fn record(scope:&DeclaredScope,id:u8,lo:f64,hi:f64)->DeclaredRecord {
        DeclaredRecord{scope:scope.clone(),evidence:[id;32],configuration:[id;32],
            outcome:DeclaredOutcome::Qualified{reference:[99;32],
                observed:vec![Interval{lower:lo,estimate:(lo+hi)/2.0,upper:hi}]}}
    }
    fn empty()->Snapshot<'static> {
        Snapshot{revision:0,current:None,prior_promotions:&[],recorded:&[],invalidated:&[]}
    }

    #[test]
    fn exact_scope_reuses_registry_and_refuses_model_less_inference() {
        let s=scenario(Workload::CpuInteger);
        let o=objective(&s,Metric::ElapsedNs,Direction::Minimize);
        assert!(DeclaredScope::new(&s,0,o.clone(),&[Metric::ElapsedNs],
            [1;32],[2;32],None,None).is_some());
        assert!(DeclaredScope::new(&s,0,o.clone(),&[Metric::CorrectWork],
            [1;32],[2;32],None,None).is_none());
        assert!(DeclaredScope::new(&s,0,o,&[Metric::ElapsedNs],
            [1;32],[2;32],None,Some(&serde_json::json!({}))).is_none());
        let ai=scenario(Workload::InferenceV6);
        let o=objective(&ai,Metric::DecodeTokensPerSecond,Direction::Maximize);
        assert!(DeclaredScope::new(&ai,0,o,&[Metric::DecodeTokensPerSecond],
            [1;32],[2;32],None,None).is_none());
    }

    #[test]
    fn qualified_range_improvement_and_negative_evidence_are_distinct() {
        let scope=scope(Direction::Maximize);
        let old=record(&scope,3,10.0,12.0);
        let p=propose_record(&scope,&empty(),0,&old).unwrap();
        assert_eq!(p.next,Some([3;32]));
        let recorded=[[3;32]];
        let snap=Snapshot{revision:1,current:Some(&old),prior_promotions:&[],
            recorded:&recorded,invalidated:&[]};
        let worse=record(&scope,4,8.0,9.0);
        assert_eq!(propose_record(&scope,&snap,1,&worse).unwrap().next,Some([3;32]));
        let overlap=record(&scope,5,11.0,14.0);
        assert_eq!(propose_record(&scope,&snap,1,&overlap).unwrap().next,Some([3;32]));
        let better=record(&scope,6,13.0,15.0);
        assert_eq!(propose_record(&scope,&snap,1,&better).unwrap().next,Some([6;32]));
        for outcome in [DeclaredOutcome::Negative,DeclaredOutcome::Aborted,
            DeclaredOutcome::Invalid,DeclaredOutcome::Screened] {
            let mut r=record(&scope,7,100.0,200.0);
            r.outcome=outcome;
            let p=propose_record(&scope,&snap,1,&r).unwrap();
            assert_eq!(p.append_evidence,[7;32]);assert_eq!(p.next,Some([3;32]));
        }
        assert_eq!(propose_record(&scope,&snap,1,&old),Err(Refusal::Duplicate));
    }

    #[test]
    fn stale_writer_cross_scope_and_wrong_units_cannot_promote() {
        let s=scope(Direction::Minimize);
        let old=record(&s,3,10.0,12.0);
        let recorded=[[3;32]];
        let snap=Snapshot{revision:1,current:Some(&old),prior_promotions:&[],
            recorded:&recorded,invalidated:&[]};
        let better=record(&s,4,4.0,8.0);
        assert_eq!(propose_record(&s,&snap,0,&better),Err(Refusal::Stale));
        assert_eq!(propose_record(&s,&snap,1,&better).unwrap().next,Some([4;32]));
        let mut other=s.clone();
        other.policy_reference=Some([8;32]);
        assert_eq!(propose_record(&s,&snap,1,&record(&other,5,1.0,2.0)),Err(Refusal::Scope));
        let other=scope(Direction::Maximize);
        assert_eq!(propose_record(&s,&snap,1,&record(&other,5,100.0,200.0)),Err(Refusal::Scope));
    }

    #[test]
    fn missing_current_with_valid_promotion_history_refuses_replacement() {
        let scope = scope(Direction::Maximize);
        let history = [record(&scope, 3, 10.0, 11.0)];
        let recorded = [[3; 32]];
        let snapshot = Snapshot {
            revision: 1,
            current: None,
            prior_promotions: &history,
            recorded: &recorded,
            invalidated: &[],
        };
        let weaker = record(&scope, 4, 1.0, 2.0);
        assert_eq!(
            propose_record(&scope, &snapshot, 1, &weaker),
            Err(Refusal::History)
        );

        let invalidated = Snapshot {
            revision: 2,
            invalidated: &recorded,
            ..snapshot
        };
        let proposal = propose_record(&scope, &invalidated, 2, &weaker).unwrap();
        assert_eq!(proposal.previous, None);
        assert_eq!(proposal.next, Some([4; 32]));
    }

    #[test]
    fn rollback_requires_strictly_ordered_live_promotions() {
        let s = scope(Direction::Minimize);
        let current = record(&s, 5, 1.0, 2.0);
        let recorded = [[3; 32], [4; 32], [5; 32]];
        let history = [record(&s, 3, 8.0, 9.0), record(&s, 4, 4.0, 5.0)];
        let snap = Snapshot { revision: 3, current: Some(&current),
            prior_promotions: &history, recorded: &recorded, invalidated: &[] };
        assert_eq!(propose_invalidation(&s, &snap, 3, [9; 32], current.evidence), Err(Refusal::History));
        let overlap = record(&s, 5, 3.0, 4.5);
        let inconsistent = Snapshot { current: Some(&overlap), invalidated: &recorded[..1], ..snap };
        assert_eq!(propose_record(&s, &inconsistent, 3, &record(&s, 6, 1.0, 2.0)), Err(Refusal::History));
        let repaired = Snapshot { current: Some(&current), ..inconsistent };
        assert_eq!(propose_invalidation(&s, &repaired, 3, [9; 32], current.evidence).unwrap().next,
                   Some(history[1].evidence));
    }

    #[test]
    fn an_append_must_fit_the_next_snapshot() {
        let s = scope(Direction::Maximize);
        let ids: Vec<_> = (1..=MAX_HISTORY as u64).map(|id| {
            let mut key = [0; 32];
            key[..8].copy_from_slice(&id.to_le_bytes());
            key
        }).collect();
        let candidate = record(&s, 3, 1.0, 2.0);
        let full = Snapshot { recorded: &ids, ..empty() };
        let room = Snapshot { recorded: &ids[..MAX_HISTORY - 1], ..full };
        assert!(propose_record(&s, &room, 0, &candidate).is_ok());
        assert_eq!(propose_record(&s, &full, 0, &candidate), Err(Refusal::History));
        assert_eq!(propose_invalidation(&s, &full, 0, [9; 32], ids[0]), Err(Refusal::History));
    }

    #[test]
    fn invalidation_restores_only_previous_promotions_or_abstains() {
        let s=scope(Direction::Maximize);
        let old=record(&s,3,10.0,11.0);
        let mid=record(&s,4,12.0,13.0);
        let current=record(&s,5,14.0,15.0);
        let history=[mid,old];
        let recorded=[[3;32],[4;32],[5;32]];
        let invalidated=[[4;32]];
        let snap=Snapshot{revision:7,current:Some(&current),prior_promotions:&history,
            recorded:&recorded,invalidated:&invalidated};
        let p=propose_invalidation(&s,&snap,7,[9;32],[5;32]).unwrap();
        assert_eq!(p.invalidate,Some([5;32]));assert_eq!(p.next,Some([3;32]));
        let invalidated=[[3;32],[4;32]];
        let snap=Snapshot{invalidated:&invalidated,..snap};
        assert_eq!(propose_invalidation(&s,&snap,7,[9;32],[5;32]).unwrap().next,None);
        assert_eq!(propose_invalidation(&s,&snap,6,[9;32],[5;32]),Err(Refusal::Stale));
    }
}
