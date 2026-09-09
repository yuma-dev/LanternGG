<script lang="ts">
  import { lol } from "../lol.svelte";
  import type { Build } from "../types";

  let { build }: { build: Build } = $props();
  const spells = $derived(build.summonerSpells.map((s) => lol.spellView(s)));
  // Alternative spell picks (first spellOptions entry IS the recommended pair shown above; the
  // rest are flex-slot alternatives with their own win/pick rates). Older datasets: absent.
  const alts = $derived((build.spellOptions ?? []).slice(1).filter((o) => o.spells?.length));
</script>

<div class="card">
  <div class="title">Summoner Spells</div>
  {#if spells.length}
    <div class="row">
      <div class="icons">
        {#each spells as sp}
          <img src={sp.icon} alt={sp.name} title={sp.name} />
        {/each}
      </div>
      <div class="name">{spells.map((s) => s.name).join(" + ")}</div>
    </div>
    {#if alts.length}
      <div class="alts">
        {#each alts as o}
          {@const views = o.spells.map((s) => lol.spellView(s))}
          <div class="alt">
            <div class="aicons">
              {#each views as sp}<img src={sp.icon} alt={sp.name} title={sp.name} />{/each}
            </div>
            <span class="aname">{views.map((s) => s.name).join(" + ")}</span>
            {#if o.winRate != null}<span class="mono wr">{o.winRate}% WR</span>{/if}
            {#if o.pickRate != null}<span class="mono pr">{o.pickRate}%</span>{/if}
          </div>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="empty mono">No spell data</div>
  {/if}
</div>

<style>
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px;
  }
  .title {
    font-size: 14px;
    font-weight: 700;
    margin-bottom: 13px;
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .title::before {
    content: "";
    width: 3px;
    height: 14px;
    border-radius: 2px;
    background: var(--green);
    box-shadow: 0 0 8px var(--green-glow);
    flex: none;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .icons {
    display: flex;
    gap: 8px;
  }
  .icons img {
    width: 42px;
    height: 42px;
    border-radius: 9px;
    border: 1px solid #232b34;
  }
  .name {
    font-size: 13px;
    font-weight: 600;
  }
  .empty {
    font-size: 12px;
    color: var(--faint);
  }
  .alts {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .alt {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .aicons {
    display: flex;
    gap: 4px;
  }
  .aicons img {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: 1px solid #232b34;
  }
  .aname {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    color: var(--text-2);
  }
  .wr {
    font-size: 10.5px;
    color: var(--text-2);
  }
  .pr {
    font-size: 10.5px;
    color: var(--faint);
  }
</style>
