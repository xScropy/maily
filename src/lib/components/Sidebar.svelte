<script lang="ts">
  import Sun from '@lucide/svelte/icons/sunrise';
  import Inbox from '@lucide/svelte/icons/inbox';
  import Star from '@lucide/svelte/icons/star';
  import Clock from '@lucide/svelte/icons/clock';
  import Send from '@lucide/svelte/icons/send';
  import FilePen from '@lucide/svelte/icons/file-pen';
  import Archive from '@lucide/svelte/icons/archive';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Sparkles from '@lucide/svelte/icons/wind';
  import Video from '@lucide/svelte/icons/video';
  import Settings from '@lucide/svelte/icons/settings';
  import Pen from '@lucide/svelte/icons/pen-line';
  import { app, type View } from '../state.svelte';

  const items = $derived<{ view: View; label: string; icon: typeof Inbox; n?: number }[]>([
    { view: 'brief', label: 'Today', icon: Sun },
    { view: 'inbox', label: 'Inbox', icon: Inbox, n: app.account ? app.counts.perAccount[app.account] : app.counts.inboxUnread },
    { view: 'suggested', label: 'Clear out', icon: Sparkles, n: app.counts.suggested },
    { view: 'meetings', label: 'Meetings', icon: Video },
  ]);
  const more = $derived<typeof items>([
    { view: 'starred', label: 'Starred', icon: Star },
    { view: 'snoozed', label: 'Snoozed', icon: Clock, n: app.counts.snoozed },
    { view: 'drafts', label: 'Drafts', icon: FilePen, n: app.counts.drafts },
    { view: 'sent', label: 'Sent', icon: Send },
    { view: 'archive', label: 'Archive', icon: Archive },
    { view: 'trash', label: 'Trash', icon: Trash },
  ]);
</script>

{#snippet row(i: (typeof items)[number])}
  <button class={['row', { at: app.view === i.view }]} aria-current={app.view === i.view ? 'page' : undefined} title={i.label} onclick={() => app.go(i.view)}>
    <i.icon size={17} strokeWidth={1.8} /><span class="label">{i.label}</span>
    {#if i.n}<span class="n">{i.n > 999 ? '999+' : i.n}</span>{/if}
  </button>
{/snippet}

<nav class="glass" aria-label="Mailboxes">
  <button class="btn main write" title="New email" onclick={() => app.compose()}><Pen size={16} /><span class="label">New email</span></button>
  <div class="scroll body">
    {#each items as i (i.view)}{@render row(i)}{/each}
    <div class="gap"></div>
    {#each more as i (i.view)}{@render row(i)}{/each}
    {#if app.accounts.length > 1}
      <div class="gap"></div>
      <button class={['row', { at: app.account === null }]} aria-pressed={app.account === null} title="All accounts" onclick={() => (app.account = null)}>
        <span class="dots">{#each app.accounts.slice(0, 3) as a (a.id)}<i style:background={a.color}></i>{/each}</span><span class="label">All accounts</span>
      </button>
      {#each app.accounts as a (a.id)}
        <button class={['row', { at: app.account === a.id }]} aria-pressed={app.account === a.id} title={a.email} onclick={() => { app.account = a.id; app.open = null; }}>
          <span class="dots"><i style:background={a.color}></i></span><span class="label clip">{a.email}</span>
          {#if a.status === 'reauth' || a.status === 'error'}<span class="warn" title={a.statusDetail}>!</span>
          {:else if app.counts.perAccount[a.id]}<span class="n">{app.counts.perAccount[a.id]}</span>{/if}
        </button>
      {/each}
    {/if}
  </div>
  {@render row({ view: 'settings', label: 'Settings', icon: Settings })}
</nav>

<style>
  nav { display: flex; flex-direction: column; padding: 12px; background: var(--glass-side); }
  .write { width: 100%; height: 40px; margin-bottom: 12px; }
  .body { flex: 1; margin-inline: -4px; padding-inline: 4px; scrollbar-gutter: auto; }
  .row { display: flex; align-items: center; gap: 11px; width: 100%; height: 34px; padding: 0 11px; border-radius: var(--radius-s); color: var(--ink); }
  .row:hover { background: var(--hover); }
  .row.at { background: var(--picked); font-weight: 500; }
  .label { flex: 1; min-width: 0; white-space: nowrap; }
  .n { font-size: 12.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .gap { height: 14px; }
  .dots { display: flex; width: 17px; justify-content: center; }
  .dots i { width: 9px; height: 9px; border-radius: 50%; flex: none; }
  .dots i + i { margin-inline-start: -3px; }
  .warn { display: grid; place-items: center; width: 17px; height: 17px; border-radius: 50%; background: var(--bad); color: var(--solid); font-size: 11px; font-weight: 700; }
  @media (max-width: 900px) {
    nav { padding: 10px 8px; }
    .label, .n { display: none; }
    .row { justify-content: center; padding: 0; height: 38px; }
    .write { padding: 0; }
  }
</style>
