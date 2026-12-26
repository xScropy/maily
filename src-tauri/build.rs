fn main() {
    // Naming the commands puts them behind permissions, so only windows with the
    // "main" capability can call them. The Google Meet window has none.
    const COMMANDS: &[&str] = &[
        "bootstrap",
        "list_threads",
        "get_thread",
        "counts",
        "brief",
        "message_body",
        "list_attachments",
        "preview_attachment",
        "save_attachment",
        "search_servers",
        "contacts",
        "act",
        "snooze",
        "undo",
        "set_group",
        "unsubscribe",
        "drafts",
        "save_draft",
        "delete_draft",
        "pick_files",
        "send",
        "cancel_send",
        "save_app_id",
        "add_account",
        "add_gmail",
        "remove_account",
        "set_signature",
        "save_settings",
        "set_glass",
        "sync_now",
        "list_meetings",
        "schedule_meeting",
        "start_meeting",
        "join_meeting",
        "open_calendar",
        "open_link",
    ];
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)))
        .expect("tauri build script");
}
