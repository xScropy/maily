//! Gmail over its REST API.

use super::{parse, Batch, DAYS};
use crate::auth::Net;
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::Store;
use base64::{alphabet, engine::{general_purpose::GeneralPurposeConfig, DecodePaddingMode, GeneralPurpose}, Engine};
use futures::{stream, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const PARALLEL: usize = 8;
const URL_SAFE: GeneralPurpose =
    GeneralPurpose::new(&alphabet::URL_SAFE, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent));

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    history: String,
    page: Option<String>,
    full: bool,
    gen: i64,
}

pub async fn next_page(net: &Net, store: &Store, a: &Account, cursor: Option<&str>) -> Result<Batch> {
    let base = &net.at.gmail;
    let mut cur: Cursor = match cursor {
        Some(c) => serde_json::from_str(c)?,
        None => {
            // Taken before listing, so nothing that arrives meanwhile is missed.
            let profile = net.json(a, |c| c.get(format!("{base}/profile"))).await?;
            Cursor { history: id_text(&profile["historyId"]), page: None, full: true, gen: now() }
        }
    };
    if cur.full {
        let q = format!("newer_than:{DAYS}d -in:spam -in:drafts -in:chats");
        let page = cur.page.clone();
        let list = net
            .json(a, |c| {
                let r = c.get(format!("{base}/messages")).query(&[("q", q.as_str()), ("maxResults", "50"), ("includeSpamTrash", "true")]);
                if let Some(p) = &page { r.query(&[("pageToken", p)]) } else { r }
            })
            .await?;
        let ids: Vec<String> = list["messages"].as_array().into_iter().flatten().map(|m| text(&m["id"])).collect();
        let messages = fetch_all(net, a, ids).await?;
        cur.page = list["nextPageToken"].as_str().map(str::to_string);
        let done = cur.page.is_none();
        cur.full = !done;
        return Ok(Batch { messages, more: !done, completes_full: done, gen: cur.gen, cursor: serde_json::to_string(&cur)?, ..Default::default() });
    }

    let page = cur.page.clone();
    let start = cur.history.clone();
    let list = net
        .json(a, |c| {
            let r = c.get(format!("{base}/history")).query(&[("startHistoryId", start.as_str()), ("maxResults", "200")]);
            if let Some(p) = &page { r.query(&[("pageToken", p)]) } else { r }
        })
        .await
        .map_err(|e| if matches!(e, Error::Api { status: 404, .. }) { Error::CursorExpired } else { e })?;
    let mut changed = BTreeSet::new();
    let mut gone = BTreeSet::new();
    for h in list["history"].as_array().into_iter().flatten() {
        for key in ["messagesAdded", "labelsAdded", "labelsRemoved"] {
            for e in h[key].as_array().into_iter().flatten() {
                changed.insert(text(&e["message"]["id"]));
            }
        }
        for e in h["messagesDeleted"].as_array().into_iter().flatten() {
            gone.insert(text(&e["message"]["id"]));
        }
    }
    let mut batch = Batch { gen: cur.gen, ..Default::default() };
    let (mut known, mut unknown) = (vec![], vec![]);
    for id in changed.into_iter().filter(|id| !gone.contains(id)) {
        if store.has_message(&a.id, &id)? { known.push(id) } else { unknown.push(id) }
    }
    batch.deletes = gone.into_iter().map(|id| (id, None)).collect();
    batch.messages = fetch_all(net, a, unknown).await?;
    let updates: Vec<(String, Option<Value>)> = stream::iter(known)
        .map(|id| async move {
            let r = net.json(a, |c| c.get(format!("{base}/messages/{id}")).query(&[("format", "minimal")])).await;
            match r {
                Ok(v) => Ok((id, Some(v))),
                Err(Error::Api { status: 404, .. }) => Ok((id, None)),
                Err(e) => Err(e),
            }
        })
        .buffer_unordered(PARALLEL)
        .try_collect()
        .await?;
    for (id, v) in updates {
        match v.as_ref().and_then(|v| folder(&labels(v)).map(|f| (f, labels(v)))) {
            Some((folder, l)) => batch.flags.push(FlagUpdate { remote_id: id, folder, unread: l.contains(&"UNREAD"), starred: l.contains(&"STARRED") }),
            // Deleted, or moved to spam.
            None => batch.deletes.push((id, None)),
        }
    }
    cur.page = list["nextPageToken"].as_str().map(str::to_string);
    batch.more = cur.page.is_some();
    if !batch.more {
        let latest = id_text(&list["historyId"]);
        if !latest.is_empty() {
            cur.history = latest;
        }
    }
    batch.cursor = serde_json::to_string(&cur)?;
    Ok(batch)
}

