<script lang="ts">
  import type { Snippet } from 'svelte';

  /** A button that opens a list below it. `stay` keeps the list open after a choice, for switches. */
  type Props = { label: string; title: string; stay?: boolean; icon: Snippet; children: Snippet };
  let { label, title, stay = false, icon, children }: Props = $props();

  let open = $state(false);
  let root: HTMLElement;
  let opener: HTMLButtonElement;

  function key(e: KeyboardEvent) {
    if (!open || e.key !== 'Escape') return;
    e.stopPropagation(); // Escape also stops the reading and the aiming
    open = false;
    opener.focus();
  }
</script>

<svelte:window onpointerdowncapture={(e) => !root.contains(e.target as Node) && (open = false)} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="menu" bind:this={root} onkeydown={key} onfocusout={(e) => e.relatedTarget && !root.contains(e.relatedTarget as Node) && (open = false)}>
  <button bind:this={opener} aria-expanded={open} {title} onclick={() => (open = !open)}>{@render icon()}{label}</button>
  {#if open}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <div class="list" role="group" aria-label={label} onclick={(e) => !stay && (e.target as Element).closest('button') && (open = false)}>
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .menu { position: relative; }
  .menu > button::after { content: '▾' / ''; }
  .menu > button[aria-expanded='true'] { background: var(--line); }
  .list { position: absolute; top: calc(100% + 6px); right: 0; z-index: 6; display: grid; width: max-content; padding: 6px; border: 1px solid var(--line); border-radius: 8px; background: var(--panel); box-shadow: 0 4px 16px #0004; }
  .menu :global(button) { display: flex; align-items: center; gap: 8px; min-height: 34px; padding: 0 8px; border: 0; border-radius: 6px; background: transparent; color: inherit; font: inherit; font-weight: 600; white-space: nowrap; text-align: left; cursor: pointer; }
  .menu :global(button:hover:not(:disabled)) { background: var(--line); }
  .menu :global(button:disabled) { opacity: 0.4; cursor: default; }
  .menu :global(button:focus-visible) { outline: 3px solid var(--sel); outline-offset: 0; }
  .menu :global(svg) { flex: none; }
</style>
