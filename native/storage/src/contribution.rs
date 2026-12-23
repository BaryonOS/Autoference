//! W04 what one attempt of the local experiment record would contribute, shown
//! before anything could be sent. This build has no recipient and sends
//! nothing. The rounding and what stays traceable are explained in
//! `docs/architecture/anonymous-contribution-dataflow.md`.
use crate::experiment_record::{RecordedAttempt, RecordedPhase};
use autoference_core::workload::executor::RateSummary;
use autoference_core::workload::session::{engine_version, Candidate, STEADY_SPREAD};
use autoference_core::workload::{identity, reviewed, Metric};
use autoference_core::{canonical_json, digest};
use serde_json::{json, Value};

pub const FORMAT: &str = "workload-contribution-v1";
const MAX_BYTES: usize = 1024;

/// Every field of a contribution with its scientific need.
pub const FIELDS: [(&str, &str); 8] = [
    ("schema", "Says which fields and which rounding apply, so that a reader can refuse anything else."),
    ("engine", "Results of different engine versions are not comparable."),
    ("kind", "Groups the questions by kind of generated work."),
    ("question", "Public reference of the exact generated work; only answers to one question are comparable."),
    ("outcome", "Complete, failed or wrong output, so that negative results stay in the evidence."),
    ("phases[].metric", "What was counted; rates of different metrics are not comparable."),
    ("phases[].median", "The result: the middle rate of the measured passes, in steps of at most 10 percent."),
    ("phases[].spread", "Whether the passes stayed within 12 percent, which decides if a result is steady."),
];

/// Why an attempt is not contributed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Unreadable,
    /// Stopped, interrupted or still running.
    NotFinished,
    Unmeasured,
    /// The limit that the person chose ended it, which says nothing about the work.
    OwnLimit,
    OtherEngine,
    /// Not on the reviewed list, or not what that list declares.
    UnknownWork,
    /// Not a finite, positive rate that `Rounded` can hold.
    Value,
    TooLarge,
}

/// Holds no text and no exact number, so that nothing else of the record fits.
struct Contribution {
    kind: &'static str,
    entry: Candidate,
    finding: Finding,
}

enum Finding {
    Complete(Vec<Phase>),
    Failed,
    WrongOutput,
}

struct Phase {
    metric: &'static str,
    median: Rounded,
    steady: bool,
}

/// A rate in steps of at most 10 percent: 10, 11 to 20, 22 to 50, 55 to 100.
/// An integer, because the canonical form has no fractions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Rounded(u64);

impl Rounded {
    fn of(rate: f64) -> Option<Self> {
        if !(10.0..=1e15).contains(&rate) { return None; }
        let rate = rate.round() as u64;
        let unit = 10u64.pow(rate.ilog10() - 1);
        let step = unit * match rate / unit { 10..=19 => 1, 20..=49 => 2, _ => 5 };
        Some(Self((rate + step / 2) / step * step))
    }
}

impl Contribution {
    fn new(attempt: &RecordedAttempt) -> Result<Self, Refusal> {
        // Without `..`, so that a new field of the record needs a decision here.
        let RecordedAttempt { engine, question, outcome, cause, readable, phases, session: _, number: _,
            day: _, scenario: _, replicate: _, reason: _, reason_value: _, used_ms: _ } = attempt;
        if !readable { return Err(Refusal::Unreadable); }
        if *engine != engine_version() { return Err(Refusal::OtherEngine); }
        let (kind, entry) = reviewed::KINDS.into_iter()
            .flat_map(|kind| reviewed::candidates(kind).into_iter().map(move |entry| (kind, entry)))
            .find(|(_, entry)| reviewed::question(entry).as_ref() == Some(question))
            .ok_or(Refusal::UnknownWork)?;
        let finding = match (outcome.as_str(), cause.as_deref()) {
            ("complete", _) => Finding::Complete(measured(&entry, phases)?),
            ("failed", Some("incorrect-output")) => Finding::WrongOutput,
            ("failed", Some("over-ceiling")) => return Err(Refusal::OwnLimit),
            ("failed", _) => Finding::Failed,
            ("unmeasured", _) => return Err(Refusal::Unmeasured),
            _ => return Err(Refusal::NotFinished),
        };
        Ok(Self { kind: identity::workload_id(kind).ok_or(Refusal::UnknownWork)?, entry, finding })
    }

