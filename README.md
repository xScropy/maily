<div align="center">

<img src="docs/images/icon.png" width="112" alt="">

# Maily

**All your mail, in one calm place.**

A light desktop app for Gmail and Outlook. It tells you what needs you, sets the rest aside,<br>and never throws anything away without asking.

[![Build](https://github.com/xScropy/maily/actions/workflows/build.yml/badge.svg)](https://github.com/xScropy/maily/actions/workflows/build.yml)
![Windows, macOS and Linux](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-8c3a5b)
![Tauri 2](https://img.shields.io/badge/Tauri-2-d99136)
![Rust](https://img.shields.io/badge/Rust-3f6e5a)
![Svelte 5](https://img.shields.io/badge/Svelte-5-a8322f)

[Download](#download) · [Tour](#tour) · [Connect your accounts](#connect-your-accounts) · [Privacy](#privacy) · [Development](#development)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/today-dark.webp">
  <img src="docs/images/today-light.webp" alt="The Today page: six emails that need an answer with short summaries, how many can wait, dates and amounts worth noting, and today's meetings">
</picture>

</div>

## Why Maily

- **A short answer to "what did I get?"** One page shows what needs you, with a summary of each email.
- **Everything runs on your computer.** Sorting and summaries use rules and a small model that learns from you. No email text goes to an AI service.
- **You stay in charge.** Maily suggests what to throw away. You approve it, and you can undo it.
- **Light.** It uses the web view your system already has, so the Windows installer is about 3 MB.
- **English and Arabic side by side.** Right-to-left mail reads, sorts and summarizes properly.

## Tour

### Read less, know more

Every email opens with its key sentences, plus the dates, amounts and codes in it. A click copies a code or joins a meeting. The summary only uses sentences from the email itself, and Maily always says why it sorted something the way it did.

<img src="docs/images/read.webp" alt="An email conversation with a summary, chips for dates and an amount, and the reason it was marked important">

### It learns what matters to you

Mail goes into **Important**, **Normal**, **Low priority** or **Suggested trash**. Change one, and new mail from that sender follows.

<img src="docs/images/sort.webp" alt="A menu for moving an email to another pile">

### Clear out in one go

**Clear out** collects promotions and other mail you probably won't miss. Look through it, move it all to the trash with one click, or undo. Receipts, sign-in codes, security alerts, starred mail and people you write to are never suggested. You can unsubscribe from here too.

<img src="docs/images/clear-out.webp" alt="Four promotions suggested for the trash, with a button to move them all">

### Write, and change your mind

Reply, forward, attach files, and save drafts as you type. Every message waits ten seconds before it leaves, so you can still take it back.

<img src="docs/images/write.webp" alt="Writing a new email in a floating panel">

### Snooze it until later

Send an email away until this evening, tomorrow, next week or a time you pick.

<img src="docs/images/snooze.webp" alt="The snooze menu with suggested times">

### Pictures, right in the message

Attached pictures show under the email and open large. Pictures from the internet stay hidden in junk and in mail whose sender can't be verified.

<img src="docs/images/pictures.webp" alt="An attached picture shown under an email">

### Find anything

Search as you type, in any language. For mail older than 90 days, search your account online from the same place.

<img src="docs/images/search.webp" alt="Search results for the word house">

### At home in Arabic

<img src="docs/images/arabic.webp" alt="An Arabic email with its summary, laid out from right to left">

### Google Meet

Start a call, join one from a link or code, or schedule one with guests. On Windows, calls open in their own Maily window, which has no access to your mail. On macOS and Linux they open in a clean browser window.

<img src="docs/images/meetings.webp" alt="Scheduling a meeting, with the next meetings listed below">

### Glass, in your colour

Let your desktop show through, frosted or clear, or use the painted hills, where the sun and moon follow the time of day. Choose a colour or mix your own, and decide how see-through the glass is.

<img src="docs/images/colours.webp" alt="Maily in green, blue, red and violet, in light and dark">

<img src="docs/images/glass.webp" alt="Settings for the background, glass colour and transparency">

| | Windows | macOS | Linux |
|---|:---:|:---:|:---:|
| Frosted desktop | ✓ | ✓ | |
| Clear desktop | ✓ | ✓ | with a compositor |
| Painted hills | ✓ | ✓ | ✓ |

### Any window size

<img src="docs/images/narrow.webp" alt="Maily in a narrow window, showing the list and an email">

### Keyboard shortcuts

| Key | Does | Key | Does |
|---|---|---|---|
| <kbd>J</kbd> <kbd>K</kbd> | Next, previous email | <kbd>R</kbd> | Reply |
| <kbd>E</kbd> | Archive | <kbd>A</kbd> | Reply all |
| <kbd>Delete</kbd> | Move to trash | <kbd>F</kbd> | Forward |
| <kbd>S</kbd> | Star | <kbd>C</kbd> | New email |
| <kbd>U</kbd> | Mark as unread | <kbd>/</kbd> | Search |
| <kbd>Esc</kbd> | Close | <kbd>Ctrl</kbd> <kbd>Enter</kbd> | Send |

## Download

Get the newest version from [Releases](https://github.com/xScropy/maily/releases).

| System | File | Needs |
|---|---|---|
| Windows | `Maily_…_x64-setup.exe` | Windows 11, or Windows 10 with WebView2 |
| macOS | `Maily_…_universal.dmg` | macOS 13 or newer, Apple silicon or Intel |
| Debian, Ubuntu | `Maily_…_amd64.deb` | WebKitGTK 4.1 |
| Fedora, openSUSE | `Maily-….x86_64.rpm` | WebKitGTK 4.1 |
| Other Linux | `Maily_…_amd64.AppImage` | Nothing else |

Maily isn't signed with a paid certificate yet, so your system asks once whether you trust it:

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** open Maily once, then go to **System Settings, Privacy & Security** and choose **Open Anyway**.

> [!NOTE]
> Maily is developed on Windows. The macOS and Linux versions are built, tested and started automatically for every change, but have had little everyday use so far. [Reports are welcome](https://github.com/xScropy/maily/issues).

## Connect your accounts

Want to look around first? Choose **Look around with made-up mail** on the first screen.

**Gmail** takes about a minute and is free:

1. Choose **Add Gmail**, type your address and press **Continue with Google**.
2. On Google's page, type **Maily**, press **Create** and copy the 16 letters.
3. Go back to Maily. It connects by itself, and is ready for your next account.

<img src="docs/images/accounts.webp" alt="Adding a Gmail account in Settings">

Google only lets other apps in with such an app password, not with your normal one. **Outlook** needs an app ID that you create once. [The setup guide](docs/SETUP.md) covers both.

## Privacy

- Your mail goes directly between your computer and Google or Microsoft. There is no Maily server and no tracking.
- Passwords and sign-ins are encrypted with Windows' own protection, the macOS Keychain or your Linux desktop's secret service.
- The last 90 days of mail are kept in a database in your user folder. It is protected by your system account, not encrypted separately.
- Emails are cleaned before they are shown, and can't run scripts. Links that pretend to lead somewhere else are pointed out before they open.

## Good to know

- Outlook mail that rules move into your own folders isn't shown.
- Outlook accounts can send about 2.8 MB of attachments, Gmail accounts about 24 MB.
- Drafts and snoozes stay on this computer.

## Development

You need [Rust](https://rustup.rs), [Node](https://nodejs.org) 22 or newer, and [Tauri's system packages](https://tauri.app/start/prerequisites/) for your system.

```bash
npm install
npm run tauri dev      # run with live reload
npm run tauri build    # build the installer for this system
```

| Command | Does |
|---|---|
| `npm run check` | Type-checks the interface |
| `cargo test --lib` in `src-tauri` | Runs the tests against stand-ins for Google and Microsoft, without the internet |
| `node scripts/screenshots.mjs`, then `python scripts/frame.py` | Takes this page's pictures again (Windows) |

Set `MAILY_DATA` to a folder to use a separate mailbox, and `MAILY_DEMO=1` to start with the made-up one.

```
src/                    Interface in Svelte
  lib/components/       One file per screen or part
src-tauri/src/          Everything else, in Rust
  providers/            Gmail, Outlook and the made-up mailbox
  sync/                 Keeps this computer and the servers in step
  store/                Database, action queue and undo
  triage/               Sorting, learning and summaries
  render/               Makes email safe to show
  auth/                 Sign-in and encrypted secrets
  meet/                 Meetings
```

GitHub Actions builds every change on all three systems. Pushing a tag such as `v0.1.0` prepares a draft release with all installers.
