<script lang="ts" module>
  const START = 270;
  const MIN = 150;
  /** Kept free for the map and the narrowest areas beside it. */
  const MAP = 480;
  const KEY = 'side-width';
</script>

<script lang="ts">
  import { t } from './i18n.svelte';
  let { width = $bindable() }: { width?: number } = $props();

  let window = $state(globalThis.innerWidth);
  let max = $derived(Math.max(MIN, window - MAP));
  // The chosen width is kept as it is, so it comes back when a small window grows again.
  let wanted = $state(Number(localStorage.getItem(KEY)) || START);
  let now = $derived(Math.round(Math.min(max, Math.max(MIN, wanted))));
  // Where on the divider it was grabbed, while it is being dragged.
  let grab = $state<number | null>(null);

  $effect.pre(() => {
    width = now;
  });

  function set(to: number) {
    wanted = Math.min(max, Math.max(MIN, to));
    localStorage.setItem(KEY, String(wanted));
  }

  function key(e: KeyboardEvent) {
    const to = { ArrowLeft: now - 20, ArrowRight: now + 20, Home: MIN, End: max }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    set(to);
  }
</script>

<svelte:window bind:innerWidth={window} />

<!-- A separator that can be focused is a control: https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/ -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={{ dragging: grab !== null }}
  role="separator"
  tabindex="0"
  aria-label={t('Width of the photo list')}
  aria-orientation="vertical"
  aria-valuenow={now}
  aria-valuemin={MIN}
  aria-valuemax={max}
  title={t('Drag to resize. Double-click to reset.')}
  onpointerdown={(e) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    grab = e.clientX - now;
  }}
  onmousedown={(e) => {
    // Otherwise the browser may drag a thumbnail that the growing list moved under the pointer.
    e.preventDefault();
    e.currentTarget.focus();
  }}
  onpointermove={(e) => grab !== null && set(e.clientX - grab)}
  onlostpointercapture={() => (grab = null)}
  ondblclick={() => set(START)}
  onkeydown={key}
></div>

<style>
  div { grid-area: split; display: grid; place-items: center; background: var(--panel); cursor: col-resize; touch-action: none; user-select: none; }
  div::before { content: ''; width: 4px; height: 40px; border-radius: 2px; background: var(--muted); }
  div:hover, .dragging { background: var(--line); }
  div:focus-visible { outline: 3px solid var(--sel); outline-offset: -3px; }
</style>
