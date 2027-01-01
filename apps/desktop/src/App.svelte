<script lang="ts">
  import { onMount, tick } from 'svelte';
  import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
  import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
  import CircleQuestionMarkIcon from '@lucide/svelte/icons/circle-question-mark';
  import ClockIcon from '@lucide/svelte/icons/clock';
  import CompassIcon from '@lucide/svelte/icons/compass';
  import CrosshairIcon from '@lucide/svelte/icons/crosshair';
  import EyeIcon from '@lucide/svelte/icons/eye';
  import FocusIcon from '@lucide/svelte/icons/focus';
  import FolderClockIcon from '@lucide/svelte/icons/folder-clock';
  import FolderOpenIcon from '@lucide/svelte/icons/folder-open';
  import ImageIcon from '@lucide/svelte/icons/image';
  import ImageUpIcon from '@lucide/svelte/icons/image-up';
  import ImagesIcon from '@lucide/svelte/icons/images';
  import LayersIcon from '@lucide/svelte/icons/layers';
  import LocateFixedIcon from '@lucide/svelte/icons/locate-fixed';
  import MapPinIcon from '@lucide/svelte/icons/map-pin';
  import MapPinCheckIcon from '@lucide/svelte/icons/map-pin-check';
  import MapPinOffIcon from '@lucide/svelte/icons/map-pin-off';
  import MapPinnedIcon from '@lucide/svelte/icons/map-pinned';
  import MaximizeIcon from '@lucide/svelte/icons/maximize';
  import NavigationOffIcon from '@lucide/svelte/icons/navigation-off';
  import RadarIcon from '@lucide/svelte/icons/radar';
  import RouteIcon from '@lucide/svelte/icons/route';
  import SaveIcon from '@lucide/svelte/icons/save';
  import Settings2Icon from '@lucide/svelte/icons/settings-2';
  import SignpostIcon from '@lucide/svelte/icons/signpost';
  import StarIcon from '@lucide/svelte/icons/star';
  import TablePropertiesIcon from '@lucide/svelte/icons/table-properties';
  import Undo2Icon from '@lucide/svelte/icons/undo-2';
  import { ask, beforeExit, folderReady, isTrack, loadTracks, onDrop, onlyTracks, openFolder, pickFolder, pickTracks, placeNames, readRest, save, stopReading, trackFiles, unclearCsv, type Columns as CsvColumns, type LatLon, type Layout, type Names, type Photo, type Place, type Loaded, type Progress } from './api';
  import { aim, formatDirection } from './geo';
  import Areas, { type Edit } from './Areas.svelte';
  import { layout } from './layout.svelte';
  import { session } from './session.svelte';
  import Columns from './Columns.svelte';
  import { hasPlaceName, lines } from './details';
  import Details from './Details.svelte';
  import Favorites from './Favorites.svelte';
  import Help from './Help.svelte';
  import Map from './Map.svelte';
  import Menu from './Menu.svelte';
  import MapStyle from './MapStyle.svelte';
  import PlaceNames, { type Found } from './PlaceNames.svelte';
  import Search from './Search.svelte';
  import Match from './Match.svelte';
  import Thumb from './Thumb.svelte';
  import Times, { type NewTime } from './Times.svelte';
  import Divider from './Divider.svelte';
  import { choose as chooseLanguage, count, i18n, LANGUAGES, named, plural, said, t, type Text } from './i18n.svelte';

  // `remove` takes the old location out, `at` is a new position, `view` a new view point,
  // `undirect` takes only the old direction out, `texts` the edited metadata fields.
  type Pending = Record<string, { remove?: boolean; undirect?: boolean; at?: LatLon; ele?: number | null; view?: LatLon; texts?: Record<string, Edit> }>;

  type Moved = { path: string; at: LatLon; ele: number | null };

  /** The names of places with their labels, the most precise first. */
  const NAMES: [keyof Names, Text][] = [['city', 'City'], ['state', 'Region'], ['country', 'Country'], ['countryCode', 'Country code']];

  const READING: Text = 'Reading photos…';
  const READING_TRACKS: Text = 'Reading track…';

  let photos = $state.raw<Photo[]>([]);
  // How many photos of the folder were left out because the reading was stopped.
  let rest = $state(0);
  let folder = $state('');
  let selected = $state.raw<string[]>([]);
  // The photo clicked last without Shift, where a range starts.
  let anchor = '';
  let pending = $state.raw<Pending>({});
  let past = $state.raw<Pending[]>([]);
  // Every marker position so far, for Previous marker and Next marker. `ele` is set if it came from a photo.
  let trail = $state.raw<{ at: LatLon; ele: number | null }[]>([]);
  let step = $state(-1);
  let side = $state<number>();
  let showMarker = $state(true);
  let aiming = $state(false);
  let busy = $state<Text | ''>('');
  let progress = $state.raw<Progress | null>(null);
  let message = $state('');
  let reviewing = $state(false);
  let withPlaces = $state(true); // remove the names of places too
  let help = $state(''); // the open help topic
  let styling = $state(false);
  let timing = $state(false);
  let detailing = $state(false); // choosing what stands under the photos
  // Places found for photos, for the person to confirm. `moved` if the photos just got a new position.
  let naming = $state.raw<{ photos: Found[]; note: string; moved: boolean } | null>(null);
  let matching = $state.raw<(Loaded & { names: string }) | null>(null);
  // A CSV file whose columns the person is asked for. `answer` gets null if they cancel.
  let asked = $state.raw<{ path: string; layout: Layout; files: number; skippable: boolean; answer: (columns: CsvColumns | null) => void } | null>(null);
  // Photos being dragged from the list, with the place of the pointer.
  let carried = $state.raw<{ paths: string[]; x: number; y: number } | null>(null);
  let hovering = $state(false); // files from another program are over the window
  let saves = $state(0);
  // Looking for the last folder; choosing another one ends that.
  let resuming = false;
  let asking = false;
  let map: Map;
  let list: HTMLElement;
  let dialog = $state<HTMLDialogElement>();

  let shown = $derived(
    photos.map((p) => {
      const change = pending[p.path];
      const old = change?.remove
        ? { position: null, view: null, direction: null, ele: null }
        : change?.undirect ? { ...p, view: null, direction: p.fixed_direction } : p;
      const at = change?.at ?? old.position;
      const view = change?.view ?? old.view;
      const ele = change?.ele ?? old.ele;
      // The view point stays where it is when the photo moves, so the direction follows.
      const moved = !!(change?.remove || change?.at || change?.view);
      const turned = moved && at && view ? aim(at, view) : null;
      const direction = turned?.degrees ?? old.direction;
      const texts = change?.texts ?? {};
      const taken = texts.taken?.now ?? p.taken;
      const offset = texts.offset?.now ?? p.offset;
      const names = change?.remove ? {} : p.names;
      return { ...p, names, taken, offset, at, view, ele, direction, magnetic: p.magnetic && !turned, turned, moved, texts, changed: !!change };
    }),
  );
  let focused = $derived(shown.find((p) => p.path === selected.at(-1)));
  let marker = $derived(showMarker && step >= 0 ? trail[step].at : null);
  // The selected photos, or all of them if none is selected.
  let toMatch = $derived(shown.filter((p) => !p.error && (!selected.length || selected.includes(p.path))));
  // Unreadable photos are left out, as they cannot be placed.
  let unplaced = $derived(new Set(shown.filter((p) => !p.at && !p.error).map((p) => p.path)));
  // Selected photos stay listed, so that Assign never changes a photo out of sight.
  let listed = $derived(new Set(session.onlyUnplaced ? [...unplaced, ...selected] : shown.map((p) => p.path)));
  let changes = $derived(shown.filter((p) => p.changed));
  let placed = $derived(shown.filter((p) => p.at && selected.includes(p.path)));
  // Selected photos with a location, saved or not. Without a position there can still be a place name.
  let located = $derived(
    shown.filter((p) => selected.includes(p.path) && !p.error && (p.at || (!p.moved && (p.removable || p.fixed)))),
  );
  let directed = $derived(shown.filter((p) => selected.includes(p.path) && !p.error && (p.direction !== null || p.view)));
  let removing = $derived(changes.filter((p) => pending[p.path].remove));
  let hint = $derived.by(() => {
    if (!aiming) return '';
    const skipped = selected.length - placed.length;
    const parts = [t('Click what you photographed. The direction is set for {0}.', count(placed.length))];
    if (skipped) parts.push(plural(skipped, '1 without a position is skipped.', '{0} without a position are skipped.'));
    return parts.join(' ');
  });
  let rows = $derived(
    changes.flatMap((p) => {
      const { remove, undirect, at } = pending[p.path];
      const old = photos.find((o) => o.path === p.path)!;
      const out: { photo: string; field: string; now: string; then: string }[] = [];
      const add = (field: string, now: string, then: string) => out.push({ photo: p.name, field, now, then });
      const gone = p.fixed ? t('Stays in the RAW file') : t('Removed');
      if (at || (remove && old.position)) add(t('Position'), format(old.position), at ? format(at) : gone);
      if (remove && old.ele !== null && p.ele === null) add(t('Altitude'), `${Math.round(old.ele)} m`, gone);
      if (undirect) {
        add(t('Direction'), formatDirection(old.direction, old.magnetic), p.direction === null ? t('Removed') : formatDirection(p.direction, false));
      } else if (p.turned || (remove && old.direction !== null)) {
        add(t('Direction'), formatDirection(old.direction, old.magnetic), p.turned ? formatDirection(p.direction, false) : gone);
      }
      if (remove && p.places.length) add(t('Place names'), p.places.join(', '), withPlaces ? gone : t('Kept'));
      if (remove && !out.length) add(t('Other location data'), t('Stored'), gone);
      for (const { label, was, now } of Object.values(p.texts)) add(named(label), was || t('Not set'), now || t('Removed'));
      return out;
    }),
  );

  let stoppable = $derived(busy === READING || (busy === READING_TRACKS && !asked));

  const format = (at: LatLon | null) => (at ? `${at[0].toFixed(5)}, ${at[1].toFixed(5)}` : t('Not set'));

  // A report can arrive after the work has ended; it must not bring the bar back.
  function report(p: Progress) {
    if (busy) progress = p;
  }

  /** Whether nothing gets lost, or the person agrees to lose it. */
  async function mayDiscard(warning: Text, okLabel: Text) {
    if (asking) return false;
    // A text that is still being typed counts as a change.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    await tick();
    if (!changes.length) return true;
    asking = true;
    try {
      const unsaved = plural(changes.length, '1 photo has unsaved changes.', '{0} photos have unsaved changes.');
      return await ask(`${unsaved} ${t(warning)}`, t(okLabel));
    } finally {
      asking = false;
    }
  }

  async function choose() {
    if (!(await mayLeave())) return;
    const picked = await pickFolder();
    if (picked) await openPhotos(picked);
  }

  async function mayLeave() {
    if (!(await mayDiscard('They are lost if you open another folder.', 'Discard changes'))) return false;
    if (resuming) message = '';
    resuming = false;
    return true;
  }

  /** Whether something else must be finished first. */
  const locked = () => !!busy || asking || !!document.querySelector('dialog[open]');

  /** Takes a folder with photos or tracks, or track files, dragged from another program. */
  async function dropped(paths: string[]) {
    if (locked() || !paths.length) return;
    if (paths.every(isTrack)) {
      if (toMatch.length) await useTracks(paths);
      else message = t('Open a folder with photos first, then drop the track files.');
    } else if (paths.length === 1 && (await folderReady(paths[0]).catch(() => false))) {
      if (await onlyTracks(paths[0]).catch(() => false)) {
        if (toMatch.length) await useTrackFolder(paths[0]);
        else message = t('Open a folder with photos first, then drop the track files.');
      } else if (await mayLeave()) await openPhotos(paths[0]);
    } else message = t('Drop one folder with photos, or track files: GPX, KML, GeoJSON or CSV.');
  }

  /** Opens the folder of the last session. A drive that is not connected can take long to answer, so nothing is locked meanwhile. */
  async function resume() {
    const last = session.folder;
    if (!last) return;
    resuming = true;
    message = t('Looking for the last folder, {0}…', last);
    const ready = await folderReady(last).catch(() => false);
    if (!resuming) return;
    resuming = false;
    if (ready) await openPhotos(last);
    else message = t('The last folder is not available: {0}. If it is on another drive, connect it and choose Open folder.', last);
  }

  onMount(() => {
    void beforeExit(() => mayDiscard('They are lost if you exit.', 'Exit without saving'));
    void onDrop((over) => (hovering = over && !locked()), dropped);
    void resume();
  });

  function openPhotos(path: string) {
    return read(async () => {
      const found = await openFolder(path, report);
      photos = found.photos;
      rest = found.rest;
      folder = session.folder = path;
      selected = [];
      pending = {};
      past = [];
      aiming = false;
      if (!photos.length && !rest) message = t('No photos in this folder.');
      const cut = found.interrupted;
      if (cut.length) message = t('An earlier save was cut off: {0}. If the photo is damaged, replace it with the file ending in _saved. Otherwise delete that file.', cut.join(', '));
      // Wait for the list to reach the map before fitting it.
      requestAnimationFrame(() => map.fit());
    });
  }

  function openRest() {
    const before = photos.length;
    return read(async () => {
      const found = await readRest(([done, total]) => report([before + done, before + total]));
      photos = [...photos, ...found.photos];
      rest = found.rest;
    });
  }

  async function read(work: () => Promise<void>) {
    busy = READING;
    message = '';
    try {
      await work();
      if (rest) message = `${t('Stopped after {0} of {1} photos.', photos.length, photos.length + rest)} ${message}`.trim();
    } catch (e) {
      message = said(e);
    } finally {
      busy = '';
      progress = null;
    }
  }

  function stop() {
    busy = 'Stopping…';
    stopReading();
  }

  function toggleUnplaced() {
    aiming = false;
    session.onlyUnplaced = !session.onlyUnplaced;
    if (session.onlyUnplaced) selected = selected.filter((path) => unplaced.has(path));
  }

  function pick(path: string, more: boolean) {
    aiming = false;
    anchor = path;
    if (!more) selected = [path];
    else if (selected.includes(path)) selected = selected.filter((p) => p !== path);
    else selected = [...selected, path];
  }

  /** The map zooms to the selected photos, unless the person switched that off. */
  function follow() {
    if (session.zoomToSelected) map.fit(selected, true);
  }

  // Selects every listed photo from the anchor to this one, which comes last and so becomes the focused photo.
  function pickRange(path: string, more: boolean) {
    const paths = shown.filter((p) => listed.has(p.path)).map((p) => p.path);
    const from = paths.indexOf(anchor);
    if (from < 0) return pick(path, more);
    aiming = false;
    const to = paths.indexOf(path);
    const range = from <= to ? paths.slice(from, to + 1) : paths.slice(to, from + 1).reverse();
    selected = more ? [...selected.filter((p) => !range.includes(p)), ...range] : range;
  }

  function pickOnMap(path: string, more: boolean) {
    pick(path, more);
    if (!selected.includes(path)) return;
    // Wait for the list to show the new selection.
    requestAnimationFrame(() =>
      list.querySelector(`[data-path="${CSS.escape(path)}"]`)?.scrollIntoView({ block: 'nearest' }),
    );
  }

  function place(at: LatLon, ele: number | null = null) {
    trail = [...trail.slice(0, step + 1), { at, ele }];
    step = trail.length - 1;
    showMarker = true;
  }

  function visit({ at, ele }: { at: LatLon; ele: number | null }) {
    place(at, ele);
    map.show({ at });
  }

  function found(result: Place) {
    place(result.at);
    map.show(result);
  }

  function assign() {
    if (marker) move(selected, trail[step]);
  }

  function move(paths: string[], to: { at: LatLon; ele: number | null }) {
    relocate(paths.map((path) => ({ path, ...to })));
  }

  /** Gives photos new positions, and offers the names of the new places: always to photos that have names, to others unless switched off. */
  function relocate(moves: Moved[]) {
    past = [...past, pending];
    pending = { ...pending, ...Object.fromEntries(moves.map(({ path, at, ele }) => [path, { ...pending[path], at, ele }])) };
    const paths = moves.map((m) => m.path);
    const toName = shown.filter((p) => paths.includes(p.path) && (session.nameWithPosition || hasPlaceName(p)));
    if (toName.length) void findNames(toName, true);
  }

  const nameOf = (p: (typeof shown)[number], id: keyof Names) => p.texts[id]?.now ?? p.names[id] ?? '';

  /** Looks up the places around photos and shows them in a box, so that the person can confirm or choose. */
  async function findNames(wanted: typeof shown, moved: boolean) {
    busy = 'Looking up place names…';
    try {
      const found = await placeNames(wanted.map((p) => p.at!), i18n.language);
      const nowhere = wanted.filter((_, i) => !found[i].length);
      if (moved && nowhere.length) {
        // Names that were looked up for the old position and never saved are wrong now.
        pending = { ...pending, ...Object.fromEntries(nowhere.map(({ path }) => [path, unnamed(pending[path])])) };
      }
      const photos = wanted.flatMap((p, i) => {
        const now = { city: nameOf(p, 'city'), state: nameOf(p, 'state') || null, country: nameOf(p, 'country'), countryCode: nameOf(p, 'countryCode') };
        return found[i].length ? [{ path: p.path, name: p.name, now, near: found[i] }] : [];
      });
      if (photos.length) naming = { photos, note: noPlace(nowhere.map((p) => p.path), moved), moved };
      else message = noPlace(nowhere.map((p) => p.path), moved);
    } catch (e) {
      message = said(e);
    } finally {
      busy = '';
    }
  }

  /** Says which photos have no place nearby. After a move, those that still have names are counted apart. */
  function noPlace(paths: string[], moved: boolean) {
    const keep = moved ? shown.filter((p) => paths.includes(p.path) && hasPlaceName(p)).length : 0;
    const others = paths.length - keep;
    const parts: string[] = [];
    if (keep) parts.push(plural(keep, '1 photo has no known place nearby and keeps its saved place names.', '{0} photos have no known place nearby and keep their saved place names.'));
    if (others) parts.push(plural(others, '1 photo has no known place nearby.', '{0} photos have no known place nearby.'));
    return parts.join(' ');
  }

  /** Takes the names that the person confirmed. After a move they belong to the same step as the position. */
  function useNames(chosen: { path: string; names: Names }[]) {
    const { moved } = naming!;
    let next = pending;
    for (const { path, names } of chosen) next = withNames(next, path, names);
    const changed = chosen.filter(({ path }) => next[path] !== pending[path]).length;
    if (changed && !moved) past = [...past, pending];
    pending = next;
    message = changed ? t('Place names changed for {0}. Nothing is written until you save.', count(changed)) : t('No place names were changed.');
  }

  function withNames(changes: Pending, path: string, names: Names) {
    const photo = photos.find((p) => p.path === path)!;
    const old = changes[path]?.remove ? {} : photo.names;
    for (const [id, label] of NAMES) {
      const edit = changes[path]?.texts?.[id];
      const name = names[id] ?? '';
      // A name inside a RAW file cannot be removed, and trying it would keep the photo from being saved.
      if (!name && photo.fixed) continue;
      if (name === (edit?.now ?? old[id] ?? '')) continue;
      changes = withText(changes, path, id, { label, was: old[id] ?? '', now: name, values: name ? [name] : [], found: true });
    }
    return changes;
  }

  /** Without the names that were looked up for the old position. */
  function unnamed(change: Pending[string] = {}): Pending[string] {
    const { texts, ...others } = change;
    const kept = Object.entries(texts ?? {}).filter(([, edit]) => !edit.found);
    return { ...others, ...(kept.length && { texts: Object.fromEntries(kept) }) };
  }

  /** A slip of the mouse must not move a photo that is already placed. */
  async function moveOnMap(path: string, at: LatLon) {
    if (asking) return false;
    asking = true;
    try {
      const name = photos.find((p) => p.path === path)?.name;
      if (!(await ask(t('Move {0} to this place?', name ?? ''), t('Move photo')))) return false;
    } finally {
      asking = false;
    }
    move([path], { at, ele: null });
    message = '';
    return true;
  }

  /** Starts to drag photos from the list to the map: the selected ones, or another one alone. */
  function carry(e: PointerEvent, path: string) {
    if (e.button || e.pointerType !== 'mouse' || e.shiftKey || e.ctrlKey || e.metaKey) return;
    const from = [e.clientX, e.clientY];
    const listening = new AbortController();
    const { signal } = listening;
    const drag = ({ clientX: x, clientY: y }: PointerEvent) => {
      // A click may shake a little.
      if (!carried && Math.hypot(x - from[0], y - from[1]) < 6) return;
      aiming = false;
      carried = { paths: carried?.paths ?? (selected.includes(path) ? selected : [path]), x, y };
    };
    const end = () => {
      listening.abort();
      carried = null;
    };
    const drop = ({ clientX, clientY }: PointerEvent) => {
      const paths = carried?.paths;
      end();
      if (!paths) return;
      // The click that follows must not select anything.
      const swallow = (e: MouseEvent) => e.stopPropagation();
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true));
      const at = map.under(clientX, clientY);
      if (!at) return;
      selected = paths;
      anchor = path;
      move(paths, { at, ele: null });
      message = '';
    };
    window.addEventListener('pointermove', drag, { signal });
    window.addEventListener('pointerup', drop, { signal });
    window.addEventListener('pointercancel', end, { signal });
    window.addEventListener('blur', end, { signal });
    window.addEventListener('keydown', (e) => e.key === 'Escape' && end(), { signal });
  }

  function removeLocation() {
    aiming = false;
    past = [...past, pending];
    const next = { ...pending };
    for (const { path, removable } of located) {
      const { texts } = unnamed(next[path]);
      if (removable) next[path] = { remove: true, texts };
      else if (texts) next[path] = { texts };
      else delete next[path]; // only assigned, not saved
    }
    const stuck = located.filter((p) => p.fixed).map((p) => p.name);
    message = stuck.length ? t('The location inside RAW files stays, because they are never written: {0}', stuck.join(', ')) : '';
    pending = next;
  }

  function removeDirection() {
    aiming = false;
    const next = { ...pending };
    let changed = false;
    for (const { path } of directed) {
      const { view, undirect, ...others } = next[path] ?? {};
      const old = photos.find((p) => p.path === path)!;
      // A direction that is only in a RAW file cannot be removed.
      const stored = !others.remove && (old.direction !== old.fixed_direction || (!!old.view && old.fixed_direction === null));
      changed ||= !!view || (stored && !undirect);
      next[path] = { ...others, ...(stored && { undirect: true }) };
      if (!Object.keys(next[path]).length) delete next[path]; // only set, not saved
    }
    const stuck = directed.filter((p) => p.fixed_direction !== null).map((p) => p.name);
    message = stuck.length ? t('The direction inside RAW files stays, because they are never written: {0}', stuck.join(', ')) : '';
    if (!changed) return;
    past = [...past, pending];
    pending = next;
  }

  function addNames() {
    aiming = false;
    message = '';
    void findNames(placed, false);
  }

  function setView(paths: string[], view: LatLon) {
    past = [...past, pending];
    pending = { ...pending, ...Object.fromEntries(paths.map((path) => [path, { ...pending[path], undirect: undefined, view }])) };
    message = '';
  }

  function editText(path: string, id: string, edit: Edit) {
    past = [...past, pending];
    pending = withText(pending, path, id, edit);
    message = '';
  }

  function setTimes(times: NewTime[]) {
    past = [...past, pending];
    let next = pending;
    for (const { path, taken, offset } of times) {
      const old = shown.find((p) => p.path === path)!;
      next = withText(next, path, 'taken', { label: 'Taken', was: old.taken ?? '', now: taken, values: [taken] });
      if (offset) next = withText(next, path, 'offset', { label: 'Time zone', was: old.offset ?? '', now: offset, values: [offset] });
    }
    pending = next;
    message = '';
  }

  function withText(changes: Pending, path: string, id: string, edit: Edit): Pending {
    const { texts, ...others } = changes[path] ?? {};
    const was = texts?.[id]?.was ?? edit.was;
    const { [id]: _, ...rest } = texts ?? {};
    // Typing the old text again is no change.
    const now = edit.now === was ? rest : { ...rest, [id]: { ...edit, was } };
    const next = { ...changes, [path]: { ...others, ...(Object.keys(now).length && { texts: now }) } };
    if (!Object.keys(next[path]).length) delete next[path];
    return next;
  }

  function click(at: LatLon, reach: number) {
    if (!aiming) return place(at);
    const paths = placed.filter((p) => aim(p.at!, at, reach)).map((p) => p.path);
    if (!paths.length) {
      message = t('That is where the photo was taken. Click what it shows.');
      return;
    }
    setView(paths, at);
    const here = placed.length - paths.length;
    if (here) message = plural(here, '1 photo was taken right there and left out.', '{0} photos were taken right there and left out.');
    session.showDirection = true;
    aiming = false;
  }

  async function openTrack() {
    try {
      const picked = await pickTracks();
      if (picked?.length) await useTracks(picked);
    } catch (e) {
      message = said(e);
    }
  }

  async function openTrackFolder() {
    try {
      const picked = await pickFolder(session.trackFolder);
      if (picked) await useTrackFolder(picked);
    } catch (e) {
      message = said(e);
    }
  }

  async function useTrackFolder(folder: string) {
    if (!toMatch.some((p) => p.taken)) {
      message = t('None of these photos has a capture time, so they cannot be matched.');
      return;
    }
    session.trackFolder = folder;
    try {
      const files = await trackFiles(folder);
      if (files.length) await useTracks(files, folder);
      else message = t('No track files in this folder. The app reads GPX, KML, GeoJSON and CSV.');
    } catch (e) {
      message = said(e);
    }
  }

  /** With `folder`, files that are no tracks and tracks from other days are left out. */
  async function useTracks(picked: string[], folder = '') {
    try {
      busy = READING_TRACKS;
      message = '';
      const columns: Record<string, CsvColumns> = {};
      // Files from the same device have the same columns, so each kind is asked for once.
      const kinds = new globalThis.Map<string, { layout: Layout; paths: string[] }>();
      for (const path of picked) {
        // In a folder, a file that cannot be read is reported with the others that are left out.
        const layout = await unclearCsv(path).catch((e) => {
          if (!folder) throw e;
          return null;
        });
        if (!layout) continue;
        const kind = [layout.delimiter, ...layout.names].join('\n');
        kinds.set(kind, { layout, paths: [...(kinds.get(kind)?.paths ?? []), path] });
      }
      const left = new Set<string>();
      for (const { layout, paths } of kinds.values()) {
        const chosen = await new Promise<CsvColumns | null>(
          (answer) => (asked = { path: paths[0], layout, files: paths.length, skippable: !!folder, answer }),
        );
        asked = null;
        if (!chosen && !folder) return;
        for (const path of paths) {
          if (chosen) columns[path] = chosen;
          else left.add(path);
        }
      }
      const shots = toMatch.map((p) => ({ path: p.path, taken: p.taken, zone: p.offset }));
      const found = await loadTracks(picked.filter((p) => !left.has(p)), columns, folder ? shots : null, report);
      if (!found) return;
      const name = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1)!;
      const { tracks, far } = found;
      if (tracks.length) {
        const names = tracks.length === 1 ? tracks[0].name : folder ? t('{0} tracks from {1}', tracks.length, name(folder)) : t('{0} track files', tracks.length);
        matching = { ...found, names };
      } else if (far) message = t('No track in this folder was recorded within a day of the photos. If the camera clock was that wrong, correct the times first or choose the track files themselves.');
      else if (found.skipped.length) message = t('No file in this folder holds a usable track: {0}', found.skipped.map(said).join('; '));
    } catch (e) {
      message = said(e);
    } finally {
      busy = '';
      progress = null;
    }
  }

  function applyMatch(found: Moved[]) {
    relocate(found);
    message = '';
    requestAnimationFrame(() => map.fit(found.map((f) => f.path)));
  }

  function undo() {
    pending = past.at(-1) ?? {};
    past = past.slice(0, -1);
    message = '';
  }

  function openHelp() {
    const searching = document.activeElement?.closest('.search');
    const reading = document.activeElement?.closest('[data-area="metadata"]');
    help = matching || asked ? 'track' : timing ? 'times' : naming ? 'names' : styling ? 'style' : detailing ? 'list' : reviewing ? 'save' : searching ? 'search' : aiming ? 'direction' : reading ? 'areas' : 'start';
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      aiming = false;
      if (stoppable) stop();
    }
    if (e.key !== 'F1') return;
    e.preventDefault();
    if (!help) openHelp();
  }

  function review() {
    reviewing = true;
    withPlaces = true;
    requestAnimationFrame(() => dialog?.showModal());
  }

  /** Says which files still tell where the photos were taken. */
  function remains(files: string[]) {
    const originals = files.filter((f) => f.endsWith('_original'));
    const parts = files.filter((f) => !f.endsWith('_original'));
    if (originals.length) parts.push(originals.length === 1 ? originals[0] : t('{0} kept originals (…_original)', originals.length));
    return parts.length ? ` ${t('The location is still in: {0}.', parts.join(', '))}` : '';
  }

  /** Says what the drive did not keep of the saved files, such as their date. */
  function losses(saved: { path: string; lost: string[] }[]) {
    const files = new globalThis.Map<string, string[]>();
    for (const { path, lost } of saved) {
      for (const what of lost) files.set(what, [...(files.get(what) ?? []), path.split(/[\\/]/).at(-1)!]);
    }
    return [...files].map(([what, names]) => ` ${t('Note for {0}: {1}.', names.length === 1 ? names[0] : count(names.length), said(what))}`).join('');
  }

  async function write() {
    busy = 'Saving…';
    dialog?.close();
    try {
      const results = await save(
        changes.map((p) => {
          const { at = null, ele = null } = pending[p.path];
          const { remove: all, undirect } = pending[p.path];
          const remove = all ? (withPlaces ? 'all' : 'gps') : undirect ? 'direction' : null;
          const texts = Object.fromEntries(Object.entries(p.texts).map(([id, t]) => [id, t.values]));
          return { path: p.path, remove, position: at, ele, direction: p.turned, texts };
        }),
        report,
      );
      const done = new Set(results.filter((r) => !r.error).map((r) => r.path));
      const written = new globalThis.Map(changes.filter((p) => done.has(p.path)).map((p) => [p.path, p]));
      const reread = new globalThis.Map(results.map((r) => [r.path, r.photo]));
      photos = photos.map((p) => {
        const now = written.get(p.path);
        if (!now) return p;
        const { at: position, view, direction, magnetic, ele, taken, offset } = now;
        return reread.get(p.path) ?? { ...p, position, view, direction, magnetic, ele, taken, offset, removable: p.removable || now.moved };
      });
      pending = Object.fromEntries(Object.entries(pending).filter(([path]) => !done.has(path)));
      past = [];
      saves += 1;
      const failed = results.filter((r) => r.error);
      message = failed.length
        ? t('{0} saved, {1} not saved: {2}', done.size, failed.length, failed.map((f) => `${f.path}: ${said(f.error)}`).join('; '))
        : t('{0} saved.', done.size);
      message += losses(results);
      message += remains(results.flatMap((r) => r.left));
    } catch (e) {
      message = said(e);
    } finally {
      busy = '';
      progress = null;
    }
  }
