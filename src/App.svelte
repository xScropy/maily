<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { tintOf } from './lib/glass';
  import { api } from './lib/api';
  import { app } from './lib/state.svelte';
  import Scene from './lib/components/Scene.svelte';
  import TitleBar from './lib/components/TitleBar.svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import Brief from './lib/components/Brief.svelte';
  import MailList from './lib/components/MailList.svelte';
  import Reader from './lib/components/Reader.svelte';
  import Composer from './lib/components/Composer.svelte';
  import Drafts from './lib/components/Drafts.svelte';
  import Meetings from './lib/components/Meetings.svelte';
  import Settings from './lib/components/Settings.svelte';
  import Welcome from './lib/components/Welcome.svelte';
  import Toasts from './lib/components/Toasts.svelte';

  let list = $state<MailList>();
  let reader = $state<Reader>();
  const night = matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(night.matches);
  night.addEventListener('change', (e) => (systemDark = e.matches));
  const dark = $derived(app.settings.theme === 'auto' ? systemDark : app.settings.theme === 'dark');
  const tint = $derived(tintOf(app.settings.tint));
  $effect(() => {
    const root = document.documentElement;
    root.dataset.theme = dark ? 'dark' : 'light';
    root.dataset.glass = app.settings.glass;
    root.style.setProperty('--h', String(tint.hue));
    root.style.setProperty('--c', String(tint.strength));
    root.style.setProperty('--see', String(app.settings.clarity / 100));
  });
  // Windows tints its own frosting to match. "auto" hands the choice back to Windows.
  $effect(() => {
    const t = app.settings.theme;
    if (app.ready) void getCurrentWindow().setTheme(t === 'auto' ? null : t);
  });

  $effect(() => {
    const glass = app.settings.glass;
    if (app.ready) void api.setGlass(glass).catch(() => {});
  });

  const lists = ['inbox', 'suggested', 'starred', 'snoozed', 'sent', 'archive', 'trash', 'search'];
  const isList = $derived(lists.includes(app.view));

  $effect(() => {
    app.reload().then(() => app.refresh()).catch((e) => app.fail(e));
    // A first sync reports many times a second; the screen needs to follow only now and then.
    let due: ReturnType<typeof setTimeout> | undefined;
    const soon = () => { due ??= setTimeout(() => { due = undefined; void app.refresh().catch((e) => app.fail(e)); }, 400); };
    const off = [
      listen('mail-updated', soon),
      listen('accounts-changed', () => void app.reload()),
      listen('settings-changed', () => void app.reload()),
      listen<string>('notice', (e) => app.fail(e.payload)),
    ];
    return () => { clearTimeout(due); off.forEach((o) => void o.then((f) => f())); };
  });

  function keys(e: KeyboardEvent) {
    const typing = (e.target as HTMLElement | null)?.closest?.('input, textarea, select, [role=dialog]');
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const run = (f: () => unknown) => { e.preventDefault(); void f(); };
    if (k === '/') return run(() => document.getElementById('search')?.focus());
    if (k === 'c') return run(() => app.compose());
    if (!isList) return;
    if (k === 'j' || k === 'ArrowDown') return run(() => list?.move(1));
    if (k === 'k' || k === 'ArrowUp') return run(() => list?.move(-1));
    if (!app.open) return;
    if (k === 'Escape') run(() => (app.open = null));
    else if (k === 'e') run(() => reader?.leave('archive'));
    else if (k === '#' || k === 'Delete') run(() => reader?.leave('trash'));
    else if (k === 's') run(() => reader?.star());
    else if (k === 'u') run(() => reader?.unread());
    else if (k === 'r') run(() => reader?.answer('reply'));
    else if (k === 'a') run(() => reader?.answer('all'));
    else if (k === 'f') run(() => reader?.answer('forward'));
  }
</script>

<svelte:window onkeydown={keys} />
{#if app.settings.glass === 'scene'}<Scene {dark} hue={tint.hue} strength={tint.strength} />{/if}
<div class={['shell', { painted: app.settings.glass === 'scene' }]}>
  <TitleBar />
  {#if app.ready}
    <main class={{ two: isList && app.accounts.length > 0, reading: !!app.open }}>
      <Sidebar />
      {#if app.view === 'settings'}<Settings />
      {:else if !app.accounts.length}<Welcome />
      {:else if app.view === 'brief'}<Brief />
      {:else if app.view === 'meetings'}<Meetings />
      {:else if app.view === 'drafts'}<Drafts />
      {:else}<MailList bind:this={list} /><Reader bind:this={reader} next={() => list?.neighbour() ?? null} />{/if}
    </main>
  {/if}
</div>
{#if app.composing}{#key app.composing}<Composer start={app.composing} />{/key}{/if}
<Toasts />

<style>
  .shell { background: var(--wash); height: 100vh; display: grid; grid-template-rows: auto minmax(0, 1fr); }
  .shell.painted { background: none; }
  main { display: grid; grid-template-columns: 208px minmax(0, 1fr); gap: var(--gap); padding: 2px 12px 12px; min-height: 0; }
  main.two { grid-template-columns: 208px minmax(290px, 380px) minmax(0, 1fr); }
  @media (max-width: 1020px) {
    main, main.two { grid-template-columns: 180px minmax(0, 1fr); }
    main.two > :global(.reader) { display: none; }
    main.two.reading > :global(.list) { display: none; }
    main.two.reading > :global(.reader) { display: flex; }
  }
  @media (max-width: 900px) { main, main.two { grid-template-columns: 58px minmax(0, 1fr); } }
</style>
