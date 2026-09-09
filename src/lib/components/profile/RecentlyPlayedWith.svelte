<script lang="ts">
  import { mh } from "../../mh.svelte";
  import type { MhTeammate } from "../../types";

  const rows = $derived(mh.teammates.slice(0, 12));

  function champIcon(id: number): string | null {
    return mh.championById.get(id)?.icon ?? null;
  }
  function split(riotId: string): { name: string; tag: string } {
    const h = riotId.indexOf("#");
    if (h < 0) return { name: riotId || "Unknown", tag: "" };
    return { name: riotId.slice(0, h), tag: riotId.slice(h) };
  }
  function wr(t: MhTeammate): number {
    return t.games > 0 ? Math.round((t.wins / t.games) * 100) : 0;
  }
</script>

<div class="card">
  <div class="title">Recently Played With</div>
  {#if rows.length === 0}
    <div class="empty">Play some games with friends to see them here.</div>
  {:else}
    <div class="rows">
      {#each rows as t (t.puuid)}
        {@const n = split(t.riotId)}
        {@const w = wr(t)}
        <div class="row">
          <div class="icons">
            {#each t.championIds.slice(0, 2) as cid, i (cid + "-" + i)}
              {#if champIcon(cid)}
                <img class="ci" style:z-index={2 - i} src={champIcon(cid)} alt="" />
              {:else}
                <span class="ci ph" style:z-index={2 - i}></span>
              {/if}
            {/each}
          </div>
          <div class="nm"><span class="n">{n.name}</span><span class="t">{n.tag}</span></div>
          <div class="right">
            <span class="g tabnum">{t.games}g</span>
            <span class="bar"><span class="fill" style:width={w + "%"} style:background={w >= 50 ? "var(--pwin)" : "var(--ploss)"}></span></span>
            <span class="pct tabnum" style:color={w >= 50 ? "var(--pwin)" : "var(--ploss)"}>{w}%</span>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 14px;
  }
  .title {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--faint);
    margin-bottom: 10px;
  }
  .empty {
    font-size: 12px;
    color: var(--faint);
    line-height: 1.4;
  }
  .rows {
    display: flex;
    flex-direction: column;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
  }
  .icons {
    display: flex;
    flex-shrink: 0;
    width: 46px;
  }
  .ci {
    width: 20px;
    height: 20px;
    border-radius: 6px;
    border: 1px solid var(--line-3);
    background: var(--inset);
    position: relative;
  }
  .ci:not(:first-child) {
    margin-left: -6px;
  }
  .nm {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    overflow: hidden;
    white-space: nowrap;
  }
  .nm .n {
    font-size: 12.5px;
    color: var(--text-2);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nm .t {
    font-size: 12.5px;
    color: var(--faint);
  }
  .right {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-shrink: 0;
  }
  .g {
    font-size: 11px;
    color: var(--text-3);
  }
  .bar {
    width: 44px;
    height: 3px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 2px;
  }
  .pct {
    font-size: 11.5px;
    font-weight: 700;
    width: 30px;
    text-align: right;
  }
</style>
