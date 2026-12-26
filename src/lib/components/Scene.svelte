<script lang="ts">
  // The view behind the glass. The sun or moon stands where the hour puts it.
  let { dark, hue, strength }: { dark: boolean; hue: number; strength: number } = $props();
  let hour = $state(new Date().getHours() + new Date().getMinutes() / 60);
  $effect(() => {
    const t = setInterval(() => (hour = new Date().getHours() + new Date().getMinutes() / 60), 600_000);
    return () => clearInterval(t);
  });
  // Day runs 6 to 18 across the sky, night 18 to 6.
  const along = $derived((((dark ? hour - 18 : hour - 6) + 24) % 24) / 12);
  const x = $derived(160 + Math.min(1, Math.max(0, along)) * 1280);
  const y = $derived(430 - Math.sin(Math.min(1, Math.max(0, along)) * Math.PI) * 300);
</script>

<svg class="scene" style:filter={hue === 5 && strength === 1 ? undefined : `hue-rotate(${hue - 5}deg) saturate(${strength})`} viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      {#if dark}
        <stop offset="0" stop-color="#241a38" /><stop offset=".45" stop-color="#5a3558" /><stop offset=".75" stop-color="#a5566a" /><stop offset="1" stop-color="#d98468" />
      {:else}
        <stop offset="0" stop-color="#f0b9ac" /><stop offset=".45" stop-color="#f8cfae" /><stop offset="1" stop-color="#ffe9c9" />
      {/if}
    </linearGradient>
    <radialGradient id="glow">
      <stop offset="0" stop-color={dark ? '#ffe3b8' : '#fff6d8'} stop-opacity=".85" /><stop offset="1" stop-color={dark ? '#ffb27a' : '#ffe2a8'} stop-opacity="0" />
    </radialGradient>
  </defs>
  <rect width="1600" height="1000" fill="url(#sky)" />
  <circle cx={x} cy={y} r="330" fill="url(#glow)" opacity={dark ? 0.4 : 0.9} />
  <circle cx={x} cy={y} r={dark ? 46 : 62} fill={dark ? '#ffeccd' : '#fffaf0'} />
  <path d="M0 610 C220 500 420 560 640 600 S1080 480 1300 540 1500 600 1600 560 V1000 H0Z" fill={dark ? '#7a4260' : '#eba68f'} />
  <path d="M0 720 C260 620 470 740 760 690 S1240 620 1600 720 V1000 H0Z" fill={dark ? '#553150' : '#d3807f'} />
  <path d="M0 850 C300 760 620 850 900 810 S1380 770 1600 850 V1000 H0Z" fill={dark ? '#382340' : '#a95c70'} />
</svg>

<style>
  .scene { position: fixed; inset: 0; width: 100%; height: 100%; z-index: -1; }
</style>
