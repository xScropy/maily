// Shared state for the main window.
import { api, type Account, type Action, type Bootstrap, type Counts, type Draft, type Group, type Message, type Settings } from './api';

export type View = 'brief' | 'inbox' | 'suggested' | 'starred' | 'snoozed' | 'sent' | 'archive' | 'trash' | 'drafts' | 'search' | 'meetings' | 'settings';

export interface Toast { id: number; text: string; label?: string; run?: () => void }

const defaults: Settings = { theme: 'auto', closeToTray: true, notifyImportant: true, showPictures: true, meetMode: 'window', glass: 'desktop', tint: 'dusk', clarity: 60 };

class AppState {
  ready = $state(false);
  accounts = $state<Account[]>([]);
  settings = $state<Settings>(defaults);
  googleReady = $state(false);
  microsoftReady = $state(false);
  version = $state('');
  platform = $state<Bootstrap['platform']>('windows');

  view = $state<View>('brief');
  account = $state<string | null>(null);
  group = $state<Group | null>(null);
  search = $state('');
  open = $state<string | null>(null);

  counts = $state<Counts>({ inboxUnread: 0, importantUnread: 0, suggested: 0, snoozed: 0, drafts: 0, perAccount: {} });
  composing = $state<Draft | null>(null);
  toasts = $state<Toast[]>([]);
  /** Goes up whenever stored mail changed, so that views load again. */
  version_ = $state(0);

  #nextToast = 1;

  apply(b: Bootstrap) {
    this.accounts = b.accounts;
    this.settings = b.settings;
    this.googleReady = b.googleReady;
    this.microsoftReady = b.microsoftReady;
    this.version = b.version;
    this.platform = b.platform;
    if (this.account && !b.accounts.some((a) => a.id === this.account)) this.account = null;
    this.ready = true;
  }

  async reload() {
    this.apply(await api.bootstrap());
  }

  async refresh() {
    this.version_++;
    this.counts = await api.counts();
  }

  go(view: View, group: Group | null = null) {
    this.view = view;
    this.group = group;
    this.open = null;
    if (view !== 'search') this.search = '';
  }

  toast(text: string, label?: string, run?: () => void, ms = 7000) {
    const t = { id: this.#nextToast++, text, label, run };
    this.toasts = [...this.toasts.slice(-2), t];
    setTimeout(() => this.dismiss(t.id), ms);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  fail(e: unknown) {
    this.toast(typeof e === 'string' ? e : e instanceof Error ? e.message : 'Something went wrong. Try again.', undefined, undefined, 10000);
  }

  accountOf(id: string) {
    return this.accounts.find((a) => a.id === id);
  }

  async undoable(token: string | null, text: string) {
    await this.refresh();
    if (!token) return;
    this.toast(text, 'Undo', async () => {
      try {
        await api.undo(token);
        await this.refresh();
      } catch (e) {
        this.fail(e);
      }
    });
  }

  async act(ids: string[], action: Action) {
    if (!ids.length) return;
    try {
      const token = await api.act(ids, action);
      const what = ids.length === 1 ? 'Email' : `${ids.length} emails`;
      const said = { trash: 'moved to trash', archive: 'archived', inbox: 'moved to inbox' }[action as string];
      if (said) await this.undoable(token, `${what} ${said}`);
      else await this.refresh();
    } catch (e) {
      this.fail(e);
    }
  }

  async sort(ids: string[], group: Group) {
    const names = { important: 'Important', normal: 'Normal', low: 'Low priority', suggested: 'Suggested trash' };
    try {
      await api.setGroup(ids, group);
      await this.refresh();
      this.toast(`Sorted as ${names[group]}. New mail from this sender will follow.`);
    } catch (e) {
      this.fail(e);
    }
  }

  // ---- writing ----

  blank(over: Partial<Draft> = {}): Draft {
    const from = this.account ?? this.accounts[0]?.id ?? '';
    return { id: '', accountId: from, to: '', cc: '', bcc: '', subject: '', body: '', attachments: [], replyTo: null, quote: '', updated: 0, ...over };
  }

  compose(over: Partial<Draft> = {}) {
    if (!this.accounts.length) return this.go('settings');
    this.composing = this.blank(over);
  }

  reply(m: Message, all: boolean) {
    const me = this.accountOf(m.accountId)?.email.toLowerCase();
    const mine = m.from.email.toLowerCase() === me;
    const write = (p: { name: string; email: string }) => (p.name ? `"${p.name.replace(/["\\]/g, '')}" <${p.email}>` : p.email);
    const to = mine ? m.to : [m.from];
    const seen = new Set([me, ...to.map((p) => p.email.toLowerCase())]);
    const rest = all ? [...(mine ? [] : m.to), ...m.cc].filter((p) => !seen.has(p.email.toLowerCase()) && seen.add(p.email.toLowerCase())) : [];
    this.compose({
      accountId: m.accountId, to: to.map(write).join(', '), cc: rest.map(write).join(', '),
      subject: /^re:/i.test(m.subject) ? m.subject : `Re: ${m.subject}`, replyTo: m.id, quote: 'reply',
    });
  }

  forward(m: Message) {
    this.compose({ accountId: m.accountId, subject: /^fwd?:/i.test(m.subject) ? m.subject : `Fwd: ${m.subject}`, replyTo: m.id, quote: 'forward' });
  }

  async send(draft: Draft) {
    const id = await api.send(draft);
    this.composing = null;
    void this.refresh();
    this.toast('Sending in 10 seconds', 'Undo', async () => {
      try {
        this.composing = await api.cancelSend(id);
        await this.refresh();
      } catch (e) {
        this.fail(e);
      }
    }, 9000);
  }

  async startCall() {
    const google = this.accounts.filter((a) => a.provider === 'google');
    const from = google.find((a) => a.id === this.account) ?? google[0];
    try {
      const link = await api.startMeeting(from?.id ?? null);
      if (link) {
        this.toast('Your call is open', 'Copy link', () => void navigator.clipboard.writeText(link), 15000);
      }
    } catch (e) {
      this.fail(e);
    }
  }
}

export const app = new AppState();
