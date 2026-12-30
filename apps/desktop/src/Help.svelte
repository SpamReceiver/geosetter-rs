<script lang="ts">
  import { onMount } from 'svelte';
  import About from './About.svelte';
  import de from './help.de.html?raw';
  import en from './help.html?raw';
  import { i18n, t } from './i18n.svelte';

  type Props = { topic: string; onclose: () => void };
  let { topic = $bindable(), onclose }: Props = $props();

  const read = (html: string) => [...new DOMParser().parseFromString(html, 'text/html').querySelectorAll('section')].map((s) => ({
    id: s.id,
    title: s.title,
    html: s.innerHTML,
    words: `${s.title} ${s.textContent}`.toLowerCase().replace(/\s+/g, ' '),
  }));
  let topics = $derived(read(i18n.language === 'de' ? de : en));

  let search = $state('');
  let about = $state(false);
  let dialog: HTMLDialogElement;
  let article: HTMLElement;

  let wanted = $derived(search.toLowerCase().split(/\s+/).filter(Boolean));
  let found = $derived(topics.filter((s) => wanted.every((w) => s.words.includes(w))));
  // While searching, the first hit is shown unless the current topic is one.
  let current = $derived(found.find((s) => s.id === topic) ?? found[0]);

  onMount(() => {
    dialog.showModal();
    dialog.querySelector('input')?.focus();
  });

  $effect(() => {
    void current;
    article.scrollTop = 0;
  });

  function follow(e: MouseEvent) {
    const link = (e.target as Element).closest('a');
    if (!link) return;
    e.preventDefault();
    search = '';
    topic = link.hash.slice(1);
  }
</script>

<!-- Escape closes only the help, not what is behind it. -->
<dialog bind:this={dialog} {onclose} aria-labelledby="help-title" onkeydown={(e) => e.key === 'Escape' && e.stopPropagation()}>
  <header>
    <h1 id="help-title">{t('Help')}</h1>
    <div>
      <button title={t('Version, licence and credits of the app')} onclick={() => (about = true)}>{t('About geosetter-rs')}</button>
      <button onclick={() => dialog.close()}>{t('Close')}</button>
    </div>
  </header>
  <div class="columns">
    <nav aria-label={t('Topics')}>
      <input type="search" aria-label={t('Search the help')} placeholder={t('Search')} bind:value={search} />
      <ul>
        {#each found as s (s.id)}
          <li><button aria-current={s === current ? 'page' : undefined} onclick={() => (topic = s.id)}>{s.title}</button></li>
        {/each}
      </ul>
      <p aria-live="polite">{found.length ? '' : t('No topic contains these words.')}</p>
    </nav>
    <!-- Links are the only thing to click here, and they work with the keyboard too. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <article bind:this={article} onclick={follow}>
      {#if current}
        <h2>{current.title}</h2>
        {@html current.html}
      {/if}
    </article>
  </div>
  {#if about}<About onclose={() => (about = false)} />{/if}
</dialog>

<style>
  dialog { box-sizing: border-box; width: min(960px, 94vw); height: min(720px, 90vh); max-width: none; max-height: none; padding: 0; border: 0; border-radius: 8px; background: var(--panel); color: var(--ink); }
  dialog[open] { display: flex; flex-direction: column; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 8px 12px 8px 20px; background: var(--paper); }
  h1 { margin: 0; font-size: 20px; }
  .columns { flex: 1; display: flex; min-height: 0; }
  nav { box-sizing: border-box; flex: none; width: 240px; padding: 14px 12px; overflow: auto; border-right: 1px solid var(--line); }
  nav ul { list-style: none; margin: 10px 0; padding: 0; }
  nav p { margin: 0 8px; color: var(--muted); }
  input { box-sizing: border-box; width: 100%; min-height: 36px; padding: 0 10px; border: 1px solid var(--muted); border-radius: 4px; background: var(--panel); color: inherit; font: inherit; }
  button { min-height: 36px; padding: 0 12px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover, [aria-current] { background: var(--line); }
  nav button { width: 100%; padding: 6px 8px; text-align: left; }
  button:focus-visible, input:focus-visible, article :global(a:focus-visible) { outline: 3px solid var(--sel); outline-offset: 2px; }
  article { flex: 1; min-width: 0; padding: 18px 28px 28px; overflow: auto; line-height: 1.55; }
  article > :global(*) { max-width: 66ch; }
  h2 { margin: 0 0 12px; font-size: 22px; }
  article :global(h3) { margin: 22px 0 6px; font-size: 16px; }
  article :global(:is(ul, ol)) { margin: 8px 0; padding-left: 24px; }
  article :global(li) { margin: 6px 0; }
  article :global(dt) { margin-top: 12px; font-weight: 600; }
  article :global(dd) { margin: 2px 0 0; }
  article :global(a) { color: var(--accent); }
  article :global(kbd) { padding: 1px 6px; border: 1px solid var(--muted); border-radius: 4px; font: inherit; font-size: 13px; }
</style>
