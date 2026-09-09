<script lang="ts">
  import type { Augment } from "../types";
  import { RARITY_ACCENT } from "../ui";

  let { data, heading = "Augment Finder" }: { data: Augment[]; heading?: string } = $props();

  const TIER_RANK: Record<string, number> = { "S+": 0, S: 1, A: 2, B: 3, C: 4, D: 5 };
  const TIER_COLORS: Record<string, string> = {
    "S+": "#ff4d6d",
    S: "#ff7d45",
    A: "#ffc24b",
    B: "#1fd187",
    C: "#5b9dff",
    D: "#8a93a0",
  };
  const tc = (t: string) => TIER_COLORS[t] ?? "#8a93a0";
  // pickRate covers only the page's stats table (top ~20; mayhem: none) - null elsewhere.
  const pr = (a: Augment) => a.pickRate ?? -1;
  const pickLabel = (a: Augment) => (a.pickRate != null ? `${a.pickRate.toFixed(2)}% pick` : "tier only");
  // Patch-over-patch pick-rate delta, when the dataset carries it.
  const trend = (a: Augment) => {
    const t = a.pickRateTrend;
    if (t == null || t === 0) return null;
    return { up: t > 0, label: `${t > 0 ? "▲" : "▼"} ${Math.abs(t).toFixed(1)}` };
  };

  let rarity = $state<"silver" | "gold" | "prismatic">("prismatic");
  let picked = $state<(number | null)[]>([null, null, null]);
  let slotQ = $state<string[]>(["", "", ""]);
  let sort = $state<"tier" | "pick" | "az">("tier");

  const byId = (id: number) => data.find((a) => a.id === id);
  const counts = $derived.by(() => {
    const c = { silver: 0, gold: 0, prismatic: 0 } as Record<string, number>;
    for (const a of data) if (c[a.rarity] != null) c[a.rarity]++;
    return c;
  });

  function setRarity(r: typeof rarity) {
    rarity = r;
    picked = [null, null, null];
    slotQ = ["", "", ""];
  }
  function clearAll() {
    picked = [null, null, null];
    slotQ = ["", "", ""];
  }
  function pickSlot(i: number, id: number) {
    const p = picked.slice();
    p[i] = id;
    picked = p;
    const q = slotQ.slice();
    q[i] = "";
    slotQ = q;
  }
  function clearSlot(i: number) {
    const p = picked.slice();
    p[i] = null;
    picked = p;
  }
  function setSlotQ(i: number, v: string) {
    const q = slotQ.slice();
    q[i] = v;
    slotQ = q;
  }
  function toggle(id: number) {
    const p = picked.slice();
    const i = p.indexOf(id);
    if (i >= 0) p[i] = null;
    else {
      const e = p.indexOf(null);
      if (e >= 0) p[e] = id;
      else return;
    }
    picked = p;
  }
  function suggestFor(i: number): Augment[] {
    const ql = (slotQ[i] || "").toLowerCase();
    if (!ql) return [];
    return data
      .filter((a) => a.name.toLowerCase().includes(ql) && !picked.includes(a.id))
      .sort((a, b) => TIER_RANK[a.tier] - TIER_RANK[b.tier] || pr(b) - pr(a))
      .slice(0, 6);
  }
  function onSlotKey(i: number, e: KeyboardEvent) {
    if (e.key === "Enter") {
      const s = suggestFor(i);
      if (s.length) pickSlot(i, s[0].id);
    }
  }
  function cleanDesc(a: Augment): string {
    let d = (a.desc || "").trim();
    if (a.name && d.toLowerCase().startsWith(a.name.toLowerCase())) d = d.slice(a.name.length).trim();
    return d || (a.desc || "").trim();
  }

  const present = $derived(picked.map((id) => (id == null ? null : byId(id))).filter(Boolean) as Augment[]);
  const best = $derived.by(() => {
    let b: Augment | null = null;
    for (const a of present) {
      if (!b) {
        b = a;
        continue;
      }
      const ra = TIER_RANK[a.tier],
        rb = TIER_RANK[b.tier];
      if (ra < rb || (ra === rb && pr(a) > pr(b))) b = a;
    }
    return b;
  });

  const pool = $derived.by(() => {
    let p = data.filter((a) => a.rarity === rarity);
    if (sort === "tier") p = p.slice().sort((a, b) => TIER_RANK[a.tier] - TIER_RANK[b.tier] || pr(b) - pr(a));
    else if (sort === "pick") p = p.slice().sort((a, b) => pr(b) - pr(a));
    else p = p.slice().sort((a, b) => a.name.localeCompare(b.name));
    return p;
  });

  const RARITIES = ["silver", "gold", "prismatic"] as const;
  const SORTS: { k: typeof sort; label: string }[] = [
    { k: "tier", label: "Tier" },
    { k: "pick", label: "Pick %" },
    { k: "az", label: "A-Z" },
  ];
