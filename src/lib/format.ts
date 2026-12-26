import type { Person } from './api';

export const nameOf = (p: Person) => p.name || p.email || 'Unknown sender';

const time = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: 'short' });
const day = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' });
const dayYear = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
const longDay = new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long' });

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
const daysApart = (a: Date, b: Date) => Math.round((startOfDay(a) - startOfDay(b)) / 86_400_000);

/** Short date for lists: time today, weekday this week, then the date. */
export function shortDate(seconds: number): string {
  const d = new Date(seconds * 1000);
  const now = new Date();
  const ago = daysApart(now, d);
  if (ago === 0) return time.format(d);
  if (ago === 1) return 'Yesterday';
  if (ago > 1 && ago < 7) return weekday.format(d);
  return (d.getFullYear() === now.getFullYear() ? day : dayYear).format(d);
}

export const fullDate = (seconds: number) => {
  const d = new Date(seconds * 1000);
  return `${dayYear.format(d)}, ${time.format(d)}`;
};

export const clock = (seconds: number) => time.format(new Date(seconds * 1000));

export function dayName(seconds: number): string {
  const d = new Date(seconds * 1000);
  const ahead = daysApart(d, new Date());
  if (ahead === 0) return 'Today';
  if (ahead === 1) return 'Tomorrow';
  return longDay.format(d);
}

export function size(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  if (bytes < 1_000_000) return `${Math.round(bytes / 1000)} KB`;
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

export function greeting(hour = new Date().getHours()): string {
  if (hour < 5) return 'Good night';
  if (hour < 12) return 'Good morning';
  if (hour < 18) return 'Good afternoon';
  return 'Good evening';
}

/** Value for a datetime-local input in local time. */
export function localInput(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}
