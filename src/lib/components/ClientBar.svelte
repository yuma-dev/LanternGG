<script lang="ts">
  import { app } from "../state.svelte";
  import { setChampionOverride } from "../tauri";

  const c = $derived(app.client);
  const applyStatus = $derived(app.applyStatus);
  const outOfSync = $derived(app.outOfSync);
  // Present whenever you're viewing a build while connected — so Re-apply is always at hand.
  const show = $derived(c.connected && !!app.build);

  // The build you're looking at (that's what Re-apply pushes).
  const champ = $derived(app.build?.champion ?? c.lockedChampion);
  const applied = $derived(c.autoApply.applied);

  // Manual in-game champion pin: while a game runs, the viewed champion can be pinned as the one
  // being played (overrides Live Client detection — for when it's blocked or wrong). The pin chip
  // shows on the pinned champion's page; the pin button whenever detection disagrees with the view.
  const pinned = $derived(!!c.championOverride && c.championOverride === app.build?.champion.slug);
  const canPin = $derived(
    c.phase === "InProgress" &&
      !!app.build &&
      !pinned &&
      c.ingameChampion?.slug !== app.build.champion.slug,
  );
  let pinBusy = $state(false);
  async function togglePin(set: boolean) {
    if (pinBusy || !app.build) return;
    pinBusy = true;
    try {
      await setChampionOverride(set ? app.build.champion.slug : null);
    } catch (e) {
      console.error("[pin] champion override failed", e);
    } finally {
      pinBusy = false;
    }
  }
  const styleLabel = $derived(
    app.build?.availableStyles.find((s) => s.param === app.style)?.label ?? "Recommended",
  );

  const statusText = $derived.by(() => {
    if (applyStatus.msg) return applyStatus.msg;
    if (c.autoApply.status === "scraping") return "Loading build…";
    if (outOfSync) return "Not applied in-game yet";
    if (app.appliedSig !== null) return `Applied · ${styleLabel}`;
    if (c.phase === "ChampSelect") return "Champ select";
    return "Connected";
  });
</script>

{#if show}
  <div class="bar" class:err={c.autoApply.status === "error"} class:nudge={outOfSync && !applyStatus.busy}>
    <span class="dot" class:work={c.autoApply.status === "scraping"}></span>
    {#if champ?.icon}<img class="champ" src={champ.icon} alt={champ.name} />{/if}
    <span class="txt">
      {#if champ}<b>{champ.name}</b>{/if}
      <span class="status">{statusText}</span>
    </span>

    {#if pinned}
      <button class="pin on" title="Stop treating this champion as the one you're playing" onclick={() => togglePin(false)} disabled={pinBusy}>
        📌 Playing this <span class="x">✕</span>
      </button>
    {:else if canPin}
      <button class="pin" title="Use this champion for the in-game overlay (detection wrong or blocked)" onclick={() => togglePin(true)} disabled={pinBusy}>
        Set as in-game champion
      </button>
    {/if}

    {#if applied && !outOfSync}
      <div class="flags">
        <span class:on={applied.runes}>Runes</span>
        <span class:on={applied.items}>Items</span>
        <span class:on={applied.spells}>Spells</span>
      </div>
    {/if}

    <button
      class="apply"
      class:glow={outOfSync && !applyStatus.busy}
      onclick={() => app.applyCurrent()}
      disabled={!app.build || applyStatus.busy}
    >
      {applyStatus.busy ? "Applying…" : `Re-apply${app.style !== "recommended" ? " · " + styleLabel : ""}`}
    </button>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 10px 12px 10px 14px;
    margin-bottom: 16px;
  }
  .bar.err {
    border-color: #5a2a30;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--green);
    animation: pulse 2.2s infinite;
    flex-shrink: 0;
  }
  .dot.work {
    background: #7c9cff;
    animation: pulse 1s infinite;
  }
  .bar.err .dot {
    background: var(--red);
    animation: none;
  }
  .champ {
    width: 30px;
    height: 30px;
    border-radius: 7px;
    border: 1px solid #2c6b4f;
  }
  .txt {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .txt b {
    font-size: 14px;
    font-weight: 700;
  }
  .status {
    font-size: 12px;
    color: var(--text-3);
  }
  .pin {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-2);
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 999px;
    padding: 5px 11px;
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
  .flags {
    display: flex;
    gap: 6px;
    margin-left: 4px;
  }
  .flags span {
    font-size: 11px;
    font-weight: 600;
    color: var(--faint);
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 6px;
    padding: 3px 8px;
  }
  .flags span.on {
    color: var(--green);
    border-color: #2c6b4f;
    background: #13201a;
  }
  .apply {
    margin-left: auto;
    background: var(--green);
    color: #06120c;
    font-weight: 600;
    font-size: 12.5px;
    padding: 8px 14px;
    border-radius: 8px;
    white-space: nowrap;
    transition:
      filter 0.12s,
      box-shadow 0.2s,
      transform 0.12s;
  }
  .apply:hover:not(:disabled) {
    filter: brightness(1.05);
  }
  .apply:disabled {
    opacity: 0.5;
    cursor: default;
  }
  /* Out-of-sync: pulse + glow to beg for attention. */
  .apply.glow {
    animation: beg 1.25s ease-in-out infinite;
  }
  .apply.glow:hover {
    animation: none;
    box-shadow: 0 0 0 3px rgba(31, 209, 135, 0.35);
  }
  @keyframes beg {
    0%,
    100% {
      box-shadow: 0 0 0 0 rgba(31, 209, 135, 0);
      transform: scale(1);
    }
    50% {
      box-shadow: 0 0 16px 2px rgba(31, 209, 135, 0.55);
      transform: scale(1.035);
    }
  }
  .bar.nudge {
    border-color: #1f7a55;
  }
</style>
