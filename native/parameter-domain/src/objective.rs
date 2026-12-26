//! Compare declared ranges without granting execution or qualification authority.
use super::identifier;
use alloc::{string::String, vec::Vec};

const MAX_METRICS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Maximize,
    Minimize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    AtLeast(f64),
    AtMost(f64),
}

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
    pub fn valid(&self) -> bool {
        [
            &self.domain,
            &self.workload,
            &self.protocol,
            &self.objective,
        ]
        .iter()
        .all(|s| identifier(s))
            && !self.metrics.is_empty()
            && self.metrics.len() <= MAX_METRICS
            && self.metrics.iter().all(|m| {
                identifier(&m.name)
                    && identifier(&m.unit)
                    && match m.limit {
                        Some(Limit::AtLeast(x) | Limit::AtMost(x)) => x.is_finite(),
                        None => true,
                    }
            })
            // At most 16 metrics. Check uniqueness without allocating per candidate.
            && self.metrics.iter().enumerate().all(|(i, m)|
                self.metrics[..i].iter().all(|previous| previous.name != m.name))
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
        self.lower.is_finite()
            && self.estimate.is_finite()
            && self.upper.is_finite()
            && self.lower <= self.estimate
            && self.estimate <= self.upper
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    pub scope: ObjectiveScope,
    /// Same ordered metrics as scope. Missing/invalid values abstain.
    pub intervals: Vec<Interval>,
}

/// A borrowed set of ranges that meets the declared objective limits.
/// Callers still establish provenance, compatibility and freshness.
#[derive(Clone, Copy, Debug)]
pub struct Assessment<'a> {
    scope: &'a ObjectiveScope,
    intervals: &'a [Interval],
}

impl ObjectiveScope {
    pub fn assess<'a>(&'a self, intervals: &'a [Interval]) -> Option<Assessment<'a>> {
        let eligible = self.valid()
            && intervals.len() == self.metrics.len()
            && intervals.iter().zip(&self.metrics).all(|(v, m)| {
                v.valid()
                    && match m.limit {
                        Some(Limit::AtLeast(x)) => v.lower >= x,
                        Some(Limit::AtMost(x)) => v.upper <= x,
                        None => true,
                    }
            });
        eligible.then_some(Assessment {
            scope: self,
            intervals,
        })
    }
}

impl Prediction {
    pub fn assess<'a>(&'a self, scope: &'a ObjectiveScope) -> Option<Assessment<'a>> {
        let assessment = scope.assess(&self.intervals)?;
        if &self.scope != scope {
            return None;
        }
        Some(assessment)
    }
}

impl Assessment<'_> {
    /// Compare only matching scopes. A tie or overlap is insufficient for promotion.
    pub fn dominates(&self, other: &Self) -> Option<bool> {
        if !core::ptr::eq(self.scope, other.scope) && self.scope != other.scope {
            return None;
        }
        let mut strict = false;
        for ((x, y), metric) in self
            .intervals
            .iter()
            .zip(other.intervals)
            .zip(&self.scope.metrics)
        {
            let (worst, best) = match metric.direction {
                Direction::Maximize => (x.lower, y.upper),
                Direction::Minimize => (y.lower, x.upper),
            };
            if worst < best {
                return Some(false);
            }
            strict |= worst > best;
        }
        Some(strict)
    }
}

/// Conservative interval dominance: worst case of a is no worse than best
/// case of b on every objective, strictly better on at least one.
/// None means invalid, out-of-scope or threshold-ineligible, not a tie.
pub fn dominates(a: &Prediction, b: &Prediction) -> Option<bool> {
    a.assess(&a.scope)?.dominates(&b.assess(&a.scope)?)
}
