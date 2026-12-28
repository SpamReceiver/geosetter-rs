<script lang="ts">
  import { ask, type LatLon } from './api';
  import { favorites, type Favorite } from './favorites.svelte';

  type Props = {
    /** The position to save, or null if there is no marker. */
    marker: { at: LatLon; ele: number | null } | null;
    onpick: (favorite: Favorite) => void;
  };
  let { marker, onpick }: Props = $props();

  let name = $state('');
  let editing = $state('');
  let renamed = $state('');

  const known = (name: string) => favorites.list.some((f) => f.name === name);
  const replace = async (name: string) => !known(name) || ask(`Replace the favorite “${name}”?`, 'Replace');

  async function add(e: SubmitEvent) {
    e.preventDefault();
    const wanted = name.trim();
    const place = marker; // it may move while the question is open
    if (!place || !wanted || !(await replace(wanted))) return;
    favorites.put({ name: wanted, ...place });
    name = '';
  }

  async function rename(e: SubmitEvent, favorite: Favorite) {
    e.preventDefault();
    const wanted = renamed.trim();
    if (!wanted || (wanted !== favorite.name && !(await replace(wanted)))) return;
    favorites.put({ ...favorite, name: wanted }, favorite.name);
    editing = '';
  }

  async function remove(favorite: Favorite) {
    if (await ask(`Delete the favorite “${favorite.name}”?`, 'Delete')) favorites.remove(favorite.name);
  }
</script>

<section aria-label="Favorites">
  <form onsubmit={add}>
    <input aria-label="Name of the new favorite" placeholder="Name" maxlength="100" disabled={!marker} bind:value={name} />
    <button class="primary" disabled={!marker || !name.trim()}>Save marker</button>
  </form>
  {#if !marker}<p>Set the marker to save its position.</p>{/if}
  <ul>
    {#each favorites.list as f (f.name)}
      <li>
        {#if editing === f.name}
          <form onsubmit={(e) => rename(e, f)}>
            <input
              aria-label="New name" maxlength="100" bind:value={renamed} {@attach (el) => el.select()}
              onkeydown={(e) => e.key === 'Escape' && (editing = '')}
            />
            <button class="primary" disabled={!renamed.trim()}>Save</button>
            <button type="button" onclick={() => (editing = '')}>Cancel</button>
          </form>
        {:else}
          <button class="go" title={f.at.map((n) => n.toFixed(5)).join(', ')} onclick={() => onpick(f)}>{f.name}</button>
          <button aria-label="Rename {f.name}" onclick={() => { editing = f.name; renamed = f.name; }}>Rename</button>
          <button aria-label="Delete {f.name}" onclick={() => remove(f)}>Delete</button>
        {/if}
      </li>
    {:else}
      <li class="none">No favorites yet.</li>
    {/each}
  </ul>
</section>

<style>
  section { position: absolute; top: 10px; left: 10px; z-index: 3; display: flex; flex-direction: column; gap: 8px; box-sizing: border-box; width: min(340px, 100% - 60px); max-height: calc(100% - 50px); padding: 10px; border-radius: 8px; background: var(--panel); box-shadow: 0 2px 10px #0005; }
  form { display: flex; flex: 1; flex-wrap: wrap; gap: 6px; min-width: 0; }
  input { flex: 1; min-width: 80px; min-height: 36px; box-sizing: border-box; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; }
  p { margin: 0; color: var(--muted); }
  ul { overflow: auto; list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; }
  .none { padding: 6px 10px; color: var(--muted); }
  .go { flex: 1; min-width: 0; overflow: hidden; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  li button:not(.go, .primary) { padding: 0 8px; color: var(--muted); font-weight: 400; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  button:focus-visible, input:focus-visible { outline: 3px solid var(--sel); outline-offset: -1px; }
</style>
