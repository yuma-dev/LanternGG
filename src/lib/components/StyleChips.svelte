<script lang="ts">
  import { app } from "../state.svelte";
  import type { Build } from "../types";

  let { build }: { build: Build } = $props();

  // The recommended card sits first; remaining styles render as chips.
  const rest = $derived(build.availableStyles.filter((s) => s.param !== "recommended"));
  const isRecommended = $derived(app.style === "recommended");
</script>

<div class="row">
  <button class="rec" class:active={isRecommended} onclick={() => app.setStyle("recommended")}>
    {#if build.champion.icon}<img src={build.champion.icon} alt="" />{/if}
    <div class="txt">
      <div class="t">Recommended</div>
      {#if build.games}<div class="mono g">{build.games} games</div>{/if}
    </div>
    {#if build.winRate}<span class="wr">{build.winRate}%</span>{/if}
  </button>
  {#each rest as s (s.param)}
    <button class="chip" class:active={app.style === s.param} onclick={() => app.setStyle(s.param)}>{s.label}</button>
  {/each}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    overflow-x: auto;
    padding-bottom: 4px;
  }
  .rec {
    display: flex;
    align-items: center;
    gap: 11px;
    background: var(--green-dim);
    border: 1px solid var(--line-2);
    border-radius: 10px;
    padding: 9px 14px;
    flex-shrink: 0;
    transition:
      border-color 0.12s,
      box-shadow 0.12s;
  }
  .rec:hover {
    border-color: var(--line-hover);
  }
  .rec.active {
    border-color: var(--green-line);
    box-shadow:
      inset 0 0 0 1px rgba(31, 209, 135, 0.1),
      0 0 18px -8px var(--green-glow);
  }
  .rec img {
    width: 30px;
    height: 30px;
    border-radius: 7px;
    border: 1px solid #2a3340;
  }
  .rec .t {
    font-size: 13px;
    font-weight: 700;
  }
  .rec .g {
    font-size: 10.5px;
    color: var(--muted);
  }
  .rec .wr {
    font-size: 12px;
    font-weight: 700;
    color: var(--green);
    margin-left: 6px;
  }
  .chip {
    flex-shrink: 0;
    padding: 9px 14px;
    border-radius: 9px;
    background: var(--card);
    border: 1px solid var(--line-2);
    font-size: 12.5px;
    color: var(--text-3);
    transition:
      border-color 0.12s,
      color 0.12s;
  }
  .chip:hover {
    color: var(--text-2);
    border-color: var(--line-hover);
  }
  .chip.active {
    border-color: var(--green-line);
    color: var(--green);
    background: var(--green-dim);
    box-shadow: inset 0 0 0 1px rgba(31, 209, 135, 0.1);
  }
</style>
