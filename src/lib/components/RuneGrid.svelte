<script lang="ts">
  import { lol, SHARD_ROWS } from "../lol.svelte";
  import type { RunePage } from "../types";

  let { runes }: { runes: RunePage } = $props();

  const sel = $derived(new Set(runes.selectedPerkIds.slice(0, 6))); // keystone + 3 primary + 2 secondary
  const primary = $derived(lol.styles.get(runes.primaryStyleId));
  const secondary = $derived(lol.styles.get(runes.subStyleId));
  const shardSel = $derived(runes.selectedPerkIds.slice(6, 9)); // [offense, flex, defense]

  const PC = "#e8584d"; // primary ring
  const SC = "#5b9dff"; // secondary ring
  const GOLD = "#c8a258"; // shard ring
</script>

{#snippet node(icon: string | null, lit: boolean, size: number, ring: string)}
  <div
    class="node"
    class:lit
    style:width="{size}px"
    style:height="{size}px"
    style:box-shadow={lit ? `0 0 0 2px ${ring}` : "inset 0 0 0 1px #1b212a"}
    style:background={lit ? ring + "14" : "#0b0e13"}
  >
    {#if icon}
      <img src={icon} alt="" style:width="{size - 9}px" style:height="{size - 9}px" class:dim={!lit} />
    {/if}
  </div>
{/snippet}

{#snippet keystone(icon: string | null, lit: boolean)}
  {@const d = lit ? 54 : 34}
  <div
    class="node ks"
    class:lit
    style:width="{d}px"
    style:height="{d}px"
    style:box-shadow={lit ? `0 0 0 2px ${PC}, 0 0 18px ${PC}55` : "inset 0 0 0 1px #1b212a"}
    style:background={lit ? PC + "18" : "#0b0e13"}
  >
    {#if icon}
      <img src={icon} alt="" style:width="{lit ? 46 : 25}px" style:height="{lit ? 46 : 25}px" class:dim={!lit} />
    {/if}
  </div>
{/snippet}

<div class="grid">
  <div class="col">
    <div class="tree-label" style:color="#c76a63">{lol.styleName(runes.primaryStyleId) || "Primary"}</div>
    {#if primary}
      <div class="ks-row">
        {#each primary.slots[0].runes as r}
          {@render keystone(lol.perkIcon(r.id), r.id === runes.selectedPerkIds[0])}
        {/each}
      </div>
      {#each primary.slots.slice(1) as slot}
        <div class="rune-row">
          {#each slot.runes as r}
            {@render node(lol.perkIcon(r.id), sel.has(r.id), 40, PC)}
          {/each}
        </div>
      {/each}
    {/if}
  </div>

  <div class="divider"></div>

  <div class="col">
    <div class="tree-label" style:color="#7c9fd6">{lol.styleName(runes.subStyleId) || "Secondary"}</div>
    {#if secondary}
      {#each secondary.slots.slice(1) as slot}
        <div class="rune-row">
          {#each slot.runes as r}
            {@render node(lol.perkIcon(r.id), sel.has(r.id), 40, SC)}
          {/each}
        </div>
      {/each}
    {/if}
    <div class="hr"></div>
    {#each SHARD_ROWS as row, i}
      <div class="rune-row">
        {#each row as s}
          {@render node(s.icon, s.id === shardSel[i], 28, GOLD)}
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .grid {
    display: flex;
    gap: 20px;
    align-items: stretch;
  }
  .col {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 12px;
    align-items: center;
  }
  .divider {
    width: 1px;
    background: #171d25;
  }
  .tree-label {
    font-family: var(--mono);
    font-size: 10px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    text-align: center;
    margin-bottom: 2px;
  }
  .ks-row {
    display: flex;
    gap: 12px;
    justify-content: center;
    align-items: center;
    margin-bottom: 2px;
  }
  .rune-row {
    display: flex;
    gap: 13px;
    justify-content: center;
  }
  .node {
    border-radius: 50%;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .node img {
    border-radius: 50%;
  }
  .node img.dim {
    filter: grayscale(1) brightness(0.5);
    opacity: 0.45;
  }
  .hr {
    height: 1px;
    width: 150px;
    background: var(--line-2);
    margin: 6px 0 2px;
  }
</style>
