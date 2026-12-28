// Downloads the official ExifTool for Windows, which the installer includes.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const VERSION = '13.71';
// From https://exiftool.org/checksums-13.71.txt
const SHA256 = '5f3fbd6803f8e5850aa7c998e3d482b7c3cd6bd2729d642cfa3d7fd85953bd09';

const name = `exiftool-${VERSION}_64`;
const tauri = join(import.meta.dirname, 'src-tauri');
const target = join(tauri, 'exiftool');

const response = await fetch(`https://sourceforge.net/projects/exiftool/files/${name}.zip/download`);
if (!response.ok) throw new Error(`ExifTool ${VERSION}: HTTP ${response.status}. Is this version still offered?`);
const zip = Buffer.from(await response.arrayBuffer());
const hash = createHash('sha256').update(zip).digest('hex');
if (hash !== SHA256) throw new Error(`ExifTool ${VERSION}: checksum is ${hash}, expected ${SHA256}`);

// Within src-tauri, so that the rename stays on one drive.
const temp = mkdtempSync(join(tauri, 'exiftool-'));
try {
  writeFileSync(join(temp, 'exiftool.zip'), zip);
  // Windows' own tar reads zip files; the one from Git does not.
  execFileSync(join(process.env.SystemRoot, 'System32', 'tar.exe'), ['-xf', 'exiftool.zip'], { cwd: temp });
  rmSync(target, { recursive: true, force: true });
  renameSync(join(temp, name), target);
  // "(-k)" makes ExifTool wait for a key press.
  renameSync(join(target, 'exiftool(-k).exe'), join(target, 'exiftool.exe'));
} finally {
  rmSync(temp, { recursive: true, force: true });
}
console.log(`ExifTool ${VERSION} is in ${target}`);
