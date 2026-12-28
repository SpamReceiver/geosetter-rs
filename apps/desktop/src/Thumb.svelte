<script lang="ts">
  import { thumbnail } from './api';
  let { path }: { path: string } = $props();
  let src = $state<string | null>(null);

  // Loaded only when scrolled into view, so large folders open quickly.
  function lazy(node: HTMLElement) {
    const seen = new IntersectionObserver(async ([entry]) => {
      if (!entry.isIntersecting) return;
      seen.disconnect();
      const data = await thumbnail(path).catch(() => null);
      if (data) src = `data:image/jpeg;base64,${data}`;
    });
    seen.observe(node);
    return () => seen.disconnect();
  }
</script>

<span class="thumb" {@attach lazy}>
  {#if src}<img {src} alt="" />{:else}<span>No preview</span>{/if}
</span>

<style>
  .thumb { display: grid; place-items: center; aspect-ratio: 3 / 2; border-radius: 4px; overflow: hidden; background: var(--line); color: var(--muted); font-size: 12px; }
  img { width: 100%; height: 100%; object-fit: cover; }
</style>
