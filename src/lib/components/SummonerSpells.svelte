<script lang="ts">
  import { lol } from "../lol.svelte";
  import type { Build } from "../types";

  let { build }: { build: Build } = $props();
  const spells = $derived(build.summonerSpells.map((s) => lol.spellView(s)));
</script>

<div class="card">
  <div class="title">Summoner Spells</div>
  {#if spells.length}
    <div class="row">
      <div class="icons">
        {#each spells as sp}
          <img src={sp.icon} alt={sp.name} title={sp.name} />
        {/each}
      </div>
      <div class="name">{spells.map((s) => s.name).join(" + ")}</div>
    </div>
  {:else}
    <div class="empty mono">No spell data</div>
  {/if}
</div>

<style>
  .card {
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px;
  }
  .title {
    font-size: 14px;
    font-weight: 700;
    margin-bottom: 13px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .icons {
    display: flex;
    gap: 8px;
  }
  .icons img {
    width: 42px;
    height: 42px;
    border-radius: 9px;
    border: 1px solid #232b34;
  }
  .name {
    font-size: 13px;
    font-weight: 600;
  }
  .empty {
    font-size: 12px;
    color: var(--faint);
  }
</style>
