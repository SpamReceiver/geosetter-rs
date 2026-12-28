import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';

export type LatLon = [number, number];
export type Photo = {
  path: string;
  name: string;
  taken: string | null;
  /** UTC offset stored in the photo, such as `+02:00`. */
  offset: string | null;
  position: LatLon | null;
  ele: number | null;
  /** Where the camera pointed, in degrees clockwise from north. */
  direction: number | null;
  /** `direction` counts from magnetic instead of true north. */
  magnetic: boolean;
  /** What was photographed. */
  view: LatLon | null;
  /** Horizontal field of view in degrees. */
  fov: number | null;
  error: string | null;
};
export type Aim = { degrees: number; view: LatLon; metres: number };
/** What is null stays as it is in the photo. */
export type Change = { path: string; position: LatLon | null; ele: number | null; direction: Aim | null };
export type Saved = { path: string; error: string | null };

/** Unix seconds, latitude, longitude, altitude. */
export type TrackPoint = [number, number, number, number | null];
export type Shot = { path: string; taken: string | null; zone: string | null };
export type Match = { path: string; time: number | null; position: LatLon | null; ele: number | null };
export type Pass = { time: number; metres: number };

export async function pickFolder(): Promise<string | null> {
  return open({ directory: true });
}
export async function pickTracks(): Promise<string[] | null> {
  const extensions = ['gpx', 'kml', 'json', 'geojson', 'csv'];
  return open({ multiple: true, filters: [{ name: 'GPS tracks', extensions }] });
}
export const openFolder = (folder: string) => invoke<Photo[]>('open_folder', { folder });
export const thumbnail = (path: string) => invoke<string | null>('thumbnail', { path });
export const save = (changes: Change[]) => invoke<Saved[]>('save', { changes });
export const loadTrack = (paths: string[]) => invoke<TrackPoint[]>('load_track', { paths });
export const matchTrack = (shots: Shot[], correction: number, maxGap: number) =>
  invoke<Match[]>('match_track', { shots, correction, maxGap });
export const trackTimeAt = (at: LatLon, near: number, maxGap: number) =>
  invoke<Pass | null>('track_time_at', { at, near, maxGap });
