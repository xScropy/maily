//! Everything Maily keeps on disk, in one SQLite file.

mod actions;
mod compose;
mod messages;
mod query;

pub use actions::UndoSet;
pub use compose::OutboxItem;
pub use messages::NewMail;
pub use query::RawMessage;

use crate::error::Result;
use crate::model::*;
use crate::triage::Learner;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub struct Store {
    conn: Mutex<Connection>,
    learner: Mutex<Learner>,
}

const COLORS: [&str; 6] = ["#c75b7a", "#d99136", "#5f8f7b", "#6f7fc4", "#a86fb5", "#4f94a8"];

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn prepare(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA cache_size=-8000;")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            conn.execute_batch(&format!("BEGIN;{}PRAGMA user_version=1;COMMIT;", include_str!("schema.sql")))?;
        }
        // Anything that was mid-flight when the app closed goes back in the queue.
        // Mail is the exception: it may already have been sent, so it returns as a draft.
        conn.execute("UPDATE actions SET sending=0", [])?;
        let store = Self { conn: Mutex::new(conn), learner: Mutex::new(Learner::default()) };
        store.recover_interrupted_sends()?;
        if let Some(bytes) = store.setting_bytes("learner")? {
            *store.learner.lock().unwrap() = Learner::from_bytes(&bytes);
        }
        Ok(store)
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---- settings ----

    pub fn setting_bytes(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.db().query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting_bytes(&self, key: &str, value: &[u8]) -> Result<()> {
        self.db().execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        Ok(self.setting_bytes("settings")?.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.set_setting_bytes("settings", &serde_json::to_vec(s)?)
    }

    // ---- accounts ----

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,provider,email,name,color,status,status_detail,signature FROM accounts ORDER BY created, rowid")?;
        let rows = q.query_map([], |r| {
            Ok(Account {
                id: r.get(0)?,
                provider: ProviderKind::parse(&r.get::<_, String>(1)?).unwrap_or(ProviderKind::Demo),
                email: r.get(2)?,
                name: r.get(3)?,
                color: r.get(4)?,
                status: r.get(5)?,
                status_detail: r.get(6)?,
                signature: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn account(&self, id: &str) -> Result<Account> {
        self.accounts()?.into_iter().find(|a| a.id == id).ok_or_else(|| crate::error::Error::user("That account is no longer connected."))
    }

    /// Adds an account, or refreshes the sign-in of one that is already here.
    pub fn save_account(&self, provider: ProviderKind, email: &str, name: &str, token: Option<&[u8]>) -> Result<Account> {
        let id = format!("{}-{}", provider.as_str(), email.to_lowercase());
        let taken = self.accounts()?;
        let color = COLORS.iter().find(|c| !taken.iter().any(|a| a.color == **c)).unwrap_or(&COLORS[taken.len() % COLORS.len()]);
        self.db().execute(
            "INSERT INTO accounts(id,provider,email,name,color,token,created) VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET token=excluded.token, status='ok', status_detail='',
               name=CASE WHEN excluded.name='' THEN name ELSE excluded.name END",
            params![id, provider.as_str(), email, name, color, token, now()],
        )?;
        self.account(&id)
    }

    pub fn remove_account(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM accounts WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn set_name_if_empty(&self, id: &str, name: &str) -> Result<()> {
        self.db().execute("UPDATE accounts SET name=?2 WHERE id=?1 AND name=''", [id, name])?;
        Ok(())
    }

    pub fn set_signature(&self, id: &str, signature: &str) -> Result<()> {
        self.db().execute("UPDATE accounts SET signature=?2 WHERE id=?1", [id, signature])?;
        Ok(())
    }

    pub fn set_status(&self, id: &str, status: &str, detail: &str) -> Result<bool> {
        let changed = self.db().execute("UPDATE accounts SET status=?2, status_detail=?3 WHERE id=?1 AND (status<>?2 OR status_detail<>?3)", [id, status, detail])?;
        Ok(changed > 0)
    }

    pub fn token(&self, id: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.db().query_row("SELECT token FROM accounts WHERE id=?1", [id], |r| r.get(0)).optional()?.flatten())
    }

    pub fn set_token(&self, id: &str, token: &[u8]) -> Result<()> {
        self.db().execute("UPDATE accounts SET token=?2 WHERE id=?1", params![id, token])?;
        Ok(())
    }

    pub fn cursor(&self, id: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT cursor FROM accounts WHERE id=?1", [id], |r| r.get(0)).optional()?.flatten())
    }

    pub fn set_cursor(&self, id: &str, cursor: Option<&str>) -> Result<()> {
        self.db().execute("UPDATE accounts SET cursor=?2 WHERE id=?1", params![id, cursor])?;
        Ok(())
    }
}
