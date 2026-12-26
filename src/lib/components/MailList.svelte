<script lang="ts">
  import { tick, untrack } from 'svelte';
  import Paperclip from '@lucide/svelte/icons/paperclip';
  import Star from '@lucide/svelte/icons/star';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Archive from '@lucide/svelte/icons/archive';
  import MailOpen from '@lucide/svelte/icons/mail-open';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import { api, type Group, type ListQuery, type Thread } from '../api';
  import { nameOf, shortDate } from '../format';
  import { app } from '../state.svelte';
  import Avatar from './Avatar.svelte';
  import SnoozeMenu from './SnoozeMenu.svelte';

  const ROW = 82;
  const CHUNK = 100;

  let total = $state(0);
  let loaded = $state(false);
  let rows = $state.raw<Record<number, Thread>>({});
  let picked = $state<Record<string, true>>({});
  let top = $state(0);
  let height = $state(600);
  let scroller: HTMLElement;
  let asking = $state(false);
  let pending = new Set<number>();
  let run = 0;

  const titles: Record<string, string> = { inbox: 'Inbox', suggested: 'Clear out', starred: 'Starred', snoozed: 'Snoozed', sent: 'Sent', archive: 'Archive', trash: 'Trash', search: 'Search' };
  const tabs: [Group | null, string][] = [[null, 'All'], ['important', 'Important'], ['normal', 'Normal'], ['low', 'Low']];
  const first = $derived(Math.max(0, Math.floor(top / ROW) - 4));
  const last = $derived(Math.min(total, Math.ceil((top + height) / ROW) + 4));
  const visible = $derived(Array.from({ length: Math.max(0, last - first) }, (_, i) => first + i));
  const pickedIds = $derived(Object.keys(picked));
  const base = $derived<Omit<ListQuery, 'offset' | 'limit'>>({ view: app.view === 'search' ? 'all' : app.view, account: app.account, group: app.view === 'inbox' ? app.group : null, search: app.view === 'search' ? app.search : '' });
  const key = $derived(JSON.stringify(base));

  async function load(chunk: number, mine: number) {
    if (pending.has(chunk)) return;
    pending.add(chunk);
    try {
      const p = await api.list({ ...base, offset: chunk * CHUNK, limit: CHUNK });
      if (mine !== run) return;
      total = p.total;
      const next = { ...rows };
      for (let i = 0; i < CHUNK; i++) {
        const t = p.items[i];
        if (t) next[chunk * CHUNK + i] = t; else delete next[chunk * CHUNK + i];
      }
      rows = next;
      loaded = true;
    } catch (e) { if (mine === run) app.fail(e); } finally { if (mine === run) pending.delete(chunk); }
  }

  // A different list starts at the top.
  $effect(() => {
    void key;
    untrack(() => { rows = {}; total = 0; loaded = false; picked = {}; top = 0; if (scroller) scroller.scrollTop = 0; restart(); });
  });
  // Changed mail reloads what is on screen without moving it.
  $effect(() => {
    if (app.version_) untrack(restart);
  });
  $effect(() => {
    const need = new Set(visible.filter((i) => !rows[i]).map((i) => Math.floor(i / CHUNK)));
    untrack(() => need.forEach((c) => void load(c, run)));
  });

  function restart() {
    run++;
    pending = new Set();
    const from = Math.floor(first / CHUNK), to = Math.floor(Math.max(first, last - 1) / CHUNK);
    const keep: Record<number, Thread> = {};
    for (const [i, t] of Object.entries(rows)) if (+i >= from * CHUNK && +i < (to + 1) * CHUNK) keep[+i] = t;
    rows = keep;
    for (let c = from; c <= to; c++) void load(c, run);
  }

  async function open(i: number) {
    const t = rows[i];
    if (!t) return;
    app.open = t.id;
    if (t.unread) await app.act([t.id], 'read');
  }

  function toggle(id: string) {
    if (picked[id]) delete picked[id]; else picked[id] = true;
  }

  async function onPicked(action: 'trash' | 'archive' | 'read') {
    const ids = pickedIds;
    if (app.open && ids.includes(app.open) && action !== 'read') app.open = null;
    picked = {};
    await app.act(ids, action);
  }

  /** Every id in this list, not only the loaded ones. */
  async function everyId() {
    const ids: string[] = [];
    for (let offset = 0; ; offset += 500) {
      const p = await api.list({ ...base, offset, limit: 500 });
      ids.push(...p.items.map((t) => t.id));
      if (ids.length >= p.total || !p.items.length) return ids;
    }
  }

  async function clearOut() {
    try { const ids = await everyId(); app.open = null; await app.act(ids, 'trash'); } catch (e) { app.fail(e); }
  }

  async function askServers() {
    asking = true;
    try {
      const n = await api.searchServers(app.search, app.account);
      await app.refresh();
      app.toast(n ? `Found ${n} older ${n === 1 ? 'email' : 'emails'}` : 'No older mail matches');
    } catch (e) { app.fail(e); } finally { asking = false; }
  }

  function indexOf(id: string | null) {
    const hit = Object.entries(rows).find(([, t]) => t.id === id);
    return hit ? +hit[0] : -1;
  }

  /** Moves the open email up or down the list. */
  export async function move(by: number) {
    const at = indexOf(app.open);
    const i = Math.min(total - 1, Math.max(0, at < 0 ? 0 : at + by));
    if (i * ROW < scroller.scrollTop) scroller.scrollTop = i * ROW;
    if ((i + 1) * ROW > scroller.scrollTop + height) scroller.scrollTop = (i + 1) * ROW - height;
    await tick();
    await open(i);
  }

  /** The email to show once the open one leaves the list. */
  export function neighbour(): string | null {
    const at = indexOf(app.open);
    return at < 0 ? null : (rows[at + 1] ?? rows[at - 1])?.id ?? null;
  }
