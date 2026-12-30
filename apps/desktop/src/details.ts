import type { Shown } from './Areas.svelte';
import { formatDirection } from './geo';
import type { Text } from './i18n.svelte';

/** What the photo list can show under each photo, in this order. All of it is known once the folder is read. */
export const DETAILS = [
  { id: 'name', label: 'File name' },
  { id: 'date', label: 'Date taken' },
  { id: 'time', label: 'Time taken' },
  { id: 'city', label: 'City' },
  { id: 'state', label: 'Region' },
  { id: 'country', label: 'Country' },
  { id: 'position', label: 'Position' },
  { id: 'altitude', label: 'Altitude' },
  { id: 'direction', label: 'Direction' },
] as const satisfies { id: string; label: Text }[];
export type Detail = (typeof DETAILS)[number]['id'];

type Place = 'city' | 'state' | 'country' | 'countryCode';

/** The name of a place with unsaved changes. */
const placeName = (p: Shown, id: Place) => p.texts[id]?.now ?? p.names[id] ?? '';

export const hasPlaceName = (p: Shown) => (['city', 'state', 'country', 'countryCode'] as const).some((id) => placeName(p, id));

/** The chosen details that the photo has, as lines. The file name is not among them. */
export function lines(p: Shown, chosen: Detail[]) {
  const [date = '', time = ''] = (p.taken ?? '').split(' ');
  const has = (id: Detail, text: string) => (chosen.includes(id) ? text : '');
  const join = (parts: string[], separator: string) => parts.filter(Boolean).join(separator);
  return [
    join([has('date', date.replaceAll(':', '-')), has('time', time.slice(0, 5))], ' '),
    join((['city', 'state', 'country'] as const).map((id) => has(id, placeName(p, id))), ', '),
    has('position', p.at ? p.at.map((n) => n.toFixed(5)).join(', ') : ''),
    has('altitude', p.ele === null ? '' : `${Math.round(p.ele)} m`),
    has('direction', p.direction === null ? '' : formatDirection(p.direction, p.magnetic)),
  ].filter(Boolean);
}
