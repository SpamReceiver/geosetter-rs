<script lang="ts">
  import { loadTrack, openFolder, pickFolder, pickTracks, save, type LatLon, type Photo, type Progress, type TrackPoint } from './api';
  import Map from './Map.svelte';
  import Match from './Match.svelte';
  import Thumb from './Thumb.svelte';

  type Pending = Record<string, { at: LatLon; ele: number | null }>;

  let photos = $state.raw<Photo[]>([]);
  let folder = $state('');
  let selected = $state.raw<string[]>([]);
  let pending = $state.raw<Pending>({});
  let past = $state.raw<Pending[]>([]);
  // Every marker position so far, for Previous and Next. `ele` is set if it came from a photo.
  let trail = $state.raw<{ at: LatLon; ele: number | null }[]>([]);
  let step = $state(-1);
  let showMarker = $state(true);
  let showPhotos = $state(true);
  let busy = $state('');
  let progress = $state.raw<Progress | null>(null);
  let message = $state('');
  let reviewing = $state(false);
  let matching = $state.raw<{ track: TrackPoint[]; names: string } | null>(null);
  let map: Map;
  let dialog = $state<HTMLDialogElement>();

  let shown = $derived(
    photos.map((p) => ({ ...p, at: pending[p.path]?.at ?? p.position, changed: p.path in pending })),
  );
  let focused = $derived(shown.find((p) => p.path === selected.at(-1)));
  let marker = $derived(showMarker && step >= 0 ? trail[step].at : null);
  // The selected photos, or all of them if none is selected.
  let toMatch = $derived(shown.filter((p) => !p.error && (!selected.length || selected.includes(p.path))));
  let changes = $derived(shown.filter((p) => p.changed));

  const format = (at: LatLon | null) => (at ? `${at[0].toFixed(5)}, ${at[1].toFixed(5)}` : 'Not set');

  // A report can arrive after the work has ended; it must not bring the bar back.
  function report(p: Progress) {
    if (busy) progress = p;
  }

  async function choose() {
    if (changes.length && !confirm('Discard the unsaved changes?')) return;
    const picked = await pickFolder();
    if (!picked) return;
    busy = 'Reading photos…';
    message = '';
    try {
      photos = await openFolder(picked, report);
      folder = picked;
      selected = [];
      pending = {};
      past = [];
      if (!photos.length) message = 'No photos in this folder.';
      // Wait for the list to reach the map before fitting it.
      requestAnimationFrame(() => map.fit());
    } catch (e) {
      message = String(e);
    } finally {
      busy = '';
      progress = null;
    }
  }

  function pick(path: string, more: boolean) {
    if (!more) selected = [path];
    else if (selected.includes(path)) selected = selected.filter((p) => p !== path);
    else selected = [...selected, path];
  }

  function place(at: LatLon, ele: number | null = null) {
    trail = [...trail.slice(0, step + 1), { at, ele }];
    step = trail.length - 1;
    showMarker = true;
  }

  function assign() {
    if (!marker) return;
    past = [...past, pending];
    const next = { ...pending };
    for (const path of selected) next[path] = trail[step];
    pending = next;
  }

  async function openTrack() {
    try {
      const picked = await pickTracks();
      if (!picked?.length) return;
      busy = 'Reading track…';
      message = '';
      const track = await loadTrack(picked);
      const name = picked[0].split(/[\\/]/).at(-1)!;
      matching = { track, names: picked.length === 1 ? name : `${picked.length} track files` };
    } catch (e) {
      message = String(e);
    } finally {
      busy = '';
    }
  }

  function applyMatch(found: { path: string; at: LatLon; ele: number | null }[]) {
    past = [...past, pending];
    pending = { ...pending, ...Object.fromEntries(found.map(({ path, at, ele }) => [path, { at, ele }])) };
    message = '';
    requestAnimationFrame(() => map.fit(found.map((f) => f.path)));
  }

  function undo() {
    pending = past.at(-1) ?? {};
    past = past.slice(0, -1);
  }

  async function review() {
    reviewing = true;
    requestAnimationFrame(() => dialog?.showModal());
  }

  async function write() {
    busy = 'Saving…';
    dialog?.close();
    try {
      const results = await save(
        changes.map((p) => ({ path: p.path, lat: p.at![0], lon: p.at![1], ele: pending[p.path].ele })),
        report,
      );
      const done = new Set(results.filter((r) => !r.error).map((r) => r.path));
      photos = photos.map((p) =>
        done.has(p.path) ? { ...p, position: pending[p.path].at, ele: pending[p.path].ele ?? p.ele } : p,
      );
      pending = Object.fromEntries(Object.entries(pending).filter(([path]) => !done.has(path)));
      past = [];
      const failed = results.filter((r) => r.error);
      message = failed.length
        ? `${done.size} saved, ${failed.length} not saved: ${failed.map((f) => `${f.path}: ${f.error}`).join('; ')}`
        : `${done.size} saved.`;
    } catch (e) {
      message = String(e);
    } finally {
      busy = '';
      progress = null;
    }
  }