async fn fetch_all(net: &Net, a: &Account, ids: Vec<String>) -> Result<Vec<RemoteMessage>> {
    let base = &net.at.gmail;
    let found: Vec<Option<RemoteMessage>> = stream::iter(ids)
        .map(|id| async move {
            match net.json(a, |c| c.get(format!("{base}/messages/{id}")).query(&[("format", "full")])).await {
                Ok(v) => Ok(message(&v)),
                Err(Error::Api { status: 404, .. }) => Ok(None),
                Err(e) => Err(e),
            }
        })
        .buffer_unordered(PARALLEL)
        .try_collect()
        .await?;
    Ok(found.into_iter().flatten().collect())
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// History ids arrive as strings, but have been seen as numbers.
fn id_text(v: &Value) -> String {
    v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())).unwrap_or_default()
}

fn labels(v: &Value) -> Vec<&str> {
    v["labelIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// `None` for spam, drafts and chats, which Maily does not show.
fn folder(l: &[&str]) -> Option<Folder> {
    if l.iter().any(|l| matches!(*l, "SPAM" | "DRAFT" | "CHAT")) {
        None
    } else if l.contains(&"TRASH") {
        Some(Folder::Trash)
    } else if l.contains(&"INBOX") {
        Some(Folder::Inbox)
    } else if l.contains(&"SENT") {
        Some(Folder::Sent)
    } else {
        Some(Folder::Archive)
    }
}

fn message(v: &Value) -> Option<RemoteMessage> {
    let l = labels(v);
    let folder = folder(&l)?;
    let payload = &v["payload"];
    let headers = parse::header_map(
        payload["headers"].as_array().into_iter().flatten().filter_map(|h| Some((h["name"].as_str()?, h["value"].as_str()?))),
    );
    let get = |k: &str| headers.get(k).cloned().unwrap_or_default();
    let from = parse::addresses(&get("from")).into_iter().next().unwrap_or_default();
    let mut signals = parse::signals(&headers, &from.email);
    signals.provider_important = l.contains(&"IMPORTANT");
    signals.category = l.iter().find_map(|l| l.strip_prefix("CATEGORY_")).filter(|c| *c != "PERSONAL").unwrap_or_default().to_lowercase();
    let mut m = RemoteMessage {
        remote_id: text(&v["id"]),
        thread_id: text(&v["threadId"]),
        folder,
        from,
        to: parse::addresses(&get("to")),
        cc: parse::addresses(&get("cc")),
        subject: get("subject"),
        snippet: html_escape::decode_html_entities(v["snippet"].as_str().unwrap_or_default()).trim().to_string(),
        date: v["internalDate"].as_str().and_then(|d| d.parse::<i64>().ok()).unwrap_or(0) / 1000,
        unread: l.contains(&"UNREAD"),
        starred: l.contains(&"STARRED"),
        signals,
        message_id: get("message-id"),
        references: get("references"),
        ..Default::default()
    };
    walk(payload, &mut m);
    m.has_attachments = m.attachments.iter().any(|a| !a.inline);
    Some(m)
}

/// Collects the body and the list of attachments from a tree of parts.
fn walk(part: &Value, m: &mut RemoteMessage) {
    let mime = part["mimeType"].as_str().unwrap_or_default().to_lowercase();
    let headers = parse::header_map(part["headers"].as_array().into_iter().flatten().filter_map(|h| Some((h["name"].as_str()?, h["value"].as_str()?))));
    let name = text(&part["filename"]);
    if let Some(id) = part["body"]["attachmentId"].as_str().filter(|_| !name.is_empty() || !mime.starts_with("text/")) {
        let content_id = headers.get("content-id").map(|c| c.trim_matches(['<', '>', ' ']).to_string()).unwrap_or_default();
        let attached = headers.get("content-disposition").is_some_and(|d| d.to_lowercase().starts_with("attachment"));
        m.attachments.push(Attachment {
            id: id.to_string(),
            name: if name.is_empty() { "attachment".into() } else { name },
            inline: !content_id.is_empty() && !attached && mime.starts_with("image/"),
            size: part["body"]["size"].as_u64().unwrap_or(0),
            content_id,
            mime,
        });
        return;
    }
    if let Some(data) = part["body"]["data"].as_str().filter(|_| name.is_empty()) {
        let bytes = URL_SAFE.decode(data).unwrap_or_default();
        let target = match mime.as_str() {
            "text/html" => &mut m.html,
            "text/plain" => &mut m.text,
            _ => return,
        };
        if !target.is_empty() {
            target.push('\n');
        }
        target.push_str(&String::from_utf8_lossy(&bytes));
    }
    for p in part["parts"].as_array().into_iter().flatten() {
        walk(p, m);
    }
}

pub async fn apply(net: &Net, a: &Account, id: &str, kind: ActionKind) -> Result<()> {
    let url = format!("{}/messages/{id}", net.at.gmail);
    let (add, remove): (&[&str], &[&str]) = match kind {
        ActionKind::Read => (&[], &["UNREAD"]),
        ActionKind::Unread => (&["UNREAD"], &[]),
        ActionKind::Star => (&["STARRED"], &[]),
        ActionKind::Unstar => (&[], &["STARRED"]),
        ActionKind::Archive => (&[], &["INBOX", "TRASH"]),
        ActionKind::Inbox => (&["INBOX"], &["TRASH"]),
        ActionKind::Trash => {
            net.call(a, |c| c.post(format!("{url}/trash")).header("content-length", "0")).await?;
            return Ok(());
        }
    };
    net.call(a, |c| c.post(format!("{url}/modify")).json(&json!({"addLabelIds": add, "removeLabelIds": remove}))).await?;
    Ok(())
}

pub async fn send(net: &Net, a: &Account, mime: Vec<u8>, thread: Option<&str>) -> Result<()> {
    let meta = thread.map(|t| json!({"threadId": t})).unwrap_or_else(|| json!({}));
    let boundary = format!("maily-{}", crate::auth::random_id());
    let mut body = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: message/rfc822\r\n\r\n").into_bytes();
    body.extend(mime);
    body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    let url = format!("{}/messages/send", net.at.gmail_upload);
    net.call(a, |c| {
        c.post(&url)
            .query(&[("uploadType", "multipart")])
            .header("content-type", format!("multipart/related; boundary=\"{boundary}\""))
            .timeout(std::time::Duration::from_secs(600))
            .body(body.clone())
    })
    .await?;
    Ok(())
}

pub async fn attachment(net: &Net, a: &Account, id: &str, att: &Attachment) -> Result<Vec<u8>> {
    let url = format!("{}/messages/{id}/attachments/{}", net.at.gmail, att.id);
    let v = net.json(a, |c| c.get(&url).timeout(std::time::Duration::from_secs(600))).await?;
    URL_SAFE.decode(v["data"].as_str().unwrap_or_default()).map_err(|_| Error::user("The attachment arrived damaged. Try again."))
}

pub async fn search(net: &Net, a: &Account, query: &str) -> Result<Vec<RemoteMessage>> {
    let base = &net.at.gmail;
    let list = net.json(a, |c| c.get(format!("{base}/messages")).query(&[("q", query), ("maxResults", "30")])).await?;
    fetch_all(net, a, list["messages"].as_array().into_iter().flatten().map(|m| text(&m["id"])).collect()).await
}
