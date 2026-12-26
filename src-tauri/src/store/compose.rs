//! Drafts and the outbox. Both live on this computer until a message is sent.

use super::Store;
use crate::error::Result;
use crate::model::*;
use rusqlite::{params, OptionalExtension};

#[derive(Debug, Clone)]
pub struct OutboxItem {
    pub id: String,
    pub draft: Draft,
    pub tries: i64,
}

impl Store {
    pub fn drafts(&self) -> Result<Vec<Draft>> {
        let db = self.db();
        let mut q = db.prepare("SELECT json FROM drafts ORDER BY updated DESC")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = vec![];
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn save_draft(&self, mut d: Draft) -> Result<Draft> {
        if d.id.is_empty() {
            d.id = crate::auth::random_id();
        }
        d.updated = now();
        self.db().execute(
            "INSERT INTO drafts(id,json,updated) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET json=excluded.json, updated=excluded.updated",
            params![d.id, serde_json::to_string(&d)?, d.updated],
        )?;
        Ok(d)
    }

    pub fn delete_draft(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM drafts WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn queue_send(&self, mut d: Draft, delay: i64) -> Result<String> {
        if d.id.is_empty() {
            d.id = crate::auth::random_id();
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO outbox(id,account_id,json,send_at) VALUES(?1,?2,?3,?4)",
            params![d.id, d.account_id, serde_json::to_string(&d)?, now() + delay],
        )?;
        tx.execute("DELETE FROM drafts WHERE id=?1", [&d.id])?;
        tx.commit()?;
        Ok(d.id)
    }

    /// Takes a message back out of the outbox. `None` means it has already left.
    pub fn cancel_send(&self, id: &str) -> Result<Option<Draft>> {
        let json: Option<String> =
            self.db().query_row("DELETE FROM outbox WHERE id=?1 AND sending=0 RETURNING json", [id], |r| r.get(0)).optional()?;
        json.map(|j| self.save_draft(serde_json::from_str(&j)?)).transpose()
    }

    pub fn next_send(&self, account: &str) -> Result<Option<OutboxItem>> {
        let row: Option<(String, String, i64)> = self
            .db()
            .query_row(
                "UPDATE outbox SET sending=1 WHERE id=(SELECT id FROM outbox WHERE account_id=?1 AND sending=0 AND send_at<=?2 ORDER BY send_at LIMIT 1)
                 RETURNING id,json,tries",
                params![account, now()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        row.map(|(id, json, tries)| Ok(OutboxItem { id, draft: serde_json::from_str(&json)?, tries })).transpose()
    }

    pub fn send_done(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM outbox WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn send_retry(&self, id: &str, wait: i64) -> Result<()> {
        self.db().execute("UPDATE outbox SET sending=0, tries=tries+1, send_at=?2 WHERE id=?1", params![id, now() + wait])?;
        Ok(())
    }

    /// A message that could not be sent becomes a draft again, so nothing is lost.
    pub fn send_failed(&self, item: &OutboxItem) -> Result<()> {
        self.save_draft(item.draft.clone())?;
        self.send_done(&item.id)
    }

    pub(super) fn recover_interrupted_sends(&self) -> Result<()> {
        let stuck: Vec<String> = {
            let db = self.db();
            let mut q = db.prepare("DELETE FROM outbox WHERE sending=1 RETURNING json")?;
            let rows = q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            rows
        };
        for json in stuck {
            self.save_draft(serde_json::from_str(&json)?)?;
        }
        Ok(())
    }
}
