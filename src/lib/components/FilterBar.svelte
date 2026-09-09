<script lang="ts">
  import { app } from "../state.svelte";
  import type { Build } from "../types";
  import { LANES, RANKS } from "../ui";
  import Dropdown from "./Dropdown.svelte";

  let { build }: { build: Build } = $props();
</script>

<div class="bar">
  {#if build.mode === "sr"}
    <div class="lanes">
      {#each LANES as l}
        <button
          class="lane"
          class:active={app.lane === l.id}
          title={l.label}
          aria-label={l.label}
          onclick={() => app.setLane(l.id)}
        >
          <img src="/roles/{l.id}.png" alt={l.label} />
        </button>
      {/each}
    </div>
  {:else if build.mode === "aram"}
    <div class="aram">
      <span class="mono tag">ARAM BALANCE</span>
      <span class="dim">Champion-specific modifiers apply</span>
    </div>
  {/if}
  <Dropdown value={app.rank} options={RANKS} onSelect={(id) => app.setRank(id)} />
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .lanes {
    display: flex;
    gap: 3px;
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 9px;
    padding: 4px;
    font-size: 12px;
  }
  .lane {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px 10px;
    border-radius: 6px;
    transition: background 0.1s;
  }
  .lane img {
    width: 20px;
    height: 20px;
    opacity: 0.5;
    filter: grayscale(1);
    transition:
      opacity 0.1s,
      filter 0.1s;
  }
  .lane:hover img {
    opacity: 0.8;
  }
  .lane.active {
    background: var(--green-dim);
    box-shadow: inset 0 0 0 1px rgba(31, 209, 135, 0.25);
  }
  .lane.active img {
    opacity: 1;
    filter: none;
  }
  .aram {
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 9px;
    padding: 9px 14px;
    font-size: 12.5px;
  }
  .tag {
    font-size: 11px;
    letter-spacing: 0.06em;
    color: var(--faint);
  }
  .dim {
    color: var(--text-3);
  }
</style>
