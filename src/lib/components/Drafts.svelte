<script lang="ts">
  import { api, type Draft } from '../api';
  import { shortDate } from '../format';
  import { app } from '../state.svelte';
  let drafts = $state<Draft[] | null>(null);
  $effect(() => { void app.version_; api.drafts().then((d) => (drafts = d)).catch((e) => app.fail(e)); });
</script>

<section class="glass scroll page" aria-label="Drafts">
  <h2>Drafts</h2>
  <p class="muted">Kept on this computer until you send them.</p>
  <div class="rows">
    {#each drafts ?? [] as d (d.id)}
      <button onclick={() => (app.composing = d)}>
        <span class="text"><span class="clip" dir="auto"><b>{d.subject || 'No subject'}</b></span><span class="clip muted" dir="auto">{d.to ? `To ${d.to}` : 'No recipient yet'}{d.body ? `. ${d.body}` : ''}</span></span>
        <time class="muted">{shortDate(d.updated)}</time>
      </button>
    {:else}{#if drafts}<p class="muted none">No drafts.</p>{/if}{/each}
  </div>
</section>

<style>
  .page { padding: 28px clamp(20px, 4vw, 44px); }
  .rows { margin: 18px -14px 0; }
  button { display: flex; gap: 16px; width: 100%; padding: 11px 14px; border-radius: var(--radius-m); }
  button:hover { background: var(--hover); }
  .text { flex: 1; min-width: 0; display: grid; }
  b { font-weight: 500; }
  .none { padding: 0 14px; }
</style>
