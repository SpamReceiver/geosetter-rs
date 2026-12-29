import { LngLat, MercatorCoordinate } from 'maplibre-gl';
import type { Aim, LatLon } from './api';
import { t } from './i18n.svelte';

type Ground = [lon: number, lat: number];

/** A 50 mm lens on a 36 mm wide sensor, for photos that do not tell. */
const USUAL_FOV = 39.6;
/** Length on screen of a cone whose view point is unknown. */
const USUAL_LENGTH = 110;

const rad = (degrees: number) => (degrees * Math.PI) / 180;
const mercator = ([lat, lon]: LatLon) => MercatorCoordinate.fromLngLat([lon, lat]);
const metres = (a: LatLon, b: LatLon) => new LngLat(a[1], a[0]).distanceTo(new LngLat(b[1], b[0]));

/** The view point as map coordinates, on the near side of the date line. */
function near(from: MercatorCoordinate, view: LatLon) {
  const to = mercator(view);
  return { x: to.x - Math.round(to.x - from.x), y: to.y };
}

/** Direction and distance from a camera to what it shows, or null if they are closer than `least` metres. */
export function aim(from: LatLon, view: LatLon, least = 1): Aim | null {
  const distance = metres(from, view);
  if (distance < least) return null;
  const [a, b, turn] = [rad(from[0]), rad(view[0]), rad(view[1] - from[1])];
  const angle = Math.atan2(
    Math.sin(turn) * Math.cos(b),
    Math.cos(a) * Math.sin(b) - Math.sin(a) * Math.cos(b) * Math.cos(turn),
  );
  return { degrees: ((angle * 180) / Math.PI + 360) % 360, view, metres: distance };
}

/** The outline of what a camera sees. It ends at the view point, if there is one. */
export function cone(from: LatLon, degrees: number, view: LatLon | null, fov: number | null, zoom: number): Ground[] {
  const start = mercator(from);
  let length = USUAL_LENGTH / (512 * 2 ** zoom);
  if (view) {
    const end = near(start, view);
    length = Math.hypot(end.x - start.x, end.y - start.y);
  }
  const width = Math.min(fov ?? USUAL_FOV, 359);
  const steps = Math.ceil(width / 5);
  const ring = [start];
  for (let i = 0; i <= steps; i++) {
    const angle = rad(degrees - width / 2 + (width * i) / steps);
    ring.push(new MercatorCoordinate(start.x + length * Math.sin(angle), start.y - length * Math.cos(angle)));
  }
  ring.push(start);
  return ring.map((p) => p.toLngLat().toArray());
}

/** The point closest to `view` that lies straight ahead of the camera. */
export function ahead(from: LatLon, degrees: number, view: LatLon): LatLon {
  const start = mercator(from);
  const end = near(start, view);
  const [x, y] = [Math.sin(rad(degrees)), -Math.cos(rad(degrees))];
  const length = Math.max((end.x - start.x) * x + (end.y - start.y) * y, 0);
  const p = new MercatorCoordinate(start.x + length * x, start.y + length * y).toLngLat().wrap();
  return [p.lat, p.lng];
}

const COMPASS = ['north', 'northeast', 'east', 'southeast', 'south', 'southwest', 'west', 'northwest'] as const;

export function formatDirection(degrees: number | null, magnetic: boolean) {
  if (degrees === null) return t('Not set');
  return `${Math.round(degrees) % 360}° ${t(COMPASS[Math.round(degrees / 45) % 8])}${magnetic ? ` (${t('magnetic')})` : ''}`;
}
