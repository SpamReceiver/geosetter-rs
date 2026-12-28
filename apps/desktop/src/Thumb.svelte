<script lang="ts">
  import { thumbnail } from './api';
  let { path }: { path: string } = $props();
  let src = $state<string | null>(null);
  let note = $state('Loading…');
  let problem = $state<string>();

  async function load() {
    try {
      const data = await thumbnail(path);
      if (data) src = `data:image/jpeg;base64,${data}`;
      else note = 'No preview';
    } catch (e) {
      note = 'No preview';
      problem = String(e);
    }
  }

  // Loaded only when scrolled into view, so large folders open quickly.
  function lazy(node: HTMLElement) {
    const seen = new IntersectionObserver((entries) => {
      // Quick scrolling can report leaving and entering the view together.
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      load();
    });
    seen.observe(node);
    return () => seen.disconnect();
  }
</script>

<span class="thumb" title={problem} {@attach lazy}>
  {#if src}<img {src} alt="" />{:else}<span>{note}</span>{/if}
</span>

<style>
  .thumb { position: relative; display: grid; place-items: center; aspect-ratio: 3 / 2; border-radius: 4px; overflow: hidden; background: var(--line); color: var(--muted); font-size: 12px; }
  /* Out of the layout, so that a tall photo cannot stretch the frame. */
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
</style>