</script>

<svelte:window onkeydown={key} />

<div class={['app', { busy }]} style:--side="{side}px">
  <!-- The footer stays out of the lock, so that the reading can be stopped. -->
  <div class="work" inert={!!busy}>
  <header>
    <div class="buttons">
      <button title={t('Choose the folder with your photos')} onclick={choose}><FolderOpenIcon size={16} /><span class={{ label: folder }}>{t('Open folder')}</span></button>
    </div>
    <h1 title={folder}>{folder ? folder.split(/[\\/]/).filter(Boolean).at(-1) : 'geosetter-rs'}</h1>
    <div class="buttons" role="group" aria-label={t('Marker and photo location')}>
        <button class="assign" disabled={!marker || !selected.length} title={t('Assign: move the selected photos to the red marker. Needs a marker and selected photos.')} onclick={assign}>
          <MapPinCheckIcon size={16} />{plural(selected.length, 'Assign to 1 photo', 'Assign to {0} photos')}
        </button>
        <button
          role="switch" aria-checked={session.nameWithPosition} title={t('Place names too: when photos get a position, also offer the names of that place')}
          onclick={() => (session.nameWithPosition = !session.nameWithPosition)}
        ><MapPinnedIcon size={16} /><span class="label">{t('Place names too')}</span></button>
        <button
          disabled={!located.length} title={t('Remove location: take the location out of the selected photos. Needs selected photos that contain one.')}
          onclick={removeLocation}
        ><MapPinOffIcon size={16} /><span class="label">{t('Remove location')}</span></button>
        <button
          disabled={!placed.length} title={t('Add place names: write city, region and country into the selected photos. Needs selected photos with a position.')}
          onclick={addNames}
        ><SignpostIcon size={16} /><span class="label">{t('Add place names')}</span></button>
        <button
          disabled={!focused?.at} title={t('Marker from photo: put the red marker where the photo selected last was taken')}
          onclick={() => place(focused!.at!, focused!.ele)}
        >
          <ImageUpIcon size={16} /><span class="label">{t('Marker from photo')}</span>
        </button>
        <button disabled={step <= 0} title={t('Previous marker: move the red marker back to where it was before')} onclick={() => { step -= 1; showMarker = true; }}><ArrowLeftIcon size={16} /><span class="label">{t('Previous marker')}</span></button>
        <button disabled={step >= trail.length - 1} title={t('Next marker: move the red marker forward again, after Previous marker')} onclick={() => { step += 1; showMarker = true; }}><ArrowRightIcon size={16} /><span class="label">{t('Next marker')}</span></button>
        <button
          class="opens" aria-expanded={session.showFavorites} title={t('Favorites: open or close your list of saved places')}
          onclick={() => { session.showFavorites = !session.showFavorites; aiming = false; }}
        ><StarIcon size={16} /><span class="label">{t('Favorites')}</span></button>
    </div>
    <div class="buttons" role="group" aria-label={t('Direction')}>
        <button
          aria-pressed={aiming} disabled={!placed.length} title={t('Set direction: click on the map what the selected photos show. Needs selected photos with a position.')}
          onclick={() => (aiming = !aiming)}
        ><CrosshairIcon size={16} /><span class="label">{t('Set direction')}</span></button>
        <button
          disabled={!directed.length} title={t('Remove direction: take only the direction out of the selected photos, not their position. Needs selected photos with a direction.')}
          onclick={removeDirection}
        ><NavigationOffIcon size={16} /><span class="label">{t('Remove direction')}</span></button>
    </div>
    <div class="buttons" role="group" aria-label={t('Quick zoom')}>
        <button
          role="switch" aria-checked={session.zoomToSelected} title={t('Follow photo: zoom the map to the photos you select in the list')}
          onclick={() => { session.zoomToSelected = !session.zoomToSelected; follow(); }}
        ><LocateFixedIcon size={16} /><span class="label">{t('Follow photo')}</span></button>
        <button title={t('Zoom to all: show all placed photos on the map')} onclick={() => map.fit()}><MaximizeIcon size={16} /><span class="label">{t('Zoom to all')}</span></button>
        <button disabled={!selected.length} title={t('Zoom to selection: show the selected photos on the map')} onclick={() => map.fit(selected)}><FocusIcon size={16} /><span class="label">{t('Zoom to selection')}</span></button>
    </div>
    <div class="buttons end">
      <Menu label={t('Tracks and times')} title={t('Place photos by their capture time, or correct the times')}>
        {#snippet icon()}<RouteIcon size={16} />{/snippet}
        <button disabled={!toMatch.length} title={t('Place photos by their capture time along a GPS track')} onclick={openTrack}>
          <RouteIcon size={16} />{selected.length ? t('Match {0} selected to a track', toMatch.length) : t('Match all to a track')}
        </button>
        <button disabled={!toMatch.length} title={t('Choose a folder with tracks. Each selected photo, or each one if none is selected, is placed by the track that covers its capture time.')} onclick={openTrackFolder}>
          <FolderClockIcon size={16} />{t('Match to a track folder')}
        </button>
        <button disabled={!toMatch.length} title={t('Correct the capture times of the selected photos, or of all if none is selected')} onclick={() => { aiming = false; timing = true; }}><ClockIcon size={16} />{t('Correct times')}</button>
      </Menu>
      <Menu stay label={t('View')} title={t('Show or hide parts of the window, and choose the language')}>
        {#snippet icon()}<EyeIcon size={16} />{/snippet}
        <button role="switch" aria-checked={showMarker} title={t('Marker: show or hide the red marker')} onclick={() => (showMarker = !showMarker)}><MapPinIcon size={16} />{t('Marker')}</button>
        <button role="switch" aria-checked={session.showPhotos} title={t('Photo positions: show or hide the photos on the map')} onclick={() => (session.showPhotos = !session.showPhotos)}><ImagesIcon size={16} />{t('Photo positions')}</button>
        <button
          role="switch" aria-checked={session.showDirection} title={t('Selected direction: show or hide what the photo selected last covers, in pink')}
          onclick={() => (session.showDirection = !session.showDirection)}
        ><CompassIcon size={16} />{t('Selected direction')}</button>
        <button
          role="switch" aria-checked={session.showDirections} disabled={!session.showPhotos} title={t('Other directions: show or hide what the other photos cover, in blue. Needs Photo positions.')}
          onclick={() => (session.showDirections = !session.showDirections)}
        ><RadarIcon size={16} />{t('Other directions')}</button>
        <button role="switch" aria-checked={layout.shown.preview} title={t('Preview: show or hide the large picture of the photo selected last')} onclick={() => (layout.shown.preview = !layout.shown.preview)}><ImageIcon size={16} />{t('Preview')}</button>
        <button role="switch" aria-checked={layout.shown.metadata} title={t('Metadata: show or hide the data stored in the photo selected last')} onclick={() => (layout.shown.metadata = !layout.shown.metadata)}><TablePropertiesIcon size={16} />{t('Metadata')}</button>
        <label class="language">{t('Language')}
          <select aria-label={t('Language')} title={t('Language of the app')} value={i18n.language} onchange={(e) => chooseLanguage(e.currentTarget.value)}>
            {#each LANGUAGES as l (l.id)}<option value={l.id} lang={l.id}>{l.name}</option>{/each}
          </select>
        </label>
      </Menu>
      <button title={t('Map style: choose how the map looks')} onclick={() => (styling = true)}><LayersIcon size={16} /><span class="label">{t('Map style')}</span></button>
      <button title={t('Explains what you are doing now (F1)')} onclick={openHelp}><CircleQuestionMarkIcon size={16} /><span class="label">{t('Help')}</span></button>
    </div>
  </header>

  <aside aria-label={t('Photos')} bind:this={list}>
    <p><strong>{rest ? t('{0} of {1} photos', photos.length, photos.length + rest) : count(photos.length)}</strong> <span>{t('{0} selected', selected.length)}</span>
      <button class="choose" title={t('Details under the photos')} aria-label={t('Details under the photos')} onclick={() => (detailing = true)}><Settings2Icon size={16} /></button></p>
    {#if rest}<button class="filter" onclick={openRest}>{t('Read the other {0}', rest)}</button>{/if}
    <button class="filter" aria-pressed={session.onlyUnplaced} disabled={!photos.length && !session.onlyUnplaced} onclick={toggleUnplaced}>
      {t('Only without location ({0})', unplaced.size)}
    </button>
    {#if photos.length && !listed.size}<p>{t('No photos without a location.')}</p>{/if}
    <ul ondragstart={(e) => e.preventDefault()}>
      {#each shown as p (p.path)}
        <!-- Hidden rather than removed, so that previews are not loaded again. -->
        <li hidden={!listed.has(p.path)}>
          <button
            class="photo"
            data-path={p.path}
            title={p.name}
            aria-pressed={selected.includes(p.path)}
            onpointerdown={(e) => carry(e, p.path)}
            onclick={(e) => { (e.shiftKey ? pickRange : pick)(p.path, e.ctrlKey || e.metaKey); follow(); }}
          >
            <span class="picture">
              <Thumb path={p.path} />
              <span class="has">
                {#if p.at}<span role="img" title={t('Has a position')} aria-label={t('Has a position')}><MapPinIcon size={13} /></span>{/if}
                {#if hasPlaceName(p)}<span role="img" title={t('Has place names')} aria-label={t('Has place names')}><SignpostIcon size={13} /></span>{/if}
                {#if p.direction !== null}<span role="img" title={t('Has a direction')} aria-label={t('Has a direction')}><CompassIcon size={13} /></span>{/if}
              </span>
            </span>
            {#if layout.details.includes('name')}<span class="name">{p.name}</span>{/if}
            {#each lines(p, layout.details) as line, i (i)}<span class="detail" title={line}>{line}</span>{/each}
            {#if p.error}<span class="tag warn" title={said(p.error)}>{t('Unreadable')}</span>
            {:else if p.changed}<span class="tag warn">{t('Changed')}</span>
            {:else if !p.at}<span class="tag">{t('Not placed')}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </aside>

  <Divider bind:width={side} />

  <main>
    <Areas photo={focused} {saves} onedit={editText}>
      <div class="canvas">
        <Map
          bind:this={map} photos={shown} {selected} {marker} showPhotos={session.showPhotos}
          showDirection={session.showDirection} showDirections={session.showDirections} {aiming}
          onplace={click} onpick={pickOnMap} onview={(path, view) => setView([path], view)} onmove={moveOnMap}
        />
        <Search onfound={found} />
        {#if session.showFavorites && !aiming}<Favorites marker={marker && trail[step]} onpick={visit} />{/if}
        <p class="hint" aria-live="polite">{hint}</p>
      </div>
    </Areas>
  </main>
  </div>

  <footer>
    <p aria-live="polite">{(busy && t(busy)) || message || (changes.length ? t('{0} with unsaved changes', changes.length) : t('No unsaved changes'))}</p>
    {#if progress?.[1]}
      <span class="count">{t('{0} of {1}', ...progress)}</span>
      <progress aria-label={busy && t(busy)} value={progress[0]} max={progress[1]}></progress>
    {/if}
    {#if stoppable}<button class="stop" title={t('Esc')} onclick={stop}>{t('Stop')}</button>{/if}
    <button disabled={!!busy || !past.length} title={t('Take back the last change that is not saved yet')} onclick={undo}><Undo2Icon size={16} />{t('Undo last change')}</button>
    <button class="primary" disabled={!!busy || !changes.length} title={t('Check the list of changes, then write them to the photos')} onclick={review}><SaveIcon size={16} />{t('Review and save')}</button>
  </footer>
</div>

{#if carried}
  <p class="carried" style:left="{carried.x}px" style:top="{carried.y}px">{count(carried.paths.length)}</p>
{/if}
{#if hovering}<p class="hovering">{t('Drop a folder with photos, or track files')}</p>{/if}

{#if asked}
  {#key asked}<Columns path={asked.path} layout={asked.layout} files={asked.files} skippable={asked.skippable} onclose={asked.answer} onhelp={openHelp} />{/key}
{/if}

{#if matching}
  <Match photos={toMatch} {...matching} onapply={applyMatch} onhelp={openHelp} onclose={() => (matching = null)} />
{/if}

{#if timing}
  <Times photos={toMatch} {focused} onapply={setTimes} onhelp={openHelp} onclose={() => (timing = false)} />
{/if}

{#if detailing}
  <Details onclose={() => (detailing = false)} />
{/if}

{#if naming}
  <PlaceNames photos={naming.photos} moved={naming.moved} note={naming.note} onapply={useNames} onhelp={openHelp} onclose={() => (naming = null)} />
{/if}

{#if styling}
  <MapStyle onclose={() => (styling = false)} />
{/if}

{#if help}
  <Help bind:topic={help} onclose={() => (help = '')} />
{/if}

{#if reviewing}
  <dialog bind:this={dialog} onclose={() => (reviewing = false)}>
    <h2>{t('Save {0}?', count(changes.length))}</h2>
    <table>
      <thead><tr><th>{t('Photo')}</th><th>{t('Field')}</th><th>{t('Now')}</th><th>{t('After saving')}</th></tr></thead>
      <tbody>
        {#each rows as r (r.photo + r.field)}
          <tr><td>{r.photo}</td><td>{r.field}</td><td>{r.now}</td><td>{r.then}</td></tr>
        {/each}
      </tbody>
    </table>
    {#if removing.length}
      {#if removing.some((p) => p.places.length)}
        <label><input type="checkbox" bind:checked={withPlaces} /> {t('Remove place names too, such as city and country')}</label>
      {/if}
      <p><strong>{t('The kept originals still hold the location.')}</strong> {t('Delete the files ending in _original before you pass on the folder. Titles, descriptions, keywords and file names are not changed and may name a place.')}</p>
    {/if}
    <p>{t('The first original of each file is kept, with _original added to its name. An altitude already in a photo stays unless you matched it to a track or took the marker from another photo or a favorite.')}</p>
    <div class="actions">
      <button onclick={() => dialog?.close()}>{t('Cancel')}</button>
      <button class="primary" onclick={write}>{t('Save')}</button>
    </div>
  </dialog>
{/if}

<style>
  :global(:root) { --paper: #e6ece6; --panel: #f7faf6; --ink: #16302b; --muted: #4c625b; --line: #c6d2ca; --accent: #0e5a4a; --on: #fff; --warn: #fbe3bc; --warnink: #6e3c00; --pin: #c4201d; --sel: #b4156b; color-scheme: light dark; }
  @media (prefers-color-scheme: dark) {
    :global(:root) { --paper: #0f1d1a; --panel: #182925; --ink: #e4eee9; --muted: #a5bab2; --line: #35504a; --accent: #84d6ba; --on: #0b2a22; --warn: #4b3412; --warnink: #ffd394; --sel: #ff7dbb; }
  }
  :global(body) { margin: 0; background: var(--paper); color: var(--ink); font: 15px/1.4 system-ui, sans-serif; }
  .app { display: grid; grid-template: 'head head head' auto 'side split main' minmax(0, 1fr) 'foot foot foot' auto / var(--side) 10px minmax(0, 1fr); height: 100vh; }
  /* The locked part ignores the mouse, so the cursor of the app shows through. */
  .busy, .busy button:disabled { cursor: wait; }
  .work { display: contents; }
  header, footer { display: flex; align-items: center; gap: 12px; padding: 8px 16px; }
  /* One bar. Groups are set apart by lines; only the main action and the menus carry words. */
  header { grid-area: head; flex-wrap: wrap; gap: 4px 0; padding: 4px 8px; background: var(--panel); border-bottom: 1px solid var(--line); }
  footer { grid-area: foot; background: var(--warn); color: var(--warnink); }
  h1 { margin: 0 12px 0 4px; max-width: 170px; overflow: hidden; font-size: 16px; text-overflow: ellipsis; white-space: nowrap; }
  .language { justify-content: space-between; margin: 6px 0 0; padding: 6px 8px 0; border-top: 1px solid var(--line); font-weight: 400; }
  header select { min-height: 32px; padding: 0 8px; border: 1px solid var(--muted); border-radius: 6px; background: var(--panel); color: inherit; font: inherit; }
  header select:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
  footer p { margin: 0 auto 0 0; font-weight: 600; max-height: 4em; overflow: auto; }
  .count { font-variant-numeric: tabular-nums; }
  progress { width: min(320px, 30vw); height: 10px; accent-color: var(--accent); }
  aside { grid-area: side; overflow: auto; background: var(--panel); padding: 0 6px 0 12px; }
  aside p { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
  .choose { display: grid; place-items: center; min-height: 30px; padding: 0 7px; }
  aside p span { color: var(--muted); }
  .stop { border: 1px solid currentColor; }
  .filter { width: 100%; margin-bottom: 12px; border: 1px solid var(--muted); }
  .filter[aria-pressed='true'], .filter[aria-pressed='true']:hover { background: var(--accent); color: var(--on); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(100px, 1fr)); gap: 10px; }
  main { grid-area: main; display: flex; flex-direction: column; min-width: 0; }
  .buttons { display: flex; align-items: center; gap: 2px; }
  .buttons[role='group'] { padding: 0 6px; border-left: 1px solid var(--line); }
  .end { margin-left: auto; padding-left: 6px; border-left: 1px solid var(--line); }
  .buttons > button { position: relative; min-height: 34px; padding: 0 8px; }
  .buttons > button:disabled { opacity: 1; }
  .buttons > button:disabled > :global(svg) { opacity: 0.4; }
  /* The name appears at once below the mouse or the keyboard focus; the title explains more. */
  .label { position: absolute; top: calc(100% + 6px); left: 0; z-index: 5; padding: 4px 8px; border-radius: 4px; background: var(--ink); color: var(--panel); font-weight: 600; white-space: nowrap; pointer-events: none; }
  .end .label { right: 0; left: auto; }
  button:not(:focus-visible, :hover) > .label { width: 1px; height: 1px; padding: 0; overflow: hidden; clip-path: inset(50%); }
  .canvas { position: relative; flex: 1; }
  .hint { position: absolute; left: 10px; top: 66px; margin: 0; max-width: 70%; padding: 10px 14px; border-radius: 6px; background: var(--ink); color: var(--panel); font-weight: 600; pointer-events: none; }
  .hint:empty { display: none; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  button[aria-pressed='true'] { background: var(--line); }
  header button, footer button { display: flex; align-items: center; gap: 6px; }
  button :global(svg) { flex: none; }
  /* Switches show their state, so that they do not look like actions. */
  [role='switch'] { font-weight: 400; }
  [role='switch']::before { content: ''; box-sizing: border-box; width: 26px; height: 14px; border: 1px solid var(--muted); border-radius: 7px; background: radial-gradient(circle at 6px 50%, var(--muted) 4px, transparent 4.5px); }
  [role='switch'][aria-checked='true']::before { border-color: var(--accent); background: radial-gradient(circle at 18px 50%, var(--on) 4px, var(--accent) 4.5px); }
  /* In the bar, a switch is an icon that stays filled in. */
  .buttons > [role='switch']::before { display: none; }
  .buttons > [role='switch'][aria-checked='true'], .opens[aria-expanded='true'] { background: var(--line); box-shadow: inset 0 -2px var(--accent); }
  button:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
  .assign, .assign:hover:not(:disabled) { background: var(--pin); color: #fff; }
  .buttons > .assign:disabled { background: var(--line); color: var(--ink); opacity: 0.6; }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  li { min-width: 0; } /* Long file names must not widen a column and push photos out of the list. */
  .photo { -webkit-user-select: none; user-select: none; scroll-margin: 10px; display: flex; flex-direction: column; gap: 2px; width: 100%; padding: 3px; text-align: left; font-weight: 400; font-size: 13px; }
  .photo[aria-pressed='true'] { outline: 3px solid var(--sel); background: transparent; }
  .name { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .detail { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; color: var(--muted); font-size: 12px; line-height: 1.3; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .picture { position: relative; }
  /* On a plate of its own, so that the icons can be told on any photo. */
  .has { position: absolute; right: 3px; bottom: 3px; display: flex; gap: 3px; padding: 2px 3px; border-radius: 4px; background: var(--panel); color: var(--ink); }
  .has:not(:has(span)) { display: none; }
  .has span { display: grid; }
  .tag { color: var(--muted); }
  .warn { background: var(--warn); color: var(--warnink); border-radius: 3px; padding: 0 4px; align-self: start; }
  .carried { position: fixed; z-index: 10; margin: 14px 0 0 14px; padding: 6px 12px; border-radius: 6px; background: var(--ink); color: var(--panel); font-weight: 600; pointer-events: none; }
  .hovering { position: fixed; inset: 12px; z-index: 10; display: grid; place-items: center; margin: 0; border: 3px dashed var(--accent); border-radius: 12px; background: color-mix(in srgb, var(--panel) 85%, transparent); font-size: 20px; font-weight: 600; pointer-events: none; }
  dialog { max-width: min(700px, 90vw); border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  table { border-collapse: collapse; font-variant-numeric: tabular-nums; }
  td { white-space: pre-line; overflow-wrap: anywhere; }
  th, td { text-align: left; vertical-align: top; padding: 4px 16px 4px 0; border-bottom: 1px solid var(--line); }
  label { display: flex; align-items: center; gap: 8px; margin-top: 12px; font-weight: 600; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
