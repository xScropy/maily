//! Everything the main window may ask for. The call window has no access to any of this.

use crate::auth::AppId;
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::UndoSet;
use crate::sync::Engine;
use crate::{desktop, meet, outgoing, providers, render};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct App {
    pub engine: Arc<Engine>,
    undo: Mutex<VecDeque<(String, UndoSet)>>,
    signing_in: tokio::sync::Mutex<()>,
}

impl App {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self { engine, undo: Default::default(), signing_in: Default::default() }
    }

    fn remember(&self, set: UndoSet) -> Option<String> {
        if set.is_empty() {
            return None;
        }
        let id = crate::auth::random_id();
        let mut list = self.undo.lock().unwrap();
        list.push_back((id.clone(), set));
        if list.len() > 20 {
            list.pop_front();
        }
        Some(id)
    }

    fn account_of(&self, message: &str) -> Result<(Account, crate::store::RawMessage)> {
        let raw = self.engine.store.raw(message)?;
        Ok((self.engine.store.account(&raw.account_id)?, raw))
    }
}

type S<'a> = State<'a, App>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    accounts: Vec<Account>,
    settings: Settings,
    google_ready: bool,
    microsoft_ready: bool,
    version: &'static str,
    /// "windows", "macos" or "linux"
    platform: &'static str,
}

#[tauri::command(async)]
pub fn bootstrap(app: S) -> Result<Bootstrap> {
    let e = &app.engine;
    let ready = |p| e.net.app_id(p).ok().flatten().is_some_and(|a| !a.client_id.is_empty());
    Ok(Bootstrap {
        accounts: e.store.accounts()?,
        settings: e.store.settings()?,
        google_ready: ready(ProviderKind::Google),
        microsoft_ready: ready(ProviderKind::Microsoft),
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
    })
}

// ---- reading ----

#[tauri::command(async)]
pub fn list_threads(app: S, query: ListQuery) -> Result<Page> {
    app.engine.store.list(&query)
}

#[tauri::command(async)]
pub fn get_thread(app: S, id: String) -> Result<Vec<MessageView>> {
    app.engine.store.mark_opened(&id)?;
    app.engine.store.thread(&id)
}

#[tauri::command(async)]
pub fn counts(app: S) -> Result<Counts> {
    app.engine.store.counts()
}

#[tauri::command(async)]
pub fn brief(app: S, account: Option<String>) -> Result<Brief> {
    app.engine.store.brief(account.as_deref())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    html: String,
    has_remote_images: bool,
    /// The message has pictures inside it that need a second request.
    has_inline_images: bool,
}

#[tauri::command]
pub async fn message_body(app: S<'_>, id: String, images: bool, inline: bool) -> Result<Body> {
    let (account, raw) = app.account_of(&id)?;
    let has_inline = raw.html.contains("cid:");
    let mut pictures = HashMap::new();
    if inline && has_inline {
        let mut left = 8_000_000u64;
        for att in attachments_of(&app, &account, &raw.remote_id, &id).await? {
            let Some(kind) = picture_kind(&att).filter(|_| !att.content_id.is_empty() && att.size <= left && raw.html.contains(&att.content_id)) else { continue };
            left -= att.size;
            // One missing picture should not take the others with it.
            let Ok(data) = providers::attachment(&app.engine.net, &account, &raw.remote_id, &att).await else { continue };
            pictures.insert(att.content_id.clone(), format!("data:{kind};base64,{}", STANDARD.encode(data)));
        }
    }
    let d = render::document(&raw.html, &raw.text, images, &pictures);
    Ok(Body { html: d.html, has_remote_images: d.has_remote_images, has_inline_images: has_inline && !inline })
}

/// Outlook lists attachments separately, so they are looked up once and remembered.
async fn attachments_of(app: &App, account: &Account, remote_id: &str, id: &str) -> Result<Vec<Attachment>> {
    let known = app.engine.store.message(id)?.attachments;
    if !known.is_empty() {
        return Ok(known);
    }
    match providers::attachments(&app.engine.net, account, remote_id).await? {
        Some(list) => {
            app.engine.store.set_attachments(id, &list)?;
            Ok(list)
        }
        None => Ok(known),
    }
}

#[tauri::command]
pub async fn list_attachments(app: S<'_>, id: String) -> Result<Vec<Attachment>> {
    let (account, raw) = app.account_of(&id)?;
    attachments_of(&app, &account, &raw.remote_id, &id).await
}

/// The picture kinds a web view can show without running anything. SVG is left out: it can hold scripts.
fn picture_kind(att: &Attachment) -> Option<&'static str> {
    let kind = |m: &str| match m.to_lowercase().as_str() {
        "image/png" => Some("image/png"),
        "image/jpeg" | "image/jpg" => Some("image/jpeg"),
        "image/gif" => Some("image/gif"),
        "image/webp" => Some("image/webp"),
        "image/bmp" => Some("image/bmp"),
        _ => None,
    };
    // Some senders label every file as plain data; then the name decides.
    kind(&att.mime).or_else(|| kind(outgoing::mime_for(&att.name)))
}

