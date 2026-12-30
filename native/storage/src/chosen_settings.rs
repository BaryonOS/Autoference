//! The thread settings a person chose per model, AI software and
//! context size, on this computer only. Each choice is kept until it is undone, so undo returns to
//! the one before it and at last to the standard. Holds digests, thread
//! counts and whether the graphics card is used, never a path or a name.
use crate::workload_measurement::{check_schema, initialize_erasable, StoreError};
use autoference_core::thread_settings::{Threads, ROUNDS};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::path::Path;

const APP_ID: i64 = 0x4155_5453; // AUTS
const SCHEMA: &str = "CREATE TABLE chosen(
    place INTEGER PRIMARY KEY,
    model TEXT NOT NULL CHECK(length(model)=64),
    runtime TEXT NOT NULL CHECK(length(runtime)=64),
    context INTEGER NOT NULL CHECK(context>0),
    generation INTEGER NOT NULL CHECK(generation BETWEEN 1 AND 65536),
    prompt INTEGER NOT NULL CHECK(prompt BETWEEN 1 AND 65536),
    card INTEGER NOT NULL CHECK(card IN (0,1))
    ) STRICT";
const CARD: &str = ",\n    card INTEGER NOT NULL CHECK(card IN (0,1))";

/// The first form had no choice for the graphics card; its choices are kept as they were.
fn keep_first_form(conn: &mut Connection) -> Result<(), StoreError> {
    // The table of the first form is overwritten, not only released.
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;")?;
    conn.busy_timeout(std::time::Duration::from_millis(250))?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if check_schema(&tx, APP_ID, &[&SCHEMA.replace(CARD, "")]).is_ok() {
        tx.execute_batch(&format!("ALTER TABLE chosen RENAME TO first; {SCHEMA};
            INSERT INTO chosen SELECT place,model,runtime,context,generation,prompt,0 FROM first; DROP TABLE first;"))?;
    }
    Ok(tx.commit()?)
}

#[cfg(any(target_os = "linux", windows))]
fn current_budget(card: Option<u64>) -> Option<(u32, u32)> {
    #[cfg(target_os = "linux")]
    let cpus = {
        use autoference_core::hardware::{cpu_reserve, graphics_card::GraphicsCard};
        if let Some(needed) = card { GraphicsCard::find()?.for_run(needed)?; }
        cpu_reserve::observe()?
    };
    #[cfg(windows)]
    let cpus = {
        use crate::reference_run::Computer;
        if card.is_some() { return None; }
        Computer::reserve(&(Computer::THIS.processors)()?)?
    };
    Some((cpus.physical, u32::try_from(cpus.all.len()).ok()?))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn current_budget(_: Option<u64>) -> Option<(u32, u32)> { None }

pub struct ChosenSettings {
    conn: Connection,
    budget: fn(Option<u64>) -> Option<(u32, u32)>,
    card_bytes: Box<dyn Fn(&str, u32) -> Option<u64> + Send + Sync>,
}

/// Keep the same connection for the lifetime of a displayed choice. SQLite's
/// data_version is comparable only within one connection. No transaction stays open.
pub struct Displayed {
    store: ChosenSettings,
    measured: Option<Value>,
    view: Value,
    version: i64,
}

/// A refreshed display can switch context even when another writer already removed the choice.
#[derive(Debug, PartialEq, Eq)]
pub struct UndoOutcome {
    pub switched: bool,
    pub removed: bool,
}

struct UndoRead {
    next: Option<Value>,
    view: Value,
    version: i64,
    removed: bool,
}

impl Displayed {
    pub fn view(&self) -> &Value { &self.view }

    /// Keep a measured comparison available while browsing other saved contexts.
    pub fn resume_comparison(&self) -> &Value {
        self.measured.as_ref().unwrap_or(&self.view["comparison"])
    }

    fn check_revision(&self) -> Result<(), &'static str> {
        if self.store.version()? != self.version { return Err("reference_changed"); }
        Ok(())
    }

    /// Only supported choices for this model and runtime, without undo history.
    pub fn saved_contexts(&self) -> Result<Vec<u32>, &'static str> {
        self.check_revision()?;
        let (model, runtime, _) = identity(self.resume_comparison())?;
        let mut contexts = Vec::new();
        for context in autoference_core::runtime::CONTEXTS {
            if self.store.current(model, runtime, context).map_err(|_| "settings_unreadable")?.is_some() {
                contexts.push(context);
            }
        }
        self.check_revision()?;
        Ok(contexts)
    }

    /// Browse without writing. Only the original measurement can be shown unsaved.
    pub fn show_context(&mut self, context: u32) -> Result<(), &'static str> {
        self.check_revision()?;
        if !autoference_core::runtime::CONTEXTS.contains(&context) { return Err("reference_changed"); }
        let (model, runtime, original) = identity(self.resume_comparison())?;
        let view = if self.measured.is_some() && context == original {
            self.store.view(self.resume_comparison())?
        } else {
            let current = self.store.current(model, runtime, context)
                .map_err(|_| "settings_unreadable")?.ok_or("reference_changed")?;
            self.store.render(&recalled_context(model, runtime, context), (model, runtime, context), Some(current))
        };
        // Reading the model and checking capacity may have allowed another writer to commit.
        self.check_revision()?;
        self.view = view;
        Ok(())
    }

    /// Advisory only. Never expose a previous setting as executable options.
    pub fn undo_preview(&self) -> Option<Value> {
        if self.view["chosen"].is_null() { return None; }
        let (model, runtime, context) = identity(&self.view["comparison"]).ok()?;
        let previous = self.store.setting_at(model, runtime, context, 1).ok()?;
        let mut preview = match previous {
            Some(t) => json!({"threads":[t.generation, t.prompt], "card":t.card}),
            None => json!("standard"),
        };
        // Only a recalled view follows the newest remaining context on undo.
        if previous.is_none() && self.view["comparison"]["recalled"] == true {
            if let Some(next) = self.store.latest_context(model, runtime, Some(context)).ok()? {
                let t = self.store.current(model, runtime, next).ok()??;
                preview = json!({"context":next, "threads":[t.generation, t.prompt], "card":t.card});
            }
        }
        // A concurrent replacement can reuse the same rowid and thread counts.
        (self.store.version().ok()? == self.version).then_some(preview)
    }

    /// Revalidate the exact options shown before copying, without changing undo.
    pub fn checked_view(&self) -> Result<Value, &'static str> {
        let changed = "reference_changed";
        if self.store.version()? != self.version { return Err(changed); }
        let comparison = &self.view["comparison"];
        let (model, runtime, context) = identity(comparison)?;
        let current = self.store.current(model, runtime, context)
            .map_err(|_| "settings_unreadable")?.ok_or(changed)?;
        let checked = crate::reference_compare::replay(comparison, model, runtime).ok_or(changed)?;
        if comparison["recalled"] != true && checked.winner() != Some(current) {
            return Err(changed);
        }
        let fresh = self.store.render_checked(comparison, model, context, Some(current), Some(&checked));
        if self.store.version()? != self.version || fresh != self.view || fresh["hardware_changed"] != false {
            return Err(changed);
        }
        Ok(fresh)
    }

    /// Save against the displayed revision. Our own commit leaves data_version unchanged.
    pub fn save(&mut self) -> Result<(), &'static str> {
        self.view = self.store.save_checked(&self.view["comparison"], Some(self.version))?;
        Ok(())
    }

    /// True if undo moved the display to another recalled context.
    pub fn undo(&mut self) -> Result<bool, &'static str> {
        Ok(self.undo_with_outcome()?.switched)
    }

    pub fn undo_with_outcome(&mut self) -> Result<UndoOutcome, &'static str> {
        let read = self.store.undo_checked(&self.view["comparison"], Some(self.version), self.measured.as_ref())?;
        self.view = read.view;
        self.version = read.version;
        Ok(UndoOutcome { switched: read.next.is_some(), removed: read.removed })
    }
}

