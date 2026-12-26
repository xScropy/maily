//! The main window, the call window and the tray icon.

use crate::commands::App;
use crate::error::{Error, Result};
use crate::meet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::utils::config::WindowEffectsConfig;
use tauri::webview::NewWindowResponse;
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

/// Opens the main window, or brings it forward. Closing it destroys it, which frees its memory.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let Ok(profile) = crate::data_dir(app).map(|d| d.join("ui")) else { return };
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .data_directory(profile)
        .title("Maily")
        .inner_size(1240.0, 800.0)
        .min_inner_size(560.0, 480.0)
        .center()
        .shadow(true)
        // The system blurs what is behind the window; the interface lays its tinted panes on top.
        .transparent(true);
    #[cfg(windows)]
    {
        // Without no_redirection_bitmap, Windows keeps an opaque white surface under the page.
        builder = builder.decorations(false).no_redirection_bitmap(true).effects(frosting());
    }
    #[cfg(target_os = "macos")]
    {
        // Keeps the real window buttons, drawn over the page.
        builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).effects(frosting());
    }
    #[cfg(target_os = "linux")]
    {
        builder = builder.decorations(false);
    }
    if let Ok(_window) = builder.build() {
        #[cfg(windows)]
        keep_glass_when_inactive(&_window);
        if let Some(state) = app.try_state::<App>() {
            state.engine.active.store(true, Ordering::Relaxed);
            state.engine.poke_sync();
        }
    }
}

/// The system's own blur. Linux has no common one, so it isn't offered there.
fn frosting() -> WindowEffectsConfig {
    let effect = if cfg!(target_os = "macos") { Effect::HudWindow } else { Effect::Acrylic };
    EffectsBuilder::new().effect(effect).state(EffectState::Active).build()
}

/// Windows paints its frosting solid as soon as another window is active. Telling the frame
/// that it is still active keeps the glass see-through; focus itself is not affected.
#[cfg(windows)]
fn keep_glass_when_inactive(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, WM_NCACTIVATE};

    unsafe extern "system" fn frame(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        let result = DefSubclassProc(h, msg, w, l);
        if msg == WM_NCACTIVATE && w.0 == 0 {
            // -1 means "don't redraw the frame", which this window doesn't have.
            DefWindowProcW(h, msg, WPARAM(1), LPARAM(-1));
        }
        result
    }
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(h) = w.hwnd() {
            // SAFETY: runs on the thread that owns the window, with a procedure that lives as long as the program.
            unsafe {
                let _ = SetWindowSubclass(HWND(h.0), Some(frame), 1, 0);
            }
        }
    });
}

/// "desktop" is frosted, "clear" shows the desktop as it is.
pub fn set_glass(app: &AppHandle, glass: &str) -> Result<()> {
    if let Some(w) = app.get_webview_window("main") {
        let effect = (glass == "desktop" && !cfg!(target_os = "linux")).then(frosting);
        w.set_effects(effect)?;
    }
    Ok(())
}

pub fn main_closed(app: &AppHandle) {
    if let Some(state) = app.try_state::<App>() {
        state.engine.active.store(false, Ordering::Relaxed);
    }
}

/// Opens a call in its own window, or in a browser if that is what works on this computer.
///
/// The web views of macOS and Linux don't support Google Meet, so calls go to a browser there.
pub fn open_meet(app: &AppHandle, url: &url::Url) -> Result<()> {
    let edge = app.try_state::<App>().and_then(|s| s.engine.store.settings().ok()).is_some_and(|s| s.meet_mode == "edge");
    if edge || !cfg!(windows) {
        return open_in_browser(app, url);
    }
    if let Some(w) = app.get_webview_window("meet") {
        w.navigate(url.clone())?;
        let _ = w.unminimize();
        w.set_focus()?;
        return Ok(());
    }
    let (nav, popup, wanted) = (app.clone(), app.clone(), url.clone());
    let profile = crate::data_dir(app)?.join("meet-profile");
    // Its own profile keeps the call's Google sign-in apart from the mail window.
    // It gets no capability, so pages in it cannot call any Maily command.
    WebviewWindowBuilder::new(app, "meet", WebviewUrl::External(url.clone()))
        .title("Google Meet")
        .inner_size(1180.0, 780.0)
        .min_inner_size(480.0, 420.0)
        .center()
        .data_directory(profile)
        .on_navigation(move |u| {
            if u.host_str().is_some_and(|h| h.starts_with("accounts.google.")) && u.path().contains("/rejected") {
                fall_back_to_browser(&nav, &wanted);
                return false;
            }
            let ok = meet::may_visit(u);
            if !ok && u.scheme() == "https" {
                let _ = nav.opener().open_url(u.as_str(), None::<&str>);
            }
            ok
        })
        .on_new_window(move |u, _| {
            if u.scheme() == "https" {
                let _ = popup.opener().open_url(u.as_str(), None::<&str>);
            }
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

/// Google declined to sign in inside the app. Remember that and use a browser from now on.
fn fall_back_to_browser(app: &AppHandle, url: &url::Url) {
    let (app, url) = (app.clone(), url.clone());
    tauri::async_runtime::spawn(async move {
        if let Some(state) = app.try_state::<App>() {
            if let Ok(mut s) = state.engine.store.settings() {
                s.meet_mode = "edge".into();
                let _ = state.engine.store.save_settings(&s);
            }
        }
        let opened = open_in_browser(&app, &url);
        if let Some(w) = app.get_webview_window("meet") {
            let _ = w.close();
        }
        let _ = app.emit("settings-changed", ());
        let _ = app.emit(
            "notice",
            match opened {
                Ok(()) => "Google doesn't allow signing in inside the app, so calls now open in your browser.".to_string(),
                Err(e) => e.to_string(),
            },
        );
    });
}

/// A clean window without tabs from a Chromium browser, or a normal tab in the default one.
fn open_in_browser(app: &AppHandle, url: &url::Url) -> Result<()> {
    if app_window(url).is_some_and(|mut c| c.spawn().is_ok()) {
        return Ok(());
    }
    app.opener().open_url(url.as_str(), None::<&str>).map_err(|e| Error::user(e.to_string()))
}

#[cfg(windows)]
fn app_window(url: &url::Url) -> Option<Command> {
    let edge = ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|p| PathBuf::from(p).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.exists())?;
    let mut c = Command::new(edge);
    c.arg(format!("--app={url}"));
    Some(c)
}

#[cfg(target_os = "macos")]
fn app_window(url: &url::Url) -> Option<Command> {
    let name = ["Google Chrome", "Microsoft Edge", "Brave Browser", "Chromium"].into_iter().find(|n| PathBuf::from(format!("/Applications/{n}.app")).exists())?;
    let mut c = Command::new("open");
    c.args(["-na", name, "--args"]).arg(format!("--app={url}"));
    Some(c)
}

#[cfg(target_os = "linux")]
fn app_window(url: &url::Url) -> Option<Command> {
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "brave-browser"];
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())?;
    let mut c = Command::new(found);
    c.arg(format!("--app={url}"));
    Some(c)
}

pub fn tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Maily", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Check for mail", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut b = TrayIconBuilder::with_id("tray")
        .tooltip("Maily")
        .menu(&Menu::with_items(app, &[&open, &check, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "check" => {
                if let Some(s) = app.try_state::<App>() {
                    s.engine.poke_sync();
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}
