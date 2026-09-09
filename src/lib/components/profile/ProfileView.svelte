<script lang="ts">
  import { onMount } from "svelte";
  import { mh, type QueueFilter } from "../../mh.svelte";
  import SummaryHeader from "./SummaryHeader.svelte";
  import MatchCard from "./MatchCard.svelte";
  import RecentlyPlayedWith from "./RecentlyPlayedWith.svelte";
  import TopChampions from "./TopChampions.svelte";
  import AugmentStats from "./AugmentStats.svelte";

  type Tab = "matches" | "augments";
  let tab = $state<Tab>("matches");

  const FILTERS: { label: string; q: QueueFilter }[] = [
    { label: "All", q: null },
    { label: "Arena", q: -1700 },
    { label: "Ranked", q: 420 },
    { label: "Flex", q: 440 },
    { label: "ARAM", q: 450 },
  ];

  onMount(() => {
    mh.start();
  });

  let sentinel: HTMLDivElement | null = $state(null);
  $effect(() => {
    const el = sentinel;
    if (!el) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) void mh.loadMore();
      },
      { rootMargin: "400px" },
    );
    io.observe(el);
    return () => io.disconnect();
  });

  const disconnected = $derived(mh.status ? !mh.status.connected : false);
</script>

<div class="wrap">
  <SummaryHeader />

  <div class="body">
    <div class="main">
      <div class="tabs">
        <button class="tab" class:on={tab === "matches"} onclick={() => (tab = "matches")}>Matches</button>
        <button class="tab" class:on={tab === "augments"} onclick={() => (tab = "augments")}>Augments</button>
      </div>

      {#if tab === "matches"}
        <div class="filters">
          {#each FILTERS as f (f.label)}
            <button class="chip" class:on={mh.queue === f.q} onclick={() => mh.setQueue(f.q)}>{f.label}</button>
          {/each}
        </div>

        {#if mh.matches.length === 0 && !mh.loadingPage}
          <div class="empty">
            {#if disconnected}
              Not connected to the League client. Start League and your history will sync automatically.
            {:else}
              Start League and play a game, your history will appear here.
            {/if}
          </div>
        {:else}
          <div class="list">
            {#each mh.matches as m (m.gameId)}
              <MatchCard match={m} />
            {/each}
            {#if mh.loadingPage}
              {#each [0, 1, 2] as i (i)}
                <div class="shimmer skel"></div>
              {/each}
            {/if}
            {#if !mh.reachedEnd}
              <div bind:this={sentinel} class="sentinel"></div>
            {/if}
          </div>
        {/if}
      {:else}
        <AugmentStats />
      {/if}
    </div>

    <aside class="side">
      <RecentlyPlayedWith />
      <TopChampions />
    </aside>
  </div>
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    animation: fadein 0.25s ease;
  }
  .body {
    display: grid;
    grid-template-columns: 1fr 300px;
    gap: 18px;
    align-items: start;
  }
  @media (max-width: 900px) {
    .body {
      grid-template-columns: 1fr;
    }
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .tabs {
    display: flex;
    gap: 6px;
  }
  .tab {
    padding: 7px 15px;
    border-radius: 999px;
    border: 1px solid var(--line-2);
    background: var(--card);
    color: var(--muted);
    font-size: 12.5px;
    font-weight: 600;
    transition:
      color 0.12s,
      border-color 0.12s;
  }
  .tab:hover {
    color: var(--text-2);
  }
  .tab.on {
    color: var(--green);
    background: var(--green-dim);
    border-color: var(--green-line);
    box-shadow: inset 0 0 0 1px rgba(31, 209, 135, 0.1);
  }
  .filters {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .chip {
    padding: 6px 13px;
    border-radius: 999px;
    border: 1px solid var(--line-2);
    background: var(--card);
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
    transition:
      color 0.12s,
      border-color 0.12s;
  }
  .chip:hover {
    color: var(--text-2);
  }
  .chip.on {
    color: var(--text);
    background: var(--card-2);
    border-color: var(--line-hover);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .skel {
    height: 72px;
  }
  .sentinel {
    height: 1px;
  }
  .empty {
    padding: 48px 24px;
    text-align: center;
    color: var(--faint);
    font-size: 13px;
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-radius: 10px;
    line-height: 1.5;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
</style>
