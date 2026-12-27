//! W04 what one attempt of the local experiment record would contribute, shown
//! before anything could be sent, and a log of what the person decided about
//! it. This build has no recipient and sends nothing. The rounding and what stays traceable are explained in
//! `docs/architecture/anonymous-contribution-dataflow.md`.
use crate::experiment_record::{RecordedAttempt, RecordedPhase};
use crate::workload_measurement::{initialize_erasable, StoreError};
use autoference_core::workload::executor::RateSummary;
use autoference_core::workload::session::{engine_version, Candidate, REPETITIONS, STEADY_SPREAD};
use autoference_core::workload::reviewed::{self, Kind};
use autoference_core::{canonical_json, digest};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub const FORMAT: &str = "workload-contribution-v1";
const MAX_BYTES: usize = 1024;
const APP_ID: i64 = 0x4155_434c; // AUCL
/// No time, attempt or session: an entry says what was decided, not when or
/// about which attempt.
const SCHEMA: &str = "CREATE TABLE decision(
    number INTEGER PRIMARY KEY,
    contribution TEXT NOT NULL,
    digest TEXT NOT NULL CHECK(length(digest)=64),
    decision TEXT NOT NULL CHECK(decision IN ('kept-back','chosen-sharing-closed'))
    ) STRICT";

/// Every field of a contribution with its scientific need.
pub const FIELDS: [(&str, &str); 7] = [
    ("schema", "Says which fields and which rounding apply, so that a reader can refuse anything else."),
    ("engine", "Results of different engine versions are not comparable."),
    ("question", "Public reference of the exact generated work, and so of its kind; only answers to one question are comparable."),
    ("outcome", "Complete, failed, wrong output or over the fixed time, so that negative results stay in the evidence."),
    ("phases[].metric", "What was counted; rates of different metrics are not comparable."),
    ("phases[].median", "The result: the middle rate of the measured passes, in steps of at most 10 percent."),
    ("phases[].spread", "Whether the passes stayed within 12 percent, which decides if a result is steady."),
];

/// Why an attempt is not contributed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Unreadable,
    /// Stopped from outside, interrupted or still running.
    NotFinished,
    Unmeasured,
    /// The limit that the person chose ended it, which says nothing about the work.
    OwnLimit,
    OtherEngine,
    /// Not on the reviewed list, or not what that list declares.
    UnknownWork,
    /// Several rates, or a number of threads, make a computer easier to
    /// recognise: sharing those needs a review of its own.
    NotReviewed,
    /// Not a finite, positive rate that `Rounded` can hold.
    Value,
    TooLarge,
}

impl Refusal {
    /// What a person needs to know: several causes mean the same.
    pub fn key(self) -> &'static str {
        match self {
            Self::NotFinished | Self::Unmeasured => "no-result",
            Self::OwnLimit => "own-limit",
            Self::OtherEngine => "other-version",
            Self::NotReviewed => "not-reviewed",
            Self::Unreadable | Self::UnknownWork | Self::Value | Self::TooLarge => "unclear",
        }
    }
}

/// Holds no text and no exact number, so that nothing else of the record fits.
struct Contribution {
    entry: Candidate,
    finding: Finding,
}