impl ChosenSettings {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::from(Connection::open(path)?)
    }

    fn from(mut conn: Connection) -> Result<Self, StoreError> {
        keep_first_form(&mut conn)?;
        initialize_erasable(&mut conn, APP_ID, &[SCHEMA])?;
        Ok(Self { conn, budget: current_budget, card_bytes: Box::new(|_, _| None) })
    }

    /// Bind the native picker's held file to this view, including undo into
    /// another context. Metadata estimates cannot replace supervisor admission.
    #[cfg(target_os = "linux")]
    pub fn with_model(mut self, file: std::sync::Arc<std::fs::File>, digest: String) -> Self {
        use crate::reference_run::{model_memory, model_selection};
        use std::{sync::atomic::AtomicBool, time::{Duration, Instant}};
        self.card_bytes = Box::new(move |model, context| {
            if model != digest { return None; }
            let deadline = Instant::now() + Duration::from_secs(2);
            model_memory(model_selection(&file).ok()?, context, deadline, &AtomicBool::new(false)).ok()?.card_bytes
        });
        self
    }

    // Read metadata outside the write transaction. Probe live capacity at the
    // decision itself. CPU choices need no model access.
    fn required_card_bytes(&self, card: bool, model: &str, context: u32) -> Result<Option<u64>, &'static str> {
        if !card { return Ok(None); }
        (self.card_bytes)(model, context).filter(|bytes| *bytes > 0).map(Some).ok_or("reference_changed")
    }

    fn capacity(&self, card: bool, model: &str, context: u32) -> Option<(u32, u32)> {
        (self.budget)(self.required_card_bytes(card, model, context).ok()?)
    }

    /// `None` is the standard.
    pub fn current(&self, model: &str, runtime: &str, context: u32) -> Result<Option<Threads>, StoreError> {
        self.setting_at(model, runtime, context, 0)
    }

    fn setting_at(&self, model: &str, runtime: &str, context: u32, offset: u32) -> Result<Option<Threads>, StoreError> {
        Ok(self.conn.query_row(
            "SELECT generation,prompt,card FROM chosen WHERE model=?1 AND runtime=?2 AND context=?3 ORDER BY place DESC LIMIT 1 OFFSET ?4",
            params![model, runtime, context, offset], |row| Ok(Threads { generation: row.get(0)?, prompt: row.get(1)?, card: row.get(2)? })).optional()?)
    }

    /// Stands in for a comparison when none is held, so a setting saved earlier
    /// for this model and AI software can still be seen and undone. Says nothing about what is faster.
    pub fn recalled(&self, model: &str, runtime: &str) -> Result<Option<Value>, StoreError> {
        let context = self.latest_context(model, runtime, None)?;
        Ok(context.map(|context| recalled_context(model, runtime, context)))
    }

    fn latest_context(&self, model: &str, runtime: &str, exclude: Option<u32>) -> Result<Option<u32>, StoreError> {
        Ok(self.conn.query_row("SELECT context FROM chosen WHERE model=?1 AND runtime=?2 AND context IS NOT ?3 ORDER BY place DESC LIMIT 1",
            params![model, runtime, exclude], |row| row.get(0)).optional()?)
    }

    /// Choosing what is already in use adds nothing to undo.
    pub fn choose(&mut self, model: &str, runtime: &str, context: u32, threads: Threads) -> Result<(), StoreError> {
        self.choose_if(model, runtime, context, threads, |_| true)
    }

    fn choose_if(&self, model: &str, runtime: &str, context: u32, threads: Threads,
        approve: impl FnOnce(Option<Threads>) -> bool) -> Result<(), StoreError> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let current = self.current(model, runtime, context)?;
        if !approve(current) { return Err(StoreError::InvalidRecord); }
        if current != Some(threads) {
            tx.execute("INSERT INTO chosen(model,runtime,context,generation,prompt,card) VALUES(?1,?2,?3,?4,?5,?6)",
                params![model, runtime, context, threads.generation, threads.prompt, threads.card])?;
        }
        Ok(tx.commit()?)
    }

    /// Back to the choice before the last one; returns what is now in use.
    pub fn undo(&mut self, model: &str, runtime: &str, context: u32) -> Result<Option<Threads>, StoreError> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let (left, _) = self.remove_last(&tx, model, runtime, context)?;
        tx.commit()?;
        Ok(left)
    }

    fn remove_last(&self, tx: &rusqlite::Transaction<'_>, model: &str, runtime: &str, context: u32)
        -> Result<(Option<Threads>, bool), StoreError>
    {
        let removed = tx.execute("DELETE FROM chosen WHERE place=(SELECT max(place) FROM chosen WHERE model=?1 AND runtime=?2 AND context=?3)",
            params![model, runtime, context])?;
        Ok((self.current(model, runtime, context)?, removed == 1))
    }

    /// The comparison with the setting now in use for its model and AI software.
    /// `flags` are the arguments for the same setting in llama.cpp's own server.
    pub fn view(&self, comparison: &Value) -> Result<Value, &'static str> {
        let (model, runtime, context) = identity(comparison)?;
        let chosen = self.current(model, runtime, context).map_err(|_| "settings_unreadable")?;
        Ok(self.render(comparison, (model, runtime, context), chosen))
    }

    fn render(&self, comparison: &Value, (model, runtime, context): (&str, &str, u32), chosen: Option<Threads>) -> Value {
        let checked = crate::reference_compare::replay(comparison, model, runtime);
        self.render_checked(comparison, model, context, chosen, checked.as_ref())
    }

    fn render_checked(&self, comparison: &Value, model: &str, context: u32,
        chosen: Option<Threads>, checked: Option<&crate::reference_compare::Replay>) -> Value {
        // Advisory only. A concurrent writer may change the choice before save_and_view.
        let mut hardware_changed = false;
        let mut saved_saving = None;
        let can_save = checked.is_some_and(|checked| {
            let Some(winner) = checked.winner() else { return false };
            hardware_changed = !checked.matches_budget(self.capacity(winner.card, model, context));
            if hardware_changed { return false; }
            saved_saving = chosen.and_then(|old| checked.saving_against(old));
            chosen.is_none() || saved_saving.is_some()
        });
        // A recalled choice has no comparison to replay. Check only whether its
        // options still fit, without asserting a speedup or a matching device.
        if comparison["recalled"] == true {
            hardware_changed = chosen.is_some_and(|t| {
                !autoference_core::runtime::CONTEXTS.contains(&context)
                    || self.capacity(t.card, model, context).is_none_or(|(physical, all)| t.generation > physical || t.prompt > all)
            });
        }
        // All that was measured with, so the options do the same in llama.cpp itself.
        let flags = chosen.map(|t| format!("--ctx-size {context} --threads {} --threads-batch {} --batch-size 256 --ubatch-size 64 \
            --cache-type-k q8_0 --cache-type-v q8_0 --flash-attn on {}", t.generation, t.prompt,
            if t.card { "--device Vulkan0 --gpu-layers 9999" } else { "--device none --no-kv-offload" }));
        let mut view = json!({"schema":"essential-chosen-settings-v1", "comparison":comparison,
            "saved_least_saving":saved_saving, "can_save":can_save, "hardware_changed":hardware_changed,
            "chosen":chosen.map(|t| [t.generation, t.prompt]), "chosen_card":chosen.is_some_and(|t| t.card), "flags":flags, "unreadable":false});
        // Derive both percentages from the same replay, including after undo.
        if let Some(replay) = checked {
            view["comparison"]["better"] = replay.better.clone();
            if comparison["recalled"] != true {
                view["measured_rounds"] = json!(ROUNDS);
            }
        }
        view
    }

    /// Save the setting that the comparison found better.
    pub fn use_better(&mut self, comparison: &Value) -> Result<(), &'static str> {
        self.save_and_view(comparison).map(|_| ())
    }

    /// Return the committed setting without reopening the database.
    pub fn save_and_view(&mut self, comparison: &Value) -> Result<Value, &'static str> {
        self.save_checked(comparison, None)
    }

    fn save_checked(&mut self, comparison: &Value, shown: Option<i64>) -> Result<Value, &'static str> {
        let (model, runtime, context) = identity(comparison)?;
        if comparison["better"].is_null() { return Err("settings_none_better"); }
        let checked = crate::reference_compare::replay(comparison, model, runtime).ok_or("settings_not_saved")?;
        let threads = checked.winner().ok_or("settings_none_better")?;
        let needed = self.required_card_bytes(threads.card, model, context)?;
        let budget = self.budget;
        let mut reason = "settings_not_saved";
        self.choose_if(model, runtime, context, threads, |old| {
            // The writer is now held. A replacement can restore identical values and rowid.
            if shown.is_some_and(|version| self.version() != Ok(version))
                || !checked.matches_budget(budget(needed))
            {
                reason = "reference_changed";
                return false;
            }
            old.is_none_or(|current| current == threads || checked.saving_against(current).is_some())
        }).map_err(|_| reason)?;
        Ok(self.render_checked(comparison, model, context, Some(threads), Some(&checked)))
    }

    /// Undo for the model of this comparison. A recalled one with nothing left
    /// gives way to what is still saved for another context.
    pub fn go_back(&mut self, comparison: &Value) -> Result<Option<Value>, &'static str> {
        self.undo_and_view(comparison).map(|(next, _)| next)
    }

    fn version(&self) -> Result<i64, &'static str> {
        self.conn.query_row("PRAGMA main.data_version", [], |row| row.get(0)).map_err(|_| "settings_unreadable")
    }

    /// Sample before reading so a racing commit can only cause an extra refresh.
    pub fn present(mut self, comparison: &Value, save: bool) -> Result<Displayed, &'static str> {
        let version = self.version()?;
        let view = if save { self.save_and_view(comparison)? } else { self.view(comparison)? };
        let measured = (comparison["recalled"] != true).then(|| view["comparison"].clone());
        Ok(Displayed { store: self, measured, view, version })
    }

    pub fn undo_and_view(&mut self, comparison: &Value) -> Result<(Option<Value>, Value), &'static str> {
        self.undo_checked(comparison, None, None).map(|read| (read.next, read.view))
    }

    /// Read the whole replacement before committing, including any other context.
    fn undo_checked(&mut self, comparison: &Value, shown: Option<i64>, measured: Option<&Value>) -> Result<UndoRead, &'static str> {
        let (model, runtime, context) = identity(comparison)?;
        let unreadable = "settings_unreadable";
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(|_| unreadable)?;
        // Even a delete and reinsert of identical values can reuse the rowid.
        let current = self.current(model, runtime, context).map_err(|_| unreadable)?;
        // The refreshed view and the version for its next undo share this transaction.
        let version = self.version()?;
        let (left, removed) = if current.is_none() || shown.is_some_and(|previous| previous != version) {
            (current, false)
        } else {
            self.remove_last(&tx, model, runtime, context).map_err(|_| unreadable)?
        };
        let next = if left.is_none() && comparison["recalled"] == true {
            self.recalled(model, runtime).map_err(|_| unreadable)?
        } else { None };
        let (visible, key, selected) = if let Some(other) = &next {
            let key = identity(other)?;
            let selected = self.current(key.0, key.1, key.2).map_err(|_| unreadable)?;
            let comparison = measured.filter(|value| identity(value) == Ok(key)).unwrap_or(other);
            (comparison, key, selected)
        } else {
            (comparison, (model, runtime, context), left)
        };
        tx.commit().map_err(|_| unreadable)?;
        // Undo needs a consistent replacement, but hardware only affects the options shown afterwards.
        let view = self.render(visible, key, selected);
        Ok(UndoRead { next, view, version, removed })
    }
}