    fn content(&self) -> Value {
        let (outcome, phases) = match &self.finding {
            Finding::Complete(phases) => ("complete", phases.as_slice()),
            Finding::Failed => ("failed", &[][..]),
            Finding::WrongOutput => ("wrong-output", &[][..]),
        };
        json!({ "schema": FORMAT, "engine": engine_version(), "kind": self.kind,
            "question": reviewed::question(&self.entry), "outcome": outcome,
            "phases": phases.iter().map(|phase| json!({ "metric": phase.metric, "median": phase.median.0,
                "spread": if phase.steady { "within-12-percent" } else { "above-12-percent" } })).collect::<Vec<_>>() })
    }
}

fn measured(entry: &Candidate, phases: &[RecordedPhase]) -> Result<Vec<Phase>, Refusal> {
    let plan = entry.scenario.clone().validate().map_err(|_| Refusal::UnknownWork)?;
    if phases.len() != plan.manifest().phases.len() { return Err(Refusal::UnknownWork); }
    phases.iter().enumerate().map(|(index, RecordedPhase { workload, metric, rate, repetitions: _ })| {
        let RateSummary { median, spread, minimum: _ } = rate.ok_or(Refusal::Unmeasured)?;
        let declared = [Metric::CorrectWorkPerSecond, Metric::BytesPerSecond].into_iter()
            .filter_map(|known| identity::phase_metric(&plan, index, known))
            .find(|known| known.workload == workload && Some(known.metric) == metric.as_deref())
            .ok_or(Refusal::UnknownWork)?;
        if !spread.is_finite() || spread < 0.0 { return Err(Refusal::Value); }
        Ok(Phase { metric: declared.metric, median: Rounded::of(median).ok_or(Refusal::Value)?,
            steady: spread / median <= STEADY_SPREAD })
    }).collect()
}

/// Exactly the bytes that would be sent, and their SHA-256. It cannot be
/// changed: other content is another preview.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    text: String,
    digest: String,
}

impl Preview {
    pub fn text(&self) -> &str { &self.text }
    pub fn digest(&self) -> &str { &self.digest }
}

/// The only way to a contribution.
pub fn preview(attempt: &RecordedAttempt) -> Result<Preview, Refusal> {
    seal(&Contribution::new(attempt)?.content())
}

