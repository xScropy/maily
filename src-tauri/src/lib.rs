mod auth;
mod clipboard;
mod commands;
mod desktop;
mod error;
mod meet;
mod model;
mod outgoing;
mod providers;
mod render;
mod store;
mod sync;
#[cfg(test)]
mod tests;
mod triage;

use error::Result;
use std::path::PathBuf;
use std::sync::Arc;
use sync::{Engine, Event};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_notification::NotificationExt;

/// Where the mail database lives. `MAILY_DATA` points it elsewhere, which testing uses.
fn data_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = match std::env::var_os("MAILY_DATA") {
        Some(d) => PathBuf::from(d),
        None => app.path().app_local_data_dir()?,
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let on = app.try_state::<commands::App>().and_then(|s| s.engine.store.settings().ok()).is_none_or(|s| s.notify_important);
    if on {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

fn on_event(app: &AppHandle, event: Event) {
    let _ = match event {
        Event::MailUpdated => app.emit("mail-updated", ()),
        Event::AccountsChanged => app.emit("accounts-changed", ()),
        Event::Rejected(m) => app.emit("notice", m),
        Event::SendFailed(m) => {
            notify(app, "Email not sent", &m);
            app.emit("notice", m)
        }
        Event::Important(m) => {
            let body = if m.summary.is_empty() { m.subject.clone() } else { format!("{}\n{}", m.subject, m.summary) };
            notify(app, &m.from, &body);
            app.emit("new-important", m.id)
        }
        Event::Woke { from, subject } => {
            notify(app, &format!("Back from snooze: {from}"), &subject);
            Ok(())
        }
    };
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // A second start brings the first one forward, unless it was given its own mailbox.
    if std::env::var_os("MAILY_DATA").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| desktop::show_main(app)));
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let store = Arc::new(store::Store::open(&data_dir(&handle)?.join("maily.db"))?);
            let net = auth::Net::new(store.clone(), auth::Endpoints::default())?;
            // Starts with the made-up mailbox, for a first look or for screenshots.
            if std::env::var_os("MAILY_DEMO").is_some() && store.accounts()?.is_empty() {
                providers::demo::install(&store)?;
            }
            let events = handle.clone();
            let engine = Engine::new(store, net, move |e| on_event(&events, e));
            app.manage(commands::App::new(engine.clone()));
            desktop::tray(&handle)?;
            desktop::show_main(&handle);
            tauri::async_runtime::spawn(engine.run());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::list_threads,
            commands::get_thread,
            commands::counts,
            commands::brief,
            commands::message_body,
            commands::list_attachments,
            commands::preview_attachment,
            commands::save_attachment,
            commands::search_servers,
            commands::contacts,
            commands::act,
            commands::snooze,
            commands::undo,
            commands::set_group,
            commands::unsubscribe,
            commands::drafts,
            commands::save_draft,
            commands::delete_draft,
            commands::pick_files,
            commands::send,
            commands::cancel_send,
            commands::save_app_id,
            commands::add_account,
            commands::add_gmail,
            commands::copied_app_password,
            commands::remove_account,
            commands::set_signature,
            commands::save_settings,
            commands::set_glass,
            commands::sync_now,
            commands::list_meetings,
            commands::schedule_meeting,
            commands::start_meeting,
            commands::join_meeting,
            commands::open_calendar,
            commands::open_link,
        ])
        .build(tauri::generate_context!())
        .expect("Maily could not start");

    app.run(|app, event| match event {
        RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } if label == "main" => desktop::main_closed(app),
        // No exit code means the last window closed; Quit in the tray passes one.
        RunEvent::ExitRequested { code: None, api, .. } => {
            let stay = app.try_state::<commands::App>().and_then(|s| s.engine.store.settings().ok()).is_none_or(|s| s.close_to_tray);
            if stay {
                api.prevent_exit();
            }
        }
        // A click on the Dock icon.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => desktop::show_main(app),
        _ => {}
    });
}
