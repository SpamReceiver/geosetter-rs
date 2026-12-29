<script lang="ts">
  import { onMount } from 'svelte';
  import { basemap, problem, styles } from './basemap.svelte';
  import { t } from './i18n.svelte';

  let { onclose }: { onclose: () => void } = $props();

  let id = $state(basemap.id);
  let address = $state(basemap.own.address);
  let credit = $state(basemap.own.credit);
  let wrong = $state('');
  let dialog: HTMLDialogElement;

  onMount(() => dialog.showModal());

  function use(e: SubmitEvent) {
    e.preventDefault();
    const own = { address: address.trim(), credit: credit.trim() };
    const found = id === 'own' ? problem(own.address) : '';
    wrong = found && t(found);
    if (wrong) return;
    basemap.choose(id, own);
    dialog.close();
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="style-title">
  <form onsubmit={use}>
    <h2 id="style-title">{t('Map style')}</h2>
    <div role="radiogroup" aria-labelledby="style-title">
      {#each styles as s (s.id)}
        <label class="style">
          <input type="radio" name="style" value={s.id} bind:group={id} />
          <span>{t(s.name)}</span> <span class="note">{t(s.note)}</span>
        </label>
      {/each}
      <label class="style"><input type="radio" name="style" value="own" bind:group={id} />{t('Own map')}</label>
    </div>
    {#if id === 'own'}
      <div class="own">
        <label>
          {t('Address of the style or the tiles')}
          <input
            type="text" spellcheck="false" autocomplete="off" placeholder={'https://example.org/{z}/{x}/{y}.png'}
            aria-invalid={!!wrong} aria-describedby="style-wrong" bind:value={address} oninput={() => (wrong = '')}
          />
        </label>
        <p id="style-wrong" class="wrong" aria-live="polite">{wrong}</p>
        <label>
          {t('Credit shown on the map')}
          <input type="text" autocomplete="off" placeholder={t('© Map provider')} bind:value={credit} />
        </label>
        <p class="note">{t('Styles usually bring their credit along; for tiles, enter the one the provider asks for. If the provider needs a key, put it in the address. It is stored unencrypted on this computer and sent only to the map provider.')}</p>
      </div>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>{t('Cancel')}</button>
      <button class="primary">{t('Use this map')}</button>
    </div>
  </form>
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(560px, 90vw); max-height: 90vh; border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  h2 { margin: 0 0 10px; font-size: 18px; }
  .style { display: flex; align-items: center; gap: 10px; min-height: 36px; padding: 0 6px; border-radius: 6px; }
  .style:hover { background: var(--line); }
  .note { color: var(--muted); font-size: 14px; }
  .own { padding: 4px 6px 0 34px; }
  .own label { display: grid; gap: 4px; }
  .own p { margin: 4px 0 10px; }
  .wrong { color: var(--ink); font-weight: 600; }
  input[type='radio'] { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); }
  input[type='text'] { box-sizing: border-box; width: 100%; min-height: 36px; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover { background: var(--line); }
  .primary, .primary:hover { background: var(--accent); color: var(--on); }
  button:focus-visible, input:focus-visible { outline: 3px solid var(--sel); outline-offset: 2px; }
</style>
