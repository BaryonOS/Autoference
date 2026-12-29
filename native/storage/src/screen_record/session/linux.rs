//! Local CPU campaign inputs. The raw manifest belongs only in the private engine ledger.
use super::*;
use crate::{reference_run::{model_selection, Handover, ReferenceSelection},
    runtime_trust::{RuntimeTrustStore, MAX_RUNTIME_BYTES, STORE_FILE}};
use autoference_core::{digest, hardware::cpu_reserve::{self, CpuLayout},
    research_selection::fidelity::measurement_identity, runtime::{trust::{check_private_folder, RuntimeClosure}, REFERENCE_CONTEXT},
    thread_settings};
use std::os::fd::AsRawFd;

mod platform;

pub struct CpuPlan<'a> {
    selection: &'a ReferenceSelection,
    held: Handover<'a>,
    binary: String,
    meta: Value,
    cells: Vec<Value>,
}

fn inspect(held: &Handover, selection: &ReferenceSelection, deadline: Instant, cancel: &AtomicBool) -> Option<String> {
    check_private_folder(held.state).ok()?;
    let runtime = held.runtime;
    let closure = RuntimeClosure::inspect(runtime.directory.try_clone().ok()?, &runtime.executable,
        MAX_RUNTIME_BYTES, deadline, cancel).ok()?;
    if closure.identity() != selection.runtime_identity { return None; }
    let binary = closure.executable_sha256().to_owned();
    let state = format!("/proc/self/fd/{}", held.state.as_raw_fd());
    let store = RuntimeTrustStore::open_at(&Path::new(&state).join(STORE_FILE)).ok()?;
    closure.trust(&store).ok()?;
    drop(store);
    let model = model_selection(held.model).ok()?.observe(deadline, cancel).ok()?;
    (model.identity.model_sha256 == selection.model_sha256).then_some(binary)
}

pub(super) fn manifest(id: &str, selection: &ReferenceSelection, binary: &str, layout: CpuLayout,
    (cpu, platform, telemetry): (String, Value, Value)) -> Option<(Value, Vec<Value>)>
{
    let reserve = layout.reserve;
    let settings = thread_settings::candidates(reserve.physical, reserve.all.len().try_into().ok()?);
    let cells: Vec<_> = settings.iter().map(|t| json!({"affinity":"all","threads":t.generation,
        "threads_batch":t.prompt,"batch":256,"ubatch":64,"gpu_layers":0,"kv_offload":false})).collect();
    let mut domain = json!({});
    for key in cells.first()?.as_object()?.keys() {
        let mut values = Vec::new();
        for cell in &cells {
            if !values.contains(&cell[key]) { values.push(cell[key].clone()); }
        }
        domain[key] = Value::Array(values);
    }
    let caches: Vec<_> = layout.l3.iter().map(|(cpus,size)| json!({"cpus":cpus,"size":size})).collect();
    // Identify the entire inspected build without running --version or claiming an upstream revision.
    let mut meta = json!({
        "version":"0.1.9","session_id":id,"mode":"adaptive",
        "protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
        "kv_cache":"q8_0","context":REFERENCE_CONTEXT,"server_sha256":binary,
        "server_version":format!("native-closure-sha256:{}",selection.runtime_identity),
        "model":{"sha256":selection.model_sha256},
        "hardware":{"cpuinfo":cpu,"affinity":{"all":reserve.all},"cores":layout.cores,
            "reserved":reserve.reserved,"l3":caches},
        "platform_inventory":platform,"initial_telemetry":telemetry,
        "safe_gpu":null,"runtime_evidence_logging":{"level":4},
        "baseline":cells.first()?,"search_space":domain,"numeric_bounds":{}
    });
    meta["measurement_identity"] = measurement_identity(&meta, false)?;
    meta["signature"] = json!(digest(&json!(["native-cpu-session-v1",meta["measurement_identity"],cells]))?);
    Some((meta, cells))
}

// Starting a session adds campaign fields. A copied scheduler signature alone is not evidence.
pub(super) fn check_session(meta: &Value, session: &Session) -> Result<(), StoreError> {
    if meta.as_object().is_some_and(|fields| !fields.is_empty() && fields.iter().all(|(k, v)| session.meta.get(k) == Some(v))) {
        Ok(())
    } else {
        Err(StoreError::InvalidRecord)
    }
}

