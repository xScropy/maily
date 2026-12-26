<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import { api, type Provider, type Settings } from '../api';
  import { app } from '../state.svelte';

  let adding = $state<Provider | null>(null);
  let removing = $state<string | null>(null);
  let signing = $state<string | null>(null);
  let signature = $state('');
  let editing = $state<'google' | 'microsoft' | null>(null);
  let id = $state('');
  let secret = $state('');
  let error = $state('');

  async function add(p: Provider) {
    if (p === 'google' && !app.googleReady) return edit('google');
    if (p === 'microsoft' && !app.microsoftReady) return edit('microsoft');
    adding = p;
    try {
      const a = await api.addAccount(p);
      await app.reload();
      await app.refresh();
      app.toast(`${a.email} is connected`);
    } catch (e) { app.fail(e); } finally { adding = null; }
  }
  function edit(p: 'google' | 'microsoft') { editing = p; id = ''; secret = ''; error = ''; }
  async function saveId() {
    if (!editing) return;
    try {
      await api.saveAppId(editing, id, secret);
      const p = editing;
      editing = null; id = ''; secret = '';
      await app.reload();
      await add(p);
    } catch (e) { error = String(e); }
  }
  async function remove(a: string) {
    removing = null;
    try { await api.removeAccount(a); await app.reload(); await app.refresh(); } catch (e) { app.fail(e); }
  }
  async function saveSignature(a: string) {
    try { await api.setSignature(a, signature); signing = null; await app.reload(); } catch (e) { app.fail(e); }
  }
  async function set<K extends keyof Settings>(key: K, value: Settings[K]) {
    app.settings = { ...app.settings, [key]: value };
    try { await api.saveSettings($state.snapshot(app.settings)); } catch (e) { app.fail(e); }
  }
  const switches: [keyof Settings, string, string][] = [
    ['notifyImportant', 'Notify me about important mail', 'Other mail arrives quietly.'],
    ['closeToTray', 'Keep checking after I close the window', 'Maily stays next to the clock and uses very little memory.'],
    ['loadImages', 'Always show pictures from the internet', 'Senders can then tell when you open their mail.'],
  ];
</script>

