<script lang="ts">
  import type { Build } from "../types";
  import ChampionHeader from "./ChampionHeader.svelte";
  import FilterBar from "./FilterBar.svelte";
  import StatsStrip from "./StatsStrip.svelte";
  import StyleChips from "./StyleChips.svelte";
  import RuneGrid from "./RuneGrid.svelte";
  import SkillOrder from "./SkillOrder.svelte";
  import SummonerSpells from "./SummonerSpells.svelte";
  import ItemSections from "./ItemSections.svelte";
  import ChampionAugments from "./ChampionAugments.svelte";

  let { build }: { build: Build } = $props();
</script>

<div class="page">
  <ChampionHeader {build} />
  <FilterBar {build} />
  <StatsStrip {build} />
  <StyleChips {build} />

  <div class="grid">
    <div class="left">
      <div class="card runes">
        <div class="runes-head">
          <span class="rt">Runes</span>
          {#if build.patch}<span class="mono rs">Patch {build.patch}</span>{/if}
        </div>
        {#if build.runes}
          <RuneGrid runes={build.runes} />
        {:else}
          <div class="empty mono">No rune page for this mode.</div>
        {/if}
      </div>
      <div class="card">
        <SkillOrder {build} />
      </div>
    </div>

    <div class="right">
      <SummonerSpells {build} />
      <ItemSections {build} />
      {#if build.mode === "mayhem" && build.championAugments.length}
        <ChampionAugments augments={build.championAugments} />
      {/if}
    </div>
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .grid {
    display: grid;
    grid-template-columns: 396px 1fr;
    gap: 16px;
  }
  .left {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .right {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .card {
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px;
  }
  .runes {
    padding: 16px 14px;
  }
  .runes-head {
    text-align: center;
    margin-bottom: 14px;
  }
  .rt {
    font-size: 14px;
    font-weight: 700;
  }
  .rs {
    display: block;
    font-size: 10.5px;
    color: var(--faint);
    margin-top: 4px;
  }
  .empty {
    text-align: center;
    color: var(--faint);
    font-size: 12px;
    padding: 24px 0;
  }
</style>