fn desktop_id(id: &str) -> bool {
    id.len() == 20 && id.strip_prefix("cpu-").is_some_and(|s|
        s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// Reconcile exactly one unfinished desktop run under the same writer
/// transaction that selected it. Ambiguous ownership requires explicit repair.
pub(super) fn reconcile<G>(db: &mut Connection, home: &Path,
    guard: impl FnOnce(bool) -> Result<G, SessionError>) -> Result<(), SessionError>
{
    let _owner = exclusive(home)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_schema(&tx)?;
    let id = {
        let mut query = tx.prepare("SELECT CASE WHEN length(CAST(id AS BLOB))=20 THEN id END
            FROM main.runs WHERE status='running' LIMIT 2")?;
        let mut rows = query.query([])?;
        let Some(row) = rows.next()? else { return Ok(()); };
        let id = row.get::<_, Option<String>>(0)?.ok_or(StoreError::InvalidRecord)?;
        if rows.next()?.is_some() || !desktop_id(&id) {
            return Err(StoreError::InvalidRecord.into());
        }
        id
    };
    let attempted = tx.query_row("SELECT EXISTS(SELECT 1 FROM main.experiments WHERE run_id=?)", [&id], |r| r.get(0))?;
    let _guard = guard(attempted)?;
    recover_transaction(tx, &id)
}

impl<'a> CpuPlan<'a> {
    /// Desktop run IDs use `cpu-` followed by 16 lowercase hexadecimal digits.
    pub fn observe(selection: &'a ReferenceSelection, held: Handover<'a>, id: &str,
        deadline: Instant, cancel: &AtomicBool) -> Result<Self, SessionError>
    {
        let check = || {
            if cancel.load(Ordering::Acquire) { Err(SessionError::Cancelled) }
            else if Instant::now() >= deadline { Err(SessionError::Deadline) }
            else { Ok(()) }
        };
        check()?;
        if !desktop_id(id) {
            return Err(StoreError::InvalidRecord.into());
        }
        let binary = inspect(&held, selection, deadline, cancel);
        check()?;
        let binary = binary.ok_or(StoreError::InvalidRecord)?;
        let current = cpu_reserve::observe_layout().zip(platform::observe(deadline, cancel));
        check()?;
        let (layout, host) = current.ok_or(StoreError::Unavailable)?;
        let (meta, cells) = manifest(id, selection, &binary, layout, host).ok_or(StoreError::InvalidRecord)?;
        let plan = Self { selection, held, binary, meta, cells };
        autoference_core::historical_learning::compatible::verify_current_cpu(&plan.meta.to_string(), &plan.artifacts())
            .map_err(|_| StoreError::InvalidRecord)?;
        check()?;
        Ok(plan)
    }

    /// Called only on an explicit new comparison. Never continue a prior
    /// workload or copy its observations into the new session.
    pub fn open_for_comparison(&self, home: &Path, state: &Path,
        end: Instant, cancel: &AtomicBool) -> Result<Connection, SessionError>
    {
        use std::os::unix::fs::MetadataExt;
        let check = || {
            if cancel.load(Ordering::Acquire) { return Err(SessionError::Cancelled); }
            if Instant::now() >= end { return Err(SessionError::Deadline); }
            let held = self.held.state.metadata().map_err(|_| StoreError::Unavailable)?;
            let current = std::fs::symlink_metadata(state).map_err(|_| StoreError::Unavailable)?;
            if (held.dev(), held.ino()) != (current.dev(), current.ino()) {
                return Err(StoreError::InvalidRecord.into());
            }
            Ok(())
        };
        check()?;
        let folder = autoference_core::runtime::trust::private_folder(state).map_err(|_| StoreError::Unavailable)?;
        let same = |file: &std::fs::File| file.metadata().map(|m| (m.dev(), m.ino())).map_err(|_| StoreError::Unavailable);
        if same(&folder)? != same(self.held.state)? { return Err(StoreError::InvalidRecord.into()); }
        let mut db = super::super::ledger::open_held(state, self.held.state)?;
        check()?;
        reconcile(&mut db, home, |attempted| {
            let lock = crate::reference_run::recovery_lock(state, self.held.state, attempted).map_err(|reason| match reason {
                "reference_busy" => SessionError::Busy,
                _ => SessionError::Store(StoreError::Unavailable),
            })?;
            check()?;
            Ok(lock)
        })?;
        Ok(db)
    }

    pub fn configurations(&self) -> &[Value] { &self.cells }

    fn artifacts(&self) -> CpuArtifacts<'_> {
        CpuArtifacts { model_sha256: &self.selection.model_sha256, binary_sha256: &self.binary,
            context_capacity: REFERENCE_CONTEXT.into(), kv_precision: "q8_0" }
    }

    pub fn start<'db>(&self, db: &'db mut Connection, home: &Path, scope: ObjectiveScope,
        funds: &Budget, deadline_ms: u64, cleanup_ms: u64) -> Result<Session<'db>, SessionError>
    {
        Session::start(db, home, self.meta.clone(), &self.artifacts(), scope, funds, deadline_ms, cleanup_ms)
    }

    /// Descriptive evidence only. Both finals must have been recorded in this session.
    pub fn compare(&self, session: &mut Session, config: &Value) -> Result<Comparison, StoreError> {
        check_session(&self.meta, session)?;
        session.compare(&self.artifacts(), config)
    }

    /// Generation and prefill rates, in that order, from the same two verified finals.
    pub fn compare_rates(&self, session: &mut Session, config: &Value) -> Result<[Comparison; 2], StoreError> {
        check_session(&self.meta, session)?;
        session.compare_rates(&self.artifacts(), config)
    }

    fn launch<'b>(&'b self, session: &Session, program: &'b Path, cancel: &'b AtomicBool)
        -> Result<impl FnOnce(&Value, &[u32], Phase, Instant) -> PhaseRun + 'b, StoreError>
    {
        // A preflight refusal must not open an attempt. Once opened, even a failed
        // request needs a terminal guard receipt or the ledger must veto the cell.
        session.check_active()?;
        check_session(&self.meta, session)?;
        let end = session.deadline;
        if cancel.load(Ordering::Acquire) || Instant::now() >= end { return Err(StoreError::Unavailable); }
        let layout = cpu_reserve::observe_layout().ok_or(StoreError::Unavailable)?;
        let host = platform::observe(end, cancel).ok_or(StoreError::Unavailable)?;
        let id = self.meta["session_id"].as_str().ok_or(StoreError::InvalidRecord)?;
        let (current, _) = manifest(id, self.selection, &self.binary, layout, host).ok_or(StoreError::Unavailable)?;
        check_session(&current, session)?;
        if cancel.load(Ordering::Acquire) || Instant::now() >= end { return Err(StoreError::Unavailable); }
        Ok(move |config: &Value, selected: &[u32], phase: Phase, end: Instant| {
            let run = || {
                let setting = self.cells.iter().position(|v| v == config)?;
                let held = Handover { ..self.held };
                let cell = CpuCell { expected: &self.artifacts(), config, selected };
                self.selection.selected_cold(program, held, setting, cell, (phase, end), cancel).ok()
            };
            run().unwrap_or(PhaseRun { samples: Err(RequestFailure::Aborted), cleanup_confirmed: false, report: None })
        })
    }

    /// Use the application's own supervisor executable. Costs remain caller-authorized.
    pub fn screen(&self, session: &mut Session, program: &Path, cost: &Cost, seed: u64, cancel: &AtomicBool)
        -> Result<Option<Outcome>, StoreError>
    {
        let launch = self.launch(session, program, cancel)?;
        let candidates: Vec<_> = self.cells.iter().map(|configuration|
            ScreenCandidate { configuration: configuration.clone(), cost: Some(cost.clone()) }).collect();
        session.next_placed_phase(&self.artifacts(), &candidates, seed, cancel, launch)
    }

    /// One predeclared comparison cell. The ledger still enforces the
    /// exploration budget, previous safety vetoes and duplicate exclusion.
    pub fn screen_setting(&self, session: &mut Session, program: &Path, config: &Value,
        cost: &Cost, cancel: &AtomicBool) -> Result<Option<Outcome>, StoreError>
    {
        if !self.cells.contains(config) { return Err(StoreError::InvalidRecord); }
        let launch = self.launch(session, program, cancel)?;
        let cell = ScreenCandidate { configuration: config.clone(), cost: Some(cost.clone()) };
        session.next_placed_phase(&self.artifacts(), &[cell], 0, cancel, launch)
    }

    pub fn run_final(&self, session: &mut Session, program: &Path, config: &Value, cost: &Cost, cancel: &AtomicBool)
        -> Result<Outcome, StoreError>
    {
        if !self.cells.contains(config) { return Err(StoreError::InvalidRecord); }
        let launch = self.launch(session, program, cancel)?;
        session.final_placed_phase(&self.artifacts(), config, cost, cancel, launch)
    }
}
