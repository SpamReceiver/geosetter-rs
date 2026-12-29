<script lang="ts">
  import { t } from './i18n.svelte';
  type Props = {
    /** Size of the area that this resizes. */
    value: number;
    min: number;
    max: number;
    /** The size after a double-click. */
    reset: number;
    label: string;
    /** `x`: the area is beside the splitter; `y`: above or below. */
    axis: 'x' | 'y';
    /** Whether the area comes after the splitter, so that it grows towards the start. */
    after?: boolean;
    /** Units of `value` per pixel. */
    scale?: number;
  };
  let { value = $bindable(), min, max, reset, label, axis, after = false, scale = 1 }: Props = $props();

  let now = $derived(Math.min(max, Math.max(min, value)));
  // Where it was grabbed, while it is being dragged.
  let grab = $state<{ at: number; value: number } | null>(null);
  let sign = $derived(after ? -1 : 1);

  const set = (to: number) => (value = Math.round(Math.min(max, Math.max(min, to)) * 10) / 10);
  const along = (e: PointerEvent) => (axis === 'x' ? e.clientX : e.clientY);

  function key(e: KeyboardEvent) {
    const [less, more] = axis === 'x' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown'];
    const step = 20 * scale * sign;
    const to = { [less]: now - step, [more]: now + step, Home: min, End: max }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    set(to);
  }
</script>

<!-- A separator that can be focused is a control: https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/ -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={[axis, { dragging: grab }]}
  role="separator"
  tabindex="0"
  aria-label={label}
  aria-orientation={axis === 'x' ? 'vertical' : 'horizontal'}
  aria-valuenow={Math.round(now)}
  aria-valuemin={Math.round(min)}
  aria-valuemax={Math.round(max)}
  title={t('Drag to resize. Double-click to reset.')}
  onpointerdown={(e) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    grab = { at: along(e), value: now };
  }}
  onmousedown={(e) => {
    // Otherwise the browser may select text or drag the picture under the pointer.
    e.preventDefault();
    e.currentTarget.focus();
  }}
  onpointermove={(e) => grab && set(grab.value + (along(e) - grab.at) * scale * sign)}
  onlostpointercapture={() => (grab = null)}
  ondblclick={() => (value = reset)}
  onkeydown={key}
></div>

<style>
  div { flex: none; display: grid; place-items: center; background: var(--panel); touch-action: none; user-select: none; }
  div::before { content: ''; border-radius: 2px; background: var(--muted); }
  .x { width: 10px; cursor: col-resize; }
  .y { height: 10px; cursor: row-resize; }
  .x::before { width: 4px; height: 40px; }
  .y::before { width: 40px; height: 4px; }
  div:hover, .dragging { background: var(--line); }
  div:focus-visible { outline: 3px solid var(--sel); outline-offset: -3px; }
</style>
