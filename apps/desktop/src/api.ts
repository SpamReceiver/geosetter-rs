import { t } from './i18n.svelte';
import pages from './pages.json';
import { Channel, invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { confirm, open } from '@tauri-apps/plugin-dialog';

export type LatLon = [number, number];
/** Names of a place, by their fields for saving. A country without regions has no `state`. */
export type Names = { city: string; state: string | null; country: string; countryCode: string };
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
  /** The direction that a RAW file holds itself. It stays, because such files are never written. */
  fixed_direction: number | null;
  /** What was photographed. */
  view: LatLon | null;
  /** Horizontal field of view in degrees. */
  fov: number | null;
  /** Names of places, such as city and country. */
  places: string[];
  /** Those that can be edited. */
  names: Partial<Names>;
  /** There is a location that can be removed. */
  removable: boolean;
  /** A RAW file holds a location itself. It stays, because such files are never written. */
  fixed: boolean;
  error: string | null;
};
/** `rest` is the number of photos left to read after a stop, `interrupted` names files that a cut-off save may have damaged. */
export type Reading = { photos: Photo[]; rest: number; interrupted: string[] };
export type Aim = { degrees: number; view: LatLon; metres: number };
/** What is null stays as it is in the photo. `remove` takes the old location out first, `all` with the names of places, or only the direction.
    `texts` holds new values of editable fields; an empty list removes the field. */
export type Change = { path: string; remove: 'direction' | 'gps' | 'all' | null; position: LatLon | null; ele: number | null; direction: Aim | null; texts: Record<string, string[]> };
/** After a removal, or if place names were written, `photo` is the photo as it is now and `left` names the files that still hold a removed location. */
export type Saved = { path: string; error: string | null; lost: string[]; photo: Photo | null; left: string[] };

/** Unix seconds, latitude, longitude, altitude. */
export type TrackPoint = [number, number, number, number | null];
/** The points of one track file. */
export type Track = { name: string; points: TrackPoint[] };
/** `skipped` tells why files of a folder were left out, `far` counts its tracks from other days than the photos. */
export type Loaded = { tracks: Track[]; skipped: string[]; far: number };
/** `zone` is for times that do not store one. */
export type Columns = { time: string; lat: string; lon: string; ele: string | null; zone: string | null; delimiter: number };
/** The header and first lines of a CSV file, and the columns recognised by their name. */
export type Layout = { names: string[]; rows: string[][]; time: string | null; lat: string | null; lon: string | null; ele: string | null; delimiter: number };
export type Shot = { path: string; taken: string | null; zone: string | null };
export type Match = { path: string; time: number | null; position: LatLon | null; ele: number | null; /** Index of the track; null also between two tracks. */ track: number | null };
export type Pass = { time: number; metres: number };

/** `address` is empty for coordinates; `area` is the south, north, west and east edge. */
export type Place = { name: string; address: string; at: LatLon; area: [number, number, number, number] | null };

/** Photos done so far and photos in total. */
export type Progress = [number, number];
type OnProgress = (progress: Progress) => void;

/** `start` is the folder that the window shows first. */
export async function pickFolder(start?: string): Promise<string | null> {
  return open({ directory: true, defaultPath: start || undefined });
}
const TRACKS = ['gpx', 'kml', 'json', 'geojson', 'csv'];
export async function pickTracks(): Promise<string[] | null> {
  return open({ multiple: true, filters: [{ name: t('GPS tracks'), extensions: TRACKS }] });
}
export const isTrack = (path: string) => TRACKS.includes(path.split('.').at(-1)!.toLowerCase());
/** Files or folders dragged from other programs. `onhover` tells whether they are over the window. */
export const onDrop = (onhover: (over: boolean) => void, ondrop: (paths: string[]) => void) =>
  getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === 'over') return;
    onhover(payload.type === 'enter');
    if (payload.type === 'drop') ondrop(payload.paths);
  });
/** Not `window.confirm`: Tauri replaces it with one that returns a promise, which always counts as yes. */
export const ask = (question: string, okLabel: string) => confirm(question, { title: 'geosetter-rs', kind: 'warning', okLabel, cancelLabel: t('Cancel') });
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
/** What to ask about a CSV file; null if nothing is unclear, and for other files. */
export const unclearCsv = (path: string) => invoke<Layout | null>('unclear_csv', { path });
export const trackFiles = (folder: string) => invoke<string[]>('track_files', { folder });
/** Whether the folder holds tracks but no photos. */
export const onlyTracks = (folder: string) => invoke<boolean>('only_tracks', { folder });
/** `columns` answers `unclearCsv`, by path. With `shots`, files without a track and tracks from other days are left out.
    `stopReading` ends it with null. */
export const loadTracks = (paths: string[], columns: Record<string, Columns> = {}, shots: Shot[] | null = null, onProgress: OnProgress = () => {}) =>
  invoke<Loaded | null>('load_track', { paths, columns, shots, progress: new Channel(onProgress) });
/** `without` holds the indexes of the tracks to leave out. */
export const matchTrack = (shots: Shot[], correction: number, maxGap: number, without: number[]) =>
  invoke<Match[]>('match_track', { shots, correction, maxGap, without });
/** New times and UTC offsets, null where there can be none. `slow` is how many seconds the camera clock was behind.
    With `to`, times are converted from the zone of each shot to that one. */
export const correctTimes = (shots: Shot[], slow: number, to: string | null) =>
  invoke<([string, string | null] | null)[]>('correct_times', { shots, slow, to });
export const trackTimeAt = (at: LatLon, near: number, maxGap: number, without: number[]) =>
  invoke<Pass | null>('track_time_at', { at, near, maxGap, without });
/** Sends `text` to the service, unless it holds coordinates. `language` stays here and picks among the names found. */
export const findPlace = (text: string, service: string, language: string) =>
  invoke<Place[]>('find_place', { text, service, language });
/** The names of the places around each position, the best guess first, none where no place is near. They are part of the app, so nothing is sent. */
export const placeNames = (at: LatLon[], language: string) => invoke<Names[][]>('place_names', { at, language });
export const appVersion = () => getVersion();
export const exiftoolVersion = () => invoke<string>('exiftool_version');
/** The web pages that the app can show in the browser. */
export type Page = keyof typeof pages;
export const openPage = (page: Page) => invoke<void>('open_page', { page });
