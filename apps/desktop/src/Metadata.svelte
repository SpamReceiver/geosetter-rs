<script lang="ts">
  import { metadata } from './api';
  import type { Shown } from './Areas.svelte';
  import { available, value } from './fields';
  import { formatDirection } from './geo';
  import { defaults, layout } from './layout.svelte';

  type Props = { photo: Shown; saves: number; choosing: boolean };
  let { photo, saves, choosing = $bindable() }: Props = $props();

  let tags = $state.raw<Record<string, string>>({});
  let note = $state('');
  let search = $state('');
  let dialog = $state<HTMLDialogElement>();

  let path = $derived(photo.path);
  let fields = $derived(available(tags, layout.fields));
  let rows = $derived(
    fields.filter((f) => layout.fields.includes(f.id)).map((f) => ({ ...f, value: own(f.id) ?? value(f, tags) })),
  );
  let found = $derived(
    fields.filter((f) => `${f.label} ${f.id}`.toLowerCase().includes(search.trim().toLowerCase())),
  );

  function own(id: string) {
    if (id === '@name') return photo.name;
    if (id === '@taken') return photo.taken;
    if (id === '@position') return photo.at && photo.at.map((n) => n.toFixed(5)).join(', ');
    if (id === '@altitude') return photo.ele === null ? null : `${Math.round(photo.ele)} m`;
    if (id === '@direction') return photo.direction === null ? null : formatDirection(photo.direction, photo.magnetic);
    return null;
  }

  $effect(() => {
    const wanted = path;
    void saves;
    let gone = false;
    note = 'Loading…';
    // Skips the photos that are only passed on the way to another one.
    const timer = setTimeout(async () => {
      try {
        const read = await metadata(wanted);
        if (gone) return;
        tags = read;
        note = '';
      } catch (e) {
        if (!gone) note = String(e);
      }
    }, 80);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  });

  // The values of the photo before must not stand next to the name of this one.
  $effect.pre(() => {
    void path;
    tags = {};
  });

  $effect(() => {
    if (choosing) dialog?.showModal();
  });

  function toggle(id: string) {
    layout.fields = layout.fields.includes(id) ? layout.fields.filter((f) => f !== id) : [...layout.fields, id];
  }
</script>

<dl>
  {#each rows as f (f.id)}
    <dt>{f.label}</dt>
    <dd class={{ none: f.value === null }}>{f.value ?? (note && !f.id.startsWith('@') ? '…' : 'Not set')}</dd>
  {/each}
</dl>
{#if note && note !== 'Loading…'}<p role="alert">{note}</p>{/if}
{#if !rows.length}<p>No fields chosen.</p>{/if}

{#if choosing}
  <dialog bind:this={dialog} aria-labelledby="fields-title" onclose={() => { choosing = false; search = ''; }}>
    <h2 id="fields-title">Metadata fields</h2>
    <input type="search" aria-label="Search fields" placeholder="Search" bind:value={search} />
    <ul>
      {#each found as f (f.id)}
        <li>
          <label>
            <input type="checkbox" checked={layout.fields.includes(f.id)} onchange={() => toggle(f.id)} />
            <span>{f.label}</span>
            <span class="now">{own(f.id) ?? value(f, tags) ?? ''}</span>
          </label>
        </li>
      {:else}
        <li>No field with this name in this photo.</li>
      {/each}
    </ul>
    <div class="actions">
      <button onclick={() => (layout.fields = defaults().fields)}>Reset</button>
      <button class="primary" onclick={() => dialog?.close()}>Done</button>
    </div>
  </dialog>
{/if}

<style>
  dl { display: grid; grid-template-columns: fit-content(45%) minmax(0, 1fr); gap: 4px 14px; margin: 0; padding: 0 12px 10px; font-variant-numeric: tabular-nums; }
  dt { color: var(--muted); overflow-wrap: anywhere; }
  dd { margin: 0; font-weight: 600; overflow-wrap: anywhere; white-space: pre-line; user-select: text; }
  .none { color: var(--muted); font-weight: 400; }
  p { margin: 0; padding: 4px 12px; color: var(--muted); }
  dialog { box-sizing: border-box; width: min(520px, 90vw); height: min(640px, 90vh); border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  dialog[open] { display: flex; flex-direction: column; gap: 10px; }
  h2 { margin: 0; font-size: 18px; }
  ul { flex: 1; overflow: auto; list-style: none; margin: 0; padding: 0; }
  label { display: grid; grid-template-columns: 20px minmax(0, 1fr) minmax(0, 1fr); align-items: center; gap: 10px; min-height: 32px; padding: 0 6px; }
  label:hover { background: var(--line); }
  .now { color: var(--muted); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  input[type='checkbox'] { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); }
  input[type='search'] { min-height: 36px; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover { background: var(--line); }
  .primary, .primary:hover { background: var(--accent); color: var(--on); }
  button:focus-visible, input:focus-visible { outline: 3px solid var(--sel); outline-offset: -1px; }
</style>
