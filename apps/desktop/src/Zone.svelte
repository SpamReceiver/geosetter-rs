<script lang="ts">
  import { t } from './i18n.svelte';
  import type { HTMLSelectAttributes } from 'svelte/elements';
  let { value = $bindable(), ...others }: HTMLSelectAttributes & { value: string } = $props();

  const here = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const places = Intl.supportedValuesOf('timeZone');
  const offsets = ['-12:00', '-11:00', '-10:00', '-09:30', '-09:00', '-08:00', '-07:00', '-06:00', '-05:00', '-04:00', '-03:30', '-03:00', '-02:00', '-01:00', '+00:00', '+01:00', '+02:00', '+03:00', '+03:30', '+04:00', '+04:30', '+05:00', '+05:30', '+05:45', '+06:00', '+06:30', '+07:00', '+08:00', '+08:45', '+09:00', '+09:30', '+10:00', '+10:30', '+11:00', '+12:00', '+12:45', '+13:00', '+14:00'];
</script>

<select bind:value {...others}>
  <option value="" disabled>{t('Choose…')}</option>
  <option value={here}>{t('This computer: {0}', here)}</option>
  <optgroup label={t('Fixed offset')}>
    {#each offsets as o (o)}<option value={o}>UTC{o}</option>{/each}
  </optgroup>
  <optgroup label={t('Places, summer time by date')}>
    {#each places as p (p)}{#if p !== here}<option value={p}>{p}</option>{/if}{/each}
  </optgroup>
</select>

<style>
  select { min-height: 40px; box-sizing: border-box; width: 100%; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; font-weight: 400; }
  select:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
