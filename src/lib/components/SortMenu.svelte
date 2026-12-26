<script lang="ts">
  import type { Group } from '../api';
  import { app } from '../state.svelte';
  import Popover from './Popover.svelte';
  let { ids, group }: { ids: string[]; group: Group } = $props();
  const names: [Group, string][] = [['important', 'Important'], ['normal', 'Normal'], ['low', 'Low priority'], ['suggested', 'Suggested trash']];
</script>

<Popover label="Move to another pile" text="Change">
  {#snippet children(close)}
    {#each names as [g, label] (g)}
      <button class={{ at: g === group }} onclick={() => { close(); void app.sort(ids, g); }}>{label}</button>
    {/each}
  {/snippet}
</Popover>
