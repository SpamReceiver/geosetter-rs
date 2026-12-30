import { DETAILS, type Detail } from './details';
import { FIELDS } from './fields';

/** The areas next to the map: where they are, how large, and what they and the photo list show. Kept between starts. */
export type Area = 'preview' | 'metadata';
export type Dock = 'right' | 'bottom';

const KEY = 'areas';

function start() {
  return {
    /** From top to bottom or from left to right. */
    order: ['preview', 'metadata'] as Area[],
    shown: { preview: true, metadata: true },
    dock: { preview: 'right', metadata: 'right' } as Record<Area, Dock>,
    /** Width of the right dock and height of the bottom one, in pixels. */
    size: { right: 300, bottom: 220 },
    /** Part of a dock that the first of two areas takes, in percent. */
    share: 45,
    /** What stands under each photo in the list. */
    details: ['name', 'date', 'city', 'country'] as Detail[],
    fields: [
      '@name', '@taken', '@offset', '@position', '@altitude', '@direction',
      'Title', 'Description', 'Keywords', 'Artist', 'Copyright', 'City', 'State', 'Country',
      'Model', 'LensID', 'ExposureTime', 'FNumber', 'ISO', 'FocalLength', 'ImageSize',
    ],
  };
}

/** Takes over only what still makes sense, so that a damaged or older entry does no harm. */
export function restore(json: string | null) {
  const out = start();
  let old;
  try {
    old = JSON.parse(json ?? '{}') ?? {};
  } catch {
    return out;
  }
  if (old.order?.[0] === 'metadata') out.order.reverse();
  for (const area of ['preview', 'metadata'] as const) {
    if (typeof old.shown?.[area] === 'boolean') out.shown[area] = old.shown[area];
    if (['right', 'bottom'].includes(old.dock?.[area])) out.dock[area] = old.dock[area];
  }
  for (const dock of ['right', 'bottom'] as const) {
    if (Number.isFinite(old.size?.[dock])) out.size[dock] = old.size[dock];
  }
  if (Number.isFinite(old.share)) out.share = old.share;
  if (Array.isArray(old.details)) out.details = DETAILS.map((d) => d.id).filter((id) => old.details.includes(id));
  if (Array.isArray(old.fields)) {
    // A tag chosen earlier may be part of a field now, such as Province-State of Region.
    const field = (tag: string) => FIELDS.find((f) => f.id === tag || f.tags?.includes(tag))?.id ?? tag;
    out.fields = [...new Set<string>(old.fields.filter((f: unknown) => typeof f === 'string').map(field))];
  }
  return out;
}

export const layout = $state(restore(localStorage.getItem(KEY)));

$effect.root(() => {
  $effect(() => localStorage.setItem(KEY, JSON.stringify(layout)));
});

export const defaults = start;
