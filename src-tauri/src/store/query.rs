//! Reading mail back for the interface.

use super::messages::json;
use super::Store;
use crate::error::{Error, Result};
use crate::model::*;
use rusqlite::{named_params, params, Row};

const ROW: &str = "m.id,m.account_id,m.from_name,m.from_email,m.to_json,m.subject,m.snippet,m.summary,m.sort_date,t_unread,t_starred,t_files,m.grp,m.reason,cnt,m.snooze_until";

fn thread_row(r: &Row) -> rusqlite::Result<ThreadRow> {
    Ok(ThreadRow {
        id: r.get(0)?,
        account_id: r.get(1)?,
        from: Person { name: r.get(2)?, email: r.get(3)? },
        to: json(r.get(4)?),
        subject: r.get(5)?,
        snippet: r.get(6)?,
        summary: r.get(7)?,
        date: r.get(8)?,
        unread: r.get(9)?,
        starred: r.get(10)?,
        has_attachments: r.get(11)?,
        group: Group::parse(&r.get::<_, String>(12)?),
        reason: r.get(13)?,
        count: r.get(14)?,
        snooze_until: r.get(15)?,
    })
}

/// Conversations as a subquery: one row each, naming the newest message in the view.
/// It touches only indexed columns; the texts are looked up for the few rows shown.
///
/// `pos` packs date and row number into one value, so the newest message is unambiguous.
/// SQLite takes `n` and `grp` from the row that holds the single MAX() in the query, which is
/// why the other totals use SUM. Doing this with window functions took five times as long.
fn threads(filter: &str) -> String {
    format!(
        "(SELECT n, account_id, grp, MAX(sort_date * 2147483648 + n) AS pos, COUNT(*) AS cnt, SUM(unread)>0 AS t_unread,
            SUM(starred)>0 AS t_starred, SUM(has_attachments)>0 AS t_files
          FROM messages m WHERE (:account IS NULL OR account_id=:account) AND {filter}
          GROUP BY account_id, thread_id)"
    )
}

fn view_filter(view: &str) -> &'static str {
    match view {
        "starred" => "starred=1 AND folder<>'trash'",
        "snoozed" => "snooze_until IS NOT NULL",
        "sent" => "folder='sent'",
        "archive" => "folder='archive'",
        "trash" => "folder='trash'",
        "all" => "folder<>'trash'",
        _ => "folder='inbox' AND snooze_until IS NULL",
    }
}

