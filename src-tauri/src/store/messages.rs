//! Saving messages as they arrive, and sorting them.

use super::Store;
use crate::error::Result;
use crate::model::*;
use crate::triage::{self, extract, Input, Sender};
use rusqlite::{params, Connection, OptionalExtension, Row};

/// Mail that has just arrived and may deserve a notification.
#[derive(Debug, Clone)]
pub struct NewMail {
    pub id: String,
    pub from: String,
    pub subject: String,
    pub summary: String,
    pub group: Group,
    pub date: i64,
}

/// The parts of a stored message that sorting looks at.
struct Stored {
    n: i64,
    me: String,
    from: Person,
    to: Vec<Person>,
    cc: Vec<Person>,
    subject: String,
    fresh: String,
    signals: Signals,
    starred: bool,
}

impl Stored {
    const SQL: &'static str = "SELECT m.n, a.email, m.from_name, m.from_email, m.to_json, m.cc_json, m.subject, b.fresh, m.signals_json, m.starred
        FROM messages m JOIN accounts a ON a.id=m.account_id JOIN bodies b ON b.n=m.n";

    fn read(r: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            n: r.get(0)?,
            me: r.get(1)?,
            from: Person { name: r.get(2)?, email: r.get(3)? },
            to: json(r.get(4)?),
            cc: json(r.get(5)?),
            subject: r.get(6)?,
            fresh: r.get(7)?,
            signals: json(r.get(8)?),
            starred: r.get(9)?,
        })
    }

    fn input(&self) -> Input<'_> {
        Input {
            me: &self.me,
            from: &self.from,
            to: &self.to,
            cc: &self.cc,
            subject: &self.subject,
            text: &self.fresh,
            signals: &self.signals,
            starred: self.starred,
        }
    }
}

pub(super) fn json<T: serde::de::DeserializeOwned + Default>(s: String) -> T {
    serde_json::from_str(&s).unwrap_or_default()
}

