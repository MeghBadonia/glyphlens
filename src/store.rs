//! Keeps settings and past answers in a small SQLite database. Screenshots are never saved.
//! If the database can't be used, Glyphlens still works and just forgets when it closes.
use crate::ollama::{Answer, Sure};
use rusqlite::{params, Connection, OptionalExtension, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Older answers are deleted.
pub const KEEP: u32 = 1000;

pub struct Store {
    db: Option<Connection>,
}

pub fn file() -> Option<PathBuf> {
    let set = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = set(if cfg!(windows) { "APPDATA" } else { "XDG_DATA_HOME" }).or_else(|| Some(std::env::home_dir()?.join(".local/share")))?;
    Some(dir.join("glyphlens").join("glyphlens.db"))
}

fn open(f: &Path) -> Result<Connection> {
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
        // Answers can be private, so other users of the computer can't read them.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
        }
    }
    let db = Connection::open(f)?;
    db.busy_timeout(Duration::from_millis(500))?;
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS answers (
             id INTEGER PRIMARY KEY, time TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
             question TEXT NOT NULL, choice TEXT NOT NULL, answer TEXT NOT NULL, why TEXT NOT NULL, code TEXT NOT NULL,
             sure TEXT NOT NULL, model TEXT NOT NULL, secs REAL NOT NULL, checked INTEGER NOT NULL);",
    )?;
    // Added in a later version. It fails when the column is already there.
    let _ = db.execute("ALTER TABLE answers ADD COLUMN full TEXT NOT NULL DEFAULT ''", []);
    Ok(db)
}

impl Store {
    pub fn open(f: Option<PathBuf>) -> Store {
        let db = f.and_then(|f| open(&f).map_err(|e| eprintln!("Nothing will be saved, because {} can't be used: {e}", f.display())).ok());
        Store { db }
    }

    pub fn works(&self) -> bool {
        self.db.is_some()
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.db.as_ref()?.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional().ok()?
    }

    /// Saves a setting, or goes back to its default with None. Returns false if that failed.
    pub fn set(&self, key: &str, value: Option<&str>) -> bool {
        let Some(db) = &self.db else { return false };
        match value {
            Some(v) => db.execute("INSERT INTO settings VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2", [key, v]),
            None => db.execute("DELETE FROM settings WHERE key = ?1", [key]),
        }
        .is_ok()
    }

    /// The newest answers with their full questions, oldest first.
    pub fn answers(&self, n: u32) -> Vec<(Answer, String)> {
        let read = |db: &Connection| -> Result<Vec<(Answer, String)>> {
            let mut q = db.prepare("SELECT question, choice, answer, why, code, sure, model, secs, checked, full FROM answers ORDER BY id DESC LIMIT ?1")?;
            let rows = q.query_map([n], |r| {
                let a = Answer {
                    question: r.get(0)?,
                    letters: r.get::<_, String>(1)?.chars().collect(),
                    answer: r.get(2)?,
                    why: r.get(3)?,
                    code: r.get(4)?,
                    sure: match r.get::<_, String>(5)?.as_str() {
                        "High" => Sure::High,
                        "Medium" => Sure::Medium,
                        "Low" => Sure::Low,
                        _ => Sure::Unknown,
                    },
                    model: r.get(6)?,
                    secs: r.get(7)?,
                    checked: r.get(8)?,
                };
                Ok((a, r.get(9)?))
            })?;
            rows.collect()
        };
        let mut v = self.db.as_ref().and_then(|db| read(db).ok()).unwrap_or_default();
        v.reverse();
        v
    }

    /// Saves an answer with its full question, by which it is recognised later.
    pub fn save(&self, a: &Answer, full: &str) {
        let Some(db) = &self.db else { return };
        let choice: String = a.letters.iter().collect();
        let done = db.execute(
            "INSERT INTO answers (question, choice, answer, why, code, sure, model, secs, checked, full) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![a.question, choice, a.answer, a.why, a.code, format!("{:?}", a.sure), a.model, a.secs, a.checked, full],
        );
        if done.is_ok() {
            let _ = db.execute("DELETE FROM answers WHERE id <= (SELECT MAX(id) FROM answers) - ?1", [KEEP]);
        }
    }

    /// Deletes every saved answer. Settings stay.
    pub fn clear(&self) -> bool {
        // The checkpoint and VACUUM make sure the text is really gone from the files.
        self.db.as_ref().is_some_and(|db| db.execute_batch("DELETE FROM answers; VACUUM; PRAGMA wal_checkpoint(TRUNCATE);").is_ok())
    }
}
