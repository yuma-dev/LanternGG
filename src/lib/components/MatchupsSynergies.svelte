<script lang="ts">
  // Matchups, recommended bans, and synergies for the current build. Every section is
  // data-gated: whatever the dataset carries for this mode is shown, nothing else.
  // SR splits synergies per role (roleSynergies); other modes use the flat teamSynergies.
  import { app } from "../state.svelte";
  import type { Build, ChampStat } from "../types";

  let { build }: { build: Build } = $props();

  const champ = $derived.by(() => {
    const m = new Map(app.champions.map((c) => [c.slug, c]));
    return (slug: string) => m.get(slug) ?? null;
  });

  const weak = $derived((build.matchups?.weakAgainst ?? []).slice(0, 8));
  const strong = $derived((build.matchups?.strongAgainst ?? []).slice(0, 8));
  const bans = $derived((build.recommendedBans ?? []).slice(0, 6));

  const ROLES: { key: "top" | "jungle" | "mid" | "adc" | "support"; label: string }[] = [
    { key: "top", label: "Top" },
    { key: "jungle", label: "Jng" },
    { key: "mid", label: "Mid" },
    { key: "adc", label: "ADC" },
    { key: "support", label: "Sup" },
  ];
  const roleSyn = $derived.by(() => {
    const rs = build.roleSynergies;
    if (!rs) return [];
    return ROLES.map((r) => ({ ...r, list: (rs[r.key] ?? []).slice(0, 5) })).filter((r) => r.list.length);
  });
  let roleTab = $state(0);
  $effect(() => {
    // Reset the tab when the available roles change (new champion/build).
    if (roleTab >= roleSyn.length) roleTab = 0;
  });
  const flatSyn = $derived(
    [...(build.teamSynergies ?? [])]
      .filter((s) => s.winRate != null)
      .sort((a, b) => (b.winRate ?? 0) - (a.winRate ?? 0))
      .slice(0, 8),
  );

  const show = $derived(weak.length || strong.length || bans.length || roleSyn.length || flatSyn.length);
</script>

{#snippet faces(list: ChampStat[], wrColor: string)}
  <div class="faces">
    {#each list as m}
      {@const c = champ(m.slug)}
      <div class="face" title="{c?.name ?? m.slug}{m.winRate != null ? ` · ${m.winRate}% WR` : ''}">
        {#if c?.icon}<img src={c.icon} alt={c?.name ?? m.slug} />{:else}<span class="ph">{m.slug[0]?.toUpperCase() ?? "?"}</span>{/if}
        {#if m.winRate != null}<span class="wr" style:color={wrColor}>{m.winRate}%</span>{/if}
      </div>
    {/each}
  </div>
{/snippet}

{#if show}
  <div class="card">
    <div class="title">Matchups &amp; Synergies</div>

    {#if weak.length}
      <div class="sec">
        <span class="lab bad">Tough into</span>
        {@render faces(weak, "var(--ploss, #ff6b7a)")}
      </div>
    {/if}
    {#if strong.length}
      <div class="sec">
        <span class="lab good">Strong into</span>
        {@render faces(strong, "var(--pwin, #1fd187)")}
      </div>
    {/if}

    {#if bans.length}
      <div class="sec">
        <span class="lab">Ban targets</span>
        <div class="faces">
          {#each bans as slug}
            {@const c = champ(slug)}
            <div class="face ban" title={c?.name ?? slug}>
              {#if c?.icon}<img src={c.icon} alt={c?.name ?? slug} />{:else}<span class="ph">{slug[0]?.toUpperCase() ?? "?"}</span>{/if}
            </div>
          {/each}
        </div>
      </div>
    {/if}

    {#if roleSyn.length}
      <div class="sec col">
        <div class="synhead">
          <span class="lab">Best teammates</span>
          <div class="rtabs">
            {#each roleSyn as r, i}
              <button class="rtab" class:active={roleTab === i} onclick={() => (roleTab = i)}>{r.label}</button>
            {/each}
          </div>
        </div>
        {@render faces(roleSyn[roleTab]?.list ?? [], "var(--pwin, #1fd187)")}
      </div>
    {:else if flatSyn.length}
      <div class="sec">
        <span class="lab">Best teammates</span>
        {@render faces(flatSyn, "var(--pwin, #1fd187)")}
      </div>
    {/if}
  </div>
{/if}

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
  .sec {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .sec + .sec {
    margin-top: 11px;
    padding-top: 11px;
    border-top: 1px solid var(--line);
  }
  .sec.col {
    flex-direction: column;
    align-items: stretch;
    gap: 9px;
  }
  .synhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .lab {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
    min-width: 84px;
  }
  .lab.bad {
    color: var(--ploss, #ff6b7a);
  }
  .lab.good {
    color: var(--pwin, #1fd187);
  }
  .faces {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }
  .face {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }
  .face img,
  .face .ph {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    border: 1px solid #232b34;
    background: #0b0e13;
  }
  .face .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    font-weight: 800;
    color: var(--text-3);
  }
  .face.ban img {
    border-color: #5a2530;
    filter: saturate(0.8);
  }
  .wr {
    font-size: 9px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .rtabs {
    display: flex;
    gap: 3px;
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 8px;
    padding: 3px;
  }
  .rtab {
    padding: 3px 9px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
  }
  .rtab.active {
    background: #13261e;
    color: var(--green, #1fd187);
  }
</style>
