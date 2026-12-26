<script lang="ts">
  import Archive from '@lucide/svelte/icons/archive';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Inbox from '@lucide/svelte/icons/inbox';
  import Star from '@lucide/svelte/icons/star';
  import Mail from '@lucide/svelte/icons/mail';
  import Reply from '@lucide/svelte/icons/reply';
  import ReplyAll from '@lucide/svelte/icons/reply-all';
  import Forward from '@lucide/svelte/icons/forward';
  import Back from '@lucide/svelte/icons/arrow-left';
  import Calendar from '@lucide/svelte/icons/calendar';
  import Coins from '@lucide/svelte/icons/banknote';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import Hand from '@lucide/svelte/icons/message-circle-question-mark';
  import Video from '@lucide/svelte/icons/video';
  import File from '@lucide/svelte/icons/paperclip';
  import Shield from '@lucide/svelte/icons/shield-alert';
  import { api, type Action, type Attachment, type Fact, type Message } from '../api';
  import { fullDate, nameOf, shortDate, size } from '../format';
  import { app } from '../state.svelte';
  import Avatar from './Avatar.svelte';
  import MailFrame from './MailFrame.svelte';
  import Pictures from './Pictures.svelte';
  import SnoozeMenu from './SnoozeMenu.svelte';
  import SortMenu from './SortMenu.svelte';

  let { next }: { next: () => string | null } = $props();
  let messages = $state<Message[]>([]);
  let expanded = $state<Record<string, boolean>>({});
  let files = $state<Record<string, Attachment[]>>({});
  let confirmLeave = $state(false);
  let shown = '';

  const icons = { date: Calendar, amount: Coins, code: KeyRound, ask: Hand, meet: Video };
  // The newest message from someone else is what the conversation is about.
  const main = $derived(messages.findLast((m) => m.folder !== 'sent') ?? messages.at(-1));
  const latest = $derived(messages.at(-1));
  const starred = $derived(messages.some((m) => m.starred));

  $effect(() => {
    const id = app.open;
    void app.version_;
    if (!id) { messages = []; shown = ''; return; }
    api.thread(id).then((list) => {
      if (app.open !== id) return;
      if (!list.length) { app.open = null; return; }
      messages = list;
      if (shown !== id) {
        shown = id;
        confirmLeave = false;
        files = {};
        expanded = { [list.at(-1)!.id]: true, ...(main ? { [main.id]: true } : {}) };
      }
      for (const m of list) if (expanded[m.id]) void fileList(m);
    }).catch((e) => app.fail(e));
  });

  async function fileList(m: Message) {
    if (files[m.id]) return;
    files[m.id] = m.attachments;
    // Outlook only names attachments when asked.
    if (!m.attachments.length && app.accountOf(m.accountId)?.provider === 'microsoft') {
      try { files[m.id] = await api.attachments(m.id); } catch { /* shown again the next time it is opened */ }
    }
  }

  export async function leave(action: Action) {
    if (!main) return;
    const id = main.id;
    app.open = next();
    await app.act([id], action);
  }
  export function answer(kind: 'reply' | 'all' | 'forward') {
    if (!latest) return;
    if (kind === 'forward') app.forward(latest); else app.reply(latest, kind === 'all');
  }
  export const star = () => main && app.act([main.id], starred ? 'unstar' : 'star');
  export async function unread() {
    if (!main) return;
    const id = main.id;
    app.open = null;
    await app.act([id], 'unread');
  }

  async function useFact(f: Fact) {
    if (f.kind === 'meet') return api.join(f.text).catch((e) => app.fail(e));
    await navigator.clipboard.writeText(f.text.replace(f.kind === 'code' ? /[\s-]/g : /$^/, ''));
    app.toast(f.kind === 'code' ? 'Code copied' : 'Copied');
  }

  async function save(m: Message, a: Attachment) {
    try { if (await api.saveAttachment(m.id, a.id)) app.toast(`Saved ${a.name}`); } catch (e) { app.fail(e); }
  }

  async function unsubscribe() {
    if (!main) return;
    confirmLeave = false;
    try {
      const how = await api.unsubscribe(main.id);
      app.toast({ done: 'Unsubscribed', mailed: 'Unsubscribe email sent', opened: 'Finish unsubscribing in your browser' }[how]);
    } catch (e) { app.fail(e); }
  }
</script>

