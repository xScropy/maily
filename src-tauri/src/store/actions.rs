//! Local changes, the queue that carries them to the server, and undo.

use super::Store;
use crate::error::Result;
use crate::model::*;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// Seconds a move waits before it is sent, so Undo is instant.
const MOVE_DELAY: i64 = 7;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub id: String,
    pub folder: Folder,
    pub unread: bool,
    pub starred: bool,
    pub snooze_until: Option<i64>,
}

pub type UndoSet = Vec<Before>;

#[derive(Debug, Clone)]
pub struct QueuedAction {
    pub id: i64,
    pub remote_id: String,
    pub kind: ActionKind,
    pub tries: i64,
    pub before: Before,
}

fn enqueue(db: &Connection, before: &Before, kind: ActionKind, not_before: i64) -> Result<()> {
    db.execute(
        "INSERT INTO actions(account_id,message,remote_id,kind,not_before,before_json)
         SELECT account_id,id,remote_id,?2,?3,?4 FROM messages WHERE id=?1",
        params![before.id, kind.as_str(), not_before, serde_json::to_string(before)?],
    )?;
    Ok(())
}

fn restore(db: &Connection, b: &Before) -> rusqlite::Result<usize> {
    db.execute(
        "UPDATE messages SET folder=?2, unread=?3, starred=?4, snooze_until=?5 WHERE id=?1",
        params![b.id, b.folder.as_str(), b.unread, b.starred, b.snooze_until],
    )
}

