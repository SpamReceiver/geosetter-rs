// Drives the installed Windows app through its own window: open a folder, place a photo, open it in its own window, save, start again.
// node test-installed.mjs <geosetter-desktop.exe> <folder with photo.jpg> <screenshot folder>
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const [exe, photos, shots] = process.argv.slice(2);
const port = 9222;
mkdirSync(shots, { recursive: true });

const start = () =>
  spawn(exe, {
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
  });
let app = start();

async function until(what, check, seconds = 60) {
  let last;
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(500)) {
    if (app.exitCode !== null) throw new Error(`the app ended with code ${app.exitCode}`);
    try {
      last = await check();
      if (last) return last;
    } catch (e) {
      last = e;
    }
  }
  throw new Error(`timed out: ${what} (${last})`);
}

let socket;
let id = 0;
const waiting = new Map();

const pages = async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter((t) => t.type === 'page');
const isViewer = (page) => page.url.endsWith('/photo.html');

async function connect(viewer = false) {
  const page = await until('window', async () => (await pages()).find((p) => isViewer(p) === viewer));
  socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, fail) => ((socket.onopen = ok), (socket.onerror = fail)));
  waiting.clear();
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.method) console.log('page:', JSON.stringify(m.params).slice(0, 400));
    const answer = waiting.get(m.id);
    waiting.delete(m.id);
    if (typeof answer === 'function') answer(m);
  };
}

// Closes the main window as a person would. `taskkill` would pick either window.
function closeMainWindow() {
  execFileSync('powershell', ['-NoProfile', '-Command', `
    $api = Add-Type -PassThru -Name Api -Namespace Test -MemberDefinition '
      [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string title);
      [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);'
    $window = $api::FindWindow([NullString]::Value, 'geosetter-rs')
    if ($window -eq [IntPtr]::Zero) { throw 'no main window' }
    if (-not $api::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'cannot close the main window' }
  `], { stdio: 'inherit' });
}

