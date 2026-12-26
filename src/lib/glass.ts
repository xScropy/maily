// Glass colours: a hue on the oklch wheel, and how strongly it colours the glass.
export const tints: { id: string; label: string; hue: number; strength: number }[] = [
  { id: 'dusk', label: 'Dusk', hue: 5, strength: 1 },
  { id: 'red', label: 'Red', hue: 25, strength: 1.5 },
  { id: 'amber', label: 'Amber', hue: 70, strength: 1.2 },
  { id: 'green', label: 'Green', hue: 155, strength: 1.2 },
  { id: 'blue', label: 'Blue', hue: 250, strength: 1.3 },
  { id: 'violet', label: 'Violet', hue: 300, strength: 1.2 },
  { id: 'clear', label: 'Clear', hue: 5, strength: 0.12 },
];

/** A preset, or "h:200" for a hue of your own. */
export function tintOf(value: string): { hue: number; strength: number } {
  const own = /^h:(\d{1,3})$/.exec(value);
  if (own) return { hue: Math.min(360, +own[1]), strength: 1.25 };
  return tints.find((t) => t.id === value) ?? tints[0];
}
