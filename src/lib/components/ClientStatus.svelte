<script lang="ts">
  import { app } from "../state.svelte";

  const status = $derived.by(() => {
    const c = app.client;
    if (!c.connected) {
      // The client can be closed during a game; we still detect the champion via the Live Client API.
      if (c.ingameChampion) return { dot: "#1fd187", pulse: true, label: "In Game", sub: c.ingameChampion.name };
      return { dot: "#5b6573", pulse: false, label: "Disconnected", sub: "Waiting for League…" };
    }
    const a = c.autoApply;
    if (a.status === "scraping")
      return { dot: "#7c9cff", pulse: true, label: "Loading", sub: a.message ?? "Fetching build" };
    if (a.status === "applied")
      return { dot: "#1fd187", pulse: true, label: "Applied", sub: a.lastChampion?.name ?? "" };
    if (a.status === "error")
      return { dot: "#f0616b", pulse: false, label: "Error", sub: a.message ?? "Retry" };
    return { dot: "#1fd187", pulse: true, label: "Connected", sub: phaseLabel(c.phase) };
  });

  function phaseLabel(p: string): string {
    switch (p) {
      case "ChampSelect":
        return "Champ Select";
      case "InProgress":
        return "In Game";
      case "Matchmaking":
        return "In Queue";
      case "ReadyCheck":
        return "Ready Check";
      case "Lobby":
        return "Lobby";
      default:
        return "Idle";
    }
  }
</script>

<div class="pill" title={status.sub}>
  <span class="dot" style:background={status.dot} class:pulse={status.pulse}></span>
  <span class="label">{status.label}</span>
</div>

<style>
  .pill {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border: 1px solid var(--line-3);
    border-radius: 999px;
    font-size: 12px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .dot.pulse {
    animation: pulse 2.2s infinite;
  }
</style>