/// An attached picture, ready to show.
#[tauri::command]
pub async fn preview_attachment(app: S<'_>, id: String, attachment: String) -> Result<String> {
    let (account, raw) = app.account_of(&id)?;
    let list = attachments_of(&app, &account, &raw.remote_id, &id).await?;
    let att = list.into_iter().find(|a| a.id == attachment).ok_or_else(|| Error::user("That attachment is no longer available."))?;
    let kind = picture_kind(&att).filter(|_| att.size < 12_000_000).ok_or_else(|| Error::user("This file can't be previewed."))?;
    let data = providers::attachment(&app.engine.net, &account, &raw.remote_id, &att).await?;
    Ok(format!("data:{kind};base64,{}", STANDARD.encode(data)))
}

/// Asks where to save, then downloads. Returns false if the dialog was closed.
#[tauri::command]
pub async fn save_attachment(handle: AppHandle, app: S<'_>, id: String, attachment: String) -> Result<bool> {
    let (account, raw) = app.account_of(&id)?;
    let list = attachments_of(&app, &account, &raw.remote_id, &id).await?;
    let att = list.into_iter().find(|a| a.id == attachment).ok_or_else(|| Error::user("That attachment is no longer available."))?;
    let name: String = att.name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let Some(path) = handle.dialog().file().set_file_name(name).blocking_save_file() else { return Ok(false) };
    let path = path.into_path().map_err(|_| Error::user("That folder can't be used."))?;
    let data = providers::attachment(&app.engine.net, &account, &raw.remote_id, &att).await?;
    tokio::fs::write(&path, data).await?;
    mark_as_downloaded(path).await;
    Ok(true)
}

/// Marks a file as coming from the internet, so the system checks it before running it.
async fn mark_as_downloaded(path: std::path::PathBuf) {
    if cfg!(windows) {
        let mut zone = path.into_os_string();
        zone.push(":Zone.Identifier");
        let _ = tokio::fs::write(zone, "[ZoneTransfer]\r\nZoneId=3\r\n").await;
    } else if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("xattr").args(["-w", "com.apple.quarantine", "0081;00000000;Maily;"]).arg(path).status();
    }
}

/// Searches the servers for mail older than what is kept here. Returns how many were found.
#[tauri::command]
pub async fn search_servers(app: S<'_>, query: String, account: Option<String>) -> Result<usize> {
    let e = &app.engine;
    let mut found = 0;
    let mut failed = None;
    for a in e.store.accounts()?.iter().filter(|a| account.as_ref().is_none_or(|x| *x == a.id)) {
        match providers::search(&e.net, a, &query).await {
            Ok(list) => {
                let new: Vec<_> = list.into_iter().filter(|m| !e.store.has_message(&a.id, &m.remote_id).unwrap_or(true)).collect();
                found += new.len();
                e.store.save_messages(&a.id, &new, 0)?;
            }
            Err(err) => failed = Some(err),
        }
    }
    match failed {
        Some(e) if found == 0 => Err(e),
        _ => Ok(found),
    }
}

#[tauri::command(async)]
pub fn contacts(app: S, typed: String) -> Result<Vec<Person>> {
    app.engine.store.contacts(&typed)
}

// ---- acting ----

#[tauri::command(async)]
pub fn act(app: S, ids: Vec<String>, action: ActionKind) -> Result<Option<String>> {
    let undo = app.engine.store.act(&ids, action)?;
    app.engine.poke_queue();
    Ok(app.remember(undo))
}

#[tauri::command(async)]
pub fn snooze(app: S, ids: Vec<String>, until: i64) -> Result<Option<String>> {
    if until <= now() {
        return Err(Error::user("Pick a time in the future."));
    }
    let undo = app.engine.store.snooze(&ids, until)?;
    app.engine.poke_queue();
    Ok(app.remember(undo))
}

#[tauri::command(async)]
pub fn undo(app: S, token: String) -> Result<()> {
    let set = {
        let mut list = app.undo.lock().unwrap();
        let at = list.iter().position(|(id, _)| *id == token).ok_or_else(|| Error::user("That can't be undone any more."))?;
        list.remove(at).unwrap().1
    };
    app.engine.store.undo(&set)?;
    app.engine.poke_queue();
    Ok(())
}

#[tauri::command(async)]
pub fn set_group(app: S, ids: Vec<String>, group: Group) -> Result<()> {
    app.engine.store.set_group(&ids, group)
}

