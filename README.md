# Maily

A light desktop mail app for Windows. It brings your Gmail and Outlook accounts together, tells you what needs you, suggests what can go, and opens Google Meet calls in their own window.

Sorting and summaries run on this computer. Nothing is moved to the trash without you.

To connect accounts, follow [docs/SETUP.md](docs/SETUP.md).

## Development

Needs Rust, Node and the Visual Studio C++ Build Tools.

| Command | Does |
|---|---|
| `npm install` | Installs the interface's packages |
| `npm run tauri dev` | Runs the app with live reload |
| `npm run check` | Type-checks the interface |
| `cargo test` in `src-tauri` | Runs the Rust tests, which never touch the internet |
| `npm run tauri build` | Builds the installer into `src-tauri/target/release/bundle/nsis` |

Set `MAILY_DATA` to a folder to run with a separate mailbox.

## Where things are

| Path | Holds |
|---|---|
| `src/lib/components` | The screens |
| `src-tauri/src/auth` | Sign-in and tokens |
| `src-tauri/src/providers` | Gmail (app password or app ID), Outlook and the demo mailbox |
| `src-tauri/src/sync` | Keeping the local mailbox and the servers in step |
| `src-tauri/src/store` | The SQLite database, the action queue and undo |
| `src-tauri/src/triage` | Sorting, learning and summaries |
| `src-tauri/src/render` | Making email HTML safe to show |
| `src-tauri/src/meet` | Meetings |

## Limits

- Outlook mail that rules move into your own folders isn't shown.
- Outlook accounts can send up to about 2.8 MB of attachments, Gmail up to 24 MB.
- Mail older than 90 days is found through search only.
- Drafts stay on this computer.
