//! Bounded, domain-neutral research selection. No execution, safety admission,
//! profile qualification, persistence or operating-system policy authority.
use std::collections::{BTreeMap, BTreeSet};

/// Prospective qualified-incumbent transition contract; no persistence authority.
pub mod incumbent;

/// v6 CPU screen selection adapter; no execution authority.
pub mod inference;

const MAX_PARAMETERS: usize = 64;
const MAX_LEVELS: usize = 256;
const MAX_CANDIDATES: usize = 256;
const MAX_ATTEMPTS: usize = 4096;
const MAX_METRICS: usize = 16;

fn identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Setting {
    Boolean(bool),
    Integer(i64),
    Choice(String),
}

pub type Settings = BTreeMap<String, Setting>;

#[derive(Clone, Debug)]
pub enum Bounds {
    Unknown,
    Boolean,
    Integer { min: i64, max: i64, step: i64 },
    Choices(Vec<String>),
}

impl Bounds {
    fn valid(&self) -> bool {
        match self {
            Self::Unknown => false,
            Self::Boolean => true,
            Self::Integer { min, max, step } => min <= max && *step > 0,
            Self::Choices(levels) => !levels.is_empty() && levels.len() <= MAX_LEVELS
                && levels.iter().all(|v| identifier(v))
                && levels.iter().collect::<BTreeSet<_>>().len() == levels.len(),
        }
    }

    fn contains(&self, value: &Setting) -> bool {
        match (self, value) {
            (Self::Boolean, Setting::Boolean(_)) => true,
            (Self::Integer { min, max, step }, Setting::Integer(v)) =>
                *step > 0 && min <= v && v <= max
                    && (i128::from(*v) - i128::from(*min)) % i128::from(*step) == 0,
            (Self::Choices(levels), Setting::Choice(v)) => levels.contains(v),
            _ => false,
        }
    }
}

/// All conditions are conjunctive; dependencies must precede the parameter.
/// This deliberately excludes arbitrary predicates, unbounded domains and cycles.
#[derive(Clone, Debug)]
pub struct Condition {
    pub parameter: String,
    pub equals: Setting,
}

#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: String,
    pub bounds: Bounds,
    pub when: Vec<Condition>,
}

#[derive(Clone, Debug)]
pub struct Domain {
    parameters: Vec<Parameter>,
}

impl Domain {
    pub fn new(parameters: Vec<Parameter>) -> Option<Self> {
        if parameters.is_empty() || parameters.len() > MAX_PARAMETERS {
            return None;
        }
        let mut earlier = BTreeMap::<&str, &Bounds>::new();
        for p in &parameters {
            if !identifier(&p.name) || !p.bounds.valid() || p.when.len() > MAX_PARAMETERS
                || earlier.contains_key(p.name.as_str()) {
                return None;
            }
            let mut seen = BTreeSet::new();
            for condition in &p.when {
                if !seen.insert(condition.parameter.as_str())
                    || !earlier.get(condition.parameter.as_str())?.contains(&condition.equals) {
                    return None;
                }
            }
            earlier.insert(p.name.as_str(), &p.bounds);
        }
        Some(Self { parameters })
    }

    /// Omit inactive settings; reject unknown keys, missing active settings or
    /// active values outside known typed bounds. Does not authorize a setting.
    pub fn project(&self, input: &Settings) -> Option<Settings> {
        if input.len() > self.parameters.len()
            || input.keys().any(|k| !self.parameters.iter().any(|p| &p.name == k)) {
            return None;
        }
        let mut active = Settings::new();
        for p in &self.parameters {
            if p.when.iter().all(|c| active.get(&c.parameter) == Some(&c.equals)) {
                let v = input.get(&p.name)?;
                if !p.bounds.contains(v) {
                    return None;
                }
                active.insert(p.name.clone(), v.clone());
            }
        }
        Some(active)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Maximize, Minimize }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit { AtLeast(f64), AtMost(f64) }

#[derive(Clone, Debug, PartialEq)]
pub struct Metric {
    pub name: String,
    pub unit: String,
    pub direction: Direction,
    /// None means this objective has no additional numerical threshold.
    /// Independent safety and correctness constraints always remain external.
    pub limit: Option<Limit>,
}

/// Complete comparison scope, not a measurement identity or collective key.
/// Adapters must bind it to a verified comparable protocol and workload.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveScope {
    pub domain: String,
    pub workload: String,
    pub protocol: String,
    pub objective: String,
    pub metrics: Vec<Metric>,
}

