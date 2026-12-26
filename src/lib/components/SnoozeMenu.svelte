<script lang="ts">
  import Clock from '@lucide/svelte/icons/clock';
  import { api } from '../api';
  import { localInput } from '../format';
  import { app } from '../state.svelte';
  import Popover from './Popover.svelte';

  let { ids, done }: { ids: string[]; done?: () => void } = $props();

  function options() {
    const at = (days: number, hour: number) => { const d = new Date(); d.setDate(d.getDate() + days); d.setHours(hour, 0, 0, 0); return d; };
    const now = new Date();
    const toMonday = ((8 - now.getDay()) % 7) || 7;
    return [
      ...(now.getHours() < 17 ? [{ label: 'This evening', at: at(0, 18) }] : []),
      { label: 'Tomorrow morning', at: at(1, 8) },
      { label: 'Next week', at: at(toMonday, 8) },
    ];
  }
  const fmt = new Intl.DateTimeFormat(undefined, { weekday: 'short', hour: 'numeric', minute: '2-digit' });
  let custom = $state(localInput(new Date(Date.now() + 3 * 3600_000)));

  async function set(d: Date, close: () => void) {
    close();
    try {
      const token = await api.snooze(ids, Math.floor(d.getTime() / 1000));
      done?.();
      await app.undoable(token, `Snoozed until ${fmt.format(d)}`);
    } catch (e) { app.fail(e); }
  }
</script>

<Popover label="Snooze" align="end">
  {#snippet icon()}<Clock size={17} />{/snippet}
  {#snippet children(close)}
    {#each options() as o (o.label)}
      <button onclick={() => set(o.at, close)}><span style="flex:1">{o.label}</span><span class="muted">{fmt.format(o.at)}</span></button>
    {/each}
    <div class="own">
      <input class="field" type="datetime-local" aria-label="Snooze until" bind:value={custom} />
      <button class="btn small" onclick={() => custom && set(new Date(custom), close)}>Set</button>
    </div>
  {/snippet}
</Popover>

<style>
  .own { display: flex; gap: 6px; padding: 6px 4px 2px; width: 280px; }
  .own .btn { width: auto; }
  .own .field { height: 30px; font-size: 13px; }
</style>
