<script lang="ts">
  import type { Build } from "../types";
  import { ABILITY_COLOR, levelingFromPriority } from "../ui";
  import { championInternal } from "../config";
  import { lol } from "../lol.svelte";

  let { build }: { build: Build } = $props();

  const internal = $derived(championInternal(build.champion.icon));
  $effect(() => {
    if (internal) lol.ensureAbilities(internal);
  });
  const icons = $derived(lol.abilities[internal]);

  const order = $derived((build.skillPriority?.match(/[QWE]/g) ?? ["Q", "E", "W"]).slice(0, 3));
  // The dataset's real 18-level sequence when it validated; else the conventional pattern
  // derived from the priority (older datasets don't carry skillOrder).
  const scraped = $derived(
    build.skillOrder && /^[QWER]{18}$/.test(build.skillOrder) ? build.skillOrder.split("") : null,
  );
  const perLevel = $derived(scraped ?? levelingFromPriority(build.skillPriority));
  const rows = ["Q", "W", "E", "R"] as const;
</script>

<div class="skill">
  <div class="head">
    <span class="title">Skill Order{#if !scraped}<span class="mono approx" title="Conventional leveling derived from the max priority - the dataset has no scraped sequence for this build">typical pattern</span>{/if}</span>
    <div class="prio">
      {#each order as s, i}
        {#if i > 0}<span class="arrow">›</span>{/if}
        <span class="pill" style:color={ABILITY_COLOR[s]} style:background={ABILITY_COLOR[s] + "1e"}>{s}</span>
      {/each}
    </div>
  </div>

  <div class="grid">
    <div class="hrow">
      <div class="lead"></div>
      {#each perLevel as _, i}
        <div class="lvl mono">{i + 1}</div>
      {/each}
    </div>
    {#each rows as ab}
      <div class="arow">
        {#if icons?.[ab]}
          <img class="lead" src={icons[ab]} alt={ab} />
        {:else}
          <div class="lead ph" style:color={ABILITY_COLOR[ab]}>{ab}</div>
        {/if}
        {#each perLevel as p, i}
          {@const on = p === ab}
          <div
            class="cell"
            class:on
            style:background={on ? ABILITY_COLOR[ab] + "1e" : "#0b0e13"}
            style:color={on ? ABILITY_COLOR[ab] : "transparent"}
            style:border-color={on ? ABILITY_COLOR[ab] + "66" : "#161c24"}
          >
            {on ? ab : "·"}
          </div>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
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
  .approx {
    font-size: 9.5px;
    color: var(--faint);
    margin-left: 8px;
    border: 1px solid var(--line-2);
    border-radius: 5px;
    padding: 1px 6px;
    vertical-align: 2px;
  }
  .prio {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .arrow {
    color: var(--dim);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    font-weight: 800;
    font-size: 13px;
  }
  .grid {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .hrow,
  .arow {
    display: grid;
    grid-template-columns: 28px repeat(18, 1fr);
    gap: 3px;
    align-items: center;
  }
  .lvl {
    text-align: center;
    font-size: 9px;
    color: #525a66;
  }
  .arow .lead {
    width: 23px;
    height: 23px;
    border-radius: 6px;
    border: 1px solid #232b34;
  }
  .arow .lead.ph {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    font-weight: 800;
    background: #0b0e13;
  }
  .cell {
    height: 21px;
    border-radius: 4px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 800;
    font-size: 11px;
    border: 1px solid;
  }
</style>