impl ObjectiveScope {
    fn valid(&self) -> bool {
        [&self.domain, &self.workload, &self.protocol, &self.objective]
            .iter().all(|s| identifier(s))
            && !self.metrics.is_empty() && self.metrics.len() <= MAX_METRICS
            && self.metrics.iter().all(|m| identifier(&m.name) && identifier(&m.unit)
                && match m.limit {
                    Some(Limit::AtLeast(x) | Limit::AtMost(x)) => x.is_finite(),
                    None => true,
                })
            && self.metrics.iter().map(|m| &m.name).collect::<BTreeSet<_>>().len()
                == self.metrics.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    pub lower: f64,
    pub estimate: f64,
    pub upper: f64,
}

impl Interval {
    fn valid(self) -> bool {
        self.lower.is_finite() && self.estimate.is_finite() && self.upper.is_finite()
            && self.lower <= self.estimate && self.estimate <= self.upper
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    pub scope: ObjectiveScope,
    /// Same ordered metrics as scope. Missing/invalid values abstain.
    pub intervals: Vec<Interval>,
}

impl Prediction {
    fn eligible(&self, scope: &ObjectiveScope) -> bool {
        &self.scope == scope && intervals_eligible(scope, &self.intervals)
    }
}

// Shared arithmetic, not shared empirical/prediction admission authority.
fn intervals_eligible(scope: &ObjectiveScope, intervals: &[Interval]) -> bool {
    scope.valid() && intervals.len() == scope.metrics.len()
        && intervals.iter().zip(&scope.metrics).all(|(v, m)| {
            v.valid() && match m.limit {
                Some(Limit::AtLeast(x)) => v.lower >= x,
                Some(Limit::AtMost(x)) => v.upper <= x,
                None => true,
            }
        })
}

/// Conservative interval dominance: worst case of a is no worse than best
/// case of b on every objective, strictly better on at least one.
/// None means invalid, out-of-scope or threshold-ineligible, not a tie.
pub fn dominates(a: &Prediction, b: &Prediction) -> Option<bool> {
    if !a.eligible(&a.scope) || !b.eligible(&a.scope) {
        return None;
    }
    Some(dominates_eligible(a, b))
}

// Internal fast path: both predictions have already been validated against
// the same objective scope. Avoid rebuilding scope validation for each pair.
fn dominates_eligible(a: &Prediction, b: &Prediction) -> bool {
    dominates_intervals(&a.scope, &a.intervals, &b.intervals)
}

fn dominates_intervals(scope: &ObjectiveScope, a: &[Interval], b: &[Interval]) -> bool {
    let mut strict = false;
    for ((x, y), metric) in a.iter().zip(b).zip(&scope.metrics) {
        let (worst, best) = match metric.direction {
            Direction::Maximize => (x.lower, y.upper),
            Direction::Minimize => (y.lower, x.upper),
        };
        if worst < best {
            return false;
        }
        strict |= worst > best;
    }
    strict
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cost {
    pub unit: String,
    /// Conservative estimated upper bound, not a measured deadline.
    pub upper: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub settings: Settings,
    pub cost: Option<Cost>,
    pub prediction: Option<Prediction>,
}

#[derive(Clone, Debug)]
pub struct Budget {
    pub unit: String,
    pub total: u64,
    /// Reserved exclusively for protected exploration; unused reserve is not
    /// transferred to guided selection.
    pub protected: u64,
    pub max_choices: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionKind { ProtectedExploration, Guided }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Selection {
    pub settings: Settings,
    pub kind: SelectionKind,
    pub estimated_upper_cost: u64,
}

/// Reproducible, versioned SplitMix64 sequence for software selection only.
fn next_random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// Select from a bounded, explicitly supplied pool. Caller supplies complete
/// attempted cells (including negative/aborted attempts) and domain-applicable
/// candidates; this module neither reads evidence nor creates an execution plan.
/// Ambiguous duplicate metadata or malformed settings fail closed. Unknown
/// costs are not budgeted; missing predictions are eligible only for protected
/// exploration. Prediction thresholds guide selection, never safety admission.
pub fn select(
    domain: &Domain,
    scope: &ObjectiveScope,
    candidates: &[Candidate],
    attempted: &[Settings],
    budget: &Budget,
    mut seed: u64,
) -> Option<Vec<Selection>> {
    if !scope.valid() || !identifier(&budget.unit) || budget.protected > budget.total
        || budget.max_choices > MAX_CANDIDATES || candidates.len() > MAX_CANDIDATES
        || attempted.len() > MAX_ATTEMPTS {
        return None;
    }
    let attempted: BTreeSet<_> = attempted.iter().map(|s| domain.project(s))
        .collect::<Option<_>>()?;
    let mut pool = BTreeMap::<Settings, &Candidate>::new();
    for candidate in candidates {
        let key = domain.project(&candidate.settings)?;
        if attempted.contains(&key) {
            continue;
        }
        if let Some(previous) = pool.get(&key) {
            if previous.cost != candidate.cost || previous.prediction != candidate.prediction {
                return None;
            }
        } else {
            pool.insert(key, candidate);
        }
    }
    let cost = |c: &Candidate| c.cost.as_ref()
        .filter(|v| v.unit == budget.unit && v.upper > 0).map(|v| v.upper);
    let mut result = Vec::new();
    let mut remaining = budget.protected;
    while result.len() < budget.max_choices {
        let affordable: Vec<_> = pool.iter().filter_map(|(k, c)| {
            let upper = cost(c)?;
            (upper <= remaining).then_some((k, upper))
        }).collect();
        if affordable.is_empty() { break; }
        let index = (next_random(&mut seed) % affordable.len() as u64) as usize;
        let (key, upper) = affordable[index];
        let key = key.clone();
        pool.remove(&key);
        remaining -= upper;
        result.push(Selection { settings: key, kind: SelectionKind::ProtectedExploration,
            estimated_upper_cost: upper });
    }
    remaining = budget.total - budget.protected;
    while result.len() < budget.max_choices {
        let affordable: Vec<_> = pool.iter().filter_map(|(k, c)| {
            let upper = cost(c)?;
            let prediction = c.prediction.as_ref()?;
            (upper <= remaining && prediction.eligible(scope)).then_some((k, upper, prediction))
        }).collect();
        // Keep units separate: robust Pareto dominance followed by an explicit
        // cost-only tie-break among nondominated feasible alternatives.
        let best = affordable.iter().enumerate().filter(|(i, (_, _, p))| {
            !affordable.iter().enumerate().any(|(j, (_, _, q))|
                *i != j && dominates_eligible(q, p))
        }).min_by_key(|(_, (_, upper, _))| *upper);
        let Some((_, (key, upper, _))) = best else { break; };
        let key = (*key).clone();
        let upper = *upper;
        pool.remove(&key);
        remaining -= upper;
        result.push(Selection { settings: key, kind: SelectionKind::Guided,
            estimated_upper_cost: upper });
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parameter(name: &str, bounds: Bounds, when: Vec<Condition>) -> Parameter {
        Parameter { name: name.into(), bounds, when }
    }

    fn domain() -> Domain {
        Domain::new(vec![
            parameter("enabled", Bounds::Boolean, vec![]),
            parameter("size", Bounds::Integer { min: 2, max: 8, step: 2 }, vec![
                Condition { parameter: "enabled".into(), equals: Setting::Boolean(true) }
            ]),
        ]).unwrap()
    }

    fn settings(enabled: bool, size: i64) -> Settings {
        BTreeMap::from([("enabled".into(), Setting::Boolean(enabled)),
            ("size".into(), Setting::Integer(size))])
    }

    fn scope(domain: &str, unit: &str) -> ObjectiveScope {
        ObjectiveScope {
            domain: domain.into(), workload: "generated-v1".into(),
            protocol: "protocol-v1".into(), objective: "tradeoff-v1".into(),
            metrics: vec![
                Metric { name: "rate".into(), unit: unit.into(), direction: Direction::Maximize,
                    limit: None },
                Metric { name: "latency".into(), unit: "ms".into(), direction: Direction::Minimize,
                    limit: Some(Limit::AtMost(20.0)) },
            ],
        }
    }

    fn prediction(scope: &ObjectiveScope, rate: f64, latency: f64) -> Prediction {
        Prediction { scope: scope.clone(), intervals: vec![
            Interval { lower: rate, estimate: rate, upper: rate },
            Interval { lower: latency, estimate: latency, upper: latency },
        ] }
    }

    fn candidate(settings: Settings, upper: u64, prediction: Option<Prediction>) -> Candidate {
        Candidate { settings, cost: Some(Cost { unit: "ms".into(), upper }), prediction }
    }

    #[test]
    fn rejects_unknown_bounds_and_invalid_conditions() {
        assert!(Domain::new(vec![parameter("x", Bounds::Unknown, vec![])]).is_none());
        assert!(Domain::new(vec![parameter("x", Bounds::Boolean, vec![
            Condition { parameter: "x".into(), equals: Setting::Boolean(true) }
        ])]).is_none());
        assert!(Domain::new(vec![parameter("x", Bounds::Integer { min: 0, max: 10, step: 0 },
            vec![])]).is_none());
    }

    #[test]
    fn projects_inactive_settings_and_rejects_unknown_active_inputs() {
        let d = domain();
        assert_eq!(d.project(&settings(false, 2)), d.project(&settings(false, 8)));
        assert_eq!(d.project(&settings(false, 8)).unwrap().len(), 1);
        assert!(d.project(&settings(true, 3)).is_none());
        let mut wrong = settings(true, 2);
        wrong.insert("unknown".into(), Setting::Boolean(true));
        assert!(d.project(&wrong).is_none());
        wrong.remove("unknown");
        wrong.remove("size");
        assert!(d.project(&wrong).is_none());
    }

    #[test]
    fn inference_and_non_ai_objectives_are_not_pooled() {
        let ai = scope("inference", "tokens/s");
        let io = scope("storage", "bytes/s");
        assert_eq!(dominates(&prediction(&ai, 20.0, 5.0), &prediction(&ai, 10.0, 6.0)), Some(true));
        assert_eq!(dominates(&prediction(&io, 20.0, 5.0), &prediction(&io, 10.0, 6.0)), Some(true));
        assert_eq!(dominates(&prediction(&ai, 20.0, 5.0), &prediction(&io, 10.0, 6.0)), None);
        let mut other = ai.clone();
        other.metrics[0].unit = "bytes/s".into();
        assert_eq!(dominates(&prediction(&ai, 20.0, 5.0), &prediction(&other, 10.0, 6.0)), None);
        assert_eq!(dominates(&prediction(&ai, 20.0, 10.0), &prediction(&ai, 10.0, 5.0)), Some(false));
        assert_eq!(dominates(&prediction(&ai, 20.0, 21.0), &prediction(&ai, 10.0, 5.0)), None);
        let mut uncertain = prediction(&ai, 20.0, 5.0);
        uncertain.intervals[0].lower = 8.0;
        assert_eq!(dominates(&uncertain, &prediction(&ai, 10.0, 6.0)), Some(false));
        uncertain.intervals[0].lower = f64::NAN;
        assert_eq!(dominates(&uncertain, &prediction(&ai, 10.0, 6.0)), None);
    }

    #[test]
    fn protected_selection_is_seeded_bounded_and_excludes_all_attempted_cells() {
        let d = domain();
        let s = scope("storage", "bytes/s");
        let candidates = vec![
            candidate(settings(false, 2), 1, None),
            candidate(settings(false, 8), 1, None),
            candidate(settings(true, 2), 1, None),
            candidate(settings(true, 4), 1, None),
            candidate(settings(true, 6), 2, Some(prediction(&s, 100.0, 4.0))),
            candidate(settings(true, 8), 2, Some(prediction(&s, 50.0, 6.0))),
        ];
        let b = Budget { unit: "ms".into(), total: 3, protected: 1, max_choices: 3 };
        let attempts = [settings(false, 4)];
        let chosen = select(&d, &s, &candidates, &attempts, &b, 17).unwrap();
        let mut reversed = candidates.clone();
        reversed.reverse();
        assert_eq!(chosen, select(&d, &s, &reversed, &attempts, &b, 17).unwrap());
        assert_eq!(chosen.len(), 2);
        assert_eq!(chosen[0].kind, SelectionKind::ProtectedExploration);
        assert_eq!(chosen[1].kind, SelectionKind::Guided);
        assert_eq!(chosen[1].settings, settings(true, 6));
        assert!(chosen.iter().all(|v| v.settings != d.project(&attempts[0]).unwrap()));
        assert_eq!(chosen.iter().map(|v| v.estimated_upper_cost).sum::<u64>(), 3);
    }

    // Mandate scenario C: a poorly predicted cell stays eligible for protected
    // exploration, and guided work never spends the protected reserve.
    #[test]
    fn poorly_predicted_cells_stay_explorable_and_keep_their_reserve() {
        let d = domain();
        let s = scope("inference", "tokens/s");
        let strong = settings(true, 2);
        let candidates = vec![
            candidate(strong.clone(), 1, Some(prediction(&s, 100.0, 4.0))),
            candidate(settings(true, 4), 1, Some(prediction(&s, 1.0, 19.0))),
            candidate(settings(true, 6), 1, Some(prediction(&s, 2.0, 19.5))),
        ];
        let b = Budget { unit: "ms".into(), total: 2, protected: 1, max_choices: 3 };
        let mut explored_poor = false;
        for seed in 0..64 {
            let chosen = select(&d, &s, &candidates, &[], &b, seed).unwrap();
            let protected: Vec<_> = chosen.iter()
                .filter(|v| v.kind == SelectionKind::ProtectedExploration).collect();
            assert_eq!(protected.len(), 1, "seed {seed}");
            let guided: u64 = chosen.iter().filter(|v| v.kind == SelectionKind::Guided)
                .map(|v| v.estimated_upper_cost).sum();
            assert!(guided <= b.total - b.protected, "seed {seed}");
            explored_poor |= protected[0].settings != strong;
        }
        assert!(explored_poor);
        // With the whole budget reserved, exploitation selects nothing.
        let reserved = Budget { protected: 2, ..b };
        let all_reserved = select(&d, &s, &candidates, &[], &reserved, 5).unwrap();
        assert!(!all_reserved.is_empty());
        assert!(all_reserved.iter().all(|v| v.kind == SelectionKind::ProtectedExploration));
    }

    #[test]
    fn unknown_costs_and_unused_protected_budget_do_not_enable_guided_work() {
        let d = domain();
        let s = scope("inference", "tokens/s");
        let mut c = candidate(settings(true, 2), 3, Some(prediction(&s, 100.0, 4.0)));
        let b = Budget { unit: "ms".into(), total: 3, protected: 1, max_choices: 2 };
        assert!(select(&d, &s, &[c.clone()], &[], &b, 7).unwrap().is_empty());
        c.cost = None;
        assert!(select(&d, &s, &[c], &[], &b, 7).unwrap().is_empty());
        let duplicates = [candidate(settings(false, 2), 1, None),
            candidate(settings(false, 8), 2, None)];
        assert!(select(&d, &s, &duplicates, &[], &b, 7).is_none());
    }

    #[test]
    fn guided_selection_refuses_incomparable_predictions_and_preserves_tradeoffs() {
        let d = domain();
        let ai = scope("inference", "tokens/s");
        let io = scope("storage", "bytes/s");
        let b = Budget { unit: "ms".into(), total: 4, protected: 0, max_choices: 1 };
        let candidates = vec![
            candidate(settings(true, 2), 1, Some(prediction(&io, 1000.0, 1.0))),
            candidate(settings(true, 4), 2, Some(prediction(&ai, 20.0, 10.0))),
            candidate(settings(true, 6), 3, Some(prediction(&ai, 10.0, 5.0))),
            candidate(settings(true, 8), 1, Some(prediction(&ai, 100.0, 25.0))),
        ];
        let chosen = select(&d, &ai, &candidates, &[], &b, 17).unwrap();
        assert_eq!(chosen.len(), 1);
        assert_eq!(chosen[0].kind, SelectionKind::Guided);
        assert_eq!(chosen[0].settings, settings(true, 4));
        assert_eq!(chosen[0].estimated_upper_cost, 2);
    }
}

/// Prospective balanced study selection; no execution authority.
pub mod study;

/// Prospective v6 fidelity budget; no executor or qualification authority.
pub mod fidelity;
