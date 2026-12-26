<script lang="ts">
  // A button with a small menu that closes on Escape, on a choice, or on a click elsewhere.
  import type { Snippet } from 'svelte';
  let { label, icon, children, text = '', align = 'start', up = false }: {
    label: string; icon?: Snippet; children: Snippet<[() => void]>; text?: string; align?: 'start' | 'end'; up?: boolean;
  } = $props();
  let open = $state(false);
  let root: HTMLElement;
  const close = () => (open = false);

  $effect(() => {
    if (!open) return;
    root.querySelector<HTMLElement>('.menu button, .menu input')?.focus();
    const away = (e: PointerEvent) => { if (!root.contains(e.target as Node)) close(); };
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('pointerdown', away, true); window.removeEventListener('blur', close); };
  });

  function keys(e: KeyboardEvent) {
    if (!open) return;
    e.stopPropagation();
    if (e.key === 'Escape') { close(); root.querySelector<HTMLElement>('button')?.focus(); }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const all = [...root.querySelectorAll<HTMLElement>('.menu button')];
      const at = all.indexOf(document.activeElement as HTMLElement);
      all[(at + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus();
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="pop" bind:this={root} onkeydown={keys}>
  <button class={text ? 'link' : 'icon'} aria-haspopup="menu" aria-expanded={open} aria-label={text ? undefined : label} title={label} onclick={() => (open = !open)}>{@render icon?.()}{text}</button>
  {#if open}<div class={['menu', { end: align === 'end', up }]}>{@render children(close)}</div>{/if}
</div>

<style>
  .pop { position: relative; display: inline-flex; flex: none; }
  .menu { top: calc(100% + 4px); inset-inline-start: 0; }
  .menu.end { inset-inline: auto 0; }
  .menu.up { top: auto; bottom: calc(100% + 4px); }
  .link { color: var(--accent); font-weight: 500; border-radius: 5px; padding: 0 3px; }
  .link:hover { background: var(--hover); }
</style>