/// "done", "mailed" or "opened"
#[tauri::command]
pub async fn unsubscribe(handle: AppHandle, app: S<'_>, id: String) -> Result<&'static str> {
    let (account, raw) = app.account_of(&id)?;
    let header = &raw.signals.unsubscribe;
    let options: Vec<&str> = header.split(',').map(|s| s.trim().trim_matches(['<', '>'])).collect();
    let web = options.iter().find(|o| o.to_lowercase().starts_with("https://"));
    let mail = options.iter().find_map(|o| url::Url::parse(o).ok().filter(|u| u.scheme() == "mailto"));
    if account.provider == ProviderKind::Demo {
        return Ok("done");
    }
    if let (Some(url), true) = (web, raw.signals.one_click) {
        let r = app.engine.net.client.post(*url).form(&[("List-Unsubscribe", "One-Click")]).send().await?;
        if r.status().is_success() {
            return Ok("done");
        }
    }
    if let Some(m) = mail {
        let subject = m.query_pairs().find(|(k, _)| k.eq_ignore_ascii_case("subject")).map(|(_, v)| v.into_owned());
        let draft = Draft { account_id: account.id.clone(), to: m.path().to_string(), subject: subject.unwrap_or_else(|| "unsubscribe".into()), body: "unsubscribe".into(), ..Default::default() };
        outgoing::validate(&draft, u64::MAX)?;
        app.engine.store.queue_send(draft, 0)?;
        app.engine.poke_queue();
        return Ok("mailed");
    }
    if let Some(url) = web {
        open_outside(&handle, url)?;
        return Ok("opened");
    }
    Err(Error::user("This sender didn't include a working way to unsubscribe."))
}

// ---- writing ----

#[tauri::command(async)]
pub fn drafts(app: S) -> Result<Vec<Draft>> {
    app.engine.store.drafts()
}

#[tauri::command(async)]
pub fn save_draft(app: S, draft: Draft) -> Result<Draft> {
    app.engine.store.save_draft(draft)
}

#[tauri::command(async)]
pub fn delete_draft(app: S, id: String) -> Result<()> {
    app.engine.store.delete_draft(&id)
}

#[tauri::command]
pub async fn pick_files(handle: AppHandle) -> Result<Vec<DraftAttachment>> {
    let mut out = vec![];
    for f in handle.dialog().file().blocking_pick_files().unwrap_or_default() {
        let Ok(path) = f.into_path() else { continue };
        out.push(DraftAttachment {
            name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            size: tokio::fs::metadata(&path).await?.len(),
            path: path.to_string_lossy().into_owned(),
        });
    }
    Ok(out)
}

/// Queues a message. It leaves after ten seconds unless it is cancelled.
#[tauri::command]
pub async fn send(app: S<'_>, mut draft: Draft) -> Result<String> {
    let account = app.engine.store.account(&draft.account_id)?;
    for f in &mut draft.attachments {
        f.size = tokio::fs::metadata(&f.path).await.map_err(|_| Error::user(format!("The file \"{}\" can't be found.", f.name)))?.len();
    }
    outgoing::validate(&draft, providers::attachment_limit(account.provider))?;
    let id = app.engine.store.queue_send(draft, 10)?;
    app.engine.poke_queue();
    Ok(id)
}

#[tauri::command(async)]
pub fn cancel_send(app: S, id: String) -> Result<Draft> {
    app.engine.store.cancel_send(&id)?.ok_or_else(|| Error::user("Too late, the message has already been sent."))
}

// ---- accounts and settings ----

#[tauri::command(async)]
pub fn save_app_id(app: S, provider: ProviderKind, client_id: String, client_secret: String) -> Result<()> {
    let id = AppId { client_id: client_id.trim().into(), client_secret: client_secret.trim().into() };
    if provider == ProviderKind::Google {
        if !id.client_id.ends_with(".apps.googleusercontent.com") {
            return Err(Error::user("A Google client ID ends with .apps.googleusercontent.com."));
        }
        if id.client_secret.is_empty() {
            return Err(Error::user("Google also needs the client secret."));
        }
    } else if id.client_id.len() != 36 || id.client_id.matches('-').count() != 4 {
        return Err(Error::user("A Microsoft application ID looks like 00000000-0000-0000-0000-000000000000."));
    }
    app.engine.net.save_app_id(provider, &id)
}

#[tauri::command]
pub async fn add_account(handle: AppHandle, app: S<'_>, provider: ProviderKind) -> Result<Account> {
    if provider == ProviderKind::Demo {
        return providers::demo::install(&app.engine.store);
    }
    let Ok(_one) = app.signing_in.try_lock() else {
        return Err(Error::user("A sign-in is already open in your browser. Finish it there, or wait five minutes."));
    };
    let account = app.engine.net.sign_in(provider, |url| open_outside(&handle, url)).await?;
    desktop::show_main(&handle);
    app.engine.poke_sync();
    Ok(account)
}

/// An app password that is on the clipboard, if there is one.
#[tauri::command(async)]
pub fn copied_app_password() -> Option<String> {
    crate::clipboard::copied_app_password()
}

/// Adds Gmail with an app password.
#[tauri::command]
pub async fn add_gmail(app: S<'_>, email: String, password: String) -> Result<Account> {
    let account = providers::imap::connect(&app.engine.net, &app.engine.store, &email, &password).await?;
    // It is saved now, so it should not stay behind on the clipboard.
    crate::clipboard::forget_app_password(&password.split_whitespace().collect::<String>());
    app.engine.poke_sync();
    Ok(account)
}

#[tauri::command]
pub async fn remove_account(app: S<'_>, id: String) -> Result<()> {
    app.engine.net.forget(&id).await;
    app.engine.store.remove_account(&id)
}

#[tauri::command(async)]
pub fn set_signature(app: S, id: String, signature: String) -> Result<()> {
    app.engine.store.set_signature(&id, &signature)
}

#[tauri::command(async)]
pub fn save_settings(app: S, settings: Settings) -> Result<()> {
    app.engine.store.save_settings(&settings)
}

#[tauri::command(async)]
pub fn set_glass(handle: AppHandle, glass: String) -> Result<()> {
    desktop::set_glass(&handle, &glass)
}

#[tauri::command(async)]
pub fn sync_now(app: S) {
    app.engine.poke_sync();
}

// ---- meetings ----

#[tauri::command]
pub async fn list_meetings(app: S<'_>) -> Result<Vec<Meeting>> {
    let e = &app.engine;
    let mut all = vec![];
    let mut failed = None;
    for a in e.store.accounts()? {
        match a.provider {
            ProviderKind::Google => match meet::upcoming(&e.net, &a).await {
                Ok(list) => all.extend(list),
                Err(err) => failed = Some(err),
            },
            ProviderKind::Demo => all.extend(providers::demo::meetings(&a.id)),
            // Their meetings are in Google Calendar, which needs an app ID to read.
            ProviderKind::Imap | ProviderKind::Microsoft => {}
        }
    }
    if let (Some(e), true) = (failed, all.is_empty()) {
        return Err(e);
    }
    // The same meeting can be in more than one of your calendars.
    all.sort_by(|a, b| (a.start, &a.link).cmp(&(b.start, &b.link)));
    all.dedup_by(|a, b| a.start == b.start && a.link == b.link);
    Ok(all)
}

#[tauri::command]
pub async fn schedule_meeting(app: S<'_>, meeting: NewMeeting) -> Result<Meeting> {
    let a = app.engine.store.account(&meeting.account_id)?;
    match a.provider {
        ProviderKind::Google => meet::schedule(&app.engine.net, &a, &meeting).await,
        ProviderKind::Demo => Err(Error::user("The demo mailbox can't create real meetings. Add a Google account first.")),
        ProviderKind::Imap => Err(Error::user("Schedule this one in Google Calendar.")),
        ProviderKind::Microsoft => Err(Error::user("Google Meet needs a Google account.")),
    }
}

/// Starts a call now and returns its link, or nothing if Meet has to make the link itself.
#[tauri::command]
pub async fn start_meeting(handle: AppHandle, app: S<'_>, account: Option<String>) -> Result<Option<String>> {
    let mut link = None;
    if let Some(a) = account.and_then(|id| app.engine.store.account(&id).ok()).filter(|a| a.provider == ProviderKind::Google) {
        link = meet::instant(&app.engine.net, &a).await?;
    }
    desktop::open_meet(&handle, &meet::meet_url(link.as_deref().unwrap_or("https://meet.google.com/new"))?)?;
    Ok(link)
}

#[tauri::command]
pub async fn join_meeting(handle: AppHandle, link: String) -> Result<()> {
    desktop::open_meet(&handle, &meet::meet_url(&link)?)
}

/// Opens Google Calendar in the call window with the meeting already filled in,
/// or just the calendar when there is nothing to fill in.
#[tauri::command]
pub async fn open_calendar(handle: AppHandle, meeting: Option<NewMeeting>) -> Result<()> {
    desktop::open_meet(&handle, &meet::calendar_url(meeting.as_ref())?)
}

// ---- links ----

fn open_outside(handle: &AppHandle, url: &str) -> Result<()> {
    let ok = url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "https" | "http"));
    if !ok {
        return Err(Error::user("That link can't be opened."));
    }
    handle.opener().open_url(url, None::<&str>).map_err(|e| Error::user(e.to_string()))
}

#[tauri::command(async)]
pub fn open_link(handle: AppHandle, url: String) -> Result<()> {
    open_outside(&handle, &url)
}