fn recalled_context(model: &str, runtime: &str, context: u32) -> Value {
    json!({"schema": crate::reference_compare::SCHEMA, "model_sha256": model, "runtime_identity": runtime,
        "context": context, "settings": [], "better": null, "recalled": true})
}

fn identity(comparison: &Value) -> Result<(&str, &str, u32), &'static str> {
    Ok((comparison["model_sha256"].as_str().ok_or("settings_unreadable")?,
        comparison["runtime_identity"].as_str().ok_or("settings_unreadable")?,
        comparison["context"].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("settings_unreadable")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(context: u32, seconds: [u32; 4], winner: usize) -> Value {
        let rows: Vec<_> = [[14, 28], [14, 14], [7, 28], [14, 28]].into_iter().enumerate()
            .map(|(i, threads)| json!({"threads":threads, "card":i == 3,
                "seconds":vec![[seconds[i], seconds[i]]; 3]})).collect();
        json!({"schema":crate::reference_compare::SCHEMA, "context":context, "model_sha256":"a".repeat(64),
            "runtime_identity":"c".repeat(64), "settings":rows, "better":{"setting":winner}})
    }

    fn fixture(path: &Path) -> ChosenSettings {
        let mut store = ChosenSettings::open(path).unwrap();
        store.budget = |_| Some((14, 28));
        store.card_bytes = Box::new(|_, _| Some(1024));
        store
    }

    #[test]
    fn only_complete_replayed_measurements_report_the_round_count() {
        let store = fixture(Path::new(""));
        let valid = measured(8192, [100, 65, 90, 85], 1);
        let mut tied = measured(8192, [100; 4], 0);
        tied["better"] = Value::Null;
        for result in [&valid, &tied] {
            assert_eq!(store.view(result).unwrap()["measured_rounds"], json!(ROUNDS));
        }
        let (model, runtime, context) = identity(&valid).unwrap();
        let recalled = recalled_context(model, runtime, context);
        let mut malformed = valid;
        malformed["settings"][0]["seconds"][0][1] = json!(0);
        for result in [&malformed, &recalled] {
            assert!(store.view(result).unwrap().get("measured_rounds").is_none());
        }
    }

    #[test]
    fn browsing_contexts_preserves_the_measurement_and_filters_saved_choices() {
        let comparison = measured(8192, [100, 65, 90, 85], 1);
        let (model, runtime, _) = identity(&comparison).unwrap();
        let cpu = Threads { generation: 7, prompt: 28, card: false };
        let mut store = fixture(Path::new(""));
        store.choose(&"b".repeat(64), runtime, 131072, cpu).unwrap();
        store.choose(model, &"d".repeat(64), 131072, cpu).unwrap();
        store.choose(model, runtime, 1, cpu).unwrap();
        store.choose(model, runtime, 32768, cpu).unwrap();
        store.choose(model, runtime, 4096, cpu).unwrap();
        store.choose(model, runtime, 4096, Threads { generation: 6, ..cpu }).unwrap();
        let mut shown = store.present(&comparison, false).unwrap();
        let initial = shown.view().clone();
        shown.store.conn.execute_batch("PRAGMA query_only=ON").unwrap();
        assert_eq!(shown.saved_contexts(), Ok(vec![4096, 32768]));
        for absent in [1, 131072] {
            assert_eq!(shown.show_context(absent), Err("reference_changed"));
            assert_eq!(shown.view(), &initial);
        }
        shown.show_context(4096).unwrap();
        assert_eq!(shown.resume_comparison(), &initial["comparison"]);
        assert_eq!(shown.view()["comparison"]["recalled"], true);
        assert_eq!(shown.view()["can_save"], false);
        assert_eq!(shown.checked_view().unwrap()["chosen"], json!([6, 28]));
        assert_eq!(shown.undo_preview().unwrap()["threads"], json!([7, 28]));
        shown.show_context(8192).unwrap();
        assert_eq!(shown.view(), &initial);

        let recalled = shown.store.recalled(model, runtime).unwrap().unwrap();
        let mut saved = shown.store.present(&recalled, false).unwrap();
        saved.show_context(32768).unwrap();
        assert_eq!(saved.resume_comparison()["context"], 32768);
        assert_eq!(saved.show_context(8192), Err("reference_changed"));
    }

    #[test]
    fn undo_restores_measurement_only_when_it_is_the_saved_fallback() {
        let comparison = measured(8192, [100, 65, 90, 85], 1);
        let (model, runtime, _) = identity(&comparison).unwrap();
        for save in [false, true] {
            let mut store = fixture(Path::new(""));
            store.choose(model, runtime, 4096, Threads { generation: 7, prompt: 28, card: false }).unwrap();
            let mut shown = store.present(&comparison, save).unwrap();
            let before = shown.view().clone();
            shown.show_context(4096).unwrap();
            assert_eq!(shown.undo().unwrap(), save);
            if !save {
                assert_eq!(shown.view()["comparison"]["context"], 4096);
                assert!(shown.view()["chosen"].is_null());
                assert!(shown.saved_contexts().unwrap().is_empty());
                shown.show_context(8192).unwrap();
            }
            assert_eq!(shown.view(), &before);
        }
    }

    #[test]
    fn browsing_rejects_replacement_during_and_before_the_probe() {
        let root = std::env::temp_dir().join(format!("context-probe-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let db = root.join("settings.sqlite3");
        let comparison = measured(8192, [100, 65, 90, 85], 1);
        let (model, runtime, _) = identity(&comparison).unwrap();
        let mut store = fixture(&db);
        let card = Threads { generation: 7, prompt: 14, card: true };
        store.choose(model, runtime, 4096, card).unwrap();
        let mut shown = store.present(&comparison, false).unwrap();
        let initial = shown.view().clone();
        let runtime = runtime.to_owned();
        shown.store.card_bytes = Box::new(move |model, context| {
            let mut writer = fixture(&db);
            writer.undo(model, &runtime, context).unwrap();
            writer.choose(model, &runtime, context, card).unwrap();
            Some(1024)
        });
        assert_eq!(shown.show_context(4096), Err("reference_changed"));
        shown.store.card_bytes = Box::new(|_, _| panic!("stale revision reached the probe"));
        assert_eq!(shown.saved_contexts(), Err("reference_changed"));
        assert_eq!(shown.show_context(4096), Err("reference_changed"));
        assert_eq!(shown.view(), &initial);
        drop(shown);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn undo_preview_tracks_only_the_displayed_context_without_changing_history() {
        let mut store = fixture(Path::new(""));
        let cpu = measured(8192, [100, 65, 90, 85], 1);
        let (model, runtime, context) = identity(&cpu).unwrap();
        let card = Threads { generation: 7, prompt: 28, card: true };
        let other = Threads { generation: 4, prompt: 8, card: false };
        store.choose(model, runtime, context, card).unwrap();
        store.choose(model, runtime, 4096, other).unwrap();
        store.choose(model, runtime, context, other).unwrap();
        let mut shown = store.present(&cpu, false).unwrap();
        let expected = json!({"threads":[7,28], "card":true});
        assert_eq!(shown.undo_preview(), Some(expected.clone()));
        assert_eq!(shown.undo_preview(), Some(expected));
        shown.undo().unwrap();
        assert_eq!(shown.view()["chosen"], json!([7,28]));
        assert_eq!(shown.view()["chosen_card"], true);
        assert_eq!(shown.undo_preview(), Some(json!("standard")));
        shown.undo().unwrap();
        assert_eq!(shown.undo_preview(), None);
        assert_eq!(shown.store.current(model, runtime, 4096), Ok(Some(other)));
    }

    #[test]
    fn saving_rechecks_the_whole_processor_budget_and_card_before_replacing_a_choice() {
        let mut store = fixture(Path::new(""));
        let cpu = measured(8192, [100, 65, 90, 85], 1);
        let card = measured(8192, [100, 80, 95, 55], 3);
        let (model, runtime, context) = identity(&cpu).unwrap();
        let incumbent = Threads { generation: 7, prompt: 28, card: false };
        assert_eq!(store.view(&cpu).unwrap()["can_save"], true);
        // The winner still fits 14/27, but the measured standard was 14/28.
        store.budget = |_| Some((14, 27));
        assert_eq!(store.use_better(&cpu), Err("reference_changed"));
        assert_eq!(store.current(model, runtime, context), Ok(None));
        store.choose(model, runtime, context, incumbent).unwrap();
        let unavailable = [store.budget, |_| Some((13, 28)), |_| None];
        for budget in unavailable {
            store.budget = budget;
            let view = store.view(&cpu).unwrap();
            assert_eq!(view["can_save"], false);
            assert_eq!(view["hardware_changed"], true);
            assert_eq!(store.use_better(&cpu), Err("reference_changed"));
            assert_eq!(store.current(model, runtime, context), Ok(Some(incumbent)));
        }
        store.budget = |card| card.is_none().then_some((14, 28));
        assert_eq!(store.view(&card).unwrap()["can_save"], false);
        assert_eq!(store.use_better(&card), Err("reference_changed"));
        assert_eq!(store.current(model, runtime, context), Ok(Some(incumbent)));
        assert_eq!(store.view(&cpu).unwrap()["can_save"], true);
        store.use_better(&cpu).unwrap();
        store.budget = |_| None;
        assert_eq!(store.undo(model, runtime, context), Ok(Some(incumbent)));
        assert_eq!(store.undo(model, runtime, context), Ok(None));
    }

    #[test]
    fn copying_requires_the_measured_winner_and_current_capacity() {
        let comparison = measured(8192, [100, 80, 95, 55], 3);
        let (model, runtime, context) = identity(&comparison).unwrap();
        let mut shown = fixture(Path::new("")).present(&comparison, true).unwrap();
        shown.store.conn.execute_batch("PRAGMA query_only=ON").unwrap();
        assert_eq!(shown.checked_view().unwrap(), *shown.view());
        shown.store.budget = |_| Some((13, 28));
        assert_eq!(shown.checked_view(), Err("reference_changed"));
        shown.store.budget = |_| Some((14, 28));
        shown.store.card_bytes = Box::new(|_, _| None);
        assert_eq!(shown.checked_view(), Err("reference_changed"));
        shown.store.conn.execute_batch("PRAGMA query_only=OFF").unwrap();
        shown.undo().unwrap();
        assert_eq!(shown.checked_view(), Err("reference_changed"));
        let mut store = shown.store;
        store.card_bytes = Box::new(|_, _| Some(1024));
        store.choose(model, runtime, context, Threads { generation: 14, prompt: 28, card: false }).unwrap();
        let mut tied = measured(context, [100; 4], 0);
        tied["better"] = Value::Null;
        let invalid = measured(context, [100, 80, 95, 55], 1);
        for result in [&comparison, &tied, &invalid] {
            let shown = store.present(result, false).unwrap();
            assert_eq!(shown.checked_view(), Err("reference_changed"));
            store = shown.store;
        }
        let shown = store.present(&comparison, true).unwrap();
        shown.store.conn.execute_batch("ALTER TABLE chosen RENAME TO missing").unwrap();
        assert_eq!(shown.checked_view(), Err("settings_unreadable"));
    }

    #[test]
    fn copying_rechecks_recalled_capacity_and_detects_replacement_during_the_probe() {
        let root = std::env::temp_dir().join(format!("copy-probe-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let db = root.join("settings.sqlite3");
        let mut store = fixture(&db);
        let (model, runtime) = ("a".repeat(64), "c".repeat(64));
        let card = Threads { generation: 7, prompt: 14, card: true };
        store.choose(&model, &runtime, 8192, card).unwrap();
        let recalled = store.recalled(&model, &runtime).unwrap().unwrap();
        let mut shown = store.present(&recalled, false).unwrap();
        assert_eq!(shown.checked_view().unwrap(), *shown.view());
        shown.store.budget = |_| None;
        assert_eq!(shown.checked_view(), Err("reference_changed"));
        shown.store.budget = |_| Some((14, 28));
        let path = db.clone();
        shown.store.card_bytes = Box::new(move |model, context| {
            let mut writer = fixture(&path);
            writer.undo(model, &runtime, context).unwrap();
            writer.choose(model, &runtime, context, card).unwrap();
            Some(1024)
        });
        assert_eq!(shown.checked_view(), Err("reference_changed"));
        assert_eq!(shown.undo_preview(), None);
        shown.store.card_bytes = Box::new(|_, _| panic!("stale view reached the card probe"));
        assert_eq!(shown.checked_view(), Err("reference_changed"));
        shown.store.card_bytes = Box::new(|_, _| Some(1024));
        shown.undo().unwrap();
        assert_eq!(shown.checked_view().unwrap()["chosen_card"], true);
        drop(shown);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn undo_releases_the_writer_before_probing_the_refreshed_view() {
        fn folder() -> std::path::PathBuf {
            std::env::temp_dir().join(format!("undo-probe-{}", std::process::id()))
        }
        std::fs::create_dir(folder()).unwrap();
        let mut store = fixture(&folder().join("chosen.sqlite3"));
        let comparison = measured(8192, [100, 65, 90, 85], 1);
        store.use_better(&comparison).unwrap();
        store.budget = |_| {
            let other = Connection::open(folder().join("chosen.sqlite3")).unwrap();
            other.busy_timeout(std::time::Duration::ZERO).unwrap();
            other.execute_batch("BEGIN IMMEDIATE; ROLLBACK").unwrap();
            Some((14, 28))
        };
        let (_, view) = store.undo_and_view(&comparison).unwrap();
        assert!(view["chosen"].is_null());
        assert_eq!(view["can_save"], true);
        drop(store);
        std::fs::remove_dir_all(folder()).unwrap();
    }

    #[test]
    fn a_winner_must_also_beat_the_saved_setting() {
        let folder = std::env::temp_dir().join(format!("incumbent-settings-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let db = folder.join("chosen.sqlite3");
        let mut store = fixture(&db);
        let mut writer = fixture(&db);
        let card = measured(8192, [100,90,95,80], 3);
        // An asserted winner without supporting times cannot create the first choice.
        assert!(store.use_better(&measured(8192, [100, 95, 90, 80], 1)).is_err());
        assert!(store.view(&card).unwrap()["chosen"].is_null());
        assert_eq!(store.view(&card).unwrap()["can_save"], true);
        writer.use_better(&card).unwrap();
        let before = store.view(&card).unwrap();
        assert_eq!(before["can_save"], false);
        let mut absent = measured(8192, [100,75,90,110], 1);
        absent["settings"].as_array_mut().unwrap().pop();
        let mut slower_cold = measured(8192, [100,70,90,80], 1);
        slower_cold["settings"][3]["seconds"][0][0] = json!(60);
        let mut slower_warm = measured(8192, [100,70,90,80], 1);
        slower_warm["settings"][1]["seconds"][2][1] = json!(90);
        for rejected in [absent, slower_cold, slower_warm, measured(8192, [100,79,90,80], 1),
            measured(8192, [100,95,90,80], 1)] {
            let view = store.view(&rejected).unwrap();
            assert_eq!(view["can_save"], false);
            assert!(view["saved_least_saving"].is_null());
            assert!(store.use_better(&rejected).is_err());
            assert_eq!(store.view(&card).unwrap(), before);
        }
        let mut faster = measured(8192, [100,60,90,80], 1);
        faster["better"]["least_saving"] = json!(0.99);
        let offer = store.view(&faster).unwrap();
        assert_eq!(offer["can_save"], true);
        assert_eq!(offer["comparison"]["better"]["least_saving"], 0.4);
        assert_eq!(offer["saved_least_saving"], 0.25);
        let saved = store.save_and_view(&faster).unwrap();
        assert_eq!(saved["chosen"], json!([14,14]));
        assert!(saved["saved_least_saving"].is_null());
        assert_eq!(saved["can_save"], false);
        store.use_better(&faster).unwrap();
        assert_eq!(store.undo_and_view(&card).unwrap().1, before);
        let standard = store.undo_and_view(&card).unwrap().1;
        assert!(standard["chosen"].is_null());
        assert_eq!(standard["can_save"], true);
        drop((store, writer));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn card_options_need_the_model_estimate_for_the_displayed_context() {
        let mut store = ChosenSettings::open(Path::new("")).unwrap();
        store.budget = |needed| (needed? <= 1024).then_some((14, 28));
        let card = measured(8192, [100, 80, 95, 55], 3);
        let (model, runtime, context) = identity(&card).unwrap();
        assert_eq!(store.use_better(&card), Err("reference_changed"));
        store.choose(model, runtime, context, Threads { generation: 14, prompt: 28, card: true }).unwrap();
        let recalled = store.recalled(model, runtime).unwrap().unwrap();
        assert_eq!(store.view(&recalled).unwrap()["hardware_changed"], true);
        store.card_bytes = Box::new(|_, _| Some(1025));
        assert_eq!(store.view(&recalled).unwrap()["hardware_changed"], true);
        assert_eq!(store.use_better(&card), Err("reference_changed"));
        store.card_bytes = Box::new(|digest, context| (digest == "a".repeat(64) && context == 8192).then_some(1024));
        assert_eq!(store.view(&recalled).unwrap()["hardware_changed"], false);
        store.use_better(&card).unwrap();
    }

    #[test]
    fn recalled_options_need_a_current_budget_but_undo_does_not() {
        let mut store = fixture(Path::new(""));
        let (model, runtime) = (&"a".repeat(64), &"c".repeat(64));
        let cpu = Threads { generation: 7, prompt: 28, card: false };
        store.choose(model, runtime, 8192, cpu).unwrap();
        let recalled = store.recalled(model, runtime).unwrap().unwrap();
        for budget in [|_| None, |_| Some((6, 28)), |_| Some((14, 27))] {
            store.budget = budget;
            let view = store.view(&recalled).unwrap();
            assert_eq!(view["hardware_changed"], true);
            assert_eq!(view["chosen"], json!([7, 28]));
        }
        store.budget = |card| card.is_none().then_some((7, 28));
        assert_eq!(store.view(&recalled).unwrap()["hardware_changed"], false);
        store.choose(model, runtime, 8192, Threads { card: true, ..cpu }).unwrap();
        assert_eq!(store.view(&recalled).unwrap()["hardware_changed"], true);
        let (_, restored) = store.undo_and_view(&recalled).unwrap();
        assert_eq!(restored["hardware_changed"], false);
        assert_eq!(restored["chosen_card"], false);
        assert_eq!(store.current(model, runtime, 8192), Ok(Some(cpu)));
        store.choose(model, runtime, 1, cpu).unwrap();
        let unsupported = store.recalled(model, runtime).unwrap().unwrap();
        assert_eq!(store.view(&unsupported).unwrap()["hardware_changed"], true);
        store.budget = |_| None;
        let (_, restored) = store.undo_and_view(&unsupported).unwrap();
        assert_eq!(restored["hardware_changed"], true);
        assert_eq!(restored["chosen"], json!([7, 28]));
        assert_eq!(store.go_back(&recalled), Ok(None));
        assert_eq!(store.view(&recalled).unwrap()["hardware_changed"], false);
    }

    #[test]
    fn a_better_setting_is_saved_recalled_after_a_switch_and_undone() {
        let [model, other, runtime] = ["a", "b", "c"].map(|c| c.repeat(64));
        let folder = std::env::temp_dir().join(format!("recalled-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut store = fixture(&folder.join("chosen.sqlite3"));
        let mut tied = measured(8192, [100; 4], 1);
        tied["better"] = Value::Null;
        assert_eq!(store.use_better(&tied), Err("settings_none_better"));
        store.use_better(&measured(8192, [100,80,95,90], 1)).unwrap();
        let mut card = measured(32_768, [100,90,95,50], 3);
        card["better"]["least_saving"] = json!(0.5);
        let saved = store.save_and_view(&card).unwrap();
        assert_eq!(saved, store.view(&card).unwrap());
        assert_eq!(store.recalled(&other, &runtime).unwrap(), None);

        let last = store.recalled(&model, &runtime).unwrap().unwrap();
        let view = store.view(&last).unwrap();
        assert_eq!((&view["chosen"], &view["chosen_card"]), (&json!([14, 28]), &json!(true)));
        let flags = view["flags"].as_str().unwrap();
        assert!(flags.starts_with("--ctx-size 32768 --threads 14 --threads-batch 28 ") && flags.ends_with("--device Vulkan0 --gpu-layers 9999"));
        assert_eq!(store.use_better(&last), Err("settings_none_better"));

        // Nothing left for this context, so the other one comes forward.
        let (first, restored) = store.undo_and_view(&last).unwrap();
        let first = first.unwrap();
        assert_eq!(restored, store.view(&first).unwrap());
        assert_eq!((&first["context"], &store.view(&first).unwrap()["chosen"]), (&json!(8_192), &json!([14, 14])));
        assert_eq!(store.go_back(&first), Ok(None));
        assert_eq!(store.view(&first).unwrap()["flags"], Value::Null);
        assert_eq!(store.recalled(&model, &runtime).unwrap(), None);
        drop(store); // Windows refuses to delete an open file.
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn displayed_save_requires_the_shown_revision_and_keeps_undo() {
        let root = std::env::temp_dir().join(format!("save-revision-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let db = root.join("settings.sqlite3");
        let mut comparison = measured(8192, [100, 90, 95, 50], 3);
        comparison["better"]["least_saving"] = json!(0.5);
        let (model, runtime, context) = identity(&comparison).unwrap();
        let cpu = Threads { generation: 7, prompt: 28, card: false };
        let mut writer = fixture(&db);
        let mut shown = fixture(&db).present(&comparison, false).unwrap();
        writer.choose(model, runtime, context, cpu).unwrap();
        assert_eq!(shown.save(), Err("reference_changed"));
        assert!(shown.view()["chosen"].is_null());
        assert_eq!(writer.current(model, runtime, context), Ok(Some(cpu)));
        drop(shown);

        // Replace the same row during the model probe, before the write transaction.
        let mut shown = fixture(&db).present(&comparison, false).unwrap();
        let before = shown.view().clone();
        assert_eq!(before["can_save"], true);
        let path = db.clone();
        let runtime_id = runtime.to_owned();
        shown.store.card_bytes = Box::new(move |model, context| {
            let mut other = fixture(&path);
            assert_eq!(other.undo(model, &runtime_id, context), Ok(None));
            other.choose(model, &runtime_id, context, cpu).unwrap();
            Some(1024)
        });
        assert_eq!(shown.save(), Err("reference_changed"));
        assert_eq!(shown.view(), &before);
        assert_eq!(writer.current(model, runtime, context), Ok(Some(cpu)));
        drop(shown);

        let mut fresh = fixture(&db).present(&comparison, false).unwrap();
        fresh.save().unwrap();
        assert_eq!(fresh.checked_view().unwrap()["chosen_card"], true);
        assert!(!fresh.undo().unwrap());
        assert_eq!(fresh.view(), &before);
        assert_eq!(writer.current(model, runtime, context), Ok(Some(cpu)));
        assert_eq!(writer.undo(model, runtime, context), Ok(None));
        drop((fresh, writer));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn undo_cannot_remove_a_different_choice_saved_by_another_writer() {
        let root = std::env::temp_dir().join(format!("visible-settings-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let db = root.join("settings.sqlite3");
        let reader = fixture(&db);
        let mut writer = fixture(&db);
        let comparison = measured(8192, [100, 90, 95, 80], 3);
        let (model, runtime, context) = identity(&comparison).unwrap();
        let mut shown = reader.present(&comparison, false).unwrap();
        let before = shown.view().clone();
        let cpu = Threads { generation: 4, prompt: 8, card: false };
        writer.choose(model, runtime, context, cpu).unwrap();
        let first = writer.view(&comparison).unwrap();
        let stale = shown.version;
        shown.undo().unwrap();
        assert_ne!(shown.version, stale);
        assert_eq!(shown.version, shown.store.version().unwrap());
        assert_eq!(shown.view(), &first);
        for other in [Threads { card: true, ..cpu }, Threads { prompt: 16, ..cpu }] {
            writer.choose(model, runtime, context, other).unwrap();
            shown.undo().unwrap();
            assert_eq!(writer.current(model, runtime, context), Ok(Some(other)));
            assert_eq!(shown.view(), &writer.view(&comparison).unwrap());
            shown.undo().unwrap();
            assert_eq!(shown.view(), &first);
        }
        shown.undo().unwrap();
        assert_eq!(shown.view(), &before);
        shown.undo().unwrap();
        assert_eq!(shown.view(), &before);
        let mut saved = writer.present(&comparison, true).unwrap();
        assert!(saved.view()["chosen"].is_array());
        saved.undo().unwrap();
        assert!(saved.view()["chosen"].is_null());
        drop((shown, saved));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stale_undo_preserves_identical_replacements_and_reveals_surviving_choices() {
        let root = std::env::temp_dir().join(format!("replacement-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let db = root.join("settings.sqlite3");
        let mut writer = ChosenSettings::open(&db).unwrap();
        let (model, runtime) = ("a".repeat(64), "c".repeat(64));
        let cpu = Threads { generation: 4, prompt: 8, card: false };
        writer.choose(&model, &runtime, 4096, cpu).unwrap();
        writer.choose(&model, &runtime, 8192, cpu).unwrap();
        let comparison = writer.recalled(&model, &runtime).unwrap().unwrap();
        let mut shown = ChosenSettings::open(&db).unwrap().present(&comparison, false).unwrap();
        writer.undo(&model, &runtime, 8192).unwrap();
        writer.choose(&model, &runtime, 8192, cpu).unwrap();
        assert_eq!(shown.undo_with_outcome().unwrap(), UndoOutcome { switched: false, removed: false });
        assert_eq!(writer.current(&model, &runtime, 8192), Ok(Some(cpu)));
        let mut measured_view = ChosenSettings::open(&db).unwrap()
            .present(&measured(8192, [100, 90, 95, 80], 3), false).unwrap();
        writer.undo(&model, &runtime, 8192).unwrap();
        // Keep a measurement in its own context. A recalled placeholder can
        // reveal another saved choice, but only a new action may delete it.
        assert_eq!(measured_view.undo_with_outcome().unwrap(), UndoOutcome { switched: false, removed: false });
        assert_eq!(measured_view.view()["comparison"]["context"], 8192);
        assert!(measured_view.view()["chosen"].is_null());
        assert_eq!(shown.undo_with_outcome().unwrap(), UndoOutcome { switched: true, removed: false });
        assert_eq!(shown.view()["comparison"]["context"], 4096);
        assert_eq!(shown.view()["chosen"], json!([4,8]));
        assert_eq!(writer.current(&model, &runtime, 4096), Ok(Some(cpu)));
        assert_eq!(shown.undo_with_outcome().unwrap(), UndoOutcome { switched: false, removed: true });
        assert_eq!(writer.current(&model, &runtime, 4096), Ok(None));
        drop((shown, measured_view, writer));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn undo_returns_to_the_earlier_choice_and_then_to_the_standard() {
        let [model, other, runtime] = ["a", "b", "c"].map(|c| c.repeat(64));
        let threads = |generation, prompt| Threads { generation, prompt, card: prompt == 28 };
        let folder = std::env::temp_dir().join(format!("chosen-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("chosen.sqlite3");
        let mut store = ChosenSettings::open(&path).unwrap();
        assert_eq!(store.undo(&model, &runtime, 8_192), Ok(None));
        store.choose(&model, &runtime, 8_192, threads(14, 14)).unwrap();
        store.choose(&other, &runtime, 8_192, threads(3, 3)).unwrap();
        store.choose(&model, &runtime, 8_192, threads(7, 28)).unwrap();
        store.choose(&model, &runtime, 8_192, threads(7, 28)).unwrap();
        drop(store);
        // Kept after a restart, and per model.
        let mut store = ChosenSettings::open(&path).unwrap();
        assert_eq!(store.current(&model, &runtime, 8_192), Ok(Some(threads(7, 28))));
        assert_eq!(store.undo(&model, &runtime, 8_192), Ok(Some(threads(14, 14))));
        assert_eq!(store.undo(&model, &runtime, 8_192), Ok(None));
        assert_eq!(store.current(&other, &runtime, 8_192), Ok(Some(threads(3, 3))));
        assert_eq!(store.current(&other, &runtime, 32_768), Ok(None));
        drop(store);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn unreadable_fallback_preserves_the_last_choice() {
        // An empty SQLite filename gives a temporary database with a delete journal.
        let mut store = ChosenSettings::open(Path::new("")).unwrap();
        let digest = "a".repeat(64);
        // SQLite can hold a larger context than the application can represent.
        store.conn.execute("INSERT INTO chosen(model,runtime,context,generation,prompt,card)
            VALUES(?1,?1,4294967296,1,1,0)", [&digest]).unwrap();
        let selected = Threads { generation: 7, prompt: 14, card: true };
        store.choose(&digest, &digest, 8192, selected).unwrap();
        let last = store.recalled(&digest, &digest).unwrap().unwrap();
        assert_eq!(store.go_back(&last), Err("settings_unreadable"));
        assert_eq!(store.current(&digest, &digest, 8192), Ok(Some(selected)));
    }

    #[test]
    fn a_pending_undo_cannot_make_a_second_writer_skip_a_choice() {
        let path = std::env::temp_dir().join(format!("chosen-pending-{}.sqlite3", std::process::id()));
        let mut first = ChosenSettings::open(&path).unwrap();
        let mut second = ChosenSettings::open(&path).unwrap();
        let digest = "a".repeat(64);
        let selected = Threads { generation: 7, prompt: 14, card: false };
        first.choose(&digest, &digest, 8192, selected).unwrap();
        let tx = first.conn.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
        tx.execute("DELETE FROM chosen", []).unwrap();
        assert_eq!(second.choose(&digest, &digest, 8192, selected), Err(StoreError::Unavailable));
        tx.commit().unwrap();
        second.choose(&digest, &digest, 8192, selected).unwrap();
        assert_eq!(first.current(&digest, &digest, 8192), Ok(Some(selected)));
        assert_eq!(first.undo(&digest, &digest, 8192), Ok(None));
        drop((first, second));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn choices_of_the_first_form_are_kept() {
        let digest = "a".repeat(64);
        let path = std::env::temp_dir().join(format!("autoference-first-form-{}.sqlite3", std::process::id()));
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA secure_delete=OFF;").unwrap();
        crate::workload_measurement::initialize(&mut conn, APP_ID, &[&SCHEMA.replace(CARD, "")]).unwrap();
        for prompt in [14, 28] {
            conn.execute("INSERT INTO chosen(model,runtime,context,generation,prompt) VALUES(?1,?1,8192,7,?2)", params![digest, prompt]).unwrap();
        }
        keep_first_form(&mut conn).unwrap();
        // Nothing left to do the second time.
        keep_first_form(&mut conn).unwrap();
        check_schema(&conn, APP_ID, &[SCHEMA]).unwrap();
        // Two rows with the digest twice, and no copy in released pages.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(String::from_utf8_lossy(&bytes).matches(&digest).count(), 4);
        let mut store = ChosenSettings { conn, budget: current_budget, card_bytes: Box::new(|_, _| None) };
        assert_eq!(store.current(&digest, &digest, 8_192), Ok(Some(Threads { generation: 7, prompt: 28, card: false })));
        assert_eq!(store.undo(&digest, &digest, 8_192), Ok(Some(Threads { generation: 7, prompt: 14, card: false })));
        drop(store);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_strange_database_with_the_same_table_is_left_alone() {
        let mut conn = Connection::open_in_memory().unwrap();
        let first = SCHEMA.replace(CARD, "");
        conn.execute_batch(&format!("{first}; CREATE VIEW other AS SELECT model FROM chosen")).unwrap();
        keep_first_form(&mut conn).unwrap();
        let kept: String = conn.query_row("SELECT sql FROM sqlite_schema WHERE name='chosen'", [], |row| row.get(0)).unwrap();
        assert_eq!(kept, first);
    }

    #[test]
    fn another_database_and_an_impossible_setting_are_refused() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE other(x)").unwrap();
        assert!(ChosenSettings::from(conn).is_err());
        let path = std::env::temp_dir().join(format!("chosen-settings-refused-{}", std::process::id()));
        let mut store = ChosenSettings::open(&path).unwrap();
        let digest = "a".repeat(64);
        for (model, generation) in [("short", 1), (digest.as_str(), 0)] {
            assert!(store.choose(model, &digest, 8_192, Threads { generation, prompt: 1, card: false }).is_err());
        }
        drop(store);
        std::fs::remove_file(&path).unwrap();
    }
}