/// Turns what was typed into a safe prefix search.
fn match_text(search: &str) -> Option<String> {
    let terms: Vec<String> = search
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

impl Store {
    pub fn list(&self, q: &ListQuery) -> Result<Page> {
        let terms = match_text(&q.search);
        if !q.search.trim().is_empty() && terms.is_none() {
            return Ok(Page { total: 0, items: vec![] });
        }
        let mut filter = view_filter(&q.view).to_string();
        if terms.is_some() {
            filter.push_str(" AND n IN (SELECT rowid FROM search WHERE search MATCH :terms)");
        } else {
            filter.push_str(" AND :terms IS NULL");
        }
        let group = if q.view == "suggested" { Some(Group::Suggested) } else { q.group };
        let from = format!("FROM {} WHERE (:grp IS NULL OR grp=:grp)", threads(&filter));
        let grp = group.map(Group::as_str);
        let db = self.db();
        let total = db.prepare_cached(&format!("SELECT COUNT(*) {from}"))?.query_row(
            named_params! {":account": q.account, ":terms": terms, ":grp": grp},
            |r| r.get(0),
        )?;
        let mut stmt = db.prepare_cached(&format!("SELECT {ROW} FROM (SELECT * {from} ORDER BY pos DESC LIMIT :limit OFFSET :offset) x JOIN messages m ON m.n=x.n ORDER BY x.pos DESC"))?;
        let items = stmt
            .query_map(
                named_params! {":account": q.account, ":terms": terms, ":grp": grp, ":limit": q.limit.clamp(1, 500), ":offset": q.offset.max(0)},
                thread_row,
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { total, items })
    }

    /// Every message in the same conversation, oldest first.
    pub fn thread(&self, id: &str) -> Result<Vec<MessageView>> {
        let db = self.db();
        let mut q = db.prepare_cached(
            "SELECT id,account_id,thread_id,folder,from_name,from_email,to_json,cc_json,subject,snippet,date,unread,starred,grp,reason,summary,
                facts_json,attachments_json,signals_json
             FROM messages WHERE (account_id,thread_id)=(SELECT account_id,thread_id FROM messages WHERE id=?1)
               AND (folder<>'trash' OR (SELECT folder FROM messages WHERE id=?1)='trash')
             ORDER BY date, n",
        )?;
        let rows = q.query_map([id], |r| {
            let signals: Signals = json(r.get(18)?);
            Ok(MessageView {
                id: r.get(0)?,
                account_id: r.get(1)?,
                thread_id: r.get(2)?,
                folder: Folder::parse(&r.get::<_, String>(3)?),
                from: Person { name: r.get(4)?, email: r.get(5)? },
                to: json(r.get(6)?),
                cc: json(r.get(7)?),
                subject: r.get(8)?,
                snippet: r.get(9)?,
                date: r.get(10)?,
                unread: r.get(11)?,
                starred: r.get(12)?,
                group: Group::parse(&r.get::<_, String>(13)?),
                reason: r.get(14)?,
                summary: r.get(15)?,
                facts: json(r.get(16)?),
                attachments: json(r.get(17)?),
                can_unsubscribe: !signals.unsubscribe.is_empty(),
                auth_failed: signals.auth_pass == Some(false),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn message(&self, id: &str) -> Result<MessageView> {
        self.thread(id)?.into_iter().find(|m| m.id == id).ok_or_else(|| Error::user("That email is no longer here."))
    }

    /// (account, remote id, html, text, signals, Message-ID, References)
    pub fn raw(&self, id: &str) -> Result<RawMessage> {
        self.db()
            .query_row(
                "SELECT m.account_id,m.remote_id,b.html,b.text,m.signals_json,m.message_id,m.refs,m.thread_id
                 FROM messages m JOIN bodies b ON b.n=m.n WHERE m.id=?1",
                [id],
                |r| {
                    Ok(RawMessage {
                        account_id: r.get(0)?,
                        remote_id: r.get(1)?,
                        html: r.get(2)?,
                        text: r.get(3)?,
                        signals: json(r.get(4)?),
                        message_id: r.get(5)?,
                        references: r.get(6)?,
                        thread_id: r.get(7)?,
                    })
                },
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Error::user("That email is no longer here."),
                e => e.into(),
            })
    }

    pub fn counts(&self) -> Result<Counts> {
        let db = self.db();
        let inbox = threads(view_filter("inbox"));
        let mut c = Counts::default();
        {
            let mut q = db.prepare_cached(&format!(
                "SELECT account_id, SUM(t_unread), SUM(t_unread AND grp='important'), SUM(grp='suggested') FROM {inbox} GROUP BY account_id"
            ))?;
            let mut rows = q.query(named_params! {":account": None::<String>})?;
            while let Some(r) = rows.next()? {
                let unread: i64 = r.get(1)?;
                c.per_account.insert(r.get(0)?, unread);
                c.inbox_unread += unread;
                c.important_unread += r.get::<_, i64>(2)?;
                c.suggested += r.get::<_, i64>(3)?;
            }
        }
        c.snoozed = db.query_row("SELECT COUNT(DISTINCT account_id||thread_id) FROM messages WHERE snooze_until IS NOT NULL", [], |r| r.get(0))?;
        c.drafts = db.query_row("SELECT COUNT(*) FROM drafts", [], |r| r.get(0))?;
        Ok(c)
    }

    pub fn brief(&self, account: Option<&str>) -> Result<Brief> {
        let db = self.db();
        let inbox = threads(view_filter("inbox"));
        let (need, normal, low, suggested): (i64, i64, i64, i64) = db.prepare_cached(&format!(
            "SELECT COALESCE(SUM(grp='important' AND t_unread),0), COALESCE(SUM(grp='normal' AND t_unread),0),
                    COALESCE(SUM(grp='low' AND t_unread),0), COALESCE(SUM(grp='suggested'),0) FROM {inbox}"
        ))?.query_row(named_params! {":account": account}, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        let need_you: Vec<ThreadRow> = db
            .prepare_cached(&format!("SELECT {ROW} FROM (SELECT * FROM {inbox} WHERE grp='important' AND t_unread ORDER BY pos DESC LIMIT 6) x JOIN messages m ON m.n=x.n ORDER BY x.pos DESC"))?
            .query_map(named_params! {":account": account}, thread_row)?
            .collect::<rusqlite::Result<_>>()?;

        let mut highlights = vec![];
        let mut q = db.prepare_cached(
            "SELECT id, subject, facts_json, date FROM messages
             WHERE folder='inbox' AND snooze_until IS NULL AND unread=1 AND grp IN ('important','normal') AND date>?1 AND (?2 IS NULL OR account_id=?2)
             ORDER BY date DESC LIMIT 40",
        )?;
        let mut rows = q.query(params![now() - 3 * 86400, account])?;
        while let Some(r) = rows.next()? {
            if highlights.len() >= 5 {
                break;
            }
            let facts: Vec<Fact> = json(r.get(2)?);
            let date: i64 = r.get(3)?;
            // Codes go stale within minutes; meeting links are shown under meetings.
            let pick = facts.into_iter().rev().find(|f| match f.kind.as_str() {
                "code" => now() - date < 15 * 60,
                "amount" => true,
                // "Today" and "tomorrow" lose their meaning away from the email.
                "date" => !["today", "tomorrow", "tonight"].iter().any(|w| f.text.to_lowercase().starts_with(w)),
                _ => false,
            });
            if let Some(fact) = pick {
                let subject: String = r.get(1)?;
                let about = subject.trim_start_matches(|c: char| !c.is_alphanumeric());
                let about = ["Re:", "RE:", "Fwd:", "FW:"].iter().find_map(|p| about.strip_prefix(p)).unwrap_or(about).trim().to_string();
                highlights.push(Highlight { id: r.get(0)?, about, fact });
            }
        }
        let rest = normal + low + suggested;
        let headline = match (need, rest) {
            (0, 0) => "You're all caught up.".to_string(),
            (0, _) => "Nothing needs you right now.".to_string(),
            (1, 0) => "One email needs you.".to_string(),
            (n, 0) => format!("{n} emails need you."),
            (1, r) => format!("One email needs you, {r} can wait."),
            (n, r) => format!("{n} emails need you, {r} can wait."),
        };
        Ok(Brief { headline, need_you, need_you_total: need, normal, low, suggested, highlights })
    }

    /// People you have mailed or heard from, for address completion.
    pub fn contacts(&self, typed: &str) -> Result<Vec<Person>> {
        let like = format!("%{}%", typed.replace(['%', '_'], ""));
        let db = self.db();
        let mut q = db.prepare_cached(
            "SELECT m.from_email, MAX(m.from_name), COALESCE(s.written,0) w FROM messages m LEFT JOIN senders s ON s.email=m.from_email
             WHERE m.folder<>'sent' AND (m.from_email LIKE ?1 OR m.from_name LIKE ?1) AND m.grp IN ('important','normal')
             GROUP BY m.from_email
             UNION SELECT s.email, '', s.written FROM senders s WHERE s.written>0 AND s.email LIKE ?1
               AND NOT EXISTS(SELECT 1 FROM messages m WHERE m.from_email=s.email)
             ORDER BY 3 DESC, 1 LIMIT 6",
        )?;
        let rows = q.query_map([like], |r| Ok(Person { email: r.get(0)?, name: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub struct RawMessage {
    pub account_id: String,
    pub remote_id: String,
    pub html: String,
    pub text: String,
    pub signals: Signals,
    pub message_id: String,
    pub references: String,
    pub thread_id: String,
}
