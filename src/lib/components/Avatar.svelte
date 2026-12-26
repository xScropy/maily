<script lang="ts">
  let { name, seed, size = 36 }: { name: string; seed: string; size?: number } = $props();
  const hues = ['#a34e6c', '#a5642a', '#4d7a66', '#5b69ab', '#8b589a', '#3f7d90', '#a14a43'];
  const color = $derived(hues[[...seed].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % hues.length]);
  const letter = $derived(([...name.replace(/^[^\p{L}\p{N}]+/u, '')][0] ?? '?').toUpperCase());
</script>

<span class="a" style:background={color} style:width="{size}px" style:height="{size}px" style:font-size="{size * 0.42}px" aria-hidden="true">{letter}</span>

<style>
  .a { display: grid; place-items: center; border-radius: 34%; color: #fff; font-weight: 500; flex: none; }
</style>
