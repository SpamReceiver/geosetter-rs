<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { loadTracks, type Columns, type Layout } from './api';
  import Zone from './Zone.svelte';
  import { plural, said, t } from './i18n.svelte';

  type Props = {
    path: string;
    layout: Layout;
    /** How many files have these columns. */
    files: number;
    /** The files can be left out, because others are read as well. */
    skippable: boolean;
    /** Called once, with null if the file is not to be read. */
    onclose: (columns: Columns | null) => void;
    onhelp: () => void;
  };
  let { path, layout, files, skippable, onclose, onhelp }: Props = $props();

  // The choice for each kind of file, so that the next one from the same device needs no work.
  const KEY = 'csv-columns';
  const file = untrack(() => layout); // stays the same while the dialog is open
  const kind = file.names.join('\n');

  function remembered(): Record<string, Partial<Columns>> {
    try {
      return Object(JSON.parse(localStorage.getItem(KEY) ?? '{}'));
    } catch {
      return {};
    }
  }

  const last = Object(remembered()[kind]) as Partial<Columns>;
  const names = [...new Set(file.names.filter(Boolean))];
  const known = (name: unknown) => names.find((n) => n === name) ?? '';

  let time = $state(known(last.time ?? file.time));
  let lat = $state(known(last.lat ?? file.lat));
  let lon = $state(known(last.lon ?? file.lon));
  let ele = $state(known(last.ele === undefined ? file.ele : last.ele));
  let zone = $state(typeof last.zone === 'string' ? last.zone : '');
  let wrong = $state('');
  let checking = $state(false);
  let result: Columns | null = null;
  let dialog: HTMLDialogElement;

  let example = $derived(layout.rows[0]?.[layout.names.indexOf(time)] ?? '');
  // The time of day, then Z or an offset. A date alone can also end like an offset.
  let zoned = $derived(/:\d\d(\.\d+)?\s*(Z|[+-]\d\d(:?\d\d)?)$/i.test(example));
  let ready = $derived(!!time && !!lat && !!lon && (zoned || !!zone));

  const roles = $derived([[time, t('Time')], [lat, t('Latitude')], [lon, t('Longitude')], [ele, t('Altitude')]]);
  const role = (name: string) => roles.filter(([n]) => n && n === name).map(([, r]) => r).join(', ');

  onMount(() => dialog.showModal());

  async function use(e: SubmitEvent) {
    e.preventDefault();
    const columns = { time, lat, lon, ele: ele || null, zone: zoned ? null : zone, delimiter: layout.delimiter };
    checking = true;
    try {
      await loadTracks([path], { [path]: columns });
    } catch (e) {
      wrong = said(e);
      return;
    } finally {
      checking = false;
    }
    localStorage.setItem(KEY, JSON.stringify({ ...remembered(), [kind]: columns }));
    result = columns;
    dialog.close();
  }
</script>

{#snippet options()}
  {#each names as n (n)}<option value={n}>{n}</option>{/each}
{/snippet}

<dialog bind:this={dialog} onclose={() => onclose(result)} aria-labelledby="columns-title">
  <form onsubmit={use} onchange={() => (wrong = '')}>
    <h2 id="columns-title">{t('Columns of {0}', path.split(/[\\/]/).at(-1)!)}</h2>
    <p>{t('The app could not tell what each column of this file holds, or its times have no time zone.')}</p>
    {#if files > 1}<p>{t('Your choice counts for all {0} files with these columns.', files)}</p>{/if}
    <div class="scroll">
      <table>
        <thead>
          <tr>{#each layout.names as n, i (i)}<th scope="col">{n}<span class="role">{role(n)}</span></th>{/each}</tr>
        </thead>
        <tbody>
          {#each layout.rows as row, i (i)}<tr>{#each row as value, k (k)}<td>{value}</td>{/each}</tr>{/each}
        </tbody>
      </table>
    </div>
    <div class="fields">
      <label>{t('Time column')}<select bind:value={time}><option value="" disabled>{t('Choose…')}</option>{@render options()}</select></label>
      <label>{t('Latitude column')}<select bind:value={lat}><option value="" disabled>{t('Choose…')}</option>{@render options()}</select></label>
      <label>{t('Longitude column')}<select bind:value={lon}><option value="" disabled>{t('Choose…')}</option>{@render options()}</select></label>
      <label>{t('Altitude column')}<select bind:value={ele}><option value="">{t('None')}</option>{@render options()}</select></label>
      {#if time && !zoned}<label class="wide">{t('Time zone of the track')}<Zone bind:value={zone} /></label>{/if}
    </div>
    <p class="wrong" aria-live="polite">{wrong}</p>
    <div class="actions">
      <button type="button" class="help" title="F1" onclick={onhelp}>{t('Help')}</button>
      <button type="button" onclick={() => dialog.close()}>{skippable ? plural(files, 'Skip this file', 'Skip these {0} files') : t('Cancel')}</button>
      <button class="primary" disabled={!ready || checking}>{t('Use these columns')}</button>
    </div>
  </form>
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(720px, 90vw); max-height: 90vh; border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  h2 { margin: 0 0 6px; font-size: 18px; overflow-wrap: anywhere; }
  p { margin: 0 0 10px; color: var(--muted); }
  .scroll { overflow-x: auto; border: 1px solid var(--line); border-radius: 6px; }
  table { border-collapse: collapse; width: 100%; font-variant-numeric: tabular-nums; }
  th, td { padding: 6px 12px; text-align: left; vertical-align: top; white-space: nowrap; border-top: 1px solid var(--line); }
  th { border-top: 0; background: var(--paper); }
  .role { display: block; min-height: 1.4em; font-size: 13px; font-weight: 400; color: var(--sel); }
  .fields { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 12px 16px; margin: 16px 0 10px; }
  .wide { grid-column: 1 / -1; }
  label { display: grid; gap: 4px; font-weight: 600; }
  select { min-height: 40px; box-sizing: border-box; width: 100%; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; font-weight: 400; }
  .wrong { padding: 6px 10px; border-radius: 4px; background: var(--warn); color: var(--warnink); font-weight: 600; overflow-wrap: anywhere; }
  .wrong:empty { display: none; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .help { margin-right: auto; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  button:focus-visible, select:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