</script>

<div class="app" inert={!!busy}>
  <header>
    <h1 title={folder}>{folder ? folder.split(/[\\/]/).filter(Boolean).at(-1) : 'geosetter-rs'}</h1>
    <button disabled={!toMatch.length} onclick={openTrack}>
      Match {selected.length ? `${toMatch.length} selected` : 'all'} to a track
    </button>
    <button onclick={choose}>Open folder</button>
  </header>

  <aside aria-label="Photos">
    <p><strong>{photos.length} photos</strong> <span>{selected.length} selected</span></p>
    <ul>
      {#each shown as p (p.path)}
        <li>
          <button
            class="photo"
            aria-pressed={selected.includes(p.path)}
            onclick={(e) => pick(p.path, e.ctrlKey || e.metaKey || e.shiftKey)}
          >
            <Thumb path={p.path} />
            <span class="name">{p.name}</span>
            {#if p.error}<span class="tag warn" title={p.error}>Unreadable</span>
            {:else if p.changed}<span class="tag warn">Changed</span>
            {:else if !p.at}<span class="tag">Not placed</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </aside>

  <main>
    <div class="toolbar" role="toolbar" aria-label="Map">
      <button aria-pressed={showMarker} onclick={() => (showMarker = !showMarker)}>Marker</button>
      <button class="assign" disabled={!marker || !selected.length} onclick={assign}>
        Assign to {selected.length} {selected.length === 1 ? 'photo' : 'photos'}
      </button>
      <button disabled={!focused?.at} onclick={() => place(focused!.at!, pending[focused!.path]?.ele ?? focused!.ele)}>
        Marker from photo
      </button>
      <button disabled={step <= 0} onclick={() => { step -= 1; showMarker = true; }}>Previous</button>
      <button disabled={step >= trail.length - 1} onclick={() => { step += 1; showMarker = true; }}>Next</button>
      <span class="gap"></span>
      <button aria-pressed={showPhotos} onclick={() => (showPhotos = !showPhotos)}>Photo positions</button>
      <button onclick={() => map.fit()}>Zoom to all</button>
      <button disabled={!selected.length} onclick={() => map.fit(selected)}>Zoom to selection</button>
    </div>
    <div class="canvas">
      <Map bind:this={map} photos={shown} {selected} {marker} {showPhotos} onplace={(at) => place(at)} onpick={pick} />
    </div>
    {#if focused}
      <dl>
        <dt>File</dt><dd>{focused.name}</dd>
        <dt>Taken</dt><dd>{focused.taken ?? 'Unknown'}</dd>
        <dt>Position</dt><dd>{format(focused.at)}</dd>
      </dl>
    {/if}
  </main>

  <footer>
    <p aria-live="polite">{busy || message || (changes.length ? `${changes.length} with unsaved changes` : 'No unsaved changes')}</p>
    {#if progress?.[1]}
      <span class="count">{progress[0]} of {progress[1]}</span>
      <progress aria-label={busy} value={progress[0]} max={progress[1]}></progress>
    {/if}
    <button disabled={!past.length} onclick={undo}>Undo last change</button>
    <button class="primary" disabled={!changes.length} onclick={review}>Review and save</button>
  </footer>
</div>

{#if matching}
  <Match photos={toMatch} {...matching} onapply={applyMatch} onclose={() => (matching = null)} />
{/if}

{#if reviewing}
  <dialog bind:this={dialog} onclose={() => (reviewing = false)}>
    <h2>Save {changes.length} {changes.length === 1 ? 'photo' : 'photos'}?</h2>
    <table>
      <thead><tr><th>Photo</th><th>Old position</th><th>New position</th></tr></thead>
      <tbody>
        {#each changes as p (p.path)}
          <tr><td>{p.name}</td><td>{format(p.position)}</td><td>{format(p.at)}</td></tr>
        {/each}
      </tbody>
    </table>
    <p>The first original of each file is kept as <code>name_original</code>. An altitude already in a photo stays unless you matched it to a track or took the marker from another photo.</p>
    <div class="actions">
      <button onclick={() => dialog?.close()}>Cancel</button>
      <button class="primary" onclick={write}>Save</button>
    </div>
  </dialog>
{/if}

<style>
  :global(:root) { --paper: #e6ece6; --panel: #f7faf6; --ink: #16302b; --muted: #4c625b; --line: #c6d2ca; --accent: #0e5a4a; --on: #fff; --warn: #fbe3bc; --warnink: #6e3c00; --pin: #c4201d; --sel: #b4156b; color-scheme: light dark; }
  @media (prefers-color-scheme: dark) {
    :global(:root) { --paper: #0f1d1a; --panel: #182925; --ink: #e4eee9; --muted: #a5bab2; --line: #35504a; --accent: #84d6ba; --on: #0b2a22; --warn: #4b3412; --warnink: #ffd394; --sel: #ff7dbb; }
  }
  :global(body) { margin: 0; background: var(--paper); color: var(--ink); font: 15px/1.4 system-ui, sans-serif; }
  .app { display: grid; grid-template: 'head head' auto 'side main' minmax(0, 1fr) 'foot foot' auto / 270px minmax(0, 1fr); height: 100vh; }
  header, footer { display: flex; align-items: center; gap: 12px; padding: 8px 16px; }
  header { grid-area: head; }
  footer { grid-area: foot; background: var(--warn); color: var(--warnink); }
  h1 { margin: 0 auto 0 0; font-size: 20px; }
  footer p { margin: 0 auto 0 0; font-weight: 600; max-height: 4em; overflow: auto; }
  .count { font-variant-numeric: tabular-nums; }
  progress { width: min(320px, 30vw); height: 10px; accent-color: var(--accent); }
  aside { grid-area: side; overflow: auto; background: var(--panel); padding: 0 12px; }
  aside p { display: flex; justify-content: space-between; }
  aside p span { color: var(--muted); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  main { grid-area: main; display: flex; flex-direction: column; min-width: 0; }
  .toolbar { display: flex; flex-wrap: wrap; gap: 4px; padding: 6px 8px; background: var(--panel); }
  .gap { width: 12px; }
  .canvas { position: relative; flex: 1; }
  dl { display: flex; flex-wrap: wrap; gap: 4px 8px; margin: 0; padding: 8px 16px; background: var(--panel); }
  dt { color: var(--muted); }
  dd { margin: 0 16px 0 0; font-weight: 600; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  button[aria-pressed='true'] { background: var(--line); }
  button:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
  .assign, .assign:hover:not(:disabled) { background: var(--pin); color: #fff; }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  .photo { display: flex; flex-direction: column; gap: 2px; width: 100%; padding: 3px; text-align: left; font-weight: 400; font-size: 13px; }
  .photo[aria-pressed='true'] { outline: 3px solid var(--sel); background: transparent; }
  .name { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .tag { color: var(--muted); }
  .warn { background: var(--warn); color: var(--warnink); border-radius: 3px; padding: 0 4px; align-self: start; }
  dialog { max-width: min(700px, 90vw); border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  table { border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th, td { text-align: left; padding: 4px 16px 4px 0; border-bottom: 1px solid var(--line); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
