<script lang="ts">
  import { lol } from "../../lol.svelte";
  import { mh } from "../../mh.svelte";
  import { fmtNum, kdaRatio } from "../../ui";
  import { mhForceSync } from "../../tauri";

  const status = $derived(mh.status);
  const summary = $derived(mh.summary);
  const account = $derived(status?.account ?? null);

  const iconUrl = $derived(lol.profileIcon(account?.profileIconId ?? null));

  const riot = $derived.by(() => {
    const id = account?.riotId ?? "";
    const hash = id.indexOf("#");
    if (hash < 0) return { name: id || "Unknown", tag: "" };
    return { name: id.slice(0, hash), tag: id.slice(hash) };
  });

  function pct(w: number, g: number): number | null {
    return g > 0 ? Math.round((w / g) * 100) : null;
  }
  const last20 = $derived(pct(summary?.last20.wins ?? 0, summary?.last20.games ?? 0));
  const overall = $derived(pct(summary?.wins ?? 0, summary?.games ?? 0));
  const kda = $derived(
    summary && summary.games ? kdaRatio(summary.kills, summary.deaths, summary.assists) : null,
  );
  const arenaAvg = $derived.by(() => {
    const a = summary?.arena;
    if (!a || !a.games) return null;
    return (a.placementSum / a.games).toFixed(1);
  });

  let syncing = $state(false);
  async function sync() {
    syncing = true;
    try {
      await mhForceSync();
    } catch {
      /* no-op if disconnected */
    } finally {
      syncing = false;
    }
  }
  const spinning = $derived(syncing || !!status?.syncing);
</script>

<div class="hdr">
  <div class="who">
    <div class="pic">
      {#if iconUrl}
        <img src={iconUrl} alt="" />
      {:else}
        <div class="pic-ph"></div>
      {/if}
      {#if account?.summonerLevel != null}
        <span class="lvl tabnum">{account.summonerLevel}</span>
      {/if}
    </div>
    <div class="name">
      {#if account}
        <div class="rid"><span class="rn">{riot.name}</span><span class="rt">{riot.tag}</span></div>
      {:else}
        <div class="rid"><span class="rn">Not connected</span></div>
      {/if}
      <div class="cap">Personal match history</div>
    </div>
  </div>

  <div class="stats">
    <div class="stat">
      <span class="lb">Last 20</span>
      <span
        class="vl tabnum"
        style:color={last20 == null
          ? "var(--text)"
          : last20 >= 50
            ? "var(--pwin)"
            : "var(--ploss)"}>{last20 == null ? "-" : last20 + "%"}</span
      >
    </div>
    <div class="stat">
      <span class="lb">Win Rate</span>
      <span class="vl tabnum">{overall == null ? "-" : overall + "%"}</span>
      <span class="sub tabnum">{fmtNum(summary?.games ?? 0)} games</span>
    </div>
    <div class="stat">
      <span class="lb">KDA</span>
      <span class="vl tabnum">{kda ?? "-"}</span>
    </div>
    <div class="stat">
      <span class="lb">Arena Avg</span>
      <span class="vl tabnum">{arenaAvg ?? "-"}</span>
    </div>
  </div>

  <div class="side">
    <button class="sync" onclick={sync} disabled={spinning}>
      <span class="ic" class:spin={spinning}>⟳</span> Sync
    </button>
    <span class="synced tabnum">{fmtNum(status?.totalGames ?? 0)} games synced</span>
  </div>
</div>

<style>
  .hdr {
    display: flex;
    align-items: center;
    gap: 22px;
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 16px 18px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }
  .pic {
    position: relative;
    flex-shrink: 0;
  }
  .pic img,
  .pic-ph {
    width: 56px;
    height: 56px;
    border-radius: 12px;
    border: 1px solid var(--line-3);
    background: var(--inset);
  }
  .lvl {
    position: absolute;
    bottom: -6px;
    left: 50%;
    transform: translateX(-50%);
    background: var(--titlebar);
    border: 1px solid var(--line-3);
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    color: var(--text-2);
  }
  .rid {
    display: flex;
    align-items: baseline;
    gap: 1px;
  }
  .rn {
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .rt {
    font-size: 14px;
    color: var(--muted);
    font-weight: 600;
  }
  .cap {
    font-size: 11px;
    color: var(--faint);
    margin-top: 2px;
  }
  .stats {
    display: flex;
    align-items: stretch;
    gap: 26px;
    margin-left: auto;
  }
  .stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .lb {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--faint);
  }
  .vl {
    font-size: 20px;
    font-weight: 700;
  }
  .sub {
    font-size: 10.5px;
    color: var(--text-3);
  }
  .side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
  }
  .sync {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 13px;
    border: 1px solid var(--line-2);
    border-radius: 8px;
    background: var(--card-2);
    color: var(--text-2);
    font-size: 12.5px;
    font-weight: 600;
    transition: border-color 0.12s;
  }
  .sync:hover:not(:disabled) {
    border-color: var(--line-3);
    color: var(--text);
  }
  .sync:disabled {
    opacity: 0.7;
    cursor: default;
  }
  .ic {
    font-size: 14px;
    display: inline-block;
  }
  .ic.spin {
    animation: spin 0.9s linear infinite;
  }
  .synced {
    font-size: 10.5px;
    color: var(--faint);
  }
</style>
