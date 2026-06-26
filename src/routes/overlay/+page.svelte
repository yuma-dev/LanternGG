<script lang="ts">
  import { onMount, tick } from "svelte";
  import { app } from "$lib/state.svelte";
  import { ensureLol, lol } from "$lib/lol.svelte";
  import {
    onOverlayTarget,
    onOverlayInteract,
    onOverlayScanRequest,
    scanAugments,
    onAugmentScan,
    setOverlayHitRects,
    setOverlayDebug,
    showMainWindow,
    type OverlayTarget,
    type AugmentScan,
  } from "$lib/tauri";
  import { tierColor, ABILITY_COLOR, RARITY_ACCENT } from "$lib/ui";
  import { augmentIcon } from "$lib/config";
  import BuildView from "$lib/components/BuildView.svelte";
  import ArenaView from "$lib/components/ArenaView.svelte";

  let geo = $state<OverlayTarget>({ present: false });
  let optionsOpen = $state(false);
  let showModules = $state(true);
  let panelOpen = $state(false); // summoned full build panel
  let opacity = $state(1);

  // ---- In-game overlay state ----
  const context = $derived(geo.context ?? "client");
  const debugMode = $derived(geo.debug ?? false);
  let tabHeld = $state(false); // hold-to-interact (in-game)
  let scan = $state<AugmentScan | null>(null);
  let scanning = $state(false);
  let scanErr = $state<string | null>(null);
  // Pinned modules stay visible without Tab; clicks still pass through unless Tab is held.
  let pinnedAugments = $state(true);

  async function runScan() {
    if (scanning) return;
    scanning = true;
    scanErr = null;
    try {
      scan = await scanAugments();
      if (!scan.present) scanErr = "No augment screen detected.";
    } catch (e) {
      scanErr = String(e);
    } finally {
      scanning = false;
    }
  }

  // Map a scanned card rect (client physical px) into overlay CSS px. In game the overlay
  // covers the client exactly (margins 0), so we only rescale physical→CSS by the DPI ratio.
  const scanScale = $derived(
    scan?.clientW && geo.clientW ? geo.clientW / scan.clientW : 1,
  );
  // Anchor the chip ABOVE the card (centered on it), so it never covers the card — covering it
  // would feed the capture loop and make detection flicker. translateY(-100%) puts it above the
  // card's top edge regardless of the chip's own height.
  function chipStyle(r: { x: number; y: number; w: number; h: number }): string {
    const ml = geo.marginLeft ?? 0;
    const mt = geo.marginTop ?? 0;
    const cx = ml + (r.x + r.w / 2) * scanScale;
    const topY = mt + r.y * scanScale;
    const w = r.w * scanScale;
    return `left:${cx}px; top:${topY}px; width:${w}px; transform: translate(-50%, calc(-100% - 8px));`;
  }

  // ---- Geometry (CSS px within the overlay) ----
  const PANELW = 432;
  const ml = $derived(geo.marginLeft ?? 90);
  const mt = $derived(geo.marginTop ?? 90);
  const cw = $derived(geo.clientW ?? 880);
  const chh = $derived(geo.clientH ?? 600);
  const monR = $derived(geo.monRight ?? ml + cw + 460);

  // Right rail sits just OUTSIDE the client: its cards dip a small sliver into the client's
  // right edge and extend rightward into the empty margin, so they don't cover client UI. If
  // the client hugs the monitor's right edge (no room outside), the rail dips in further so a
  // full-width card still fits on-screen.
  const RAIL_OVERLAP = 24; // px the rail overlaps INTO the client's right edge
  const CARD_MAXW = 332; // keep in sync with .card max-width
  const railLeft = $derived(
    Math.max(ml, Math.min(ml + cw - RAIL_OVERLAP, monR - 12 - CARD_MAXW)),
  );
  const railTop = $derived(mt + 58);
  // Summoned panel: docked to the right, monitor-clamped (it's user-summoned, so overlap is ok).
  const panelLeft = $derived(Math.max(ml, Math.min(ml + cw - PANELW, monR - 12 - PANELW)));

  // ---- Build-derived bits ----
  const b = $derived(app.build);
  // Locked champ, else the hovered (pick-intent) champ, else the loaded build — NOT
  // autoApply.lastChampion, so the rail clears on dodge.
  const champ = $derived(app.client.lockedChampion ?? app.client.hoveredChampion ?? b?.champion ?? null);
  // True while we're previewing a hovered champ the player hasn't locked yet (nothing applied).
  const isPreview = $derived(!app.client.lockedChampion && !!app.client.hoveredChampion);

  const coreItems = $derived.by(() => {
    const blocks = b?.itemBlocks ?? [];
    const core =
      blocks.find((bl) => /core/i.test(bl.title)) ??
      blocks.find((bl) => !/start|boot|trinket|elixir|prismatic/i.test(bl.title)) ??
      blocks[0];
    return (core?.items ?? []).slice(0, 5);
  });
  const skills = $derived((b?.skillPriority?.match(/[QWER]/g) ?? []).slice(0, 3));
  const champIcon = $derived.by(() => {
    const m = new Map(app.champions.map((c) => [c.slug, c.icon]));
    return (slug: string) => m.get(slug) ?? null;
  });
  const augIcon = augmentIcon;
  const TIER_RANK: Record<string, number> = { "S+": 0, S: 1, A: 2, B: 3, C: 4, D: 5 };
  const isArena = $derived(b?.mode === "arena");
  // Arena offers augments by rarity (silver→gold→prismatic across the rounds), so group the
  // champion's best by rarity rather than one flat list — that's the choice you actually face.
  const RARITY_ORDER = ["prismatic", "gold", "silver"] as const;
  const augmentTiers = $derived.by(() => {
    const g: Record<string, { id: number; slug: string; tier: string | null; rarity: string }[]> = {
      prismatic: [], gold: [], silver: [],
    };
    for (const a of b?.championAugments ?? []) (g[a.rarity] ??= []).push(a);
    for (const k of Object.keys(g))
      g[k].sort((x, y) => (TIER_RANK[x.tier ?? "D"] ?? 9) - (TIER_RANK[y.tier ?? "D"] ?? 9));
    return g;
  });
  // Arena is 2v2v2v2 — best duo partners directly influence who you (and your duo) pick.
  const duoSynergies = $derived(
    [...(b?.teamSynergies ?? [])]
      .filter((s) => s.winRate != null)
      .sort((x, y) => (y.winRate ?? 0) - (x.winRate ?? 0))
      .slice(0, 6),
  );
  const counters = $derived({
    weak: (b?.matchups.weakAgainst ?? []).slice(0, 4),
    strong: (b?.matchups.strongAgainst ?? []).slice(0, 4),
  });
  const styleLabel = $derived(b?.availableStyles.find((s) => s.param === app.style)?.label ?? "Recommended");
  // In Arena the LCU never surfaces our item set in the shop, so applying only moves runes &
  // spells — say so instead of implying the items imported.
  const applyText = $derived.by(() => {
    if (app.applyStatus.busy) return "Applying…";
    if (app.outOfSync) return isArena ? "Re-apply runes & spells" : `Re-apply · ${styleLabel}`;
    if (app.applyStatus.msg) return app.applyStatus.msg;
    if (isPreview) return isArena ? "Apply runes & spells" : `Apply · ${styleLabel}`;
    return "Applied";
  });

  // ---- Hit regions (Rust toggles click-through only over these) ----
  let logoEl = $state<HTMLElement>();
  let optionsEl = $state<HTMLElement>();
  let railEl = $state<HTMLElement>();
  let panelEl = $state<HTMLElement>();
  let gameEl = $state<HTMLElement>();
  async function reportHitRects() {
    await tick();
    requestAnimationFrame(() => {
      const rects: [number, number, number, number][] = [];
      const push = (el: Element | null | undefined) => {
        if (!el) return;
        const r = el.getBoundingClientRect();
        if (r.width && r.height) rects.push([r.left, r.top, r.width, r.height]);
      };
      if (context === "game") {
        // In-game: interactive ONLY while Tab is held (clicks pass through otherwise, even
        // over pinned modules). When held, every visible game-overlay card is clickable.
        if (tabHeld && gameEl) gameEl.querySelectorAll(".hit").forEach(push);
      } else {
        push(logoEl);
        if (optionsOpen) push(optionsEl);
        if (panelOpen) push(panelEl);
        // Per-card (cards are content-sized now) so the gaps between them stay click-through.
        if (showModules && railEl) railEl.querySelectorAll(".card").forEach(push);
      }
      setOverlayHitRects(rects);
    });
  }
  $effect(() => {
    void [context, tabHeld, scan, scanErr, scanning, pinnedAugments, railLeft, railTop, panelLeft, optionsOpen, showModules, panelOpen, opacity, app.build, app.client, app.applyStatus, app.outOfSync];
    reportHitRects();
  });

  onMount(() => {
    ensureLol();
    app.previewHover = true; // the overlay previews hovered champs, before lock-in
    app.init();
    const unsubs: Array<() => void> = [];
    onOverlayTarget((t) => (geo = t)).then((u) => unsubs.push(u));
    onOverlayInteract((a) => (tabHeld = a)).then((u) => unsubs.push(u));
    onOverlayScanRequest(() => runScan()).then((u) => unsubs.push(u));
    // Automatic detection — backend pushes scans as augment screens come and go.
    onAugmentScan((s) => {
      scan = s;
      if (s.present) scanErr = null;
    }).then((u) => unsubs.push(u));
    return () => unsubs.forEach((u) => u());
  });
