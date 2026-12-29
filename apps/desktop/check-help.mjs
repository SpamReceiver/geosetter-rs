// Keeps the built-in help and the translations in step with the app:
// - Every text of the app goes through `t` and has a German version.
// - Every button and field is named in src/help.html, and every name used there still exists.
// - src/help.de.html has the same topics, and each names the same buttons by their German names.
// In the help, … stands for a part that changes, such as a number.
import { readFileSync, readdirSync } from 'node:fs';
import { parse } from 'svelte/compiler';
import { de, messages } from './src/de.ts';

// Buttons that explain themselves.
const OBVIOUS = ['Cancel', 'Close', 'Done', 'Help'];
// Texts that are the same in every language.
const SAME = ['geosetter-rs', 'UTC'];
const SPOKEN = ['title', 'aria-label', 'placeholder', 'alt', 'label'];

const src = new URL('src/', import.meta.url);
const read = (file) => readFileSync(new URL(file, src), 'utf8');
const clean = (text) => text.replace(/\s+/g, ' ').trim();
const letters = (text) => /\p{L}{2}/u.test(text) && !SAME.includes(clean(text));

const problems = [];
const inApp = new Set(); // every text in the code
const controls = new Map(); // the names of buttons and fields

/** The texts in an expression, such as both of `a ? t('One') : t('Two')`. */
function literals(node) {
  if (!node || typeof node !== 'object') return [];
  if (Array.isArray(node)) return node.flatMap(literals);
  if (node.type === 'Literal') return typeof node.value === 'string' ? [node.value] : [];
  return Object.values(node).flatMap(literals);
}

function visit(node, file) {
  if (Array.isArray(node)) return node.forEach((n) => visit(n, file));
  if (!node || typeof node !== 'object') return;
  if (node.type === 'StyleDirective') return;
  if (node.type === 'Text' && letters(node.data)) problems.push(`"${clean(node.data)}" in ${file} is not translated. Use t('…').`);
  if (node.type === 'Attribute') {
    const texts = [node.value].flat().filter((v) => v?.type === 'Text');
    if (SPOKEN.includes(node.name)) visit(texts, file);
    return visit([node.value].flat().filter((v) => v?.type !== 'Text'), file);
  }
  if (node.type === 'Literal' && typeof node.value === 'string') inApp.add(node.value);
  if (node.type === 'RegularElement' && ['button', 'label'].includes(node.name)) {
    const parts = node.fragment.nodes.flatMap((n) => (n.name === 'span' ? n.fragment.nodes : n));
    const title = node.attributes.find((a) => a.name === 'title')?.value;
    const signs = parts.filter((n) => n.type === 'Text').map((n) => clean(n.data)).filter(Boolean);
    const known = (texts) => texts.filter((text) => Object.hasOwn(de, text));
    const text = known(literals(parts.filter((n) => n.type === 'ExpressionTag')));
    for (const name of text.length ? text : signs.length ? signs : known(literals(title))) controls.set(name, file);
    signs.forEach((sign) => inApp.add(sign));
  }
  Object.entries(node).forEach(([key, n]) => key !== 'parent' && visit(n, file));
}

for (const file of readdirSync(src)) {
  if (file.endsWith('.svelte')) {
    const { fragment, instance, module } = parse(read(file), { modern: true, filename: file });
    visit([fragment, instance, module], file);
  } else if (file.endsWith('.ts') && file !== 'de.ts') {
    for (const [, text] of read(file).matchAll(/'((?:[^'\\\n]|\\.)*)'/g)) inApp.add(text);
  }
}
// The names of the metadata fields.
const names = (file, pattern) => [...read(file).matchAll(pattern)].map((m) => m[1]);
for (const label of names('fields.ts', /label: '(.*?)'/g)) {
  if (!Object.hasOwn(de, label)) problems.push(`The field "${label}" has no German name in de.ts.`);
}
for (const text of Object.keys(de)) if (!inApp.has(text)) problems.push(`"${text}" in de.ts is no longer used.`);

const rust = ['../src-tauri/src/', '../../../crates/core/src/']
  .flatMap((dir) => readdirSync(new URL(dir, src)).filter((f) => f.endsWith('.rs')).map((f) => read(dir + f)))
  .join('\n');
for (const text of Object.keys(messages)) {
  if (!text.split(/\{\d\}/).every((part) => rust.includes(part))) problems.push(`The message "${text}" in de.ts is no longer in the Rust code.`);
}
for (const [from, to] of [...Object.entries(de), ...Object.entries(messages)]) {
  const values = (text) => [...new Set(text.match(/\{\w\}/g))].sort().join();
  if (values(from) !== values(to)) problems.push(`"${from}" and "${to}" do not contain the same values.`);
}

/** The topics of a help file with the names in them. */
const topics = (file) =>
  [...read(file).matchAll(/<section id="(.*?)"(.*?)<\/section>/gs)].map(([, id, text]) => ({
    id,
    names: [...new Set([...text.matchAll(/<b>(.*?)<\/b>/gs)].map((m) => clean(m[1])))],
    links: [...text.matchAll(/href="#(.*?)"/g)].map((m) => m[1]),
  }));
const shown = [...inApp].filter((text) => !/^[a-z]/.test(text) || Object.hasOwn(de, text));
/** Whether the app shows this name for `text`. A value at the end, such as a number in brackets, can be left out. */
const is = (name, text) => {
  const short = text.replace(/ \(\{\d\}\)$/, '');
  const pattern = name.split('…').map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('.+');
  return name.endsWith('…') && short.endsWith('…') ? name === short : new RegExp(`^${pattern}$`).test(short);
};
/** The texts in the code that a name in the help stands for. */
const meant = (name, language) => shown.filter((text) => is(name, language === 'de' && Object.hasOwn(de, text) ? de[text] : text));

const help = topics('help.html');
const german = topics('help.de.html');
const explained = new Set();
for (const [file, language, all] of [['help.html', 'en', help], ['help.de.html', 'de', german]]) {
  const ids = new Set(all.map((t) => t.id));
  for (const topic of all) {
    for (const link of topic.links) if (!ids.has(link)) problems.push(`${file} links to "${link}", which is no topic.`);
    topic.meant = topic.names.map((name) => meant(name, language));
    topic.names.forEach((name, i) => {
      if (!topic.meant[i].length) problems.push(`${file} names "${name}", which the app does not show.`);
      if (language === 'en') topic.meant[i].forEach((text) => explained.add(text));
    });
  }
}
// The singular of a text such as `{0} photos` needs no explanation of its own.
const singular = (name) => /\b1 /.test(name) && Object.hasOwn(de, name) && [...controls.keys()].some((n) => n.replace('{0}', '1').startsWith(name));
for (const [name, file] of controls) {
  if (!explained.has(name) && !OBVIOUS.includes(name) && !singular(name)) problems.push(`"${name}" in ${file} is not explained in the help.`);
}
if (help.map((t) => t.id).join() !== german.map((t) => t.id).join()) problems.push('help.html and help.de.html do not have the same topics in the same order.');
for (const topic of help) {
  const other = german.find((t) => t.id === topic.id);
  if (!other) continue;
  const lacks = (a, b) => a.names.filter((_, i) => !b.meant.some((texts) => texts.some((text) => a.meant[i].includes(text))));
  for (const name of lacks(topic, other)) problems.push(`The topic "${topic.id}" of help.de.html does not name "${name}".`);
  for (const name of lacks(other, topic)) problems.push(`The topic "${topic.id}" of help.html does not name "${name}".`);
}

if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`The help names all ${controls.size} buttons and fields in both languages, and all ${Object.keys(de).length} texts are translated.`);
