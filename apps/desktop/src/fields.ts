/** What the metadata area can show, in this order. `@` marks what the app knows itself. */
export const FIELDS: { id: string; label: string; tags?: string[]; prefix?: string; suffix?: string }[] = [
  { id: '@name', label: 'File' },
  { id: '@taken', label: 'Taken' },
  { id: '@position', label: 'Position' },
  { id: '@altitude', label: 'Altitude' },
  { id: '@direction', label: 'Direction' },
  { id: 'Title', label: 'Title', tags: ['Title', 'ObjectName'] },
  { id: 'Description', label: 'Description', tags: ['Description', 'Caption-Abstract', 'ImageDescription'] },
  { id: 'Keywords', label: 'Keywords', tags: ['Subject', 'Keywords'] },
  { id: 'Rating', label: 'Rating' },
  { id: 'Place', label: 'Place', tags: ['Location', 'Sub-location'] },
  { id: 'City', label: 'City' },
  { id: 'Country', label: 'Country', tags: ['Country', 'Country-PrimaryLocationName'] },
  { id: 'Model', label: 'Camera' },
  { id: 'LensID', label: 'Lens', tags: ['LensID', 'LensModel', 'Lens'] },
  { id: 'ExposureTime', label: 'Shutter speed', suffix: ' s' },
  { id: 'FNumber', label: 'Aperture', prefix: 'f/' },
  { id: 'ISO', label: 'ISO' },
  { id: 'FocalLength', label: 'Focal length' },
  { id: 'ImageSize', label: 'Image size' },
  { id: 'FileSize', label: 'File size' },
  { id: 'Artist', label: 'Artist', tags: ['Creator', 'Artist', 'By-line'] },
  { id: 'Copyright', label: 'Copyright', tags: ['Rights', 'Copyright', 'CopyrightNotice'] },
];

// Shown as Position, Altitude and Direction, which include unsaved changes.
const HIDDEN = /^GPS(Latitude|Longitude|Position|Altitude|ImgDirection)(Ref)?$/;
const LISTED = new Set(FIELDS.flatMap((f) => f.tags ?? [f.id]));

/** `ShutterCount` as `Shutter Count`. */
const spaced = (tag: string) => tag.replace(/([a-z\d])([A-Z])/g, '$1 $2').replace(/([A-Z])([A-Z][a-z])/g, '$1 $2');

/** The fields above, then every other tag of the photo and every other chosen one by name. */
export function available(tags: Record<string, string>, chosen: string[]) {
  const known = new Set(FIELDS.map((f) => f.id));
  const others = new Set([...Object.keys(tags), ...chosen].filter((t) => !known.has(t) && !LISTED.has(t) && !HIDDEN.test(t)));
  return [...FIELDS, ...[...others].sort().map((id) => ({ id, label: spaced(id) }) as (typeof FIELDS)[number])];
}

export function value(field: (typeof FIELDS)[number], tags: Record<string, string>) {
  const tag = (field.tags ?? [field.id]).find((t) => tags[t]);
  return tag ? (field.prefix ?? '') + tags[tag] + (field.suffix ?? '') : null;
}
