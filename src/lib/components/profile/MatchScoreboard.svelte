<script lang="ts">
  import { lol } from "../../lol.svelte";
  import { mh } from "../../mh.svelte";
  import type { MhMatch, MhParticipant } from "../../types";
  import { SUBTEAM_COLOR, SUBTEAM_NAME, kdaRatio, placementLabel } from "../../ui";

  let { match }: { match: MhMatch } = $props();

  const arena = $derived(match.mode === "CHERRY");
  const full = $derived(match.detail === "full");
  const parts = $derived(match.participants ?? []);
  const maxDmg = $derived(Math.max(1, ...parts.map((p) => p.damage || 0)));

  function champIcon(id: number): string | null {
    return mh.championById.get(id)?.icon ?? null;
  }
  function champName(id: number): string {
    return mh.championById.get(id)?.name ?? `#${id}`;
  }

  // Arena: group by subteam, ordered by placement.
  const subteams = $derived.by(() => {
    if (!arena) return [];
    const by = new Map<number, MhParticipant[]>();
    for (const p of parts) {
      const st = p.subteamId ?? 0;
      if (!by.has(st)) by.set(st, []);
      by.get(st)!.push(p);
    }
    return [...by.entries()]
      .map(([st, players]) => ({
        st,
        players,
        placement: players[0]?.placement ?? 9,
        k: players.reduce((s, p) => s + p.kills, 0),
        d: players.reduce((s, p) => s + p.deaths, 0),
        a: players.reduce((s, p) => s + p.assists, 0),
      }))
      .sort((x, y) => x.placement - y.placement);
  });

  // Classic/ARAM: split by win.
  const groups = $derived.by(() => {
    if (arena) return [];
    const win = parts.filter((p) => p.win);
    const loss = parts.filter((p) => !p.win);
    const sum = (list: MhParticipant[]) => ({
      k: list.reduce((s, p) => s + p.kills, 0),
      d: list.reduce((s, p) => s + p.deaths, 0),
      a: list.reduce((s, p) => s + p.assists, 0),
    });
    const out = [];
    if (win.length) out.push({ label: "VICTORY", color: "var(--pwin)", players: win, ...sum(win) });
    if (loss.length)
      out.push({ label: "DEFEAT", color: "var(--ploss)", players: loss, ...sum(loss) });
    return out;
  });
</script>

<div class="board">
  {#if !full}
    <div class="shimmers">
      {#each [0, 1, 2] as i (i)}
        <div class="shimmer srow"></div>
      {/each}
    </div>
  {:else if arena}
    {#each subteams as g (g.st)}
      {@const accent = SUBTEAM_COLOR[g.st] ?? "var(--text-3)"}
      <div class="grp">
        <div class="ghead">
          <span class="gname" style:color={accent}
            >{placementLabel(g.placement).toUpperCase()} · {SUBTEAM_NAME[g.st] ?? "—"}</span
          >
          <span class="gkda tabnum">{g.k} / {g.d} / {g.a}</span>
        </div>
        {#each g.players as p (p.riotId + p.championId)}
          {@render playerRow(p, accent)}
        {/each}
      </div>
    {/each}
  {:else}
    {#each groups as g (g.label)}
      <div class="grp">
        <div class="ghead">
          <span class="gname" style:color={g.color}>{g.label}</span>
          <span class="gkda tabnum">{g.k} / {g.d} / {g.a}</span>
        </div>
        {#each g.players as p (p.riotId + p.championId)}
          {@render playerRow(p, g.color)}
        {/each}
      </div>
    {/each}
  {/if}
</div>

{#snippet playerRow(p: MhParticipant, accent: string)}
  <div class="prow" class:self={p.isSelf} style:--accent={accent}>
    <div class="champ">
      {#if champIcon(p.championId)}
        <img src={champIcon(p.championId)} alt={champName(p.championId)} title={champName(p.championId)} />
      {:else}
        <div class="ch-ph"></div>
      {/if}
    </div>
    <div class="pname" class:me={p.isSelf}>{p.riotId || "Unknown"}</div>
    {#if arena}
      <div class="augs">
        {#each Array(5) as _, i (i)}
          {@const aid = p.augments[i] ?? 0}
          {@const info = mh.augment(aid)}
          {#if aid && info.icon}
            <img class="aug r{info.rarity}" src={info.icon} alt={info.name} title={info.name} />
          {:else}
            <span class="aug ph"></span>
          {/if}
        {/each}
      </div>
    {/if}
    <div class="items">
      {#each Array(7) as _, i (i)}
        {@const it = p.items[i] ?? 0}
        {#if it}
          <img class="it" src={lol.itemIcon(it)} alt={lol.itemName(it)} title={lol.itemName(it)} />
        {:else}
          <span class="it ph"></span>
        {/if}
      {/each}
    </div>
    <div class="kda tabnum">
      {p.kills} / <span class="d">{p.deaths}</span> / {p.assists}
      <span class="rat">{kdaRatio(p.kills, p.deaths, p.assists)}</span>
    </div>
    <div class="dmg">
      <span class="dnum tabnum">{p.damage.toLocaleString("en-US")}</span>
      <span class="dbar"><span class="dfill" style:width={(p.damage / maxDmg) * 100 + "%"} style:background={accent}></span></span>
    </div>
  </div>
{/snippet}

<style>
  .board {
    border-top: 1px solid var(--line);
    background: var(--card-2);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .shimmers {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .srow {
    height: 36px;
  }
  .grp {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ghead {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 2px 4px;
  }
  .gname {
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.04em;
  }
  .gkda {
    font-size: 11px;
    color: var(--text-3);
  }
  .prow {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 4px;
    position: relative;
  }
  .prow.self::before {
    content: "";
    position: absolute;
    left: -4px;
    top: 4px;
    bottom: 4px;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }
  .champ img,
  .ch-ph {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--inset);
  }
  .pname {
    width: 130px;
    font-size: 12.5px;
    color: var(--text-2);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    flex-shrink: 0;
  }
  .pname.me {
    color: var(--text);
    font-weight: 700;
  }
  .augs {
    display: flex;
    gap: 3px;
    flex-shrink: 0;
  }
  .aug {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--line-3);
    background: var(--inset);
    object-fit: cover;
  }
  .aug.r1 {
    border-color: var(--gold);
  }
  .aug.r2 {
    border-color: var(--prismatic);
  }
  .aug.ph {
    display: inline-block;
  }
  .items {
    display: flex;
    gap: 3px;
    flex-shrink: 0;
  }
  .it {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    border: 1px solid var(--line);
    background: var(--inset);
  }
  .it.ph {
    display: inline-block;
  }
  .kda {
    width: 110px;
    font-size: 11.5px;
    text-align: right;
    flex-shrink: 0;
    color: var(--text-2);
  }
  .kda .d {
    color: var(--ploss);
  }
  .kda .rat {
    color: var(--text-3);
    margin-left: 5px;
  }
  .dmg {
    margin-left: auto;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
    width: 64px;
    flex-shrink: 0;
  }
  .dnum {
    font-size: 11.5px;
    color: var(--text-2);
  }
  .dbar {
    width: 64px;
    height: 2.5px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .dfill {
    display: block;
    height: 100%;
    border-radius: 2px;
  }
</style>
