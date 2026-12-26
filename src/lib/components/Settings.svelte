<script lang="ts">
  import { untrack } from 'svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import { api, type Provider, type Settings } from '../api';
  import { tintOf, tints } from '../glass';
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
    if (p === 'imap') return openGmailForm(address);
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
  // Opens by itself for the first account, so there is one step less.
  let gmail = $state(untrack(() => !app.accounts.length));
  let address = $state('');
  let code = $state('');
  let busy = $state(false);
  let byHand = $state(false);
  /** Set while Google's page is open in the browser. Holds what was on the clipboard before. */
  let waiting = $state<{ before: string | null } | null>(null);
  let addressInput = $state<HTMLInputElement>();
  const letters = $derived(code.replace(/\s/g, ''));
  // "name" alone is enough for a Gmail address.
  const email = $derived(address.trim().includes('@') ? address.trim() : address.trim() && `${address.trim()}@gmail.com`);

  function openGmailForm(prefill = '') {
    gmail = true; editing = null; error = ''; address = prefill; code = ''; waiting = null; byHand = false;
  }
  async function toGoogle() {
    if (!email) return addressInput?.focus();
    error = '';
    const before = await api.copiedAppPassword().catch(() => null);
    // Opens the app password page for exactly this account, even with several signed in.
    await visit(`https://accounts.google.com/AccountChooser?Email=${encodeURIComponent(email)}&continue=${encodeURIComponent('https://myaccount.google.com/apppasswords')}`);
    waiting = { before };
  }
  // Coming back to Maily with a fresh app password on the clipboard is all it takes.
  async function returned() {
    if (!waiting || busy || !gmail) return;
    const found = await api.copiedAppPassword().catch(() => null);
    if (!found || found === waiting?.before) return;
    waiting = { before: found };
    code = found;
    await addGmail();
  }
  async function addGmail() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const a = await api.addGmail(email, code);
      await app.reload();
      await app.refresh();
      app.toast(`${a.email} is connected. Your mail is coming in.`);
      // Ready for the next account.
      openGmailForm();
      addressInput?.focus();
    } catch (e) { error = String(e); } finally { busy = false; code = ''; }
  }
  const visit = (url: string) => api.openLink(url).catch((e) => app.fail(e));

  // With an app ID in place, adding Gmail is just Google's own sign-in page.
  function addAnyGmail() {
    if (app.googleReady) return void add('google');
    if (gmail) gmail = false; else openGmailForm();
  }
  // Google offers the ID and secret as a small file, which saves copying two long texts.
  async function readFile(f: File | undefined) {
    if (!f) return;
    try {
      const j = JSON.parse(await f.text());
      if (!j.installed?.client_id) throw 0;
      id = j.installed.client_id; secret = j.installed.client_secret ?? ''; error = '';
    } catch { error = 'That isn\'t the file for a desktop app from Google.'; }
  }
  function edit(p: 'google' | 'microsoft') { editing = p; gmail = false; id = ''; secret = ''; error = ''; }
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
  // Shows at once, saves when the slider rests.
  let resting: ReturnType<typeof setTimeout>;
  function slide<K extends keyof Settings>(key: K, value: Settings[K]) {
    app.settings = { ...app.settings, [key]: value };
    clearTimeout(resting);
    resting = setTimeout(() => void set(key, value), 300);
  }
  const glasses = $derived<[Settings['glass'], string][]>([...(app.platform === 'linux' ? [] : [['desktop', 'Frosted desktop'] as [Settings['glass'], string]]), ['clear', 'Clear desktop'], ['scene', 'Painted hills']]);
  const system = $derived({ windows: 'Windows', macos: 'macOS', linux: 'my system' }[app.platform]);
  const switches: [keyof Settings, string, string][] = [
    ['notifyImportant', 'Notify me about important mail', 'Other mail arrives quietly.'],
    ['closeToTray', 'Keep checking after I close the window', 'Maily stays next to the clock and uses very little memory.'],
    ['showPictures', 'Show pictures in emails', 'Senders can tell when you open their mail. Pictures stay hidden in junk and unverified mail.'],
  ];
</script>

