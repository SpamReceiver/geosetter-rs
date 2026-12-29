/** The languages of the app. The English text in the code is the key; the German one is in de.ts. */
import { de, messages } from './de';

export type Text = keyof typeof de;
export const LANGUAGES = [{ id: 'en', name: 'English' }, { id: 'de', name: 'Deutsch' }] as const;
type Language = (typeof LANGUAGES)[number]['id'];

const KEY = 'language';

/** The language chosen in the app, or else the one of the system. */
function start(): Language {
  const chosen = localStorage.getItem(KEY) ?? navigator.language.split('-')[0];
  return LANGUAGES.find((l) => l.id === chosen)?.id ?? 'en';
}

/** Every text that comes from `t` follows this at once. */
export const i18n = $state({ language: start() });

export function choose(language: string) {
  localStorage.setItem(KEY, language);
  i18n.language = start();
}

$effect.root(() => {
  $effect(() => void (document.documentElement.lang = i18n.language));
});
// The photo window follows the main one.
window.addEventListener('storage', (e) => e.key === KEY && (i18n.language = start()));

const fill = (text: string, values: (string | number)[]) => text.replace(/\{(\d)\}/g, (_, i) => String(values[i]));

/** A text in the language of the app. `{0}`, `{1}` and so on stand for the values. */
export const t = (text: Text, ...values: (string | number)[]) => fill(i18n.language === 'de' ? de[text] : text, values);

/** `one` for exactly 1, otherwise `many` with the number as `{0}`. */
export const plural = (n: number, one: Text, many: Text) => t(n === 1 ? one : many, n);

export const count = (photos: number) => plural(photos, '1 photo', '{0} photos');

/** The name of a metadata field. Those that only ExifTool knows stay as they are. */
export const named = (label: string) => (Object.hasOwn(de, label) ? t(label as Text) : label);

// A part of an error stands alone, in brackets, or between others that are separated by colons.
const patterns = Object.entries(messages).map(([from, to]) => {
  const escaped = from.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{\d\}/g, '(.+?)');
  return [new RegExp(`(^|: |; |\\()${escaped}(?=$|: |; |\\)|\\. )`, 'g'), to] as const;
});

/** An error from the Rust side, which reports in English. Parts from the system or from ExifTool stay as they are. */
export function said(error: unknown): string {
  const text = String(error);
  if (i18n.language !== 'de') return text;
  return patterns.reduce(
    // The last two arguments are not parts of the match, but its place and the whole text.
    (s, [from, to]) => s.replace(from, (_, before, ...found) => before + fill(to, found.slice(0, -2).map(said))),
    text,
  );
}
