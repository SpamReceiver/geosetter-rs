<!-- The photo window: one photo, to zoom and to move around in. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { viewedName, viewedPhoto } from './api';
  import { said, t } from './i18n.svelte';

  /** Screen pixels per pixel of the photo. */
  const MOST = 8;
  const STEP = 1.25;
  const ARROWS: Record<string, [number, number]> = {
    ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1],
  };

  let name = $state('');
  let src = $state('');
  let note = $state(t('Loading…'));
  let photo = $state.raw({ width: 0, height: 0 });
  let width = $state(0);
  let height = $state(0);
  // Differs between screens and changes when the window moves to another one.
  let density = $state(devicePixelRatio);
  // `null` fits the photo into the window, also when that is resized.
  let chosen = $state<number | null>(null);
  // From the middle of the window to the middle of the photo.
  let offset = $state.raw({ x: 0, y: 0 });
  let dragging = $state(false);

  let fit = $derived(photo.width ? Math.min(width / photo.width, height / photo.height) : 1);
  let least = $derived(Math.min(fit, 1 / density));
  let most = $derived(Math.max(fit, MOST / density));
  let scale = $derived(chosen === null ? fit : within(chosen, least, most));
  let shown = $derived({ width: photo.width * scale, height: photo.height * scale });
  // No edge of the photo can be moved further into the window than needed.
  let at = $derived({
    x: within(offset.x, -Math.max(0, (shown.width - width) / 2), Math.max(0, (shown.width - width) / 2)),
    y: within(offset.y, -Math.max(0, (shown.height - height) / 2), Math.max(0, (shown.height - height) / 2)),
  });

  function within(value: number, low: number, high: number) {
    return Math.min(high, Math.max(low, value));
  }

  /** Keeps what is at `x`, `y` in place, measured from the middle of the window. */
  function zoom(to: number, x = 0, y = 0) {
    const next = within(to, least, most);
    const grow = next / scale;
    offset = { x: x - (x - at.x) * grow, y: y - (y - at.y) * grow };
    chosen = next;
  }

  function toFit() {
    chosen = null;
    offset = { x: 0, y: 0 };
  }

  const move = (x: number, y: number) => (offset = { x: at.x + x, y: at.y + y });
  const fromMiddle = (e: MouseEvent): [number, number] => [e.clientX - width / 2, e.clientY - height / 2];

  // Not `onwheel`: that is passive and could not keep the page itself from zooming.
  function wheel(node: HTMLElement) {
    const turn = (e: WheelEvent) => {
      e.preventDefault();
      if (!src) return;
      const pixels = e.deltaY * (e.deltaMode === 1 ? 30 : e.deltaMode === 2 ? height : 1);
      // Pinching on a touchpad arrives as small steps with Ctrl.
      const speed = e.ctrlKey && Math.abs(pixels) < 50 ? 0.01 : 0.002;
      zoom(scale * Math.exp(-within(pixels, -250, 250) * speed), ...fromMiddle(e));
    };
    node.addEventListener('wheel', turn, { passive: false });
    return () => node.removeEventListener('wheel', turn);
  }

  function grab(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (e.button || !e.isPrimary) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragging = true;
    last = [e.clientX, e.clientY];
  }
  let last = [0, 0];
  function drag(e: PointerEvent) {
    if (!dragging || !e.isPrimary) return;
    move(e.clientX - last[0], e.clientY - last[1]);
    last = [e.clientX, e.clientY];
  }

  function toggle(e: MouseEvent) {
    if (chosen === null) zoom(1 / density, ...fromMiddle(e));
    else toFit();
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') return void getCurrentWindow().close();
    if (!src) return;
    if (e.key === '+' || e.key === '=') zoom(scale * STEP);
    else if (e.key === '-') zoom(scale / STEP);
    else if (e.key === '0') toFit();
    else if (e.key === '1') zoom(1 / density);
    else if (ARROWS[e.key]) move(ARROWS[e.key][0] * 80, ARROWS[e.key][1] * 80);
    else return;
    e.preventDefault();
  }

  onMount(async () => {
    try {
      name = await viewedName();
      const jpeg = await viewedPhoto();
      if (!jpeg.byteLength) note = t('This photo contains no picture that can be shown.');
      else src = URL.createObjectURL(new Blob([jpeg], { type: 'image/jpeg' }));
    } catch (e) {
      note = said(e);
    }
  });

  function loaded(e: Event) {
    const { naturalWidth, naturalHeight } = e.currentTarget as HTMLImageElement;
    photo = { width: naturalWidth, height: naturalHeight };
    note = '';
  }
</script>

<svelte:window onkeydown={key} bind:devicePixelRatio={density} />

<!-- The keys work anywhere in the window. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<main
  class={{ dragging }} bind:clientWidth={width} bind:clientHeight={height} {@attach wheel}
  onpointerdown={grab} onpointermove={drag} onlostpointercapture={() => (dragging = false)} ondblclick={toggle}
>
  {#if src}
    <img
      {src} alt={name} draggable="false" onload={loaded}
      onerror={() => { src = ''; note = t('This photo cannot be shown.'); }}
      style:width="{shown.width}px" style:height="{shown.height}px"
      style:left="{(width - shown.width) / 2 + at.x}px" style:top="{(height - shown.height) / 2 + at.y}px"
    />
  {/if}
  <p aria-live="polite">{note}</p>
</main>

{#if photo.width}
  <div class="bar" role="toolbar" aria-label={t('Zoom')}>
    <button title={t('Zoom out (−)')} aria-label={t('Zoom out')} disabled={scale <= least} onclick={() => zoom(scale / STEP)}>−</button>
    <output>{Math.round(scale * density * 100)}%</output>
    <button title={t('Zoom in (+)')} aria-label={t('Zoom in')} disabled={scale >= most} onclick={() => zoom(scale * STEP)}>+</button>
    <button title={t('Whole photo (0)')} aria-pressed={chosen === null} onclick={toFit}>{t('Fit')}</button>
    <button title={t('One screen pixel per photo pixel (1)')} onclick={() => zoom(1 / density)}>{t('Actual size')}</button>
  </div>
{/if}

<style>
  /* Dark and without a tint in both themes, so that the colours of the photo are easy to judge. */
  :global(body) { margin: 0; overflow: hidden; background: #1b1b1b; color: #eee; font: 15px/1.4 system-ui, sans-serif; }
  main { position: relative; display: grid; place-items: center; height: 100vh; overflow: hidden; cursor: grab; touch-action: none; user-select: none; }
  .dragging { cursor: grabbing; }
  img { position: absolute; max-width: none; }
  p { margin: 0; padding: 0 16px; overflow-wrap: anywhere; }
  .bar { position: fixed; bottom: 14px; left: 50%; translate: -50%; display: flex; align-items: center; gap: 4px; padding: 4px; border-radius: 8px; background: #1b1b1be6; box-shadow: 0 0 0 1px #666; white-space: nowrap; }
  output { min-width: 3.5em; text-align: center; font-variant-numeric: tabular-nums; }
  button { min-width: 36px; min-height: 36px; padding: 0 10px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled), [aria-pressed='true'] { background: #444; }
  button:disabled { opacity: 0.4; cursor: default; }
  button:focus-visible { outline: 3px solid #ff7dbb; outline-offset: -1px; }
</style>
