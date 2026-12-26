<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import { app } from '../state.svelte';
</script>

<div class={['stack', { high: !!app.composing }]} role="status" aria-live="polite">
  {#each app.toasts as t (t.id)}
    <div class="toast">
      <span dir="auto">{t.text}</span>
      {#if t.label}<button class="do" onclick={() => { app.dismiss(t.id); t.run?.(); }}>{t.label}</button>{/if}
      <button class="x" aria-label="Dismiss" onclick={() => app.dismiss(t.id)}><X size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .stack { position: fixed; z-index: 60; bottom: 24px; left: 50%; translate: -50% 0; display: grid; gap: 8px; justify-items: center; pointer-events: none; width: min(560px, 90vw); }
  /* Keeps clear of the Send button. */
  .stack.high { bottom: auto; top: 54px; }
  .toast { pointer-events: auto; display: flex; align-items: center; gap: 12px; padding: 10px 12px 10px 18px; border-radius: 16px; background: #35212d; color: #fdeee5; box-shadow: var(--shadow); animation: rise 0.25s var(--ease); }
  .do { color: #ffc98a; font-weight: 600; padding: 3px 8px; border-radius: 7px; }
  .do:hover, .x:hover { background: rgba(255, 255, 255, 0.12); }
  .x { display: grid; padding: 5px; border-radius: 7px; opacity: 0.8; }
  @keyframes rise { from { transform: translateY(10px); opacity: 0; } }
</style>
