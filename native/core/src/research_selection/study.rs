//! O07.3: project the existing W factorial design onto O's bounded active
//! settings. Preserve blocked order, confounders and explicit repetitions.
//! No actuation, evidence admission, causal inference or persistent identity.
use super::{Domain, Setting, Settings};
use crate::workload::study::{Cost, Factor, StudyPlan, Trial};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct FactorBinding {
    /// Reviewed by the owning native adapter; the generic selector cannot
    /// infer whether a parameter really implements this component hypothesis.
    pub factor: Factor,
    pub parameter: String,
    pub reference: Setting,
    pub candidate: Setting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Binding,
    Projection,
    Confounder,
    History,
    PartialGroup,
    CostOverflow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedAttempt {
    /// A structural attempt identity within this exact frozen plan. Block and
    /// replicate distinguish deliberate repetitions of the same active cell.
    pub trial: Trial,
    pub settings: Settings,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedStudy {
    plan: StudyPlan,
    attempts: Vec<PreparedAttempt>,
}

impl PreparedStudy {
    /// Use the W-owned validated applicability/design planner unchanged.
    /// Require every factor to remain independently active at both levels and
    /// every non-factor effective setting to stay fixed across all cells.
    /// Conditional activation that changes a non-factor is a confounder,
    /// not an excuse to drop cells and keep only favorable combinations.
    pub fn new(
        plan: StudyPlan,
        domain: &Domain,
        base: &Settings,
        bindings: &[FactorBinding],
    ) -> Result<Self, Refusal> {
        let request = plan.request();
        if bindings.len() != request.factors.len() {
            return Err(Refusal::Binding);
        }
        let reference = domain.project(base).ok_or(Refusal::Projection)?;
        let mut names = BTreeSet::new();
        for (binding, factor) in bindings.iter().zip(&request.factors) {
            if binding.factor != *factor
                || !names.insert(binding.parameter.as_str())
                || binding.reference == binding.candidate
                || reference.get(&binding.parameter) != Some(&binding.reference)
            {
                return Err(Refusal::Binding);
            }
        }
        let fixed: Settings = reference.iter()
            .filter(|(name,_)| !names.contains(name.as_str()))
            .map(|(name,value)| (name.clone(),value.clone())).collect();
        let mut cells = Vec::new();
        let mut unique = BTreeSet::new();
        for mask in 0..(1_u8 << bindings.len()) {
            let mut raw = base.clone();
            for (i,binding) in bindings.iter().enumerate() {
                let value = if mask & (1_u8<<i) == 0 { &binding.reference } else { &binding.candidate };
                raw.insert(binding.parameter.clone(),value.clone());
            }
            let effective = domain.project(&raw).ok_or(Refusal::Projection)?;
            for (i,binding) in bindings.iter().enumerate() {
                let value = if mask & (1_u8<<i) == 0 { &binding.reference } else { &binding.candidate };
                if effective.get(&binding.parameter) != Some(value) {
                    return Err(Refusal::Confounder);
                }
            }
            let other: Settings = effective.iter()
                .filter(|(name,_)| !names.contains(name.as_str()))
                .map(|(name,value)| (name.clone(),value.clone())).collect();
            if other != fixed || !unique.insert(effective.clone()) {
                return Err(Refusal::Confounder);
            }
            cells.push(effective);
        }
        let attempts = plan.trials().iter().map(|trial| {
            Ok(PreparedAttempt {
                trial:*trial,
                settings:cells.get(usize::from(trial.cell_mask)).ok_or(Refusal::Projection)?.clone(),
            })
        }).collect::<Result<Vec<_>,Refusal>>()?;
        Ok(Self {plan,attempts})
    }

    pub fn plan(&self) -> &StudyPlan { &self.plan }
    pub fn attempts(&self) -> &[PreparedAttempt] { &self.attempts }

    fn validate_history(&self, history: History<'_>) -> Result<usize,Refusal> {
        if history.plan != &self.plan || history.rows.len()>self.attempts.len() {
            return Err(Refusal::History);
        }
        // Preserve the frozen randomized order; a duplicate, reordered,
        // incompatible or unregistered attempt cannot be called unexplored.
        if history.rows.iter().zip(&self.attempts)
            .any(|(record,expected)| &record.attempt != expected) {
            return Err(Refusal::History);
        }
        Ok(history.rows.len())
    }

    /// Count attempted cells separately from planned repeats and outcome
    /// categories. These are software history summaries, not causal evidence.
    pub fn coverage(&self, history: History<'_>) -> Result<Coverage,Refusal> {
        self.validate_history(history)?;
        let mut cells = BTreeSet::new();
        let mut result = Coverage::default();
        for record in history.rows {
            cells.insert(record.attempt.trial.cell_mask);
            result.attempts += 1;
            match record.outcome {
                Outcome::Recorded => result.recorded += 1,
                Outcome::Negative => result.negative += 1,
                Outcome::Aborted => result.aborted += 1,
                Outcome::Invalid => result.invalid += 1,
            }
        }
        result.attempted_cells = cells.len();
        Ok(result)
    }

    /// Select only the next *complete* predeclared block/repeat group in
    /// frozen order, and only if both declared cost caps fit. Do not
    /// optimize individual cells, automatically retry negative/aborted
    /// outcomes or resume partial groups without a separate reviewed study.
    /// Actual consumed resources and supervisor limits remain external.
    pub fn next_group(
        &self, history: History<'_>, remaining: Cost,
    ) -> Result<Option<NextGroup<'_>>,Refusal> {
        let start = self.validate_history(history)?;
        let group_size = 1_usize << self.plan.request().factors.len();
        if start % group_size != 0 { return Err(Refusal::PartialGroup); }
        if start == self.attempts.len() { return Ok(None); }
        let attempts = self.attempts.get(start..start+group_size).ok_or(Refusal::History)?;
        let cap = self.plan.request().per_attempt_cap;
        let n = group_size as u64;
        let cost = Cost {
            elapsed_ms:cap.elapsed_ms.checked_mul(n).ok_or(Refusal::CostOverflow)?,
            work_units:cap.work_units.checked_mul(n).ok_or(Refusal::CostOverflow)?,
        };
        if cost.elapsed_ms > remaining.elapsed_ms || cost.work_units > remaining.work_units {
            return Ok(None);
        }
        Ok(Some(NextGroup {attempts,declared_cost:cost}))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Recorded,
    Negative,
    Aborted,
    Invalid,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttemptRecord {
    pub attempt: PreparedAttempt,
    pub outcome: Outcome,
}

/// Caller supplies complete local history for the declared plan, not selected
/// winners. Canonical cross-domain provenance/qualification are separate gates.
#[derive(Clone, Copy)]
pub struct History<'a> {
    pub plan: &'a StudyPlan,
    pub rows: &'a [AttemptRecord],
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Coverage {
    pub attempts: usize,
    pub attempted_cells: usize,
    pub recorded: usize,
    pub negative: usize,
    pub aborted: usize,
    pub invalid: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct NextGroup<'a> {
    pub attempts: &'a [PreparedAttempt],
    pub declared_cost: Cost,
}

/// Completed, ordered local history for one prepared study. This is a
/// structural declaration, not independently qualified empirical evidence.
pub struct CompletedStudy<'a> {
    pub study: &'a PreparedStudy,
    pub history: History<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FollowUpMode {
    ProtectedExploration,
    JustifiedReplication,
}

#[derive(Clone, Copy)]
pub enum FollowUpPurpose<'a> {
    Explore,
    /// Separate prospective replication of a complete prior design. The
    /// justification reference must resolve to reviewed scientific rationale
    /// before execution; a nonzero reference is not proof of independence.
    Replicate { prior: &'a PreparedStudy, justification: [u8;32] },
}

pub struct FollowUpOption<'a> {
    /// Local planning label only, not a canonical study or experiment key.
    pub label: &'a str,
    pub study: &'a PreparedStudy,
    pub purpose: FollowUpPurpose<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FollowUpRefusal {
    Scope,
    History,
    AmbiguousOption,
    Limit,
    Replication,
}

pub struct FollowUpChoice<'a> {
    pub label: &'a str,
    pub study: &'a PreparedStudy,
    pub mode: FollowUpMode,
    pub novel_non_reference_cells: usize,
    /// Overlapping controls/interaction cells are required members of the
    /// frozen new design, not newly explored independent observations.
    pub repeated_cells: usize,
    pub declared_cost: Cost,
    pub justification: Option<[u8;32]>,
}

fn cell_settings(study: &PreparedStudy) -> BTreeMap<u8, &Settings> {
    study.attempts.iter().map(|a| (a.trial.cell_mask, &a.settings)).collect()
}

fn same_follow_up_scope(a: &PreparedStudy, b: &PreparedStudy) -> bool {
    let a_req = a.plan.request();
    let b_req = b.plan.request();
    a_req.scope == b_req.scope
        && a_req.analysis_reference == b_req.analysis_reference
        && a_req.margin_units == b_req.margin_units
        && cell_settings(a).get(&0) == cell_settings(b).get(&0)
}

/// Prospective structural follow-up across complete DECLARED studies.
/// The W04.1/W07.1 canonical comparison/source qualification remains an
/// external gate; never infer actual scientific comparability from these
/// opaque declarations. Consider only full, affordable balanced designs.
/// An adverse outcome marks that exact cell attempted; it neither excludes
/// the factor nor removes required controls from a new interaction design.
/// The shared protected random sequence chooses among feasible novel options;
/// replication is a separately requested and justified planning mode.
pub fn choose_follow_up<'a>(
    completed: &[CompletedStudy<'a>],
    options: &[FollowUpOption<'a>],
    mode: FollowUpMode,
    remaining: Cost,
    mut seed: u64,
) -> Result<Option<FollowUpChoice<'a>>, FollowUpRefusal> {
    const MAX_STUDIES: usize = 16;
    const MAX_OPTIONS: usize = 32;
    if completed.is_empty() || completed.len() > MAX_STUDIES
        || options.len() > MAX_OPTIONS
    { return Err(FollowUpRefusal::Limit); }
    let baseline = completed[0].study;
    let mut attempted = BTreeSet::new();
    let mut total_attempts = 0usize;
    for (i, prior) in completed.iter().enumerate() {
        if !same_follow_up_scope(baseline, prior.study) {
            return Err(FollowUpRefusal::Scope);
        }
        let coverage = prior.study.coverage(prior.history)
            .map_err(|_| FollowUpRefusal::History)?;
        if coverage.attempts != prior.study.attempts.len()
            || completed[..i].iter().any(|old| old.study == prior.study)
        { return Err(FollowUpRefusal::History); }
        total_attempts = total_attempts.checked_add(coverage.attempts)
            .filter(|n| *n <= super::MAX_ATTEMPTS).ok_or(FollowUpRefusal::Limit)?;
        for row in prior.history.rows {
            attempted.insert(&row.attempt.settings);
        }
    }

    let mut labels = BTreeSet::new();
    let mut eligible = BTreeMap::new();
    for option in options {
        if !super::identifier(option.label) || !labels.insert(option.label) {
            return Err(FollowUpRefusal::AmbiguousOption);
        }
        let study = option.study;
        if !same_follow_up_scope(baseline, study) {
            return Err(FollowUpRefusal::Scope);
        }
        let cells = cell_settings(study);
        let novel_non_reference_cells = cells.iter().filter(|(mask, settings)|
            **mask != 0 && !attempted.contains(*settings)).count();
        let repeated_cells = cells.values().filter(|settings| attempted.contains(*settings)).count();
        let already_planned = completed.iter().any(|p| p.study == study);
        let justification = match (mode, option.purpose) {
            (FollowUpMode::ProtectedExploration, FollowUpPurpose::Explore) => {
                if novel_non_reference_cells == 0 || already_planned { continue; }
                None
            }
            (FollowUpMode::JustifiedReplication, FollowUpPurpose::Replicate { prior, justification }) => {
                let req = study.plan.request();
                let source = prior.plan.request();
                if justification == [0;32] || !completed.iter().any(|p| p.study == prior)
                    || already_planned || req.order_seed == source.order_seed
                    || req.factors != source.factors || req.blocks != source.blocks
                    || req.replicates_per_cell != source.replicates_per_cell
                    || cells != cell_settings(prior) || novel_non_reference_cells != 0
                { return Err(FollowUpRefusal::Replication); }
                Some(justification)
            }
            _ => continue, // no implicit transfer between purposes
        };
        let cost = study.plan.declared_total();
        if cost.elapsed_ms > remaining.elapsed_ms || cost.work_units > remaining.work_units {
            continue;
        }
        eligible.insert(option.label, FollowUpChoice {
            label: option.label, study, mode, novel_non_reference_cells,
            repeated_cells, declared_cost: cost, justification,
        });
    }
    if eligible.is_empty() { return Ok(None); }
    let index = (super::next_random(&mut seed) % eligible.len() as u64) as usize;
    Ok(eligible.into_values().nth(index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research_selection::{Bounds, Condition, Parameter};
    use crate::workload::{DeclaredEnvironment, Metric, Workload, SCENARIO_VERSION};
    use crate::workload::study::{Component, Dimension, Scope, StudyRequest};

    fn design(workload:Workload,metric:Metric,factors:Vec<Factor>) -> StudyPlan {
        StudyRequest {
            scope:Scope {workload,metric,scenario_version:SCENARIO_VERSION,
                generator_version:workload.definition().generator_version,
                environment:DeclaredEnvironment::SoftwareFixture,
                comparable_reference:[1;32]},
            factors,blocks:2,replicates_per_cell:1,order_seed:17,margin_units:1,
            analysis_reference:[2;32],per_attempt_cap:Cost{elapsed_ms:10,work_units:4},
            total_cap:Cost{elapsed_ms:160,work_units:64},
        }.plan().unwrap()
    }

    fn fixture(conditional:bool)->(StudyPlan,Domain,Settings,Vec<FactorBinding>) {
        let factors=vec![
            Factor{dimension:Dimension::OwnedWorkerCount,component:Component::Cpu},
            Factor{dimension:Dimension::OwnedMemoryPlacement,component:Component::Memory},
        ];
        let base=Settings::from([
            ("workers".into(),Setting::Integer(1)),
            ("placement".into(),Setting::Choice("reference".into())),
            ("fixed".into(),Setting::Boolean(true)),
        ]);
        let domain=Domain::new(vec![
            Parameter{name:"workers".into(),bounds:Bounds::Integer{min:1,max:4,step:1},when:vec![]},
            Parameter{name:"placement".into(),bounds:Bounds::Choices(vec!["reference".into(),"candidate".into()]),when:vec![]},
            Parameter{name:"fixed".into(),bounds:Bounds::Boolean,when:if conditional {
                vec![Condition{parameter:"workers".into(),equals:Setting::Integer(2)}]
            } else {vec![]}},
        ]).unwrap();
        let bindings=vec![
            FactorBinding{factor:factors[0],parameter:"workers".into(),reference:Setting::Integer(1),candidate:Setting::Integer(2)},
            FactorBinding{factor:factors[1],parameter:"placement".into(),reference:Setting::Choice("reference".into()),candidate:Setting::Choice("candidate".into())},
        ];
        (design(Workload::CacheAccess,Metric::AccessLatencyNs,factors),domain,base,bindings)
    }

    #[test]
    fn complete_factorial_preserves_isolated_interaction_and_repeat_identity() {
        let (plan,d,b,bindings)=fixture(false);
        let prepared=PreparedStudy::new(plan.clone(),&d,&b,&bindings).unwrap();
        assert_eq!(prepared,PreparedStudy::new(plan,&d,&b,&bindings).unwrap());
        assert_eq!(prepared.attempts().len(),8);
        for group in prepared.attempts().chunks_exact(4) {
            assert_eq!(group.iter().map(|a|a.trial.cell_mask).collect::<BTreeSet<_>>(),
                BTreeSet::from([0,1,2,3]));
            for a in group {
                assert_eq!(a.settings.get("workers"),Some(&Setting::Integer(if a.trial.cell_mask&1==0 {1}else{2})));
                assert_eq!(a.settings.get("fixed"),Some(&Setting::Boolean(true)));
            }
        }
        let a=prepared.attempts().iter().find(|a|a.trial.block==0&&a.trial.cell_mask==3).unwrap();
        let b=prepared.attempts().iter().find(|a|a.trial.block==1&&a.trial.cell_mask==3).unwrap();
        assert_eq!(a.settings,b.settings);
        assert_ne!(a.trial,b.trial);
    }

    #[test]
    fn refuses_hidden_conditional_confounders_and_wrong_factor_binding() {
        let (p,d,b,bindings)=fixture(true);
        assert_eq!(PreparedStudy::new(p,&d,&b,&bindings),Err(Refusal::Confounder));
        let (p,d,b,mut bindings)=fixture(false);
        bindings[0].candidate=bindings[0].reference.clone();
        assert_eq!(PreparedStudy::new(p,&d,&b,&bindings),Err(Refusal::Binding));
        let (p,d,b,mut bindings)=fixture(false);
        bindings.swap(0,1);
        assert_eq!(PreparedStudy::new(p,&d,&b,&bindings),Err(Refusal::Binding));
    }

    #[test]
    fn complete_groups_are_cost_bounded_and_keep_negative_aborted_attempts() {
        let (p,d,b,bindings)=fixture(false);
        let study=PreparedStudy::new(p,&d,&b,&bindings).unwrap();
        let cost=Cost{elapsed_ms:40,work_units:16};
        let empty=History{plan:study.plan(),rows:&[]};
        let first=study.next_group(empty,cost).unwrap().unwrap();
        assert_eq!(first.declared_cost,cost);
        assert!(study.next_group(empty,Cost{elapsed_ms:39,..cost}).unwrap().is_none());
        assert!(study.next_group(empty,Cost{work_units:15,..cost}).unwrap().is_none());
        let rows:Vec<_>=first.attempts.iter().cloned().zip([
            Outcome::Recorded,Outcome::Negative,Outcome::Aborted,Outcome::Invalid,
        ]).map(|(attempt,outcome)|AttemptRecord{attempt,outcome}).collect();
        let partial=History{plan:study.plan(),rows:&rows[..1]};
        assert!(matches!(study.next_group(partial,cost),Err(Refusal::PartialGroup)));
        let history=History{plan:study.plan(),rows:&rows};
        assert_eq!(study.coverage(history).unwrap(),Coverage{attempts:4,attempted_cells:4,
            recorded:1,negative:1,aborted:1,invalid:1});
        let next=study.next_group(history,cost).unwrap().unwrap();
        assert!(next.attempts.iter().all(|a|a.trial.block==1));
        let mut duplicate=rows.clone();
        duplicate[1]=duplicate[0].clone();
        assert!(matches!(study.next_group(History{plan:study.plan(),rows:&duplicate},cost),Err(Refusal::History)));
    }

    #[test]
    fn inference_and_non_ai_studies_cannot_share_history() {
        let (p,d,b,bindings)=fixture(false);
        let generated=PreparedStudy::new(p,&d,&b,&bindings).unwrap();
        let factor=Factor{dimension:Dimension::InferenceThreads,component:Component::Cpu};
        let ai=design(Workload::InferenceV6,Metric::DecodeTokensPerSecond,vec![factor]);
        let binding=FactorBinding{factor,parameter:"workers".into(),
            reference:Setting::Integer(1),candidate:Setting::Integer(2)};
        let inference=PreparedStudy::new(ai,&d,&b,&[binding]).unwrap();
        assert_eq!(inference.attempts().len(),4);
        assert!(matches!(inference.next_group(History{plan:generated.plan(),rows:&[]},
            Cost{elapsed_ms:100,work_units:100}),Err(Refusal::History)));
    }
    fn complete(study:&PreparedStudy)->Vec<AttemptRecord> {
        study.attempts().iter().cloned().map(|attempt| {
            let outcome=match attempt.trial.cell_mask {
                1=>Outcome::Negative,2=>Outcome::Aborted,_=>Outcome::Recorded,
            };
            AttemptRecord{attempt,outcome}
        }).collect()
    }

    #[test]
    fn adaptive_follow_up_preserves_controls_and_negative_attempts() {
        let (p,d,b,mut bindings)=fixture(false);
        let old=PreparedStudy::new(p.clone(),&d,&b,&bindings).unwrap();
        let rows=complete(&old);
        let history=[CompletedStudy{study:&old,history:History{plan:old.plan(),rows:&rows}}];
        let mut req=p.request().clone();
        req.order_seed=18;
        let repeat=PreparedStudy::new(req.clone().plan().unwrap(),&d,&b,&bindings).unwrap();
        bindings[0].candidate=Setting::Integer(3);
        let novel=PreparedStudy::new(req.plan().unwrap(),&d,&b,&bindings).unwrap();
        let options=[
            FollowUpOption{label:"repeat",study:&repeat,purpose:FollowUpPurpose::Explore},
            FollowUpOption{label:"novel",study:&novel,purpose:FollowUpPurpose::Explore},
        ];
        let cap=novel.plan().declared_total();
        let choice=choose_follow_up(&history,&options,FollowUpMode::ProtectedExploration,cap,9).unwrap().unwrap();
        assert_eq!(choice.label,"novel");
        assert_eq!(choice.novel_non_reference_cells,2);
        assert_eq!(choice.repeated_cells,2);
        assert_eq!(choice.study.attempts().len(),8);
        assert_eq!(choice.declared_cost,cap);
        assert!(choose_follow_up(&history,&options,FollowUpMode::ProtectedExploration,
            Cost{work_units:cap.work_units-1,..cap},9).unwrap().is_none());
        assert!(choose_follow_up(&history,&options,FollowUpMode::ProtectedExploration,
            Cost{elapsed_ms:cap.elapsed_ms-1,..cap},9).unwrap().is_none());
        let partial=[CompletedStudy{study:&old,history:History{plan:old.plan(),rows:&rows[..4]}}];
        assert!(matches!(choose_follow_up(&partial,&options,FollowUpMode::ProtectedExploration,cap,9),
            Err(FollowUpRefusal::History)));
    }

    #[test]
    fn replication_requires_explicit_prior_fresh_seed_and_justification() {
        let (p,d,b,bindings)=fixture(false);
        let old=PreparedStudy::new(p.clone(),&d,&b,&bindings).unwrap();
        let rows=complete(&old);
        let history=[CompletedStudy{study:&old,history:History{plan:old.plan(),rows:&rows}}];
        let mut req=p.request().clone();
        req.order_seed=18;
        let repeat=PreparedStudy::new(req.clone().plan().unwrap(),&d,&b,&bindings).unwrap();
        let options=[FollowUpOption{label:"replicate",study:&repeat,
            purpose:FollowUpPurpose::Replicate{prior:&old,justification:[3;32]}}];
        let cap=repeat.plan().declared_total();
        assert!(choose_follow_up(&history,&options,FollowUpMode::ProtectedExploration,cap,9).unwrap().is_none());
        let choice=choose_follow_up(&history,&options,FollowUpMode::JustifiedReplication,cap,9).unwrap().unwrap();
        assert_eq!(choice.novel_non_reference_cells,0);
        assert_eq!(choice.repeated_cells,4);
        assert_eq!(choice.justification,Some([3;32]));
        let invalid=[FollowUpOption{label:"replicate",study:&repeat,
            purpose:FollowUpPurpose::Replicate{prior:&old,justification:[0;32]}}];
        assert!(matches!(choose_follow_up(&history,&invalid,FollowUpMode::JustifiedReplication,cap,9),
            Err(FollowUpRefusal::Replication)));
        let same=[FollowUpOption{label:"replicate",study:&old,
            purpose:FollowUpPurpose::Replicate{prior:&old,justification:[3;32]}}];
        assert!(matches!(choose_follow_up(&history,&same,FollowUpMode::JustifiedReplication,cap,9),
            Err(FollowUpRefusal::Replication)));
        req.scope.comparable_reference=[9;32];
        let foreign=PreparedStudy::new(req.plan().unwrap(),&d,&b,&bindings).unwrap();
        let foreign=[FollowUpOption{label:"foreign",study:&foreign,purpose:FollowUpPurpose::Explore}];
        assert!(matches!(choose_follow_up(&history,&foreign,FollowUpMode::ProtectedExploration,cap,9),
            Err(FollowUpRefusal::Scope)));
    }

}
