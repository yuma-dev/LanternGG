<script lang="ts">
  import { getAugments } from "../tauri";
  import { lol } from "../lol.svelte";
  import type { Augment, Build } from "../types";
  import ChampionHeader from "./ChampionHeader.svelte";
  import FilterBar from "./FilterBar.svelte";
  import StatsStrip from "./StatsStrip.svelte";
  import StyleChips from "./StyleChips.svelte";
  import RuneGrid from "./RuneGrid.svelte";
  import SkillOrder from "./SkillOrder.svelte";
  import SummonerSpells from "./SummonerSpells.svelte";
  import ItemSections from "./ItemSections.svelte";
  import ChampionAugments from "./ChampionAugments.svelte";
  import MatchupsSynergies from "./MatchupsSynergies.svelte";
  import AugmentPicker from "./AugmentPicker.svelte";

  let { build }: { build: Build } = $props();

  // Keystone alternatives (first runeOptions entry IS the page rendered above). Older
  // datasets don't carry runeOptions - the strip simply doesn't render.
  const runeAlts = $derived((build.runeOptions ?? []).slice(1).filter((o) => o.keystoneId));

  // Champion-specific augments: the full tier table when the dataset has it, else the
  // 3-per-rarity strip.
  const champAugs = $derived(
    build.augmentTable?.length ? build.augmentTable : build.championAugments,
  );

  // Mayhem gets the same global augment finder as Arena, resolved against the mayhem
  // dataset (separate id/slug namespace).
  let mayhemAugs = $state<Augment[]>([]);
  let mayhemLoaded = $state(false);
  $effect(() => {
    if (build.mode !== "mayhem") return;
    getAugments("mayhem")
      .then((a) => {
        mayhemAugs = a as Augment[];
        mayhemLoaded = true;
      })
      .catch(() => (mayhemLoaded = true));
  });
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
          {#if runeAlts.length}
            <div class="ralts">
              <div class="mono ralt-h">Keystone alternatives</div>
              {#each runeAlts as o}
                <div class="ralt">
                  {#if lol.perkIcon(o.keystoneId)}
                    <img src={lol.perkIcon(o.keystoneId)} alt="" />
                  {/if}
                  <span class="rn">{lol.perks.get(o.keystoneId)?.name ?? o.keystone ?? "Keystone"}</span>
                  <span class="rsub">{lol.styleName(o.subStyleId)}</span>
                  {#if o.winRate != null}<span class="mono rw">{o.winRate}% WR</span>{/if}
                  {#if o.pickRate != null}<span class="mono rp">{o.pickRate}%</span>{/if}
                </div>
              {/each}
            </div>
          {/if}
        {:else}
          <div class="empty mono">No rune page for this mode.</div>
        {/if}
      </div>
      <div class="card">
        <SkillOrder {build} />
      </div>
      <MatchupsSynergies {build} />
    </div>

    <div class="right">
      <SummonerSpells {build} />
      <ItemSections {build} />
      {#if build.mode === "mayhem"}
        {#if mayhemLoaded && mayhemAugs.length}
          <AugmentPicker data={mayhemAugs} heading="Mayhem Augment Finder" />
        {/if}
        {#if champAugs.length}
          <ChampionAugments
            augments={champAugs}
            title="Best Augments for {build.champion.name}"
          />
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 16px;
    animation: fadein 0.2s var(--ease);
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
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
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
  .ralts {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .ralt-h {
    font-size: 10px;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--faint);
    margin-bottom: 2px;
  }
  .ralt {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .ralt img {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: #0b0e13;
    border: 1px solid #232b34;
  }
  .rn {
    font-size: 12px;
    font-weight: 600;
    min-width: 0;
  }
  .rsub {
    flex: 1;
    font-size: 10.5px;
    color: var(--faint);
  }
  .rw {
    font-size: 10.5px;
    color: var(--text-2);
  }
  .rp {
    font-size: 10.5px;
    color: var(--faint);
  }
</style>
