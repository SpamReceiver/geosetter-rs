<script lang="ts">
  import { onMount } from 'svelte';
  import { appVersion, exiftoolVersion, openPage, type Page } from './api';
  import { said, t } from './i18n.svelte';
  import pages from './pages.json';

  let { onclose }: { onclose: () => void } = $props();

  let version = $state('…');
  let exiftool = $state('…');
  let wrong = $state('');
  let dialog: HTMLDialogElement;

  onMount(() => {
    dialog.showModal();
    appVersion().then((v) => (version = v), (e) => (version = said(e)));
    exiftoolVersion().then((v) => (exiftool = v), (e) => (exiftool = said(e)));
  });

  async function follow(e: MouseEvent, page: Page) {
    e.preventDefault();
    wrong = '';
    try {
      await openPage(page);
    } catch (e) {
      wrong = said(e);
    }
  }
</script>

{#snippet link(page: Page, text: string)}
  <a href={pages[page]} title={pages[page]} onclick={(e) => follow(e, page)}>{text}</a>
{/snippet}

<dialog bind:this={dialog} {onclose} aria-labelledby="about-title">
  <h2 id="about-title">geosetter-rs</h2>
  <p>{t('Records where your photos were taken. Free and open source, under the Apache 2.0 licence.')}</p>
  <dl class="versions">
    <dt>{t('Version')}</dt><dd>{version}</dd>
    <dt>{t('ExifTool')}</dt><dd>{exiftool}</dd>
  </dl>
  <ul class="links">
    <li>{@render link('project', t('Project page'))}</li>
    <li>{@render link('problem', t('Report a problem'))}</li>
    <li>{@render link('licence', t('Licence'))}</li>
    <li>{@render link('privacy', t('Privacy statement'))}</li>
  </ul>
  <h3>{t('Thanks to')}</h3>
  <p>{t('Friedemann Schmidt, whose Windows program GeoSetter is the model for this app. This is an independent project: it contains no GeoSetter code and is not affiliated with GeoSetter.')} {@render link('geosetter', 'geosetter.de')}</p>
  <dl class="parts">
    <dt>{@render link('exiftool', 'ExifTool')}</dt><dd>{t('by Phil Harvey, reads and writes the photo data')}</dd>
    <dt>{@render link('osm', 'OpenStreetMap')}</dt><dd>{t('map data and place search, © OpenStreetMap contributors')}</dd>
    <dt>{@render link('geonames', 'GeoNames')}</dt><dd>{t('place names, CC BY 4.0, selected and shortened')}</dd>
    <dt>{@render link('maplibre', 'MapLibre')}</dt><dd>{t('draws the map')}</dd>
    <dt>{@render link('tauri', 'Tauri')}</dt><dd>{t('shows the window')}</dd>
    <dt>{@render link('lucide', 'Lucide')}</dt><dd>{t('icons, ISC and MIT licences')}</dd>
  </dl>
  <p class="wrong" aria-live="polite">{wrong}</p>
  <div class="actions"><button onclick={() => dialog.close()}>{t('Close')}</button></div>
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(560px, 90vw); max-height: 90vh; padding: 20px 24px; overflow: auto; border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); line-height: 1.5; }
  h2 { margin: 0 0 6px; font-size: 22px; }
  h3 { margin: 18px 0 6px; font-size: 16px; }
  p { margin: 0 0 10px; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 4px 16px; margin: 12px 0; }
  dt { font-weight: 600; }
  dd { margin: 0; overflow-wrap: anywhere; }
  /* For copying into a report. */
  .versions { user-select: text; -webkit-user-select: text; font-variant-numeric: tabular-nums; }
  .links { display: flex; flex-wrap: wrap; gap: 4px 20px; margin: 0; padding: 0; list-style: none; }
  a { color: var(--accent); font-weight: 600; }
  .wrong { padding: 6px 10px; border-radius: 4px; background: var(--warn); color: var(--warnink); font-weight: 600; overflow-wrap: anywhere; }
  .wrong:empty { display: none; }
  .actions { display: flex; justify-content: flex-end; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover { background: var(--line); }
  button:focus-visible, a:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
