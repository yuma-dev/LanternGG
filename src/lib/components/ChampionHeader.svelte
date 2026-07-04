<script lang="ts">
  import { onMount } from "svelte";
  import type { Build } from "../types";
  import { modeSubtitle, tierColor } from "../ui";
  import { championInternal } from "../config";
  import { lol } from "../lol.svelte";
  import { mh } from "../mh.svelte";

  let { build }: { build: Build } = $props();

  onMount(() => {
    mh.start();
  });

  // Personal record for the viewed champion, matching the current mode (arena filter for arena,
  // else all queues). Hidden when there are no games.
  const myStat = $derived.by(() => {
    const id = build.champion.id;
    if (!id) return undefined;
    const queue = build.mode === "arena" ? -1700 : null;
    return mh.champStatForQueue(id, queue);
  });
  const myWr = $derived(myStat && myStat.games ? Math.round((myStat.wins / myStat.games) * 100) : null);

  const internal = $derived(championInternal(build.champion.icon));
  $effect(() => {
    if (internal) lol.ensureAbilities(internal);
  });
  const icons = $derived(lol.abilities[internal]);

  const abilities = $derived([
    { key: "P", k: "passive" as const },
    { key: "Q", k: "Q" as const },
    { key: "W", k: "W" as const },
    { key: "E", k: "E" as const },
    { key: "R", k: "R" as const },
  ]);
</script>

<div class="header">
  <div class="portrait">
    {#if build.champion.icon}
      <img src={build.champion.icon} alt={build.champion.name} />
    {/if}
    {#if build.tier}
      <span class="tier" style:color={tierColor(build.tier)} style:border-color={tierColor(build.tier) + "55"}
        >{build.tier}</span
      >
    {/if}
  </div>
  <div class="meta">
    <div class="title">
      <span class="name">{build.champion.name}</span>
      <span class="sub">{modeSubtitle(build.mode)}</span>
      {#if myStat && myWr != null}
        <span class="mystat tabnum"
          >You: {myStat.games} games · <span style:color={myWr >= 50 ? "var(--pwin)" : "var(--ploss)"}>{myWr}% WR</span></span
        >
      {/if}
    </div>
    <div class="abilities">
      {#each abilities as ab}
        <div class="ab">
          {#if icons?.[ab.k]}
            <img src={icons[ab.k]} alt={ab.key} />
          {:else}
            <span class="ph">{ab.key}</span>
          {/if}
          <span class="key">{ab.key}</span>
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .header {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .portrait {
    position: relative;
  }
  .portrait img {
    width: 62px;
    height: 62px;
    border-radius: 11px;
    border: 1px solid #2a3340;
  }
  .tier {
    position: absolute;
    bottom: -7px;
    left: 50%;
    transform: translateX(-50%);
    background: var(--titlebar);
    border: 1px solid;
    font-size: 11px;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 5px;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 9px;
  }
  .name {
    font-size: 26px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }
  .sub {
    font-size: 14px;
    color: var(--text-3);
    font-weight: 500;
  }
  .mystat {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-3);
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 999px;
    padding: 3px 10px;
  }
  .abilities {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-top: 9px;
  }
  .ab {
    position: relative;
    width: 34px;
    height: 34px;
  }
  .ab img,
  .ab .ph {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    border: 1px solid #283039;
    background: #06090d;
  }
  .ab .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    font-weight: 700;
    color: var(--muted, #8a93a0);
  }
  .ab .key {
    position: absolute;
    bottom: -5px;
    right: -5px;
    width: 15px;
    height: 15px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: #11151c;
    border: 1px solid #2c343e;
    border-radius: 5px;
    font-size: 9px;
    font-weight: 800;
    color: #cfd6e0;
  }
</style>
