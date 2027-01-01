<script module lang="ts">
  import type { Names } from './api';

  /** A photo with its present names and the places around it, the best guess first. */
  export type Found = { path: string; name: string; now: Names; near: Names[] };
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { count, t } from './i18n.svelte';

  type Props = {
    photos: Found[];
    /** The photos just got a new position. */
    moved: boolean;
    note: string;
    onapply: (chosen: { path: string; names: Names }[]) => void;
    onhelp: () => void;
    onclose: () => void;
  };
  let { photos, moved, note, onapply, onhelp, onclose }: Props = $props();

  let dialog: HTMLDialogElement;

  const text = (n: Names) => [n.city, n.state, n.country].filter(Boolean).join(', ') || n.countryCode;
  const key = (n: Names) => JSON.stringify([n.city, n.state, n.country, n.countryCode]);

  /** Photos with the same names and the same best guess share a row. */
  function group() {
    const groups = new Map<string, Found[]>();
    for (const photo of photos) {
      const id = key(photo.now) + key(photo.near[0]);
      groups.set(id, [...(groups.get(id) ?? []), photo]);
    }
    return [...groups.values()].map((group) => {
      const ranks = new Map<string, { names: Names; rank: number }>();
      for (const { near } of group) {
        near.forEach((names, rank) => {
          if (rank < (ranks.get(key(names))?.rank ?? Infinity)) ranks.set(key(names), { names, rank });
        });
      }
      const places = [...ranks.values()].sort((a, b) => a.rank - b.rank).map((r) => r.names);
      // Someone may have corrected the names before, so they win if they fit the position.
      const present = moved ? -1 : places.findIndex((p) => key(p) === key(group[0].now));
      return { photos: group, names: group.map((p) => p.name).join(', '), now: text(group[0].now), places, choice: Math.max(present, 0) };
    });
  }

  // Without old names there is nothing to keep.
  const unnamed = $derived(photos.every((p) => !text(p.now)));

  // The box is made anew for each search, so the photos stay the same. -1 is "Do not change".
  let rows = $state(group());

  onMount(() => dialog.showModal());

  function apply(e: SubmitEvent) {
    e.preventDefault();
    onapply(rows.flatMap((r) => (r.choice < 0 ? [] : r.photos.map(({ path }) => ({ path, names: $state.snapshot(r.places[r.choice]) })))));
    dialog.close();
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="names-title">
  <form onsubmit={apply}>
    <h2 id="names-title">{t('Place names for {0}', count(photos.length))}</h2>
    <p>{t('The app knows no borders. If it picked a neighbor, choose another place.')}</p>
    <div class="scroll">
      <table>
        <thead><tr><th scope="col">{t('Photos')}</th><th scope="col">{t('Now')}</th><th scope="col">{t('New place names')}</th></tr></thead>
        <tbody>
          {#each rows as row (row.photos[0].path)}
            <tr>
              <td title={row.names}>{#if row.photos.length > 1}{count(row.photos.length)}{/if}<span>{row.names}</span></td>
              <td>{row.now || t('No place names')}</td>
              <td>
                <select aria-label="{t('New place names')}: {row.names}" bind:value={row.choice}>
                  {#each row.places as place, i (i)}<option value={i}>{text(place)}</option>{/each}
                  <option value={-1}>{t('Do not change')}</option>
                </select>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if note}<p>{note}</p>{/if}
    <div class="actions">
      <button type="button" class="help" title="F1" onclick={onhelp}>{t('Help')}</button>
      <button type="button" onclick={() => dialog.close()}>{!moved ? t('Cancel') : unnamed ? t('Position only') : t('Keep old names')}</button>
      <button class="primary" disabled={rows.every((r) => r.choice < 0)}>{t('Use these names')}</button>
    </div>
  </form>
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(820px, 92vw); max-height: 92vh; border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  h2 { margin: 0 0 8px; font-size: 18px; }
  p { margin: 0 0 10px; color: var(--muted); }
  .scroll { max-height: 55vh; overflow: auto; margin-bottom: 10px; border: 1px solid var(--line); border-radius: 6px; }
  table { border-collapse: collapse; width: 100%; table-layout: fixed; }
  th, td { padding: 6px 12px; text-align: left; border-bottom: 1px solid var(--line); overflow-wrap: anywhere; }
  th { position: sticky; top: 0; z-index: 1; background: var(--paper); }
  th:first-child { width: 24%; }
  th:last-child { width: 44%; }
  td span { display: block; overflow: hidden; color: var(--muted); text-overflow: ellipsis; white-space: nowrap; }
  td span:only-child { color: inherit; }
  select { box-sizing: border-box; width: 100%; min-height: 36px; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .help { margin-right: auto; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  button:focus-visible, select:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
