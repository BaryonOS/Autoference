//! Typed settings and conditional bounds for research. Grants no execution authority.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
pub mod objective;
pub mod paired;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};

const MAX_PARAMETERS: usize = 64;
const MAX_LEVELS: usize = 256;
/// Check the syntax of a research identifier without granting permission.
pub fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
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
            Self::Choices(levels) => {
                !levels.is_empty()
                    && levels.len() <= MAX_LEVELS
                    && levels.iter().all(|v| identifier(v))
                    && levels.iter().collect::<BTreeSet<_>>().len() == levels.len()
            }
        }
    }

    fn contains(&self, value: &Setting) -> bool {
        match (self, value) {
            (Self::Boolean, Setting::Boolean(_)) => true,
            (Self::Integer { min, max, step }, Setting::Integer(v)) => {
                *step > 0
                    && min <= v
                    && v <= max
                    && (i128::from(*v) - i128::from(*min)) % i128::from(*step) == 0
            }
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
            if !identifier(&p.name)
                || !p.bounds.valid()
                || p.when.len() > MAX_PARAMETERS
                || earlier.contains_key(p.name.as_str())
            {
                return None;
            }
            let mut seen = BTreeSet::new();
            for condition in &p.when {
                if !seen.insert(condition.parameter.as_str())
                    || !earlier
                        .get(condition.parameter.as_str())?
                        .contains(&condition.equals)
                {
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
            || input
                .keys()
                .any(|k| !self.parameters.iter().any(|p| &p.name == k))
        {
            return None;
        }
        let mut active = Settings::new();
        for p in &self.parameters {
            if p.when
                .iter()
                .all(|c| active.get(&c.parameter) == Some(&c.equals))
            {
                let v = input.get(&p.name)?;
                if !p.bounds.contains(v) {
                    return None;
                }
                active.insert(p.name.clone(), v.clone());
            }
        }
        Some(active)
    }

    /// Reject inactive entries in proposals, even if projection would omit them.
    pub fn accepts_exact(&self, input: &Settings) -> bool {
        self.project(input)
            .is_some_and(|active| active.len() == input.len())
    }
}