</script>

<section class="glass list" aria-label={titles[app.view]}>
  {#if pickedIds.length}
    <header class="bar">
      <button class="icon" aria-label="Clear selection" title="Clear selection" onclick={() => (picked = {})}><X size={17} /></button>
      <strong style="flex:1">{pickedIds.length} selected</strong>
      {#if app.view !== 'archive'}<button class="icon" aria-label="Archive" title="Archive" onclick={() => onPicked('archive')}><Archive size={17} /></button>{/if}
      <button class="icon" aria-label="Mark as read" title="Mark as read" onclick={() => onPicked('read')}><MailOpen size={17} /></button>
      {#if app.view === 'inbox'}<SnoozeMenu ids={pickedIds} done={() => (picked = {})} />{/if}
      {#if app.view !== 'trash'}<button class="icon" aria-label="Move to trash" title="Move to trash" onclick={() => onPicked('trash')}><Trash size={17} /></button>{/if}
    </header>
  {:else}
    <header>
      <h2>{titles[app.view]}</h2>
      {#if loaded}<span class="muted count">{total.toLocaleString()}</span>{/if}
    </header>
  {/if}
  {#if app.view === 'inbox'}
    <div class="tabs" role="tablist">
      {#each tabs as [g, label] (label)}
        <button class={{ at: app.group === g }} role="tab" aria-selected={app.group === g} onclick={() => { app.group = g; app.open = null; }}>{label}</button>
      {/each}
    </div>
  {:else if app.view === 'suggested' && total > 0}
    <div class="offer">
      <p>Maily thinks you won't miss these. Nothing is moved until you say so.</p>
      <button class="btn small main" onclick={clearOut}><Trash size={14} />Move all {total} to trash</button>
    </div>
  {:else if app.view === 'search'}
    <div class="offer">
      <button class="btn small" disabled={asking} onclick={askServers}>{asking ? 'Searching' : 'Search older mail online'}</button>
    </div>
  {/if}

  <div class="scroll body" bind:this={scroller} bind:clientHeight={height} onscroll={() => (top = scroller.scrollTop)}>
    {#if loaded && total === 0}
      <p class="none muted">
        {app.view === 'search' ? 'No mail matches that search.' : app.view === 'suggested' ? 'Nothing to clear out.' : app.view === 'inbox' ? 'No mail in this pile.' : 'Nothing here yet.'}
      </p>
    {/if}
    <div style:height="{total * ROW}px" class="track">
      {#each visible as i (i)}
        {const t = $derived(rows[i])}
        {#if t}
          {const who = $derived(app.view === 'sent' && t.to[0] ? t.to[0] : t.from)}
          <div class={['row', { at: app.open === t.id, unread: t.unread }]} style:top="{i * ROW}px">
            <button class={['face', { on: picked[t.id] }]} role="checkbox" aria-checked={!!picked[t.id]} aria-label="Select email from {nameOf(who)}" onclick={() => toggle(t.id)}>
              <Avatar name={nameOf(who)} seed={who.email} />
              <span class="tick"><Check size={17} /></span>
            </button>
            <button class="read" onclick={() => open(i)}>
              <span class="line">
                <span class="who clip" dir="auto">{app.view === 'sent' ? `To ${nameOf(who)}` : nameOf(who)}</span>
                {#if t.count > 1}<span class="muted n">{t.count}</span>{/if}
                <span class="push"></span>
                {#if t.starred}<Star size={13} class="star" />{/if}
                {#if t.hasAttachments}<Paperclip size={13} class="muted" />{/if}
                {#if app.accounts.length > 1 && !app.account}<i class="dot" style:background={app.accountOf(t.accountId)?.color} title={app.accountOf(t.accountId)?.email}></i>{/if}
                <time class="muted">{shortDate(t.snoozeUntil ?? t.date)}</time>
              </span>
              <span class="subject clip" dir="auto">{#if t.group === 'important' && app.view === 'inbox' && !app.group}<span class="mark" title={t.reason}>Important</span>{/if}{t.subject || 'No subject'}</span>
              <span class="sum clip muted" dir="auto">{app.view === 'suggested' ? t.reason : t.summary || t.snippet}</span>
            </button>
          </div>
        {/if}
      {/each}
    </div>
  </div>
</section>

<style>
  .list { display: flex; flex-direction: column; overflow: hidden; }
  header { display: flex; align-items: center; gap: 10px; height: 56px; padding: 0 14px 0 20px; flex: none; }
  header.bar { gap: 2px; padding-inline-start: 10px; }
  .count { font-variant-numeric: tabular-nums; }
  .tabs { display: flex; gap: 4px; padding: 0 14px 10px; flex: none; }
  .tabs button { padding: 5px 12px; border-radius: 99px; color: var(--ink-2); font-size: 13px; }
  .tabs button:hover { background: var(--hover); }
  .tabs button.at { background: var(--picked); color: var(--ink); font-weight: 500; }
  .offer { padding: 0 20px 14px; display: grid; gap: 10px; justify-items: start; flex: none; color: var(--ink-2); }
  .body { flex: 1; position: relative; border-top: 1px solid var(--line); }
  .track { position: relative; }
  .none { padding: 40px 24px; text-align: center; }
  .row { position: absolute; inset-inline: 6px 0; height: 80px; margin-top: 2px; display: flex; align-items: center; gap: 12px; padding-inline-start: 10px; border-radius: var(--radius-m); }
  .row:hover { background: var(--hover); }
  .row.at { background: var(--picked); }
  .face { position: relative; border-radius: 12px; }
  .tick { position: absolute; inset: 0; display: grid; place-items: center; border-radius: 12px; background: var(--solid); box-shadow: inset 0 0 0 2px var(--accent); color: transparent; opacity: 0; }
  .face:hover .tick, .face:focus-visible .tick { opacity: 1; }
  .face.on .tick { opacity: 1; background: var(--accent); color: var(--accent-ink); }
  .read { flex: 1; min-width: 0; height: 100%; display: flex; flex-direction: column; justify-content: center; gap: 1px; padding-inline-end: 10px; border-radius: var(--radius-s); }
  .read:focus-visible { outline-offset: -2px; }
  .line { display: flex; align-items: center; gap: 7px; min-width: 0; }
  .push { flex: 1; }
  .n { font-size: 12px; }
  time { font-size: 12.5px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .unread .who { font-weight: 650; }
  .unread .subject { font-weight: 500; }
  .unread time { color: var(--accent); font-weight: 500; }
  /* Mixed languages share one edge so the list stays easy to scan. */
  .who, .subject, .sum { text-align: left; }
  .sum { font-size: 13px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .mark { background: var(--lamp-soft); color: var(--lamp); font-size: 11.5px; font-weight: 600; padding: 1px 7px; border-radius: 6px; margin-inline-end: 7px; }
  .line :global(.star) { color: var(--lamp); fill: currentColor; flex: none; }
  .line :global(svg) { flex: none; }
</style>
