// Downloads the official ExifTool, which the packages for Windows and Linux include.
// On Linux, it also collects the Perl of this computer for the AppImage. The deb package uses the installed one.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

const VERSION = '13.71';
const windows = process.platform === 'win32';
// The checksums are listed on https://exiftool.org/checksums-13.71.txt
const [name, archive, SHA256] = windows
  ? [`exiftool-${VERSION}_64`, 'zip', '5f3fbd6803f8e5850aa7c998e3d482b7c3cd6bd2729d642cfa3d7fd85953bd09']
  : [`Image-ExifTool-${VERSION}`, 'tar.gz', '1311af6c025f3bb998a73c874a29df5684e99b2aa2f6c6cac975fa5d287bff85'];

const tauri = join(import.meta.dirname, 'src-tauri');
const target = join(tauri, 'exiftool');

const response = await fetch(`https://sourceforge.net/projects/exiftool/files/${name}.${archive}/download`);
if (!response.ok) throw new Error(`ExifTool ${VERSION}: HTTP ${response.status}. Is this version still offered?`);
const packed = Buffer.from(await response.arrayBuffer());
const hash = createHash('sha256').update(packed).digest('hex');
if (hash !== SHA256) throw new Error(`ExifTool ${VERSION}: checksum is ${hash}, expected ${SHA256}`);

// Within src-tauri, so that the rename stays on one drive.
const temp = mkdtempSync(join(tauri, 'exiftool-'));
try {
  writeFileSync(join(temp, 'archive'), packed);
  // Windows' own tar reads zip files; the one from Git does not.
  const tar = windows ? join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar';
  execFileSync(tar, ['-xf', 'archive'], { cwd: temp });
  rmSync(target, { recursive: true, force: true });
  if (windows) {
    renameSync(join(temp, name), target);
    // "(-k)" makes ExifTool wait for a key press.
    renameSync(join(target, 'exiftool(-k).exe'), join(target, 'exiftool.exe'));
  } else {
    // Without the tests and the manual. README has the licence.
    mkdirSync(target);
    for (const part of ['exiftool', 'lib', 'README']) renameSync(join(temp, name, part), join(target, part));
  }
} finally {
  rmSync(temp, { recursive: true, force: true });
}
console.log(`ExifTool ${VERSION} is in ${target}`);
if (!windows) collectPerl(join(tauri, 'perl'));

/** Not every Linux has a complete Perl, and an AppImage cannot ask for one. */
function collectPerl(target) {
  const ask = (code) => execFileSync('perl', ['-MConfig', '-e', code], { encoding: 'utf8' }).split('\n').filter(Boolean);
  rmSync(target, { recursive: true, force: true });
  mkdirSync(join(target, 'lib'), { recursive: true });
  const [perl] = ask('print $Config{perlpath}');
  copyFileSync(perl, join(target, 'perl'));
  // Debian keeps the most important modules in a folder of their own.
  const modules = ask('print "$_\\n" for grep { m(/perl-base$) } @INC; print "$Config{privlibexp}\\n$Config{archlibexp}\\n"');
  const filter = (from) => !/\.(pod|h|a)$/.test(from) && !['pod', 'CORE', 'CPAN', 'perl5db.pl'].includes(basename(from));
  for (const from of modules) cpSync(from, join(target, 'lib'), { recursive: true, dereference: true, filter });
  // Perl's only library that some systems lack.
  const crypt = execFileSync('ldd', [perl], { encoding: 'utf8' }).match(/=> (\S*\/libcrypt\.so\S*)/)?.[1];
  if (crypt) copyFileSync(crypt, join(target, basename(crypt)));
  for (const [name, doc] of [['perl', 'perl'], ['libcrypt', 'libcrypt1']]) {
    const licence = `/usr/share/doc/${doc}/copyright`;
    if (existsSync(licence)) copyFileSync(licence, join(target, `LICENSE-${name}`));
  }
  writeFileSync(
    join(target, 'exiftool'),
    `#!/bin/sh
# Starts the ExifTool of the AppImage with the Perl of the AppImage.
here=\${0%/*}
export PERL5LIB="$here/lib" LD_LIBRARY_PATH="$here"
exec "$here/perl" "$here/../exiftool/exiftool" "$@"
`,
  );
  chmodSync(join(target, 'exiftool'), 0o755);
  console.log(`Perl is in ${target}`);
}
