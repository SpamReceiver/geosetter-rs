<script lang="ts">
  import { onMount } from 'svelte';
  import { matchTrack, trackTimeAt, type LatLon, type Match, type Photo, type Track } from './api';
  import { civil } from './fields';
  import Map from './Map.svelte';
  import Thumb from './Thumb.svelte';
  import Zone from './Zone.svelte';
  import { count, i18n, plural, said, t } from './i18n.svelte';

  type Shown = Photo & { at: LatLon | null };
  type Props = {
    photos: Shown[];
    tracks: Track[];
    /** Files that hold no usable track, with the reason. */
    skipped: string[];
    /** Number of tracks from other days. */
    far: number;
    names: string;
    onapply: (found: { path: string; at: LatLon; ele: number | null }[]) => void;
    onhelp: () => void;
    onclose: () => void;
  };
  let { photos, tracks, skipped, far, names, onapply, onhelp, onclose }: Props = $props();

  const LIMIT = 180 * 60; // reach of the slider in seconds

  let zone = $state('');
  let gap = $state(300);
  let correction = $state(0);
  let replace = $state(false);
  let found = $state.raw<Match[]>([]);
  let error = $state('');
  let without = $state.raw<number[]>([]); // indexes of the tracks not to use
  let referring = $state(false);
  let reference = $state('');
  let clock = $state('');
  let hint = $state('');
  let dialog: HTMLDialogElement;
  let map: Map;

  let unzoned = $derived(photos.filter((p) => p.taken && !p.offset).length);
  let placed = $derived(photos.filter((p) => p.at).length);
  let byPath = $derived(new globalThis.Map(found.map((m) => [m.path, m])));
  let usable = $derived(new Set(photos.filter((p) => replace || !p.at).map((p) => p.path)));
  let hits = $derived(found.filter((m) => m.position && usable.has(m.path)));
  let onMap = $derived(photos.map((p) => ({ ...p, at: byPath.get(p.path)?.position ?? null })));

  let result = $derived.by(() => {
    if (error) return said(error);
    if (unzoned && !zone) return t('Choose the camera time zone: {0} did not store one.', count(unzoned));
    const parts = [t('{0} on the track', count(hits.length))];
    const undated = found.filter((m) => m.time === null).length;
    const outside = found.filter((m) => m.time !== null && !m.position).length;
    const kept = found.filter((m) => m.position).length - hits.length;
    if (outside) parts.push(t('{0} outside it or in a gap', count(outside)));
    if (undated) parts.push(t('{0} without a capture time', count(undated)));
    if (kept) parts.push(t('{0} already placed', count(kept)));
    return parts.join(', ') + (parts.length > 1 ? `. ${t('The others stay as they are.')}` : '.');
  });

  const placedBy = (i: number) => found.filter((m) => m.track === i).length;
  function use(i: number, on: boolean) {
    without = on ? without.filter((n) => n !== i) : [...without, i];
  }
  let used = $derived(tracks.filter((_, i) => !without.includes(i)).map((track) => track.points));
  // The tracks in the order of their start. The timeline stays when none is in use.
  let ordered = $derived([...(used.length ? used : tracks.map((track) => track.points))].sort((a, b) => a[0][0] - b[0][0]));

  // Tracks are drawn in pieces, split where gaps are not filled.
  let lines = $derived.by(() => {
    const out: LatLon[][] = [];
    // Like the matching, bridge the time from the end of a track to the start of the next one.
    const edges = used.flatMap((points) => [{ end: 0, at: points[0] }, { end: 1, at: points.at(-1)! }]);
    edges.sort((a, b) => a.at[0] - b.at[0] || a.end - b.end);
    edges.slice(1).forEach(({ end, at }, i) => {
      const before = edges[i];
      if (before.end && !end && at[0] - before.at[0] <= gap) out.push([[before.at[1], before.at[2]], [at[1], at[2]]]);
    });
    for (const points of used) {
      points.forEach(([time, lat, lon], i) => {
        if (!i || time - points[i - 1][0] > gap) out.push([]);
        out.at(-1)!.push([lat, lon]);
      });
    }
    return out;
  });

  // Timeline: a little wider than the tracks, so that photos just outside them are visible.
  // Longer times between tracks, such as nights, are cut out.
  const PAUSE = 2 * 3600;
  let start = $derived(ordered[0][0][0]);
  let end = $derived(Math.max(...ordered.map((points) => points.at(-1)![0])));
  let spans = $derived.by(() => {
    const covered: [number, number][] = [];
    for (const points of ordered) {
      const [from, to] = [points[0][0], points.at(-1)![0]];
      const last = covered.at(-1);
      if (last && from - last[1] <= PAUSE) last[1] = Math.max(last[1], to);
      else covered.push([from, to]);
    }
    const wide = covered.map(([from, to], i) => {
      const margin = Math.max((to - from) * 0.12, 60);
      const before = i ? (from - covered[i - 1][1]) / 2 : margin;
      const after = i < covered.length - 1 ? (covered[i + 1][0] - to) / 2 : margin;
      return { from: from - Math.min(margin, before), to: to + Math.min(margin, after) };
    });
    const total = wide.reduce((sum, s) => sum + s.to - s.from, 0);
    let left = 0;
    return wide.map((s) => {
      const span = { ...s, left, width: ((s.to - s.from) / total) * 100 };
      left += span.width;
      return span;
    });
  });
  /** The place on the timeline; null where it is cut. */
  function percent(time: number) {
    const span = spans.find((s) => time >= s.from && time <= s.to);
    return span ? span.left + ((time - span.from) / (span.to - span.from)) * span.width : null;
  }

  // One point per pixel is plenty.
  let samples = $derived.by(() => {
    const step = Math.ceil(ordered.reduce((sum, points) => sum + points.length, 0) / 1500);
    return ordered.map((points) => points.filter((_, i) => i % step === 0 || i === points.length - 1));
  });
  let heights = $derived.by(() => {
    let [low, high] = [Infinity, -Infinity];
    for (const p of samples.flat()) if (p[3] !== null) [low, high] = [Math.min(low, p[3]), Math.max(high, p[3])];
    return { low, range: Math.max(high - low, 20) };
  });
  const height = (ele: number | null) => (ele === null || !isFinite(heights.low) ? 90 : 90 - ((ele - heights.low) / heights.range) * 70);
  let profile = $derived.by(() => {
    let line = '';
    let area = '';
    let first = '';
    for (const sample of samples) {
      const usual = (sample.at(-1)![0] - sample[0][0]) / sample.length;
      sample.forEach(([time, , , ele], i) => {
        const x = (percent(time)! * 10).toFixed(1);
        const point = `${x} ${height(ele).toFixed(1)}`;
        const fresh = !i || time - sample[i - 1][0] > Math.max(gap, usual * 3);
        if (fresh && first) area += `V100H${first}Z`;
        if (fresh) first = x;
        line += (fresh ? 'M' : 'L') + point;
        area += (fresh ? 'M' : 'L') + point;
      });
    }
    return { line, area: `${area}V100H${first}Z` };
  });
  let pins = $derived(
    found.flatMap((m) => {
      if (m.time === null) return [];
      const left = percent(m.time);
      if (left === null) return [];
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
    return new Intl.DateTimeFormat(i18n.language === 'de' ? 'de-DE' : 'en-GB', { ...style, timeZone }).format((time + shift) * 1000);
  }
  let photoSpan = $derived.by(() => {
    const times = found.flatMap((m) => (m.time === null ? [] : [m.time])).sort((a, b) => a - b);
    return times.length ? t('{0} to {1}', format(times[0], true), format(times.at(-1)!, true)) : '';
  });

  let clockText = $derived.by(() => {
    if (!correction) return t('Camera clock is correct');
    let rest = Math.abs(correction);
    const parts: string[] = [];
    for (const [unit, size] of [[t('d'), 86400], ['h', 3600], ['min', 60], ['s', 1]] as const) {
      const n = Math.floor(rest / size);
      if (n) parts.push(`${n} ${unit}`);
      rest %= size;
    }
    return t(correction > 0 ? 'Camera clock was {0} slow' : 'Camera clock was {0} fast', parts.join(' '));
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
    matchTrack(shots, correction, gap, without)
      .then((m) => {
        // While sliding, an older answer may arrive late.
        if (turn === asked) [found, error] = [m, ''];
      })
      .catch((e) => {
        if (turn === asked) error = String(e);
      });
  });

  const taken = (path: string) =>
    (photos.find((p) => p.path === path)?.taken ?? '').replace(/^(\d+):(\d+):/, '$1-$2-').replace(' ', 'T');

  function refer(path: string) {
    reference = path;
    clock = taken(path);
    hint = '';
  }

  function useClock() {
    const seconds = civil(clock) - civil(taken(reference));
    if (!Number.isFinite(seconds)) hint = t('Enter a date and time.');
    else {
      correction = Math.round(seconds);
      referring = false;
    }
  }

  async function usePlace(at: LatLon) {
    if (!referring) return;
    const time = byPath.get(reference)?.time;
    if (time == null) {
      hint = t('Choose the camera time zone first.');
      return;
    }
    try {
      const pass = await trackTimeAt(at, time, gap, without);
      if (!pass || pass.metres > 500) {
        hint = t('The track does not pass there. Click closer to the line.');
        return;
      }
      correction += pass.time - time;
      referring = false;
    } catch (e) {
      hint = said(e);
    }
  }

  function apply() {
    onapply(hits.map((m) => ({ path: m.path, at: m.position!, ele: m.ele })));
    dialog.close();
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="match-title">
  <header>
    <h1 id="match-title">{t('Match photos to a track')}</h1>
    <p>{t('{0} and {1}', count(photos.length), names)}</p>
    <button class="help" title="F1" onclick={onhelp}>{t('Help')}</button>
  </header>

  <div class="top">
    <div class={['canvas', { aim: referring }]}>
      <Map bind:this={map} photos={onMap} selected={referring ? [reference] : []} marker={null} showPhotos={true} {lines} onplace={usePlace} onpick={(path) => referring && refer(path)} />
    </div>
    <div class="side">
      {#if unzoned}
        <label>{t('Camera time zone')}
          <Zone bind:value={zone} />
        </label>
        {#if photos.some((p) => p.offset)}<p>{t('Photos that store their own time zone keep it.')}</p>{/if}
      {:else}
        <p>{t('The photos store their own time zone.')}</p>
      {/if}
      {#if tracks.length > 1}
        <fieldset>
          <legend>{t('Tracks to use')}</legend>
          <div class="tracks">
            {#each tracks as track, i (i)}
              <label class="check">
                <input type="checkbox" checked={!without.includes(i)} onchange={(e) => use(i, e.currentTarget.checked)} />
                <span class="track"><span class="file" title={track.name}>{track.name}</span><span class="when">{format(track.points[0][0], true)} · {count(placedBy(i))}</span></span>
              </label>
            {/each}
          </div>
        </fieldset>
      {/if}
      {#if far}<p>{plural(far, '1 track from other days is left out.', '{0} tracks from other days are left out.')}</p>{/if}
      {#if skipped.length}
        <details>
          <summary>{plural(skipped.length, '1 file is not used', '{0} files are not used')}</summary>
          <ul>{#each skipped as reason, i (i)}<li>{said(reason)}</li>{/each}</ul>
        </details>
      {/if}
      <label>{t('Fill gaps in the track up to')}
        <select bind:value={gap}>
          <option value={300}>{t('5 minutes')}</option>
          <option value={900}>{t('15 minutes')}</option>
          <option value={3600}>{t('60 minutes')}</option>
        </select>
      </label>
      {#if placed}
        <label class="check"><input type="checkbox" bind:checked={replace} />{t('Replace the position of {0} already placed', count(placed))}</label>
      {/if}

      <h2>{t('Not sure about the camera clock?')}</h2>
      {#if !referring}
        <p>{t('Choose a photo you can place exactly, or one that shows a correct clock. The correction is worked out for you.')}</p>
        <button class="line" onclick={() => { referring = true; refer(photos.find((p) => p.taken)?.path ?? ''); }} disabled={!photos.some((p) => p.taken)}>{t('Use a reference photo')}</button>
      {:else}
        <label {@attach (node) => node.scrollIntoView()}>{t('Reference photo')}
          <select value={reference} onchange={(e) => refer(e.currentTarget.value)}>
            {#each photos.filter((p) => p.taken) as p (p.path)}<option value={p.path}>{p.name}</option>{/each}
          </select>
        </label>
        {#key reference}<div class="preview"><Thumb path={reference} /></div>{/key}
        <p>{t('Click the track on the map where it was taken, or enter the time a clock in the photo shows:')}</p>
        <label>{t('Correct time, in the camera time zone')}
          <input type="datetime-local" step="1" bind:value={clock} />
        </label>
        <p class="hint" aria-live="polite">{hint}</p>
        <div class="row">
          <button class="line" onclick={useClock}>{t('Use this time')}</button>
          <button onclick={() => (referring = false)}>{t('Cancel reference')}</button>
        </div>
      {/if}
    </div>
  </div>

  <section aria-label={t('Camera clock')}>
    <div class="spread">
      <h2 class="clock" aria-live="polite">{clockText}</h2>
      <p>{t('Slide until the photos sit where you took them.')}</p>
    </div>
    <div class="timeline">
      <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
        <path d={profile.area} fill="var(--sel)" fill-opacity="0.16" />
        <path d={profile.line} fill="none" stroke="var(--sel)" stroke-width="2.5" vector-effect="non-scaling-stroke" />
      </svg>
      {#each spans.slice(1) as s (s.from)}<span class="cut" style:left="{s.left}%"></span>{/each}
      {#each pins as p (p.path)}
        <span class={['pin', { hit: p.hit }]} style:left="{p.left}%" style:top="{p.top}%">
          {#if previews}<span class="shot"><Thumb path={p.path} /></span>{/if}
        </span>
      {/each}
    </div>
    <div class="spread small">
      <span>{t('Track: {0} to {1}', format(start, true), format(end, true))}{zone || !unzoned ? '' : ' UTC'}</span>
      {#if photoSpan}<span>{t('Photos: {0}', photoSpan)}</span>{/if}
    </div>
    <div class="row">
      <button class="line" onclick={() => (correction -= 60)}>{t('−1 min')}</button>
      <input type="range" min={-LIMIT} max={LIMIT} step="60" value={correction} oninput={(e) => (correction = e.currentTarget.valueAsNumber)} aria-label={t('Camera clock correction')} aria-valuetext={clockText} />
      <button class="line" onclick={() => (correction += 60)}>{t('+1 min')}</button>
      <button disabled={!correction} onclick={() => (correction = 0)}>{t('Reset')}</button>
    </div>
  </section>

  <footer>
    <p aria-live="polite">{result}</p>
    <button onclick={() => dialog.close()}>{t('Cancel')}</button>
    <button class="primary" disabled={!hits.length || !!error} onclick={apply}>{plural(hits.length, 'Set 1 position', 'Set {0} positions')}</button>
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
  fieldset { min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { padding: 0; font-weight: 600; }
  .tracks { flex: none; max-height: 216px; overflow: auto; border: 1px solid var(--line); border-radius: 4px; }
  .tracks label { padding: 4px 8px; }
  .track { display: flex; flex-direction: column; min-width: 0; }
  .file { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .when { font-size: 13px; font-weight: 400; color: var(--muted); }
  details { color: var(--muted); }
  summary { cursor: pointer; }
  ul { margin: 4px 0 0; padding-left: 20px; overflow-wrap: anywhere; }
  .preview { width: 110px; }
  .hint { color: var(--warnink); font-weight: 600; }
  .hint:not(:empty) { background: var(--warn); padding: 4px 8px; border-radius: 4px; }
  section { padding: 10px 24px; background: var(--paper); display: flex; flex-direction: column; gap: 6px; }
  .spread { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 4px 20px; }
  .clock { font-size: 20px; font-variant-numeric: tabular-nums; }
  .small { font-size: 13px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .timeline { position: relative; height: 110px; margin-top: 30px; }
  .timeline svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  .cut { position: absolute; top: 0; bottom: 0; border-left: 2px dashed var(--muted); }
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
