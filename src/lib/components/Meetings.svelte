<script lang="ts">
  import Video from '@lucide/svelte/icons/video';
  import CalendarPlus from '@lucide/svelte/icons/calendar-plus';
  import Calendar from '@lucide/svelte/icons/calendar';
  import Copy from '@lucide/svelte/icons/copy';
  import { api, type Meeting } from '../api';
  import { clock, dayName, localInput } from '../format';
  import { app } from '../state.svelte';

  let list = $state<Meeting[] | null>(null);
  let problem = $state('');
  let planning = $state(false);
  let busy = $state(false);
  let error = $state('');
  // Accounts whose calendar Maily can read and write itself. Everyone else uses Google Calendar's own page.
  const google = $derived(app.accounts.filter((a) => a.provider === 'google'));
  const direct = $derived(google.some((a) => a.id === form.accountId));

  function nextHalfHour() { const d = new Date(Date.now() + 30 * 60_000); d.setMinutes(d.getMinutes() < 30 ? 30 : 60, 0, 0); return localInput(d); }
  let form = $state({ accountId: '', title: '', when: nextHalfHour(), minutes: 30, guests: '', notes: '' });
  const guests = $derived(form.guests.split(/[,;\s]+/).filter(Boolean));

  async function load() {
    problem = '';
    try { list = await api.meetings(); } catch (e) { list = []; problem = String(e); }
  }
  $effect(() => { void app.accounts.length; void load(); });
  const days = $derived([...(list ?? []).reduce((days, m) => days.set(dayName(m.start), [...(days.get(dayName(m.start)) ?? []), m]), new Map<string, Meeting[]>())]);

  function plan() {
    planning = true;
    error = '';
    form = { accountId: google[0]?.id ?? '', title: '', when: nextHalfHour(), minutes: 30, guests: '', notes: '' };
  }
  async function create() {
    busy = true;
    error = '';
    try {
      const start = Math.floor(new Date(form.when).getTime() / 1000);
      if (!Number.isFinite(start)) throw 'Pick a date and time.';
      const meeting = { accountId: form.accountId, title: form.title, start, end: start + form.minutes * 60, guests, notes: form.notes, timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone };
      if (!direct) {
        await api.openCalendar(meeting);
        planning = false;
        app.toast('In the window that opened, press "Add Google Meet video conferencing", then Save.', undefined, undefined, 15000);
        return;
      }
      const m = await api.schedule(meeting);
      planning = false;
      app.toast(guests.length ? 'Meeting created and invitations sent' : 'Meeting created', 'Copy link', () => copy(m.link), 12000);
      await load();
    } catch (e) { error = String(e); } finally { busy = false; }
  }
  let code = $state('');
  function joinTyped() {
    const m = code.trim().toLowerCase().match(/([a-z]{3})-?([a-z]{4})-?([a-z]{3})(?:[?#].*)?$/);
    if (!m) return app.fail('A meeting code looks like abc-defg-hij.');
    code = '';
    void join(`https://meet.google.com/${m[1]}-${m[2]}-${m[3]}`);
  }
  const copy = (link: string) => { void navigator.clipboard.writeText(link); app.toast('Link copied'); };
  const join = (link: string) => api.join(link).catch((e) => app.fail(e));
</script>

<section class="glass scroll page" aria-label="Meetings">
  <div class="top">
    <h2>Meetings</h2>
    <button class="btn main" onclick={() => app.startCall()}><Video size={16} />Start a call now</button>
    <button class="btn" onclick={plan}><CalendarPlus size={16} />Schedule</button>
    {#if !google.length}<button class="btn" onclick={() => api.openCalendar(null).catch((e) => app.fail(e))}><Calendar size={16} />My calendar</button>{/if}
  </div>

  {#if planning}
    <form onsubmit={(e) => { e.preventDefault(); void create(); }}>
      <!-- svelte-ignore a11y_autofocus -->
      <label class="wide">Title<input class="field" bind:value={form.title} dir="auto" autofocus /></label>
      <label>Starts<input class="field" type="datetime-local" bind:value={form.when} /></label>
      <label>Length<select class="field" bind:value={form.minutes}>{#each [15, 30, 45, 60, 90, 120] as m (m)}<option value={m}>{m < 60 ? `${m} minutes` : m === 60 ? '1 hour' : `${m / 60} hours`}</option>{/each}</select></label>
      <label class="wide">Guests<input class="field" placeholder="Email addresses, separated by commas" bind:value={form.guests} spellcheck="false" /></label>
      <label class="wide">Notes<textarea class="area" rows="2" bind:value={form.notes} dir="auto"></textarea></label>
      {#if google.length > 1}<label class="wide">Calendar<select class="field" bind:value={form.accountId}>{#each google as a (a.id)}<option value={a.id}>{a.email}</option>{/each}</select></label>{/if}
      {#if error}<p class="wide error" role="alert">{error}</p>{/if}
      <div class="wide acts">
        <button class="btn main" type="submit" disabled={busy}>{!direct ? 'Continue in Google Calendar' : busy ? 'Creating' : guests.length ? `Create and invite ${guests.length}` : 'Create meeting'}</button>
        <button class="btn" type="button" onclick={() => (planning = false)}>Cancel</button>
      </div>
    </form>
  {/if}

  <form class="join" onsubmit={(e) => { e.preventDefault(); joinTyped(); }}>
    <input class="field" aria-label="Meeting link or code" placeholder="Paste a meeting link or code" bind:value={code} spellcheck="false" />
    <button class="btn" type="submit" disabled={!code.trim()}>Join</button>
  </form>

  {#if problem}<p class="error">{problem}</p>{/if}
  {#each days as [day, meetings] (day)}
    <h3>{day}</h3>
    {#each meetings as m (m.id + m.start)}
      <div class="meet">
        <time>{clock(m.start)}<span class="muted">{clock(m.end)}</span></time>
        <div class="text"><b class="clip" dir="auto">{m.title}</b><span class="clip muted">{m.guests.length ? m.guests.join(', ') : 'No guests'}</span></div>
        <button class="icon" aria-label="Copy link" title="Copy link" onclick={() => copy(m.link)}><Copy size={16} /></button>
        <button class="btn small" onclick={() => join(m.link)}><Video size={14} />Join</button>
      </div>
    {/each}
  {:else}
    {#if list && !problem}<p class="muted">{google.length ? 'Nothing with a Meet link in the next two weeks.' : 'Your meetings are in Google Calendar. Open it with "My calendar", or join from the link in an invitation email.'}</p>{/if}
  {/each}
</section>

<style>
  .page { padding: 28px clamp(20px, 4vw, 44px); }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 20px; }
  .top h2 { flex: 1; }
  form { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; padding: 20px; margin-bottom: 26px; border-radius: 16px; background: var(--raised); max-width: 640px; }
  form.join { display: flex; gap: 8px; padding: 0; background: none; max-width: 440px; margin-bottom: 14px; }
  label { display: grid; gap: 5px; font-weight: 500; font-size: 13px; }
  label :is(input, select, textarea) { font-weight: 400; font-size: 14px; }
  .wide { grid-column: 1 / -1; }
  .acts { display: flex; gap: 8px; }
  .error { color: var(--bad); }
  h3 { margin: 18px 0 4px; }
  .meet { display: flex; align-items: center; gap: 14px; padding: 10px 0; border-bottom: 1px solid var(--line); max-width: 760px; }
  time { display: grid; width: 82px; flex: none; font-variant-numeric: tabular-nums; }
  time span { font-size: 12.5px; }
  .text { flex: 1; min-width: 0; display: grid; }
  b { font-weight: 500; }
</style>
