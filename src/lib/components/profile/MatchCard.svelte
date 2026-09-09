<script lang="ts">
  import { lol } from "../../lol.svelte";
  import { mh } from "../../mh.svelte";
  import type { MhMatch } from "../../types";
  import { kdaRatio, placementLabel, queueName, resultColor, timeAgo } from "../../ui";
  import MatchScoreboard from "./MatchScoreboard.svelte";

  let { match }: { match: MhMatch } = $props();

  let open = $state(false);

  const me = $derived(match.me);
  const arena = $derived(match.mode === "CHERRY");
  const full = $derived(match.detail === "full");

  const accent = $derived(
    resultColor({ arena, placement: me.placement, win: me.win }),
  );

  const resultLabel = $derived.by(() => {
    if (arena) return placementLabel(me.placement).toUpperCase();
    return me.win ? "VICTORY" : "DEFEAT";
  });

  const champ = $derived(mh.championById.get(me.championId) ?? null);

  const dpm = $derived.by(() => {
    const mins = match.gameDurationSec / 60;
    return mins > 0 ? Math.round(me.damage / mins) : 0;
  });

  const spellIcons = $derived((me.spells ?? []).map((id) => lol.spellIconById(id)));
  const keystoneIcon = $derived(me.keystone != null ? lol.perkIcon(me.keystone) : null);
</script>

<div class="card" class:open>
  <button class="head" style:--accent={accent} onclick={() => (open = !open)}>
    <span class="bar"></span>

    <div class="result">
      <span class="rlabel" style:color={accent}>{resultLabel}</span>
      <span class="rmeta">{queueName(match.queueId)} · {timeAgo(match.gameCreationMs)}</span>
      {#if !full}
        <span class="fin"><span class="dot"></span>finalizing</span>
      {/if}
    </div>

    <div class="champ">
      <div class="cico">
        {#if champ?.icon}
          <img src={champ.icon} alt={champ.name} />
        {:else}
          <div class="c-ph"></div>
        {/if}
        {#if me.level > 0}<span class="clvl tabnum">{me.level}</span>{/if}
      </div>
      <div class="minis">
        {#each spellIcons as si, i (i)}
          {#if si}<img class="mini" src={si} alt="" />{:else}<span class="mini ph"></span>{/if}
        {/each}
        {#if keystoneIcon}<img class="mini rune" src={keystoneIcon} alt="" />{/if}
      </div>
    </div>

    <div class="kda">
      <span class="kline tabnum">{me.kills} / <span class="d">{me.deaths}</span> / {me.assists}</span>
      <span class="ksub tabnum">{kdaRatio(me.kills, me.deaths, me.assists)} KDA</span>
    </div>

    <!-- Damage is present in every source (list/eog carry self stats too) - gate on the value,
         not the detail level, so provisional cards still show it. -->
    <div class="dmg">
      {#if me.damage > 0}
        <span class="dnum tabnum">{me.damage.toLocaleString("en-US")}</span>
        <span class="dsub tabnum">DMG · {dpm.toLocaleString("en-US")} DPM</span>
      {:else}
        <span class="dnum">-</span>
        <span class="dsub">DMG</span>
      {/if}
    </div>

    <div class="items">
      {#each Array(7) as _, i (i)}
        {@const it = me.items[i] ?? 0}
        <span class="islot" class:trinket={i === 6}>
          {#if it}
            <img src={lol.itemIcon(it)} alt={lol.itemName(it)} title={lol.itemName(it)} />
          {/if}
        </span>
      {/each}
    </div>

    {#if arena && me.augments.length}
      <div class="augs">
        <!-- Key by slot, not id - the LCU can repeat an augment id across playerAugment slots. -->
        {#each me.augments.slice(0, 6) as aid, i (i)}
          {@const info = mh.augment(aid)}
          {#if info.icon}
            <img class="aug r{info.rarity}" src={info.icon} alt={info.name} title={info.name} />
          {:else}
            <span class="aug ph"></span>
          {/if}
        {/each}
      </div>
    {/if}

    <span class="chev" class:up={open}>⌄</span>
  </button>

  {#if open}
    <MatchScoreboard {match} />
  {/if}
</div>

<style>
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
    transition:
      border-color 0.12s,
      transform 0.16s var(--ease);
  }
  .card:hover {
    border-color: var(--line-3);
    transform: translateY(-1px);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 100%;
    text-align: left;
    padding: 14px;
    position: relative;
    min-height: 72px;
  }
  .bar {
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 4px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }
  .result {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 92px;
    padding-left: 8px;
  }
  .rlabel {
    font-size: 15px;
    font-weight: 800;
    letter-spacing: 0.02em;
  }
  .rmeta {
    font-size: 10.5px;
    color: var(--faint);
  }
  .fin {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    color: var(--text-3);
  }
  .fin .dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--gold);
    animation: pulse 1.2s ease-in-out infinite;
  }
  .champ {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .cico {
    position: relative;
  }
  .cico img,
  .c-ph {
    width: 42px;
    height: 42px;
    border-radius: 8px;
    border: 1px solid var(--line-3);
    background: var(--inset);
  }
  .clvl {
    position: absolute;
    right: -4px;
    bottom: -4px;
    background: var(--inset);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    padding: 0 4px;
    color: var(--text-2);
  }
  .minis {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .mini {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    border: 1px solid var(--line);
    background: var(--inset);
  }
  .mini.rune {
    border-radius: 50%;
  }
  .kda {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 96px;
  }
  .kline {
    font-size: 13.5px;
    font-weight: 700;
  }
  .kline .d {
    color: var(--ploss);
  }
  .ksub {
    font-size: 11px;
    color: var(--text-3);
  }
  .dmg {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 96px;
  }
  .dnum {
    font-size: 13.5px;
    font-weight: 700;
  }
  .dsub {
    font-size: 11px;
    color: var(--text-3);
  }
  .items {
    display: flex;
    gap: 3px;
    margin-left: auto;
  }
  .islot {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--inset);
    display: block;
    overflow: hidden;
  }
  .islot.trinket {
    margin-left: 4px;
  }
  .islot img {
    width: 100%;
    height: 100%;
  }
  .augs {
    display: flex;
    gap: 3px;
  }
  .aug {
    width: 24px;
    height: 24px;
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
  .chev {
    color: var(--dim);
    font-size: 16px;
    transition: transform 0.15s;
    margin-left: 4px;
  }
  .chev.up {
    transform: rotate(180deg);
  }
</style>
