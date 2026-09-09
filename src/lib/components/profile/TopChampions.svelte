<script lang="ts">
  import { mh } from "../../mh.svelte";
  import { kdaRatio } from "../../ui";

  // Respects the active queue filter (championStats is loaded with mh.queue).
  const rows = $derived(
    [...mh.championStats].filter((c) => c.games > 0).sort((a, b) => b.games - a.games).slice(0, 8),
  );

  function champIcon(id: number): string | null {
    return mh.championById.get(id)?.icon ?? null;
  }
  function champName(id: number): string {
    return mh.championById.get(id)?.name ?? `#${id}`;
  }
</script>

<div class="card">
  <div class="title">Top Champions</div>
  {#if rows.length === 0}
    <div class="empty">No champion stats yet.</div>
  {:else}
    <div class="rows">
      {#each rows as c (c.championId)}
        {@const wr = c.games ? Math.round((c.wins / c.games) * 100) : 0}
        <div class="row">
          {#if champIcon(c.championId)}
            <img class="ci" src={champIcon(c.championId)} alt={champName(c.championId)} />
          {:else}
            <span class="ci ph"></span>
          {/if}
          <span class="nm">{champName(c.championId)}</span>
          <span class="g tabnum">{c.games}g</span>
          <span class="wr tabnum" style:color={wr >= 50 ? "var(--pwin)" : "var(--ploss)"}>{wr}%</span>
          <span class="kda tabnum">{kdaRatio(c.kills, c.deaths, c.assists)} KDA</span>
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
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 38px;
  }
  .ci {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    border: 1px solid var(--line-3);
    background: var(--inset);
    flex-shrink: 0;
  }
  .nm {
    flex: 1;
    min-width: 0;
    font-size: 12.5px;
    color: var(--text-2);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .g {
    font-size: 11px;
    color: var(--text-3);
    width: 28px;
    text-align: right;
  }
  .wr {
    font-size: 12px;
    font-weight: 700;
    width: 34px;
    text-align: right;
  }
  .kda {
    font-size: 11px;
    color: var(--text-3);
    width: 62px;
    text-align: right;
  }
</style>
