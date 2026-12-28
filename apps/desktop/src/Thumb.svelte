<script lang="ts">
  import { thumbnail } from './api';
  let { path }: { path: string } = $props();
  let src = $state<string | null>(null);
  let ratio = $state<number | null>(null);
  // The preview's own size, for photos whose shape is unknown.
  let width = $state(0);
  let height = $state(0);

  // Loaded only when scrolled into view, so large folders open quickly.
  function lazy(node: HTMLElement) {
    const seen = new IntersectionObserver(async ([entry]) => {
      if (!entry.isIntersecting) return;
      seen.disconnect();
      const data = await thumbnail(path).catch(() => null);
      if (!data) return;
      ratio = data.ratio;
      src = `data:image/jpeg;base64,${data.jpeg}`;
    });
    seen.observe(node);
    return () => seen.disconnect();
  }
</script>

<span class="thumb" {@attach lazy}>
  {#if src}
    <img
      {src}
      alt=""
      bind:naturalWidth={width}
      bind:naturalHeight={height}
      style:--ratio={ratio ?? (height ? width / height : 1.5)}
    />
  {:else}<span>No preview</span>{/if}
</span>

<style>
  .thumb { display: grid; place-items: center; aspect-ratio: 3 / 2; border-radius: 4px; overflow: hidden; background: var(--line); color: var(--muted); font-size: 12px; }
  /* The largest box of the photo's shape that fits into the 3:2 frame. `cover` cuts off the
     black bars that many cameras add to the preview, not parts of the photo. */
  img { width: min(100%, 100% * var(--ratio) / 1.5); aspect-ratio: var(--ratio); object-fit: cover; }
</style>
