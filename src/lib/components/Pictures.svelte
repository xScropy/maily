<script lang="ts">
  // Attached pictures, shown under the message. A click opens one large.
  import { untrack } from 'svelte';
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import { api, type Attachment } from '../api';

  let { id, files, save }: { id: string; files: Attachment[]; save: (a: Attachment) => void } = $props();
  const kinds = /\.(png|jpe?g|gif|webp|bmp)$/i;
  // The same limit as in the Rust side.
  const pictures = $derived(files.filter((f) => !f.inline && f.size < 12_000_000 && (/^image\/(png|jpeg|jpg|gif|webp|bmp)$/i.test(f.mime) || kinds.test(f.name))).slice(0, 12));
  let shown = $state<Record<string, string>>({});
  let large = $state<Attachment | null>(null);
  let viewer = $state<HTMLDialogElement>();

  $effect(() => {
    const list = pictures;
    const mail = id;
    // One at a time, so a large album does not hold up everything else.
    void untrack(async () => {
      for (const p of list) {
        if (mail !== id || shown[p.id] !== undefined) continue;
        try { shown[p.id] = await api.preview(mail, p.id); } catch { shown[p.id] = ''; }
      }
    });
  });
  function open(p: Attachment) { large = p; viewer?.showModal(); }
</script>

{#if pictures.length}
  <div class="album">
    {#each pictures as p (p.id)}
      {#if shown[p.id]}<button title={p.name} aria-label="Open {p.name}" onclick={() => open(p)}><img src={shown[p.id]} alt={p.name} /></button>
      {:else if shown[p.id] === undefined}<span class="wait" aria-label="Loading {p.name}"></span>{/if}
    {/each}
  </div>
{/if}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={viewer} onclick={(e) => { if (e.target === viewer) viewer?.close(); }} onkeydown={(e) => e.stopPropagation()} aria-label={large?.name}>
  {#if large}
    <div class="bar"><span class="clip">{large.name}</span>
      <button class="icon" aria-label="Save" title="Save" onclick={() => large && save(large)}><Download size={18} /></button>
      <button class="icon" aria-label="Close" title="Close" onclick={() => viewer?.close()}><X size={18} /></button></div>
    <img src={shown[large.id]} alt={large.name} />
  {/if}
</dialog>

<style>
  .album { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
  .album button { border-radius: var(--radius-m); overflow: hidden; box-shadow: 0 0 0 1px var(--line); transition: transform 0.15s var(--ease); }
  .album button:hover { transform: scale(1.015); }
  .album img { display: block; height: 170px; max-width: 320px; object-fit: cover; background: #fff; }
  .wait { width: 220px; height: 170px; border-radius: var(--radius-m); background: var(--raised); animation: breathe 1.4s ease-in-out infinite alternate; }
  @keyframes breathe { to { opacity: 0.45; } }
  dialog { border: 0; padding: 10px; border-radius: var(--radius-l); background: var(--solid); color: var(--ink); max-width: 92vw; max-height: 92vh; box-shadow: var(--shadow); }
  dialog::backdrop { background: rgba(10, 6, 12, 0.6); }
  dialog img { display: block; max-width: 88vw; max-height: 80vh; border-radius: var(--radius-s); background: #fff; }
  .bar { display: flex; align-items: center; gap: 4px; padding: 0 0 8px 8px; }
  .bar span { flex: 1; }
</style>
