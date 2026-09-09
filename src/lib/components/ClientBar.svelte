<script lang="ts">
  import { app } from "../state.svelte";

  const c = $derived(app.client);
  const applyStatus = $derived(app.applyStatus);
  const outOfSync = $derived(app.outOfSync);
  // Present whenever you're viewing a build while connected - so Re-apply is always at hand.
  const show = $derived(c.connected && !!app.build);

  // The build you're looking at (that's what Re-apply pushes).
  const champ = $derived(app.build?.champion ?? c.lockedChampion);
  const applied = $derived(c.autoApply.applied);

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
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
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
    box-shadow: 0 0 10px -3px var(--green-glow);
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
    position: relative;
    margin-left: auto;
    background: linear-gradient(180deg, #2adf93, var(--green-2));
    color: var(--green-ink);
    font-weight: 700;
    font-size: 12.5px;
    padding: 8px 14px;
    border-radius: 8px;
    white-space: nowrap;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.2),
      0 6px 16px -8px var(--green-glow);
    transition: filter 0.12s;
  }
  .apply:hover:not(:disabled) {
    filter: brightness(1.06);
  }
  .apply:disabled {
    opacity: 0.5;
    cursor: default;
  }
  /* Out-of-sync: an expanding ring on a pseudo-element. Transform + opacity only, so the
     animation lives on the compositor and never repaints the bar. */
  .apply.glow::after {
    content: "";
    position: absolute;
    inset: -2px;
    border-radius: 10px;
    border: 2px solid var(--green);
    pointer-events: none;
    animation: ring 1.4s var(--ease) infinite;
  }
  .apply.glow:hover::after {
    animation: none;
    opacity: 0.6;
    transform: none;
  }
  .bar.nudge {
    border-color: var(--green-line);
    box-shadow:
      var(--card-shadow),
      0 0 24px -12px var(--green-glow);
  }
</style>
