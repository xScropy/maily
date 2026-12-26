//! Outlook over Microsoft Graph.

use super::{parse, Batch, DAYS};
use crate::auth::Net;
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::Store;
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

const FOLDERS: [(&str, Folder); 4] =
    [("inbox", Folder::Inbox), ("sentitems", Folder::Sent), ("archive", Folder::Archive), ("deleteditems", Folder::Trash)];
const FIELDS: &str = "conversationId,subject,bodyPreview,body,from,toRecipients,ccRecipients,receivedDateTime,isRead,flag,hasAttachments,inferenceClassification,internetMessageId,internetMessageHeaders,isDraft";
/// Ids stay the same when a message moves between folders.
const PREFER: &str = "IdType=\"ImmutableId\", odata.maxpagesize=50";

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    /// Next or delta link per folder.
    links: HashMap<String, String>,
    at: usize,
    full: bool,
    gen: i64,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

pub async fn next_page(net: &Net, store: &Store, a: &Account, cursor: Option<&str>) -> Result<Batch> {
    let mut cur: Cursor = match cursor {
        Some(c) => serde_json::from_str(c)?,
        None => Cursor { full: true, gen: now(), ..Default::default() },
    };
    let (name, folder) = FOLDERS[cur.at.min(FOLDERS.len() - 1)];
    let url = match cur.links.get(name) {
        // Links come back from the service; never send a token anywhere else.
        Some(l) if l.starts_with(&net.at.graph) => l.clone(),
        Some(_) => return Err(Error::CursorExpired),
        None => {
            let since = chrono::DateTime::from_timestamp(now() - DAYS * 86400, 0).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ");
            url::Url::parse_with_params(
                &format!("{}/me/mailFolders/{name}/messages/delta", net.at.graph),
                &[("$select", FIELDS), ("$filter", &format!("receivedDateTime ge {since}")), ("$orderby", "receivedDateTime desc")],
            )
            .map_err(|e| Error::user(e.to_string()))?
            .to_string()
        }
    };
    let mut batch = Batch { gen: cur.gen, ..Default::default() };
    let page = net.json(a, |c| c.get(&url).header("prefer", PREFER)).await;
    let page = match page {
        Ok(p) => p,
        // Some mailboxes have no archive folder.
        Err(Error::Api { status: 404, .. }) if name == "archive" => json!({"@odata.deltaLink": ""}),
        Err(Error::Api { status: 410, .. }) => return Err(Error::CursorExpired),
        Err(Error::Api { status: 400, message }) if cur.links.contains_key(name) && message.to_lowercase().contains("sync") => return Err(Error::CursorExpired),
        Err(e) => return Err(e),
    };
    for item in page["value"].as_array().into_iter().flatten() {
        let id = text(&item["id"]);
        if !item["@removed"].is_null() {
            batch.deletes.push((id, Some(folder)));
            continue;
        }
        let known = store.has_message(&a.id, &id)?;
        // A change may list only what changed; ask for the whole message when something needed is missing.
        let complete = item["isRead"].is_boolean() && item["flag"].is_object() && (known || item["body"].is_object());
        let fetched;
        let item = if complete {
            item
        } else {
            let url = format!("{}/me/messages/{id}", net.at.graph);
            match net.json(a, |c| c.get(&url).query(&[("$select", FIELDS)]).header("prefer", PREFER)).await {
                Ok(v) => {
                    fetched = v;
                    &fetched
                }
                Err(Error::Api { status: 404, .. }) => continue,
                Err(e) => return Err(e),
            }
        };
        if item["isDraft"] == true {
            continue;
        }
        if known && !cur.full {
            batch.flags.push(FlagUpdate { remote_id: id, folder, unread: item["isRead"] == false, starred: item["flag"]["flagStatus"] == "flagged" });
        } else {
            batch.messages.push(message(item, folder));
        }
    }
    if let Some(next) = page["@odata.nextLink"].as_str() {
        cur.links.insert(name.into(), next.into());
        batch.more = true;
    } else {
        match page["@odata.deltaLink"].as_str() {
            Some("") | None => {
                cur.links.remove(name);
            }
            Some(link) => {
                cur.links.insert(name.into(), link.into());
            }
        }
        cur.at += 1;
        batch.more = cur.at < FOLDERS.len();
        if !batch.more {
            cur.at = 0;
            batch.completes_full = std::mem::take(&mut cur.full);
        }
    }
    batch.cursor = serde_json::to_string(&cur)?;
    Ok(batch)
}

fn people(v: &Value) -> Vec<Person> {
    v.as_array().into_iter().flatten().map(person).collect()
}

fn person(v: &Value) -> Person {
    let p = Person { name: text(&v["emailAddress"]["name"]), email: text(&v["emailAddress"]["address"]) };
    if p.name == p.email { Person { name: String::new(), ..p } } else { p }
}

