<script lang="ts">
  import { app } from "../state.svelte";
  import { MODES } from "../ui";
  import type { ChampRef } from "../types";

  let query = $state("");

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = app.champions;
    if (!q) return list;
    return list.filter((c) => c.name.toLowerCase().includes(q) || c.slug.includes(q));
  });

  function pick(c: ChampRef) {
    app.select(c, { mode: app.mode, lane: app.mode === "sr" ? "middle" : null });
  }
</script>

<div class="home">
  <div class="hero">
    <img class="logo" src="/lantern.png" alt="LanternGG" />
    <div class="ht">
      <div class="title">Lantern<span class="dot">.gg</span></div>
      <div class="tag">Pick a champion to see runes, items, spells & skill order — for any mode.</div>
    </div>
  </div>

  <div class="controls">
    <div class="search">
      <span class="ic">⌕</span>
      <input bind:value={query} placeholder="Search champion…" />
      <span class="mono count">{results.length}</span>
    </div>
    <div class="modes">
      <span class="mlabel">Mode</span>
      {#each MODES as m}
        <button class="mchip" class:active={app.mode === m.id} onclick={() => app.setMode(m.id)}>{m.label}</button>
      {/each}
    </div>
  </div>

  {#if app.champions.length === 0}
    <div class="empty mono">Loading champions…</div>
  {:else}
    <div class="grid">
      {#each results as c (c.id)}
        <button class="cell" onclick={() => pick(c)}>
          {#if c.icon}<img src={c.icon} alt={c.name} loading="lazy" />{:else}<span class="ph">{c.name[0]}</span>{/if}
          <span class="nm">{c.name}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: 22px;
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 8px 0 4px;
  }
  .logo {
    width: 56px;
    height: 56px;
    border-radius: 13px;
  }
  .title {
    font-size: 28px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }
  .dot {
    color: var(--green);
  }
  .tag {
    font-size: 14px;
    color: var(--text-3);
    margin-top: 3px;
  }
  .controls {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 11px;
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 14px 16px;
  }
  .search:focus-within {
    border-color: #1f7a55;
  }
  .search .ic {
    color: var(--green);
    font-size: 17px;
  }
  .search input {
    flex: 1;
    background: none;
    border: none;
    color: var(--text);
    font-size: 16px;
  }
  .search .count {
    font-size: 12px;
    color: var(--faint);
  }
  .modes {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .mlabel {
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
    margin-right: 4px;
  }
  .mchip {
    padding: 7px 13px;
    border-radius: 8px;
    background: var(--card);
    border: 1px solid var(--line-2);
    font-size: 12.5px;
    color: var(--text-3);
    transition:
      color 0.1s,
      border-color 0.1s;
  }
  .mchip:hover {
    color: var(--text-2);
  }
  .mchip.active {
    background: #0f1a16;
    border-color: #1f7a55;
    color: var(--green);
    font-weight: 600;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    gap: 8px;
  }
  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 7px;
    padding: 10px 4px;
    border-radius: 11px;
    border: 1px solid transparent;
    transition:
      background 0.1s,
      border-color 0.1s;
  }
  .cell:hover {
    background: #0e1f17;
    border-color: #1f7a55;
  }
  .cell img,
  .cell .ph {
    width: 52px;
    height: 52px;
    border-radius: 10px;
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
    font-size: 11.5px;
    color: var(--text-3);
    text-align: center;
    line-height: 1.15;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .empty {
    padding: 40px;
    text-align: center;
    color: var(--faint);
  }
</style>