<section class="glass scroll page" aria-label="Settings">
  <h2>Settings</h2>

  <h3>Accounts</h3>
  {#each app.accounts as a (a.id)}
    <div class="item">
      <i style:background={a.color}></i>
      <div class="text"><span class="clip">{a.email}</span>
        <span class={['muted small', { bad: a.status === 'reauth' || a.status === 'error' }]}>{a.statusDetail || { google: 'Gmail', microsoft: 'Outlook', demo: 'Made-up mail for trying things out' }[a.provider]}</span></div>
      {#if a.status === 'reauth'}<button class="btn small main" onclick={() => add(a.provider)}>Sign in again</button>{/if}
      <button class="btn small" onclick={() => { signing = signing === a.id ? null : a.id; signature = a.signature; }}>Signature</button>
      {#if removing === a.id}<button class="btn small" onclick={() => (removing = null)}>Keep</button><button class="btn small danger" onclick={() => remove(a.id)}>Remove from Maily</button>
      {:else}<button class="btn small" onclick={() => (removing = a.id)}>Remove</button>{/if}
    </div>
    {#if signing === a.id}
      <div class="box"><textarea class="area" rows="3" aria-label="Signature for {a.email}" bind:value={signature} dir="auto"></textarea><button class="btn small main" onclick={() => saveSignature(a.id)}>Save signature</button></div>
    {/if}
  {/each}
  <div class="acts">
    <button class="btn" disabled={!!adding} onclick={() => add('google')}><Plus size={16} />{adding === 'google' ? 'Finish in your browser' : 'Add Gmail'}</button>
    <button class="btn" disabled={!!adding} onclick={() => add('microsoft')}><Plus size={16} />{adding === 'microsoft' ? 'Finish in your browser' : 'Add Outlook'}</button>
    {#if !app.accounts.length}<button class="btn" onclick={() => add('demo')}>Try with made-up mail</button>{/if}
  </div>

  {#if editing}
    <form class="box" onsubmit={(e) => { e.preventDefault(); void saveId(); }}>
      <p>{editing === 'google' ? 'Before the first Gmail account, Maily needs your own Google app ID. The setup guide in docs/SETUP.md walks you through it.' : 'Before the first Outlook account, Maily needs your own Microsoft app ID. The setup guide in docs/SETUP.md walks you through it.'}</p>
      <!-- svelte-ignore a11y_autofocus -->
      <label>{editing === 'google' ? 'Client ID' : 'Application (client) ID'}<input class="field" bind:value={id} autofocus autocomplete="off" spellcheck="false" /></label>
      {#if editing === 'google'}<label>Client secret<input class="field" type="password" bind:value={secret} autocomplete="off" /></label>{/if}
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      <div class="acts"><button class="btn main" type="submit">Save and sign in</button><button class="btn" type="button" onclick={() => (editing = null)}>Cancel</button></div>
      <p class="muted small">Stored encrypted on this computer.</p>
    </form>
  {:else}
    <p class="ids small muted">App IDs:
      <button class="link" onclick={() => edit('google')}>{app.googleReady ? 'Change Google' : 'Set up Google'}</button>
      <button class="link" onclick={() => edit('microsoft')}>{app.microsoftReady ? 'Change Microsoft' : 'Set up Microsoft'}</button></p>
  {/if}

  <h3>Appearance</h3>
  <div class="choice" role="radiogroup" aria-label="Appearance">
    {#each [['auto', 'Match Windows'], ['light', 'Light'], ['dark', 'Dark']] as const as [v, label] (v)}
      <button class={{ at: app.settings.theme === v }} role="radio" aria-checked={app.settings.theme === v} onclick={() => set('theme', v)}>{label}</button>
    {/each}
  </div>

  <h3>Behaviour</h3>
  {#each switches as [key, label, note] (key)}
    <button class="switch" role="switch" aria-checked={!!app.settings[key]} onclick={() => set(key, !app.settings[key] as never)}>
      <span class="text"><span>{label}</span><span class="muted small">{note}</span></span><span class="knob"></span>
    </button>
  {/each}

  <h3>Calls open in</h3>
  <div class="choice" role="radiogroup" aria-label="Calls open in">
    {#each [['window', 'A Maily window'], ['edge', 'An Edge window']] as const as [v, label] (v)}
      <button class={{ at: app.settings.meetMode === v }} role="radio" aria-checked={app.settings.meetMode === v} onclick={() => set('meetMode', v)}>{label}</button>
    {/each}
  </div>
  <p class="muted small ver">Maily {app.version}. Sorting and summaries happen on this computer.</p>
</section>

<style>
  .page { padding: 28px clamp(20px, 4vw, 44px) 40px; }
  .page > :global(*) { max-width: 660px; }
  h3 { margin: 28px 0 8px; }
  .item { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 9px 0; border-bottom: 1px solid var(--line); }
  .item i { width: 11px; height: 11px; border-radius: 50%; margin-inline-end: 4px; }
  .text { flex: 1; min-width: 180px; display: grid; }
  .small { font-size: 12.5px; }
  .bad { color: var(--bad); }
  .danger { background: var(--bad); color: var(--solid); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; }
  .box { display: grid; gap: 12px; justify-items: start; padding: 18px; margin-top: 12px; border-radius: 16px; background: var(--raised); }
  .box label { display: grid; gap: 5px; width: 100%; font-size: 13px; font-weight: 500; }
  .box .acts { margin: 0; }
  .ids { margin-top: 12px; }
  .link { color: var(--accent); font-weight: 500; margin-inline-start: 6px; }
  .choice { display: inline-flex; gap: 3px; padding: 3px; border-radius: var(--radius-m); background: var(--raised); box-shadow: inset 0 0 0 1px var(--line); }
  .choice button { padding: 6px 15px; border-radius: 10px; }
  .choice button:hover { background: var(--hover); }
  .choice button.at { background: var(--accent); color: var(--accent-ink); font-weight: 500; }
  .switch { display: flex; align-items: center; gap: 20px; width: 100%; padding: 9px 0; }
  .knob { position: relative; width: 42px; height: 25px; border-radius: 99px; background: color-mix(in srgb, var(--ink-2) 45%, transparent); transition: background 0.2s; flex: none; }
  .knob::after { content: ''; position: absolute; inset: 3px auto auto 3px; width: 19px; height: 19px; border-radius: 50%; background: #fff; transition: translate 0.2s var(--ease); }
  [aria-checked='true'] .knob { background: var(--accent); }
  [aria-checked='true'] .knob::after { translate: 17px 0; background: var(--accent-ink); }
  .ver { margin-top: 32px; }
</style>
