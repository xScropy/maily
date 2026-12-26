// Typed access to everything the Rust side offers.
import { invoke } from '@tauri-apps/api/core';

export type Provider = 'google' | 'microsoft' | 'imap' | 'demo';
export type Group = 'important' | 'normal' | 'low' | 'suggested';
export type Action = 'read' | 'unread' | 'star' | 'unstar' | 'archive' | 'trash' | 'inbox';
export type Folder = 'inbox' | 'archive' | 'sent' | 'trash';

export interface Person { name: string; email: string }
export interface Account {
  id: string; provider: Provider; email: string; name: string; color: string;
  status: 'ok' | 'syncing' | 'reauth' | 'error'; statusDetail: string; signature: string;
}
export interface Settings {
  theme: 'auto' | 'light' | 'dark'; closeToTray: boolean; notifyImportant: boolean;
  showPictures: boolean; meetMode: 'window' | 'edge';
  glass: 'desktop' | 'clear' | 'scene'; tint: string; clarity: number;
}
export interface Bootstrap {
  accounts: Account[]; settings: Settings; googleReady: boolean; microsoftReady: boolean; version: string;
  platform: 'windows' | 'macos' | 'linux';
}
export interface Thread {
  id: string; accountId: string; from: Person; to: Person[]; subject: string; snippet: string; summary: string;
  date: number; unread: boolean; starred: boolean; hasAttachments: boolean; group: Group; reason: string;
  count: number; snoozeUntil: number | null;
}
export interface Fact { kind: 'date' | 'amount' | 'code' | 'ask' | 'meet'; text: string }
export interface Attachment { id: string; name: string; mime: string; size: number; contentId: string; inline: boolean }
export interface Message {
  id: string; accountId: string; threadId: string; folder: Folder; from: Person; to: Person[]; cc: Person[];
  subject: string; snippet: string; date: number; unread: boolean; starred: boolean; group: Group; reason: string;
  summary: string; facts: Fact[]; attachments: Attachment[]; canUnsubscribe: boolean; authFailed: boolean;
}
export interface Body { html: string; hasRemoteImages: boolean; hasInlineImages: boolean }
export interface Counts {
  inboxUnread: number; importantUnread: number; suggested: number; snoozed: number; drafts: number;
  perAccount: Record<string, number>;
}
export interface Brief {
  headline: string; needYou: Thread[]; needYouTotal: number; normal: number; low: number; suggested: number;
  highlights: { id: string; about: string; fact: Fact }[];
}
export interface ListQuery { view: string; account?: string | null; group?: Group | null; search?: string; offset: number; limit: number }
export interface DraftFile { path: string; name: string; size: number }
export interface Draft {
  id: string; accountId: string; to: string; cc: string; bcc: string; subject: string; body: string;
  attachments: DraftFile[]; replyTo: string | null; quote: '' | 'reply' | 'forward'; updated: number;
}
export interface Meeting {
  id: string; accountId: string; title: string; start: number; end: number; link: string; guests: string[]; organizer: string;
}
export interface NewMeeting {
  accountId: string; title: string; start: number; end: number; guests: string[]; notes: string; timeZone: string;
}

export const api = {
  bootstrap: () => invoke<Bootstrap>('bootstrap'),
  list: (query: ListQuery) => invoke<{ total: number; items: Thread[] }>('list_threads', { query }),
  thread: (id: string) => invoke<Message[]>('get_thread', { id }),
  counts: () => invoke<Counts>('counts'),
  brief: (account: string | null) => invoke<Brief>('brief', { account }),
  body: (id: string, images: boolean, inline: boolean) => invoke<Body>('message_body', { id, images, inline }),
  attachments: (id: string) => invoke<Attachment[]>('list_attachments', { id }),
  preview: (id: string, attachment: string) => invoke<string>('preview_attachment', { id, attachment }),
  saveAttachment: (id: string, attachment: string) => invoke<boolean>('save_attachment', { id, attachment }),
  searchServers: (query: string, account: string | null) => invoke<number>('search_servers', { query, account }),
  contacts: (typed: string) => invoke<Person[]>('contacts', { typed }),
  act: (ids: string[], action: Action) => invoke<string | null>('act', { ids, action }),
  snooze: (ids: string[], until: number) => invoke<string | null>('snooze', { ids, until }),
  undo: (token: string) => invoke<void>('undo', { token }),
  setGroup: (ids: string[], group: Group) => invoke<void>('set_group', { ids, group }),
  unsubscribe: (id: string) => invoke<'done' | 'mailed' | 'opened'>('unsubscribe', { id }),
  drafts: () => invoke<Draft[]>('drafts'),
  saveDraft: (draft: Draft) => invoke<Draft>('save_draft', { draft }),
  deleteDraft: (id: string) => invoke<void>('delete_draft', { id }),
  pickFiles: () => invoke<DraftFile[]>('pick_files'),
  send: (draft: Draft) => invoke<string>('send', { draft }),
  cancelSend: (id: string) => invoke<Draft>('cancel_send', { id }),
  saveAppId: (provider: Provider, clientId: string, clientSecret: string) =>
    invoke<void>('save_app_id', { provider, clientId, clientSecret }),
  addAccount: (provider: Provider) => invoke<Account>('add_account', { provider }),
  addGmail: (email: string, password: string) => invoke<Account>('add_gmail', { email, password }),
  copiedAppPassword: () => invoke<string | null>('copied_app_password'),
  openCalendar: (meeting: NewMeeting | null) => invoke<void>('open_calendar', { meeting }),
  removeAccount: (id: string) => invoke<void>('remove_account', { id }),
  setSignature: (id: string, signature: string) => invoke<void>('set_signature', { id, signature }),
  saveSettings: (settings: Settings) => invoke<void>('save_settings', { settings }),
  setGlass: (glass: string) => invoke<void>('set_glass', { glass }),
  syncNow: () => invoke<void>('sync_now'),
  meetings: () => invoke<Meeting[]>('list_meetings'),
  schedule: (meeting: NewMeeting) => invoke<Meeting>('schedule_meeting', { meeting }),
  startMeeting: (account: string | null) => invoke<string | null>('start_meeting', { account }),
  join: (link: string) => invoke<void>('join_meeting', { link }),
  openLink: (url: string) => invoke<void>('open_link', { url }),
};
