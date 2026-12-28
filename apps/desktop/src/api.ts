import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';

export type LatLon = [number, number];
export type Photo = {
  path: string;
  name: string;
  taken: string | null;
  position: LatLon | null;
  ele: number | null;
  error: string | null;
};
/** `ratio` is width / height of the photo itself, which can differ from the preview's. */
export type Thumbnail = { jpeg: string; ratio: number | null };
export type Change = { path: string; lat: number; lon: number; ele: number | null };
export type Saved = { path: string; error: string | null };

export async function pickFolder(): Promise<string | null> {
  return open({ directory: true });
}
export const openFolder = (folder: string) => invoke<Photo[]>('open_folder', { folder });
export const thumbnail = (path: string) => invoke<Thumbnail | null>('thumbnail', { path });
export const save = (changes: Change[]) => invoke<Saved[]>('save', { changes });
