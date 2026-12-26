//! One interface over Gmail, Outlook and the demo mailbox.

pub mod demo;
mod gmail;
mod graph;
pub mod imap;
pub mod parse;
pub mod wire;

use crate::auth::Net;
use crate::error::Result;
use crate::model::*;
use crate::store::Store;

/// One page of changes.
#[derive(Default)]
pub struct Batch {
    pub messages: Vec<RemoteMessage>,
    pub flags: Vec<FlagUpdate>,
    /// Remote id, and the folder it left if the service only reports that much.
    pub deletes: Vec<(String, Option<Folder>)>,
    pub cursor: String,
    pub more: bool,
    /// Marks everything seen in the current full sync.
    pub gen: i64,
    /// This page completed a full sync, so anything it did not mention is gone.
    pub completes_full: bool,
}

/// How far back mail is kept on this computer.
pub const DAYS: i64 = 90;

pub async fn next_page(net: &Net, store: &Store, a: &Account, cursor: Option<&str>) -> Result<Batch> {
    match a.provider {
        ProviderKind::Google => gmail::next_page(net, store, a, cursor).await,
        ProviderKind::Microsoft => graph::next_page(net, store, a, cursor).await,
        ProviderKind::Imap => imap::next_page(net, store, a, cursor).await,
        ProviderKind::Demo => Ok(Batch { cursor: "demo".into(), ..Default::default() }),
    }
}

pub async fn apply(net: &Net, a: &Account, remote_id: &str, kind: ActionKind) -> Result<()> {
    match a.provider {
        ProviderKind::Google => gmail::apply(net, a, remote_id, kind).await,
        ProviderKind::Microsoft => graph::apply(net, a, remote_id, kind).await,
        ProviderKind::Imap => imap::apply(net, a, remote_id, kind).await,
        ProviderKind::Demo => Ok(()),
    }
}

/// Sends a finished message. `thread` is the provider's own conversation id.
pub async fn send(net: &Net, a: &Account, to: &[String], mime: Vec<u8>, thread: Option<&str>) -> Result<()> {
    match a.provider {
        ProviderKind::Google => gmail::send(net, a, mime, thread).await,
        ProviderKind::Microsoft => graph::send(net, a, mime).await,
        ProviderKind::Imap => imap::send(net, a, to, &mime).await,
        ProviderKind::Demo => Ok(()),
    }
}

/// Largest total size of attachments a provider accepts from us.
pub fn attachment_limit(p: ProviderKind) -> u64 {
    match p {
        ProviderKind::Microsoft => 2_800_000,
        _ => 24_000_000,
    }
}

pub async fn attachments(net: &Net, a: &Account, remote_id: &str) -> Result<Option<Vec<Attachment>>> {
    match a.provider {
        ProviderKind::Microsoft => graph::attachments(net, a, remote_id).await.map(Some),
        _ => Ok(None),
    }
}

pub async fn attachment(net: &Net, a: &Account, remote_id: &str, att: &Attachment) -> Result<Vec<u8>> {
    match a.provider {
        ProviderKind::Google => gmail::attachment(net, a, remote_id, att).await,
        ProviderKind::Microsoft => graph::attachment(net, a, remote_id, att).await,
        ProviderKind::Imap => imap::attachment(net, a, remote_id, att).await,
        ProviderKind::Demo => Ok(demo::attachment(att)),
    }
}

pub async fn search(net: &Net, a: &Account, query: &str) -> Result<Vec<RemoteMessage>> {
    match a.provider {
        ProviderKind::Google => gmail::search(net, a, query).await,
        ProviderKind::Microsoft => graph::search(net, a, query).await,
        ProviderKind::Imap => imap::search(net, a, query).await,
        ProviderKind::Demo => Ok(vec![]),
    }
}