</script>

<div class="stage" style="opacity:{opacity}">
  {#if context === "game"}
    <!-- ============ In-game overlay (CV augment helper) ============ -->
    <div class="game" bind:this={gameEl}>
      <!-- Augment chips — only cards whose name actually matched a known augment/item -->
      {#if scan?.present && scan.cards}
        {#each scan.cards.filter((c) => c.match) as c (c.slot)}
          {@const m = c.match}
          <div
            class="aug-chip"
            class:hit={pinnedAugments || tabHeld}
            class:dim={!(pinnedAugments || tabHeld)}
            style="{chipStyle(c.cardRect)} --rar:{RARITY_ACCENT[c.rarity] ?? '#c2ccd6'}"
          >
            <div class="chip-head">
              {#if m?.slug}<img class="chip-icon" src={augIcon(m.slug)} alt={m.name} />{/if}
              <div class="chip-name">
                <b>{m?.name ?? "—"}</b>
                <span class="chip-meta">
                  <i class="rar" style="color:{RARITY_ACCENT[c.rarity] ?? '#c2ccd6'}">{c.rarity}</i>
                  {#if m?.tier}<i class="tier" style="color:{tierColor(m.tier)}">{m.tier}</i>{/if}
                </span>
              </div>
            </div>
            {#if (pinnedAugments || tabHeld) && m?.desc}<div class="chip-desc">{m.desc}</div>{/if}
          </div>
        {/each}
      {/if}

      <!-- Status / control bar (top-center) -->
      <div class="g-bar hit" class:held={tabHeld}>
        <img class="g-logo" src="/lantern.png" alt="" />
        {#if debugMode}<span class="g-tag">DEBUG</span>{/if}
        {#if scanning}
          <span class="g-msg">Scanning…</span>
        {:else if scanErr}
          <span class="g-msg dimtext">{scanErr}</span>
        {:else if scan?.present}
          <span class="g-msg">{scan.cards?.filter((c) => c.match).length ?? 0} identified</span>
        {:else}
          <span class="g-msg dimtext">Watching for augments… <i class="g-sub">(F8 to force)</i></span>
        {/if}
        <button class="g-btn" onclick={() => runScan()} disabled={scanning}>Scan (F8)</button>
        <label class="g-pin"><input type="checkbox" bind:checked={pinnedAugments} /> Pin</label>
        {#if debugMode}<button class="g-btn off" onclick={() => setOverlayDebug(false)}>Exit debug</button>{/if}
        {#if !tabHeld}<span class="g-hint">hold Tab to click</span>{/if}
      </div>
    </div>
  {:else}
  <!-- Logo hub -->
  <button class="logo" bind:this={logoEl} style="left:{ml}px; top:{mt}px" onclick={() => (optionsOpen = !optionsOpen)} aria-label="Overlay options">
    <img src="/lantern.png" alt="LanternGG" draggable="false" />
    <span class="live" class:on={app.client.connected}></span>
  </button>

  {#if optionsOpen}
    <div class="options" bind:this={optionsEl} style="left:{ml + 30}px; top:{mt + 6}px">
      <div class="o-head">
        <span class="o-title">LanternGG</span>
        <span class="o-conn" class:on={app.client.connected}>{app.client.connected ? "Connected" : "No client"}</span>
      </div>
      {#if b}
        <button class="o-open hi" onclick={() => { panelOpen = !panelOpen; optionsOpen = false; }}>
          {panelOpen ? "Hide build details" : "Build details"}
        </button>
      {/if}
      <label class="o-row"><span>Modules</span><input type="checkbox" bind:checked={showModules} /></label>
      <label class="o-row"><span>Opacity</span><input type="range" min="0.5" max="1" step="0.05" bind:value={opacity} /></label>
      <button class="o-open" onclick={() => showMainWindow()}>Open companion</button>
    </div>
  {/if}

  <!-- Right rail of ambient modules: only when there's a champion to show -->
  {#if showModules && champ}
    <div class="rail" bind:this={railEl} style="left:{railLeft}px; top:{railTop}px">
      <!-- Build module — identity shows instantly, details fill in when the build loads -->
      <div class="card">
        <div class="m-head">
          {#if champ?.icon}<img class="portrait" src={champ.icon} alt={champ.name} />{/if}
          <div class="name-wrap">
            <b class="name">{champ?.name ?? b?.champion.name}</b>
            <span class="sub">
              {#if b?.tier}<i class="tier" style="color:{tierColor(b.tier)}">{b.tier}</i>{/if}
              {#if b?.winRate}<span>{b.winRate}% WR</span>{/if}
              {#if b?.pickRate}<span class="dim">· {b.pickRate}% PR</span>{/if}
              {#if !b}<span class="dim">{app.loading ? "Loading build…" : app.error ? "No build data yet" : "—"}</span>{/if}
            </span>
          </div>
          {#if b}<button class="expand" onclick={() => (panelOpen = !panelOpen)} title="Build details">⤢</button>{/if}
        </div>

        {#if b}
          {#if coreItems.length}
            <div class="items">
              {#each coreItems as id}<img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} />{/each}
            </div>
          {/if}

          <div class="strip">
            {#if b.runes}
              {@const k = lol.perkIcon(b.runes.selectedPerkIds[0])}
              {#if k}<img class="rune" src={k} alt="Keystone" />{/if}
              {@const sec = lol.styleIcon(b.runes.subStyleId)}
              {#if sec}<img class="rune sub" src={sec} alt="Secondary" />{/if}
            {/if}
            <div class="spells">
              {#each b.summonerSpells as sp}<img src={lol.spellView(sp).icon} alt={lol.spellView(sp).name} />{/each}
            </div>
            {#if skills.length}
              <div class="skills">
                {#each skills as s, i}<span style="color:{ABILITY_COLOR[s]}">{s}{#if i < skills.length - 1}<i class="gt">›</i>{/if}</span>{/each}
              </div>
            {/if}
          </div>

          {#if b.availableStyles.length > 1}
            <div class="styles">
              <button class="rec-style" class:on={app.style === "recommended"} onclick={() => app.setStyle("recommended")}>
                <span class="rs-label">Recommended</span>
                <span class="rs-stat">
                  {#if b.winRate}<b>{b.winRate}%</b>{/if}
                  {#if b.games}<i>{b.games} games</i>{/if}
                </span>
              </button>
              <div class="chips">
                {#each b.availableStyles.filter((s) => s.param !== "recommended") as s (s.param)}
                  <button class="chip" class:on={app.style === s.param} onclick={() => app.setStyle(s.param)}>{s.label}</button>
                {/each}
              </div>
            </div>
          {/if}

          <button class="apply" class:glow={(app.outOfSync || isPreview) && !app.applyStatus.busy} disabled={app.applyStatus.busy} onclick={() => app.applyCurrent()}>
            {applyText}
          </button>
          {#if isArena}<div class="note">Item sets can't be imported in Arena — shown for reference.</div>{/if}
        {/if}
      </div>

      {#if b}
        <!-- Counters (SR) / Augments + duo synergy (Arena) -->
        {#if isArena || b.mode === "mayhem"}
          <!-- Best augments grouped by the rarity tier they're offered at -->
          {#if RARITY_ORDER.some((r) => augmentTiers[r]?.length)}
            <div class="card">
              <div class="c-title">Best augments by rarity</div>
              {#each RARITY_ORDER as rar}
                {#if augmentTiers[rar]?.length}
                  <div class="arow">
                    <span class="rar-tag" style="color:{RARITY_ACCENT[rar]}">{rar}</span>
                    <div class="augs">
                      {#each augmentTiers[rar].slice(0, 4) as a}
                        <div class="aug" style="--rar:{RARITY_ACCENT[rar]}" title={a.slug}>
                          <img src={augIcon(a.slug)} alt={a.slug} />
                          {#if a.tier}<i class="t" style="color:{tierColor(a.tier)}">{a.tier}</i>{/if}
                        </div>
                      {/each}
                    </div>
                  </div>
                {/if}
              {/each}
            </div>
          {/if}

          <!-- Best duo partners — Arena only (2v2v2v2) -->
          {#if isArena && duoSynergies.length}
            <div class="card">
              <div class="c-title">Best duo partners</div>
              <div class="duos">
                {#each duoSynergies as s}
                  <div class="duo" title={s.slug}>
                    {#if champIcon(s.slug)}<img src={champIcon(s.slug)} alt={s.slug} />{/if}
                    <span class="wr">{s.winRate}%</span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        {:else if counters.weak.length || counters.strong.length}
          <div class="card">
            {#if counters.weak.length}
              <div class="c-row">
                <span class="c-title bad">Tough into</span>
                <div class="faces">
                  {#each counters.weak as m}{#if champIcon(m.slug)}<img src={champIcon(m.slug)} alt={m.slug} title={m.slug} />{/if}{/each}
                </div>
              </div>
            {/if}
            {#if counters.strong.length}
              <div class="c-row">
                <span class="c-title good">Strong into</span>
                <div class="faces">
                  {#each counters.strong as m}{#if champIcon(m.slug)}<img src={champIcon(m.slug)} alt={m.slug} title={m.slug} />{/if}{/each}
                </div>
              </div>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  {/if}

  <!-- Summoned full build panel -->
  {#if panelOpen && b}
    <div class="panel" bind:this={panelEl} style="left:{panelLeft}px; top:{mt + 8}px; height:{chh - 16}px; width:{PANELW}px">
      <div class="p-bar">
        <span class="p-title">Build details</span>
        <button class="p-x" onclick={() => (panelOpen = false)} aria-label="Close">✕</button>
      </div>
      <div class="p-scroll">
        {#if b.mode === "arena"}<ArenaView build={b} />{:else}<BuildView build={b} />{/if}
      </div>
    </div>
  {/if}
  {/if}
</div>

<style>
  :global(html), :global(body) { background: transparent !important; margin: 0; overflow: hidden; }
  .stage {
    position: fixed; inset: 0; color: #eef2f7; user-select: none;
    font-family: system-ui, "Segoe UI", sans-serif; -webkit-font-smoothing: antialiased;
  }

  /* Logo */
  .logo { position: absolute; transform: translate(-50%, -50%); width: 46px; height: 46px; padding: 0; background: none; border: none; cursor: pointer; line-height: 0; transition: transform 0.12s; }
  .logo:hover { transform: translate(-50%, -50%) scale(1.08); }
  .logo img { width: 46px; height: 46px; pointer-events: none; filter: drop-shadow(0 2px 6px rgba(0,0,0,0.7)); }
  .logo .live { position: absolute; right: 1px; bottom: 1px; width: 9px; height: 9px; border-radius: 50%; background: #5b6675; box-shadow: 0 0 0 2px rgba(6,9,13,0.85); }
  .logo .live.on { background: #2bd47e; box-shadow: 0 0 0 2px rgba(6,9,13,0.85), 0 0 7px rgba(43,212,126,0.8); }

  /* Options */
  .options { position: absolute; width: 200px; background: rgba(12,15,20,0.82); border: 1px solid rgba(255,255,255,0.08); border-radius: 12px; padding: 10px; box-shadow: 0 12px 34px rgba(0,0,0,0.5); backdrop-filter: blur(14px) saturate(1.2); display: flex; flex-direction: column; gap: 9px; }
  .o-head { display: flex; align-items: center; padding-bottom: 8px; border-bottom: 1px solid rgba(255,255,255,0.06); }
  .o-title { font-size: 12.5px; font-weight: 700; }
  .o-conn { margin-left: auto; font-size: 10px; color: #7f8a99; text-transform: uppercase; letter-spacing: 0.05em; }
  .o-conn.on { color: #2bd47e; }
  .o-row { display: flex; align-items: center; justify-content: space-between; font-size: 12px; color: #c5cdd9; }
  .o-row input[type="range"] { width: 104px; accent-color: #2bd47e; }
  .o-row input[type="checkbox"] { accent-color: #2bd47e; }
  .o-open { background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.09); color: #eef2f7; font-weight: 600; font-size: 12px; padding: 7px; border-radius: 8px; cursor: pointer; }
  .o-open:hover { background: rgba(255,255,255,0.12); }
  .o-open.hi { background: rgba(43,212,126,0.16); border-color: rgba(43,212,126,0.4); color: #9af0c4; }

  /* ===== In-game overlay (CV augment helper) ===== */
  .game { position: absolute; inset: 0; }
  .aug-chip { position: absolute; display: flex; flex-direction: column; gap: 6px; padding: 8px; border-radius: 10px; border: 1.5px solid var(--rar); background: rgba(8,11,16,0.86); box-shadow: 0 8px 24px rgba(0,0,0,0.5); backdrop-filter: blur(8px); overflow: hidden; transition: opacity 0.12s; }
  .aug-chip.dim { opacity: 0.85; }
  .chip-head { display: flex; align-items: center; gap: 8px; }
  .chip-icon { width: 34px; height: 34px; border-radius: 7px; border: 1px solid var(--rar); flex: none; }
  .chip-name { display: flex; flex-direction: column; min-width: 0; line-height: 1.2; }
  .chip-name b { font-size: 13px; font-weight: 700; }
  .chip-meta { display: flex; gap: 6px; font-size: 10px; }
  .chip-meta .rar { font-style: normal; text-transform: uppercase; font-weight: 700; letter-spacing: 0.04em; }
  .chip-meta .tier { font-style: normal; font-weight: 800; }
  .chip-desc { font-size: 11px; line-height: 1.35; color: #c5cdd9; max-height: 180px; overflow-y: auto; }

  .g-bar { position: absolute; top: 12px; left: 12px; display: flex; align-items: center; gap: 10px; padding: 7px 12px; border-radius: 11px; background: rgba(10,13,18,0.82); border: 1px solid rgba(255,255,255,0.08); box-shadow: 0 10px 30px rgba(0,0,0,0.45); backdrop-filter: blur(14px) saturate(1.2); }
  .g-bar.held { border-color: rgba(43,212,126,0.5); }
  .g-logo { width: 22px; height: 22px; }
  .g-msg { font-size: 12px; font-weight: 600; color: #eef2f7; }
  .g-msg.dimtext, .dimtext { color: #8c96a6; font-weight: 500; }
  .g-sub { font-style: normal; font-size: 10px; color: #6b7480; }
  .g-btn { background: rgba(43,212,126,0.16); border: 1px solid rgba(43,212,126,0.4); color: #9af0c4; font-weight: 700; font-size: 12px; padding: 6px 11px; border-radius: 8px; cursor: pointer; }
  .g-btn:disabled { opacity: 0.6; cursor: default; }
  .g-btn.off { background: rgba(255,120,120,0.14); border-color: rgba(255,120,120,0.4); color: #ffb0b0; }
  .g-tag { font-size: 10px; font-weight: 800; letter-spacing: 0.08em; color: #ffb84d; border: 1px solid rgba(255,184,77,0.5); border-radius: 6px; padding: 2px 6px; }
  .g-pin { display: flex; align-items: center; gap: 5px; font-size: 11px; color: #c5cdd9; }
  .g-pin input { accent-color: #2bd47e; }
  .g-hint { font-size: 10px; color: #7f8a99; font-style: italic; }

  /* Rail + cards (content-sized, left-anchored just inside the client edge, growing outward) */
  .rail { position: absolute; display: flex; flex-direction: column; align-items: flex-start; gap: 10px; }
  .card { width: fit-content; max-width: 332px; background: rgba(10,13,18,0.82); border: 1px solid rgba(255,255,255,0.07); border-radius: 12px; padding: 11px; box-shadow: 0 10px 30px rgba(0,0,0,0.45); backdrop-filter: blur(14px) saturate(1.2); }

  .m-head { display: flex; align-items: center; gap: 9px; }
  .portrait { width: 34px; height: 34px; border-radius: 8px; border: 1px solid rgba(43,212,126,0.4); }
  .name-wrap { display: flex; flex-direction: column; min-width: 0; line-height: 1.25; }
  .name { font-size: 14px; font-weight: 700; }
  .sub { display: flex; align-items: center; gap: 5px; font-size: 11px; color: #aeb7c4; }
  .sub .tier { font-style: normal; font-weight: 800; }
  .sub .dim { color: #7f8a99; }
  .expand { margin-left: auto; background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.08); color: #c5cdd9; width: 24px; height: 24px; border-radius: 6px; font-size: 13px; cursor: pointer; }
  .expand:hover { background: rgba(255,255,255,0.12); }

  .items { display: flex; gap: 5px; margin-top: 10px; }
  .items img { width: 36px; height: 36px; border-radius: 7px; border: 1px solid rgba(255,255,255,0.08); background: #0a0d12; }

  .strip { display: flex; align-items: center; gap: 8px; margin-top: 10px; }
  .rune { width: 28px; height: 28px; border-radius: 50%; background: #11151c; padding: 2px; }
  .rune.sub { width: 22px; height: 22px; }
  .spells { display: flex; gap: 4px; }
  .spells img { width: 26px; height: 26px; border-radius: 6px; }
  .skills { margin-left: auto; display: flex; align-items: center; gap: 3px; font-size: 13px; font-weight: 800; }
  .skills .gt { font-style: normal; color: #5b6675; margin-left: 3px; font-weight: 500; }

  .styles { margin-top: 11px; display: flex; flex-direction: column; gap: 7px; }
  .rec-style { display: flex; align-items: center; justify-content: space-between; gap: 8px; width: 100%; padding: 7px 11px; border-radius: 9px; background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.1); cursor: pointer; }
  .rec-style:hover { background: rgba(255,255,255,0.09); }
  .rec-style.on { background: rgba(43,212,126,0.15); border-color: rgba(43,212,126,0.45); }
  .rs-label { font-size: 12.5px; font-weight: 700; color: #eef2f7; }
  .rs-stat { display: flex; align-items: center; gap: 7px; font-size: 11px; }
  .rs-stat b { color: #2bd47e; font-weight: 700; }
  .rs-stat i { color: #8a93a0; font-style: normal; }
  .chips { display: flex; flex-wrap: wrap; gap: 5px; }
  .chip { font-size: 11px; font-weight: 600; color: #aeb7c4; background: rgba(255,255,255,0.04); border: 1px solid rgba(255,255,255,0.08); border-radius: 7px; padding: 4px 9px; cursor: pointer; }
  .chip:hover { background: rgba(255,255,255,0.1); }
  .chip.on { color: #06120c; background: #2bd47e; border-color: #2bd47e; }

  .apply { width: 100%; margin-top: 11px; background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.1); color: #eef2f7; font-weight: 700; font-size: 12.5px; padding: 9px; border-radius: 9px; cursor: pointer; transition: box-shadow 0.2s, transform 0.12s; }
  .apply:disabled { opacity: 0.6; cursor: default; }
  .apply.glow { background: #2bd47e; color: #06120c; border-color: #2bd47e; animation: beg 1.3s ease-in-out infinite; }
  @keyframes beg { 0%,100% { box-shadow: 0 0 0 0 rgba(43,212,126,0); transform: scale(1); } 50% { box-shadow: 0 0 16px 2px rgba(43,212,126,0.5); transform: scale(1.02); } }

  .c-title { font-size: 10px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em; color: #8c96a6; }
  .c-title.bad { color: #ff8a8a; }
  .c-title.good { color: #2bd47e; }
  .c-row { display: flex; align-items: center; gap: 9px; }
  .c-row + .c-row { margin-top: 9px; }
  .faces { display: flex; gap: 4px; margin-left: auto; }
  .faces img { width: 26px; height: 26px; border-radius: 6px; border: 1px solid rgba(255,255,255,0.1); }
  .augs { display: flex; gap: 6px; flex-wrap: wrap; }
  .aug { position: relative; }
  .aug img { width: 36px; height: 36px; border-radius: 8px; border: 1.5px solid var(--rar); background: #0a0d12; }
  .aug .t { position: absolute; right: -3px; bottom: -4px; font-style: normal; font-size: 10px; font-weight: 800; background: #0a0d12; border-radius: 4px; padding: 0 3px; }

  /* Augments grouped by rarity */
  .arow { display: flex; align-items: center; gap: 9px; margin-top: 9px; }
  .rar-tag { width: 58px; flex: none; font-size: 9.5px; font-weight: 800; text-transform: uppercase; letter-spacing: 0.05em; }

  /* Duo partners (Arena) */
  .duos { display: flex; gap: 8px; margin-top: 9px; flex-wrap: wrap; }
  .duo { display: flex; flex-direction: column; align-items: center; gap: 3px; }
  .duo img { width: 34px; height: 34px; border-radius: 7px; border: 1px solid rgba(43,212,126,0.35); }
  .duo .wr { font-size: 10px; font-weight: 700; color: #2bd47e; }

  /* Arena reference note under Apply */
  .note { margin-top: 7px; font-size: 10px; line-height: 1.35; color: #8c96a6; }

  /* Summoned panel */
  .panel { position: absolute; background: rgba(7,9,11,0.94); border: 1px solid rgba(255,255,255,0.09); border-radius: 14px; box-shadow: 0 18px 48px rgba(0,0,0,0.6); backdrop-filter: blur(16px); display: flex; flex-direction: column; overflow: hidden; }
  .p-bar { display: flex; align-items: center; padding: 10px 12px; border-bottom: 1px solid rgba(255,255,255,0.07); }
  .p-title { font-size: 12.5px; font-weight: 700; }
  .p-x { margin-left: auto; background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.1); color: #c5cdd9; width: 24px; height: 24px; border-radius: 6px; cursor: pointer; font-size: 11px; }
  .p-x:hover { background: rgba(255,255,255,0.14); }
  .p-scroll { flex: 1; overflow-y: auto; padding: 14px; }
</style>
