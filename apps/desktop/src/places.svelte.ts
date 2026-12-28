/** Places that the user has named. They stay on this computer and are kept between starts. */
import type { LatLon } from './api';

/** The name is unique. `ele` is null if the altitude is unknown. */
export type Favorite = { name: string; at: LatLon; ele: number | null };

const KEY = 'favorites';

/** Takes over only what makes sense, so that a damaged entry does no harm. */
export function restore(json: string | null): Favorite[] {
  let old: unknown;
  try {
    old = JSON.parse(json ?? '[]');
  } catch {
    return [];
  }
  if (!Array.isArray(old)) return [];
  const out = new Map<string, Favorite>();
  for (const f of old) {
    const [lat, lon] = Array.isArray(f?.at) ? f.at : [];
    const valid = Number.isFinite(lat) && Math.abs(lat) <= 90 && Number.isFinite(lon) && Math.abs(lon) <= 180;
    if (!valid || typeof f.name !== 'string' || !f.name.trim()) continue;
    out.set(f.name, { name: f.name, at: [lat, lon], ele: Number.isFinite(f.ele) ? f.ele : null });
  }
  return [...out.values()].sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
}

let list = $state.raw(restore(localStorage.getItem(KEY)));

export const favorites = {
  get list() {
    return list;
  },
  /** Adds a favorite in place of `old` and of any other with its name. */
  put(favorite: Favorite, old = favorite.name) {
    change((all) => [...all.filter((f) => f.name !== old && f.name !== favorite.name), favorite]);
  },
  remove(name: string) {
    change((all) => all.filter((f) => f.name !== name));
  },
};

/** Starts from what is stored, as a second window may have changed it. */
function change(edit: (all: Favorite[]) => Favorite[]) {
  const json = JSON.stringify(edit(restore(localStorage.getItem(KEY))));
  localStorage.setItem(KEY, json);
  list = restore(json);
}
