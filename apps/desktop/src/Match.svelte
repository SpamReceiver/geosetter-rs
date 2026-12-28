<script lang="ts">
  import { onMount } from 'svelte';
  import { matchTrack, trackTimeAt, type LatLon, type Match, type Photo, type TrackPoint } from './api';
  import Map from './Map.svelte';
  import Thumb from './Thumb.svelte';

  type Shown = Photo & { at: LatLon | null };
  type Props = {
    photos: Shown[];
    track: TrackPoint[];
    names: string;
    onapply: (found: { path: string; at: LatLon; ele: number | null }[]) => void;
    onhelp: () => void;
    onclose: () => void;
  };
  let { photos, track, names, onapply, onhelp, onclose }: Props = $props();

  const LIMIT = 180 * 60; // reach of the slider in seconds
  const here = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const places = Intl.supportedValuesOf('timeZone');
  const offsets = ['-12:00', '-11:00', '-10:00', '-09:30', '-09:00', '-08:00', '-07:00', '-06:00', '-05:00', '-04:00', '-03:30', '-03:00', '-02:00', '-01:00', '+00:00', '+01:00', '+02:00', '+03:00', '+03:30', '+04:00', '+04:30', '+05:00', '+05:30', '+05:45', '+06:00', '+06:30', '+07:00', '+08:00', '+08:45', '+09:00', '+09:30', '+10:00', '+10:30', '+11:00', '+12:00', '+12:45', '+13:00', '+14:00'];

  let zone = $state('');
  let gap = $state(300);
  let correction = $state(0);
  let replace = $state(false);
  let found = $state.raw<Match[]>([]);
  let error = $state('');
  let referring = $state(false);
  let reference = $state('');
  let clock = $state('');
  let hint = $state('');
  let dialog: HTMLDialogElement;
  let map: Map;

  const count = (n: number) => `${n} ${n === 1 ? 'photo' : 'photos'}`;

  let unzoned = $derived(photos.filter((p) => p.taken && !p.offset).length);
  let placed = $derived(photos.filter((p) => p.at).length);
  let byPath = $derived(new globalThis.Map(found.map((m) => [m.path, m])));
  let usable = $derived(new Set(photos.filter((p) => replace || !p.at).map((p) => p.path)));
  let hits = $derived(found.filter((m) => m.position && usable.has(m.path)));
  let onMap = $derived(photos.map((p) => ({ ...p, at: byPath.get(p.path)?.position ?? null })));

  let result = $derived.by(() => {
    if (error) return error;
    if (unzoned && !zone) return `Choose the camera time zone: ${count(unzoned)} did not store one.`;
    const parts = [`${count(hits.length)} on the track`];
    const undated = found.filter((m) => m.time === null).length;
    const outside = found.filter((m) => m.time !== null && !m.position).length;
    const kept = found.filter((m) => m.position).length - hits.length;
    if (outside) parts.push(`${count(outside)} outside it or in a gap`);
    if (undated) parts.push(`${count(undated)} without a capture time`);
    if (kept) parts.push(`${count(kept)} already placed`);
    return parts.join(', ') + (parts.length > 1 ? '. The others stay as they are.' : '.');
  });

  // The track is drawn in pieces, split where gaps are not filled.
  let lines = $derived.by(() => {
    const out: LatLon[][] = [];
    track.forEach(([time, lat, lon], i) => {
      if (!i || time - track[i - 1][0] > gap) out.push([]);
      out.at(-1)!.push([lat, lon]);
    });
    return out;
  });

  // Timeline: a little wider than the track, so that photos just outside it are visible.
  let start = $derived(track[0][0]);
  let end = $derived(track.at(-1)![0]);
  let margin = $derived(Math.max((end - start) * 0.12, 60));
  const percent = (time: number) => ((time - start + margin) / (end - start + 2 * margin)) * 100;

  // One point per pixel is plenty.
  let sample = $derived(track.filter((_, i) => i % Math.ceil(track.length / 1500) === 0 || i === track.length - 1));
  let heights = $derived.by(() => {
    let [low, high] = [Infinity, -Infinity];
    for (const p of sample) if (p[3] !== null) [low, high] = [Math.min(low, p[3]), Math.max(high, p[3])];
    return { low, range: Math.max(high - low, 20) };
  });
  const height = (ele: number | null) => (ele === null || !isFinite(heights.low) ? 90 : 90 - ((ele - heights.low) / heights.range) * 70);
  let profile = $derived.by(() => {
    let line = '';
    let area = '';
    let first = '';
    sample.forEach(([time, , , ele], i) => {
      const x = (percent(time) * 10).toFixed(1);
      const point = `${x} ${height(ele).toFixed(1)}`;
      const fresh = !i || time - sample[i - 1][0] > Math.max(gap, ((end - start) / sample.length) * 3);
      if (fresh && first) area += `V100H${first}Z`;
      if (fresh) first = x;
      line += (fresh ? 'M' : 'L') + point;
      area += (fresh ? 'M' : 'L') + point;
    });
    return { line, area: `${area}V100H${first}Z` };
  });
  let pins = $derived(
    found.flatMap((m) => {
      if (m.time === null) return [];
      const left = percent(m.time);
      if (left < 0 || left > 100) return [];
      return [{ path: m.path, left, hit: !!m.position, top: m.position ? height(m.ele) : 90 }];
    }),
  );
  // Each preview starts ExifTool once, so large sets get plain lines.
  let previews = $derived(photos.length <= 40);

  let shownZone = $derived(zone || photos.find((p) => p.offset)?.offset || '+00:00');
  function format(time: number, date = false) {
    const style: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' };
    if (date) Object.assign(style, { day: 'numeric', month: 'short', year: 'numeric' });
    const fixed = shownZone.match(/^([+-])(\d\d):(\d\d)$/);
    const shift = fixed ? (Number(fixed[2]) * 60 + Number(fixed[3])) * (fixed[1] === '-' ? -60 : 60) : 0;
    const timeZone = fixed || shownZone === 'Z' ? 'UTC' : shownZone;
    return new Intl.DateTimeFormat('en-GB', { ...style, timeZone }).format((time + shift) * 1000);
  }
  let photoSpan = $derived.by(() => {
    const times = found.flatMap((m) => (m.time === null ? [] : [m.time])).sort((a, b) => a - b);
    return times.length ? `${format(times[0], true)} to ${format(times.at(-1)!, true)}` : '';
  });

  let clockText = $derived.by(() => {
    if (!correction) return 'Camera clock is correct';
    let rest = Math.abs(correction);
    const parts: string[] = [];
    for (const [unit, size] of [['d', 86400], ['h', 3600], ['min', 60], ['s', 1]] as const) {
      const n = Math.floor(rest / size);
      if (n) parts.push(`${n} ${unit}`);
      rest %= size;
    }
    return `Camera clock was ${parts.join(' ')} ${correction > 0 ? 'slow' : 'fast'}`;
  });

  onMount(() => {
    dialog.showModal();
    dialog.querySelector('select')?.focus();
    // The map measures itself after the dialog has its size.
    requestAnimationFrame(() => map.fit());
  });

  let asked = 0;
  $effect(() => {
    const shots = photos.map((p) => ({ path: p.path, taken: p.taken, zone: p.offset ?? (zone || null) }));
    const turn = ++asked;
    matchTrack(shots, correction, gap)
      .then((m) => {
        // While sliding, an older answer may arrive late.
        if (turn === asked) [found, error] = [m, ''];
      })
      .catch((e) => {
        if (turn === asked) error = String(e);
      });
  });

  const civil = (text: string) => Date.parse(`${text.trim().replace(' ', 'T')}Z`) / 1000;
  const taken = (path: string) =>
    (photos.find((p) => p.path === path)?.taken ?? '').replace(/^(\d+):(\d+):/, '$1-$2-').replace(' ', 'T');

  function refer(path: string) {
    reference = path;
    clock = taken(path);
    hint = '';
  }

  function useClock() {
    const seconds = civil(clock) - civil(taken(reference));
    if (!Number.isFinite(seconds)) hint = 'Enter a date and time.';
    else {
      correction = Math.round(seconds);
      referring = false;
    }
  }

  async function usePlace(at: LatLon) {
    if (!referring) return;
    const time = byPath.get(reference)?.time;
    if (time == null) {
      hint = 'Choose the camera time zone first.';
      return;
    }
    try {
      const pass = await trackTimeAt(at, time, gap);
      if (!pass || pass.metres > 500) {
        hint = 'The track does not pass there. Click closer to the line.';
        return;
      }
      correction += pass.time - time;
      referring = false;
    } catch (e) {
      hint = String(e);
    }
  }

  function apply() {
    onapply(hits.map((m) => ({ path: m.path, at: m.position!, ele: m.ele })));
    dialog.close();
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="match-title">
  <header>
    <h1 id="match-title">Match photos to a track</h1>
    <p>{count(photos.length)} and {names}</p>
    <button class="help" title="F1" onclick={onhelp}>Help</button>
  </header>

  <div class="top">
    <div class={['canvas', { aim: referring }]}>
      <Map bind:this={map} photos={onMap} selected={referring ? [reference] : []} marker={null} showPhotos={true} {lines} onplace={usePlace} onpick={(path) => referring && refer(path)} />
    </div>
    <div class="side">
      {#if unzoned}
        <label>Camera time zone
          <select bind:value={zone}>
            <option value="" disabled>Choose…</option>
            <option value={here}>This computer: {here}</option>
            <optgroup label="Fixed offset">
              {#each offsets as o (o)}<option value={o}>UTC{o}</option>{/each}
            </optgroup>
            <optgroup label="Places, summer time by date">
              {#each places as p (p)}{#if p !== here}<option value={p}>{p}</option>{/if}{/each}
            </optgroup>
          </select>
        </label>
        {#if photos.some((p) => p.offset)}<p>Photos that store their own time zone keep it.</p>{/if}
      {:else}
        <p>The photos store their own time zone.</p>
      {/if}
      <label>Fill gaps in the track up to
        <select bind:value={gap}>
          <option value={300}>5 minutes</option>
          <option value={900}>15 minutes</option>
          <option value={3600}>60 minutes</option>
        </select>
      </label>
      {#if placed}
        <label class="check"><input type="checkbox" bind:checked={replace} />Replace the position of {count(placed)} already placed</label>
      {/if}

      <h2>Not sure about the camera clock?</h2>
      {#if !referring}
        <p>Choose a photo you can place exactly, or one that shows a correct clock. The correction is worked out for you.</p>
        <button class="line" onclick={() => { referring = true; refer(photos.find((p) => p.taken)?.path ?? ''); }} disabled={!photos.some((p) => p.taken)}>Use a reference photo</button>
      {:else}
        <label {@attach (node) => node.scrollIntoView()}>Reference photo
          <select value={reference} onchange={(e) => refer(e.currentTarget.value)}>
            {#each photos.filter((p) => p.taken) as p (p.path)}<option value={p.path}>{p.name}</option>{/each}
          </select>
        </label>
        {#key reference}<div class="preview"><Thumb path={reference} /></div>{/key}
        <p>Click the track on the map where it was taken, or enter the time a clock in the photo shows:</p>
        <label>Correct time, in the camera time zone
          <input type="datetime-local" step="1" bind:value={clock} />
        </label>
        <p class="hint" aria-live="polite">{hint}</p>
        <div class="row">
          <button class="line" onclick={useClock}>Use this time</button>
          <button onclick={() => (referring = false)}>Cancel reference</button>
        </div>
      {/if}
    </div>
  </div>

  <section aria-label="Camera clock">
    <div class="spread">
      <h2 class="clock" aria-live="polite">{clockText}</h2>
      <p>Slide until the photos sit where you took them.</p>
    </div>
    <div class="timeline">
      <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
        <path d={profile.area} fill="var(--sel)" fill-opacity="0.16" />
        <path d={profile.line} fill="none" stroke="var(--sel)" stroke-width="2.5" vector-effect="non-scaling-stroke" />
      </svg>
      {#each pins as p (p.path)}
        <span class={['pin', { hit: p.hit }]} style:left="{p.left}%" style:top="{p.top}%">
          {#if previews}<span class="shot"><Thumb path={p.path} /></span>{/if}
        </span>
      {/each}
    </div>
    <div class="spread small">
      <span>Track: {format(start, true)} to {format(end, true)}{zone || !unzoned ? '' : ' UTC'}</span>
      {#if photoSpan}<span>Photos: {photoSpan}</span>{/if}
    </div>
    <div class="row">
      <button class="line" onclick={() => (correction -= 60)}>−1 min</button>
      <input type="range" min={-LIMIT} max={LIMIT} step="60" value={correction} oninput={(e) => (correction = e.currentTarget.valueAsNumber)} aria-label="Camera clock correction" aria-valuetext={clockText} />
      <button class="line" onclick={() => (correction += 60)}>+1 min</button>
      <button disabled={!correction} onclick={() => (correction = 0)}>Reset</button>
    </div>
  </section>

  <footer>
    <p aria-live="polite">{result}</p>
    <button onclick={() => dialog.close()}>Cancel</button>
    <button class="primary" disabled={!hits.length || !!error} onclick={apply}>Set {hits.length} {hits.length === 1 ? 'position' : 'positions'}</button>
  </footer>
</dialog>

<style>
  dialog { box-sizing: border-box; width: 100vw; height: 100vh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; background: var(--panel); color: var(--ink); }
  dialog[open] { display: flex; flex-direction: column; }
  header, footer { display: flex; align-items: center; gap: 4px 16px; padding: 10px 24px; background: var(--paper); }
  footer { background: var(--panel); }
  .help { margin-left: auto; }
  footer p { margin-right: auto; font-weight: 600; color: inherit; }
  h1, h2, p { margin: 0; }
  h1 { font-size: 20px; }
  h2 { font-size: 16px; }
  p { color: var(--muted); }
  .top { flex: 1; display: flex; min-height: 0; }
  .canvas { position: relative; flex: 1; min-width: 0; }
  .aim :global(.maplibregl-canvas) { cursor: crosshair; }
  .side { box-sizing: border-box; width: 340px; padding: 14px 20px; overflow: auto; display: flex; flex-direction: column; align-items: stretch; gap: 12px; }
  .side > button { align-self: start; }
  label { display: flex; flex-direction: column; gap: 4px; font-weight: 600; }
  .check { flex-direction: row; align-items: center; gap: 10px; }
  .check input { width: 20px; height: 20px; margin: 0; accent-color: var(--accent); flex: none; }
  select, input[type='datetime-local'] { min-height: 40px; box-sizing: border-box; width: 100%; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; font-weight: 400; }
  .preview { width: 110px; }
  .hint { color: var(--warnink); font-weight: 600; }
  .hint:not(:empty) { background: var(--warn); padding: 4px 8px; border-radius: 4px; }
  section { padding: 10px 24px; background: var(--paper); display: flex; flex-direction: column; gap: 6px; }
  .spread { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 4px 20px; }
  .clock { font-size: 20px; font-variant-numeric: tabular-nums; }
  .small { font-size: 13px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .timeline { position: relative; height: 110px; margin-top: 30px; }
  .timeline svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  .pin { position: absolute; bottom: 0; width: 2px; margin-left: -1px; background: var(--warnink); }
  .pin.hit { background: var(--ink); }
  .shot { position: absolute; left: -21px; bottom: 100%; width: 44px; box-sizing: border-box; border: 2px solid var(--warnink); border-radius: 4px; font-size: 0; }
  .shot :global(.thumb) { font-size: 0; }
  .hit .shot { border-color: var(--ink); }
  button { min-height: 36px; padding: 0 12px; border: 1.5px solid transparent; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; white-space: nowrap; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  button:focus-visible, select:focus-visible, input:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
  .line { border-color: var(--accent); color: var(--accent); }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  .row { display: flex; align-items: center; gap: 12px; }
  input[type='range'] { flex: 1; min-width: 0; height: 36px; margin: 0; accent-color: var(--sel); }
</style>
