<script lang="ts">
  import { api } from '../api';
  import { app } from '../state.svelte';
  let busy = $state(false);
  async function demo() {
    busy = true;
    try { await api.addAccount('demo'); await app.reload(); await app.refresh(); app.go('brief'); } catch (e) { app.fail(e); } finally { busy = false; }
  }
</script>

<section class="glass">
  <h1>All your mail, in one calm place</h1>
  <p>Connect Gmail and Outlook. Maily tells you what needs you, sets the rest aside, and never throws anything away without asking.</p>
  <div><button class="btn main" onclick={() => app.go('settings')}>Connect an account</button><button class="btn" disabled={busy} onclick={demo}>Look around with made-up mail</button></div>
</section>

<style>
  section { display: grid; align-content: center; justify-items: start; gap: 18px; padding: clamp(28px, 8vw, 110px); }
  h1 { font-size: clamp(30px, 4.4vw, 46px); max-width: 15ch; }
  p { font-size: 16px; max-width: 52ch; line-height: 1.6; color: var(--ink-2); }
  div { display: flex; flex-wrap: wrap; gap: 10px; }
</style>
