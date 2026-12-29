import { Channel, invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { confirm, open } from '@tauri-apps/plugin-dialog';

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
  /** Names of places, such as city and country. */
  places: string[];
  /** There is a location that can be removed. */
  removable: boolean;
  /** A RAW file holds a location itself. It stays, because such files are never written. */
  fixed: boolean;
  error: string | null;
};
/** `rest` is the number of photos left to read after a stop, `interrupted` names files that a cut-off save may have damaged. */
export type Reading = { photos: Photo[]; rest: number; interrupted: string[] };
export type Aim = { degrees: number; view: LatLon; metres: number };
/** What is null stays as it is in the photo. `remove` takes the old location out first, `all` with the names of places.
    `texts` holds new values of editable fields; an empty list removes the field. */
export type Change = { path: string; remove: 'gps' | 'all' | null; position: LatLon | null; ele: number | null; direction: Aim | null; texts: Record<string, string[]> };
/** After a removal, `photo` is the photo as it is now and `left` names the files that still hold the location. */
export type Saved = { path: string; error: string | null; lost: string[]; photo: Photo | null; left: string[] };

/** Unix seconds, latitude, longitude, altitude. */
export type TrackPoint = [number, number, number, number | null];
export type Shot = { path: string; taken: string | null; zone: string | null };
export type Match = { path: string; time: number | null; position: LatLon | null; ele: number | null };
export type Pass = { time: number; metres: number };

/** `address` is empty for coordinates; `area` is the south, north, west and east edge. */
export type Place = { name: string; address: string; at: LatLon; area: [number, number, number, number] | null };

/** Photos done so far and photos in total. */
export type Progress = [number, number];
type OnProgress = (progress: Progress) => void;

export async function pickFolder(): Promise<string | null> {
  return open({ directory: true });
}
export async function pickTracks(): Promise<string[] | null> {
  const extensions = ['gpx', 'kml', 'json', 'geojson', 'csv'];
  return open({ multiple: true, filters: [{ name: 'GPS tracks', extensions }] });
}
/** Not `window.confirm`: Tauri replaces it with one that returns a promise, which always counts as yes. */
export const ask = (question: string, okLabel: string) => confirm(question, { title: 'geosetter-rs', kind: 'warning', okLabel });
/** Closing the window waits for `mayExit` and is called off if that says no. */
export const beforeExit = (mayExit: () => Promise<boolean>) =>
  getCurrentWindow().onCloseRequested(async (event) => {
    if (!(await mayExit())) event.preventDefault();
  });
export const folderReady = (folder: string) => invoke<boolean>('folder_ready', { folder });
export const openFolder = (folder: string, onProgress: OnProgress) =>
  invoke<Reading>('open_folder', { folder, progress: new Channel(onProgress) });
/** Reads on where the reading was stopped. */
export const readRest = (onProgress: OnProgress) => invoke<Reading>('read_rest', { progress: new Channel(onProgress) });
/** `openFolder` or `readRest` then ends after the photo that it is reading. */
export const stopReading = () => invoke<void>('stop_reading');
export const thumbnail = (path: string) => invoke<string | null>('thumbnail', { path });
/** The bytes of a JPEG; empty if the photo has no preview. */
export const preview = (path: string) => invoke<ArrayBuffer>('preview', { path });
/** Shows the photo in the photo window. */
export const showPhoto = (path: string) => invoke<void>('show_photo', { path });
/** For the photo window: the name of its photo, and the bytes of a JPEG in the best quality there is. */
export const viewedName = () => invoke<string>('viewed_name');
export const viewedPhoto = () => invoke<ArrayBuffer>('viewed_photo');
/** The values of every tag of the photo by its ExifTool name, formatted for reading. */
export const metadata = (path: string) => invoke<Record<string, string[]>>('metadata', { path });
export const save = (changes: Change[], onProgress: OnProgress) =>
  invoke<Saved[]>('save', { changes, progress: new Channel(onProgress) });
export const loadTrack = (paths: string[]) => invoke<TrackPoint[]>('load_track', { paths });
export const matchTrack = (shots: Shot[], correction: number, maxGap: number) =>
  invoke<Match[]>('match_track', { shots, correction, maxGap });
export const trackTimeAt = (at: LatLon, near: number, maxGap: number) =>
  invoke<Pass | null>('track_time_at', { at, near, maxGap });
/** Sends `text` to the service, unless it holds coordinates. `language` stays here and picks among the names found. */
export const findPlace = (text: string, service: string, language: string) =>
  invoke<Place[]>('find_place', { text, service, language });
