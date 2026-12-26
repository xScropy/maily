//! Gmail with an app password, over IMAP and SMTP. Needs no Google Cloud project.
//!
//! "All Mail" holds every message once, with Gmail's labels attached, so together with
//! Trash it gives the same picture as the Gmail API.

use super::wire::{quote, submit, Imap, Value};
use super::{parse, Batch, DAYS};
use crate::auth::{vault, Net};
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::Store;
use base64::{engine::general_purpose::STANDARD, Engine};
use mail_parser::MessageParser;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const PAGE: usize = 50;
/// Bodies are read up to this size. Attachments are fetched only when asked for.
const BODY: usize = 600_000;
/// Seconds between full comparisons, which catch deletions made elsewhere.
const COMPARE_EVERY: i64 = 900;
const LIGHT: &str = "(X-GM-MSGID FLAGS X-GM-LABELS)";

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    gen: i64,
    full: bool,
    /// Which of the two mailboxes the first sync is working on.
    stage: usize,
    /// The first sync goes from new to old; everything from here up is done.
    below: Option<u32>,
    boxes: [Mailbox; 2],
    compared: i64,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Mailbox {
    validity: u64,
    last: u32,
    modseq: u64,
    exists: u64,
}

// ---- connections ----

fn password(net: &Net, a: &Account) -> Result<String> {
    let sealed = net.sealed(&a.id)?.ok_or(Error::Reauth)?;
    vault::open(&sealed).ok().and_then(|p| String::from_utf8(p).ok()).ok_or(Error::Reauth)
}

/// A connection for this account, and whether it had been used before.
async fn take(net: &Net, a: &Account) -> Result<(Imap, bool)> {
    let kept = net.imap.lock().unwrap().remove(&a.id);
    if let Some((imap, since)) = kept {
        if since.elapsed() < Duration::from_secs(240) {
            return Ok((imap, true));
        }
    }
    Ok((Imap::sign_in(&net.at.imap, &a.email, &password(net, a)?).await?, false))
}

/// Runs a block with a connection. A kept connection may have gone stale, so it gets a second try.
macro_rules! with_imap {
    ($net:expr, $account:expr, |$imap:ident| $body:expr) => {
        loop {
            let (mut connection, reused) = take($net, $account).await?;
            let $imap = &mut connection;
            let result: Result<_> = async { $body }.await;
            match result {
                Err(Error::Offline) if reused => continue,
                Err(Error::Offline) => break Err(Error::Offline),
                other => {
                    $net.imap.lock().unwrap().insert($account.id.clone(), (connection, Instant::now()));
                    break other;
                }
            }
        }
    };
}

/// Checks the address and app password with Gmail and saves the account.
pub async fn connect(net: &Net, store: &Store, email: &str, password: &str) -> Result<Account> {
    let email = email.trim().to_lowercase();
    if !parse::looks_like_email(&email) {
        return Err(Error::user("Enter your full Gmail address."));
    }
    // Google shows the password in groups of four.
    let password: String = password.chars().filter(|c| !c.is_whitespace()).collect();
    // Checked before anything is sent, so a normal password never leaves this computer.
    if password.len() != 16 || !password.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(Error::user("That isn't an app password. Google's app passwords have 16 letters. Your normal Google password won't work here."));
    }
    if store.accounts()?.iter().any(|a| a.provider == ProviderKind::Google && a.email.eq_ignore_ascii_case(&email)) {
        return Err(Error::user("This Gmail account is already connected."));
    }
    let imap = Imap::sign_in(&net.at.imap, &email, &password).await.map_err(|e| match e {
        Error::Reauth => Error::user("Google didn't accept that address and app password. Check the address, or create a new app password."),
        e => e,
    })?;
    let account = store.save_account(ProviderKind::Imap, &email, "", Some(&vault::seal(password.as_bytes())?))?;
    net.imap.lock().unwrap().insert(account.id.clone(), (imap, Instant::now()));
    Ok(account)
}