<svelte:window onfocus={returned} />
<section class="glass scroll page" aria-label="Settings">
  <h2>Settings</h2>

  <h3>Accounts</h3>
  {#each app.accounts as a (a.id)}
    <div class="item">
      <i style:background={a.color}></i>
      <div class="text"><span class="clip">{a.email}</span>
        <span class={['muted small', { bad: a.status === 'reauth' || a.status === 'error' }]}>{a.statusDetail || { google: 'Gmail', imap: 'Gmail', microsoft: 'Outlook', demo: 'Made-up mail for trying things out' }[a.provider]}</span></div>
      {#if a.status === 'reauth'}<button class="btn small main" onclick={() => { address = a.email; void add(a.provider); }}>Sign in again</button>{/if}
      <button class="btn small" onclick={() => { signing = signing === a.id ? null : a.id; signature = a.signature; }}>Signature</button>
      {#if removing === a.id}<button class="btn small" onclick={() => (removing = null)}>Keep</button><button class="btn small danger" onclick={() => remove(a.id)}>Remove from Maily</button>
      {:else}<button class="btn small" onclick={() => (removing = a.id)}>Remove</button>{/if}
    </div>
    {#if signing === a.id}
      <div class="box"><textarea class="area" rows="3" aria-label="Signature for {a.email}" bind:value={signature} dir="auto"></textarea><button class="btn small main" onclick={() => saveSignature(a.id)}>Save signature</button></div>
    {/if}
  {/each}
  <div class="acts">
    <button class="btn" disabled={!!adding} onclick={addAnyGmail} aria-expanded={gmail}><Plus size={16} />{adding === 'google' ? 'Finish in your browser' : 'Add Gmail'}</button>
    <button class="btn" disabled={!!adding} onclick={() => add('microsoft')}><Plus size={16} />{adding === 'microsoft' ? 'Finish in your browser' : 'Add Outlook'}</button>
    {#if !app.accounts.length}<button class="btn" onclick={() => add('demo')}>Try with made-up mail</button>{/if}
  </div>

  {#if gmail}
    <form class="box" onsubmit={(e) => { e.preventDefault(); void (byHand && letters ? addGmail() : toGoogle()); }}>
      <!-- svelte-ignore a11y_autofocus -->
      <label>Gmail address<input class="field" placeholder="name@gmail.com" bind:this={addressInput} bind:value={address} oninput={() => (waiting = null)} autofocus autocomplete="off" spellcheck="false" /></label>
      {#if waiting}
        <div class="get" role="status">
          <p>Google is open in your browser, on this account.</p>
          <ol>
            <li>Type <b>Maily</b> as the name and press <b>Create</b>.</li>
            <li>Select the 16 letters and copy them.</li>
            <li>Come back here. Maily connects by itself.</li>
          </ol>
        </div>
      {/if}
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      <div class="acts">
        <button class={['btn', { main: !byHand }]} type="button" disabled={busy || !email} onclick={toGoogle}>{busy ? 'Connecting' : waiting ? 'Open Google again' : 'Continue with Google'}</button>
        <button class="btn" type="button" onclick={() => (gmail = false)}>{app.accounts.length ? 'Done' : 'Cancel'}</button>
      </div>
      {#if byHand}
        <label>App password<input class="field code" type="password" placeholder="16 letters from Google" bind:value={code} autocomplete="off" /></label>
        <button class="btn main" type="submit" disabled={busy || !email || !letters}>Connect Gmail</button>
      {/if}
      <p class="muted small">Free, and nothing to set up. Google gives Maily its own password, because it doesn't let other apps use yours.
        {#if !byHand}<button type="button" class="link" onclick={() => (byHand = true)}>Paste it myself</button>{/if}</p>
      <p class="muted small">If Google says app passwords aren't available, <button type="button" class="link" onclick={() => visit('https://myaccount.google.com/signinoptions/twosv')}>turn on 2-Step Verification</button> first.</p>
    </form>
  {/if}

  {#if editing}
    <form class="box" onsubmit={(e) => { e.preventDefault(); void saveId(); }}>
      <p>{editing === 'google' ? 'You do this once. After that, adding Gmail is just Google\'s normal sign-in page, for as many accounts as you like. The setup guide in docs/SETUP.md walks you through it.' : 'Microsoft doesn\'t let apps sign in with a password any more. Outlook needs an app ID, which you set up once. The guide in docs/SETUP.md walks you through it.'}</p>
      {#if editing === 'google'}<label>File from Google<input class="file" type="file" accept=".json,application/json" onchange={(e) => readFile(e.currentTarget.files?.[0])} /></label>{/if}
      <label>{editing === 'google' ? 'Client ID' : 'Application (client) ID'}<input class="field" bind:value={id} autocomplete="off" spellcheck="false" /></label>
      {#if editing === 'google'}<label>Client secret<input class="field" type="password" bind:value={secret} autocomplete="off" /></label>{/if}
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      <div class="acts"><button class="btn main" type="submit">Save and sign in</button><button class="btn" type="button" onclick={() => (editing = null)}>Cancel</button></div>
      <p class="muted small">Stored encrypted on this computer.</p>
    </form>
  {:else}
    <p class="ids small muted">Advanced:
      {#if app.googleReady}<button class="link" onclick={() => openGmailForm()}>Add Gmail with an app password</button>{:else}<button class="link" onclick={() => edit('google')}>Set up Google's sign-in page</button>{/if}
      {#if app.googleReady}<button class="link" onclick={() => edit('google')}>Change Google app ID</button>{/if}
      {#if app.microsoftReady}<button class="link" onclick={() => edit('microsoft')}>Change Microsoft app ID</button>{/if}</p>
  {/if}

  <h3>Appearance</h3>
  <div class="choice" role="radiogroup" aria-label="Appearance">
    {#each [['auto', `Match ${system}`], ['light', 'Light'], ['dark', 'Dark']] as const as [v, label] (v)}
      <button class={{ at: app.settings.theme === v }} role="radio" aria-checked={app.settings.theme === v} onclick={() => set('theme', v)}>{label}</button>
    {/each}
  </div>

  <h3>Glass</h3>
  <div class="choice" role="radiogroup" aria-label="Behind the glass">
    {#each glasses as [v, label] (v)}
      <button role="radio" aria-checked={app.settings.glass === v} class={{ at: app.settings.glass === v }} onclick={() => set('glass', v)}>{label}</button>
    {/each}
  </div>
  <div class="tints" role="radiogroup" aria-label="Glass colour">
    {#each tints as t (t.id)}
      <button role="radio" aria-checked={app.settings.tint === t.id} class={{ at: app.settings.tint === t.id }} onclick={() => set('tint', t.id)}>
        <i style:background="linear-gradient(150deg, oklch(0.86 {0.1 * t.strength} {t.hue}), oklch(0.6 {0.14 * t.strength} {t.hue}))"></i>{t.label}
      </button>
    {/each}
  </div>
  <label class="slide"><span>Your own colour</span>
    <input class="hue" type="range" min="0" max="360" value={tintOf(app.settings.tint).hue} oninput={(e) => slide('tint', `h:${e.currentTarget.value}`)} /></label>
  <label class="slide"><span>See-through</span>
    <input type="range" min="0" max="100" value={app.settings.clarity} oninput={(e) => slide('clarity', +e.currentTarget.value)} /></label>

  <h3>Behaviour</h3>
  {#each switches as [key, label, note] (key)}
    <button class="switch" role="switch" aria-checked={!!app.settings[key]} onclick={() => set(key, !app.settings[key] as never)}>
      <span class="text"><span>{label}</span><span class="muted small">{note}</span></span><span class="knob"></span>
    </button>
  {/each}

  {#if app.platform === 'windows'}
    <h3>Calls open in</h3>
    <div class="choice" role="radiogroup" aria-label="Calls open in">
      {#each [['window', 'A Maily window'], ['edge', 'An Edge window']] as const as [v, label] (v)}
        <button class={{ at: app.settings.meetMode === v }} role="radio" aria-checked={app.settings.meetMode === v} onclick={() => set('meetMode', v)}>{label}</button>
      {/each}
    </div>
  {/if}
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
  .get { display: grid; gap: 8px; line-height: 1.6; }
  ol { margin: 0; padding-inline-start: 20px; display: grid; gap: 6px; }
  .get b { font-weight: 600; }
  .file { font-weight: 400; }
  .file::file-selector-button { font: inherit; color: inherit; height: 32px; padding: 0 12px; margin-inline-end: 12px; border: 0; border-radius: var(--radius-s); background: var(--raised); box-shadow: inset 0 0 0 1px var(--line); }
  .code { letter-spacing: 0.08em; }
  .ids { margin-top: 12px; }
  .link { color: var(--accent); font-weight: 500; margin-inline-start: 6px; }
  .choice { display: inline-flex; gap: 3px; padding: 3px; border-radius: var(--radius-m); background: var(--raised); box-shadow: inset 0 0 0 1px var(--line); }
  .choice button { padding: 6px 15px; border-radius: 10px; }
  .choice button:hover { background: var(--hover); }
  .choice button.at { background: var(--accent); color: var(--accent-ink); font-weight: 500; }
  .tints { display: flex; flex-wrap: wrap; gap: 4px; margin: 14px 0 6px -8px; }
  .tints button { display: grid; justify-items: center; gap: 6px; width: 66px; padding: 8px 0; border-radius: var(--radius-m); font-size: 12.5px; }
  .tints button:hover { background: var(--hover); }
  .tints button.at { background: var(--picked); font-weight: 500; }
  .tints i { width: 34px; height: 34px; border-radius: 50%; box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.7), inset 0 0 0 1px var(--line); }
  .slide { display: flex; align-items: center; gap: 18px; padding: 6px 0; }
  .slide span { width: 130px; flex: none; }
  .slide input { flex: 1; max-width: 340px; accent-color: var(--accent); }
  .hue { appearance: none; height: 10px; border-radius: 9px; background: linear-gradient(90deg in oklch longer hue, oklch(0.72 0.14 0), oklch(0.72 0.14 360)); }
  .hue::-webkit-slider-thumb { appearance: none; width: 20px; height: 20px; border-radius: 50%; background: #fff; box-shadow: 0 0 0 3px var(--accent), 0 2px 6px rgba(0, 0, 0, 0.35); }
  .switch { display: flex; align-items: center; gap: 20px; width: 100%; padding: 9px 0; }
  .knob { position: relative; width: 42px; height: 25px; border-radius: 99px; background: color-mix(in srgb, var(--ink-2) 45%, transparent); transition: background 0.2s; flex: none; }
  .knob::after { content: ''; position: absolute; inset: 3px auto auto 3px; width: 19px; height: 19px; border-radius: 50%; background: #fff; transition: translate 0.2s var(--ease); }
  [aria-checked='true'] .knob { background: var(--accent); }
  [aria-checked='true'] .knob::after { translate: 17px 0; background: var(--accent-ink); }
  .ver { margin-top: 32px; }
</style>
