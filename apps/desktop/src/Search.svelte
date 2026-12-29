<script lang="ts">
  import { findPlace, type Place } from './api';
  import { i18n, said, t } from './i18n.svelte';

  type Props = { onfound: (place: Place) => void };
  let { onfound }: Props = $props();

  const KEY = 'search-service';
  const USUAL = 'https://nominatim.openstreetmap.org';

  let text = $state('');
  let service = $state(localStorage.getItem(KEY) || USUAL);
  let open = $state(false);
  let searching = $state(false);
  let found = $state.raw<Place[] | null>(null);
  let message = $state('');
  let root: HTMLElement;
  // Counts searches, so that an answer nobody waits for any more is dropped.
  let turn = 0;

  let host = $derived(service.replace(/^https?:\/\//, '').replace(/\/.*/, ''));

  function setService(address: string) {
    service = address.trim() || USUAL;
    if (service === USUAL) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, service);
    reset();
  }

  function reset() {
    turn += 1;
    found = null;
    message = '';
    searching = false;
  }

  function close() {
    reset();
    open = false;
  }

  async function search(e: SubmitEvent) {
    e.preventDefault();
    if (!text.trim() || searching) return;
    reset();
    open = searching = true;
    const mine = turn;
    try {
      const places = await findPlace(text, service, navigator.language.startsWith(i18n.language) ? navigator.language : i18n.language);
      if (mine !== turn) return;
      // Coordinates are exact, so there is nothing to choose.
      if (places.length === 1 && !places[0].address) {
        close();
        onfound(places[0]);
      } else if (places.length) found = places;
      else message = t('Nothing found. Check the spelling or leave out details.');
    } catch (e) {
      if (mine === turn) message = t('The search did not work: {0}.', said(e));
    } finally {
      if (mine === turn) searching = false;
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !open) return;
    e.stopPropagation(); // closes only this, and does not stop setting a direction
    root.querySelector('input')?.focus();
    close();
  }
</script>

<svelte:window onpointerdown={(e) => open && !root.contains(e.target as Node) && close()} />

<!-- Escape is for the whole search, whatever has the focus. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="search" role="search" aria-label={t('Map')} bind:this={root} onkeydown={key}>
  <form onsubmit={search}>
    <input
      type="search" aria-label={t('Find a place, address or coordinates')} placeholder={t('Place, address or coordinates')}
      autocomplete="off" spellcheck="false" bind:value={text} onfocus={() => (open = true)} oninput={reset}
    />
    <button class="go" disabled={!text.trim() || searching}>{t('Search')}</button>
  </form>
  {#if open}
    <div class="panel">
      <p class="state" aria-live="polite">{searching ? t('Searching…') : message}</p>
      {#if found}
        <ul aria-label={t('Places found')}>
          {#each found as place, i (i)}
            <li>
              <button onclick={() => { close(); onfound(place); }}>
                <strong>{place.name}</strong><span>{place.address}</span>
              </button>
            </li>
          {/each}
        </ul>
        <p>{t('Places © OpenStreetMap contributors')}</p>
      {/if}
      <p>{t('Search sends this text to {0}. Coordinates are not sent.', host)}</p>
      <details>
        <summary>{t('Search service')}</summary>
        <label>
          {t('Address of a Nominatim server')}
          <input type="url" value={service} placeholder={USUAL} spellcheck="false" onchange={(e) => { setService(e.currentTarget.value); e.currentTarget.value = service; }} />
        </label>
      </details>
    </div>
  {/if}
</div>

<style>
  .search { position: absolute; left: 10px; top: 10px; z-index: 4; width: min(380px, calc(100% - 70px)); border-radius: 6px; background: var(--panel); box-shadow: 0 0 0 1px var(--line), 0 2px 8px #0004; }
  form { display: flex; gap: 4px; padding: 4px; }
  input { box-sizing: border-box; min-width: 0; min-height: 36px; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; }
  form input { flex: 1; }
  .panel { max-height: 50vh; overflow: auto; padding: 0 10px 8px; font-size: 13px; }
  p { margin: 6px 0 0; color: var(--muted); }
  .state { margin: 4px 0; color: var(--ink); font-size: 15px; font-weight: 600; }
  .state:empty { display: none; }
  ul { list-style: none; margin: 0 -6px; padding: 0; }
  li button { display: flex; flex-direction: column; width: 100%; padding: 6px; text-align: left; font-weight: 400; }
  li strong { font-size: 15px; }
  li span { color: var(--muted); font-size: 13px; }
  details { margin-top: 6px; }
  summary { cursor: pointer; }
  label { display: flex; flex-direction: column; gap: 4px; margin-top: 6px; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  .go, .go:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  button:focus-visible, input:focus-visible, summary:focus-visible { outline: 3px solid var(--sel); outline-offset: 1px; }
</style>