// ---- sync ----

pub async fn next_page(net: &Net, store: &Store, a: &Account, cursor: Option<&str>) -> Result<Batch> {
    let batch: Result<Batch> = with_imap!(net, a, |imap| {
        let mut cur: Cursor = match cursor {
            Some(c) => serde_json::from_str(c)?,
            None => Cursor { full: true, gen: now(), ..Default::default() },
        };
        let mut batch = if cur.full { first_sync(imap, &mut cur).await? } else { changes(imap, store, a, &mut cur).await? };
        batch.gen = cur.gen;
        batch.cursor = serde_json::to_string(&cur)?;
        Ok(batch)
    });
    let batch = batch?;
    if a.name.is_empty() {
        if let Some(me) = batch.messages.iter().find(|m| m.folder == Folder::Sent && !m.from.name.is_empty()) {
            store.set_name_if_empty(&a.id, &me.from.name)?;
        }
    }
    Ok(batch)
}

fn folder_name(imap: &Imap, i: usize) -> String {
    if i == 0 { imap.all.clone() } else { imap.trash.clone() }
}

fn recent() -> String {
    format!("X-GM-RAW \"newer_than:{DAYS}d\"")
}

async fn first_sync(imap: &mut Imap, cur: &mut Cursor) -> Result<Batch> {
    let i = cur.stage.min(1);
    let open = imap.open(&folder_name(imap, i)).await?;
    if cur.below.is_none() {
        cur.boxes[i] = Mailbox { validity: open.validity, last: open.next.saturating_sub(1) as u32, modseq: open.modseq, exists: open.exists };
    } else if cur.boxes[i].validity != open.validity {
        return Err(Error::CursorExpired);
    }
    // Later arrivals are left to the next check.
    let below = cur.below.unwrap_or(cur.boxes[i].last.saturating_add(1));
    let uids: Vec<u32> = imap.search(&recent()).await?.into_iter().filter(|u| *u < below).collect();
    let chunk = &uids[uids.len().saturating_sub(PAGE)..];
    let messages = fetch_full(imap, i, chunk).await?;
    if chunk.len() == uids.len() {
        cur.stage += 1;
        cur.below = None;
    } else {
        cur.below = chunk.first().copied();
    }
    let done = cur.stage > 1;
    if done {
        cur.full = false;
        cur.compared = now();
    }
    Ok(Batch { messages, more: !done, completes_full: done, ..Default::default() })
}

async fn changes(imap: &mut Imap, store: &Store, a: &Account, cur: &mut Cursor) -> Result<Batch> {
    let mut batch = Batch::default();
    let mut missing = false;
    for i in 0..2 {
        let open = imap.open(&folder_name(imap, i)).await?;
        let state = cur.boxes[i].clone();
        if open.validity != state.validity {
            return Err(Error::CursorExpired);
        }
        let newest = open.next.saturating_sub(1) as u32;
        let new: Vec<u32> = if newest > state.last {
            // A range past the end still names the last message, hence the filter.
            imap.search(&format!("UID {}:{newest}", state.last + 1)).await?.into_iter().filter(|u| *u > state.last).collect()
        } else {
            vec![]
        };
        let chunk = &new[..new.len().min(PAGE)];
        let rest = new.len() - chunk.len();
        let mut unknown = vec![];
        if !chunk.is_empty() {
            for m in imap.fetch(&set(chunk), LIGHT).await? {
                let id = m.get("X-GM-MSGID").str();
                if store.has_message(&a.id, &id)? {
                    batch.flags.extend(flags(&m, i));
                } else {
                    unknown.push(m.get("UID").num() as u32);
                }
            }
            batch.messages.extend(fetch_full(imap, i, &unknown).await?);
        }
        if rest == 0 && open.modseq > state.modseq {
            for m in imap.fetch("1:*", &format!("{LIGHT} (CHANGEDSINCE {})", state.modseq)).await? {
                // A draft that was sent, or mail taken out of spam, shows up as new instead.
                if store.has_message(&a.id, &m.get("X-GM-MSGID").str())? {
                    batch.flags.extend(flags(&m, i));
                }
            }
            cur.boxes[i].modseq = open.modseq;
        }
        missing |= open.exists < state.exists + new.len() as u64;
        cur.boxes[i].exists = open.exists.saturating_sub(rest as u64);
        cur.boxes[i].last = if rest == 0 { newest.max(state.last) } else { *chunk.last().unwrap_or(&state.last) };
        batch.more |= rest > 0;
    }
    if !batch.more && (missing || now() - cur.compared > COMPARE_EVERY) {
        compare(imap, store, a, &mut batch).await?;
        cur.compared = now();
    }
    Ok(batch)
}

