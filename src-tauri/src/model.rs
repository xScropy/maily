//! Shared data types. Anything that crosses to the interface is camelCase.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Google,
    Microsoft,
    /// Gmail with an app password.
    Imap,
    Demo,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
            Self::Imap => "imap",
            Self::Demo => "demo",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "google" => Some(Self::Google),
            "microsoft" => Some(Self::Microsoft),
            "imap" => Some(Self::Imap),
            "demo" => Some(Self::Demo),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub provider: ProviderKind,
    pub email: String,
    pub name: String,
    pub color: String,
    /// "ok", "syncing", "reauth" or "error"
    pub status: String,
    pub status_detail: String,
    pub signature: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Folder {
    Inbox,
    Archive,
    Sent,
    Trash,
}

impl Folder {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Archive => "archive",
            Self::Sent => "sent",
            Self::Trash => "trash",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "inbox" => Self::Inbox,
            "sent" => Self::Sent,
            "trash" => Self::Trash,
            _ => Self::Archive,
        }
    }
}

/// The four piles mail is sorted into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Important,
    Normal,
    Low,
    Suggested,
}

impl Group {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Important => "important",
            Self::Normal => "normal",
            Self::Low => "low",
            Self::Suggested => "suggested",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "important" => Self::Important,
            "low" => Self::Low,
            "suggested" => Self::Suggested,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub content_id: String,
    pub inline: bool,
}

/// Facts about a message that sorting needs but the reader does not show.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Signals {
    pub list_id: bool,
    pub bulk: bool,
    pub automated: bool,
    /// `Some(false)` means the receiving server reported a failed DMARC, SPF or DKIM check.
    pub auth_pass: Option<bool>,
    /// "promotions", "social", "updates", "forums", "focused", "other" or ""
    pub category: String,
    pub provider_important: bool,
    /// List-Unsubscribe header value.
    pub unsubscribe: String,
    pub one_click: bool,
}

/// A message as delivered by a provider, before sorting.
#[derive(Debug, Clone)]
pub struct RemoteMessage {
    pub remote_id: String,
    pub thread_id: String,
    pub folder: Folder,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub subject: String,
    pub snippet: String,
    /// Unix seconds.
    pub date: i64,
    pub unread: bool,
    pub starred: bool,
    pub html: String,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub has_attachments: bool,
    pub signals: Signals,
    pub message_id: String,
    pub references: String,
}

impl Default for RemoteMessage {
    fn default() -> Self {
        Self {
            remote_id: String::new(),
            thread_id: String::new(),
            folder: Folder::Inbox,
            from: Person::default(),
            to: vec![],
            cc: vec![],
            subject: String::new(),
            snippet: String::new(),
            date: 0,
            unread: false,
            starred: false,
            html: String::new(),
            text: String::new(),
            attachments: vec![],
            has_attachments: false,
            signals: Signals::default(),
            message_id: String::new(),
            references: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FlagUpdate {
    pub remote_id: String,
    pub folder: Folder,
    pub unread: bool,
    pub starred: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    /// "date", "amount", "code", "ask" or "meet"
    pub kind: String,
    pub text: String,
}

/// One row in the message list: the newest message of a conversation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadRow {
    pub id: String,
    pub account_id: String,
    pub from: Person,
    pub to: Vec<Person>,
    pub subject: String,
    pub snippet: String,
    pub summary: String,
    pub date: i64,
    pub unread: bool,
    pub starred: bool,
    pub has_attachments: bool,
    pub group: Group,
    pub reason: String,
    pub count: i64,
    pub snooze_until: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub id: String,
    pub account_id: String,
    pub thread_id: String,
    pub folder: Folder,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub subject: String,
    pub snippet: String,
    pub date: i64,
    pub unread: bool,
    pub starred: bool,
    pub group: Group,
    pub reason: String,
    pub summary: String,
    pub facts: Vec<Fact>,
    pub attachments: Vec<Attachment>,
    pub can_unsubscribe: bool,
    pub auth_failed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub total: i64,
    pub items: Vec<ThreadRow>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListQuery {
    /// inbox, suggested, starred, snoozed, sent, archive, trash or all
    pub view: String,
    pub account: Option<String>,
    pub group: Option<Group>,
    pub search: String,
    pub offset: i64,
    pub limit: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    Read,
    Unread,
    Star,
    Unstar,
    Archive,
    Trash,
    Inbox,
}

impl ActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Unread => "unread",
            Self::Star => "star",
            Self::Unstar => "unstar",
            Self::Archive => "archive",
            Self::Trash => "trash",
            Self::Inbox => "inbox",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "read" => Self::Read,
            "unread" => Self::Unread,
            "star" => Self::Star,
            "unstar" => Self::Unstar,
            "archive" => Self::Archive,
            "trash" => Self::Trash,
            "inbox" => Self::Inbox,
            _ => return None,
        })
    }
    /// Moves wait a few seconds so that Undo usually never reaches the server.
    pub fn is_move(self) -> bool {
        matches!(self, Self::Archive | Self::Trash | Self::Inbox)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DraftAttachment {
    pub path: String,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Draft {
    pub id: String,
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<DraftAttachment>,
    /// Local id of the message being answered, for threading.
    pub reply_to: Option<String>,
    /// "reply" or "forward" when the original should be included below, else "".
    pub quote: String,
    pub updated: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub inbox_unread: i64,
    pub important_unread: i64,
    pub suggested: i64,
    pub snoozed: i64,
    pub drafts: i64,
    pub per_account: std::collections::HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub headline: String,
    pub need_you: Vec<ThreadRow>,
    pub need_you_total: i64,
    pub normal: i64,
    pub low: i64,
    pub suggested: i64,
    /// Short sentences about notable facts, newest first.
    pub highlights: Vec<Highlight>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Highlight {
    pub id: String,
    /// Subject of the email the fact comes from.
    pub about: String,
    pub fact: Fact,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Meeting {
    pub id: String,
    pub account_id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub link: String,
    pub guests: Vec<String>,
    pub organizer: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewMeeting {
    pub account_id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub guests: Vec<String>,
    pub notes: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "auto", "light" or "dark"
    pub theme: String,
    pub close_to_tray: bool,
    pub notify_important: bool,
    /// Pictures from the internet. Suspicious mail keeps them hidden either way.
    pub show_pictures: bool,
    /// "window" or "edge" (a browser window)
    pub meet_mode: String,
    /// "desktop" (frosted) or "clear" to see through the window, "scene" for the painted background
    pub glass: String,
    /// A preset name, or "h:" and a hue
    pub tint: String,
    /// How see-through the glass is, 0 to 100
    pub clarity: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            close_to_tray: true,
            notify_important: true,
            show_pictures: true,
            meet_mode: "window".into(),
            // Linux has no common way to blur the desktop behind a window.
            glass: if cfg!(target_os = "linux") { "scene" } else { "desktop" }.into(),
            tint: "dusk".into(),
            clarity: 60,
        }
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
