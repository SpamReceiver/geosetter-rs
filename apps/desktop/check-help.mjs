// Keeps the built-in help in step with the app: every button and field must be named in src/help.html,
// and every name used there must still exist. In the help, … stands for a part that changes, such as a number.
import { readFileSync, readdirSync } from 'node:fs';
import { parse } from 'svelte/compiler';

// Buttons that explain themselves.
const OBVIOUS = ['Cancel', 'Close', 'Done', 'Help'];

const src = new URL('src/', import.meta.url);
const read = (file) => readFileSync(new URL(file, src), 'utf8');
const clean = (text) => text.replace(/\s+/g, ' ').replace(/^[\s()]+|[\s()]+$/g, '');

const inApp = new Set();
const controls = new Map();

function visit(node, file) {
  if (Array.isArray(node)) return node.forEach((n) => visit(n, file));
  if (!node || typeof node !== 'object') return;
  if (node.type === 'Text') inApp.add(clean(node.data));
  if (node.type === 'Literal' && typeof node.value === 'string') inApp.add(clean(node.value));
  if (node.type === 'RegularElement' && ['button', 'label'].includes(node.name)) {
    const parts = node.fragment.nodes.flatMap((n) => (n.name === 'span' ? n.fragment.nodes : n));
    const text = parts.filter((n) => n.type === 'Text').map((n) => clean(n.data));
    const title = node.attributes.find((a) => a.name === 'title')?.value;
    const name = text.find(Boolean) ?? (title?.[0]?.type === 'Text' ? title[0].data : undefined);
    if (name) controls.set(name, file);
  }
  Object.values(node).forEach((n) => visit(n, file));
}

for (const file of readdirSync(src)) {
  if (file.endsWith('.svelte') && file !== 'Help.svelte') {
    const { fragment, instance } = parse(read(file), { modern: true, filename: file });
    visit([fragment, instance], file);
  }
}

// The names of the metadata fields.
for (const [, label] of read('fields.ts').matchAll(/label: '(.*?)'/g)) inApp.add(label);

const help = read('help.html');
const inHelp = new Set([...help.matchAll(/<b>(.*?)<\/b>/gs)].flatMap((m) => m[1].split('…')).map(clean).filter(Boolean));
const topics = new Set([...help.matchAll(/<section id="(.*?)"/g)].map((m) => m[1]));

const problems = [
  ...[...inHelp].filter((n) => !inApp.has(n)).map((n) => `The help names "${n}", which the app does not show.`),
  ...[...controls]
    .filter(([n]) => !inHelp.has(n) && !OBVIOUS.includes(n))
    .map(([n, file]) => `"${n}" in ${file} is not explained in the help.`),
  ...[...help.matchAll(/href="#(.*?)"/g)].filter((m) => !topics.has(m[1])).map((m) => `The help links to "${m[1]}", which is no topic.`),
];
if (problems.length) {
  console.error(`${problems.join('\n')}\nUpdate src/help.html.`);
  process.exit(1);
}
console.log(`The help names all ${controls.size} buttons and fields.`);