/// Compares every recent message with what is stored here, to find moves and deletions.
async fn compare(imap: &mut Imap, store: &Store, a: &Account, batch: &mut Batch) -> Result<()> {
    let mut seen: HashMap<String, FlagUpdate> = HashMap::new();
    let mut complete = true;
    for i in 0..2 {
        imap.open(&folder_name(imap, i)).await?;
        let uids = imap.search(&recent()).await?;
        let Some(first) = uids.first() else { continue };
        let rows = imap.fetch(&format!("{first}:*"), LIGHT).await?;
        complete &= rows.len() >= uids.len();
        seen.extend(rows.iter().filter_map(|m| flags(m, i)).map(|f| (f.remote_id.clone(), f)));
    }
    let fresh: HashSet<&str> = batch.messages.iter().map(|m| m.remote_id.as_str()).collect();
    for (id, folder, unread, starred, date) in store.states(&a.id)? {
        match seen.remove(&id) {
            Some(f) => {
                if (f.folder, f.unread, f.starred) != (folder, unread, starred) {
                    batch.flags.push(f);
                }
            }
            // Only trust an absence when the list was whole and the message is clearly inside its range.
            None if complete && date > now() - (DAYS - 2) * 86400 && !fresh.contains(id.as_str()) => batch.deletes.push((id, None)),
            None => {}
        }
    }
    Ok(())
}

// ---- reading messages ----

