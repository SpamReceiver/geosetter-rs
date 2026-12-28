<script lang="ts">
  import { preview, showPhoto } from './api';
  let { path, name }: { path: string; name: string } = $props();
  let src = $state('');
  let note = $state('');

  $effect(() => {
    const wanted = path;
    let gone = false;
    let url = '';
    src = '';
    note = '';
    // Skips the photos that are only passed on the way to another one.
    const timer = setTimeout(async () => {
      try {
        const jpeg = await preview(wanted);
        if (gone) return;
        if (!jpeg.byteLength) note = 'This photo contains no preview.';
        else src = url = URL.createObjectURL(new Blob([jpeg], { type: 'image/jpeg' }));
      } catch (e) {
        if (!gone) note = String(e);
      }
    }, 80);
    return () => {
      gone = true;
      clearTimeout(timer);
      URL.revokeObjectURL(url);
    };
  });

  async function popOut() {
    try {
      await showPhoto(path);
    } catch (e) {
      src = '';
      note = String(e);
    }
  }
</script>

<div
  role="button" tabindex="0" aria-label="Open {name} in its own window" title="Double-click to zoom in its own window"
  ondblclick={popOut} onkeydown={(e) => e.key === 'Enter' && !e.repeat && popOut()}
>
  {#if src}<img {src} alt="Preview of {name}" onerror={() => { src = ''; note = 'The preview cannot be shown.'; }} />
  {:else}<p aria-live="polite">{note || 'Loading…'}</p>{/if}
</div>

<style>
  div { height: 100%; box-sizing: border-box; padding: 0 12px 10px; display: grid; place-items: center; cursor: zoom-in; user-select: none; }
  div:focus-visible { outline: 3px solid var(--sel); outline-offset: -3px; }
  img { width: 100%; height: 100%; min-height: 0; object-fit: contain; }
  p { margin: 0; color: var(--muted); overflow-wrap: anywhere; }
  div, p { min-width: 0; min-height: 0; }
</style>
