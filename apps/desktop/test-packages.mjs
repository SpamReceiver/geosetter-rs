// Drives the installed Linux app through its own window: open a folder, place a photo, save, open a link, start again.
// Needs WebKitWebDriver, a screen, and no ExifTool on the PATH.
// node test-packages.mjs <app> <folder with photo.jpg> <screenshot folder>
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const [app, photos, shots] = process.argv.slice(2).map((path) => resolve(path));
const port = 4455;
mkdirSync(shots, { recursive: true });

// Own settings for this run, and a stand-in for the browser that writes down what it gets.
const home = mkdtempSync(join(tmpdir(), 'geosetter-test-'));
const opened = join(home, 'opened');
writeFileSync(join(home, 'xdg-open'), `#!/bin/sh\n{ echo "$1"; env; } > '${opened}.part'\nmv '${opened}.part' '${opened}'\n`, { mode: 0o755 });
const driver = spawn('WebKitWebDriver', [`--port=${port}`], {
  stdio: 'inherit',
  env: {
    ...process.env,
    PATH: `${home}:${process.env.PATH}`,
    XDG_DATA_HOME: join(home, 'data'),
    XDG_CONFIG_HOME: join(home, 'config'),
    LANGUAGE: 'en',
    TAURI_WEBVIEW_AUTOMATION: 'true',
  },
});

async function request(method, path, body) {
  const response = await fetch(`http://127.0.0.1:${port}${path}`, { method, body: body && JSON.stringify(body) });
  const { value } = await response.json();
  if (value?.error) throw new Error(`${value.error}: ${value.message}`);
  return value;
}

async function until(what, check, seconds = 60) {
  let last;
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(300)) {
    try {
      last = await check();
      if (last) return last;
    } catch (e) {
      last = e;
    }
  }
  throw new Error(`timed out: ${what} (${last})`);
}

let session;
const run = (fn, ...args) =>
  request('POST', `${session}/execute/sync`, { script: `return (${fn})(...arguments)`, args });
const shot = async (name) => writeFileSync(join(shots, name), Buffer.from(await request('GET', `${session}/screenshot`), 'base64'));
const click = (text) =>
  until(`button ${text}`, () =>
    run((text) => {
      const b = [...document.querySelectorAll('button')].filter((b) => !b.disabled && b.innerText.trim().startsWith(text)).at(-1);
      b?.click();
      return !!b;
    }, text),
  );
const footer = () => run(() => document.querySelector('footer p')?.innerText);
const listed = () => run(() => document.querySelectorAll('li:not([hidden]) > .photo').length);
const photoListed = async () => {
  if ((await listed()) === 1) return true;
  throw new Error(await footer());
};

async function start() {
  const { sessionId } = await until('window', () =>
    request('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: app } } } }),
  );
  session = `/session/${sessionId}`;
  await until('map', () => run(() => !!document.querySelector('.maplibregl-canvas')));
}

try {
  await start();
  // The dialog for a folder belongs to the system, so drop the folder on the window instead.
  // Again after a while, because the app may not listen yet when its map appears.
  const drop = () =>
    run((path) => {
      window.__TAURI_INTERNALS__.invoke('plugin:event|emit_to', {
        target: { kind: 'Webview', label: 'main' },
        event: 'tauri://drag-drop',
        payload: { paths: [path], position: { x: 9, y: 9 } },
      });
    }, photos);
  await until('photo in the list', async () => {
    await drop();
    return await until('reading', photoListed, 10);
  });
  if (await run(() => document.body.innerText.includes('Unreadable'))) throw new Error('the photo is unreadable');

  // Reported only: a map provider that is down must not stop a build.
  const tiles = await until('map tiles', () =>
    run(() => performance.getEntriesByType('resource').filter((r) => /openfreemap.*pbf/.test(r.name) && r.responseEnd).length), 30,
  ).catch((e) => e.message);
  console.log('map tiles loaded:', tiles);
  await sleep(3000);
  await shot('1-opened.png');

  await run(() => document.querySelector('.photo').click());
  const [x, y] = await run(() => {
    const r = document.querySelector('.canvas').getBoundingClientRect();
    return [Math.round(r.x + r.width / 3), Math.round(r.y + r.height / 3)];
  });
  await request('POST', `${session}/actions`, {
    actions: [{ type: 'pointer', id: 'mouse', actions: [{ type: 'pointerMove', x, y }, { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }] }],
  });
  await click('Assign to 1');
  await click('Review and save');
  await click('Save');
  await until('saved', async () => {
    const text = await footer();
    if (text === '1 saved.') return true;
    throw new Error(text);
  });
  if (!existsSync(join(photos, 'photo.jpg_original'))) throw new Error('the original was not kept');
  await shot('2-saved.png');

  await click('Help');
  await click('About geosetter-rs');
  const about = () => run(() => document.querySelector('dialog dialog')?.innerText ?? '');
  await until('version of ExifTool', async () => /ExifTool\s+\d+\.\d+/.test(await about()));
  console.log((await about()).match(/ExifTool\s+[\d.]+/)[0].replace(/\s+/, ' '));
  await shot('3-about.png');
  await run(() => document.querySelector('dialog dialog a').click());
  await until('link in the browser', () => existsSync(opened));
  const browser = readFileSync(opened, 'utf8');
  if (!browser.startsWith('https://github.com/')) throw new Error(`the browser got ${browser.split('\n')[0]}`);
  const image = browser.match(/^APPDIR=(.+)$/m)?.[1];
  const own = browser.split('\n').filter((line) => image && line.includes(image) && !/^(APPDIR|OLDPWD|PWD)=/.test(line));
  if (own.length) throw new Error(`the browser got files of the AppImage: ${own}`);

  await request('DELETE', session);
  await sleep(2000);
  await start();
  await until('last folder', photoListed);
  await click('Only without location');
  await until('the photo has its position', async () => (await listed()) === 0);
  await shot('4-restarted.png');
  await request('DELETE', session);
} catch (e) {
  if (session) await shot('failed.png').catch(() => {});
  throw e;
} finally {
  driver.kill();
}
