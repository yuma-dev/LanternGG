<script lang="ts">
  import { app } from "../state.svelte";
  import type { ChampRef } from "../types";

  let { onClose }: { onClose: () => void } = $props();
  let query = $state("");
  let inputEl = $state<HTMLInputElement>();

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = app.champions;
    if (!q) return list;
    return list.filter((c) => c.name.toLowerCase().includes(q) || c.slug.includes(q)).slice(0, 60);
  });

  function pick(c: ChampRef) {
    app.select(c);
    onClose();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") onClose();
    if (e.key === "Enter" && results.length) pick(results[0]);
  }

  $effect(() => {
    inputEl?.focus();
  });
</script>

<div
  class="overlay"
  role="button"
  tabindex="-1"
  onclick={(e) => e.target === e.currentTarget && onClose()}
  onkeydown={(e) => e.key === "Escape" && onClose()}
>
  <div class="palette">
    <div class="search">
      <span class="ic">⌕</span>
      <input
        bind:this={inputEl}
        bind:value={query}
        onkeydown={onKey}
        placeholder="Search champion…"
      />
      <span class="hint mono">{results.length} champions</span>
    </div>
    <div class="grid">
      {#each results as c (c.id)}
        <button class="cell" class:sel={app.champion?.id === c.id} onclick={() => pick(c)}>
          {#if c.icon}
            <img src={c.icon} alt={c.name} loading="lazy" />
          {:else}
            <span class="ph">{c.name[0]}</span>
          {/if}
          <span class="nm">{c.name}</span>
        </button>
      {/each}
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(4, 6, 8, 0.72);
    backdrop-filter: blur(3px);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 9vh;
    z-index: 100;
    animation: fadein 0.12s ease;
  }
  .palette {
    width: 680px;
    max-width: 92vw;
    max-height: 76vh;
    display: flex;
    flex-direction: column;
    background: #0d1219;
    border: 1px solid var(--line-3);
    border-radius: 14px;
    box-shadow: var(--pop-shadow);
    overflow: hidden;
    animation: pop 0.16s var(--ease);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 16px;
    border-bottom: 1px solid var(--line-2);
  }
  .search .ic {
    color: var(--green);
    font-size: 16px;
  }
  .search input {
    flex: 1;
    background: none;
    border: none;
    color: var(--text);
    font-size: 16px;
  }
  .search .hint {
    font-size: 11px;
    color: var(--faint);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(78px, 1fr));
    gap: 6px;
    padding: 14px;
    overflow-y: auto;
  }
  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px 4px;
    border-radius: 10px;
    border: 1px solid transparent;
    transition:
      background 0.1s,
      border-color 0.1s,
      transform 0.14s var(--ease);
  }
  .cell:hover {
    background: #0e1f17;
    border-color: var(--green-line);
    transform: translateY(-2px);
  }
  .cell.sel {
    background: #0e1f17;
    border-color: var(--green);
  }
  .cell img,
  .cell .ph {
    width: 48px;
    height: 48px;
    border-radius: 9px;
    border: 1px solid var(--line-3);
  }
  .cell .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    background: #11151c;
    font-weight: 800;
    color: var(--text-3);
  }
  .cell .nm {
    font-size: 11px;
    color: var(--text-3);
    text-align: center;
    line-height: 1.15;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    max-width: 100%;
  }
</style>
