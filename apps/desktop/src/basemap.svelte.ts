import type { ExpressionSpecification, StyleSpecification } from 'maplibre-gl';
import type { Text } from './i18n.svelte';

/** The background of the maps. Kept between starts. */
type Style = { id: string; name: Text; note: Text; source: string | StyleSpecification };
/** An own map: the address of a MapLibre style or of tile pictures with {z}, {x} and {y}. */
export type Own = { address: string; credit: string };

const KEY = 'basemap';
const OSM = '<a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> contributors';

const pictures = (url: string, attribution: string, maxzoom?: number): StyleSpecification => ({
  version: 8,
  sources: { tiles: { type: 'raster', tiles: [url], tileSize: 256, attribution, ...(maxzoom && { maxzoom }) } },
  layers: [{ id: 'tiles', type: 'raster', source: 'tiles' }],
});

// Only services that allow use in an app like this one, need no key and get the credit they ask for.
// The OpenFreeMap styles bring theirs along.
export const styles: Style[] = [
  { id: 'liberty', name: 'Streets', note: 'OpenFreeMap', source: 'https://tiles.openfreemap.org/styles/liberty' },
  { id: 'bright', name: 'Streets, bright', note: 'OpenFreeMap', source: 'https://tiles.openfreemap.org/styles/bright' },
  { id: 'positron', name: 'Light', note: 'OpenFreeMap', source: 'https://tiles.openfreemap.org/styles/positron' },
  { id: 'dark', name: 'Dark', note: 'OpenFreeMap', source: 'https://tiles.openfreemap.org/styles/dark' },
  {
    id: 'topo',
    name: 'Topographic',
    note: 'OpenTopoMap, with contour lines',
    source: pictures(
      'https://tile.opentopomap.org/{z}/{x}/{y}.png',
      `Map data: © ${OSM}, SRTM | Map style: © <a href="https://opentopomap.org">OpenTopoMap</a> (<a href="https://creativecommons.org/licenses/by-sa/3.0/">CC-BY-SA</a>)`,
      17,
    ),
  },
  {
    id: 'satellite',
    name: 'Satellite',
    note: 'EOxCloudless 2025, 10 m per pixel, only for non-commercial use',
    source: pictures(
      'https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless-2025_3857/default/GoogleMapsCompatible/{z}/{y}/{x}.jpg',
      '<a href="https://cloudless.eox.at">EOxCloudless https://cloudless.eox.at</a> by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2025), <a href="https://creativecommons.org/licenses/by-nc-sa/4.0/">CC BY-NC-SA 4.0</a>',
      14,
    ),
  },
];

/**
 * The text of a map label in a language, or as the place itself writes it where the map has no such name.
 * Names in another script are added, so that they can be compared with signs on the spot.
 */
export const label = (language: string, separator: string): ExpressionSpecification => [
  'case',
  ['has', 'name:nonlatin'],
  ['concat', ['coalesce', ['get', `name:${language}`], ['get', 'name:latin']], separator, ['get', 'name:nonlatin']],
  ['coalesce', ['get', `name:${language}`], ['get', 'name']],
];

/** Says what is wrong with the address of an own map, or nothing. */
export function problem(address: string): Text | '' {
  if (!/^https:\/\/[^/\s]+\S*$/.test(address)) return 'Enter an address that starts with https://.';
  if (/[{}]/.test(address) && !['{z}', '{x}', '{y}'].every((part) => address.includes(part)))
    return 'The address of map tiles needs {z}, {x} and {y}.';
  return '';
}

/** Takes over only what still makes sense, so that a damaged or older entry does no harm. */
export function restore(json: string | null): { id: string; own: Own } {
  let old;
  try {
    old = JSON.parse(json ?? '{}') ?? {};
  } catch {
    old = {};
  }
  const text = (value: unknown) => (typeof value === 'string' ? value : '');
  const own = { address: text(old.own?.address), credit: text(old.own?.credit) };
  const known = old.id === 'own' ? !problem(own.address) : styles.some((s) => s.id === old.id);
  return { id: known ? old.id : styles[0].id, own };
}

let choice = $state.raw(restore(localStorage.getItem(KEY)));

export const basemap = {
  get id() {
    return choice.id;
  },
  get own() {
    return choice.own;
  },
  /** What MapLibre shows. A new choice loads the map again, even if it is the same one. */
  get source() {
    const { id, own } = choice;
    if (id !== 'own') return styles.find((s) => s.id === id)!.source;
    if (!own.address.includes('{z}')) return own.address;
    const credit = own.credit.replace(/&/g, '&amp;').replace(/</g, '&lt;');
    // Many lists of map servers use these two parts of the Leaflet library.
    return pictures(own.address.replaceAll('{s}', 'a').replaceAll('{r}', ''), credit);
  },
  choose(id: string, own: Own) {
    choice = { id, own };
    localStorage.setItem(KEY, JSON.stringify(choice));
  },
};
