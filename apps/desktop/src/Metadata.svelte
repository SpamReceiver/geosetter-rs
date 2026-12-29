<script lang="ts">
  import { metadata } from './api';
  import type { Edit, Shown } from './Areas.svelte';
  import { available, parse, value, type Tags } from './fields';
  import { formatDirection } from './geo';
  import { defaults, layout } from './layout.svelte';
  import { named, said, t } from './i18n.svelte';

  type Props = { photo: Shown; saves: number; choosing: boolean; onedit: (path: string, id: string, edit: Edit) => void };
  let { photo, saves, onedit, choosing = $bindable() }: Props = $props();

  let tags = $state.raw<Tags>({});
  const LOADING = '…'; // stands for every value that is still being read
  let note = $state('');
  let search = $state('');
  let dialog = $state<HTMLDialogElement>();
  let editing = $state(''); // the id of the field
  let draft = $state('');
  let problem = $state('');

  let path = $derived(photo.path);
  let fields = $derived(available(tags, layout.fields));
  let rows = $derived(
    fields.filter((f) => layout.fields.includes(f.id)).map((f) => {
      const edited = f.edit && photo.texts[f.edit];
      return { ...f, value: edited ? edited.now || null : (own(f.id) ?? value(f, tags)), changed: !!edited || (f.id === '@offset' && !!photo.texts.offset) };
    }),
  );
  let found = $derived(
    fields.filter((f) => `${named(f.label)} ${f.id}`.toLowerCase().includes(search.trim().toLowerCase())),
  );

  function own(id: string) {
    if (id === '@name') return photo.name;
    if (id === '@taken') return photo.taken;
    if (id === '@offset') return photo.offset && `UTC${photo.offset.replace('Z', '+00:00')}`;
    if (id === '@position') return photo.at && photo.at.map((n) => n.toFixed(5)).join(', ');
    if (id === '@altitude') return photo.ele === null ? null : `${Math.round(photo.ele)} m`;
    if (id === '@direction') return photo.direction === null ? null : formatDirection(photo.direction, photo.magnetic);
    return null;
  }

  $effect(() => {
    const wanted = path;
    void saves;
    let gone = false;
    note = LOADING;
    // Skips the photos that are only passed on the way to another one.
    const timer = setTimeout(async () => {
      try {
        const read = await metadata(wanted);
        if (gone) return;
        tags = read;
        note = '';
      } catch (e) {
        if (!gone) note = said(e);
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
    editing = '';
  });

  type Row = (typeof rows)[number];

  // A text can only be edited once it is read.
  const editable = (f: Row) => !!f.edit && !photo.error && (f.id === '@taken' || !note);

  function edit(f: Row) {
    if (!editable(f) || editing === f.id) return;
    draft = f.value ?? '';
    problem = '';
    editing = f.id;
  }

  function finish(f: Row) {
    if (editing !== f.id) return; // cancelled, or the field is gone
    const typed = parse(f.edit, draft);
    if (!typed) {
      problem = t('Enter date and time like 2026:05:31 14:30:00.');
      return;
    }
    editing = '';
    if (typed.shown === (f.value ?? '')) return;
    const was = own(f.id) ?? value(f, tags) ?? '';
    onedit(path, f.edit!, { label: f.label, was, now: typed.shown, values: typed.values });
  }

  function key(e: KeyboardEvent, f: Row) {
    if (e.isComposing) return;
    if (e.key === 'Escape') editing = '';
    else if (e.key === 'Enter' && !(e.shiftKey && f.edit === 'description')) finish(f);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function start(input: HTMLInputElement | HTMLTextAreaElement) {
    input.focus();
    input.select();
  }

  $effect(() => {
    if (choosing) dialog?.showModal();
  });

  function toggle(id: string) {
    layout.fields = layout.fields.includes(id) ? layout.fields.filter((f) => f !== id) : [...layout.fields, id];
  }
</script>

<dl>
  {#each rows as f (f.id)}
    <dt>{named(f.label)}</dt>
    {#if editing === f.id}
      <dd>
        {#if f.edit === 'description'}
          <textarea rows="4" aria-label={named(f.label)} bind:value={draft} onkeydown={(e) => key(e, f)} onblur={() => finish(f)} {@attach start}></textarea>
        {:else}
          <input class="edit" aria-label={named(f.label)} aria-invalid={!!problem} bind:value={draft} onkeydown={(e) => key(e, f)} onblur={() => finish(f)} {@attach start} />
        {/if}
        {#if problem}<span class="problem" role="alert">{problem}</span>
        {:else if f.edit === 'keywords'}<span class="tip">{t('Separate keywords with commas.')}</span>
        {:else if f.edit === 'artist'}<span class="tip">{t('Separate several names with semicolons.')}</span>
        {:else if f.edit === 'description'}<span class="tip">{t('Shift+Enter starts a new line.')}</span>{/if}
      </dd>
    {:else}
      <!-- With the keyboard, the button does the same as the double-click. -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <dd class={{ none: f.value === null, can: editable(f) }} title={editable(f) ? t('Double-click to edit') : undefined} ondblclick={() => edit(f)}>
        <span class={{ changed: f.changed }}>{f.value ?? (note && !f.id.startsWith('@') ? '…' : f.changed ? t('Removed') : t('Not set'))}</span>
        {#if f.edit}
          <button class="pencil" aria-label={t('Edit {0}', named(f.label))} disabled={!editable(f)} onclick={() => edit(f)}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20l1-5L16 4l4 4L9 19zM13 7l4 4" /></svg>
          </button>
        {/if}
      </dd>
    {/if}
  {/each}
</dl>
{#if note && note !== LOADING}<p role="alert">{note}</p>{/if}
{#if !rows.length}<p>{t('No fields chosen.')}</p>{/if}

{#if choosing}
  <dialog bind:this={dialog} aria-labelledby="fields-title" onclose={() => { choosing = false; search = ''; }}>
    <h2 id="fields-title">{t('Metadata fields')}</h2>
    <input type="search" aria-label={t('Search fields')} placeholder={t('Search')} bind:value={search} />
    <ul>
      {#each found as f (f.id)}
        <li>
          <label>
            <input type="checkbox" checked={layout.fields.includes(f.id)} onchange={() => toggle(f.id)} />
            <span>{named(f.label)}{#if f.edit}<svg viewBox="0 0 24 24" role="img" aria-label={t('can be edited')}><path d="M4 20l1-5L16 4l4 4L9 19zM13 7l4 4" /></svg>{/if}</span>
            <span class="now">{own(f.id) ?? value(f, tags) ?? ''}</span>
          </label>
        </li>
      {:else}
        <li>{t('No field with this name in this photo.')}</li>
      {/each}
    </ul>
    <div class="actions">
      <button onclick={() => (layout.fields = defaults().fields)}>{t('Reset')}</button>
      <button class="primary" onclick={() => dialog?.close()}>{t('Done')}</button>
    </div>
  </dialog>
{/if}

<style>
  dl { display: grid; grid-template-columns: fit-content(45%) minmax(0, 1fr); gap: 4px 14px; margin: 0; padding: 0 12px 10px; font-variant-numeric: tabular-nums; }
  dt { color: var(--muted); overflow-wrap: anywhere; }
  dd { margin: 0; font-weight: 600; overflow-wrap: anywhere; white-space: pre-line; user-select: text; }
  .can { display: flex; align-items: start; justify-content: space-between; gap: 6px; cursor: text; }
  .can span { min-width: 0; }
  .changed { padding: 0 4px; border-radius: 3px; background: var(--warn); color: var(--warnink); }
  .pencil { flex: none; display: grid; place-items: center; width: 24px; min-height: 22px; padding: 0; color: var(--muted); }
  dd:not(.can) .pencil { display: none; }
  svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linejoin: round; }
  label svg { margin-left: 6px; vertical-align: -2px; color: var(--muted); }
  .edit, textarea { box-sizing: border-box; width: 100%; padding: 3px 6px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; font-weight: 400; }
  textarea { display: block; resize: vertical; }
  .tip, .problem { display: block; font-size: 13px; font-weight: 400; color: var(--muted); }
  .problem { padding: 2px 6px; border-radius: 3px; background: var(--warn); color: var(--warnink); }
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
  button:focus-visible, input:focus-visible, textarea:focus-visible { outline: 3px solid var(--sel); outline-offset: -1px; }
</style>
