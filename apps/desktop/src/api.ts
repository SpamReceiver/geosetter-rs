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
export type Change = { path: string; lat: number; lon: number; ele: number | null };
export type Saved = { path: string; error: string | null };

export async function pickFolder(): Promise<string | null> {
  return open({ directory: true });
}
export const openFolder = (folder: string) => invoke<Photo[]>('open_folder', { folder });
export const thumbnail = (path: string) => invoke<string | null>('thumbnail', { path });
/** The bytes of a JPEG; empty if the photo has no preview. */
export const preview = (path: string) => invoke<ArrayBuffer>('preview', { path });
/** Every tag of the photo by its ExifTool name, formatted for reading. */
export const metadata = (path: string) => invoke<Record<string, string>>('metadata', { path });
export const save = (changes: Change[]) => invoke<Saved[]>('save', { changes });
