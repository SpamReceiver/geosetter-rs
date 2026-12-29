// Makes src-tauri/places.tsv.gz, the place names in the app, from the data of GeoNames (https://www.geonames.org, CC BY 4.0).
// Run it now and then to bring the names up to date, and commit the result. Needs `unzip` and about 300 MB for the downloads.
import { spawn } from 'node:child_process';
import { createWriteStream, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { gzipSync } from 'node:zlib';

const FROM = 'https://download.geonames.org/export/dump/';
const FILES = ['countryInfo.txt', 'admin1CodesASCII.txt', 'cities500.zip', 'alternateNamesV2.zip'];
const LANGUAGES = ['en', 'de'];
// Parts of a town, and places that are abandoned, destroyed or historical.
const SKIP = ['PPLX', 'PPLQ', 'PPLW', 'PPLH', 'PPLCH'];

// Names of regions that the data lacks or gets wrong. "Neuguitanien" is New Guinea.
const FIXES = { 'DE.01': { en: 'Baden-Württemberg' }, 'DE.08': { en: 'Rhineland-Palatinate' }, 'DE.16': { en: 'Berlin' }, 'FR.75': { de: 'Nouvelle-Aquitaine' } };
// Which marks of a name count most. GeoNames calls "Land Berlin" preferred and "Berlin" short, and "USA" is short too.
const RANKS = {
  country: { both: 3, preferred: 2, short: 1 },
  region: { both: 3, preferred: 1, short: 2 },
  city: { both: 1, preferred: 2, short: -1 },
};

const target = join(import.meta.dirname, 'src-tauri', 'places.tsv.gz');
const temp = mkdtempSync(join(tmpdir(), 'places-'));

async function download(name) {
  const response = await fetch(FROM + name);
  if (!response.ok) throw new Error(`${name}: HTTP ${response.status}`);
  await pipeline(Readable.fromWeb(response.body), createWriteStream(join(temp, name)));
}

const fields = (text) => text.split('\n').filter((l) => l && !l.startsWith('#')).map((l) => l.trimEnd().split('\t'));
const read = (name) => fields(readFileSync(join(temp, name), 'utf8'));

/** Calls `use` with the fields of each line of the text file in `zip`. */
async function each(zip, use) {
  const unzip = spawn('unzip', ['-p', join(temp, zip), zip.replace('.zip', '.txt')], { stdio: ['ignore', 'pipe', 'inherit'] });
  const ended = new Promise((done, fail) => unzip.on('error', fail).on('close', done));
  for await (const line of createInterface({ input: unzip.stdout, crlfDelay: Infinity })) use(line.split('\t'));
  if (await ended) throw new Error(`cannot unpack ${zip}`);
}

try {
  await Promise.all(FILES.map(download));

  const countries = read('countryInfo.txt').map((f) => ({ id: f[0], code: f[1], name: f[4], geoname: f[16] }));
  const regions = read('admin1CodesASCII.txt').map(([id, name, , geoname]) => ({ id, name, geoname }));
  const cities = [];
  await each('cities500.zip', (f) => {
    if (SKIP.includes(f[7])) return;
    cities.push({ geoname: f[0], name: f[1], lat: +f[4], lon: +f[5], region: `${f[8]}.${f[10]}`, people: +f[14] });
  });

  // The names in each language by the number of the place.
  const names = new Map([...countries, ...regions, ...cities].map((p) => [p.geoname, {}]));
  await each('alternateNamesV2.zip', ([, geoname, language, name, preferred, short, colloquial, historic]) => {
    if (!LANGUAGES.includes(language) || colloquial === '1' || historic === '1') return;
    const known = names.get(geoname);
    if (known) (known[language] ??= []).push({ name: name.replace(/\s+/g, ' ').trim(), mark: preferred === '1' ? (short === '1' ? 'both' : 'preferred') : short === '1' && 'short' });
  });
  // The preferred name, or the usual one if it is among the names, or the first.
  const pick = (place, language, kind) => {
    const found = names.get(place.geoname)[language] ?? [];
    const rank = (n) => RANKS[kind][n.mark] ?? 0;
    const best = Math.max(...found.map(rank));
    const top = found.filter((n) => rank(n) === best);
    return (top.find((n) => n.name === place.name) ?? top[0])?.name ?? place.name;
  };
  // The German name is left out where it is the same.
  const both = (en, de) => [en.trim(), de === en.trim() ? '' : de];

  const byId = (a, b) => (a.id < b.id ? -1 : 1);
  const parts = [
    countries.sort(byId).map((c) => [c.id, c.code, ...both(c.name, pick(c, 'de', 'country'))]),
    regions.sort(byId).map((r) => [r.id, ...both(FIXES[r.id]?.en ?? pick(r, 'en', 'region'), FIXES[r.id]?.de ?? pick(r, 'de', 'region'))]),
    cities
      .sort((a, b) => a.lat - b.lat || a.geoname - b.geoname)
      .map((c) => [+c.lat.toFixed(3), +c.lon.toFixed(3), c.people, c.region, ...both(pick(c, 'en', 'city'), pick(c, 'de', 'city'))]),
  ];
  const text = parts.map((rows) => rows.map((row) => row.join('\t')).join('\n')).join('\n\n');
  writeFileSync(target, gzipSync(text, { level: 9 }));
  console.log(`${countries.length} countries, ${regions.length} regions and ${cities.length} places are in ${target}`);
} finally {
  rmSync(temp, { recursive: true, force: true });
}