enum Finding {
    Complete(Vec<Phase>),
    Failed,
    WrongOutput,
    /// Slower than the reviewed list allows for this question.
    OverTime,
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
            day: _, scenario: _, replicate: _, reason: _, reason_value: _, used_ms: _,
            // Beside the rates it would make a computer easier to recognise, so it needs its own review.
            class: _ } = attempt;
        if !readable { return Err(Refusal::Unreadable); }
        if attempt.withheld_failure().is_some() { return Err(Refusal::NotFinished); }
        if *engine != engine_version() { return Err(Refusal::OtherEngine); }
        let entry = reviewed::find(question)
            .ok_or(Refusal::UnknownWork)?;
        if !matches!(reviewed::kind(&entry.scenario), Kind::Alone(_)) { return Err(Refusal::NotReviewed); }
        let finding = match (outcome.as_str(), cause.as_deref()) {
            ("complete", _) if attempt.used_ms.is_none() => return Err(Refusal::Unreadable),
            ("complete", _) if !attempt.in_time() => Finding::OverTime,
            ("complete", _) => Finding::Complete(measured(&entry, phases)?),
            ("failed", Some("incorrect-output")) => Finding::WrongOutput,
            ("failed", Some("over-ceiling")) => return Err(Refusal::OwnLimit),
            ("failed", _) => Finding::Failed,
            ("stopped", Some("deadline")) => Finding::OverTime,
            ("unmeasured", _) => return Err(Refusal::Unmeasured),
            _ => return Err(Refusal::NotFinished),
        };
        Ok(Self { entry, finding })
    }

    fn content(&self) -> Value {
        let (outcome, phases) = match &self.finding {
            Finding::Complete(phases) => ("complete", phases.as_slice()),
            Finding::Failed => ("failed", &[][..]),
            Finding::WrongOutput => ("wrong-output", &[][..]),
            Finding::OverTime => ("over-time", &[][..]),
        };
        json!({ "schema": FORMAT, "engine": engine_version(),
            "question": reviewed::question(&self.entry), "outcome": outcome,
            "phases": phases.iter().map(|phase| json!({ "metric": phase.metric, "median": phase.median.0,
                "spread": if phase.steady { "within-12-percent" } else { "above-12-percent" } })).collect::<Vec<_>>() })
    }
}