<section class="glass reader" aria-label="Email">
  {#if main && latest}
    <header>
      <button class="icon back" aria-label="Back to list" title="Back to list" onclick={() => (app.open = null)}><Back size={18} /></button>
      <button class="icon" aria-label="Reply" title="Reply (R)" onclick={() => answer('reply')}><Reply size={18} /></button>
      <button class="icon" aria-label="Reply all" title="Reply all (A)" onclick={() => answer('all')}><ReplyAll size={18} /></button>
      <button class="icon" aria-label="Forward" title="Forward (F)" onclick={() => answer('forward')}><Forward size={18} /></button>
      <span class="push"></span>
      <button class={['icon', { on: starred }]} aria-label={starred ? 'Remove star' : 'Star'} title="Star (S)" aria-pressed={starred} onclick={star}><Star size={17} fill={starred ? 'currentColor' : 'none'} /></button>
      <button class="icon" aria-label="Mark as unread" title="Mark as unread (U)" onclick={unread}><Mail size={17} /></button>
      {#if main.folder === 'inbox'}<SnoozeMenu ids={[main.id]} done={() => (app.open = next())} />{/if}
      {#if main.folder === 'inbox'}<button class="icon" aria-label="Archive" title="Archive (E)" onclick={() => leave('archive')}><Archive size={17} /></button>{/if}
      {#if main.folder === 'archive' || main.folder === 'trash'}<button class="icon" aria-label="Move to inbox" title="Move to inbox" onclick={() => leave('inbox')}><Inbox size={17} /></button>{/if}
      {#if main.folder !== 'trash' && main.folder !== 'sent'}<button class="icon" aria-label="Move to trash" title="Move to trash (Delete)" onclick={() => leave('trash')}><Trash size={17} /></button>{/if}
    </header>
    <div class="scroll body">
      <h2 class="selectable" dir="auto">{main.subject || 'No subject'}</h2>

      {#if main.authFailed}
        <p class="spoof" role="alert"><Shield size={17} />This may not really be from {main.from.email}. Don't open links or send money because of it without checking another way.</p>
      {/if}

      {#if main.folder !== 'sent'}
        <div class="gist">
          {#if main.summary}<p class="selectable" dir="auto">{main.summary}</p>{/if}
          {#if main.facts.some((f) => f.kind !== 'ask')}
            <div class="facts">
              {#each main.facts.filter((f) => f.kind !== 'ask') as f (f.kind + f.text)}
                {const Icon = $derived(icons[f.kind])}
                <button class={['chip', { hot: f.kind === 'code' || f.kind === 'meet' }]} title={f.kind === 'meet' ? 'Join this meeting' : 'Copy'} onclick={() => useFact(f)}><Icon size={13} /><span class="clip" dir="auto">{f.kind === 'meet' ? 'Join meeting' : f.text}</span></button>
              {/each}
            </div>
          {/if}
          <p class="why muted">{main.reason}. <SortMenu ids={[main.id]} group={main.group} />
            {#if main.canUnsubscribe}
              {#if confirmLeave}<span>Ask {nameOf(main.from)} to stop emailing you? <button class="text" onclick={unsubscribe}>Unsubscribe</button> <button class="text" onclick={() => (confirmLeave = false)}>Cancel</button></span>
              {:else}<button class="text" onclick={() => (confirmLeave = true)}>Unsubscribe</button>{/if}
            {/if}
          </p>
        </div>
      {/if}

      {#each messages as m (m.id)}
        <article>
          <button class="from" aria-expanded={!!expanded[m.id]} onclick={() => { expanded[m.id] = !expanded[m.id]; if (expanded[m.id]) void fileList(m); }}>
            <Avatar name={nameOf(m.from)} seed={m.from.email} size={34} />
            <span class="names">
              <span class="clip"><b dir="auto">{nameOf(m.from)}</b>{#if m.from.name}<span class="muted">&ensp;{m.from.email}</span>{/if}</span>
              <span class="clip muted small" dir="auto">{expanded[m.id] ? `To ${[...m.to, ...m.cc].map(nameOf).join(', ')}` : m.snippet}</span>
            </span>
            <time class="muted small" title={fullDate(m.date)}>{shortDate(m.date)}</time>
          </button>
          {#if expanded[m.id]}
            <MailFrame id={m.id} wary={m.authFailed || m.group === 'suggested'} />
            <Pictures id={m.id} files={files[m.id] ?? []} save={(a) => save(m, a)} />
            {#if files[m.id]?.some((a) => !a.inline)}
              <div class="facts files">
                {#each files[m.id].filter((a) => !a.inline) as a (a.id)}
                  <button class="btn small" title="Save {a.name}" onclick={() => save(m, a)}><File size={14} /><span class="clip">{a.name}</span><span class="muted">{size(a.size)}</span></button>
                {/each}
              </div>
            {/if}
          {/if}
        </article>
      {/each}
      <div class="facts end">
        <button class="btn" onclick={() => answer('reply')}><Reply size={16} />Reply</button>
        <button class="btn" onclick={() => answer('forward')}><Forward size={16} />Forward</button>
      </div>
    </div>
  {:else}
    <p class="empty muted">Pick an email to read it here.</p>
  {/if}
</section>

<style>
  .reader { display: flex; flex-direction: column; overflow: hidden; }
  header { display: flex; align-items: center; gap: 2px; height: 56px; padding: 0 12px; border-bottom: 1px solid var(--line); flex: none; }
  .push { flex: 1; }
  .back { display: none; }
  .body { flex: 1; padding: 22px 12px 26px 24px; }
  .empty { margin: auto; }
  .spoof { display: flex; gap: 10px; align-items: center; margin-top: 12px; padding: 10px 14px; border-radius: var(--radius-m); color: var(--bad); box-shadow: inset 0 0 0 1px currentColor; }
  .spoof :global(svg) { flex: none; }
  .gist { margin: 14px 0 20px; padding: 14px 16px; border-radius: var(--radius-m); background: var(--lamp-soft); display: grid; gap: 10px; }
  .gist > p:first-child { font-size: 15px; }
  .why { font-size: 13px; }
  .text { color: var(--accent); font-weight: 500; padding: 0 3px; border-radius: 5px; }
  .text:hover { background: var(--hover); }
  .facts { display: flex; flex-wrap: wrap; gap: 7px; }
  .chip:hover { background: var(--picked); }
  .chip.hot { background: var(--accent); color: var(--accent-ink); font-weight: 500; }
  article { padding-bottom: 14px; }
  .from { display: flex; align-items: center; gap: 12px; width: 100%; padding: 7px 8px; margin-inline-start: -8px; border-radius: var(--radius-s); }
  .from:hover { background: var(--hover); }
  .names { flex: 1; min-width: 0; display: grid; }
  .small { font-size: 12.5px; }
  .from + :global(*) { margin-top: 6px; }
  .files { margin-top: 10px; }
  .files .btn { max-width: 100%; }
  .end { margin-top: 6px; }
  @media (max-width: 1020px) { .back { display: inline-grid; } }
</style>
