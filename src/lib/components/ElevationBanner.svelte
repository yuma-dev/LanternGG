<script lang="ts">
  import { onMount } from "svelte";
  import {
    getElevationStatus,
    onElevationWarning,
    restartElevated,
    type ElevationStatus,
  } from "../tauri";

  // Warn when League/Riot runs (or is set to run) as administrator while we don't: UIPI then
  // hides Tab and the game screen from LanternGG, so the in-game overlay looks frozen. Offer the
  // one-click "run as admin" fix; the toggle to undo it lives in Settings.
  let status = $state<ElevationStatus | null>(null);
  let dismissed = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const show = $derived(
    !dismissed &&
      !!status &&
      !status.selfElevated &&
      (status.mismatch || status.adminFlagged.length > 0),
  );
  // Name what we detected: a live elevated League beats a mere compat flag.
  const detail = $derived(
    status?.mismatch
      ? "League is running as administrator"
      : "Riot/League is set to run as administrator",
  );

  async function refresh() {
    try {
      status = await getElevationStatus();
    } catch {}
  }

  async function elevate() {
    busy = true;
    error = null;
    try {
      await restartElevated(); // on success the app restarts — we never get here
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    refresh();
    let unsub: (() => void) | undefined;
    onElevationWarning(() => {
      dismissed = false; // a live mismatch re-raises the banner even if dismissed earlier
      refresh();
    }).then((u) => (unsub = u));
    return () => unsub?.();
  });
</script>

{#if show}
  <div class="banner">
    <div class="info">
      <div class="title">⚠ {detail}</div>
      <div class="sub">
        Windows blocks LanternGG from seeing Tab and the game screen, so the in-game overlay
        won't react. Remove "Run as administrator" from Riot Client / League
        {#if status && status.adminFlagged.length}
          <span class="mono flagged" title={status.adminFlagged.join("\n")}>
            ({status.adminFlagged.length} flagged)
          </span>
        {/if}
        — or run LanternGG as administrator too:
      </div>
      {#if error}<div class="err">{error}</div>{/if}
    </div>
    <button class="ghost" onclick={() => (dismissed = true)}>Dismiss</button>
    <button class="cta" disabled={busy} onclick={elevate}>
      {busy ? "Waiting for UAC…" : "Run as admin"}
    </button>
  </div>
{/if}

<style>
  .banner {
    position: fixed;
    left: 16px;
    bottom: 16px;
    z-index: 90;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 320px;
    max-width: 460px;
    padding: 12px 14px;
    background: #1a1410;
    border: 1px solid #b8860b;
    border-radius: 12px;
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.5);
    animation: rise 0.16s ease;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-size: 13px;
    font-weight: 700;
    color: #ffd27a;
  }
  .sub {
    font-size: 11.5px;
    color: var(--text-3);
    margin-top: 3px;
    line-height: 1.45;
  }
  .flagged {
    color: var(--muted);
    cursor: help;
  }
  .err {
    font-size: 11px;
    color: #e5616b;
    margin-top: 4px;
  }
  .cta {
    flex: none;
    background: #b8860b;
    color: #140e04;
    font-weight: 700;
    font-size: 12.5px;
    padding: 8px 13px;
    border-radius: 8px;
  }
  .cta:disabled {
    opacity: 0.6;
  }
  .ghost {
    flex: none;
    color: var(--muted);
    font-size: 12.5px;
    padding: 8px 8px;
    border-radius: 8px;
  }
  .ghost:hover {
    color: var(--text);
  }
</style>
