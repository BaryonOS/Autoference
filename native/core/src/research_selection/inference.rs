//! Prospective CPU v6 search adapter. Uses F's canonical projection and
//! O07.1's protected selector; does not execute, qualify or activate profiles.
//! Candidate generation (`cpu_screen_pool`) and selection (`select_cpu_screen`)
//! are separate steps that share one compatibility gate.
use super::{Budget, Candidate, Cost, Domain, ObjectiveScope, Parameter, Bounds,
    Setting, Settings, SelectionKind, MAX_ATTEMPTS, MAX_CANDIDATES};
use autoference_contracts::{local_exploration_key, normalize_configuration,
    project_configuration,
    historical_learning::compatible::{verify_current_cpu, CpuArtifacts}};
use serde_json::{json, Map, Value};
use std::{collections::{BTreeMap, BTreeSet}, time::Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenCandidate {
    pub configuration: Value,
    pub cost: Option<Cost>,
}

/// A trusted local caller must establish complete attempted configurations
/// (including unsuccessful attempts). Positive historical rows alone are
/// insufficient. This declaration is not storage or provenance authority.
pub enum AttemptHistory<'a> {
    Complete(&'a [Value]),
    Incomplete,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenChoice {
    pub local_key: String,
    pub configuration: Value,
    pub estimated_upper_cost: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    IncompleteHistory,
    Incompatible,
    InvalidConfiguration,
    AmbiguousCandidate,
    Limit,
    Deadline,
}

const CORE: &[&str] = &["affinity", "threads", "threads_batch", "batch", "ubatch",
    "gpu_layers", "kv_offload"];
const NEUTRAL: &[&str] = &["cpu_moe", "host_buffer", "moe_cache", "n_cpu_moe"];
/// The CPU screen fields that generation draws; the others are pinned.
const DRAWN: &[&str] = &["affinity", "threads", "threads_batch", "batch", "ubatch"];
/// Draws per requested candidate before generation stops short.
const MAX_DRAWS_PER_CANDIDATE: usize = 64;

pub(super) fn supported(field: &str) -> bool {
    CORE.contains(&field) || NEUTRAL.contains(&field)
}

pub(super) fn supported_space(meta: &Value) -> bool {
    meta["search_space"].as_object().is_some_and(|space|
        CORE.iter().all(|k| space.contains_key(*k)) && space.keys().all(|k| supported(k)))
}

pub(super) fn effective(meta: &Value, config: &Value, objective: &str)
    -> Result<(String, Value), Refusal>
{
    let fields = config.as_object().ok_or(Refusal::InvalidConfiguration)?;
    if fields.len() > CORE.len() + NEUTRAL.len()
        || !fields.iter().all(|(k, v)| supported(k)
            && (v.is_boolean() || v.as_i64().is_some()
                || v.as_str().is_some_and(|s| s.len() <= 128)))
        || config["gpu_layers"].as_i64() != Some(0)
        || config["kv_offload"].as_bool() != Some(false)
        || ["batch", "ubatch"].iter().any(|k|
            !config[*k].as_i64().is_some_and(|v| v > 0))
    {
        return Err(Refusal::InvalidConfiguration);
    }
    let projected = project_configuration(config, &meta["search_space"],
        &meta["numeric_bounds"], &meta["hardware"])
        .ok_or(Refusal::InvalidConfiguration)?;
    let key = local_exploration_key(meta, &projected, &meta["search_space"],
        &meta["numeric_bounds"], &meta["hardware"], objective)
        .ok_or(Refusal::InvalidConfiguration)?;
    Ok((key, projected))
}

fn cell_settings(key: &str) -> Option<Settings> {
    let digest = key.strip_prefix("local-exploration-v1:")?;
    Some(BTreeMap::from([("cell".into(), Setting::Choice(digest.into()))]))
}

/// Compatibility gate shared by generation and selection: a complete bounded
/// attempt history, the verified current manifest and artifacts, a search space
/// limited to the supported CPU screen fields and the v6 cold screen scope.
/// Returns the parsed manifest and the local keys of all attempted cells.
pub(super) fn admit(
    metadata: &str,
    observed: &CpuArtifacts<'_>,
    scope: &ObjectiveScope,
    history: AttemptHistory<'_>,
    requested: usize,
    deadline: Instant,
) -> Result<(Value, BTreeSet<String>), Refusal> {
    if Instant::now() >= deadline { return Err(Refusal::Deadline); }
    let AttemptHistory::Complete(attempts) = history else {
        return Err(Refusal::IncompleteHistory);
    };
    if attempts.len() > MAX_ATTEMPTS || requested > MAX_CANDIDATES {
        return Err(Refusal::Limit);
    }
    verify_current_cpu(metadata, observed).map_err(|_| Refusal::Incompatible)?;
    let meta: Value = serde_json::from_str(metadata).map_err(|_| Refusal::Incompatible)?;
    if !supported_space(&meta)
        || scope.domain != "inference"
        || scope.workload != "v6-cold-screen-512-64"
        || meta["protocol"].as_str() != Some(scope.protocol.as_str())
        || !matches!(scope.objective.as_str(), "gen" | "prefill" | "combined")
    {
        return Err(Refusal::Incompatible);
    }

    let mut attempted = BTreeSet::new();
    for config in attempts {
        if Instant::now() >= deadline { return Err(Refusal::Deadline); }
        attempted.insert(effective(&meta, config, &scope.objective)?.0);
    }
    Ok((meta, attempted))
}

/// One value on the `[lo, hi, step]` grid of a verified domain.
fn grid(bound: &Value, state: &mut u64) -> Option<Value> {
    let (lo, hi, step) = (bound[0].as_i64()?, bound[1].as_i64()?, bound[2].as_i64()?);
    if step <= 0 || hi < lo { return None; }
    let cells = ((i128::from(hi) - i128::from(lo)) / i128::from(step)) as u128 + 1;
    let index = (u128::from(super::next_random(state)) % cells) as i128;
    Some(json!(i64::try_from(i128::from(lo) + index * i128::from(step)).ok()?))
}

/// Generate up to `count` distinct, unattempted canonical CPU screen
/// configurations. Each draw takes the drawn fields independently from their `[lo, hi, step]` grid
/// where the manifest records one and otherwise from their recorded levels,
/// pins the CPU cell, applies the contracts normalizer and keeps the result
/// only if the canonical projection accepts it under the same checks as
/// selection. As in the Python reference, a thread count above the size of the
/// drawn affinity becomes that size, which need not be a recorded level.
/// Results are deduplicated by exact local key against the complete attempt
/// history and earlier draws, and returned in draw order for a given seed.
/// At most `MAX_DRAWS_PER_CANDIDATE` draws are made per requested candidate;
/// a shorter result means that budget found no further cell and is not proof
/// that the domain is exhausted. A domain in which no draw is a canonical CPU
/// configuration is refused. Reaching the deadline discards the partial pool.
/// Projected configurations only: no cost,
/// prediction, baseline, guided proposal, selection, execution or persistence.
/// The draw sequence is native and is not the Python engine's sequence.
pub fn cpu_screen_pool(
    metadata: &str,
    observed: &CpuArtifacts<'_>,
    scope: &ObjectiveScope,
    history: AttemptHistory<'_>,
    count: usize,
    seed: u64,
    deadline: Instant,
) -> Result<Vec<Value>, Refusal> {
    let (meta, mut seen) = admit(metadata, observed, scope, history, count, deadline)?;
    let space = meta["search_space"].as_object().ok_or(Refusal::Incompatible)?;
    let mut state = seed;
    let mut canonical = false;
    let mut pool = Vec::new();
    for _ in 0..count * MAX_DRAWS_PER_CANDIDATE {
        if pool.len() == count { break; }
        if Instant::now() >= deadline { return Err(Refusal::Deadline); }
        let mut draw = Map::new();
        // Fixed field order keeps the sequence independent of map ordering.
        for field in CORE.iter().chain(NEUTRAL) {
            let Some(levels) = space.get(*field).and_then(Value::as_array)
                .filter(|levels| !levels.is_empty()) else { continue; };
            let value = if !DRAWN.contains(field) {
                // The normalizer pins the remaining fields of a CPU cell.
                if *field == "gpu_layers" { json!(0) } else { levels[0].clone() }
            } else if let Some(bound) = meta["numeric_bounds"].get(*field) {
                grid(bound, &mut state).ok_or(Refusal::Incompatible)?
            } else {
                levels[(super::next_random(&mut state) % levels.len() as u64) as usize].clone()
            };
            draw.insert((*field).to_owned(), value);
        }
        let Some(normal) = normalize_configuration(&Value::Object(draw), &meta["hardware"])
            else { continue; };
        let Ok((key, projected)) = effective(&meta, &normal, &scope.objective)
            else { continue; };
        canonical = true;
        if seen.insert(key) { pool.push(projected); }
    }
    if Instant::now() >= deadline { return Err(Refusal::Deadline); }
    if count > 0 && !canonical { return Err(Refusal::Incompatible); }
    Ok(pool)
}

/// Select bounded, protected exploration only, from explicitly supplied
/// canonical CPU screen candidates. No implicit reuse, guessed bounds,
/// predicted measurements, baseline qualification or runtime admission.
/// The shared selector accounts for estimated costs, not actual elapsed time.
/// A complete current attempt snapshot and reviewed domain remain prerequisites
/// for calling this in a real optimization session.
pub fn select_cpu_screen(
    metadata: &str,
    observed: &CpuArtifacts<'_>,
    scope: &ObjectiveScope,
    history: AttemptHistory<'_>,
    candidates: &[ScreenCandidate],
    budget: &Budget,
    seed: u64,
    deadline: Instant,
) -> Result<Vec<ScreenChoice>, Refusal> {
    let (meta, attempted) = admit(metadata, observed, scope, history, candidates.len(), deadline)?;
    select_admitted(&meta, scope, &attempted, candidates, budget, seed, deadline)
}

pub(super) fn select_admitted(
    meta: &Value, scope: &ObjectiveScope, attempted: &BTreeSet<String>,
    candidates: &[ScreenCandidate], budget: &Budget, seed: u64, deadline: Instant,
) -> Result<Vec<ScreenChoice>, Refusal> {
    let mut pool = BTreeMap::<String, (Value, Option<Cost>)>::new();
    for candidate in candidates {
        if Instant::now() >= deadline { return Err(Refusal::Deadline); }
        let (key, config) = effective(meta, &candidate.configuration, &scope.objective)?;
        let item = (config, candidate.cost.clone());
        if let Some(prior) = pool.get(&key) {
            if prior != &item { return Err(Refusal::AmbiguousCandidate); }
        } else {
            pool.insert(key, item);
        }
    }
    // Projected v6 identities already encode effective settings. Use those
    // exact local keys as choices, not a second parameter normalization scheme.
    // Attempts outside the supplied pool remain recorded by the caller.
    let mut levels = Vec::new();
    let mut options = Vec::new();
    let mut excluded = Vec::new();
    for (key, (_, cost)) in &pool {
        let settings = cell_settings(key).ok_or(Refusal::InvalidConfiguration)?;
        let Some(Setting::Choice(digest)) = settings.get("cell") else {
            return Err(Refusal::InvalidConfiguration);
        };
        levels.push(digest.clone());
        if attempted.contains(key) { excluded.push(settings.clone()); }
        options.push(Candidate { settings, cost: cost.clone(), prediction: None });
    }
    // Empty pools still pass through shared budget and scope validation.
    if levels.is_empty() { levels.push("empty".into()); }
    let domain = Domain::new(vec![Parameter { name: "cell".into(),
        bounds: Bounds::Choices(levels), when: vec![] }]).ok_or(Refusal::Limit)?;
    let choices = super::select(&domain, scope, &options, &excluded, budget, seed)
        .ok_or(Refusal::Incompatible)?;
    let mut result = Vec::with_capacity(choices.len());
    for choice in choices {
        if choice.kind != SelectionKind::ProtectedExploration {
            return Err(Refusal::Incompatible);
        }
        let Some(Setting::Choice(digest)) = choice.settings.get("cell") else {
            return Err(Refusal::InvalidConfiguration);
        };
        let local_key = format!("local-exploration-v1:{digest}");
        let (configuration, _) = pool.remove(&local_key).ok_or(Refusal::InvalidConfiguration)?;
        result.push(ScreenChoice { local_key, configuration,
            estimated_upper_cost: choice.estimated_upper_cost });
    }
    if Instant::now() >= deadline { return Err(Refusal::Deadline); }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research_selection::{Direction, Metric};
    use autoference_contracts::measurement_identity;
    use serde_json::json;
    use std::time::Duration;

    fn config(batch: i64) -> Value {
        json!({"affinity":"all","threads":2,"threads_batch":2,
            "batch":batch,"ubatch":32,"gpu_layers":0,"kv_offload":false})
    }

    fn metadata() -> Value {
        let mut meta = json!({
            "version":"0.1.9","signature":"d".repeat(64),"session_id":"local-run",
            "mode":"adaptive","protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
            "kv_cache":"q8_0","context":524288,"server_sha256":"a".repeat(64),
            "server_version":"fixture-engine","model":{"sha256":"b".repeat(64)},
            "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
                "affinity":{"all":[0,1,2]},"cores":[[0],[1],[2]],"l3":[]},
            "platform_inventory":{"kernel":"fixture","os_release":"fixture","cmake_options":{}},
            "initial_telemetry":{"mem_total":68719476736u64,"gpus":[]},
            "safe_gpu":null,"runtime_evidence_logging":{"level":4},
            "search_space":{"affinity":["all"],"threads":[2],"threads_batch":[2],
                "batch":[64,128,256,512],"ubatch":[32],"gpu_layers":[0],"kv_offload":[false]},
            "numeric_bounds":{}
        });
        meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
        meta
    }

    fn scope() -> ObjectiveScope {
        ObjectiveScope { domain: "inference".into(),
            workload: "v6-cold-screen-512-64".into(),
            protocol: "native-sse-cold512-gen64-v6-evidence-log4-q8_0".into(),
            objective: "gen".into(),
            metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
                direction: Direction::Maximize, limit: None }] }
    }

    fn candidate(configuration: Value, upper: u64) -> ScreenCandidate {
        ScreenCandidate { configuration, cost: Some(Cost { unit: "ms".into(), upper }) }
    }

    fn run(meta: &Value, history: AttemptHistory<'_>, candidates: &[ScreenCandidate],
        budget: &Budget) -> Result<Vec<ScreenChoice>, Refusal> {
        select_cpu_screen(&meta.to_string(), &CpuArtifacts {
            model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
            context_capacity: 524288, kv_precision: "q8_0",
        }, &scope(), history, candidates, budget, 17,
            Instant::now() + Duration::from_secs(5))
    }

    fn budget() -> Budget {
        Budget { unit: "ms".into(), total: 10, protected: 2, max_choices: 4 }
    }

    fn domain(space: Value, bounds: Value) -> Value {
        let mut meta = metadata();
        meta["search_space"] = space;
        meta["numeric_bounds"] = bounds;
        meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
        meta
    }

    // 648 canonical cells: thread level 8 exceeds the three-CPU affinity and
    // the batch and ubatch grids are wider than their two recorded levels.
    fn wide() -> Value {
        domain(json!({"affinity":["all"],"threads":[1,2,3,8],"threads_batch":[1,2,3],
            "batch":[64,512],"ubatch":[32,64],"gpu_layers":[0],"kv_offload":[false],
            "cpu_moe":[false],"host_buffer":[true]}),
            json!({"batch":[64,512,64],"ubatch":[32,512,32]}))
    }

    fn pool_until(meta: &Value, history: AttemptHistory<'_>, count: usize, seed: u64,
        deadline: Instant) -> Result<Vec<Value>, Refusal> {
        cpu_screen_pool(&meta.to_string(), &CpuArtifacts {
            model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
            context_capacity: 524288, kv_precision: "q8_0",
        }, &scope(), history, count, seed, deadline)
    }

    fn pool(meta: &Value, history: AttemptHistory<'_>, count: usize, seed: u64)
        -> Result<Vec<Value>, Refusal> {
        pool_until(meta, history, count, seed, Instant::now() + Duration::from_secs(5))
    }

    fn keys(meta: &Value, pool: &[Value]) -> BTreeSet<String> {
        pool.iter().map(|c| local_exploration_key(meta, c, &meta["search_space"],
            &meta["numeric_bounds"], &meta["hardware"], "gen").unwrap()).collect()
    }

    #[test]
    fn pool_is_reproducible_distinct_and_on_the_recorded_grid() {
        let meta = wide();
        let first = pool(&meta, AttemptHistory::Complete(&[]), 8, 17).unwrap();
        assert_eq!(first.len(), 8);
        assert_eq!(first, pool(&meta, AttemptHistory::Complete(&[]), 8, 17).unwrap());
        assert_ne!(first, pool(&meta, AttemptHistory::Complete(&[]), 8, 18).unwrap());
        let large = pool(&meta, AttemptHistory::Complete(&[]), 64, 17).unwrap();
        assert_eq!(large.len(), 64);
        assert_eq!(keys(&meta, &large).len(), 64);
        let mut batches = BTreeSet::new();
        for c in &large {
            let (batch, ubatch) = (c["batch"].as_i64().unwrap(), c["ubatch"].as_i64().unwrap());
            assert!((64..=512).contains(&batch) && batch % 64 == 0, "{c}");
            assert!((32..=batch).contains(&ubatch) && ubatch % 32 == 0, "{c}");
            assert!((1..=3).contains(&c["threads"].as_i64().unwrap()), "{c}");
            assert_eq!((&c["gpu_layers"], &c["kv_offload"], &c["cpu_moe"], &c["host_buffer"]),
                (&json!(0), &json!(false), &json!(false), &json!(true)));
            batches.insert(batch);
        }
        // Only the grid, not the two recorded levels, reaches interior values.
        assert!(batches.iter().any(|batch| ![64, 512].contains(batch)));
    }

    #[test]
    fn pool_excludes_all_attempts_and_feeds_selection_unchanged() {
        let meta = wide();
        let attempts = pool(&meta, AttemptHistory::Complete(&[]), 8, 17).unwrap();
        let fresh = pool(&meta, AttemptHistory::Complete(&attempts), 8, 17).unwrap();
        assert_eq!(fresh.len(), 8);
        assert!(keys(&meta, &fresh).is_disjoint(&keys(&meta, &attempts)));
        for c in &fresh {
            assert_eq!(effective(&meta, c, "gen").unwrap().1, *c);
        }
        let candidates: Vec<_> = fresh.iter().map(|c| candidate(c.clone(), 1)).collect();
        let chosen = run(&meta, AttemptHistory::Complete(&attempts), &candidates, &budget()).unwrap();
        assert_eq!(chosen.len(), 2);
        for choice in chosen {
            assert!(fresh.contains(&choice.configuration));
        }
    }

    #[test]
    fn pool_caps_threads_at_the_affinity_size() {
        let meta = domain(json!({"affinity":["all"],"threads":[8],"threads_batch":[8],
            "batch":[64],"ubatch":[32],"gpu_layers":[1,0],"kv_offload":[true,false]}), json!({}));
        let pool = pool(&meta, AttemptHistory::Complete(&[]), 4, 17).unwrap();
        assert_eq!(pool.len(), 1);
        assert_eq!((&pool[0]["threads"], &pool[0]["threads_batch"]), (&json!(3), &json!(3)));
        assert_eq!((&pool[0]["gpu_layers"], &pool[0]["kv_offload"]), (&json!(0), &json!(false)));
    }

    #[test]
    fn pool_sequence_is_pinned_across_builds() {
        let batches: Vec<_> = pool(&metadata(), AttemptHistory::Complete(&[]), 4, 17).unwrap()
            .iter().map(|c| c["batch"].as_i64().unwrap()).collect();
        assert_eq!(batches, [512, 256, 128, 64]);
    }

    #[test]
    fn pool_returns_each_cell_of_a_tiny_domain_once_then_stops() {
        let meta = metadata();
        let batches = |pool: &[Value]| -> Vec<i64> {
            let mut batches: Vec<_> = pool.iter().map(|c| c["batch"].as_i64().unwrap()).collect();
            batches.sort_unstable();
            batches
        };
        let all = pool(&meta, AttemptHistory::Complete(&[]), 16, 17).unwrap();
        assert_eq!(batches(&all), [64, 128, 256, 512]);
        let attempts = [config(128), config(256)];
        assert_eq!(batches(&pool(&meta, AttemptHistory::Complete(&attempts), 16, 17).unwrap()),
            [64, 512]);
        assert_eq!(pool(&meta, AttemptHistory::Complete(&all), 16, 17), Ok(vec![]));
    }

    #[test]
    fn pool_refuses_incomplete_history_unsupported_domains_limits_and_deadline() {
        let meta = metadata();
        assert_eq!(pool(&meta, AttemptHistory::Incomplete, 1, 17), Err(Refusal::IncompleteHistory));
        assert_eq!(pool(&meta, AttemptHistory::Complete(&[]), MAX_CANDIDATES + 1, 17),
            Err(Refusal::Limit));
        assert_eq!(pool_until(&meta, AttemptHistory::Complete(&[]), 1, 17, Instant::now()),
            Err(Refusal::Deadline));
        // A zero count isolates the search-space check from the draws.
        assert_eq!(pool(&meta, AttemptHistory::Complete(&[]), 0, 17), Ok(vec![]));
        let mut missing = meta["search_space"].clone();
        missing.as_object_mut().unwrap().remove("affinity");
        assert_eq!(pool(&domain(missing, json!({})), AttemptHistory::Complete(&[]), 0, 17),
            Err(Refusal::Incompatible));
        let mut space = meta["search_space"].clone();
        space["flash"] = json!(["on"]);
        assert_eq!(pool(&domain(space, json!({})), AttemptHistory::Complete(&[]), 0, 17),
            Err(Refusal::Incompatible));
        // A domain without the CPU cell is refused, not reported as exhausted.
        let mut space = meta["search_space"].clone();
        space["gpu_layers"] = json!([1]);
        assert_eq!(pool(&domain(space, json!({})), AttemptHistory::Complete(&[]), 1, 17),
            Err(Refusal::Incompatible));
    }

    #[test]
    fn protected_reservations_exclude_prior_and_unsuccessful_attempts_before_selection() {
        use autoference_contracts::qualification::v6_workload::{required_requests, Phase};
        use crate::research_selection::fidelity::{FidelityBudget, Observation, Outcome, Refusal as Denied};
        let observed = CpuArtifacts { model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
            context_capacity: 524288, kv_precision: "q8_0" };
        let funds = Budget { unit: "ms".into(), total: 40_000, protected: 15_000, max_choices: 4 };
        let mut ledger = FidelityBudget::new(&metadata().to_string(), &observed, "gen", &funds,
            55_000, 5_000).unwrap();
        let pool = [64,128,256,512].map(|n| candidate(config(n), 5_000));
        let prior = [config(64)];
        let reserve = |ledger: &mut FidelityBudget, now| ledger.reserve_next_protected(
            &observed, &scope(), AttemptHistory::Complete(&prior), &pool, 17, now);
        assert!(matches!(ledger.reserve_next_protected(&observed, &scope(),
            AttemptHistory::Incomplete, &pool, 17, 0), Err(Denied::Scope)));
        let wrong = CpuArtifacts { context_capacity: 2048, ..observed };
        assert!(matches!(ledger.reserve_next_protected(&wrong, &scope(),
            AttemptHistory::Complete(&prior), &pool, 17, 0), Err(Denied::Scope)));
        assert!(ledger.reserve_next_protected(&observed, &scope(), AttemptHistory::Complete(&prior),
            &pool[..1], 17, 0).unwrap().is_none());
        let mut late = FidelityBudget::new(&metadata().to_string(), &observed, "gen", &funds,
            55_000, 5_000).unwrap();
        assert!(matches!(reserve(&mut late, 50_000), Err(Denied::Budget)));
        assert!(late.attempts().is_empty());
        let mut seen = BTreeSet::new();
        let mut now = 0;
        for (observation, expected) in [(Observation::Aborted, Outcome::Aborted),
            (Observation::Negative, Outcome::Negative), (Observation::Invalid, Outcome::Invalid)] {
            let (choice, ticket) = reserve(&mut ledger, now).unwrap().unwrap();
            assert_ne!(choice, prior[0]);
            assert!(seen.insert(ticket.local_key().to_owned()));
            assert_eq!(ticket.requests(), required_requests(Phase::Screen).as_slice());
            now = ticket.not_after_ms();
            assert!(matches!(reserve(&mut ledger, now), Err(Denied::Busy)));
            assert_eq!(ledger.finish(&ticket, now, observation, true), Ok(expected));
            assert!(matches!(ledger.reserve_final(&choice, &Cost {unit:"ms".into(), upper:1}, now),
                Err(Denied::ScreenRequired)));
        }
        assert!(matches!(reserve(&mut ledger, now), Err(Denied::Budget)));
        assert_eq!(ledger.attempts().len(), 3);
    }

    #[test]
    fn exact_v6_keys_deduplicate_neutral_aliases_and_all_attempts() {
        let meta = metadata();
        let mut alias = config(64);
        alias["cpu_moe"] = json!(false);
        alias["host_buffer"] = json!(true);
        let mut candidates = vec![candidate(config(64), 1), candidate(alias, 1),
            candidate(config(128), 1), candidate(config(256), 1),
            candidate(config(512), 1)];
        // All attempts, regardless of outcome, must be excluded.
        let attempts = [config(128), config(256)];
        let chosen = run(&meta, AttemptHistory::Complete(&attempts), &candidates, &budget()).unwrap();
        candidates.reverse();
        assert_eq!(chosen, run(&meta, AttemptHistory::Complete(&attempts), &candidates, &budget()).unwrap());
        assert_eq!(chosen.len(), 2);
        for choice in chosen {
            assert!(!attempts.contains(&choice.configuration));
            assert_eq!(Some(choice.local_key), local_exploration_key(&meta,
                &choice.configuration, &meta["search_space"], &meta["numeric_bounds"],
                &meta["hardware"], "gen"));
        }
    }

    #[test]
    fn refuses_incomplete_history_unknown_fields_and_conflicting_aliases() {
        let meta = metadata();
        let c = candidate(config(64), 1);
        assert_eq!(run(&meta, AttemptHistory::Incomplete, &[c.clone()], &budget()),
            Err(Refusal::IncompleteHistory));
        let mut unknown = config(128);
        unknown["unknown"] = json!(true);
        assert_eq!(run(&meta, AttemptHistory::Complete(&[]),
            &[candidate(unknown.clone(), 1)], &budget()), Err(Refusal::InvalidConfiguration));
        assert_eq!(run(&meta, AttemptHistory::Complete(&[unknown]), &[c.clone()], &budget()),
            Err(Refusal::InvalidConfiguration));
        assert_eq!(run(&meta, AttemptHistory::Complete(&[]), &[c, candidate(config(64), 2)], &budget()),
            Err(Refusal::AmbiguousCandidate));
    }

    #[test]
    fn rejects_noncanonical_interactions_and_never_spends_guided_budget() {
        let meta = metadata();
        let mut invalid = config(64);
        invalid["ubatch"] = json!(128);
        assert_eq!(run(&meta, AttemptHistory::Complete(&[]), &[candidate(invalid, 1)], &budget()),
            Err(Refusal::InvalidConfiguration));
        let mut gpu = config(64);
        gpu["gpu_layers"] = json!(1);
        assert_eq!(run(&meta, AttemptHistory::Complete(&[]), &[candidate(gpu, 1)], &budget()),
            Err(Refusal::InvalidConfiguration));
        let mut unknown_cost = candidate(config(128), 1);
        unknown_cost.cost = None;
        assert!(run(&meta, AttemptHistory::Complete(&[]),
            &[candidate(config(64), 3), unknown_cost], &budget()).unwrap().is_empty());
        let mut stale = meta;
        stale["measurement_identity"]["signature"] = json!("0".repeat(64));
        assert_eq!(run(&stale, AttemptHistory::Complete(&[]), &[], &budget()),
            Err(Refusal::Incompatible));
    }
}
