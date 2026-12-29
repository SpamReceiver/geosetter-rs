/** Values by tag; most tags have one. */
export type Tags = Record<string, string[]>;
type Field = {
  id: string;
  label: string;
  tags?: string[];
  prefix?: string;
  suffix?: string;
  /** The field can be edited. This is its name for saving. */
  edit?: 'taken' | 'offset' | 'title' | 'description' | 'keywords' | 'artist' | 'copyright' | 'city' | 'state' | 'country' | 'countryCode';
};

/** What the metadata area can show, in this order. `@` marks what the app knows itself. */
export const FIELDS: Field[] = [
  { id: '@name', label: 'File' },
  { id: '@taken', label: 'Taken', edit: 'taken' },
  { id: '@offset', label: 'Time zone', edit: 'offset' },
  { id: '@position', label: 'Position' },
  { id: '@altitude', label: 'Altitude' },
  { id: '@direction', label: 'Direction' },
  { id: 'Title', label: 'Title', tags: ['Title', 'ObjectName', 'XPTitle'], edit: 'title' },
  { id: 'Description', label: 'Description', tags: ['Description', 'Caption-Abstract', 'ImageDescription'], edit: 'description' },
  { id: 'Keywords', label: 'Keywords', tags: ['Subject', 'Keywords', 'XPKeywords'], edit: 'keywords' },
  { id: 'Rating', label: 'Rating' },
  { id: 'Place', label: 'Place', tags: ['Location', 'Sub-location'] },
  { id: 'City', label: 'City', edit: 'city' },
  { id: 'State', label: 'Region', tags: ['State', 'Province-State'], edit: 'state' },
  { id: 'Country', label: 'Country', tags: ['Country', 'Country-PrimaryLocationName'], edit: 'country' },
  { id: 'CountryCode', label: 'Country code', tags: ['CountryCode', 'Country-PrimaryLocationCode'], edit: 'countryCode' },
  { id: 'Model', label: 'Camera' },
  { id: 'LensID', label: 'Lens', tags: ['LensID', 'LensModel', 'Lens'] },
  { id: 'ExposureTime', label: 'Shutter speed', suffix: ' s' },
  { id: 'FNumber', label: 'Aperture', prefix: 'f/' },
  { id: 'ISO', label: 'ISO' },
  { id: 'FocalLength', label: 'Focal length' },
  { id: 'ImageSize', label: 'Image size' },
  { id: 'FileSize', label: 'File size' },
  { id: 'Artist', label: 'Artist', tags: ['Creator', 'Artist', 'By-line', 'XPAuthor'], edit: 'artist' },
  { id: 'Copyright', label: 'Copyright', tags: ['Rights', 'Copyright', 'CopyrightNotice'], edit: 'copyright' },
];

// Shown as Position, Altitude and Direction, which include unsaved changes.
const HIDDEN = /^GPS(Latitude|Longitude|Position|Altitude|ImgDirection)(Ref)?$/;
const LISTED = new Set(FIELDS.flatMap((f) => f.tags ?? [f.id]));

/** `ShutterCount` as `Shutter Count`. */
const spaced = (tag: string) => tag.replace(/([a-z\d])([A-Z])/g, '$1 $2').replace(/([A-Z])([A-Z][a-z])/g, '$1 $2');

/** The fields above, then every other tag of the photo and every other chosen one by name. */
export function available(tags: Tags, chosen: string[]) {
  const known = new Set(FIELDS.map((f) => f.id));
  const others = new Set([...Object.keys(tags), ...chosen].filter((t) => !known.has(t) && !LISTED.has(t) && !HIDDEN.test(t)));
  return [...FIELDS, ...[...others].sort().map((id) => ({ id, label: spaced(id) }) as Field)];
}

export function value(field: Field, tags: Tags) {
  const tag = (field.tags ?? [field.id]).find((t) => tags[t]);
  if (!tag) return null;
  return field.edit ? joined(field.edit, tags[tag]) : (field.prefix ?? '') + tags[tag].join(', ') + (field.suffix ?? '');
}

/** Several values as one text that `parse` takes apart again. Names and some keywords contain commas. */
function joined(edit: Field['edit'], values: string[]) {
  if (edit !== 'keywords') return values.join('; ');
  if (!values.some((v) => v.includes(','))) return values.join(', ');
  return values.length > 1 ? values.join('; ') : `${values[0]};`;
}

/** Seconds of a local time such as `2026-05-31T14:30:00`, for comparing two of them. */
export const civil = (text: string) => Date.parse(`${text.trim().replace(' ', 'T')}Z`) / 1000;

const split = (text: string, separator: string) => [...new Set(text.split(separator).map((t) => t.trim()).filter(Boolean))];

/** The values in a text that the user typed, and how to show them. Null if it is no valid time. */
export function parse(edit: Field['edit'], text: string): { values: string[]; shown: string } | null {
  let values = [text.trim()].filter(Boolean);
  if (edit === 'taken') {
    const parts = /^(\d{4})[-:.](\d\d)[-:.](\d\d)[ T]+(\d\d):(\d\d)(?::(\d\d))?$/.exec(text.trim());
    if (!parts) return null;
    const [year, month, day, hour, minute, second = '00'] = parts.slice(1);
    const date = new Date(`${year}-${month}-${day}T${hour}:${minute}:${second}Z`);
    // Some engines turn 30 February into 2 March.
    if (isNaN(+date) || date.getUTCDate() !== +day || date.getUTCHours() !== +hour) return null;
    values = [`${year}:${month}:${day} ${hour}:${minute}:${second}`];
  }
  if (edit === 'artist') values = split(text, ';');
  if (edit === 'keywords') values = split(text, text.includes(';') ? ';' : ',');
  return { values, shown: values.length ? joined(edit, values) : '' };
}