fn seal(content: &Value) -> Result<Preview, Refusal> {
    let text = canonical_json(content).filter(|text| text.len() <= MAX_BYTES).ok_or(Refusal::TooLarge)?;
    Ok(Preview { text, digest: digest(content).ok_or(Refusal::TooLarge)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_core::workload::Workload;

    /// An invented complete attempt at the first question of this kind.
    fn attempt(kind: Workload) -> RecordedAttempt {
        let entry = &reviewed::candidates(kind)[0];
        let memory = matches!(kind, Workload::CacheAccess | Workload::MemoryAccess);
        let metric = if memory { "byte-rate" } else { "correct-work-rate" };
        RecordedAttempt { session: 1, number: 1, day: "2026-01-01".into(), engine: engine_version(),
            question: reviewed::question(entry).unwrap(), scenario: "a".repeat(64), replicate: 0,
            reason: "never-measured".into(), reason_value: None, outcome: "complete".into(), cause: None,
            used_ms: Some(5), readable: true, phases: vec![RecordedPhase {
                workload: identity::workload_id(kind).unwrap().into(), metric: Some(metric.into()),
                rate: Some(RateSummary { median: 183_400_000.0, minimum: 180_000_000.0, spread: 9_000_000.0 }),
                repetitions: Some(5) }] }
    }

    fn changed(change: impl FnOnce(&mut RecordedAttempt)) -> Result<Preview, Refusal> {
        let mut attempt = attempt(Workload::CpuInteger);
        change(&mut attempt);
        preview(&attempt)
    }

    fn with_rate(median: f64, spread: f64) -> Result<Value, Refusal> {
        changed(|a| a.phases[0].rate = Some(RateSummary { median, minimum: median, spread }))
            .map(|preview| serde_json::from_str::<Value>(preview.text()).unwrap()["phases"][0].clone())
    }

    fn paths(value: &Value, prefix: &str) -> Vec<String> {
        match value {
            Value::Object(map) => map.iter().flat_map(|(key, value)|
                paths(value, &if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") })).collect(),
            Value::Array(items) => items.iter().flat_map(|value| paths(value, &format!("{prefix}[]"))).collect(),
            _ => vec![prefix.into()],
        }
    }

    #[test]
    fn the_preview_is_the_canonical_content_with_its_digest() {
        let question = reviewed::question(&reviewed::candidates(Workload::CpuInteger)[0]).unwrap();
        let preview = changed(|_| ()).unwrap();
        assert_eq!(preview.text(), format!("{{\"engine\":\"{}\",\"kind\":\"cpu-integer\",\"outcome\":\"complete\",\
            \"phases\":[{{\"median\":180000000,\"metric\":\"correct-work-rate\",\"spread\":\"within-12-percent\"}}],\
            \"question\":\"{question}\",\"schema\":\"workload-contribution-v1\"}}", engine_version()));
        let content: Value = serde_json::from_str(preview.text()).unwrap();
        assert_eq!(Some(preview.digest().to_owned()), digest(&content));
        let other = changed(|a| a.phases[0].rate.as_mut().unwrap().median *= 2.0).unwrap();
        assert_ne!(other.digest(), preview.digest());
    }

    #[test]
    fn every_kind_has_exactly_the_reviewed_fields() {
        let mut reviewed: Vec<_> = FIELDS.iter().map(|(field, need)| {
            assert!(!need.is_empty());
            field.to_string()
        }).collect();
        reviewed.sort();
        for kind in reviewed::KINDS {
            let mut found = paths(&serde_json::from_str(preview(&attempt(kind)).unwrap().text()).unwrap(), "");
            found.sort();
            assert_eq!(found, reviewed, "{kind:?}");
        }
    }

    /// Two attempts of one person that differ only in these fields give the
    /// same bytes, so these fields do not link them.
    #[test]
    fn nothing_else_of_the_record_reaches_a_contribution() {
        let expected = changed(|_| ());
        let edits: [fn(&mut RecordedAttempt); 11] = [|a| a.session = 77, |a| a.number = 78,
            |a| a.day = "2031-12-30".into(), |a| a.scenario = "b".repeat(64), |a| a.replicate = 79,
            |a| a.reason = "replication".into(), |a| a.reason_value = Some(80.0), |a| a.used_ms = Some(81),
            |a| a.cause = Some("missing-cpu-temperature".into()), |a| a.phases[0].repetitions = Some(82),
            |a| a.phases[0].rate.as_mut().unwrap().minimum = 83.0];
        for (index, edit) in edits.into_iter().enumerate() {
            assert_eq!(changed(edit), expected, "edit {index}");
        }
    }

    #[test]
    fn a_negative_result_gives_its_outcome_without_a_cause() {
        let failed = |cause: &str| changed(|a| {
            (a.outcome, a.cause) = ("failed".into(), Some(cause.into()));
            a.phases[0].rate = None;
        });
        let expected = failed("allocation").unwrap();
        for cause in ["repetitions", "unsupported", "overlap", "plan"] {
            assert_eq!(failed(cause).as_ref(), Ok(&expected), "{cause}");
        }
        for (preview, outcome) in [(expected, "failed"), (failed("incorrect-output").unwrap(), "wrong-output")] {
            let content: Value = serde_json::from_str(preview.text()).unwrap();
            assert_eq!((&content["outcome"], &content["phases"]), (&json!(outcome), &json!([])));
        }
        assert_eq!(failed("over-ceiling"), Err(Refusal::OwnLimit));
    }

    #[test]
    fn what_is_no_finished_and_comparable_result_is_refused() {
        type Edit = fn(&mut RecordedAttempt);
        let cases: [(Edit, Refusal); 10] = [
            (|a| a.readable = false, Refusal::Unreadable),
            (|a| (a.outcome, a.cause) = ("stopped".into(), Some("person".into())), Refusal::NotFinished),
            (|a| a.outcome = "interrupted".into(), Refusal::NotFinished),
            (|a| a.outcome = "running".into(), Refusal::NotFinished),
            (|a| a.outcome = "unmeasured".into(), Refusal::Unmeasured),
            (|a| a.phases[0].rate = None, Refusal::Unmeasured),
            (|a| a.engine = "0.0.1+workload-scenario-content-v1".into(), Refusal::OtherEngine),
            (|a| a.question = "c".repeat(64), Refusal::UnknownWork),
            (|a| a.phases[0].workload = "memory-access".into(), Refusal::UnknownWork),
            (|a| a.phases[0].metric = Some("a private name".into()), Refusal::UnknownWork),
        ];
        for (index, (edit, refusal)) in cases.into_iter().enumerate() {
            assert_eq!(changed(edit), Err(refusal), "case {index}");
        }
        assert_eq!(changed(|a| a.phases.push(a.phases[0].clone())), Err(Refusal::UnknownWork));
        for (median, spread) in [(f64::NAN, 1.0), (f64::INFINITY, 1.0), (0.0, 0.0), (-100.0, 1.0), (9.9, 0.0),
            (1.1e15, 0.0), (100.0, f64::NAN), (100.0, f64::INFINITY), (100.0, -1.0)] {
            assert_eq!(with_rate(median, spread), Err(Refusal::Value), "{median} {spread}");
        }
    }

    #[test]
    fn a_contribution_above_the_fixed_size_is_refused() {
        let content = |length: usize| json!({ "x": "y".repeat(length - r#"{"x":""}"#.len()) });
        assert_eq!(seal(&content(MAX_BYTES)).unwrap().text().len(), MAX_BYTES);
        assert_eq!(seal(&content(MAX_BYTES + 1)), Err(Refusal::TooLarge));
    }

    #[test]
    fn rounding_is_coarse_and_keeps_the_12_percent_comparison() {
        let mut steps: Vec<u64> = (1000..=10_000).map(|rate| Rounded::of(f64::from(rate)).unwrap().0).collect();
        steps.dedup();
        assert_eq!(steps.len(), 36, "35 values for each factor of ten, and the next one");
        for pair in steps.windows(2) {
            // Rounding alone never makes two results look further apart than a steady one may vary.
            assert!((pair[1] - pair[0]) as f64 / pair[0] as f64 <= 0.1 && 0.1 < STEADY_SPREAD, "{pair:?}");
        }
        for rate in 1000..=10_000 {
            let (rate, further) = (f64::from(rate), f64::from(rate) * (1.0 + STEADY_SPREAD));
            assert_ne!(Rounded::of(rate), Rounded::of(further), "{rate}");
            assert!((Rounded::of(rate).unwrap().0 as f64 / rate - 1.0).abs() < 0.05, "{rate}");
        }
    }

    /// The numbers of the explanation in the data flow document.
    #[test]
    fn the_example_of_the_explanation_holds() {
        let rounded = |rate| Rounded::of(rate).unwrap().0;
        assert_eq!([183_400_000.0, 186_900_000.0, 215_000_000.0].map(rounded),
            [180_000_000, 190_000_000, 220_000_000]);
    }

    #[test]
    fn the_spread_says_only_whether_a_result_is_steady() {
        assert_eq!(STEADY_SPREAD, 0.12, "the two names say 12 percent");
        for (spread, name) in [(0.0, "within-12-percent"), (12.0, "within-12-percent"),
            (12.1, "above-12-percent"), (900.0, "above-12-percent")] {
            assert_eq!(with_rate(100.0, spread).unwrap()["spread"], name);
        }
    }
}
