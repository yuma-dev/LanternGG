<script lang="ts">
  import { onMount } from "svelte";
  import { RARITY_ACCENT, tierColor } from "../ui";
  import { augmentIcon } from "../config";
  import { mh } from "../mh.svelte";

  import type { ChampAugment } from "../types";

  let {
    augments,
    title = "Champion Augments",
  }: { augments: ChampAugment[]; title?: string } = $props();

  onMount(() => {
    mh.start();
  });

  const RARITIES = ["prismatic", "gold", "silver"] as const;
  let rarity = $state<string>("prismatic");

  const TIER_RANK: Record<string, number> = { "S+": 0, S: 1, A: 2, B: 3, C: 4, D: 5 };

  const pool = $derived(
    augments
      .filter((a) => a.rarity === rarity)
      .sort((a, b) => (TIER_RANK[a.tier ?? "D"] ?? 9) - (TIER_RANK[b.tier ?? "D"] ?? 9)),
  );

  function prettify(slug: string): string {
    return slug.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/^\w/, (c) => c.toUpperCase());
  }
  // Prefer the scraped display name - mayhem slugs ("aram_*") have no dictionary lookup,
  // so the entry's own name is the only human-readable label.
  const labelOf = (a: ChampAugment) => a.name || prettify(a.slug);
  const icon = augmentIcon;
</script>

<div class="card">
  <div class="head">
    <span class="title">{title}</span>
    <div class="tabs">
      {#each RARITIES as r}
        {@const c = RARITY_ACCENT[r]}
        <button
          class="tab"
          class:active={rarity === r}
          style:color={rarity === r ? c : "var(--muted)"}
          style:background={rarity === r ? c + "1f" : "transparent"}
          style:box-shadow={rarity === r ? `inset 0 0 0 1px ${c}55` : "none"}
          onclick={() => (rarity = r)}>{r[0].toUpperCase() + r.slice(1)}</button
        >
      {/each}
    </div>
  </div>
  <div class="grid">
    {#each pool as a (a.id)}
      <div class="aug">
        <img src={icon(a.slug)} alt={labelOf(a)} title={labelOf(a)} />
        <span class="nm">{labelOf(a)}</span>
        {#if mh.augStat(a.id)}
          {@const s = mh.augStat(a.id)}
          {#if s}
            <span class="you tabnum">you: {s.games}g · avg {(s.placementSum / s.games).toFixed(1)}</span>
          {/if}
        {/if}
        {#if a.tier}
          <span class="tier" style:color={tierColor(a.tier)} style:background={tierColor(a.tier) + "1e"}
            >{a.tier}</span
          >
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 14px;
  }
  .title {
    font-size: 14px;
    font-weight: 700;
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .title::before {
    content: "";
    width: 3px;
    height: 14px;
    border-radius: 2px;
    background: var(--green);
    box-shadow: 0 0 8px var(--green-glow);
    flex: none;
  }
  .tabs {
    display: flex;
    gap: 4px;
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 9px;
    padding: 4px;
  }
  .tab {
    padding: 6px 13px;
    border-radius: 6px;
    font-size: 12.5px;
    font-weight: 600;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 9px;
    max-height: 320px;
    overflow-y: auto;
  }
  .aug {
    display: flex;
    align-items: center;
    gap: 9px;
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 10px;
    padding: 8px 10px;
  }
  .aug img {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    background: #161d27;
    flex-shrink: 0;
  }
  .nm {
    flex: 1;
    font-size: 12px;
    font-weight: 500;
    line-height: 1.15;
    min-width: 0;
  }
  .you {
    font-size: 10px;
    color: var(--text-3);
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 5px;
    padding: 1px 6px;
    white-space: nowrap;
  }
  .tier {
    font-size: 11px;
    font-weight: 800;
    border-radius: 5px;
    padding: 1px 7px;
  }
</style>
