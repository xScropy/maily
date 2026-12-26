<script lang="ts">
  import { untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Paperclip from '@lucide/svelte/icons/paperclip';
  import Send from '@lucide/svelte/icons/send-horizontal';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Quote from '@lucide/svelte/icons/text-quote';
  import { api, type Draft, type Person } from '../api';
  import { size } from '../format';
  import { app } from '../state.svelte';

  let { start }: { start: Draft } = $props();
  let d = $state<Draft>(untrack(() => ({ ...start, attachments: [...start.attachments] })));
  let copies = $state(untrack(() => !!(start.cc || start.bcc)));
  let error = $state('');
  let busy = $state(false);
  let found = $state<Person[]>([]);
  let field = $state<'to' | 'cc' | 'bcc'>('to');
  let at = $state(0);
  let saved = JSON.stringify(untrack(() => start));
  let saving: Promise<void> = Promise.resolve();
  let closed = false;
  let toInput = $state<HTMLInputElement>();
  let bodyInput: HTMLTextAreaElement;

  const empty = $derived(!d.to.trim() && !d.cc.trim() && !d.bcc.trim() && !d.subject.trim() && !d.body.trim() && !d.attachments.length);

  $effect(() => { if (start.to) { bodyInput.focus(); bodyInput.setSelectionRange(0, 0); } else toInput?.focus(); });
  $effect(() => {
    void JSON.stringify(d);
    const t = setTimeout(() => void save(), 1500);
    return () => clearTimeout(t);
  });

  /** One save at a time, so a new draft is not stored twice. */
  function save() {
    saving = saving.then(async () => {
      const now = JSON.stringify(d);
      if (closed || now === saved || (empty && !d.id)) return;
      try {
        const id = (await api.saveDraft($state.snapshot(d))).id;
        saved = JSON.stringify({ ...JSON.parse(now), id });
        d.id = id;
      } catch (e) { error = String(e); }
    });
    return saving;
  }

  async function close() {
    const wasNew = !start.id;
    await save();
    closed = true;
    app.composing = null;
    if (!empty && wasNew) app.toast('Saved to Drafts');
    void app.refresh();
  }
  async function discard() {
    closed = true;
    await saving;
    const copy = $state.snapshot(d);
    app.composing = null;
    try { if (copy.id) await api.deleteDraft(copy.id); } catch (e) { app.fail(e); }
    await app.refresh();
    if (!empty) app.toast('Draft deleted', 'Undo', () => (app.composing = { ...copy, id: '' }));
  }
  async function send() {
    if (busy) return;
    busy = true;
    error = '';
    try { await save(); closed = true; await app.send($state.snapshot(d)); } catch (e) { closed = false; error = String(e); } finally { busy = false; }
  }
  async function attach() {
    try { const files = await api.pickFiles(); d.attachments = [...d.attachments, ...files]; } catch (e) { error = String(e); }
  }

  const lastPart = (s: string) => s.slice(s.lastIndexOf(',') + 1).trim();
  async function suggest(f: 'to' | 'cc' | 'bcc') {
    field = f;
    at = 0;
    const typed = lastPart(d[f]);
    if (typed.length < 2) return void (found = []);
    const list = await api.contacts(typed).catch(() => []);
    if (lastPart(d[f]) === typed) found = list.filter((p) => !d[f].includes(p.email));
  }
  function choose(p: Person) {
    const before = d[field].slice(0, d[field].lastIndexOf(',') + 1);
    d[field] = `${before}${before ? ' ' : ''}${p.name ? `"${p.name.replace(/["\\]/g, '')}" <${p.email}>` : p.email}, `;
    found = [];
  }
  function keys(e: KeyboardEvent) {
    if (!found.length) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = (at + (e.key === 'ArrowDown' ? 1 : -1) + found.length) % found.length; }
    else if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); choose(found[at]); }
    else if (e.key === 'Escape') { e.stopPropagation(); found = []; }
  }
  function windowKeys(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void send(); }
    if (e.key === 'Escape') void close();
  }
</script>

