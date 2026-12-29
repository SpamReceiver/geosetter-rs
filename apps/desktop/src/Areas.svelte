<script lang="ts" module>
  import type { LatLon, Photo } from './api';
  import { t } from './i18n.svelte';
  /** An unsaved change of a field: the text in the file, the new one and its values. */
  export type Edit = { label: string; was: string; now: string; values: string[]; /** Looked up for the position, so it goes when the photo moves. */ found?: boolean };
  /** `at`, `ele`, `taken` and the direction include unsaved changes. */
  export type Shown = Photo & { at: LatLon | null; texts: Record<string, Edit> };
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { defaults, layout, type Area, type Dock } from './layout.svelte';
  import Metadata from './Metadata.svelte';
  import Preview from './Preview.svelte';
  import Splitter from './Splitter.svelte';

  type Props = {
    photo: Shown | undefined;
    /** Counts up when photos were written, so that their metadata is read again. */
    saves: number;
    onedit: (path: string, id: string, edit: Edit) => void;
    /** The map. It keeps its place while the areas around it move. */
    children: Snippet;
  };
  let { photo, saves, onedit, children }: Props = $props();

  const TITLE = { preview: 'Preview', metadata: 'Metadata' } as const;
  const MIN = { right: 200, bottom: 120 };
  /** Kept free for the map. */
  const MAP = { right: 260, bottom: 160 };

  let width = $state(0);
  let height = $state(0);
  let choosing = $state(false);
  let room = $derived({
    right: Math.max(MIN.right, width - MAP.right),
    bottom: Math.max(MIN.bottom, height - MAP.bottom),
  });

  const inside = (dock: Dock) => layout.order.filter((a) => layout.shown[a] && layout.dock[a] === dock);
</script>

{#snippet area(name: Area, dock: Dock, paired: boolean)}
  <section aria-label={t(TITLE[name])} data-area={name}>
    <header>
      <h2>{t(TITLE[name])}</h2>
      {#if name === 'metadata'}
        <button class="text" disabled={!photo} onclick={() => (choosing = true)}>{t('Fields')}</button>
      {/if}
      {#if paired}
        <button title={t('Swap the two areas')} aria-label={t('Swap the two areas')} onclick={() => layout.order.reverse()}>
          <svg viewBox="0 0 24 24" aria-hidden="true" class={{ turned: dock === 'bottom' }}><path d="M8 20V5M4 9l4-4 4 4M16 4v15M12 15l4 4 4-4" /></svg>
        </button>
      {/if}
      {#if dock === 'right'}
        <button title={t('Move below the map')} aria-label={t('Move {0} below the map', t(TITLE[name]))} onclick={() => (layout.dock[name] = 'bottom')}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h16v14H4zM4 14h16" /></svg>
        </button>
      {:else}
        <button title={t('Move to the right of the map')} aria-label={t('Move {0} to the right of the map', t(TITLE[name]))} onclick={() => (layout.dock[name] = 'right')}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h16v14H4zM14 5v14" /></svg>
        </button>
      {/if}
      <button title={t('Hide')} aria-label={t('Hide {0}', t(TITLE[name]))} onclick={() => (layout.shown[name] = false)}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" /></svg>
      </button>
    </header>
    <div class="body">
      {#if !photo}
        <p>{t('Select a photo.')}</p>
      {:else if name === 'preview'}
        <Preview path={photo.path} name={photo.name} />
      {:else}
        <Metadata {photo} {saves} {onedit} bind:choosing />
      {/if}
    </div>
  </section>
{/snippet}

{#snippet side(dock: Dock)}
  {#if inside(dock).length}
    <Splitter
      bind:value={layout.size[dock]} min={MIN[dock]} max={room[dock]} reset={defaults().size[dock]} after
      axis={dock === 'right' ? 'x' : 'y'}
      label={dock === 'right' ? t('Width of the areas beside the map') : t('Height of the areas below the map')}
    />
    <div class={['dock', dock]} style:flex-basis="{Math.min(room[dock], Math.max(MIN[dock], layout.size[dock]))}px">
      {#each inside(dock) as name, i (name)}
        {#if i}
          <Splitter
            bind:value={layout.share} min={20} max={80} reset={defaults().share} scale={100 / ((dock === 'right' ? height : width) || 1)}
            axis={dock === 'right' ? 'y' : 'x'} label={t('Size of {0}, in percent', t(TITLE[layout.order[0]]))}
          />
        {/if}
        <div class="slot" style:flex-grow={inside(dock).length === 1 ? 1 : i ? 100 - layout.share : layout.share}>
          {@render area(name, dock, inside(dock).length > 1)}
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="all" bind:clientWidth={width} bind:clientHeight={height}>
  <div class="middle">
    <div class="map">{@render children()}</div>
    {@render side('bottom')}
  </div>
  {@render side('right')}
</div>

<style>
  .all { flex: 1; display: flex; min-height: 0; }
  .middle { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .map { flex: 1; display: flex; flex-direction: column; min-height: 0; }
  .dock { flex: none; display: flex; min-width: 0; min-height: 0; background: var(--panel); }
  .right { flex-direction: column; }
  .slot { flex: 1 1 0; display: flex; min-width: 0; min-height: 0; }
  section { flex: 1; display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  header { display: flex; align-items: center; padding: 2px 6px 2px 12px; }
  h2 { margin: 0 auto 0 0; font-size: 15px; overflow: hidden; text-overflow: ellipsis; }
  .body { flex: 1; min-height: 0; overflow: auto; }
  p { margin: 0; padding: 4px 12px; color: var(--muted); }
  button { flex: none; display: grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  .text { width: auto; padding: 0 8px; }
  button:disabled { opacity: 0.4; cursor: default; }
  button:hover:not(:disabled) { background: var(--line); }
  button:focus-visible { outline: 3px solid var(--sel); outline-offset: -1px; }
  svg { width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .turned { transform: rotate(90deg); }
</style>