</script>

<div class="agp">
  <div class="head">
    <div class="htitle">
      <span class="h">{heading}</span>
      <span class="mono sub">type a name, or tap one below</span>
    </div>
    <button class="reroll" class:on={present.length > 0} onclick={clearAll}>↻ Reroll</button>
  </div>

  <div class="slots">
    {#each [0, 1, 2] as i}
      {@const a = picked[i] == null ? null : byId(picked[i]!)}
      <div class="slot-wrap">
        {#if a}
          {@const isBest = best && a.id === best.id && present.length > 1}
          <div class="slot filled" class:best={isBest}>
            {#if isBest}<span class="badge">★ BEST PICK</span>{/if}
            <button class="x" onclick={() => clearSlot(i)} aria-label="Remove">✕</button>
            <div class="frow">
              {#if a.icon}<img class="aicon" src={a.icon} alt={a.name} style:border-color={tc(a.tier)} />{/if}
              <div class="finfo">
                <div class="fname">{a.name}</div>
                <div class="fmeta">
                  <span class="tier" style:color={tc(a.tier)} style:background={tc(a.tier) + "1e"}>{a.tier}</span>
                  <span class="mono pick">{pickLabel(a)}</span>
                  {#if trend(a)}{@const t = trend(a)!}<span class="mono trend" class:up={t.up}>{t.label}</span>{/if}
                </div>
              </div>
            </div>
            <div class="desc">{cleanDesc(a)}</div>
          </div>
        {:else}
          {@const sugg = suggestFor(i)}
          <div class="slot empty">
            <div class="mono slotnum">SLOT {i + 1}</div>
            <div class="inwrap">
              <span class="ic">⌕</span>
              <input
                value={slotQ[i]}
                placeholder="Type a name…"
                oninput={(e) => setSlotQ(i, e.currentTarget.value)}
                onkeydown={(e) => onSlotKey(i, e)}
              />
            </div>
            {#if !slotQ[i]}<div class="enter">↵ picks the top match · or tap one below</div>{/if}
          </div>
          {#if slotQ[i]}
            <div class="suggest">
              {#each sugg as g, gi}
                <button class="srow" class:first={gi === 0} onclick={() => pickSlot(i, g.id)}>
                  {#if g.icon}<img src={g.icon} alt="" style:border-color={RARITY_ACCENT[g.rarity]} />{/if}
                  <span class="sname">{g.name}</span>
                  <span class="tier" style:color={tc(g.tier)} style:background={tc(g.tier) + "1e"}>{g.tier}</span>
                </button>
              {/each}
              {#if sugg.length === 0}<div class="nomatch">No augment matches that name.</div>{/if}
            </div>
          {/if}
        {/if}
      </div>
    {/each}
  </div>

  {#if present.length > 1 && best}
    <div class="bestline">
      <span class="star">★</span>
      <span>Take <b>{best.name}</b> · {best.tier} tier · {pickLabel(best)} · strongest of your {present.length}</span>
    </div>
  {/if}

  <div class="gridhead">
    <div class="lhs">
      <div class="rtabs">
        {#each RARITIES as r}
          {@const c = RARITY_ACCENT[r]}
          <button
            class="rtab"
            style:color={rarity === r ? c : "var(--muted)"}
            style:background={rarity === r ? c + "1f" : "transparent"}
            style:box-shadow={rarity === r ? `inset 0 0 0 1px ${c}55` : "none"}
            onclick={() => setRarity(r)}>{r[0].toUpperCase() + r.slice(1)}</button
          >
        {/each}
      </div>
      <span class="mono count">{counts[rarity]} {rarity} augments · tap to add</span>
    </div>
    <div class="stabs">
      {#each SORTS as s}
        <button class="stab" class:active={sort === s.k} onclick={() => (sort = s.k)}>{s.label}</button>
      {/each}
    </div>
  </div>

  <div class="scan">
    {#each pool as a (a.id)}
      {@const isSel = picked.includes(a.id)}
      <button class="acard" class:sel={isSel} onclick={() => toggle(a.id)}>
        <div class="atop">
          <div class="iconwrap">
            {#if a.icon}<img src={a.icon} alt={a.name} />{:else}<span class="ph">{a.name[0]}</span>{/if}
            {#if isSel}<span class="check">✓</span>{/if}
          </div>
          <span class="tier" style:color={tc(a.tier)} style:background={tc(a.tier) + "1e"}>{a.tier}</span>
        </div>
        <div class="acname">{a.name}</div>
        <div class="mono apick">
          {pickLabel(a)}
          {#if trend(a)}{@const t = trend(a)!}<span class="trend" class:up={t.up}>{t.label}</span>{/if}
        </div>
      </button>
    {/each}
  </div>
</div>

<style>
  .agp {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px 18px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 14px;
  }
  .htitle {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .h {
    font-size: 15px;
    font-weight: 700;
  }
  .sub {
    font-size: 11px;
    color: var(--faint);
  }
  .reroll {
    font-size: 12px;
    font-weight: 600;
    padding: 6px 11px;
    border-radius: 8px;
    border: 1px solid var(--line-2);
    color: var(--dim);
  }
  .reroll.on {
    border-color: #2a3a33;
    color: #cfe7da;
    background: #0d160f;
  }
  .slots {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 10px;
  }
  .slot-wrap {
    position: relative;
  }
  .slot {
    min-height: 96px;
    border: 1px solid var(--line-3);
    border-radius: 11px;
    padding: 11px;
    background: var(--card-2);
  }
  .slot.filled {
    border-width: 1.5px;
    border-color: #222c37;
  }
  .slot.filled.best {
    border-color: #1f7a55;
    background: #0c1a13;
  }
  .badge {
    position: absolute;
    top: -9px;
    left: 11px;
    background: var(--green);
    color: #06120c;
    font-size: 9.5px;
    font-weight: 800;
    letter-spacing: 0.06em;
    padding: 2px 8px;
    border-radius: 5px;
  }
  .x {
    position: absolute;
    top: 9px;
    right: 10px;
    color: var(--faint);
    font-size: 14px;
    line-height: 1;
  }
  .frow {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .aicon {
    width: 40px;
    height: 40px;
    border-radius: 9px;
    border: 1.5px solid;
    background: #161d27;
    flex-shrink: 0;
  }
  .fname {
    font-size: 13px;
    font-weight: 700;
    line-height: 1.15;
    padding-right: 14px;
  }
  .fmeta {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 5px;
  }
  .pick {
    font-size: 11px;
    color: var(--text-2);
  }
  .desc {
    font-size: 11px;
    line-height: 1.4;
    color: #7e8a97;
    margin-top: 8px;
    max-height: 46px;
    overflow: hidden;
  }
  .slotnum {
    font-size: 10px;
    letter-spacing: 0.08em;
    color: #56616e;
    margin-bottom: 8px;
  }
  .inwrap {
    position: relative;
  }
  .inwrap .ic {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: #5b636f;
    font-size: 13px;
  }
  .inwrap input {
    width: 100%;
    background: var(--inset);
    border: 1px solid var(--line-3);
    border-radius: 9px;
    padding: 9px 10px 9px 31px;
    color: var(--text);
    font-size: 13px;
  }
  .enter {
    font-size: 10.5px;
    color: #525a66;
    margin-top: 7px;
  }
  .suggest {
    position: absolute;
    left: 0;
    right: 0;
    top: 100%;
    margin-top: 5px;
    z-index: 25;
    background: #0d1219;
    border: 1px solid #243040;
    border-radius: 10px;
    padding: 6px;
    box-shadow: 0 18px 40px rgba(0, 0, 0, 0.6);
  }
  .srow {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    border-radius: 8px;
    padding: 6px 7px;
    text-align: left;
  }
  .srow.first {
    background: #0e1f17;
  }
  .srow:hover {
    background: #141b24;
  }
  .srow img {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    border: 1px solid;
    background: #161d27;
  }
  .sname {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    font-weight: 500;
    line-height: 1.15;
  }
  .nomatch {
    font-size: 11.5px;
    color: #5b636f;
    padding: 6px 8px;
  }
  .tier {
    font-size: 11px;
    font-weight: 800;
    border-radius: 5px;
    padding: 1px 7px;
  }
  .bestline {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: 12px;
    background: #0c1a13;
    border: 1px solid #1c5a3e;
    border-radius: 9px;
    padding: 9px 13px;
    font-size: 13px;
    color: #cfe7da;
  }
  .bestline b {
    color: #fff;
  }
  .star {
    color: var(--green);
  }
  .gridhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    margin: 16px 0 10px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .lhs {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .rtabs,
  .stabs {
    display: flex;
    gap: 4px;
    background: var(--card-2);
    border: 1px solid var(--line-2);
    border-radius: 9px;
    padding: 4px;
  }
  .rtab {
    padding: 6px 13px;
    border-radius: 6px;
    font-size: 12.5px;
    font-weight: 600;
  }
  .count {
    font-size: 11px;
    color: var(--faint);
  }
  .stab {
    padding: 6px 11px;
    border-radius: 6px;
    font-weight: 600;
    font-size: 12px;
    color: var(--muted);
  }
  .stab.active {
    background: #13261e;
    color: var(--green);
  }
  .scan {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(138px, 1fr));
    gap: 9px;
    max-height: 340px;
    overflow-y: auto;
    padding-right: 2px;
  }
  .acard {
    cursor: pointer;
    border-radius: 11px;
    padding: 10px;
    background: var(--inset);
    border: 1px solid var(--line-2);
    text-align: left;
    transition: border-color 0.12s;
  }
  .acard.sel {
    background: #0e1f17;
    border-color: #1f7a55;
  }
  .atop {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 6px;
  }
  .iconwrap {
    position: relative;
  }
  .iconwrap img,
  .iconwrap .ph {
    width: 42px;
    height: 42px;
    border-radius: 9px;
    border: 1px solid #283039;
    background: #161d27;
  }
  .iconwrap .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 800;
    color: var(--text-3);
  }
  .check {
    position: absolute;
    top: -7px;
    left: -7px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--green);
    color: #06120c;
    font-size: 11px;
    font-weight: 800;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 2px solid var(--window);
  }
  .acname {
    font-size: 11.5px;
    font-weight: 600;
    line-height: 1.2;
    margin-top: 8px;
    height: 28px;
    overflow: hidden;
  }
  .apick {
    font-size: 10px;
    color: var(--muted);
    margin-top: 6px;
  }
  .trend {
    font-size: 9.5px;
    color: var(--ploss, #ff6b7a);
    margin-left: 5px;
  }
  .trend.up {
    color: var(--pwin, #1fd187);
  }
</style>
