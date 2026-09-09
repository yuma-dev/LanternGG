<script lang="ts">
  import { mh } from "../../mh.svelte";
  import type { MhAugmentStat } from "../../types";

  type SortKey = "games" | "top4" | "top1" | "avg";
  let sortKey = $state<SortKey>("games");
  let sortDir = $state<1 | -1>(-1); // -1 = desc
  let minGames = $state(true); // "3+ games" filter

  const RCOLOR = ["var(--text-2)", "var(--gold)", "var(--prismatic)"];

  function metric(a: MhAugmentStat, k: SortKey): number {
    switch (k) {
      case "games":
        return a.games;
      case "top4":
        return a.games ? a.wins / a.games : 0;
      case "top1":
        return a.games ? a.top1 / a.games : 0;
      case "avg":
        return a.games ? a.placementSum / a.games : 99;
    }
  }

  const rows = $derived.by(() => {
    let list = mh.augmentStats.filter((a) => a.games > 0);
    if (minGames) list = list.filter((a) => a.games >= 3);
    return [...list].sort((x, y) => (metric(x, sortKey) - metric(y, sortKey)) * sortDir);
  });

  function sortBy(k: SortKey) {
    if (sortKey === k) sortDir = sortDir === -1 ? 1 : -1;
    else {
      sortKey = k;
      sortDir = k === "avg" ? 1 : -1; // avg-place: lower is better, default ascending
    }
  }
</script>

<div class="card">
  {#if rows.length === 0}
    <div class="empty">
      {minGames && mh.augmentStats.some((a) => a.games > 0)
        ? "No augments with 3+ games yet."
        : "No Arena games yet. Play some Arena and your augment stats will appear here."}
    </div>
  {:else}
    <div class="tbl">
      <div class="thead">
        <span class="c-aug">Augment</span>
        <button class="c-num" class:on={sortKey === "games"} onclick={() => sortBy("games")}>Games</button>
        <button class="c-num" class:on={sortKey === "top4"} onclick={() => sortBy("top4")}>Top 4</button>
        <button class="c-num" class:on={sortKey === "top1"} onclick={() => sortBy("top1")}>Top 1</button>
        <button class="c-num" class:on={sortKey === "avg"} onclick={() => sortBy("avg")}>Avg Place</button>
      </div>
      {#each rows as a (a.augmentId)}
        {@const info = mh.augment(a.augmentId)}
        {@const top4 = a.games ? Math.round((a.wins / a.games) * 100) : 0}
        {@const top1 = a.games ? Math.round((a.top1 / a.games) * 100) : 0}
        {@const avg = a.games ? a.placementSum / a.games : 0}
        <div class="trow">
          <span class="c-aug">
            {#if info.icon}
              <img class="ai r{info.rarity}" src={info.icon} alt="" />
            {:else}
              <span class="ai r{info.rarity} ph"></span>
            {/if}
            <span class="anm" style:color={RCOLOR[info.rarity] ?? "var(--text-2)"}>{info.name}</span>
          </span>
          <span class="c-num tabnum">{a.games}</span>
          <span class="c-num bar-cell">
            <span class="pn tabnum">{top4}%</span>
            <span class="bar"><span class="fill" style:width={top4 + "%"}></span></span>
          </span>
          <span class="c-num tabnum" style:color={top1 > 25 ? "var(--gold)" : "var(--text-2)"}>{top1}%</span>
          <span
            class="c-num tabnum"
            style:color={avg <= 3.5 ? "var(--pwin)" : avg >= 5.5 ? "var(--ploss)" : "var(--text)"}
            >{avg.toFixed(1)}</span
          >
        </div>
      {/each}
    </div>
  {/if}
</div>

<div class="footer">
  <button class="minchip" class:on={minGames} onclick={() => (minGames = !minGames)}>3+ games</button>
</div>

<style>
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
  }
  .empty {
    padding: 40px 20px;
    text-align: center;
    color: var(--faint);
    font-size: 13px;
  }
  .tbl {
    display: flex;
    flex-direction: column;
  }
  .thead,
  .trow {
    display: grid;
    grid-template-columns: 1fr 70px 130px 70px 90px;
    align-items: center;
    gap: 8px;
    padding: 0 14px;
  }
  .thead {
    position: sticky;
    top: 0;
    height: 34px;
    background: var(--card-2);
    border-bottom: 1px solid var(--line);
    z-index: 1;
  }
  .thead span,
  .thead button {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--faint);
    text-align: right;
  }
  .thead .c-aug {
    text-align: left;
  }
  .thead button {
    background: none;
    padding: 0;
  }
  .thead button:hover {
    color: var(--text-3);
  }
  .thead button.on {
    color: var(--text-2);
  }
  .trow {
    height: 44px;
    border-bottom: 1px solid var(--line);
  }
  .trow:last-child {
    border-bottom: none;
  }
  .c-aug {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }
  .ai {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 1px solid var(--line-3);
    background: var(--inset);
    flex-shrink: 0;
  }
  .ai.r1 {
    border-color: var(--gold);
  }
  .ai.r2 {
    border-color: var(--prismatic);
  }
  .anm {
    font-size: 12.5px;
    font-weight: 500;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .c-num {
    text-align: right;
    font-size: 12.5px;
    color: var(--text-2);
  }
  .bar-cell {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }
  .pn {
    font-size: 12.5px;
  }
  .bar {
    width: 56px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--pwin);
    border-radius: 2px;
  }
  .footer {
    display: flex;
    justify-content: flex-end;
    margin-top: 10px;
  }
  .minchip {
    padding: 6px 12px;
    border-radius: 999px;
    border: 1px solid var(--line-2);
    background: var(--card);
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }
  .minchip.on {
    color: var(--text);
    background: var(--card-2);
    border-color: var(--line-3);
  }
</style>