fn sender(db: &Connection, email: &str) -> rusqlite::Result<Sender> {
    let mut s = db
        .query_row("SELECT written, preferred FROM senders WHERE email=?1", [email], |r| {
            Ok(Sender { written: r.get(0)?, preferred: r.get::<_, Option<String>>(1)?.map(|g| Group::parse(&g)), ..Default::default() })
        })
        .optional()?
        .unwrap_or_default();
    (s.received, s.opened) = db.query_row(
        "SELECT COUNT(*), COALESCE(SUM(opened OR NOT unread),0) FROM messages WHERE from_email=?1 AND folder<>'sent'",
        [email],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(s)
}

impl Store {
    /// Saves a page of messages in one transaction. Returns those that are new.
    pub fn save_messages(&self, account: &str, batch: &[RemoteMessage], gen: i64) -> Result<Vec<NewMail>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut fresh_mail = vec![];
        for m in batch {
            let id = format!("{account}:{}", m.remote_id);
            let from_email = m.from.email.to_lowercase();
            let existing: Option<i64> = tx.query_row("SELECT n FROM messages WHERE id=?1", [&id], |r| r.get(0)).optional()?;
            if let Some(n) = existing {
                tx.execute("UPDATE messages SET gen=?2 WHERE n=?1", params![n, gen])?;
                apply_flags(&tx, &id, m.folder, m.unread, m.starred)?;
                continue;
            }
            let fresh = extract::fresh_text(&m.html, &m.text);
            let bulk = m.signals.bulk || m.signals.list_id;
            let summary = extract::summary(&m.subject, &fresh);
            let facts = extract::facts(&m.subject, &fresh, bulk);
            let snippet = if m.snippet.is_empty() { extract::clip(&fresh.replace('\n', " "), 160) } else { m.snippet.clone() };
            tx.execute(
                "INSERT INTO messages(id,account_id,remote_id,thread_id,folder,from_name,from_email,to_json,cc_json,subject,snippet,date,sort_date,
                   unread,starred,has_attachments,attachments_json,signals_json,message_id,refs,summary,facts_json,gen)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)",
                params![
                    id, account, m.remote_id, m.thread_id, m.folder.as_str(), m.from.name, from_email,
                    serde_json::to_string(&m.to)?, serde_json::to_string(&m.cc)?, m.subject, snippet, m.date,
                    m.unread, m.starred, m.has_attachments, serde_json::to_string(&m.attachments)?, serde_json::to_string(&m.signals)?,
                    m.message_id, m.references, summary, serde_json::to_string(&facts)?, gen
                ],
            )?;
            let n = tx.last_insert_rowid();
            tx.execute("INSERT INTO bodies(n,html,text,fresh) VALUES(?1,?2,?3,?4)", params![n, m.html, m.text, fresh])?;
            let searchable: String = extract::plain_text(&m.html, &m.text).chars().take(20_000).collect();
            tx.execute(
                "INSERT INTO search(rowid,subject,sender,body) VALUES(?1,?2,?3,?4)",
                params![n, m.subject, format!("{} {}", m.from.name, from_email), searchable],
            )?;
            if m.folder == Folder::Sent {
                for p in &m.to {
                    tx.execute(
                        "INSERT INTO senders(email,written) VALUES(?1,1) ON CONFLICT(email) DO UPDATE SET written=written+1",
                        [p.email.to_lowercase()],
                    )?;
                }
            }
            let group = self.sort_one(&tx, n)?;
            if m.folder == Folder::Inbox && m.unread {
                fresh_mail.push(NewMail {
                    id,
                    from: if m.from.name.is_empty() { m.from.email.clone() } else { m.from.name.clone() },
                    subject: m.subject.clone(),
                    summary,
                    group,
                    date: m.date,
                });
            }
        }
        tx.commit()?;
        Ok(fresh_mail)
    }

    fn sort_one(&self, db: &Connection, n: i64) -> Result<Group> {
        let stored = db.query_row(&format!("{} WHERE m.n=?1", Stored::SQL), [n], Stored::read)?;
        self.sort_stored(db, &stored)
    }

    fn sort_stored(&self, db: &Connection, m: &Stored) -> Result<Group> {
        let v = triage::sort(&m.input(), &sender(db, &m.from.email)?, &self.learner.lock().unwrap());
        db.execute("UPDATE messages SET grp=?2, reason=?3 WHERE n=?1 AND grp_by_user=0", params![m.n, v.group.as_str(), v.reason])?;
        Ok(v.group)
    }

    /// Sorts stored mail again, for one sender or for a whole account.
    pub fn resort(&self, account: Option<&str>, from: Option<&str>) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let rows: Vec<Stored> = {
            let mut q = tx.prepare(&format!(
                "{} WHERE m.grp_by_user=0 AND m.folder<>'sent' AND (?1 IS NULL OR m.account_id=?1) AND (?2 IS NULL OR m.from_email=?2)",
                Stored::SQL
            ))?;
            let rows = q.query_map(params![account, from], Stored::read)?.collect::<rusqlite::Result<_>>()?;
            rows
        };
        for m in &rows {
            self.sort_stored(&tx, m)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Records your correction: fixes these messages, remembers the sender and teaches the model.
    pub fn set_group(&self, ids: &[String], group: Group) -> Result<()> {
        let mut senders = vec![];
        {
            let mut db = self.db();
            let tx = db.transaction()?;
            let mut learner = self.learner.lock().unwrap();
            for id in ids {
                let Some(m) = tx.query_row(&format!("{} WHERE m.id=?1", Stored::SQL), [id], Stored::read).optional()? else { continue };
                learner.teach(&m.input(), group);
                tx.execute(
                    "UPDATE messages SET grp=?2, grp_by_user=1, reason='You sorted this one' WHERE n=?1",
                    params![m.n, group.as_str()],
                )?;
                tx.execute(
                    "INSERT INTO senders(email,preferred) VALUES(?1,?2) ON CONFLICT(email) DO UPDATE SET preferred=excluded.preferred",
                    [&m.from.email, group.as_str()],
                )?;
                senders.push(m.from.email);
            }
            tx.execute("INSERT INTO settings(key,value) VALUES('learner',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [learner.to_bytes()])?;
            tx.commit()?;
        }
        senders.sort();
        senders.dedup();
        for s in senders {
            self.resort(None, Some(&s))?;
        }
        Ok(())
    }

    /// Applies a server-side change, unless a local change to the same message is still waiting to go out.
    pub fn update_flags(&self, account: &str, f: &FlagUpdate) -> Result<()> {
        apply_flags(&self.db(), &format!("{account}:{}", f.remote_id), f.folder, f.unread, f.starred)?;
        Ok(())
    }

    /// (remote id, folder, unread, starred, date) of everything stored for an account.
    pub fn states(&self, account: &str) -> Result<Vec<(String, Folder, bool, bool, i64)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT remote_id, folder, unread, starred, date FROM messages WHERE account_id=?1")?;
        let rows = q.query_map([account], |r| Ok((r.get(0)?, Folder::parse(&r.get::<_, String>(1)?), r.get(2)?, r.get(3)?, r.get(4)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn has_message(&self, account: &str, remote_id: &str) -> Result<bool> {
        Ok(self.db().query_row("SELECT 1 FROM messages WHERE id=?1", [format!("{account}:{remote_id}")], |_| Ok(())).optional()?.is_some())
    }

    /// Forgets a message the server no longer has. With `folder`, only if it is still filed there here.
    pub fn delete_remote(&self, account: &str, remote_id: &str, folder: Option<Folder>) -> Result<()> {
        self.db().execute(
            "DELETE FROM messages WHERE id=?1 AND (?2 IS NULL OR folder=?2)",
            params![format!("{account}:{remote_id}"), folder.map(Folder::as_str)],
        )?;
        Ok(())
    }

    /// After a full resync, drops whatever the server did not mention.
    pub fn sweep(&self, account: &str, gen: i64) -> Result<()> {
        self.db().execute("DELETE FROM messages WHERE account_id=?1 AND gen<>?2", params![account, gen])?;
        Ok(())
    }

    pub fn set_attachments(&self, id: &str, list: &[Attachment]) -> Result<()> {
        self.db().execute("UPDATE messages SET attachments_json=?2 WHERE id=?1", params![id, serde_json::to_string(list)?])?;
        Ok(())
    }

    pub fn mark_opened(&self, id: &str) -> Result<()> {
        self.db().execute("UPDATE messages SET opened=1 WHERE id=?1", [id])?;
        Ok(())
    }
}

fn apply_flags(db: &Connection, id: &str, folder: Folder, unread: bool, starred: bool) -> rusqlite::Result<usize> {
    db.execute(
        "UPDATE messages SET folder=?2, unread=?3, starred=?4,
           snooze_until=CASE WHEN ?2='inbox' THEN snooze_until END
         WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM actions WHERE message=?1)",
        params![id, folder.as_str(), unread, starred],
    )
}