impl Store {
    /// Changes whole conversations here at once and queues the same change for the server.
    pub fn act(&self, ids: &[String], kind: ActionKind) -> Result<UndoSet> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut undo: UndoSet = vec![];
        for id in ids {
            // Starring marks one message. Everything else covers its conversation in the same folder.
            let scope = if matches!(kind, ActionKind::Star) {
                "id=?1"
            } else if matches!(kind, ActionKind::Unread) {
                // One unread message is enough to bring the conversation back up.
                "id=?1 AND folder<>'sent'"
            } else if matches!(kind, ActionKind::Read | ActionKind::Unstar) {
                "(account_id,thread_id)=(SELECT account_id,thread_id FROM messages WHERE id=?1)"
            } else {
                "(account_id,thread_id,folder)=(SELECT account_id,thread_id,folder FROM messages WHERE id=?1) AND folder<>'sent'"
            };
            let changes = match kind {
                ActionKind::Read => "unread=1",
                ActionKind::Unread => "unread=0",
                ActionKind::Star => "starred=0",
                ActionKind::Unstar => "starred=1",
                ActionKind::Archive => "folder<>'archive'",
                ActionKind::Trash => "folder<>'trash'",
                ActionKind::Inbox => "(folder<>'inbox' OR snooze_until IS NOT NULL)",
            };
            let found: Vec<Before> = {
                let mut q = tx.prepare_cached(&format!("SELECT id,folder,unread,starred,snooze_until FROM messages WHERE {scope} AND {changes}"))?;
                let rows = q
                    .query_map([id], |r| {
                        Ok(Before {
                            id: r.get(0)?,
                            folder: Folder::parse(&r.get::<_, String>(1)?),
                            unread: r.get(2)?,
                            starred: r.get(3)?,
                            snooze_until: r.get(4)?,
                        })
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                rows
            };
            for b in found {
                if undo.iter().any(|u| u.id == b.id) {
                    continue;
                }
                let set = match kind {
                    ActionKind::Read => "unread=0, opened=1",
                    ActionKind::Unread => "unread=1",
                    ActionKind::Star => "starred=1",
                    ActionKind::Unstar => "starred=0",
                    ActionKind::Archive => "folder='archive', snooze_until=NULL",
                    ActionKind::Trash => "folder='trash', snooze_until=NULL",
                    ActionKind::Inbox => "folder='inbox', snooze_until=NULL",
                };
                tx.execute(&format!("UPDATE messages SET {set} WHERE id=?1"), [&b.id])?;
                // Ending a snooze changes nothing on the server.
                if !(kind == ActionKind::Inbox && b.folder == Folder::Inbox) {
                    enqueue(&tx, &b, kind, if kind.is_move() { now() + MOVE_DELAY } else { now() })?;
                }
                undo.push(b);
            }
        }
        tx.commit()?;
        Ok(undo)
    }

    pub fn undo(&self, set: &UndoSet) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for b in set {
            let Ok((folder, unread, starred)) = tx.query_row("SELECT folder,unread,starred FROM messages WHERE id=?1", [&b.id], |r| {
                Ok((Folder::parse(&r.get::<_, String>(0)?), r.get::<_, bool>(1)?, r.get::<_, bool>(2)?))
            }) else {
                continue;
            };
            restore(&tx, b)?;
            // If the server refuses the reversal, this is the state to go back to.
            let current = Before { folder, unread, starred, ..b.clone() };
            if folder != b.folder {
                let kind = match b.folder {
                    Folder::Trash => ActionKind::Trash,
                    Folder::Archive | Folder::Sent => ActionKind::Archive,
                    Folder::Inbox => ActionKind::Inbox,
                };
                reverse(&tx, &current, &["archive", "trash", "inbox"], kind)?;
            }
            if unread != b.unread {
                reverse(&tx, &current, &["read", "unread"], if b.unread { ActionKind::Unread } else { ActionKind::Read })?;
            }
            if starred != b.starred {
                reverse(&tx, &current, &["star", "unstar"], if b.starred { ActionKind::Star } else { ActionKind::Unstar })?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn snooze(&self, ids: &[String], until: i64) -> Result<UndoSet> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut undo = vec![];
        for id in ids {
            let found: Vec<Before> = {
                let mut q = tx.prepare_cached(
                    "SELECT id,folder,unread,starred,snooze_until FROM messages
                     WHERE (account_id,thread_id)=(SELECT account_id,thread_id FROM messages WHERE id=?1) AND folder='inbox'",
                )?;
                let rows = q
                    .query_map([id], |r| {
                        Ok(Before { id: r.get(0)?, folder: Folder::Inbox, unread: r.get(2)?, starred: r.get(3)?, snooze_until: r.get(4)? })
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                rows
            };
            for b in found {
                tx.execute("UPDATE messages SET snooze_until=?2 WHERE id=?1", params![b.id, until])?;
                undo.push(b);
            }
        }
        tx.commit()?;
        Ok(undo)
    }

    /// Brings back snoozed mail whose time has come. Returns (id, sender, subject) for each conversation.
    pub fn wake_snoozed(&self) -> Result<Vec<(String, String, String)>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let woken: Vec<(String, String, String)> = {
            let mut q = tx.prepare_cached(
                "SELECT id, CASE WHEN from_name='' THEN from_email ELSE from_name END, subject, MAX(date) FROM messages
                 WHERE snooze_until<=?1 GROUP BY account_id, thread_id",
            )?;
            let rows = q.query_map([now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            rows
        };
        if !woken.is_empty() {
            tx.execute("UPDATE messages SET sort_date=snooze_until, snooze_until=NULL WHERE snooze_until<=?1", [now()])?;
        }
        tx.commit()?;
        Ok(woken)
    }

    // ---- the queue ----

    /// Takes the next action that is due for an account and marks it as on its way.
    pub fn next_action(&self, account: &str) -> Result<Option<QueuedAction>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let next = tx
            .query_row(
                "SELECT id,remote_id,kind,tries,before_json FROM actions WHERE account_id=?1 AND sending=0 AND not_before<=?2 ORDER BY id LIMIT 1",
                params![account, now()],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                },
            )
            .map(Some)
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })?;
        let Some((id, remote_id, kind, tries, before)) = next else { return Ok(None) };
        tx.execute("UPDATE actions SET sending=1 WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(Some(QueuedAction {
            id,
            remote_id,
            kind: ActionKind::parse(&kind).unwrap_or(ActionKind::Read),
            tries,
            before: serde_json::from_str(&before)?,
        }))
    }

    pub fn action_done(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM actions WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn action_retry(&self, id: i64, wait: i64) -> Result<()> {
        self.db().execute("UPDATE actions SET sending=0, tries=tries+1, not_before=?2 WHERE id=?1", params![id, now() + wait])?;
        Ok(())
    }

    /// The server refused: put the message back as it was and forget later changes built on this one.
    pub fn action_rejected(&self, a: &QueuedAction) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM actions WHERE message=?1 AND id>=?2", params![a.before.id, a.id])?;
        restore(&tx, &a.before)?;
        tx.commit()?;
        Ok(())
    }

    /// Seconds until something in the queue or outbox is due, if anything is waiting.
    /// Accounts that need a new sign-in don't count: nothing can leave for them yet.
    pub fn next_due(&self) -> Result<Option<i64>> {
        let at: Option<i64> = self.db().query_row(
            "WITH ready AS (SELECT id FROM accounts WHERE status<>'reauth')
             SELECT MIN(t) FROM (SELECT MIN(not_before) t FROM actions WHERE sending=0 AND account_id IN ready
               UNION ALL SELECT MIN(send_at) FROM outbox WHERE sending=0 AND account_id IN ready
               UNION ALL SELECT MIN(snooze_until) FROM messages WHERE snooze_until IS NOT NULL)",
            [],
            |r| r.get(0),
        )?;
        Ok(at.map(|t| (t - now()).max(0)))
    }
}

/// Cancels the queued change if it has not left yet; otherwise queues the opposite.
fn reverse(db: &Connection, b: &Before, family: &[&str], kind: ActionKind) -> Result<()> {
    let list = family.iter().map(|f| format!("'{f}'")).collect::<Vec<_>>().join(",");
    let last: Option<(i64, bool)> = db
        .query_row(&format!("SELECT id, sending FROM actions WHERE message=?1 AND kind IN ({list}) ORDER BY id DESC LIMIT 1"), [&b.id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .ok();
    match last {
        Some((id, false)) => {
            db.execute("DELETE FROM actions WHERE id=?1", [id])?;
        }
        _ => enqueue(db, b, kind, now())?,
    }
    Ok(())
}