fn message(v: &Value, folder: Folder) -> RemoteMessage {
    let headers = parse::header_map(
        v["internetMessageHeaders"].as_array().into_iter().flatten().filter_map(|h| Some((h["name"].as_str()?, h["value"].as_str()?))),
    );
    let from = person(&v["from"]);
    let mut signals = parse::signals(&headers, &from.email);
    signals.category = if v["inferenceClassification"] == "other" { "other".into() } else { String::new() };
    let body = text(&v["body"]["content"]);
    let (html, plain) = if v["body"]["contentType"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("text")) { (String::new(), body) } else { (body, String::new()) };
    RemoteMessage {
        remote_id: text(&v["id"]),
        thread_id: text(&v["conversationId"]),
        folder,
        from,
        to: people(&v["toRecipients"]),
        cc: people(&v["ccRecipients"]),
        subject: text(&v["subject"]),
        snippet: text(&v["bodyPreview"]).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect(),
        date: v["receivedDateTime"].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| d.timestamp()).unwrap_or(0),
        unread: v["isRead"] == false,
        starred: v["flag"]["flagStatus"] == "flagged",
        html,
        text: plain,
        has_attachments: v["hasAttachments"] == true,
        attachments: vec![],
        signals,
        message_id: text(&v["internetMessageId"]),
        references: headers.get("references").cloned().unwrap_or_default(),
    }
}

pub async fn apply(net: &Net, a: &Account, id: &str, kind: ActionKind) -> Result<()> {
    let url = format!("{}/me/messages/{id}", net.at.graph);
    let (method, url, body) = match kind {
        ActionKind::Read | ActionKind::Unread => (Method::PATCH, url, json!({"isRead": kind == ActionKind::Read})),
        ActionKind::Star => (Method::PATCH, url, json!({"flag": {"flagStatus": "flagged"}})),
        ActionKind::Unstar => (Method::PATCH, url, json!({"flag": {"flagStatus": "notFlagged"}})),
        ActionKind::Archive => (Method::POST, format!("{url}/move"), json!({"destinationId": "archive"})),
        ActionKind::Trash => (Method::POST, format!("{url}/move"), json!({"destinationId": "deleteditems"})),
        ActionKind::Inbox => (Method::POST, format!("{url}/move"), json!({"destinationId": "inbox"})),
    };
    net.call(a, |c| c.request(method.clone(), &url).header("prefer", "IdType=\"ImmutableId\"").json(&body)).await?;
    Ok(())
}

pub async fn send(net: &Net, a: &Account, mime: Vec<u8>) -> Result<()> {
    let body = STANDARD.encode(mime);
    let url = format!("{}/me/sendMail", net.at.graph);
    net.call(a, |c| c.post(&url).header("content-type", "text/plain").body(body.clone())).await?;
    Ok(())
}

pub async fn attachments(net: &Net, a: &Account, id: &str) -> Result<Vec<Attachment>> {
    let url = format!("{}/me/messages/{id}/attachments", net.at.graph);
    // contentId belongs to one attachment type only, so it cannot be named in $select without a cast.
    let v = net
        .json(a, |c| c.get(&url).query(&[("$select", "id,name,contentType,size,isInline,microsoft.graph.fileAttachment/contentId")]).header("prefer", "IdType=\"ImmutableId\""))
        .await?;
    Ok(v["value"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| Attachment {
            id: text(&x["id"]),
            name: text(&x["name"]),
            mime: text(&x["contentType"]),
            size: x["size"].as_u64().unwrap_or(0),
            content_id: text(&x["contentId"]).trim_matches(['<', '>']).to_string(),
            inline: x["isInline"] == true,
        })
        .collect())
}

pub async fn attachment(net: &Net, a: &Account, id: &str, att: &Attachment) -> Result<Vec<u8>> {
    let url = format!("{}/me/messages/{id}/attachments/{}/$value", net.at.graph, att.id);
    let r = net.call(a, |c| c.get(&url).header("prefer", "IdType=\"ImmutableId\"").timeout(std::time::Duration::from_secs(600))).await?;
    Ok(r.bytes().await?.to_vec())
}

pub async fn search(net: &Net, a: &Account, query: &str) -> Result<Vec<RemoteMessage>> {
    let g = &net.at.graph;
    let mut folders = HashMap::new();
    for (name, folder) in FOLDERS {
        match net.json(a, |c| c.get(format!("{g}/me/mailFolders/{name}")).query(&[("$select", "id")])).await {
            Ok(v) => drop(folders.insert(text(&v["id"]), folder)),
            Err(Error::Api { status: 404, .. }) => {}
            Err(e) => return Err(e),
        }
    }
    let q = format!("\"{}\"", query.replace(['"', '\\'], " "));
    let fields = format!("{FIELDS},parentFolderId");
    let v = net
        .json(a, |c| c.get(format!("{g}/me/messages")).query(&[("$search", q.as_str()), ("$select", &fields), ("$top", "30")]).header("prefer", PREFER))
        .await?;
    Ok(v["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["isDraft"] != true)
        .map(|m| message(m, folders.get(m["parentFolderId"].as_str().unwrap_or_default()).copied().unwrap_or(Folder::Archive)))
        .collect())
}
