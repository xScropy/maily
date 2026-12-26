<script lang="ts">
  // Shows one email body. The frame cannot run scripts; this component only reads its height
  // and handles clicks on links from the outside.
  import { api } from '../api';
  import { app } from '../state.svelte';

  // `wary` keeps pictures hidden until asked, for mail that looks like trash or a fake.
  let { id, wary }: { id: string; wary: boolean } = $props();
  let html = $state('');
  let images = $state(false);
  let remote = $state(false);
  let height = $state(80);
  // Safari's engine, used on macOS and Linux, ignores our click handling in a frame without this
  // permission. Nothing in the email can use it: the cleaner removes scripts and the page's own
  // policy forbids them.
  const sandbox = app.platform === 'windows' ? 'allow-same-origin' : 'allow-same-origin allow-scripts';
  let hovered = $state('');
  let doubt = $state<{ url: string; shown: string } | null>(null);
  let watcher: ResizeObserver | undefined;

  async function load(withImages: boolean) {
    try {
      const b = await api.body(id, withImages, false);
      html = b.html;
      remote = b.hasRemoteImages;
      images = withImages;
      if (b.hasInlineImages) html = (await api.body(id, withImages, true)).html;
    } catch (e) { app.fail(e); }
  }
  $effect(() => {
    const show = app.settings.showPictures && !wary;
    void load(show);
    return () => watcher?.disconnect();
  });

  const host = (s: string) => { try { return new URL(/^https?:/i.test(s) ? s : `https://${s}`).hostname.replace(/^www\./, ''); } catch { return ''; } };

  function ready(e: Event) {
    const doc = (e.currentTarget as HTMLIFrameElement).contentDocument;
    if (!doc?.body) return;
    const fit = () => (height = Math.min(30000, Math.max(60, doc.body.scrollHeight)));
    watcher?.disconnect();
    watcher = new ResizeObserver(fit);
    watcher.observe(doc.body);
    fit();
    const link = (ev: Event) => (ev.target as Element | null)?.closest?.('a[href]') as HTMLAnchorElement | null;
    doc.addEventListener('mouseover', (ev) => (hovered = link(ev)?.href ?? ''));
    doc.addEventListener('mouseleave', () => (hovered = ''));
    for (const kind of ['click', 'auxclick'] as const) {
      doc.addEventListener(kind, (ev) => {
        const a = link(ev);
        if (!a) return;
        ev.preventDefault();
        if ((ev as MouseEvent).button !== 2) follow(a.href, a.textContent?.trim() ?? '');
      });
    }
    // Shortcuts keep working after a click inside the message.
    doc.addEventListener('keydown', (ev) => {
      if (!ev.ctrlKey && !ev.metaKey) window.dispatchEvent(new KeyboardEvent('keydown', { key: ev.key, shiftKey: ev.shiftKey }));
    });
  }

  function follow(url: string, shown: string) {
    if (url.startsWith('mailto:')) {
      const u = new URL(url);
      return app.compose({ to: decodeURIComponent(u.pathname), subject: u.searchParams.get('subject') ?? '', body: u.searchParams.get('body') ?? '' });
    }
    if (url.startsWith('https://meet.google.com/')) return void api.join(url).catch((e) => app.fail(e));
    // The text names one site and the link goes to another: a common trick.
    const claimed = /^(https?:\/\/)?([\w-]+\.)+[a-z]{2,}(\/\S*)?$/i.test(shown) ? host(shown) : '';
    const real = host(url);
    if (claimed && claimed !== real && !real.endsWith(`.${claimed}`)) return void (doubt = { url, shown });
    go(url);
  }
  const go = (url: string) => { doubt = null; void api.openLink(url).catch((e) => app.fail(e)); };
</script>

{#if remote && !images}
  <div class="note"><span>{wary ? "Pictures are hidden because this email looks like junk or isn't verified." : 'Pictures from the internet are hidden.'}</span><button class="btn small" onclick={() => load(true)}>Show pictures</button></div>
{/if}
{#if doubt}
  <div class="note bad" role="alert">
    <span>This link says <b class="selectable">{doubt.shown}</b> but goes to <b class="selectable">{host(doubt.url)}</b>.</span>
    <button class="btn small" onclick={() => (doubt = null)}>Don't open</button><button class="btn small" onclick={() => doubt && go(doubt.url)}>Open anyway</button>
  </div>
{/if}
<iframe title="Email" {sandbox} srcdoc={html} style:height="{height}px" onload={ready}></iframe>
{#if hovered}<div class="where clip">{hovered}</div>{/if}

<style>
  iframe { display: block; width: 100%; border: 0; border-radius: var(--radius-m); background: #fffdfa; }
  .note { display: flex; align-items: center; gap: 10px; margin-bottom: 8px; padding: 8px 8px 8px 14px; border-radius: var(--radius-m); background: var(--raised); font-size: 13px; color: var(--ink-2); }
  .note span { flex: 1; }
  .bad { color: var(--bad); box-shadow: inset 0 0 0 1px currentColor; }
  .where { position: fixed; z-index: 40; bottom: 14px; inset-inline-end: 20px; max-width: 60vw; padding: 4px 11px; border-radius: 8px; background: #35212d; color: #fdeee5; font-size: 12.5px; }
</style>
