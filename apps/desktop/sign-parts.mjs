// Takes the program and the uninstaller out of the installer build, or puts the signed ones in.
// Tauri calls this for every file it would sign (src-tauri/sign.conf.json). It signs nothing itself:
//   SIGN_STEP=collect  copies both to SIGN_DIR/unsigned
//   SIGN_STEP=insert   replaces both with those in SIGN_DIR/signed
import { copyFileSync, mkdirSync } from 'node:fs';
import { basename, join, resolve, sep } from 'node:path';

const APP = 'geosetter-desktop.exe';
const { SIGN_STEP, SIGN_DIR } = process.env;
if (!SIGN_DIR) throw new Error('SIGN_DIR is not set');

const file = resolve(process.argv[2]);
const name = basename(file).toLowerCase();
const others = name.endsWith('.dll') || name.endsWith('-setup.exe') || file.split(sep).includes('exiftool');

if (name === APP || !others) {
  // The installer compiler hands over the uninstaller under a temporary name.
  const part = name === APP ? APP : 'uninstall.exe';
  if (SIGN_STEP === 'collect') {
    mkdirSync(join(SIGN_DIR, 'unsigned'), { recursive: true });
    copyFileSync(file, join(SIGN_DIR, 'unsigned', part));
  } else if (SIGN_STEP === 'insert') {
    copyFileSync(join(SIGN_DIR, 'signed', part), file);
  } else {
    throw new Error(`SIGN_STEP is "${SIGN_STEP}", expected collect or insert`);
  }
  console.log(`${SIGN_STEP}: ${part} (${file})`);
}