fn set(uids: &[u32]) -> String {
    uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

fn names(m: &Value, key: &str) -> Vec<String> {
    m.get(key).list().iter().map(|l| l.str().to_lowercase()).collect()
}

/// `None` for drafts, which stay in Gmail.
fn folder(labels: &[String], mailbox: usize) -> Option<Folder> {
    let has = |l: &str| labels.iter().any(|x| x == l);
    if mailbox == 1 {
        Some(Folder::Trash)
    } else if has("\\draft") || has("\\drafts") {
        None
    } else if has("\\inbox") {
        Some(Folder::Inbox)
    } else if has("\\sent") {
        Some(Folder::Sent)
    } else {
        Some(Folder::Archive)
    }
}

fn flags(m: &Value, mailbox: usize) -> Option<FlagUpdate> {
    let f = names(m, "FLAGS");
    let id = m.get("X-GM-MSGID").str();
    let folder = folder(&names(m, "X-GM-LABELS"), mailbox)?;
    (!id.is_empty()).then(|| FlagUpdate { remote_id: id, folder, unread: !f.iter().any(|x| x == "\\seen"), starred: f.iter().any(|x| x == "\\flagged") })
}

async fn fetch_full(imap: &mut Imap, mailbox: usize, uids: &[u32]) -> Result<Vec<RemoteMessage>> {
    let mut out = vec![];
    if uids.is_empty() {
        return Ok(out);
    }
    let mut category: HashMap<u32, &str> = HashMap::new();
    for c in ["promotions", "social", "updates", "forums"] {
        for uid in imap.search(&format!("UID {} X-GM-RAW \"category:{c}\"", set(uids))).await? {
            category.insert(uid, c);
        }
    }
    for part in uids.chunks(25) {
        let what = format!("(X-GM-MSGID X-GM-THRID X-GM-LABELS FLAGS INTERNALDATE BODYSTRUCTURE BODY.PEEK[]<0.{BODY}>)");
        for m in imap.fetch(&set(part), &what).await? {
            let cat = category.get(&(m.get("UID").num() as u32)).copied().unwrap_or_default();
            out.extend(message(&m, mailbox, cat));
        }
    }
    Ok(out)
}

fn message(m: &Value, mailbox: usize, category: &str) -> Option<RemoteMessage> {
    let state = flags(m, mailbox)?;
    let raw = match m.get("BODY[]<0>").bytes() {
        [] => m.get("BODY[]").bytes(),
        b => b,
    };
    let mail = MessageParser::default().parse(raw)?;
    let headers: Vec<(String, String)> = mail
        .headers()
        .iter()
        .map(|h| (h.raw_name().to_string(), String::from_utf8_lossy(h.raw_value()).split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    let headers = parse::header_map(headers.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    let people = |l: Option<mail_parser::AddressList>| -> Vec<Person> {
        l.into_iter()
            .flat_map(|l| l.mailboxes().map(|p| Person { name: p.name().unwrap_or_default().trim().into(), email: p.address().unwrap_or_default().trim().into() }).collect::<Vec<_>>())
            .filter(|p| !p.email.is_empty())
            .collect()
    };
    let from = people(mail.from()).into_iter().next().unwrap_or_default();
    let mut signals = parse::signals(&headers, &from.email);
    signals.category = category.into();
    signals.provider_important = names(m, "X-GM-LABELS").iter().any(|l| l == "\\important");
    let bodies = |html: bool| -> String {
        let parts: Vec<_> = if html { mail.html_body().collect() } else { mail.text_body().collect() };
        parts
            .into_iter()
            .filter(|p| p.is_text() && p.is_content_type("text", "html") == html)
            .filter_map(|p| p.text().map(|t| t.into_owned()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut attachments = vec![];
    structure(m.get("BODYSTRUCTURE"), "", &mut attachments, 0);
    let date = m.get("INTERNALDATE").str();
    Some(RemoteMessage {
        remote_id: state.remote_id,
        thread_id: m.get("X-GM-THRID").str(),
        folder: state.folder,
        unread: state.unread,
        starred: state.starred,
        from,
        to: people(mail.to()),
        cc: people(mail.cc()),
        subject: mail.subject().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "),
        snippet: String::new(),
        date: chrono::DateTime::parse_from_str(date.trim(), "%d-%b-%Y %H:%M:%S %z").map(|d| d.timestamp()).unwrap_or_else(|_| now()),
        html: bodies(true),
        text: bodies(false),
        has_attachments: attachments.iter().any(|a: &Attachment| !a.inline),
        attachments,
        signals,
        message_id: headers.get("message-id").cloned().unwrap_or_default(),
        references: headers.get("references").cloned().unwrap_or_default(),
    })
}

/// Lists attachments from Gmail's description of a message, without downloading them.
fn structure(v: &Value, path: &str, out: &mut Vec<Attachment>, depth: usize) {
    let l = v.list();
    let join = |i: usize| if path.is_empty() { i.to_string() } else { format!("{path}.{i}") };
    if l.is_empty() || depth > 20 {
        return;
    }
    if matches!(l[0], Value::List(_)) {
        for (i, part) in l.iter().take_while(|p| matches!(p, Value::List(_))).enumerate() {
            structure(part, &join(i + 1), out, depth + 1);
        }
        return;
    }
    if l.len() < 7 {
        return;
    }
    let (kind, sub) = (l[0].str().to_lowercase(), l[1].str().to_lowercase());
    let placed = l[7..].iter().find(|x| matches!(x.list().first().map(|f| f.str().to_lowercase()).as_deref(), Some("attachment" | "inline")));
    let attached = placed.is_some_and(|p| p.list()[0].str().eq_ignore_ascii_case("attachment"));
    let name = placed.and_then(|p| p.list().get(1)).and_then(|p| file_name(p, "filename")).or_else(|| file_name(&l[2], "name"));
    if kind == "text" && !attached && name.is_none() {
        return;
    }
    let content_id = l[3].str().trim_matches(['<', '>', ' ']).to_string();
    let encoding = l[5].str().to_lowercase();
    let size = l[6].num();
    out.push(Attachment {
        id: format!("{}|{encoding}", if path.is_empty() { "1" } else { path }),
        name: name.unwrap_or_else(|| if kind == "message" { "message.eml".into() } else { "attachment".into() }),
        inline: !content_id.is_empty() && !attached && kind == "image",
        // Base64 takes four characters for three bytes, plus line endings.
        size: if encoding == "base64" { size * 73 / 100 } else { size },
        content_id,
        mime: format!("{kind}/{sub}"),
    });
}

fn file_name(params: &Value, key: &str) -> Option<String> {
    let plain = params.get(key).str();
    if !plain.is_empty() {
        // Names outside ASCII are written like encoded subjects.
        let header = format!("Subject: {}\r\n\r\n", plain.replace(['\r', '\n'], " "));
        return MessageParser::default().parse(header.as_bytes()).and_then(|m| m.subject().map(str::to_string)).or(Some(plain));
    }
    // filename*=UTF-8''r%C3%A9sum%C3%A9.pdf
    let extended = params.get(&format!("{key}*")).str();
    let encoded = extended.splitn(3, '\'').nth(2)?;
    Some(String::from_utf8_lossy(&unescape(encoded.as_bytes(), b'%')).into_owned())
}

/// Decodes `=41` (quoted-printable) or `%41`.
fn unescape(s: &[u8], mark: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == mark {
            if let Some(b) = s.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
            // A mark at the end of a line joins it with the next.
            if mark == b'=' && s[i + 1..].starts_with(b"\r\n") {
                i += 3;
                continue;
            }
        }
        out.push(s[i]);
        i += 1;
    }
    out
}

// ---- acting ----

/// Finds a message again. Ids come from Gmail and are always numbers.
async fn locate(imap: &mut Imap, id: &str) -> Result<(usize, u32)> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::user("That email can't be found."));
    }
    for i in 0..2 {
        imap.ensure(&folder_name(imap, i)).await?;
        if let Some(uid) = imap.search(&format!("X-GM-MSGID {id}")).await?.last() {
            return Ok((i, *uid));
        }
    }
    Err(Error::Api { status: 404, message: "not found".into() })
}

pub async fn apply(net: &Net, a: &Account, id: &str, kind: ActionKind) -> Result<()> {
    with_imap!(net, a, |imap| {
        let (at, uid) = locate(imap, id).await?;
        let command = match (kind, at) {
            (ActionKind::Read, _) => format!("UID STORE {uid} +FLAGS.SILENT (\\Seen)"),
            (ActionKind::Unread, _) => format!("UID STORE {uid} -FLAGS.SILENT (\\Seen)"),
            (ActionKind::Star, _) => format!("UID STORE {uid} +FLAGS.SILENT (\\Flagged)"),
            (ActionKind::Unstar, _) => format!("UID STORE {uid} -FLAGS.SILENT (\\Flagged)"),
            (ActionKind::Archive, 0) => format!("UID STORE {uid} -X-GM-LABELS.SILENT (\\Inbox)"),
            (ActionKind::Inbox, 0) => format!("UID STORE {uid} +X-GM-LABELS.SILENT (\\Inbox)"),
            (ActionKind::Trash, 0) => format!("UID MOVE {uid} {}", quote(&imap.trash)),
            (ActionKind::Trash, _) => return Ok(()),
            (ActionKind::Archive, _) => format!("UID MOVE {uid} {}", quote(&imap.all)),
            (ActionKind::Inbox, _) => format!("UID MOVE {uid} INBOX"),
        };
        imap.command(&command).await?;
        Ok(())
    })
}

pub async fn send(net: &Net, a: &Account, to: &[String], mime: &[u8]) -> Result<()> {
    submit(&net.at.smtp, &a.email, &password(net, a)?, to, mime).await
}

pub async fn attachment(net: &Net, a: &Account, id: &str, att: &Attachment) -> Result<Vec<u8>> {
    let (section, encoding) = att.id.split_once('|').unwrap_or((&att.id, ""));
    if !section.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err(Error::user("That attachment is no longer available."));
    }
    let raw: Result<Vec<u8>> = with_imap!(net, a, |imap| {
        let (_, uid) = locate(imap, id).await?;
        let rows = imap.fetch(&uid.to_string(), &format!("(BODY.PEEK[{section}])")).await?;
        Ok(rows.first().map(|m| m.get(&format!("BODY[{section}]")).bytes().to_vec()).unwrap_or_default())
    });
    let raw = raw?;
    match encoding {
        "base64" => {
            let compact: Vec<u8> = raw.into_iter().filter(|b| !b.is_ascii_whitespace()).collect();
            STANDARD.decode(compact).map_err(|_| Error::user("The attachment arrived damaged. Try again."))
        }
        "quoted-printable" => Ok(unescape(&raw, b'=')),
        _ => Ok(raw),
    }
}

pub async fn search(net: &Net, a: &Account, query: &str) -> Result<Vec<RemoteMessage>> {
    with_imap!(net, a, |imap| {
        let all = imap.all.clone();
        imap.ensure(&all).await?;
        let uids = imap.search_gmail(query).await?;
        fetch_full(imap, 0, &uids[uids.len().saturating_sub(30)..]).await
    })
}

#[cfg(test)]
mod tests {
    use super::super::wire;
    use super::*;

    #[test]
    fn lists_attachments_from_the_structure() {
        let s = br#"((("TEXT" "PLAIN" ("CHARSET" "UTF-8") NIL NIL "7BIT" 10 1 NIL NIL NIL)("TEXT" "HTML" NIL NIL NIL "BASE64" 20 1 NIL NIL NIL) "ALTERNATIVE" ("BOUNDARY" "x") NIL NIL)("IMAGE" "PNG" ("NAME" "logo.png") "<logo@x>" NIL "BASE64" 400 NIL ("INLINE" ("FILENAME" "logo.png")) NIL)("APPLICATION" "PDF" NIL NIL NIL "BASE64" 1000 NIL ("ATTACHMENT" ("FILENAME*" "UTF-8''r%C3%A9sum%C3%A9.pdf")) NIL)("TEXT" "CSV" ("NAME" "=?UTF-8?B?2YXZhNmBLmNzdg==?=") NIL NIL "QUOTED-PRINTABLE" 30 1 NIL ("ATTACHMENT" NIL) NIL) "MIXED" ("BOUNDARY" "y") NIL NIL)"#;
        let mut out = vec![];
        structure(&wire::parse(s)[0], "", &mut out, 0);
        let got: Vec<_> = out.iter().map(|a| (a.id.as_str(), a.name.as_str(), a.inline)).collect();
        assert_eq!(got, [("2|base64", "logo.png", true), ("3|base64", "résumé.pdf", false), ("4|quoted-printable", "ملف.csv", false)]);
        assert_eq!(out[0].content_id, "logo@x");
    }

    #[test]
    fn decodes_quoted_printable() {
        assert_eq!(unescape(b"a=3Db=\r\nc=C3=A9=", b'='), "a=bcé=".as_bytes());
    }
}
