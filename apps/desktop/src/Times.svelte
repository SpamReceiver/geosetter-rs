<script lang="ts">
  import { onMount } from 'svelte';
  import { correctTimes } from './api';
  import type { Shown } from './Areas.svelte';
  import { civil } from './fields';
  import Zone from './Zone.svelte';
  import { count, plural, said, t } from './i18n.svelte';

  export type NewTime = { path: string; taken: string; offset: string | null };
  type Props = {
    photos: Shown[];
    /** The photo whose correct time can be entered. */
    focused?: Shown;
    onapply: (times: NewTime[]) => void;
    onhelp: () => void;
    onclose: () => void;
  };
  let { photos, focused, onapply, onhelp, onclose }: Props = $props();

  let mode = $state<'clock' | 'travel' | 'zone'>('clock');
  let sign = $state(1);
  let days = $state<number | null>(0);
  let hours = $state<number | null>(0);
  let minutes = $state<number | null>(0);
  let seconds = $state<number | null>(0);
  let camera = $state('');
  let place = $state('');
  let found = $state.raw<NewTime[]>([]);
  let failed = $state(0);
  let wrong = $state('');
  let dialog: HTMLDialogElement;

  let dated = $derived(photos.filter((p) => p.taken));
  let undated = $derived(photos.length - dated.length);
  let unzoned = $derived(dated.some((p) => !p.offset));
  let example = $derived(dated.find((p) => p.path === focused?.path) ?? dated[0]);
  let shift = $derived(sign * ((days ?? 0) * 86400 + (hours ?? 0) * 3600 + (minutes ?? 0) * 60 + (seconds ?? 0)));
  let missing = $derived(
    mode === 'travel' && unzoned && !camera ? t('Choose the time zone of the camera.')
    : mode !== 'clock' && !place ? t('Choose the time zone where you took the photos.')
    : '',
  );
  let rows = $derived(
    found.map((n) => {
      const old = dated.find((p) => p.path === n.path)!;
      const offset = n.offset ?? old.offset;
      return { ...n, name: old.name, was: `${old.taken} ${old.offset ?? ''}`.trim(), now: `${n.taken} ${offset ?? ''}`.trim() };
    }),
  );
  let changed = $derived(missing || wrong ? [] : rows.filter((r) => r.was !== r.now));

  let result = $derived.by(() => {
    if (wrong || missing) return wrong || missing;
    const parts = [t('The time changes in {0}.', count(changed.length))];
    if (undated) parts.push(plural(undated, '1 photo without a capture time is left out.', '{0} photos without a capture time are left out.'));
    if (failed) parts.push(plural(failed, '1 photo with an invalid time is left out.', '{0} photos with an invalid time are left out.'));
    return parts.join(' ');
  });

  onMount(() => dialog.showModal());

  let asked = 0;
  $effect(() => {
    const to = mode === 'clock' ? null : place;
    const shots = dated.map((p) => ({ path: p.path, taken: p.taken, zone: mode === 'zone' ? place : (p.offset ?? camera) }));
    const slow = mode === 'clock' ? shift : 0;
    const turn = ++asked;
    if (missing) return;
    correctTimes(shots, slow, to)
      .then((times) => {
        if (turn !== asked) return; // an older answer that arrives late
        wrong = '';
        failed = times.filter((time) => !time).length;
        found = times.flatMap((time, i) => (time ? [{ path: shots[i].path, taken: time[0], offset: time[1] }] : []));
      })
      .catch((e) => {
        if (turn === asked) wrong = said(e);
      });
  });

  const input = (time: string) => time.replace(/^(\d+):(\d+):/, '$1-$2-').replace(' ', 'T');

  /** Works the correction out from the time that the example photo should have. */
  function useTime(e: Event & { currentTarget: HTMLInputElement }) {
    const slow = civil(e.currentTarget.value) - civil(input(example.taken!));
    if (!Number.isFinite(slow)) return;
    sign = slow < 0 ? -1 : 1;
    let rest = Math.abs(slow);
    days = Math.floor(rest / 86400);
    rest %= 86400;
    hours = Math.floor(rest / 3600);
    minutes = Math.floor((rest % 3600) / 60);
    seconds = rest % 60;
  }

  let right = $derived.by(() => {
    const time = example && civil(input(example.taken!)) + shift;
    return Number.isFinite(time) ? new Date(time * 1000).toISOString().slice(0, 19) : '';
  });

  function apply(e: SubmitEvent) {
    e.preventDefault();
    onapply(changed);
    dialog.close();
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="times-title">
  <form onsubmit={apply}>
    <h2 id="times-title">{t('Correct the capture times of {0}', count(photos.length))}</h2>
    <div role="radiogroup" aria-labelledby="times-title">
      <label class="mode"><input type="radio" name="mode" value="clock" bind:group={mode} />{t('The camera clock was wrong')}</label>
      <label class="mode"><input type="radio" name="mode" value="travel" bind:group={mode} />{t('The camera showed the time of another place')}</label>
      <label class="mode"><input type="radio" name="mode" value="zone" bind:group={mode} />{t('The time is right, but the time zone is missing or wrong')}</label>
    </div>

    {#if mode === 'clock'}
      <div class="fields">
        <label>{t('Change the times to')}
          <select bind:value={sign}><option value={1}>{t('later')}</option><option value={-1}>{t('earlier')}</option></select>
        </label>
        <label>{t('Days')}<input type="number" min="0" max="36500" bind:value={days} /></label>
        <label>{t('Hours')}<input type="number" min="0" max="999" bind:value={hours} /></label>
        <label>{t('Minutes')}<input type="number" min="0" max="999" bind:value={minutes} /></label>
        <label>{t('Seconds')}<input type="number" min="0" max="999" bind:value={seconds} /></label>
      </div>
      {#if example}
        <div class="one"><label>{t('Or enter the correct time of {0}', example.name)}<input type="datetime-local" step="1" value={right} onchange={useTime} /></label></div>
      {/if}
    {:else}
      <div class="fields wide">
        {#if mode === 'travel' && unzoned}<label>{t('Time zone of the camera')}<Zone bind:value={camera} /></label>{/if}
        <label>{t('Time zone where you took the photos')}<Zone bind:value={place} /></label>
      </div>
      {#if mode === 'travel' && dated.some((p) => p.offset)}<p>{t('Photos that store a time zone are converted from that one.')}</p>{/if}
    {/if}

    <div class="scroll">
      <table>
        <thead><tr><th scope="col">{t('Photo')}</th><th scope="col">{t('Now')}</th><th scope="col">{t('New')}</th></tr></thead>
        <tbody>
          {#each missing ? [] : rows as r (r.path)}
            <tr class={{ same: r.was === r.now }}><td>{r.name}</td><td>{r.was}</td><td>{r.now}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="result" aria-live="polite">{result}</p>
    <p>{t('Positions that you already set do not move. Nothing is written until you save.')}</p>
    <div class="actions">
      <button type="button" class="help" title="F1" onclick={onhelp}>{t('Help')}</button>
      <button type="button" onclick={() => dialog.close()}>{t('Cancel')}</button>
      <button class="primary" disabled={!changed.length}>{t('Change the times')}</button>
    </div>
  </form>
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(760px, 92vw); max-height: 92vh; border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  h2 { margin: 0 0 8px; font-size: 18px; }
  p { margin: 0 0 8px; color: var(--muted); }
  .mode { display: flex; align-items: center; gap: 10px; min-height: 36px; padding: 0 6px; border-radius: 6px; }
  .mode:hover { background: var(--line); }
  input[type='radio'] { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); }
  .fields { display: grid; grid-template-columns: 1.6fr repeat(4, 1fr); gap: 12px; margin: 10px 0; }
  .wide { grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); }
  .fields label, .one label { display: grid; gap: 4px; align-content: end; font-weight: 600; }
  .one { margin-bottom: 12px; }
  .one label { overflow-wrap: anywhere; }
  select, input:not([type='radio']) { min-height: 40px; box-sizing: border-box; width: 100%; min-width: 0; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; font-weight: 400; }
  .one input { max-width: 260px; }
  .scroll { max-height: 220px; overflow: auto; margin-bottom: 10px; border: 1px solid var(--line); border-radius: 6px; }
  table { border-collapse: collapse; width: 100%; font-variant-numeric: tabular-nums; }
  th, td { padding: 5px 12px; text-align: left; border-bottom: 1px solid var(--line); }
  th { position: sticky; top: 0; background: var(--paper); }
  .same { color: var(--muted); }
  .result { color: var(--ink); font-weight: 600; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .help { margin-right: auto; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: var(--line); }
  button:disabled { opacity: 0.4; cursor: default; }
  .primary, .primary:hover:not(:disabled) { background: var(--accent); color: var(--on); }
  button:focus-visible, select:focus-visible, input:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
