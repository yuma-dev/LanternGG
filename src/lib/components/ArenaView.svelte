<script lang="ts">
  import { lol } from "../lol.svelte";
  import { getAugments } from "../tauri";
  import type { Augment, Build } from "../types";
  import ChampionHeader from "./ChampionHeader.svelte";
  import StatsStrip from "./StatsStrip.svelte";
  import StyleChips from "./StyleChips.svelte";
  import AugmentPicker from "./AugmentPicker.svelte";
  import ChampionAugments from "./ChampionAugments.svelte";
  import MatchupsSynergies from "./MatchupsSynergies.svelte";
  import SkillOrder from "./SkillOrder.svelte";
  import SummonerSpells from "./SummonerSpells.svelte";

  let { build }: { build: Build } = $props();

  let augments = $state<Augment[]>([]);
  let augLoaded = $state(false);
  $effect(() => {
    getAugments("arena")
      .then((a) => {
        augments = a as Augment[];
        augLoaded = true;
      })
      .catch(() => (augLoaded = true));
  });

  // Champion-specific augment tiers: full table when the dataset has it, else the strip.
  const champAugs = $derived(
    build.augmentTable?.length ? build.augmentTable : build.championAugments,
  );

  function block(title: string): number[] {
    return build.itemBlocks.find((b) => b.title === title)?.items ?? [];
  }
  const prismatics = $derived(block("Prismatic Items"));
  const rounds = $derived(
    build.itemBlocks
      .filter((b) => /^Round \d/.test(b.title))
      .map((b) => ({ title: b.title, items: b.items })),
  );
  const core = $derived(block("Core Items"));
  const boots = $derived(block("Boots"));
  const situational = $derived(block("Slot Options"));
</script>

<div class="page">
  <ChampionHeader {build} />
  <StatsStrip {build} />
  {#if build.availableStyles.length > 1}<StyleChips {build} />{/if}

  <div class="card pad0">
    {#if augLoaded}
      <AugmentPicker data={augments} />
    {:else}
      <div class="loading mono">Loading augments…</div>
    {/if}
  </div>

  {#if champAugs.length}
    <ChampionAugments augments={champAugs} title="Best Augments for {build.champion.name}" />
  {/if}

  {#if prismatics.length}
    <div class="card">
      <div class="thead">
        <span class="title prism">Best Prismatic Items</span>
        <span class="mono sub">{prismatics.length} shop prismatics for {build.champion.name}</span>
      </div>
      <div class="pgrid">
        {#each prismatics as id, i}
          <div class="prow">
            <span class="mono rank">{i + 1}</span>
            <img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} />
            <span class="pname">{lol.itemName(id)}</span>
          </div>
        {/each}
      </div>
    </div>
  {/if}

  {#if rounds.length}
    <div>
      <div class="thead mb">
        <span class="title">Item Choices by Round</span>
        <span class="mono sub">options offered each round</span>
      </div>
      <div class="rounds">
        {#each rounds as r}
          <div class="card">
            <div class="rtitle">{r.title.replace(" Options", "")}</div>
            <div class="ritems">
              {#each r.items as id, i}
                <div class="ritem" class:top={i === 0}>
                  <span class="mono ri">{i + 1}</span>
                  <img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} />
                  <span class="rname">{lol.itemName(id)}</span>
                </div>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}

  <div class="two">
    {#if core.length}
      <div class="card">
        <div class="title mb2">Core Items</div>
        <div class="icons">
          {#each core as id}<img class="it gold" src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} />{/each}
        </div>
      </div>
    {/if}
    {#if boots.length}
      <div class="card">
        <div class="title mb2">Boots</div>
        <div class="icons">
          {#each boots as id}<img class="it" src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} />{/each}
        </div>
      </div>
    {/if}
  </div>

  {#if situational.length}
    <div class="card">
      <div class="title mb2">Situational Items</div>
      <div class="icons">
        {#each situational as id}<img class="it" src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} />{/each}
      </div>
    </div>
  {/if}

  <div class="two skills">
    <div class="card"><SkillOrder {build} /></div>
    <SummonerSpells {build} />
  </div>

  <MatchupsSynergies {build} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 16px;
    animation: fadein 0.2s var(--ease);
  }
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px;
  }
  .pad0 {
    padding: 0;
    background: none;
    border: none;
  }
  .loading {
    padding: 30px;
    text-align: center;
    color: var(--faint);
  }
  .thead {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .thead.mb,
  .mb {
    margin-bottom: 12px;
  }
  .mb2 {
    margin-bottom: 14px;
  }
  .title {
    font-size: 15px;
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
  .title.prism::before {
    background: var(--prismatic);
    box-shadow: 0 0 8px rgba(185, 140, 255, 0.5);
  }
  .prism {
    color: var(--prismatic);
  }
  .sub {
    font-size: 11px;
    color: var(--faint);
  }
  .pgrid {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 9px;
    margin-top: 4px;
  }
  .prow {
    display: flex;
    align-items: center;
    gap: 11px;
    background: linear-gradient(180deg, rgba(185, 140, 255, 0.05), transparent 60%), var(--card-2);
    border: 1px solid #221b33;
    border-radius: 10px;
    padding: 8px 10px;
    transition: border-color 0.12s;
  }
  .prow:hover {
    border-color: #3a2f55;
  }
  .prow img {
    width: 34px;
    height: 34px;
    border-radius: 7px;
    background: #161d27;
  }
  .rank {
    font-size: 11px;
    color: #6b62a0;
    width: 16px;
    text-align: center;
    font-weight: 600;
  }
  .pname,
  .rname {
    flex: 1;
    font-size: 12px;
    font-weight: 500;
    line-height: 1.2;
    min-width: 0;
  }
  .rounds {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 16px;
  }
  .rtitle {
    font-size: 14px;
    font-weight: 700;
    margin-bottom: 13px;
  }
  .ritems {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ritem {
    display: flex;
    align-items: center;
    gap: 10px;
    background: var(--card-2);
    border: 1px solid var(--line);
    border-radius: 9px;
    padding: 7px 9px;
  }
  .ritem.top {
    background: linear-gradient(180deg, rgba(230, 180, 80, 0.08), transparent 70%), #13100a;
    border-color: #5a4a25;
    box-shadow: 0 0 14px -8px rgba(230, 180, 80, 0.5);
  }
  .ri {
    font-size: 11px;
    color: #525a66;
    width: 12px;
    text-align: center;
  }
  .ritem img {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    background: #06090d;
  }
  .ritem.top img {
    box-shadow: 0 0 0 1.5px var(--gold-2);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  .skills {
    grid-template-columns: 1fr 300px;
  }
  .icons {
    display: flex;
    gap: 9px;
    flex-wrap: wrap;
  }
  .it {
    width: 48px;
    height: 48px;
    border-radius: 9px;
    border: 1.5px solid #283039;
    background: #080b0f;
    transition:
      transform 0.14s var(--ease),
      border-color 0.14s;
  }
  .it:hover {
    transform: translateY(-2px) scale(1.05);
    border-color: var(--line-hover);
  }
  .it.gold {
    border-color: var(--gold-2);
  }
</style>
