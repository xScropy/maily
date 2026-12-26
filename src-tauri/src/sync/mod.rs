//! Keeps the local mailbox and the servers in step.

use crate::auth::Net;
use crate::error::{Error, Result};
use crate::model::*;
use crate::outgoing::{self, File, Original};
use crate::providers;
use crate::store::{NewMail, OutboxItem, Store};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// Things the rest of the app wants to hear about.
#[derive(Debug, Clone)]
pub enum Event {
    MailUpdated,
    AccountsChanged,
    /// A change the server refused and that was put back.
    Rejected(String),
    SendFailed(String),
    Important(NewMail),
    Woke { from: String, subject: String },
}

pub struct Engine {
    pub store: Arc<Store>,
    pub net: Net,
    /// True while a window is open; checks are then more frequent.
    pub active: AtomicBool,
    emit: Box<dyn Fn(Event) + Send + Sync>,
    queue_wake: Notify,
    sync_wake: Notify,
    /// One job at a time per account, so a sync never reads a state an action is about to change.
    busy: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

const MAX_TRIES: i64 = 8;

impl Engine {
    pub fn new(store: Arc<Store>, net: Net, emit: impl Fn(Event) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            store,
            net,
            active: AtomicBool::new(true),
            emit: Box::new(emit),
            queue_wake: Notify::new(),
            sync_wake: Notify::new(),
            busy: Default::default(),
        })
    }

    /// Call after changing something that has to reach the server.
    pub fn poke_queue(&self) {
        self.queue_wake.notify_one();
    }

    pub fn poke_sync(&self) {
        self.sync_wake.notify_one();
    }

    pub async fn run(self: Arc<Self>) {
        futures::join!(self.queue_loop(), self.sync_loop());
    }

    async fn queue_loop(&self) {
        loop {
            let wait = match self.store.next_due() {
                Ok(Some(s)) => Duration::from_secs(s.clamp(1, 300) as u64),
                _ => Duration::from_secs(300),
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.queue_wake.notified() => {}
            }
            if let Ok(woken) = self.store.wake_snoozed() {
                for (_, from, subject) in &woken {
                    (self.emit)(Event::Woke { from: from.clone(), subject: subject.clone() });
                }
                if !woken.is_empty() {
                    (self.emit)(Event::MailUpdated);
                }
            }
            let accounts = self.store.accounts().unwrap_or_default();
            futures::future::join_all(accounts.iter().filter(|a| a.status != "reauth").map(|a| async move {
                // A sync in progress sends the queue itself between pages.
                if let Ok(_guard) = self.lock_for(&a.id).try_lock() {
                    self.flush(a).await;
                }
            }))
            .await;
        }
    }

    async fn sync_loop(&self) {
        loop {
            let accounts = self.store.accounts().unwrap_or_default();
            // Each account shows its own status, so the results need no further handling.
            // One that needs a new sign-in is left alone until it gets one.
            futures::future::join_all(accounts.iter().filter(|a| a.status != "reauth").map(|a| self.sync(a))).await;
            let wait = if self.active.load(Ordering::Relaxed) { 60 } else { 300 };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                _ = self.sync_wake.notified() => {}
            }
        }
    }

    fn lock_for(&self, account: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.busy.lock().unwrap().entry(account.to_string()).or_default().clone()
    }

    fn status(&self, a: &Account, status: &str, detail: &str) {
        if self.store.set_status(&a.id, status, detail).unwrap_or(false) {
            (self.emit)(Event::AccountsChanged);
        }
    }

    pub async fn sync(&self, a: &Account) -> Result<()> {
        if a.provider == ProviderKind::Demo {
            return Ok(());
        }
        let lock = self.lock_for(&a.id);
        let _guard = lock.lock().await;
        let result = match self.pull(a).await {
            // Start over once; the full sync replaces what changed in between.
            Err(Error::CursorExpired) => {
                self.store.set_cursor(&a.id, None)?;
                self.pull(a).await
            }
            r => r,
        };
        match &result {
            Ok(()) => self.status(a, "ok", ""),
            Err(Error::Reauth) => self.status(a, "reauth", &Error::Reauth.to_string()),
            Err(e) => self.status(a, "error", &e.to_string()),
        }
        result
    }

    async fn pull(&self, a: &Account) -> Result<()> {
        loop {
            self.flush(a).await;
            let cursor = self.store.cursor(&a.id)?;
            let page = providers::next_page(&self.net, &self.store, a, cursor.as_deref()).await?;
            // The account may have been removed while the page was loading.
            if self.store.account(&a.id).is_err() {
                return Ok(());
            }
            let first_time = page.completes_full || (page.more && page.messages.len() > 20) || cursor.is_none();
            if first_time && page.more {
                self.status(a, "syncing", "Bringing in your mail");
            }
            let changed = !page.messages.is_empty() || !page.flags.is_empty() || !page.deletes.is_empty();
            let new = self.store.save_messages(&a.id, &page.messages, page.gen)?;
            for f in &page.flags {
                self.store.update_flags(&a.id, f)?;
            }
            for (id, folder) in &page.deletes {
                self.store.delete_remote(&a.id, id, *folder)?;
            }
            if page.completes_full {
                self.store.sweep(&a.id, page.gen)?;
                // Sent mail is in now, so it is known who you write to.
                self.store.resort(Some(&a.id), None)?;
            }
            // Saved last: if anything above failed, the same page is asked for again.
            self.store.set_cursor(&a.id, Some(&page.cursor))?;
            if !first_time {
                for m in new.into_iter().filter(|m| m.group == Group::Important && now() - m.date < 7200) {
                    (self.emit)(Event::Important(m));
                }
            }
            if changed || page.completes_full {
                (self.emit)(Event::MailUpdated);
            }
            if !page.more {
                return Ok(());
            }
        }
    }

    /// Sends waiting changes and messages for one account.
    async fn flush(&self, a: &Account) {
        while let Ok(Some(action)) = self.store.next_action(&a.id) {
            let result = providers::apply(&self.net, a, &action.remote_id, action.kind).await;
            let outcome = match result {
                Ok(()) => self.store.action_done(action.id),
                // Already gone on the server.
                Err(Error::Api { status: 404, .. }) => self.store.delete_remote(&a.id, &action.remote_id, None),
                Err(e) if e.is_temporary() && action.tries < MAX_TRIES => {
                    let _ = self.store.action_retry(action.id, 15 << action.tries.min(6));
                    if matches!(e, Error::Reauth) {
                        self.status(a, "reauth", &e.to_string());
                    }
                    break;
                }
                Err(e) => {
                    let r = self.store.action_rejected(&action);
                    (self.emit)(Event::Rejected(format!("A change couldn't be saved and was put back. {e}")));
                    (self.emit)(Event::MailUpdated);
                    r
                }
            };
            if outcome.is_err() {
                break;
            }
        }
        while let Ok(Some(item)) = self.store.next_send(&a.id) {
            match self.deliver(a, &item).await {
                Ok(()) => {
                    let _ = self.store.send_done(&item.id);
                    (self.emit)(Event::MailUpdated);
                    // Fetch the sent copy.
                    self.poke_sync();
                }
                // Retry only when the message certainly did not leave. A dropped connection
                // could mean it was sent, and nobody wants to receive it twice.
                Err(e) if certainly_unsent(&e) && item.tries < MAX_TRIES => {
                    let _ = self.store.send_retry(&item.id, 15 << item.tries.min(6));
                    if matches!(e, Error::Reauth) {
                        self.status(a, "reauth", &e.to_string());
                    }
                    break;
                }
                Err(e) => {
                    let _ = self.store.send_failed(&item);
                    (self.emit)(Event::SendFailed(format!("\"{}\" may not have been sent. It's back in Drafts. {e}", item.draft.subject)));
                    (self.emit)(Event::MailUpdated);
                }
            }
        }
    }

    async fn deliver(&self, a: &Account, item: &OutboxItem) -> Result<()> {
        let d = &item.draft;
        let mut files = vec![];
        for f in &d.attachments {
            let data = tokio::fs::read(&f.path).await.map_err(|_| Error::user(format!("The file \"{}\" can't be read any more.", f.name)))?;
            files.push(File { name: f.name.clone(), mime: outgoing::mime_for(&f.name).into(), data });
        }
        let original = match &d.reply_to {
            // The original may have been deleted since; the reply still goes out.
            Some(id) => self.store.raw(id).ok().zip(self.store.message(id).ok()),
            None => None,
        };
        if let (Some((raw, view)), "forward") = (&original, d.quote.as_str()) {
            let account = self.store.account(&raw.account_id)?;
            let list = match providers::attachments(&self.net, &account, &raw.remote_id).await? {
                Some(l) => l,
                None => view.attachments.clone(),
            };
            for att in list.iter().filter(|a| !a.inline) {
                let data = providers::attachment(&self.net, &account, &raw.remote_id, att).await?;
                files.push(File { name: att.name.clone(), mime: att.mime.clone(), data });
            }
        }
        let thread = original.as_ref().filter(|(raw, _)| d.quote != "forward" && raw.account_id == a.id).map(|(raw, _)| raw.thread_id.clone());
        let mime = outgoing::build(a, d, original.as_ref().map(|(raw, view)| Original { raw, view }), files)?;
        let to: Vec<String> = [&d.to, &d.cc, &d.bcc].into_iter().flat_map(|f| providers::parse::addresses(f)).map(|p| p.email).collect();
        providers::send(&self.net, a, &to, mime, thread.as_deref()).await
    }
}

fn certainly_unsent(e: &Error) -> bool {
    match e {
        Error::Network(e) => e.is_connect(),
        Error::Reauth | Error::Offline => true,
        Error::Api { status, .. } => *status == 429,
        _ => false,
    }
}
