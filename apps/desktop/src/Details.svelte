<script lang="ts">
  import { onMount } from 'svelte';
  import { DETAILS, type Detail } from './details';
  import { t } from './i18n.svelte';
  import { defaults, layout } from './layout.svelte';

  let { onclose }: { onclose: () => void } = $props();
  let dialog: HTMLDialogElement;

  onMount(() => dialog.showModal());

  function toggle(id: Detail) {
    layout.details = layout.details.includes(id) ? layout.details.filter((d) => d !== id) : [...layout.details, id];
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="details-title">
  <h2 id="details-title">{t('Details under the photos')}</h2>
  <p>{t('A photo shows only what it has.')}</p>
  {#each DETAILS as d (d.id)}
    <label><input type="checkbox" checked={layout.details.includes(d.id)} onchange={() => toggle(d.id)} />{t(d.label)}</label>
  {/each}
  <div class="actions">
    <button onclick={() => (layout.details = defaults().details)}>{t('Reset')}</button>
    <button class="primary" onclick={() => dialog.close()}>{t('Done')}</button>
  </div>
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(340px, 90vw); border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  h2 { margin: 0; font-size: 18px; }
  p { margin: 4px 0 8px; color: var(--muted); }
  label { display: flex; align-items: center; gap: 10px; min-height: 32px; padding: 0 6px; }
  label:hover { background: var(--line); }
  input { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 10px; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover { background: var(--line); }
  .primary, .primary:hover { background: var(--accent); color: var(--on); }
  button:focus-visible, input:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
