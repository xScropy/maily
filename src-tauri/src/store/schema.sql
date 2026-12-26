CREATE TABLE settings (key TEXT PRIMARY KEY, value BLOB NOT NULL);

CREATE TABLE accounts (
  id TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  email TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL,
  signature TEXT NOT NULL DEFAULT '',
  token BLOB,
  cursor TEXT,
  status TEXT NOT NULL DEFAULT 'ok',
  status_detail TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL
);

CREATE TABLE messages (
  n INTEGER PRIMARY KEY,
  id TEXT NOT NULL UNIQUE,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  remote_id TEXT NOT NULL,
  thread_id TEXT NOT NULL,
  folder TEXT NOT NULL,
  from_name TEXT NOT NULL,
  from_email TEXT NOT NULL,
  to_json TEXT NOT NULL,
  cc_json TEXT NOT NULL,
  subject TEXT NOT NULL,
  snippet TEXT NOT NULL,
  date INTEGER NOT NULL,
  sort_date INTEGER NOT NULL,
  unread INTEGER NOT NULL,
  starred INTEGER NOT NULL,
  has_attachments INTEGER NOT NULL,
  attachments_json TEXT NOT NULL,
  signals_json TEXT NOT NULL,
  message_id TEXT NOT NULL,
  refs TEXT NOT NULL,
  grp TEXT NOT NULL DEFAULT 'normal',
  grp_by_user INTEGER NOT NULL DEFAULT 0,
  reason TEXT NOT NULL DEFAULT '',
  summary TEXT NOT NULL DEFAULT '',
  facts_json TEXT NOT NULL DEFAULT '[]',
  snooze_until INTEGER,
  opened INTEGER NOT NULL DEFAULT 0,
  gen INTEGER NOT NULL DEFAULT 0
);
-- Holds everything the list needs to group and order conversations, already in grouping order.
CREATE INDEX messages_list ON messages(folder, account_id, thread_id, sort_date DESC, n DESC, grp, unread, starred, has_attachments, snooze_until);
CREATE INDEX messages_thread ON messages(account_id, thread_id, sort_date DESC);
CREATE INDEX messages_sender ON messages(from_email);
CREATE INDEX messages_snooze ON messages(snooze_until) WHERE snooze_until IS NOT NULL;

CREATE TABLE bodies (
  n INTEGER PRIMARY KEY REFERENCES messages(n) ON DELETE CASCADE,
  html TEXT NOT NULL,
  text TEXT NOT NULL,
  fresh TEXT NOT NULL
);

CREATE VIRTUAL TABLE search USING fts5(
  subject, sender, body,
  content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER messages_gone AFTER DELETE ON messages BEGIN
  DELETE FROM search WHERE rowid = old.n;
END;

CREATE TABLE senders (
  email TEXT PRIMARY KEY,
  written INTEGER NOT NULL DEFAULT 0,
  preferred TEXT
);

CREATE TABLE actions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  message TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  remote_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  not_before INTEGER NOT NULL,
  tries INTEGER NOT NULL DEFAULT 0,
  sending INTEGER NOT NULL DEFAULT 0,
  before_json TEXT NOT NULL
);
CREATE INDEX actions_message ON actions(message);

CREATE TABLE drafts (
  id TEXT PRIMARY KEY,
  json TEXT NOT NULL,
  updated INTEGER NOT NULL
);

CREATE TABLE outbox (
  id TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  json TEXT NOT NULL,
  send_at INTEGER NOT NULL,
  tries INTEGER NOT NULL DEFAULT 0,
  sending INTEGER NOT NULL DEFAULT 0
);
