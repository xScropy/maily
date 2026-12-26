<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { app } from '../state.svelte';

  const win = getCurrentWindow();
  let typed = $state('');
  let timer: ReturnType<typeof setTimeout>;

  $effect(() => {
    if (app.view !== 'search') typed = '';
  });

  function change() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const q = typed.trim();
      if (q) {
        if (app.view !== 'search') app.go('search');
        app.search = q;
      } else if (app.view === 'search') app.go('inbox');
    }, 160);
  }
</script>

<header data-tauri-drag-region class={{ mac: app.platform === 'macos' }}>
  <span class="name" data-tauri-drag-region>Maily</span>
  <label class="search">
    <Search size={15} />
    <input id="search" placeholder="Search mail" aria-label="Search mail" bind:value={typed} oninput={change}
      onkeydown={(e) => { if (e.key === 'Escape') { typed = ''; change(); e.currentTarget.blur(); } }} spellcheck="false" dir="auto" />
    {#if typed}<button class="clear" aria-label="Clear search" onclick={() => { typed = ''; change(); }}><X size={14} /></button>{/if}
  </label>
  {#if app.platform !== 'macos'}
  <div class="win">
    <button aria-label="Minimize" onclick={() => win.minimize()}><svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg></button>
    <button aria-label="Maximize" onclick={() => win.toggleMaximize()}><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9" rx="1.5" /></svg></button>
    <button class="close" aria-label="Close" onclick={() => win.close()}><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg></button>
  </div>
  {/if}
</header>

<style>
  header { display: grid; grid-template-columns: 1fr minmax(200px, 420px) 1fr; align-items: center; gap: 14px; height: 46px; padding-inline-start: 24px; color: var(--title-ink); }
  /* Room for the system's own window buttons. */
  .mac { padding-inline-start: 84px; }
  .name { font-weight: 600; font-size: 15px; letter-spacing: -0.01em; }
  .search { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 12px; border-radius: 99px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); color: var(--ink-2); }
  .search:focus-within { box-shadow: inset 0 0 0 2px var(--accent); }
  input { flex: 1; min-width: 0; border: 0; outline: 0; background: none; color: var(--ink); user-select: text; cursor: text; }
  .clear { display: grid; place-items: center; padding: 3px; border-radius: 6px; }
  .win { display: flex; justify-self: end; align-self: start; }
  .win button { width: 46px; height: 34px; display: grid; place-items: center; }
  .win button:hover { background: rgba(255, 255, 255, 0.28); }
  .win .close:hover { background: #c42b1c; color: #fff; }
  @media (max-width: 700px) { header { grid-template-columns: auto minmax(120px, 1fr) auto; } }
  svg { width: 10px; height: 10px; fill: none; stroke: currentColor; }
</style>
