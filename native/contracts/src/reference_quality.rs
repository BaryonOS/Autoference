//! Prospective reference-quality comparison, separate from the v6 smoke gate.
//! A pass is a bounded software comparison result, never profile admission,
//! general non-inferiority, evidence of physical execution or proof of registration.
use std::collections::{BTreeMap, BTreeSet};
use serde_json::json;

pub const PROTOCOL: &str = "reference-quality-v1";
const MAX_CASES: usize = 64;
const MAX_TUNING_CASES: usize = 4096;
const MAX_REPEATS: usize = 8;
const MAX_VECTOR: usize = 512;

fn id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 96
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
}

fn sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComparisonClass {
    V6,
    Alternative,
}

/// Scope is exact, including the actual model digest, numerical representation,
/// context capacity and sampling definition. Alternative scope cannot qualify v6.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scope {
    pub class: ComparisonClass,
    pub model_sha256: String,
    pub weights_representation: String,
    pub kv_precision: String,
    pub context_capacity: u64,
    pub sampling_protocol: String,
    pub task: String,
    pub language: String,
    pub modality: String,
    pub suite_version: String,
}

impl Scope {
    fn valid(&self) -> bool {
        sha256(&self.model_sha256) && self.context_capacity > 0
            && [&self.weights_representation, &self.kv_precision, &self.sampling_protocol,
                &self.task, &self.language, &self.modality, &self.suite_version]
                .iter().all(|v| id(v))
            && (self.class != ComparisonClass::V6
                || (self.context_capacity >= 524_288
                    && matches!(self.kv_precision.as_str(), "q8_0" | "f16")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    pub absolute: f64,
    pub relative: f64,
}

impl Tolerance {
    fn valid(self) -> bool {
        self.absolute.is_finite() && self.absolute >= 0.0
            && self.relative.is_finite() && self.relative >= 0.0
    }

    fn accepts(self, reference: f64, candidate: f64) -> bool {
        if !reference.is_finite() || !candidate.is_finite() {
            return false;
        }
        let scaled = self.relative * reference.abs();
        let delta = (candidate - reference).abs();
        scaled.is_finite() && delta.is_finite() && delta <= self.absolute.max(scaled)
    }
}

#[derive(Clone, Debug)]
pub enum Rule {
    /// A declared finite-answer label, not arbitrary generated or personal text.
    Exact { expected_label: String },
    /// Compare each coordinate to its paired reference in the declared unit.
    Numeric { unit: String, dimensions: usize, tolerance: Tolerance },
}

#[derive(Clone, Debug)]
pub struct Case {
    pub id: String,
    pub rule: Rule,
}

/// Freeze and register the entire plan, including case identities, expected
/// labels, tolerances, paired seeds and split, before candidate evaluation.
/// This type does not establish that the caller actually did so.
#[derive(Clone, Debug)]
pub struct Plan {
    pub protocol: String,
    pub plan_id: String,
    pub scope: Scope,
    pub tuning_case_ids: Vec<String>,
    pub held_out_cases: Vec<Case>,
    pub repeat_seeds: Vec<u64>,
}

impl Plan {
    /// Digest the entire declared plan using the shared canonical integer-only
    /// JSON contract. Encode tolerance floats by exact IEEE 754 bit patterns.
    /// This detects a changed plan, not dishonest evidence or registration.
    pub fn fingerprint(&self) -> Option<String> {
        if !self.valid() { return None; }
        let cases: Vec<_> = self.held_out_cases.iter().map(|case| {
            let rule = match &case.rule {
                Rule::Exact { expected_label } => json!({
                    "kind": "exact", "expected_label": expected_label
                }),
                Rule::Numeric { unit, dimensions, tolerance } => json!({
                    "kind": "numeric", "unit": unit, "dimensions": dimensions,
                    "absolute_f64_bits": tolerance.absolute.to_bits(),
                    "relative_f64_bits": tolerance.relative.to_bits()
                }),
            };
            json!({"id": case.id, "rule": rule})
        }).collect();
        let s = &self.scope;
        let class = match s.class {
            ComparisonClass::V6 => "v6",
            ComparisonClass::Alternative => "alternative",
        };
        super::digest(&json!({
            "schema": "reference-quality-plan-v1", "protocol": self.protocol,
            "plan_id": self.plan_id,
            "scope": {
                "class": class, "model_sha256": s.model_sha256,
                "weights_representation": s.weights_representation,
                "kv_precision": s.kv_precision, "context_capacity": s.context_capacity,
                "sampling_protocol": s.sampling_protocol, "task": s.task,
                "language": s.language, "modality": s.modality,
                "suite_version": s.suite_version
            },
            "tuning_case_ids": self.tuning_case_ids, "held_out_cases": cases,
            "repeat_seeds": self.repeat_seeds
        }))
    }

    fn valid(&self) -> bool {
        if self.protocol != PROTOCOL || !id(&self.plan_id) || !self.scope.valid()
            || self.tuning_case_ids.len() > MAX_TUNING_CASES
            || self.held_out_cases.is_empty() || self.held_out_cases.len() > MAX_CASES
            || !(2..=MAX_REPEATS).contains(&self.repeat_seeds.len()) {
            return false;
        }
        let mut cases = BTreeSet::new();
        for name in &self.tuning_case_ids {
            if !id(name) || !cases.insert(name.as_str()) { return false; }
        }
        for case in &self.held_out_cases {
            if !id(&case.id) || !cases.insert(case.id.as_str()) { return false; }
            let valid = match &case.rule {
                Rule::Exact { expected_label } => id(expected_label),
                Rule::Numeric { unit, dimensions, tolerance } =>
                    id(unit) && (1..=MAX_VECTOR).contains(dimensions) && tolerance.valid(),
            };
            if !valid { return false; }
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    Label(String),
    Numeric(Vec<f64>),
}

#[derive(Clone, Debug)]
pub struct Observation {
    pub case_id: String,
    /// Zero-based index into the plan's frozen repeat schedule.
    pub repeat: usize,
    pub seed: u64,
    pub output: Output,
}

#[derive(Clone, Debug)]
pub struct Batch {
    pub protocol: String,
    pub plan_id: String,
    pub plan_sha256: String,
    pub scope: Scope,
    pub observations: Vec<Observation>,
}

type Index<'a> = BTreeMap<(&'a str, usize), &'a Output>;

fn index<'a>(plan: &Plan, fingerprint: &str, batch: &'a Batch) -> Option<Index<'a>> {
    if batch.protocol != plan.protocol || batch.plan_id != plan.plan_id
        || batch.plan_sha256 != fingerprint || batch.scope != plan.scope
        || batch.observations.len() != plan.held_out_cases.len() * plan.repeat_seeds.len() {
        return None;
    }
    let mut result = BTreeMap::new();
    for row in &batch.observations {
        if plan.repeat_seeds.get(row.repeat) != Some(&row.seed) { return None; }
        let case = plan.held_out_cases.iter().find(|c| c.id == row.case_id)?;
        let valid = match (&case.rule, &row.output) {
            (Rule::Exact { .. }, Output::Label(label)) => id(label),
            (Rule::Numeric { dimensions, .. }, Output::Numeric(values)) =>
                values.len() == *dimensions && values.iter().all(|v| v.is_finite()),
            _ => false,
        };
        if !valid || result.insert((row.case_id.as_str(), row.repeat), &row.output).is_some() {
            return None;
        }
    }
    Some(result)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    InvalidPlan,
    InvalidEvidence,
    ReferenceFailed,
    CandidateFailed,
    WithinDeclaredBounds,
}

fn matches_label(output: &Output, expected: &str) -> bool {
    matches!(output, Output::Label(v) if v == expected)
}

fn within(reference: &Output, candidate: &Output, tolerance: Tolerance) -> bool {
    match (reference, candidate) {
        (Output::Numeric(a), Output::Numeric(b)) => a.len() == b.len()
            && a.iter().zip(b).all(|(&x, &y)| tolerance.accepts(x, y)),
        _ => false,
    }
}

/// Require every held-out example and repeat. No averaging away failed cases.
/// Repeats must meet the same numerical margin in both directions within each
/// arm, and candidate outputs must meet the paired-reference margin.
pub fn evaluate(plan: &Plan, reference: &Batch, candidate: &Batch) -> Verdict {
    let Some(fingerprint) = plan.fingerprint() else { return Verdict::InvalidPlan; };
    let (Some(r), Some(c)) = (index(plan, &fingerprint, reference), index(plan, &fingerprint, candidate)) else {
        return Verdict::InvalidEvidence;
    };
    let n = plan.repeat_seeds.len();
    // Validate the entire reference before examining candidate quality.
    for case in &plan.held_out_cases {
        let key = case.id.as_str();
        match &case.rule {
            Rule::Exact { expected_label } => {
                if (0..n).any(|i| !matches_label(r[&(key, i)], expected_label)) {
                    return Verdict::ReferenceFailed;
                }
            }
            Rule::Numeric { tolerance, .. } => {
                if (0..n).any(|i| (0..n).any(|j| !within(r[&(key, i)], r[&(key, j)], *tolerance))) {
                    return Verdict::ReferenceFailed;
                }
            }
        }
    }
    for case in &plan.held_out_cases {
        let key = case.id.as_str();
        match &case.rule {
            Rule::Exact { expected_label } => {
                if (0..n).any(|i| !matches_label(c[&(key, i)], expected_label)) {
                    return Verdict::CandidateFailed;
                }
            }
            Rule::Numeric { tolerance, .. } => {
                if (0..n).any(|i| !within(r[&(key, i)], c[&(key, i)], *tolerance)
                    || (0..n).any(|j| !within(c[&(key, i)], c[&(key, j)], *tolerance))) {
                    return Verdict::CandidateFailed;
                }
            }
        }
    }
    Verdict::WithinDeclaredBounds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Plan, Batch) {
        let scope = Scope {
            class: ComparisonClass::V6, model_sha256: "a".repeat(64),
            weights_representation: "fixture-q4".into(), kv_precision: "q8_0".into(),
            context_capacity: 524_288, sampling_protocol: "fixed-v1".into(),
            task: "finite-answer-and-numeric".into(), language: "en".into(),
            modality: "text".into(), suite_version: "synthetic-v1".into(),
        };
        let plan = Plan {
            protocol: PROTOCOL.into(), plan_id: "fixture-plan-v1".into(),
            scope: scope.clone(), tuning_case_ids: vec!["tuning-001".into()],
            held_out_cases: vec![
                Case { id: "held-exact-001".into(),
                    rule: Rule::Exact { expected_label: "correct".into() } },
                Case { id: "held-numeric-001".into(), rule: Rule::Numeric {
                    unit: "normalized".into(), dimensions: 2,
                    tolerance: Tolerance { absolute: 1e-6, relative: 1e-4 },
                } },
            ],
            repeat_seeds: vec![42, 42],
        };
        let mut observations = Vec::new();
        for repeat in 0..2 {
            observations.push(Observation { case_id: plan.held_out_cases[0].id.clone(), repeat, seed: 42,
                output: Output::Label("correct".into()) });
            observations.push(Observation { case_id: plan.held_out_cases[1].id.clone(), repeat, seed: 42,
                output: Output::Numeric(vec![0.0, 1.0]) });
        }
        let batch = Batch { protocol: PROTOCOL.into(), plan_id: plan.plan_id.clone(),
            plan_sha256: plan.fingerprint().unwrap(), scope, observations };
        (plan, batch)
    }

    #[test]
    fn exact_fingerprint_matches_python_vectors() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/reference_quality_plan_v1.json"
        )).unwrap();
        let (mut plan, _) = fixture();
        plan.repeat_seeds = vec![u64::MAX, (1 << 53) + 1];
        assert_eq!(
            plan.fingerprint().unwrap(),
            vectors["sha256"].as_str().unwrap()
        );
        plan.repeat_seeds.reverse();
        assert_eq!(
            plan.fingerprint().unwrap(),
            vectors["reordered_seeds_sha256"].as_str().unwrap()
        );
        plan.repeat_seeds.reverse();

        let Rule::Numeric { tolerance, .. } = &mut plan.held_out_cases[1].rule else {
            panic!("expected numeric fixture case");
        };
        tolerance.relative = f64::from_bits(tolerance.relative.to_bits() + 1);
        assert_eq!(
            plan.fingerprint().unwrap(),
            vectors["adjacent_tolerance_sha256"].as_str().unwrap()
        );
    }

    #[test]
    fn quality_verdicts_match_independent_python_vectors() {
        let vectors: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../tests/fixtures/reference_quality_verdicts_v1.json"
        )).unwrap();
        let fingerprint: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/reference_quality_plan_v1.json"
        )).unwrap();
        for vector in vectors {
            let (mut plan, mut reference) = fixture();
            plan.repeat_seeds = vec![u64::MAX, (1 << 53) + 1];
            reference.plan_sha256 = plan.fingerprint().unwrap();
            assert_eq!(reference.plan_sha256, fingerprint["sha256"].as_str().unwrap());
            for row in &mut reference.observations {
                row.seed = plan.repeat_seeds[row.repeat];
            }
            let mut candidate = reference.clone();
            for (field, batch) in [
                ("reference_outputs", &mut reference),
                ("candidate_outputs", &mut candidate),
            ] {
                for patch in vector[field].as_array().into_iter().flatten() {
                    let index = patch[0].as_u64().unwrap() as usize;
                    batch.observations[index].output = match patch[1].as_str() {
                        Some(label) => Output::Label(label.into()),
                        None => Output::Numeric(serde_json::from_value(patch[1].clone()).unwrap()),
                    };
                }
            }
            if let Some(scope) = vector["candidate_scope"].as_object() {
                for (field, value) in scope {
                    match field.as_str() {
                        "kv_precision" => candidate.scope.kv_precision = value.as_str().unwrap().into(),
                        "context_capacity" => candidate.scope.context_capacity = value.as_u64().unwrap(),
                        "model_sha256" => candidate.scope.model_sha256 = value.as_str().unwrap().into(),
                        "sampling_protocol" => candidate.scope.sampling_protocol = value.as_str().unwrap().into(),
                        _ => panic!("unexpected scope field {field}"),
                    }
                }
            }
            if let Some(seed) = vector["first_candidate_seed"].as_u64() {
                candidate.observations[0].seed = seed;
            }
            if let Some(delta) = vector["relative_bits_delta"].as_u64() {
                let Rule::Numeric { tolerance, .. } = &mut plan.held_out_cases[1].rule else {
                    panic!("expected numeric fixture case");
                };
                tolerance.relative = f64::from_bits(tolerance.relative.to_bits() + delta);
                let changed = plan.fingerprint().expect("changed plan is valid");
                assert_ne!(changed, reference.plan_sha256);
                // The stale-plan case intentionally keeps both original batch
                // fingerprints. The paired positive control rebinds them.
                if vector["rebind_changed_plan"] == true {
                    reference.plan_sha256 = changed.clone();
                    candidate.plan_sha256 = changed;
                }
            }
            if vector["overlap_split"] == true {
                plan.tuning_case_ids.push(plan.held_out_cases[0].id.clone());
                assert!(plan.fingerprint().is_none());
            }
            if vector["remove_last_candidate_row"] == true {
                candidate.observations.pop();
            }
            if vector["duplicate_first_candidate_row"] == true {
                *candidate.observations.last_mut().unwrap() = candidate.observations[0].clone();
            }
            if vector["reverse_candidate_rows"] == true {
                candidate.observations.reverse();
            }
            assert_eq!(
                format!("{:?}", evaluate(&plan, &reference, &candidate)),
                vector["verdict"].as_str().unwrap(),
                "{}", vector["name"],
            );
        }
    }

    #[test]
    fn golden_positive_and_negative_reference_vectors() {
        let (p, r) = fixture();
        let mut c = r.clone();
        c.observations[1].output = Output::Numeric(vec![0.0000005, 1.00005]);
        c.observations[3].output = c.observations[1].output.clone();
        assert_eq!(evaluate(&p, &r, &c), Verdict::WithinDeclaredBounds);
        c.observations[3].output = Output::Numeric(vec![0.0, 1.001]);
        assert_eq!(evaluate(&p, &r, &c), Verdict::CandidateFailed);
        c = r.clone();
        c.observations[0].output = Output::Label("incorrect".into());
        assert_eq!(evaluate(&p, &r, &c), Verdict::CandidateFailed);
    }

    #[test]
    fn fails_closed_on_incomplete_duplicate_and_nonfinite_evidence() {
        let (p, r) = fixture();
        let mut c = r.clone();
        c.observations.pop();
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.observations[3] = c.observations[1].clone();
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.observations[1].output = Output::Numeric(vec![f64::NAN, 1.0]);
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c.observations[1].output = Output::Numeric(vec![0.0]);
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.observations[0].seed = 43;
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
    }

    #[test]
    fn rejects_scope_changes_even_if_outputs_are_identical() {
        let (p, r) = fixture();
        let mut c = r.clone();
        c.scope.kv_precision = "f16".into();
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.scope.context_capacity = 1_048_576;
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.scope.weights_representation = "fixture-q8".into();
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.scope.language = "nl".into();
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
        c = r.clone();
        c.scope.class = ComparisonClass::Alternative;
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
    }

    #[test]
    fn rejects_unstable_reference_and_candidate_repeats() {
        let (p, r) = fixture();
        let mut unstable = r.clone();
        unstable.observations[3].output = Output::Numeric(vec![0.0, 1.001]);
        assert_eq!(evaluate(&p, &unstable, &r), Verdict::ReferenceFailed);
        let mut c = r.clone();
        // Both pass against the fixed reference individually; their spread fails.
        c.observations[1].output = Output::Numeric(vec![0.0, 0.99992]);
        c.observations[3].output = Output::Numeric(vec![0.0, 1.00008]);
        assert_eq!(evaluate(&p, &r, &c), Verdict::CandidateFailed);
    }

    #[test]
    fn invalid_plans_do_not_pass() {
        let (mut p, r) = fixture();
        p.tuning_case_ids.push(p.held_out_cases[0].id.clone());
        assert_eq!(evaluate(&p, &r, &r), Verdict::InvalidPlan);
        p.tuning_case_ids.pop();
        p.scope.context_capacity = 4096;
        assert_eq!(evaluate(&p, &r, &r), Verdict::InvalidPlan);
        p.scope.class = ComparisonClass::Alternative;
        let mut alternative = r.clone();
        alternative.scope = p.scope.clone();
        alternative.plan_sha256 = p.fingerprint().unwrap();
        assert_eq!(evaluate(&p, &alternative, &alternative), Verdict::WithinDeclaredBounds);
        assert_eq!(evaluate(&p, &r, &alternative), Verdict::InvalidEvidence);
        if let Rule::Numeric { tolerance, .. } = &mut p.held_out_cases[1].rule {
            tolerance.relative = f64::INFINITY;
        }
        assert_eq!(evaluate(&p, &alternative, &alternative), Verdict::InvalidPlan);
    }

    #[test]
    fn rejects_changed_plan_with_unchanged_id_and_batches() {
        let (mut p, r) = fixture();
        let frozen = p.fingerprint().unwrap();
        assert_eq!(frozen, r.plan_sha256);
        if let Rule::Numeric { tolerance, .. } = &mut p.held_out_cases[1].rule {
            tolerance.relative = 0.1;
        }
        assert_ne!(p.fingerprint().unwrap(), frozen);
        assert_eq!(evaluate(&p, &r, &r), Verdict::InvalidEvidence);
        let (p, mut c) = fixture();
        c.plan_sha256 = "0".repeat(64);
        assert_eq!(evaluate(&p, &r, &c), Verdict::InvalidEvidence);
    }
}
