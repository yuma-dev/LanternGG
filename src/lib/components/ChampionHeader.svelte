<script lang="ts">
  import { onMount } from "svelte";
  import type { Build } from "../types";
  import { modeSubtitle, tierColor } from "../ui";
  import { championInternal } from "../config";
  import { lol } from "../lol.svelte";
  import { mh } from "../mh.svelte";
  import { app } from "../state.svelte";
  import { setChampionOverride } from "../tauri";

  let { build }: { build: Build } = $props();

  onMount(() => {
    mh.start();
  });

  // Manual in-game champion pin - deliberately unconditional: detection (and even the phase/
  // connection signals that would gate this) can fail, which is exactly when it's needed. Any
  // champion page can pin its champion as the one being played; the overlay follows it.
  const pinned = $derived(
    !!app.client.championOverride && app.client.championOverride === build.champion.slug,
  );
  let pinBusy = $state(false);
  async function togglePin() {
    if (pinBusy) return;
    pinBusy = true;
    try {
      await setChampionOverride(pinned ? null : build.champion.slug);
    } catch (e) {
      console.error("[pin] champion override failed", e);
    } finally {
      pinBusy = false;
    }
  }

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

<div class="header" style:--tier-c={tierColor(build.tier)}>
  {#if build.champion.icon}
    <!-- Ambient: the portrait blown up + blurred behind the header. One static filtered layer
         (rasterized once), fades out to the right so the page stays readable. -->
    <div class="ambient" aria-hidden="true">
      <img src={build.champion.icon} alt="" />
    </div>
  {/if}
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
      <button
        class="pin"
        class:on={pinned}
        disabled={pinBusy}
        title={pinned
          ? "Stop treating this champion as the one you're playing"
          : "Use this champion for the in-game overlay (when detection is wrong or blocked)"}
        onclick={togglePin}
      >
        {#if pinned}📌 Playing this <span class="x">✕</span>{:else}Set as in-game champion{/if}
      </button>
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
    position: relative;
    animation: fadein 0.22s var(--ease);
  }
  .ambient {
    position: absolute;
    left: -140px;
    top: -110px;
    width: 560px;
    height: 300px;
    overflow: hidden;
    pointer-events: none;
    z-index: 0;
    /* Elliptical fade on every side: no visible edge no matter what clips it. */
    -webkit-mask-image: radial-gradient(ellipse 50% 50% at 50% 50%, #000 0%, rgba(0, 0, 0, 0.5) 45%, transparent 72%);
    mask-image: radial-gradient(ellipse 50% 50% at 50% 50%, #000 0%, rgba(0, 0, 0, 0.5) 45%, transparent 72%);
  }
  .ambient img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(50px) saturate(1.8);
    opacity: 0.4;
  }
  .portrait,
  .meta {
    position: relative;
    z-index: 1;
  }
  .portrait img {
    width: 62px;
    height: 62px;
    border-radius: 11px;
    border: 1px solid #2a3340;
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--tier-c) 30%, transparent),
      0 0 22px -4px color-mix(in srgb, var(--tier-c) 45%, transparent),
      0 10px 24px -12px rgba(0, 0, 0, 0.9);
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
    box-shadow: 0 4px 10px -4px rgba(0, 0, 0, 0.9);
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 9px;
  }
  .name {
    font-size: 27px;
    font-weight: 800;
    letter-spacing: -0.025em;
    text-shadow: 0 2px 18px rgba(0, 0, 0, 0.6);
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
  .pin {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-3);
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 999px;
    padding: 3px 11px;
    white-space: nowrap;
    transition:
      color 0.12s,
      border-color 0.12s;
  }
  .pin:hover:not(:disabled) {
    color: var(--text);
    border-color: var(--line-3);
  }
  .pin:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .pin.on {
    color: var(--gold);
    border-color: rgba(230, 180, 80, 0.45);
    background: rgba(230, 180, 80, 0.08);
  }
  .pin.on .x {
    color: var(--muted);
    margin-left: 3px;
  }
  .pin.on:hover:not(:disabled) .x {
    color: var(--text);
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
    transition:
      transform 0.14s var(--ease),
      border-color 0.14s;
  }
  .ab:hover img {
    transform: translateY(-2px) scale(1.06);
    border-color: var(--line-hover);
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