fn measured(entry: &Candidate, phases: &[RecordedPhase]) -> Result<Vec<Phase>, Refusal> {
    let plan = entry.scenario.clone().validate().map_err(|_| Refusal::UnknownWork)?;
    if phases.len() != plan.manifest().phases.len() { return Err(Refusal::UnknownWork); }
    phases.iter().enumerate().map(|(index, phase)| {
        let rate = phase.rate.ok_or(Refusal::Unmeasured)?;
        let metric = phase.declared_metric(&plan, index).ok_or(Refusal::UnknownWork)?;
        if phase.repetitions != Some(REPETITIONS) || !rate.is_valid() { return Err(Refusal::Value); }
        let RateSummary { median, spread, .. } = rate;
        Ok(Phase { metric, median: Rounded::of(median).ok_or(Refusal::Value)?,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    KeptBack,
    /// Chosen to send, not sent: sharing is closed. This is no permission to
    /// send it later; that needs a new choice.
    ChosenSharingClosed,
}

impl Decision {
    pub fn key(self) -> &'static str {
        match self {
            Self::KeptBack => "kept-back",
            Self::ChosenSharingClosed => "chosen-sharing-closed",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decided {
    /// Order in this log only.
    pub number: i64,
    pub contribution: String,
    pub digest: String,
    pub decision: Decision,
}

pub struct ContributionLog {
    conn: Connection,
}

impl ContributionLog {
    /// Initializes an empty database; any other existing content is refused.
    pub fn open(mut conn: Connection) -> Result<Self, StoreError> {
        initialize_erasable(&mut conn, APP_ID, &[SCHEMA])?;
        Ok(Self { conn })
    }

    /// Only for a person who chose a way of sharing: under "no transmission"
    /// nothing is prepared for sending (ADR-011, section 3).
    pub fn decide(&mut self, preview: &Preview, decision: Decision) -> Result<(), StoreError> {
        self.conn.execute("INSERT INTO decision(contribution,digest,decision) VALUES(?1,?2,?3)",
            params![preview.text, preview.digest, decision.key()])?;
        Ok(())
    }

    /// Every decision, oldest first. Bytes that do not fit their digest are
    /// not shown as what the person decided about.
    pub fn list(&self) -> Result<Vec<Decided>, StoreError> {
        let entries = self.conn.prepare("SELECT number,contribution,digest,decision='kept-back' FROM decision ORDER BY number")?
            .query_map([], |r| Ok(Decided { number: r.get(0)?, contribution: r.get(1)?, digest: r.get(2)?,
                decision: if r.get(3)? { Decision::KeptBack } else { Decision::ChosenSharingClosed } }))?
            .collect::<Result<Vec<_>, _>>()?;
        let intact = |entry: &Decided| serde_json::from_str(&entry.contribution).ok()
            .and_then(|content| seal(&content).ok())
            .is_some_and(|sealed| (&sealed.text, &sealed.digest) == (&entry.contribution, &entry.digest));
        if entries.iter().all(intact) { Ok(entries) } else { Err(StoreError::InvalidRecord) }
    }

    /// One listed entry, or everything. Content and decision are compared
    /// because a number can be used again after its entry is deleted.
    pub fn delete(&mut self, entry: Option<&Decided>) -> Result<usize, StoreError> {
        Ok(self.conn.execute("DELETE FROM decision WHERE ?1 IS NULL OR (number=?1 AND digest=?2 AND decision=?3)",
            params![entry.map(|e| e.number), entry.map(|e| &e.digest), entry.map(|e| e.decision.key())])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experiment_record::tests::{open, record, session, Dir, DONE};
    use autoference_core::hardware::Class;
    use autoference_core::workload::executor::PhaseMeasurement;
    use autoference_core::workload::session::Outcome;
    use autoference_core::workload::{identity, Metric, Workload};

    /// The work of every kind that may be shared.
    fn alone() -> Vec<Workload> {
        reviewed::KINDS.into_iter().filter_map(|kind| if let Kind::Alone(work) = kind { Some(work) } else { None }).collect()
    }

    #[test]
    fn a_question_with_several_threads_or_kinds_of_work_is_not_shared() {
        let mut refused = 0;
        for kind in reviewed::KINDS.into_iter().filter(|kind| !matches!(kind, Kind::Alone(_))) {
            for entry in reviewed::candidates(kind) {
                let asked = RecordedAttempt { question: reviewed::question(&entry).unwrap(), ..attempt(Workload::MemoryAccess) };
                assert_eq!(preview(&asked).unwrap_err(), Refusal::NotReviewed, "{kind:?}");
                refused += 1;
            }
        }
        assert_eq!((refused, Refusal::NotReviewed.key()), (4 + 5 + 6, "not-reviewed"));
    }

    /// An invented complete attempt at the first question of this kind.
    fn attempt(kind: Workload) -> RecordedAttempt {
        let entry = &reviewed::candidates(Kind::Alone(kind))[0];
        let memory = matches!(kind, Workload::CacheAccess | Workload::MemoryAccess);
        let metric = if memory { "byte-rate" } else { "correct-work-rate" };
        RecordedAttempt { session: 1, number: 1, day: "2026-01-01".into(), engine: engine_version(),
            question: reviewed::question(entry).unwrap(), scenario: "a".repeat(64), replicate: 0,
            reason: "never-measured".into(), reason_value: None, outcome: "complete".into(), cause: None,
            used_ms: Some(5), class: None, readable: true, phases: vec![RecordedPhase {
                workload: identity::workload_id(kind).unwrap().into(), metric: Some(metric.into()),
                rate: Some(RateSummary { median: 183_400_000.0, minimum: 180_000_000.0, spread: 9_000_000.0 }),
                repetitions: Some(5) }] }
    }

    fn changed(change: impl FnOnce(&mut RecordedAttempt)) -> Result<Preview, Refusal> {
        let mut attempt = attempt(Workload::CpuInteger);
        change(&mut attempt);
        preview(&attempt)
    }

    fn with_outcome(outcome: &str, cause: &str) -> Result<Preview, Refusal> {
        changed(|a| {
            (a.outcome, a.cause) = (outcome.into(), Some(cause.into()));
            a.phases[0].rate = None;
        })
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
        let question = reviewed::question(&reviewed::candidates(Kind::Alone(Workload::CpuInteger))[0]).unwrap();
        let preview = changed(|_| ()).unwrap();
        assert_eq!(preview.text(), format!("{{\"engine\":\"{}\",\"outcome\":\"complete\",\
            \"phases\":[{{\"median\":180000000,\"metric\":\"correct-work-rate\",\"spread\":\"within-12-percent\"}}],\
            \"question\":\"{question}\",\"schema\":\"workload-contribution-v1\"}}", engine_version()));
        let content: Value = serde_json::from_str(preview.text()).unwrap();
        assert_eq!(Some(preview.digest().to_owned()), digest(&content));
        let other = changed(|a| a.phases[0].rate.as_mut().unwrap().median = 188_000_000.0).unwrap();
        assert_ne!(other.digest(), preview.digest());
    }

    #[test]
    fn every_kind_has_exactly_the_reviewed_fields() {
        let mut reviewed: Vec<_> = FIELDS.iter().map(|(field, need)| {
            assert!(!need.is_empty());
            field.to_string()
        }).collect();
        reviewed.sort();
        for kind in alone() {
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
        assert!(!expected.as_ref().unwrap().text().contains("repetitions"));
        let edits: [fn(&mut RecordedAttempt); 11] = [
            |a| a.class = Some(Class { isa: "x86_64".into(), cores: 82, threads: 83, memory_gib: 84 }),
            |a| a.session = 77, |a| a.number = 78,
            |a| a.day = "2031-12-30".into(), |a| a.scenario = "b".repeat(64), |a| a.replicate = 79,
            |a| a.reason = "replication".into(), |a| a.reason_value = Some(80.0), |a| a.used_ms = Some(81),
            |a| a.cause = Some("missing-cpu-temperature".into()),
            |a| a.phases[0].rate.as_mut().unwrap().minimum = 178_000_000.0];
        for (index, edit) in edits.into_iter().enumerate() {
            assert_eq!(changed(edit), expected, "edit {index}");
        }
    }

    #[test]
    fn a_negative_result_gives_its_outcome_without_a_cause() {
        let failed = |cause: &str| with_outcome("failed", cause);
        let expected = failed("allocation").unwrap();
        for cause in ["repetitions", "unsupported", "overlap", "plan"] {
            assert_eq!(failed(cause).as_ref(), Ok(&expected), "{cause}");
        }
        for (preview, outcome) in [(expected, "failed"), (failed("incorrect-output").unwrap(), "wrong-output")] {
            let content: Value = serde_json::from_str(preview.text()).unwrap();
            assert_eq!((&content["outcome"], &content["phases"]), (&json!(outcome), &json!([])));
        }
        assert_eq!(failed("over-ceiling"), Err(Refusal::OwnLimit));
        assert_eq!(Refusal::OwnLimit.key(), "own-limit");
        let slow = with_outcome("stopped", "deadline").unwrap();
        assert!(slow.text().contains("\"outcome\":\"over-time\",\"phases\":[]"), "{}", slow.text());
        for outside in ["person", "cpu-temperature", "memory-pressure", "controller-lost", "protocol-fault"] {
            assert_eq!(with_outcome("stopped", outside), Err(Refusal::NotFinished), "{outside}");
        }
    }

    #[test]
    fn what_is_no_finished_and_comparable_result_is_refused() {
        type Edit = fn(&mut RecordedAttempt);
        let cases: [(Edit, Refusal, &str); 11] = [
            (|a| a.readable = false, Refusal::Unreadable, "unclear"),
            (|a| a.used_ms = None, Refusal::Unreadable, "unclear"),
            (|a| a.outcome = "stopped".into(), Refusal::NotFinished, "no-result"),
            (|a| a.outcome = "interrupted".into(), Refusal::NotFinished, "no-result"),
            (|a| a.outcome = "running".into(), Refusal::NotFinished, "no-result"),
            (|a| a.outcome = "unmeasured".into(), Refusal::Unmeasured, "no-result"),
            (|a| a.phases[0].rate = None, Refusal::Unmeasured, "no-result"),
            (|a| a.engine = "0.0.1+workload-scenario-content-v1".into(), Refusal::OtherEngine, "other-version"),
            (|a| a.question = "c".repeat(64), Refusal::UnknownWork, "unclear"),
            (|a| a.phases[0].workload = "memory-access".into(), Refusal::UnknownWork, "unclear"),
            (|a| a.phases[0].metric = Some("a private name".into()), Refusal::UnknownWork, "unclear"),
        ];
        for (index, (edit, refusal, key)) in cases.into_iter().enumerate() {
            assert_eq!((changed(edit), refusal.key()), (Err(refusal), key), "case {index}");
        }
        assert_eq!(changed(|a| a.phases.push(a.phases[0].clone())), Err(Refusal::UnknownWork));
        assert_eq!(changed(|a| a.phases.clear()), Err(Refusal::UnknownWork));
        assert_eq!(changed(|a| a.phases[0].rate.as_mut().unwrap().minimum = 1.0), Err(Refusal::Value));
        for count in [None, Some(1), Some(82)] {
            assert_eq!(changed(|a| a.phases[0].repetitions = count), Err(Refusal::Value));
        }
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
        let rounded = with_rate(104.0, 12.4).unwrap();
        assert_eq!((&rounded["median"], &rounded["spread"]), (&json!(100), &json!("within-12-percent")),
            "judged by the exact median, as the engine does");
    }

    /// An invented complete result for work that is on the reviewed list.
    fn result(phase: &autoference_core::workload::Phase) -> Outcome {
        let memory = matches!(phase.workload, Workload::CacheAccess | Workload::MemoryAccess);
        Outcome::Complete(vec![PhaseMeasurement { phase_index: 0, correct_units: phase.max_units, repetitions: REPETITIONS,
            metric: if memory { Metric::BytesPerSecond } else { Metric::CorrectWorkPerSecond },
            first_pass_ns: Some(1),
            rate: Some(RateSummary { median: 5000.0, minimum: 4900.0, spread: 200.0 }) }])
    }

    #[test]
    fn a_recorded_attempt_at_every_reviewed_question_has_a_preview() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let entries: Vec<_> = alone().into_iter().flat_map(|kind| reviewed::candidates(Kind::Alone(kind))).collect();
        let runs = entries.len() as u32;
        record(&mut store, &session(&entries, &[], runs, DONE,
            |run| result(&run.scenario.manifest().phases[0]))).unwrap();
        let previews: std::collections::BTreeSet<_> = store.newest(None, 99).unwrap().iter()
            .map(|attempt| preview(attempt).unwrap().digest).collect();
        assert_eq!(previews.len(), entries.len());
    }

    fn log(dir: &Dir) -> ContributionLog {
        ContributionLog::open(Connection::open(dir.file()).unwrap()).unwrap()
    }

    #[test]
    fn the_log_keeps_the_previewed_bytes_and_the_decision_and_nothing_else() {
        let dir = Dir::new();
        let (one, other) = (changed(|_| ()).unwrap(), with_outcome("failed", "allocation").unwrap());
        log(&dir).decide(&one, Decision::KeptBack).unwrap();
        log(&dir).decide(&other, Decision::ChosenSharingClosed).unwrap();
        let entry = |number, preview: &Preview, decision| Decided { number, decision,
            contribution: preview.text().into(), digest: preview.digest().into() };
        assert_eq!(log(&dir).list().unwrap(), [entry(1, &one, Decision::KeptBack),
            entry(2, &other, Decision::ChosenSharingClosed)]);
        let log = log(&dir);
        let columns: Vec<String> = log.conn.prepare("SELECT name FROM pragma_table_info('decision')").unwrap()
            .query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(columns, ["number", "contribution", "digest", "decision"]);
        log.conn.execute("UPDATE decision SET contribution=replace(contribution,'failed','complete')", []).unwrap();
        assert_eq!(log.list(), Err(StoreError::InvalidRecord), "changed bytes are not shown");
        for sent in ["sent", "chosen", "automatic", ""] {
            assert!(log.conn.execute("UPDATE decision SET decision=?1", [sent]).is_err(), "{sent}");
        }
    }

    #[test]
    fn the_person_can_delete_one_entry_or_everything_and_the_text_is_gone() {
        let dir = Dir::new();
        let (one, other) = (changed(|_| ()).unwrap(), with_outcome("failed", "allocation").unwrap());
        let mut log = log(&dir);
        for preview in [&one, &other] { log.decide(preview, Decision::KeptBack).unwrap(); }
        let last = log.list().unwrap().pop().unwrap();
        assert_eq!(log.delete(Some(&last)), Ok(1));
        log.decide(&one, Decision::KeptBack).unwrap();
        assert_eq!(log.list().unwrap()[1].number, last.number, "the number is used again");
        assert_eq!(log.delete(Some(&last)), Ok(0), "an old entry does not delete the new one");
        let kept = log.list().unwrap().pop().unwrap();
        assert_eq!(log.delete(Some(&kept)), Ok(1));
        log.decide(&one, Decision::ChosenSharingClosed).unwrap();
        assert_eq!(log.delete(Some(&kept)), Ok(0), "nor one with another decision about the same content");
        assert_eq!(log.delete(None), Ok(2));
        assert_eq!(log.list(), Ok(vec![]));
        let files: Vec<u8> = std::fs::read_dir(dir.file().parent().unwrap()).unwrap()
            .flat_map(|file| std::fs::read(file.unwrap().path()).unwrap()).collect();
        for text in [one.text(), other.text()] {
            assert!(!files.windows(text.len()).any(|found| found == text.as_bytes()));
        }
    }
}
