//! The thread settings a person chose per model and AI software, on this
//! computer only. Each choice is kept until it is undone, so undo returns to
//! the one before it and at last to the standard. Holds digests and thread
//! counts, never a path or a name.
use crate::workload_measurement::{initialize_erasable, StoreError};
use autoference_core::thread_settings::Threads;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const APP_ID: i64 = 0x4155_5453; // AUTS
const SCHEMA: &str = "CREATE TABLE chosen(
    place INTEGER PRIMARY KEY,
    model TEXT NOT NULL CHECK(length(model)=64),
    runtime TEXT NOT NULL CHECK(length(runtime)=64),
    generation INTEGER NOT NULL CHECK(generation BETWEEN 1 AND 65536),
    prompt INTEGER NOT NULL CHECK(prompt BETWEEN 1 AND 65536)
    ) STRICT";

pub struct ChosenSettings {
    conn: Connection,
}

impl ChosenSettings {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::from(Connection::open(path)?)
    }

    fn from(mut conn: Connection) -> Result<Self, StoreError> {
        initialize_erasable(&mut conn, APP_ID, &[SCHEMA])?;
        Ok(Self { conn })
    }

    /// `None` is the standard.
    pub fn current(&self, model: &str, runtime: &str) -> Result<Option<Threads>, StoreError> {
        Ok(self.conn.query_row(
            "SELECT generation,prompt FROM chosen WHERE model=?1 AND runtime=?2 ORDER BY place DESC LIMIT 1",
            [model, runtime], |row| Ok(Threads { generation: row.get(0)?, prompt: row.get(1)? })).optional()?)
    }

    /// Choosing what is already in use adds nothing to undo.
    pub fn choose(&mut self, model: &str, runtime: &str, threads: Threads) -> Result<(), StoreError> {
        if self.current(model, runtime)? != Some(threads) {
            self.conn.execute("INSERT INTO chosen(model,runtime,generation,prompt) VALUES(?1,?2,?3,?4)",
                params![model, runtime, threads.generation, threads.prompt])?;
        }
        Ok(())
    }

    /// Back to the choice before the last one; returns what is now in use.
    pub fn undo(&mut self, model: &str, runtime: &str) -> Result<Option<Threads>, StoreError> {
        self.conn.execute("DELETE FROM chosen WHERE place=(SELECT max(place) FROM chosen WHERE model=?1 AND runtime=?2)",
            [model, runtime])?;
        self.current(model, runtime)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_returns_to_the_earlier_choice_and_then_to_the_standard() {
        let [model, other, runtime] = ["a", "b", "c"].map(|c| c.repeat(64));
        let threads = |generation, prompt| Threads { generation, prompt };
        let folder = std::env::temp_dir().join(format!("chosen-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("chosen.sqlite3");
        let mut store = ChosenSettings::open(&path).unwrap();
        assert_eq!(store.undo(&model, &runtime), Ok(None));
        store.choose(&model, &runtime, threads(14, 14)).unwrap();
        store.choose(&other, &runtime, threads(3, 3)).unwrap();
        store.choose(&model, &runtime, threads(7, 28)).unwrap();
        store.choose(&model, &runtime, threads(7, 28)).unwrap();
        drop(store);
        // Kept after a restart, and per model.
        let mut store = ChosenSettings::open(&path).unwrap();
        assert_eq!(store.current(&model, &runtime), Ok(Some(threads(7, 28))));
        assert_eq!(store.undo(&model, &runtime), Ok(Some(threads(14, 14))));
        assert_eq!(store.undo(&model, &runtime), Ok(None));
        assert_eq!(store.current(&other, &runtime), Ok(Some(threads(3, 3))));
        drop(store);
        std::fs::remove_dir_all(&folder).unwrap();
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
            assert!(store.choose(model, &digest, Threads { generation, prompt: 1 }).is_err());
        }
        drop(store);
        std::fs::remove_file(&path).unwrap();
    }
}
