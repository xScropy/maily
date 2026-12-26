<script lang="ts">
  import Video from '@lucide/svelte/icons/video';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import { api, type Brief, type Group, type Meeting } from '../api';
  import { clock, dayName, greeting, nameOf, shortDate } from '../format';
  import { app } from '../state.svelte';
  import Avatar from './Avatar.svelte';

  let brief = $state<Brief | null>(null);
  let meetings = $state<Meeting[]>([]);
  let turning = $state(false);

  $effect(() => {
    void app.version_;
    api.brief(app.account).then((b) => (brief = b)).catch((e) => app.fail(e));
  });
  $effect(() => {
    void app.accounts.length;
    api.meetings().then((m) => (meetings = m)).catch(() => (meetings = []));
  });
  const today = $derived(meetings.filter((m) => dayName(m.start) === 'Today').slice(0, 4));
  const next = $derived(today.length ? today : meetings.slice(0, 1));

  function read(id: string, group: Group | null) {
    app.go('inbox', group);
    app.open = id;
    void app.act([id], 'read');
  }
  async function check() {
    turning = true;
    await api.syncNow();
    setTimeout(() => (turning = false), 1200);
  }
</script>

<section class="glass scroll page" aria-label="Today">
  {#if brief}
    <div class="top">
      <div>
        <p class="muted hello">{greeting()}</p>
        <h1>{brief.headline}</h1>
      </div>
      <button class={['icon', { turning }]} aria-label="Check for mail" title="Check for mail" onclick={check}><Refresh size={18} /></button>
    </div>

    <div class="cols">
      <div class="left">
        {#each brief.needYou as t (t.id)}
          <button class="mail" onclick={() => read(t.id, 'important')}>
            <Avatar name={nameOf(t.from)} seed={t.from.email} size={40} />
            <span class="text">
              <span class="line"><b class="clip" dir="auto">{nameOf(t.from)}</b><time class="muted">{shortDate(t.date)}</time></span>
              <span class="subject clip" dir="auto">{t.subject || 'No subject'}</span>
              <span class="sum muted" dir="auto">{t.summary || t.snippet}</span>
            </span>
          </button>
        {:else}
          <p class="calm muted">When something asks for you, it shows up here with a short summary.</p>
        {/each}
        {#if brief.needYouTotal > brief.needYou.length}
          <button class="btn small more" onclick={() => app.go('inbox', 'important')}>Show all {brief.needYouTotal}</button>
        {/if}
      </div>

      <div class="right">
        <div>
          <h3>Can wait</h3>
          <button class="pile" onclick={() => app.go('inbox', 'normal')}><span>Normal</span><span class="n">{brief.normal}</span></button>
          <button class="pile" onclick={() => app.go('inbox', 'low')}><span>Low priority</span><span class="n">{brief.low}</span></button>
          <button class="pile" onclick={() => app.go('suggested')}><span>Ready to clear out</span><span class="n">{brief.suggested}</span></button>
        </div>
        {#if brief.highlights.length}
          <div>
            <h3>Worth noting</h3>
            {#each brief.highlights as h (h.id)}
              <button class="pile" onclick={() => read(h.id, null)}><span class="fact clip" dir="auto">{h.fact.text}</span><span class="muted clip from" dir="auto">{h.about}</span></button>
            {/each}
          </div>
        {/if}
        <div>
          <h3>{today.length || !next.length ? "Today's meetings" : 'Next meeting'}</h3>
          {#each next as m (m.id)}
            <div class="meet">
              <span class="text"><span class="clip" dir="auto">{m.title}</span><span class="muted small">{today.length ? '' : `${dayName(m.start)}, `}{clock(m.start)} to {clock(m.end)}</span></span>
              <button class="btn small" onclick={() => api.join(m.link).catch((e) => app.fail(e))}><Video size={14} />Join</button>
            </div>
          {:else}
            <p class="muted pad">No meetings coming up.</p>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .page { padding: 34px clamp(20px, 4vw, 48px) 40px; container-type: inline-size; }
  .top { display: flex; align-items: start; justify-content: space-between; gap: 20px; margin-bottom: 26px; }
  .hello { font-size: 15px; margin-bottom: 4px; }
  .cols { display: grid; grid-template-columns: minmax(0, 1.75fr) minmax(220px, 1fr); gap: 20px 44px; }
  .left { display: grid; gap: 4px; align-content: start; margin-inline: -14px; }
  .mail { display: flex; gap: 14px; width: 100%; padding: 13px 14px; border-radius: 16px; }
  .mail:hover { background: var(--hover); }
  .text { flex: 1; min-width: 0; display: grid; }
  .line { display: flex; justify-content: space-between; gap: 12px; min-width: 0; }
  .line b { font-weight: 600; }
  time, .small { font-size: 12.5px; white-space: nowrap; }
  .subject, .sum, .line b { text-align: left; }
  .subject { font-weight: 500; }
  .sum { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .more { justify-self: start; margin: 8px 14px; }
  .calm { padding: 13px 14px; }
  .right { display: grid; gap: 26px; align-content: start; }
  h3 { margin-bottom: 6px; }
  .pile { display: flex; justify-content: space-between; align-items: center; gap: 14px; width: calc(100% + 20px); margin-inline: -10px; padding: 6px 10px; border-radius: var(--radius-s); }
  .pile:hover { background: var(--hover); }
  .n { font-variant-numeric: tabular-nums; font-weight: 500; }
  .fact { font-weight: 500; flex: none; max-width: 62%; }
  .from { font-size: 13px; }
  .meet { display: flex; align-items: center; gap: 12px; padding: 6px 0; }
  .turning :global(svg) { animation: turn 0.9s var(--ease) infinite; }
  @keyframes turn { to { rotate: 360deg; } }
  @container (max-width: 640px) { .cols { grid-template-columns: minmax(0, 1fr); } }
</style>
