<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../state.svelte";
  import { mh } from "../mh.svelte";
  import { MODES, kdaRatio, placementLabel, resultColor, timeAgo } from "../ui";
  import type { ChampRef } from "../types";

  let query = $state("");

  onMount(() => {
    mh.start();
  });

  // Last 5 matches (unfiltered) + a last-20 winrate chip. Renders nothing when there's no data.
  const recent = $derived(mh.matches.slice(0, 5));
  const last20 = $derived.by(() => {
    const l = mh.summary?.last20;
    return l && l.games > 0 ? Math.round((l.wins / l.games) * 100) : null;
  });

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
  {#if recent.length > 0}
    <div class="recent">
      <div class="rhead">
        <span class="rtitle">Recent Matches</span>
        <button class="viewall" onclick={() => app.openProfile()}>View all →</button>
      </div>
      <div class="rstrip">
        {#if last20 != null}
          <button class="summary-card" onclick={() => app.openProfile()}>
            <span class="sc-label">Last 20</span>
            <span
              class="sc-val tabnum"
              style:color={last20 >= 50 ? "var(--pwin)" : "var(--ploss)"}>{last20}%</span
            >
          </button>
        {/if}
        {#each recent as m (m.gameId)}
          {@const arena = m.mode === "CHERRY"}
          {@const accent = resultColor({ arena, placement: m.me.placement, win: m.me.win })}
          {@const champ = mh.championById.get(m.me.championId)}
          <button class="rcard" style:--accent={accent} onclick={() => app.openProfile()}>
            <div class="rc-top">
              <span class="rc-res" style:color={accent}
                >{arena ? placementLabel(m.me.placement) : m.me.win ? "Victory" : "Defeat"}</span
              >
              <span class="rc-time">{timeAgo(m.gameCreationMs)}</span>
            </div>
            <div class="rc-bot">
              {#if champ?.icon}
                <img class="rc-ico" src={champ.icon} alt={champ.name} />
              {:else}
                <span class="rc-ico ph"></span>
              {/if}
              <span class="rc-kda tabnum"
                >{m.me.kills}/<span class="d">{m.me.deaths}</span>/{m.me.assists}
                <span class="rat">{kdaRatio(m.me.kills, m.me.deaths, m.me.assists)}</span></span
              >
            </div>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <div class="hero">
    <img class="logo" src="/lantern.png" alt="LanternGG" />
    <div class="ht">
      <div class="title">Lantern<span class="dot">.gg</span></div>
      <div class="tag">Pick a champion to see runes, items, spells & skill order - for any mode.</div>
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
    width: 60px;
    height: 60px;
    /* The mark is a cut-out PNG, not a square: glow via filter so it follows the alpha. */
    filter: drop-shadow(0 0 14px rgba(31, 209, 135, 0.55)) drop-shadow(0 6px 10px rgba(0, 0, 0, 0.6));
  }
  .title {
    font-size: 30px;
    font-weight: 800;
    letter-spacing: -0.025em;
  }
  .dot {
    color: var(--green);
    text-shadow: 0 0 18px var(--green-glow);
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
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 14px 16px;
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .search:focus-within {
    border-color: var(--green-line);
    box-shadow:
      var(--card-shadow),
      0 0 0 3px rgba(31, 209, 135, 0.12);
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
    border-radius: 999px;
    background: var(--card);
    border: 1px solid var(--line-2);
    font-size: 12.5px;
    color: var(--text-3);
    transition:
      color 0.1s,
      border-color 0.1s,
      background 0.1s;
  }
  .mchip:hover {
    color: var(--text-2);
    border-color: var(--line-hover);
  }
  .mchip.active {
    background: var(--green-dim);
    border-color: var(--green-line);
    color: var(--green);
    font-weight: 600;
    box-shadow:
      inset 0 0 0 1px rgba(31, 209, 135, 0.12),
      0 0 14px -6px var(--green-glow);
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
      background 0.12s,
      border-color 0.12s,
      transform 0.16s var(--ease);
  }
  .cell:hover {
    background: #0e1f17;
    border-color: var(--green-line);
    transform: translateY(-3px);
    box-shadow: 0 12px 24px -12px rgba(0, 0, 0, 0.9), 0 0 24px -10px var(--green-glow);
  }
  .cell:hover .nm {
    color: var(--text);
  }
  .cell img,
  .cell .ph {
    width: 52px;
    height: 52px;
    border-radius: 10px;
    border: 1px solid var(--line-3);
    filter: saturate(0.92);
    transition:
      filter 0.16s,
      box-shadow 0.16s;
  }
  .cell:hover img {
    filter: saturate(1.1) brightness(1.06);
    box-shadow:
      0 0 0 1px rgba(31, 209, 135, 0.4),
      0 6px 16px -6px rgba(0, 0, 0, 0.8);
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
  .recent {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .rhead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
  .rtitle {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--faint);
  }
  .viewall {
    font-size: 12px;
    color: var(--muted);
    font-weight: 600;
  }
  .viewall:hover {
    color: var(--text-2);
  }
  .rstrip {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .summary-card {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    width: 100px;
    padding: 10px 12px;
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-radius: 10px;
    text-align: left;
    transition:
      border-color 0.12s,
      transform 0.16s var(--ease);
  }
  .summary-card:hover {
    border-color: var(--line-3);
    transform: translateY(-1px);
  }
  .sc-label {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--faint);
    font-weight: 600;
  }
  .sc-val {
    font-size: 22px;
    font-weight: 800;
  }
  .rcard {
    width: 150px;
    padding: 10px;
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-left: 3px solid var(--accent);
    border-radius: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: left;
    transition:
      border-color 0.12s,
      transform 0.16s var(--ease);
  }
  .rcard:hover {
    border-color: var(--line-3);
    border-left-color: var(--accent);
    transform: translateY(-1px);
  }
  .rc-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
  }
  .rc-res {
    font-size: 12px;
    font-weight: 800;
  }
  .rc-time {
    font-size: 10px;
    color: var(--faint);
  }
  .rc-bot {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .rc-ico {
    width: 30px;
    height: 30px;
    border-radius: 7px;
    border: 1px solid var(--line-3);
    background: var(--inset);
    flex-shrink: 0;
  }
  .rc-kda {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-2);
  }
  .rc-kda .d {
    color: var(--ploss);
  }
  .rc-kda .rat {
    color: var(--text-3);
    font-weight: 500;
    margin-left: 3px;
  }
</style>