{#snippet people(f: 'to' | 'cc' | 'bcc', label: string)}
  <div class="line">
    <label for="c-{f}">{label}</label>
    {#if f === 'to'}<input id="c-to" bind:this={toInput} bind:value={d.to} oninput={() => suggest('to')} onkeydown={keys} onblur={() => setTimeout(() => (found = []), 150)} autocomplete="off" spellcheck="false" />
    {:else}<input id="c-{f}" bind:value={d[f]} oninput={() => suggest(f)} onkeydown={keys} onblur={() => setTimeout(() => (found = []), 150)} autocomplete="off" spellcheck="false" />{/if}
    {#if f === 'to' && !copies}<button class="link" onclick={() => (copies = true)}>Cc, Bcc</button>{/if}
    {#if found.length && field === f}
      <div class="menu">
        {#each found as p, i (p.email)}<button class={{ at: i === at }} onpointerdown={(e) => { e.preventDefault(); choose(p); }}><span class="clip"><span dir="auto">{p.name || p.email}</span>{#if p.name}<span class="muted">&ensp;{p.email}</span>{/if}</span></button>{/each}
      </div>
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="glass float sheet" role="dialog" tabindex="-1" aria-label="Write an email" onkeydown={windowKeys}>
  <header><h2>{d.quote === 'reply' ? 'Reply' : d.quote === 'forward' ? 'Forward' : 'New email'}</h2><button class="icon" aria-label="Save and close" title="Save and close (Esc)" onclick={close}><X size={18} /></button></header>
  {#if app.accounts.length > 1}
    <div class="line"><label for="c-from">From</label><select id="c-from" bind:value={d.accountId}>{#each app.accounts as a (a.id)}<option value={a.id}>{a.email}</option>{/each}</select></div>
  {/if}
  {@render people('to', 'To')}
  {#if copies}{@render people('cc', 'Cc')}{@render people('bcc', 'Bcc')}{/if}
  <div class="line"><label for="c-subject">Subject</label><input id="c-subject" bind:value={d.subject} dir="auto" /></div>
  <textarea class="scroll" bind:this={bodyInput} bind:value={d.body} aria-label="Message" placeholder="Write your message" dir="auto"></textarea>
  {#if d.quote || d.attachments.length}
    <div class="parts">
      {#if d.quote}<span class="chip"><Quote size={13} />{d.quote === 'forward' ? 'Forwarded email and its files included' : 'Original email included'}<button aria-label="Leave out the original email" onclick={() => (d.quote = '')}><X size={13} /></button></span>{/if}
      {#each d.attachments as f, i (f.path + i)}<span class="chip"><Paperclip size={13} /><span class="clip">{f.name}</span><span class="muted">{size(f.size)}</span><button aria-label="Remove {f.name}" onclick={() => (d.attachments = d.attachments.filter((_, j) => j !== i))}><X size={13} /></button></span>{/each}
    </div>
  {/if}
  {#if error}<p class="error selectable" role="alert">{error}</p>{/if}
  <footer>
    <button class="btn main" disabled={busy} title="Send (Ctrl+Enter)" onclick={send}><Send size={16} />Send</button>
    <button class="icon" aria-label="Attach files" title="Attach files" onclick={attach}><Paperclip size={18} /></button>
    <span style="flex:1"></span>
    <button class="icon" aria-label="Delete draft" title="Delete draft" onclick={discard}><Trash size={17} /></button>
  </footer>
</div>

<style>
  .sheet { position: fixed; z-index: 20; inset-inline-end: 22px; bottom: 22px; width: min(600px, calc(100vw - 44px)); height: min(620px, calc(100vh - 90px)); display: flex; flex-direction: column; background: color-mix(in srgb, var(--solid) 90%, transparent); animation: up 0.28s var(--ease); }
  @keyframes up { from { transform: translateY(24px); opacity: 0; } }
  header { display: flex; align-items: center; justify-content: space-between; height: 54px; padding: 0 12px 0 22px; flex: none; }
  .line { position: relative; display: flex; align-items: center; gap: 8px; margin: 0 22px; min-height: 40px; border-bottom: 1px solid var(--line); flex: none; }
  .line:focus-within { border-color: var(--accent); }
  label { color: var(--ink-2); width: 56px; flex: none; }
  .line input, .line select { flex: 1; min-width: 0; border: 0; outline: 0; background: none; height: 38px; }
  .line input { user-select: text; cursor: text; }
  option { background: var(--solid); color: var(--ink); }
  .link { color: var(--accent); font-weight: 500; font-size: 13px; }
  .menu { top: 100%; inset-inline: 60px 0; }
  textarea { flex: 1; border: 0; outline: 0; resize: none; background: none; padding: 16px 22px; line-height: 1.6; font-size: 15px; user-select: text; cursor: text; }
  .parts { display: flex; flex-wrap: wrap; gap: 6px; padding: 8px 22px 0; max-height: 110px; overflow: auto; flex: none; }
  .chip button { display: grid; padding: 2px; border-radius: 5px; }
  .chip button:hover { background: var(--picked); }
  .error { margin: 10px 22px 0; color: var(--bad); }
  footer { display: flex; align-items: center; gap: 8px; padding: 14px 16px 16px 22px; flex: none; }
</style>