try {
  const send = async (method, params = {}) => {
    const m = await new Promise((ok) => {
      waiting.set(++id, ok);
      socket.send(JSON.stringify({ id, method, params }));
    });
    if (m.error) throw new Error(m.error.message);
    return m.result;
  };
  const value = (r) => {
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
    return r.result.value;
  };
  const run = async (expression) =>
    value(await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }));
  // Runs a function in the page. Its arguments are sent as data, not written into the code.
  const call = async (fn, ...args) => {
    const { result } = await send('Runtime.evaluate', { expression: 'globalThis' });
    return value(await send('Runtime.callFunctionOn', {
      objectId: result.objectId,
      functionDeclaration: String(fn),
      arguments: args.map((value) => ({ value })),
      awaitPromise: true,
      returnByValue: true,
    }));
  };
  const shot = async (name) =>
    writeFileSync(join(shots, name), Buffer.from((await send('Page.captureScreenshot')).data, 'base64'));
  const click = (text) =>
    until(`button ${text}`, () =>
      call((text) => {
        const b = [...document.querySelectorAll('button')].filter((b) => !b.disabled && b.innerText.trim().startsWith(text)).at(-1);
        b?.click();
        return !!b;
      }, text),
    );
  const footer = () => run(`document.querySelector('footer p')?.innerText`);

  await connect();
  await send('Log.enable');
  await until('interface', () => run(`!!document.querySelector('.canvas')`));
  // The dialogs belong to Windows, so answer them here: the folder, and Cancel to every question. Everything else is the real app.
  await call((folder) => {
    const real = window.fetch;
    const answer = (value) =>
      Promise.resolve(new Response(JSON.stringify(value), { headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' } }));
    window.questions = 0;
    window.fetch = (url, ...rest) => {
      const command = decodeURIComponent(String(url?.url ?? url));
      if (command.includes('plugin:dialog|open')) return answer(folder);
      if (!command.includes('plugin:dialog|message')) return real(url, ...rest);
      window.questions += 1;
      return answer('Cancel');
    };
  }, photos);

  await click('Open folder');
  await until('photo in the list', async () => {
    if (await run(`!!document.querySelector('.photo')`)) return true;
    throw new Error(await footer());
  });
  if (await run(`document.body.innerText.includes('Unreadable')`)) throw new Error('the photo is unreadable');

  const tiles = await until('map tiles', () =>
    run(`performance.getEntriesByType('resource').filter((r) => /openfreemap.*pbf/.test(r.name)).length`), 30,
  ).catch((e) => e.message);
  console.log('map tiles loaded:', tiles);
  await sleep(3000);
  await shot('1-opened.png');

  // Reported only: a map provider that is down must not stop a build.
  for (const [name, host] of [['Dark', 'openfreemap.*pbf'], ['Topographic', 'opentopomap'], ['Satellite', 'maps.eox.at'], ['Streets', 'openfreemap.*pbf']]) {
    await run('performance.clearResourceTimings()');
    await click('Map style');
    await until(`map style ${name}`, () =>
      run(`(() => { const l = [...document.querySelectorAll('dialog label')].find((l) => l.querySelector('span')?.innerText === '${name}'); l?.click(); return !!l; })()`),
    );
    await click('Use this map');
    await sleep(8000);
    const loaded = await run(`performance.getEntriesByType('resource').filter((r) => /${host}/.test(r.name)).length`);
    console.log(`map style ${name}: ${loaded} tiles requested; ${(await run(`document.querySelector('.empty').innerText`)) || 'shown'}`);
    await shot(`style-${name}.png`);
  }

  await run(`document.querySelector('.photo').click()`);
  const at = await run(`(() => { const r = document.querySelector('.canvas').getBoundingClientRect(); return { x: r.x + r.width / 3, y: r.y + r.height / 3 }; })()`);
  for (const type of ['mousePressed', 'mouseReleased'])
    await send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
  await click('Assign to 1');
  await shot('2-assigned.png');

  // With an unsaved change the app must ask, and stay open after Cancel.
  closeMainWindow();
  await until('question before exiting', () => run('window.questions === 1'));
  await sleep(2000);
  if (app.exitCode !== null) throw new Error('the app closed in spite of Cancel');

  // The photo window stays open while the photo is saved, which Windows refuses if the file is in use.
  const preview = await until('preview', () =>
    run(`(() => { const i = document.querySelector('section[aria-label=Preview] img'); if (!i?.naturalWidth) return null; const r = i.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`),
  );
  for (const clickCount of [1, 2])
    for (const type of ['mousePressed', 'mouseReleased'])
      await send('Input.dispatchMouseEvent', { type, ...preview, button: 'left', clickCount });
  await until('photo window', async () => (await pages()).some(isViewer));
  socket.close();
  await connect(true);
  await until('photo in its window', () => run(`!!document.querySelector('img')?.naturalWidth && !!document.querySelector('.bar')`));
  const width = () => run(`document.querySelector('img').getBoundingClientRect().width`);
  const fitted = await width();
  await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 200, y: 200, deltaX: 0, deltaY: -240 });
  await until('zoom', async () => (await width()) > fitted * 1.2);
  await shot('photo-window.png');
  socket.close();
  await connect();
  await click('Review and save');
  await click('Save');
  await until('saved', async () => {
    const text = await footer();
    if (text === '1 saved.') return true;
    throw new Error(text);
  });
  await shot('3-saved.png');
  if (!(await pages()).some(isViewer)) throw new Error('the photo window is gone');

  const tool = join(dirname(exe), 'exiftool', 'exiftool.exe');
  const read = (file) => execFileSync(tool, ['-s', '-n', '-EXIF:GPSLatitude', '-EXIF:GPSLongitude', join(photos, file)], { encoding: 'utf8' }).trim();
  console.log(`saved position:\n${read('photo.jpg')}`);
  if (!read('photo.jpg') || read('photo.jpg') === read('photo.jpg_original')) throw new Error('the photo has no new position');

  // Closed as a person would, so that the app can store the window. Then it must come back with the same folder.
  await click('Only without location');
  await sleep(1000);
  socket.close();
  const ended = once(app, 'exit');
  closeMainWindow(); // the photo window must follow
  await Promise.race([ended, sleep(20000)]);
  if (app.exitCode === null) {
    const open = await pages().then((all) => all.map((p) => p.url), String);
    throw new Error(`the app did not close; still open: ${open}`);
  }
  await sleep(3000); // the browser part of the app ends a little later
  app = start();
  await connect();
  await until('last folder', async () => {
    if (await run(`document.querySelectorAll('.photo').length === 1`)) return true;
    throw new Error(await footer());
  });
  if (!(await run(`document.querySelector('.filter').ariaPressed === 'true'`))) throw new Error('the filter was not remembered');
  await shot('4-restarted.png');
  socket.close();
} finally {
  app.kill();
}
