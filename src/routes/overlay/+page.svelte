<script lang="ts">
  import { onMount, tick } from "svelte";
  import PlayerCards from '$lib/components/PlayerCards.svelte';
  import {PlayerCardsState} from '$lib/player-cards/state.svelte';
  import {getPlayerCardsSnapshot,onPlayerCardsSnapshot} from '$lib/tauri';
  import type {CardSnapshot} from '$lib/player-cards/types';
  const rosterCards = new PlayerCardsState();
  let gameTab = $state<'players'|'build'>('players');
  import {OverlayRosterPolicy} from '$lib/player-cards/overlay-policy';
  const rosterPolicy=new OverlayRosterPolicy();
  $effect(()=>{const next=rosterPolicy.update(rosterCards.roster);if(next)gameTab=next;});
  import { app } from "$lib/state.svelte";
  import { ensureLol, lol } from "$lib/lol.svelte";
  import {
    onOverlayTarget,
    onOverlayInteract,
    onOverlayScanRequest,
    onOverlayChampion,
    getBuild,
    getClientState,
    getAugments,
    scanAugments,
    onAugmentScan,
    setOverlayHitRects,
    setOverlayDebug,
    overlayHeartbeat,
    showMainWindow,
    getOverlayLayout,
    setOverlayLayout,
    type OverlayTarget,
    type AugmentScan,
  } from "$lib/tauri";
  import { log } from "$lib/log";
  import type { Build, Mode } from "$lib/types";
  import { tierColor, modeFromQueue, ABILITY_COLOR, RARITY_ACCENT } from "$lib/ui";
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

  // The champion being played (in-game: from the Live Client API; debug: a test champion). Drives
  // the Tab-hold build view and champion-aware augment ranking.
  let gameBuild = $state<Build | null>(null);
  let gameSlug: string | null = null;
  let gameStyle = $state("recommended"); // which build style the in-game view shows
  // Homeserver mode for the live game, mapped from the detected queue (CHERRY→arena, KIWI→mayhem,
  // ARAM→aram, ...). Debug mode has no queue - keep the historical Arena default there.
  const gameMode = $derived<Mode>(app.client.queueMode ? modeFromQueue(app.client.queueMode) : "arena");
  let gameFetchedMode: Mode | null = null; // mode the current gameBuild was fetched with
  // Fetch the played champion's build for the detected mode (drives the Tab-hold view + augment
  // ranking). Shared by the overlay-champion event, the on-mount snapshot seed, and the in-game
  // style chips.
  async function loadGameChampion(slug: string | null, style?: string) {
    const slugChanged = slug !== gameSlug;
    gameSlug = slug;
    if (style !== undefined) gameStyle = style;
    else if (slugChanged) gameStyle = "recommended"; // new champion → reset to recommended
    if (!slug) {
      gameBuild = null;
      gameFetchedMode = null;
      return;
    }
    try {
      gameFetchedMode = gameMode;
      gameBuild = await getBuild({
        champion: slug,
        mode: gameFetchedMode,
        style: gameStyle === "recommended" ? null : gameStyle,
      });
    } catch {
      gameBuild = null;
    }
  }
  // Refetch when the detected mode arrives or changes - the overlay-champion event can land
  // before the client-state snapshot carries the queue, so the first fetch may have used the
  // Arena fallback for a non-Arena game.
  $effect(() => {
    const m = gameMode;
    if (gameSlug && m !== gameFetchedMode) loadGameChampion(gameSlug, gameStyle);
  });
  function setGameStyle(style: string) {
    if (style === gameStyle || !gameSlug) return;
    loadGameChampion(gameSlug, style);
  }
  // Keep the in-game build synced to the LIVE detected champion from the client-state stream - not
  // only the one-shot overlay-champion event + mount seed. The overlay can subscribe AFTER that
  // event fired (app or overlay webview started mid-game), which left it stuck on "build modules
  // appear once your champion is detected" all game even though the standalone app already had the
  // champion. Mirrors how the standalone follows ingameChampion. Loads on a real change only;
  // game-end clearing stays with the overlay-champion event so debug mode's test champ isn't wiped.
  $effect(() => {
    const slug = app.client.ingameChampion?.slug ?? null;
    if (slug && slug !== gameSlug) loadGameChampion(slug);
  });
  // Champion-specific augment tiers: the full augmentTable when the dataset carries it
  // (~20 entries), else the 3-per-rarity championAugments strip.
  const gbChampAugs = $derived(
    gameBuild?.augmentTable?.length ? gameBuild.augmentTable : (gameBuild?.championAugments ?? []),
  );
  // slug -> this champion's tier for that augment
  const champAug = $derived.by(() => {
    const m = new Map<string, string | null>();
    for (const a of gbChampAugs) m.set(a.slug, a.tier);
    return m;
  });
  // Champion-specific tier when we know the champ, else the augment's generic pool tier.
  // `specific` is surfaced in the UI - a generic tier is a much weaker recommendation and
  // must never masquerade as a champion-specific one.
  function augTierInfo(
    slug: string | null | undefined,
    generic: string | null | undefined,
  ): { tier: string | null; specific: boolean } {
    if (slug && champAug.has(slug)) return { tier: champAug.get(slug) ?? null, specific: true };
    return { tier: generic ?? null, specific: false };
  }
  // ---- Prismatic item quality (champion-specific) ----
  // Arena prismatic items carry no win-rate field - the only signal in the data is their order in
  // this champion's "Prismatic Items" block (best first), with a "Best Prismatic Items" cut. We
  // bucket that rank into S/A/B/C so the in-game chips show "how good", not just "what". (A literal
  // win-rate % would need the homeserver to add a per-item field; the build contract is ids only.)
  const prismaticTiers = $derived.by(() => {
    const map = new Map<number, { tier: string; rank: number; total: number; best: boolean }>();
    const blocks = gameBuild?.itemBlocks ?? [];
    const full =
      blocks.find((b) => /prismatic/i.test(b.title) && !/best/i.test(b.title))?.items ??
      blocks.find((b) => /prismatic/i.test(b.title))?.items ?? [];
    if (!full.length) return map;
    const bestBlock = blocks.find((b) => /best/i.test(b.title) && /prismatic/i.test(b.title))?.items;
    const best = new Set(bestBlock ?? full.slice(0, Math.ceil(full.length * 0.25)));
    const total = full.length;
    full.forEach((id, i) => {
      const p = i / total; // 0 = top of the list
      const tier = p < 0.08 ? "S" : p < 0.25 ? "A" : p < 0.55 ? "B" : "C";
      map.set(id, { tier, rank: i + 1, total, best: best.has(id) });
    });
    return map;
  });
  const itemRank = (id: number | null | undefined) =>
    id != null ? (prismaticTiers.get(id) ?? null) : null;
  // Champion-aware tier + specificity for any card - augment tier if it's an augment, else the
  // prismatic rank tier (which is champion-specific by construction, it comes from the build).
  const cardInfo = (m: any): { tier: string | null; specific: boolean } => {
    if (m?.slug) return augTierInfo(m.slug, m.tier);
    const ir = itemRank(m?.id);
    return { tier: ir?.tier ?? null, specific: ir != null };
  };

  // The detected card with the best pick = lowest tier; for items, finer rank breaks ties.
  const bestSlot = $derived.by(() => {
    let slot = -1;
    let score = Infinity;
    for (const c of scan?.cards ?? []) {
      if (!c.match) continue;
      const tr = TIER_RANK[cardInfo(c.match).tier ?? "D"] ?? 9;
      const sub = (itemRank(c.match.id)?.rank ?? 50) * 0.01; // tie-break: better-ranked item wins
      const s = tr + sub;
      if (s < score) {
        score = s;
        slot = c.slot;
      }
    }
    return slot;
  });
  // True when every ranked chip on screen is running on generic pool tiers (no champion data).
  const chipsAllGeneric = $derived.by(() => {
    const ranked = (scan?.cards ?? []).filter((c) => c.match && cardInfo(c.match).tier);
    return ranked.length > 0 && ranked.every((c) => !cardInfo(c.match).specific);
  });

  // ---- In-game build, split into separate DRAGGABLE modules ----
  // Each module is toggled on/off via chips at the bottom (only while Tab is held). All off by
  // default; an off module isn't rendered at all, so it costs nothing.
  type Pos = { x: number; y: number };
  let modulePos = $state<Record<string, Pos>>({});
  let enabledMods = $state<Set<string>>(new Set());
  let augTab = $state<"prismatic" | "gold" | "silver">("prismatic"); // augments module tab
  // The mode's global augment dictionary (arena and mayhem are separate namespaces): display
  // names for slug-only entries, and the generic tier pool the module falls back to when the
  // build has no champion-specific augment data.
  let augDict = $state<{ id: number; slug: string; name: string; tier: string | null; rarity: string }[]>([]);
  let augName = $state<Map<string, string>>(new Map());
  let augDictMode: string | null = null;
  $effect(() => {
    const m = gameMode === "mayhem" ? "mayhem" : "arena";
    if (m === augDictMode) return;
    augDictMode = m;
    getAugments(m)
      .then((list) => {
        augDict = list as typeof augDict;
        augName = new Map(augDict.map((a) => [a.slug, a.name]));
      })
      .catch(() => {});
  });
  // Display name for an augment slug: the build entry's own scraped name first (the only source
  // for mayhem slugs on older dictionaries), then the dictionary, then the raw slug.
  const augLabel = $derived.by(() => {
    const own = new Map<string, string>();
    for (const a of gbChampAugs) if (a.name) own.set(a.slug, a.name);
    return (slug: string) => own.get(slug) ?? augName.get(slug) ?? slug;
  });
  // Persist pinned modules + positions through the Rust store (synchronous disk write) so the layout
  // survives a crash or fast quit - WebView localStorage flushed lazily and dropped recent writes.
  function persistLayout() {
    setOverlayLayout({ modulePos, modulesOn: [...enabledMods] }).catch(() => {});
  }

  const gbBlock = (title: string) =>
    gameBuild?.itemBlocks.find((bl) => bl.title === title)?.items ?? [];
  const gbCore = $derived(gbBlock("Core Items"));
  const gbBoots = $derived(gbBlock("Boots"));
  const gbSituational = $derived(gbBlock("Slot Options"));
  const gbPrismatics = $derived(gbBlock("Prismatic Items"));
  const gbSkills = $derived((gameBuild?.skillPriority?.match(/[QWER]/g) ?? []).slice(0, 3));
  // Per-round item choices (Arena offers item options each round).
  const gbRounds = $derived(
    (gameBuild?.itemBlocks ?? [])
      .filter((bl) => /^Round \d/.test(bl.title))
      .map((bl) => ({ title: bl.title.replace(" Options", ""), items: bl.items })),
  );
  const gbAugTiers = $derived.by(() => {
    const g: Record<string, { slug: string; tier: string | null; rarity: string }[]> = {
      prismatic: [], gold: [], silver: [],
    };
    for (const a of gbChampAugs) (g[a.rarity] ??= []).push(a);
    for (const k of Object.keys(g))
      g[k].sort((x, y) => (TIER_RANK[x.tier ?? "D"] ?? 9) - (TIER_RANK[y.tier ?? "D"] ?? 9));
    return g;
  });
  // Generic pool tiers from the dictionary - the augments module's clearly-labeled fallback
  // when the build carries no champion-specific augment data.
  const genericAugTiers = $derived.by(() => {
    const g: Record<string, { slug: string; tier: string | null; rarity: string }[]> = {
      prismatic: [], gold: [], silver: [],
    };
    for (const a of augDict) (g[a.rarity] ??= []).push({ slug: a.slug, tier: a.tier, rarity: a.rarity });
    for (const k of Object.keys(g))
      g[k].sort((x, y) => (TIER_RANK[x.tier ?? "D"] ?? 9) - (TIER_RANK[y.tier ?? "D"] ?? 9));
    return g;
  });
  const AUG_RARITIES = ["prismatic", "gold", "silver"] as const;
  // The augments module runs champion-specific when possible, generic (labeled) otherwise.
  const augModGeneric = $derived(!AUG_RARITIES.some((r) => gbAugTiers[r]?.length));
  const augModTiers = $derived(augModGeneric ? genericAugTiers : gbAugTiers);
  // Rune/spell alternatives for the runes module (first entry = the recommended one already shown).
  const gbRuneAlts = $derived(
    (gameBuild?.runeOptions ?? []).slice(1).filter((o) => o.keystoneId).slice(0, 3),
  );
  const gbSpellAlts = $derived(
    (gameBuild?.spellOptions ?? []).slice(1).filter((o) => o.spells?.length).slice(0, 3),
  );
  // slug -> rank within its rarity (best tier first, matching gbAugTiers), so augment chips can
  // show "#N" just like the prismatic items do.
  const augRankBySlug = $derived.by(() => {
    const m = new Map<string, { rank: number; total: number }>();
    for (const rar of Object.keys(gbAugTiers)) {
      const list = gbAugTiers[rar];
      list.forEach((a, i) => m.set(a.slug, { rank: i + 1, total: list.length }));
    }
    return m;
  });
  // Unified "#N of M" rank for a detected card: prismatic-item rank if it's an item, else the
  // augment's rank within its rarity.
  const cardRank = (m: any): { rank: number; total: number } | null =>
    itemRank(m?.id) ?? (m?.slug ? (augRankBySlug.get(m.slug) ?? null) : null);

  // Which modules have content to show (each is its own draggable card).
  const buildModules = $derived.by(() => {
    if (!gameBuild) return [] as { id: string; title: string }[];
    const mods = [{ id: "champ", title: gameBuild.champion.name }];
    if (AUG_RARITIES.some((r) => augModTiers[r]?.length))
      mods.push({ id: "augments", title: augModGeneric ? "Augments · generic" : "Augments" });
    if (gbCore.length || gbBoots.length || gbSituational.length) mods.push({ id: "items", title: "Items" });
    if (gbPrismatics.length) mods.push({ id: "prismatics", title: "Prismatic Items" });
    if (gameBuild.runes || gameBuild.summonerSpells.length) mods.push({ id: "runes", title: "Runes & Spells" });
    return mods;
  });

  // Default layout: two side columns (so modules don't cover the augment cards), each stacked
  // top-down by the rendered height of the modules above it. A module the user has dragged is
  // out of the stack; the rest close up beneath it.
  const COLS: Record<"left" | "right", string[]> = {
    left: ["champ", "augments"],
    right: ["items", "prismatics", "runes"],
  };
  const MOD_W = 290; // keep in sync with .g-mod max-width
  let modH = $state<Record<string, number>>({});
  function defaultPos(id: string): Pos {
    const w = geo.clientW ?? 1280;
    const col: "left" | "right" = COLS.left.includes(id) ? "left" : "right";
    const x = col === "left" ? 20 : Math.max(20, w - MOD_W - 20);
    let y = 80;
    for (const other of COLS[col]) {
      if (other === id) break;
      if (enabledMods.has(other) && !modulePos[other]) y += (modH[other] ?? 0) + 12;
    }
    return { x, y };
  }
  // Clamp a stored/default position so the module always stays on-screen.
  function posOf(id: string): Pos {
    const p = modulePos[id] ?? defaultPos(id);
    const w = geo.clientW ?? 1280;
    const h = geo.clientH ?? 720;
    return { x: Math.max(0, Math.min(p.x, w - 90)), y: Math.max(0, Math.min(p.y, h - 44)) };
  }

  let drag = $state<{ id: string; dx: number; dy: number } | null>(null);
  function startDrag(id: string, e: PointerEvent) {
    e.preventDefault();
    const p = posOf(id);
    drag = { id, dx: e.clientX - p.x, dy: e.clientY - p.y };
  }
  function moveDrag(e: PointerEvent) {
    if (!drag) return;
    modulePos = { ...modulePos, [drag.id]: { x: e.clientX - drag.dx, y: e.clientY - drag.dy } };
  }
  function endDrag() {
    if (!drag) return;
    drag = null;
    persistLayout();
  }
  function toggleMod(id: string) {
    const s = new Set(enabledMods);
    if (s.has(id)) s.delete(id); else s.add(id);
    enabledMods = s;
    persistLayout();
  }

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
  // Anchor the chip ABOVE the card (centered on it), so it never covers the card - covering it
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
  // Locked champ, else the hovered (pick-intent) champ, else the loaded build - NOT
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
  // champion's best by rarity rather than one flat list - that's the choice you actually face.
  const RARITY_ORDER = ["prismatic", "gold", "silver"] as const;
  const augmentTiers = $derived.by(() => {
    const g: Record<string, { id: number; slug: string; name?: string | null; tier: string | null; rarity: string }[]> = {
      prismatic: [], gold: [], silver: [],
    };
    const src = b?.augmentTable?.length ? b.augmentTable : (b?.championAugments ?? []);
    for (const a of src) (g[a.rarity] ??= []).push(a);
    for (const k of Object.keys(g))
      g[k].sort((x, y) => (TIER_RANK[x.tier ?? "D"] ?? 9) - (TIER_RANK[y.tier ?? "D"] ?? 9));
    return g;
  });
  // Arena is 2v2v2v2 - best duo partners directly influence who you (and your duo) pick.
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
  // spells - say so instead of implying the items imported.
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
        // In-game: augment chips are never interactive (they sit above the cards and must let
        // clicks reach the game). Only the Tab-hold panel + HUD become clickable, and only while
        // Tab is held - pinned modules stay visible but click-through until then.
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
    void [gameTab, rosterCards.roster, context, tabHeld, scan, scanErr, scanning, gameBuild, buildModules, modulePos, enabledMods, drag, railLeft, railTop, panelLeft, optionsOpen, showModules, panelOpen, opacity, app.build, app.client, app.applyStatus, app.outOfSync];
    reportHitRects();
  });

  // ---- Freeze diagnostics (the "overlay frozen in game" report) ----
  // Heartbeats + event receipts go to the per-run Rust log, so it shows which layer died:
  // beats stop entirely = renderer suspended; beats continue with raf=0 = compositor/visibility
  // throttled (vis flips to "hidden" = Chromium occlusion despite the disable flags); beats
  // healthy but no "tab"/"scan" receipt lines = the Rust→page event path is broken.
  let rafCount = 0;
  let timerCount = 0;
  function startDiagnostics(): () => void {
    // One rAF probe per heartbeat instead of a permanent rAF loop: a loop keeps this full-screen
    // transparent webview producing BeginFrames at display rate for the whole match (renderer +
    // GPU process + host wakeups) just to feed a diagnostic counter. raf=1 still means "rAF is
    // alive", raf=0 still means "throttled/suspended".
    let rafId = 0;
    const probeRaf = () => {
      rafId = requestAnimationFrame(() => {
        rafCount++;
      });
    };
    probeRaf();
    const timerId = setInterval(() => timerCount++, 500);
    let lastRaf = 0, lastTimer = 0, lastBeat = performance.now();
    const beat = () => {
      // Every beat is SENT, unbatched, on its own command (Rust needs a fresh last-beat time for
      // the stall detector; it throttles idle logging itself) - page-side skipping caused a false
      // STALL on game entry, and buffering would reintroduce the same drift.
      const now = performance.now();
      overlayHeartbeat(
        `raf=${rafCount - lastRaf} timer=${timerCount - lastTimer} dt=${Math.round(now - lastBeat)}ms vis=${document.visibilityState} ctx=${context}`,
      );
      lastRaf = rafCount;
      lastTimer = timerCount;
      lastBeat = now;
      probeRaf();
    };
    const hbId = setInterval(beat, 3000);
    const lifeEvents = ["visibilitychange", "freeze", "resume", "pagehide", "pageshow"];
    const onLife = (e: Event) =>
      log.info("overlay", `lifecycle ${e.type} vis=${document.visibilityState}`);
    for (const ev of lifeEvents) document.addEventListener(ev, onLife);
    log.info("overlay", `page mounted vis=${document.visibilityState}`);
    return () => {
      cancelAnimationFrame(rafId);
      clearInterval(timerId);
      clearInterval(hbId);
      for (const ev of lifeEvents) document.removeEventListener(ev, onLife);
    };
  }

  onMount(() => {
    ensureLol();
    app.previewHover = true; // the overlay previews hovered champs, before lock-in
    app.init();
    // (The augment dictionary loads via the mode-tracking $effect - arena/mayhem namespaces.)
    // Restore pinned modules + positions from the durable Rust store.
    getOverlayLayout()
      .then((l) => {
        modulePos = l.modulePos ?? {};
        enabledMods = new Set(l.modulesOn ?? []);
      })
      .catch(() => {});
    window.addEventListener("pointermove", moveDrag);
    window.addEventListener("pointerup", endDrag);
    // Hold-to-interact is driven by the Rust keyboard hook, so Tab must NOT do browser focus
    // navigation inside the overlay (it cycles the chips/buttons and fights the interaction).
    const blockTab = (e: KeyboardEvent) => {
      if (e.key === "Tab") e.preventDefault();
    };
    window.addEventListener("keydown", blockTab);
    const unsubs: Array<() => void> = [
      () => window.removeEventListener("pointermove", moveDrag),
      () => window.removeEventListener("pointerup", endDrag),
      () => window.removeEventListener("keydown", blockTab),
      startDiagnostics(),
    ];
    // Log context/present transitions only (overlay-target fires every tracker tick).
    let lastGeoKey = "";
    let snapshotRevision = 0, disposed = false;
    const receiveCards = (snapshot:CardSnapshot|null) => {
      if(disposed || !snapshot || snapshot.revision <= snapshotRevision) return;
      snapshotRevision = snapshot.revision;
      Object.assign(rosterCards,snapshot.data);
    };
    unsubs.push(()=>{disposed=true});
    onPlayerCardsSnapshot(receiveCards).then(u=>{
      if(disposed){u();return;}
      unsubs.push(u);
      void getPlayerCardsSnapshot().then(receiveCards).catch(()=>{});
    }).catch(()=>{});
    onOverlayTarget((t) => {
      geo = t;
      const k = `${t.present} ${t.context ?? "-"}`;
      if (k !== lastGeoKey) {
        lastGeoKey = k;
        log.info("overlay", `target present=${t.present} ctx=${t.context ?? "-"}`);
      }
    }).then((u) => unsubs.push(u));
    onOverlayInteract((a) => {
      // Receipt lines: emit-without-receipt is how we told "Rust never sent it" apart from
      // "the page never got it" when Tab-hold died on one machine (it was UIPI).
      log.info("overlay", `tab held=${a}`);
      tabHeld = a;
    }).then((u) => unsubs.push(u));
    onOverlayScanRequest(() => {
      log.info("overlay", "scan requested (F8)");
      runScan();
    }).then((u) => unsubs.push(u));
    // Automatic detection - backend pushes scans as augment screens come and go.
    onAugmentScan((s) => {
      log.debug("overlay", `scan received present=${s.present} cards=${s.cards?.length ?? 0}`);
      scan = s;
      if (s.present) scanErr = null;
    }).then((u) => unsubs.push(u));
    // The champion being played → fetch its build (in the detected mode) for the Tab-hold view +
    // augment ranking.
    onOverlayChampion(loadGameChampion).then((u) => unsubs.push(u));
    // Seed from the client-state snapshot too, in case the one-shot overlay-champion event fired
    // before this webview subscribed (e.g. the app was started mid-game) - otherwise the in-game
    // build/augment ranking would stay empty until the next game.
    getClientState()
      .then((s) => {
        if (!gameBuild && s?.ingameChampion?.slug) loadGameChampion(s.ingameChampion.slug);
      })
      .catch(() => {});
    return () => unsubs.forEach((u) => u());
  });
</script>

<div class="stage" style="opacity:{opacity}">
  <!-- Render only when docked to a target (in a game, or the client). Nothing on the desktop. -->
  {#if geo.present}
  {#if context === "game"}
    <!-- ============ In-game overlay ============ -->
    <div class="game" bind:this={gameEl}>
      <!-- Occluder: one near-invisible opaque pixel. Belt-and-suspenders alongside the app-side
           fullscreen-opt disable - having any non-transparent content on top of the game gives DWM
           a reason to keep compositing, discouraging Independent Flip from hiding the overlay. -->
      <div class="occluder" aria-hidden="true"></div>
      <!-- Augment chips above each detected card (info only - never block the card) -->
      {#if scan?.present && scan.cards}
        {#each scan.cards.filter((c) => c.match) as c (c.slot)}
          {@const m = c.match}
          {@const ci = cardInfo(m)}
          {@const rk = cardRank(m)}
          <div
            class="aug-chip"
            class:best={c.slot === bestSlot}
            class:generic={ci.tier != null && !ci.specific}
            style="{chipStyle(c.cardRect)} --rar:{RARITY_ACCENT[c.rarity] ?? '#c2ccd6'}"
          >
            {#if c.slot === bestSlot}
              <div class="chip-best">★ Best choice{chipsAllGeneric ? " · generic" : ""}</div>
            {/if}
            <div class="chip-head">
              {#if m?.slug}<img class="chip-icon" src={augIcon(m.slug)} alt={m.name} />{/if}
              <div class="chip-name">
                <b>{m?.name ?? "-"}</b>
                <span class="chip-meta">
                  <i class="rar" style="color:{RARITY_ACCENT[c.rarity] ?? '#c2ccd6'}">{c.rarity}</i>
                  {#if ci.tier}<i class="tier" style="color:{tierColor(ci.tier)}">{ci.tier}</i>{/if}
                  {#if rk}<i class="rank" title="ranked #{rk.rank} of {rk.total} for this champion">#{rk.rank}</i>{/if}
                  {#if ci.tier && !ci.specific}<i class="gen" title="Tier from the mode-wide augment pool - no champion-specific data for this augment. Less reliable than a champion tier.">generic</i>{/if}
                </span>
              </div>
            </div>
          </div>
        {/each}
      {/if}

      <!-- Build modules - toggled on via the bottom chips, shown only while Tab is held (so a
           hidden/off module renders nothing and costs nothing). Drag by the header. -->
      {#if tabHeld}
        {#if gameTab === 'players'}
          <div class="roster-overlay hit"><PlayerCards cards={rosterCards} connect={false} overlay={true}/></div>
        {:else}
        {#each buildModules as mod (mod.id)}
          {#if enabledMods.has(mod.id)}
            {@const p = posOf(mod.id)}
            <div class="g-mod hit" class:dragging={drag?.id === mod.id}
                 bind:clientHeight={modH[mod.id]}
                 style="left:{(geo.marginLeft ?? 0) + p.x}px; top:{(geo.marginTop ?? 0) + p.y}px">
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="gm-head" onpointerdown={(e) => startDrag(mod.id, e)}>
                <span class="gm-grip">⠿</span>
                <span class="gm-title">{mod.title}</span>
                {#if mod.id === "champ" && gameBuild?.tier}
                  <i class="gm-tier" style="color:{tierColor(gameBuild.tier)}">{gameBuild.tier}</i>
                {/if}
              </div>
              <div class="gm-body">
              {#if mod.id === "champ"}
                <div class="gm-champ">
                  {#if gameBuild?.champion.icon}<img class="gm-por" src={gameBuild.champion.icon} alt="" />{/if}
                  <div class="gm-cstat">
                    {#if gameBuild?.winRate}<span><b>{gameBuild.winRate}%</b> WR</span>{/if}
                    {#if gameBuild?.pickRate}<span class="dim">{gameBuild.pickRate}% PR</span>{/if}
                    {#if gbSkills.length}<span class="gm-skills">{#each gbSkills as s, i}<i style="color:{ABILITY_COLOR[s]}">{s}</i>{#if i < gbSkills.length - 1}<em>›</em>{/if}{/each}</span>{/if}
                  </div>
                </div>
              {:else if mod.id === "augments"}
                {#if augModGeneric}
                  <div class="aug-gen-note" title="The dataset has no champion-specific augment tiers for this build - these are the mode-wide pool tiers, which ignore your champion entirely.">
                    Mode-wide tiers - no {gameBuild?.champion.name ?? "champion"} data
                  </div>
                {/if}
                <div class="aug-tabs">
                  {#each AUG_RARITIES as rar}
                    {#if augModTiers[rar]?.length}
                      <button class="aug-tab" class:on={augTab === rar} style="--rar:{RARITY_ACCENT[rar]}"
                              onpointerdown={(e) => e.stopPropagation()} onclick={() => (augTab = rar as typeof augTab)}>
                        {rar} <span class="aug-tn">{augModTiers[rar].length}</span>
                      </button>
                    {/if}
                  {/each}
                </div>
                <div class="aug-list" class:generic={augModGeneric}>
                  {#each augModTiers[augTab] ?? [] as a}
                    <div class="aug-row" title={augLabel(a.slug)}>
                      <img src={augIcon(a.slug)} alt="" loading="lazy" style="border-color:{RARITY_ACCENT[a.rarity]}" />
                      <span class="aug-rname">{augLabel(a.slug)}</span>
                      {#if a.tier}<i class="aug-rtier" style="color:{tierColor(a.tier)}">{a.tier}</i>{/if}
                    </div>
                  {/each}
                </div>
              {:else if mod.id === "items"}
                {#if gbCore.length}<div class="gm-sub">Core</div><div class="items wrap">{#each gbCore as id}<img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} loading="lazy" />{/each}</div>{/if}
                {#if gbBoots.length}<div class="gm-sub">Boots</div><div class="items wrap">{#each gbBoots as id}<img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} loading="lazy" />{/each}</div>{/if}
                {#each gbRounds as r}<div class="gm-sub">{r.title}</div><div class="items wrap">{#each r.items as id}<img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} loading="lazy" />{/each}</div>{/each}
                {#if gbSituational.length}<div class="gm-sub">Situational</div><div class="items wrap">{#each gbSituational as id}<img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} loading="lazy" />{/each}</div>{/if}
              {:else if mod.id === "prismatics"}
                <div class="items wrap">{#each gbPrismatics as id}<img src={lol.itemIcon(id)} alt={lol.itemName(id)} title={lol.itemName(id)} loading="lazy" />{/each}</div>
              {:else if mod.id === "runes"}
                <div class="strip">
                  {#if gameBuild?.runes}
                    {@const k = lol.perkIcon(gameBuild.runes.selectedPerkIds[0])}
                    {#if k}<img class="rune" src={k} alt="Keystone" />{/if}
                    {@const sec = lol.styleIcon(gameBuild.runes.subStyleId)}
                    {#if sec}<img class="rune sub" src={sec} alt="Secondary" />{/if}
                  {/if}
                  <div class="spells">{#each gameBuild?.summonerSpells ?? [] as sp}<img src={lol.spellView(sp).icon} alt={lol.spellView(sp).name} />{/each}</div>
                </div>
                {#if gbRuneAlts.length}
                  <div class="gm-sub">Keystone alternatives</div>
                  {#each gbRuneAlts as o}
                    <div class="galt">
                      {#if lol.perkIcon(o.keystoneId)}<img src={lol.perkIcon(o.keystoneId)} alt="" loading="lazy" />{/if}
                      <span class="galt-n">{lol.perks.get(o.keystoneId)?.name ?? o.keystone ?? "Keystone"}</span>
                      {#if o.winRate != null}<span class="galt-wr">{o.winRate}%</span>{/if}
                    </div>
                  {/each}
                {/if}
                {#if gbSpellAlts.length}
                  <div class="gm-sub">Spell options</div>
                  {#each gbSpellAlts as o}
                    <div class="galt">
                      {#each o.spells as sp}<img src={lol.spellView(sp).icon} alt={lol.spellView(sp).name} loading="lazy" />{/each}
                      <span class="galt-n">{o.spells.map((sp) => lol.spellView(sp).name).join(" + ")}</span>
                      {#if o.winRate != null}<span class="galt-wr">{o.winRate}%</span>{/if}
                    </div>
                  {/each}
                {/if}
              {/if}
            </div>
          </div>
          {/if}
        {/each}

        <!-- Build-style switcher - above the module toggles, only while Tab is held -->
        {#if gameBuild && gameBuild.availableStyles.length > 1}
          <div class="g-styles hit">
            <span class="g-styles-lbl">Style</span>
            <button class="g-chip" class:on={gameStyle === "recommended"} onclick={() => setGameStyle("recommended")}>Recommended</button>
            {#each gameBuild.availableStyles.filter((s) => s.param !== "recommended") as s (s.param)}
              <button class="g-chip" class:on={gameStyle === s.param} onclick={() => setGameStyle(s.param)}>{s.label}</button>
            {/each}
          </div>
        {/if}

        <!-- Module toggle chips - bottom-center, only while Tab is held; all off by default -->
        {/if}
        <div class="g-toggles hit">
          <button class="g-chip" class:on={gameTab==='players'} onclick={()=>gameTab='players'}>Players</button>
          <button class="g-chip" class:on={gameTab==='build'} onclick={()=>gameTab='build'}>Build</button>
          {#if gameTab==='build' && buildModules.length}
            {#each buildModules as mod (mod.id)}
              <button class="g-chip" class:on={enabledMods.has(mod.id)} onclick={() => toggleMod(mod.id)}>{mod.title}</button>
            {/each}
          {:else if gameTab==='build'}
            <span class="g-toggle-tip">Build modules appear once your champion is detected</span>
          {/if}
        </div>
      {/if}

      <!-- Debug-only HUD (hidden in real games) -->
      {#if debugMode}
        <div class="g-hud">
          <span class="g-tag hit">DEBUG</span>
          {#if tabHeld}<button class="g-mini hit" onclick={() => runScan()} disabled={scanning}>{scanning ? "…" : "Rescan"}</button>{/if}
          <button class="g-mini off hit" onclick={() => setOverlayDebug(false)}>Exit</button>
        </div>
      {/if}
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
      <!-- Build module - identity shows instantly, details fill in when the build loads -->
      <div class="card">
        <div class="m-head">
          {#if champ?.icon}<img class="portrait" src={champ.icon} alt={champ.name} />{/if}
          <div class="name-wrap">
            <b class="name">{champ?.name ?? b?.champion.name}</b>
            <span class="sub">
              {#if b?.tier}<i class="tier" style="color:{tierColor(b.tier)}">{b.tier}</i>{/if}
              {#if b?.winRate}<span>{b.winRate}% WR</span>{/if}
              {#if b?.pickRate}<span class="dim">· {b.pickRate}% PR</span>{/if}
              {#if !b}<span class="dim">{app.loading ? "Loading build…" : app.error ? "No build data yet" : "-"}</span>{/if}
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
          {#if isArena}<div class="note">Item sets can't be imported in Arena - shown for reference.</div>{/if}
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
                        <div class="aug" style="--rar:{RARITY_ACCENT[rar]}" title={a.name ?? a.slug}>
                          <img src={augIcon(a.slug)} alt={a.name ?? a.slug} />
                          {#if a.tier}<i class="t" style="color:{tierColor(a.tier)}">{a.tier}</i>{/if}
                        </div>
                      {/each}
                    </div>
                  </div>
                {/if}
              {/each}
            </div>
          {/if}

          <!-- Best duo partners - Arena only (2v2v2v2) -->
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
  {/if}
</div>

<style>
  /* No panel behind the roster: each card carries its own surface so gameplay stays visible
     between them. Text that sits outside a card gets its own shadow instead. */
  .roster-overlay { position:absolute; left:3%; right:3%; top:3%; max-width:1180px; margin:auto; max-height:88%; overflow:auto; padding:6px 2px 14px; }
  .roster-overlay :global(article) { box-shadow:0 14px 40px #000a; }
  :global(html), :global(body) { background: transparent !important; margin: 0; overflow: hidden; }
  :global(*:focus), :global(*:focus-visible) { outline: none !important; }
  .stage {
    position: fixed; inset: 0; color: #eef2f7; user-select: none;
    font-family: "Hanken Grotesk", system-ui, "Segoe UI", sans-serif; -webkit-font-smoothing: antialiased;
    /* One surface recipe for every floating card. Static: rasterized once, never filtered
       (no backdrop-filter anywhere: it can't sample the game through a transparent window). */
    --surf: rgba(22, 25, 32, 0.96);
    --surf-2: rgba(255,255,255,0.05);
    --surf-line: rgba(255,255,255,0.06);
    --surf-shadow: 0 12px 32px rgba(0,0,0,0.45);
    --acc: #2bd47e;
    --acc-soft: rgba(43,212,126,0.16);
    --acc-glow: rgba(43,212,126,0.5);
    --ease: cubic-bezier(0.2, 0.7, 0.2, 1);
  }

  /* Logo */
  .logo { position: absolute; transform: translate(-50%, -50%); width: 46px; height: 46px; padding: 0; background: none; border: none; cursor: pointer; line-height: 0; transition: transform 0.12s; }
  .logo:hover { transform: translate(-50%, -50%) scale(1.08); }
  .logo:active { transform: translate(-50%, -50%) scale(1.02); }
  .logo img { width: 46px; height: 46px; pointer-events: none; filter: drop-shadow(0 2px 6px rgba(0,0,0,0.7)); }
  .logo .live { position: absolute; right: 1px; bottom: 1px; width: 9px; height: 9px; border-radius: 50%; background: #5b6675; box-shadow: 0 0 0 2px rgba(6,9,13,0.85); }
  .logo .live.on { background: #2bd47e; box-shadow: 0 0 0 2px rgba(6,9,13,0.85), 0 0 8px rgba(43,212,126,0.9); }

  /* Options */
  .options { position: absolute; width: 200px; background: var(--surf); border: 1px solid var(--surf-line); border-radius: 12px; padding: 10px; box-shadow: var(--surf-shadow); display: flex; flex-direction: column; gap: 9px; animation: pop 0.14s var(--ease); transform-origin: top left; }
  @keyframes pop { from { opacity: 0; transform: translateY(4px) scale(0.98); } }
  .o-head { display: flex; align-items: center; padding-bottom: 8px; border-bottom: 1px solid rgba(255,255,255,0.06); }
  .o-title { font-size: 12.5px; font-weight: 700; }
  .o-conn { margin-left: auto; font-size: 10px; color: #7f8a99; text-transform: uppercase; letter-spacing: 0.05em; }
  .o-conn.on { color: #2bd47e; }
  .o-row { display: flex; align-items: center; justify-content: space-between; font-size: 12px; color: #c5cdd9; }
  .o-row input[type="range"] { width: 104px; accent-color: #2bd47e; }
  .o-row input[type="checkbox"] { accent-color: #2bd47e; }
  .o-open { background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.09); color: #eef2f7; font-weight: 600; font-size: 12px; padding: 7px; border-radius: 8px; cursor: pointer; }
  .o-open:hover { background: rgba(255,255,255,0.12); }
  .o-open.hi { background: var(--acc-soft); border-color: transparent; color: #9af0c4; box-shadow: 0 0 14px -6px var(--acc-glow); }

  /* ===== In-game overlay (CV augment helper) ===== */
  .game { position: absolute; inset: 0; }
  /* Near-invisible opaque pixel (alpha ~2%) to keep DWM compositing the overlay over the game.
     Top-left so it never sits over meaningful HUD; pointer-events:none so it never eats clicks. */
  .occluder { position: fixed; top: 0; left: 0; width: 2px; height: 2px; background: rgba(128,128,128,0.02); pointer-events: none; }

  /* ---- Augment chips: one per detected card, anchored above it. Rarity-tinted header wash,
     glowing icon, badge-style tier. overflow stays visible for the "best" pill on top. ---- */
  .aug-chip { position: absolute; min-width: 196px; border-radius: 12px; background: var(--surf); border: 1px solid color-mix(in srgb, var(--rar) 45%, transparent); box-shadow: var(--surf-shadow), 0 0 28px -8px var(--rar); }
  .aug-chip.best { border-color: #ffd86b; box-shadow: var(--surf-shadow), 0 0 36px -6px rgba(255,216,107,0.85); }
  .chip-best { position: absolute; top: -11px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 4px; padding: 3px 11px; border-radius: 999px; background: #f2c84b; color: #1a1205; font-size: 9px; font-weight: 800; letter-spacing: 0.08em; text-transform: uppercase; white-space: nowrap; }
  .chip-head { position: relative; display: flex; align-items: center; gap: 10px; padding: 10px 12px 10px 10px; }
  .chip-icon { width: 42px; height: 42px; border-radius: 10px; border: 1.5px solid var(--rar); background: #070a0e; flex: none; box-shadow: 0 0 16px -4px var(--rar); }
  .chip-name { display: flex; flex-direction: column; min-width: 0; line-height: 1.2; gap: 4px; }
  .chip-name b { font-size: 13.5px; font-weight: 700; letter-spacing: -0.01em; }
  .chip-meta { display: flex; align-items: center; gap: 5px; font-size: 10px; }
  .chip-meta i { font-style: normal; }
  .chip-meta .rar { text-transform: uppercase; font-weight: 800; letter-spacing: 0.08em; font-size: 9px; }
  .chip-meta .tier { font-weight: 800; font-size: 10.5px; padding: 0 6px; border-radius: 5px; background: color-mix(in srgb, currentColor 18%, transparent); line-height: 17px; }
  .chip-meta .rank { font-weight: 700; color: #8794a4; }
  /* Generic-pool tier: visibly weaker than a champion-specific recommendation. */
  .chip-meta .gen { font-weight: 700; font-size: 8.5px; letter-spacing: 0.06em; text-transform: uppercase; color: #a08650; background: rgba(160,134,80,0.16); border-radius: 4px; padding: 0 5px; line-height: 17px; }
  .aug-chip.generic .chip-meta .tier { opacity: 0.6; }

  /* ---- Draggable build modules ---- */
  .g-mod { position: absolute; width: fit-content; min-width: 200px; max-width: 290px; background: var(--surf); border: 1px solid var(--surf-line); border-radius: 12px; box-shadow: var(--surf-shadow); overflow: hidden; animation: pop 0.14s var(--ease); }
  .g-mod.dragging { border-color: rgba(43,212,126,0.6); box-shadow: var(--surf-shadow), 0 0 30px -6px var(--acc-glow); }
  .gm-head { display: flex; align-items: center; gap: 8px; padding: 9px 11px; cursor: grab; touch-action: none; background: var(--surf-2); }
  .gm-head:active { cursor: grabbing; }
  .gm-grip { color: rgba(43,212,126,0.65); font-size: 12px; transition: color 0.12s; }
  .gm-head:hover .gm-grip { color: var(--acc); }
  .gm-title { margin-right: auto; font-size: 11px; font-weight: 800; text-transform: uppercase; letter-spacing: 0.09em; color: #e6ebf1; }
  .gm-tier { font-style: normal; font-weight: 800; font-size: 10.5px; padding: 0 6px; border-radius: 5px; background: color-mix(in srgb, currentColor 18%, transparent); line-height: 17px; }
  /* Bounded height + scroll so a module can hold ALL the data (every augment / item / round)
     without overwhelming the screen - scroll within while holding Tab. */
  .gm-body { padding: 10px 11px 11px; display: flex; flex-direction: column; gap: 7px; max-height: 60vh; overflow-y: auto; overscroll-behavior: contain; }
  .gm-body::-webkit-scrollbar { width: 6px; }
  .gm-body::-webkit-scrollbar-thumb { background: rgba(255,255,255,0.14); border-radius: 4px; }
  .gm-sub { font-size: 9px; font-weight: 800; text-transform: uppercase; letter-spacing: 0.11em; color: #6f7a89; margin-top: 3px; }
  .gm-sub:first-child { margin-top: 0; }
  .gm-champ { display: flex; align-items: center; gap: 10px; }
  .gm-por { width: 40px; height: 40px; border-radius: 9px; box-shadow: 0 0 16px -4px var(--acc-glow); }
  .gm-cstat { display: flex; flex-direction: column; gap: 2px; font-size: 11.5px; color: #aeb7c4; }
  .gm-cstat b { color: var(--acc); font-size: 13px; }
  .gm-cstat .dim { color: #7f8a99; font-size: 10.5px; }
  .gm-skills { display: flex; align-items: center; gap: 4px; font-weight: 800; font-size: 12px; }
  .gm-skills i { font-style: normal; }
  .gm-skills em { font-style: normal; color: #5b6675; font-weight: 500; }
  .items.wrap { flex-wrap: wrap; gap: 5px; }
  .g-mod .items { margin-top: 0; }
  .g-mod .items img { width: 38px; height: 38px; border-radius: 8px; background: #070a0e; }

  /* Augments module: rarity tabs + named list */
  .aug-tabs { display: flex; gap: 3px; padding: 3px; border-radius: 9px; background: rgba(0,0,0,0.3); }
  .aug-tab { flex: 1; font-size: 9.5px; font-weight: 800; text-transform: uppercase; letter-spacing: 0.06em; color: #8c96a6; background: none; border: none; border-radius: 7px; padding: 6px 4px; cursor: pointer; transition: color 0.1s, background 0.1s; }
  .aug-tab:hover { color: #dfe6ee; }
  .aug-tab.on { color: var(--rar); background: color-mix(in srgb, var(--rar) 16%, transparent); box-shadow: 0 0 14px -6px var(--rar); }
  .aug-tn { opacity: 0.55; font-weight: 600; }
  .aug-list { display: flex; flex-direction: column; gap: 2px; min-width: 226px; }
  .aug-row { display: flex; align-items: center; gap: 9px; padding: 4px 5px; border-radius: 8px; }
  .aug-row:hover { background: rgba(255,255,255,0.06); }
  .aug-row img { width: 28px; height: 28px; border-radius: 7px; border: 1.5px solid; background: #070a0e; flex: none; }
  .aug-rname { flex: 1; min-width: 0; font-size: 12px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .aug-rtier { font-style: normal; font-weight: 800; font-size: 10.5px; flex: none; padding: 0 6px; border-radius: 5px; background: color-mix(in srgb, currentColor 18%, transparent); line-height: 17px; }
  /* Generic-pool fallback: dim the tiers and flag the module so it never reads as champion data. */
  .aug-gen-note { font-size: 10px; font-weight: 700; color: #a08650; background: rgba(160,134,80,0.16); border-radius: 7px; padding: 5px 9px; }
  .aug-list.generic .aug-rtier { opacity: 0.6; }
  /* Keystone / spell alternative rows (runes module) */
  .galt { display: flex; align-items: center; gap: 7px; }
  .galt img { width: 22px; height: 22px; border-radius: 6px; background: #070a0e; }
  .galt-n { flex: 1; min-width: 0; font-size: 11px; color: #aeb7c4; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .galt-wr { font-size: 10.5px; font-weight: 700; color: var(--acc); font-variant-numeric: tabular-nums; }

  /* ---- Bottom dock (only while Tab is held): style row above the module toggles ---- */
  /* The dock is centered with translateX(-50%), so it gets its own entrance that keeps that
     offset in both keyframes - the generic pop starts at x=0 and would slide in from the right. */
  .g-toggles, .g-styles { position: absolute; left: 50%; transform: translateX(-50%); display: flex; align-items: center; background: var(--surf); border: 1px solid var(--surf-line); box-shadow: var(--surf-shadow); animation: rise-center 0.16s var(--ease); }
  @keyframes rise-center { from { opacity: 0; transform: translate(-50%, 10px); } to { opacity: 1; transform: translate(-50%, 0); } }
  .g-toggles { bottom: 18px; gap: 6px; padding: 7px; border-radius: 13px; }
  .g-styles { bottom: 68px; gap: 5px; padding: 5px 8px; border-radius: 10px; max-width: 80vw; overflow-x: auto; }
  .g-styles::-webkit-scrollbar { height: 0; }
  .g-chip { font-size: 11.5px; font-weight: 700; color: #b9c3cf; background: rgba(255,255,255,0.06); border: none; border-radius: 8px; padding: 8px 14px; cursor: pointer; white-space: nowrap; transition: background 0.1s, color 0.1s; }
  .g-chip:hover { background: rgba(255,255,255,0.11); color: #eef2f7; }
  .g-chip.on { color: #06120c; background: var(--acc); box-shadow: 0 0 18px -4px var(--acc-glow); }
  .g-styles .g-chip { font-size: 10.5px; font-weight: 600; padding: 4px 10px; border-radius: 6px; }
  .g-toggle-tip { font-size: 11.5px; color: #8c96a6; padding: 4px 8px; }
  .g-styles-lbl { font-size: 9px; font-weight: 800; letter-spacing: 0.12em; text-transform: uppercase; color: var(--acc); padding: 0 4px 0 2px; flex: none; }

  /* Debug-only HUD (bottom-right, out of the dock's way) */
  .g-hud { position: absolute; right: 16px; bottom: 18px; display: flex; align-items: center; gap: 8px; }
  .g-mini { background: rgba(255,255,255,0.08); border: 1px solid rgba(255,255,255,0.12); color: #eef2f7; font-weight: 700; font-size: 11px; padding: 5px 12px; border-radius: 999px; cursor: pointer; }
  .g-mini:disabled { opacity: 0.6; cursor: default; }
  .g-mini.off { background: rgba(255,120,120,0.14); border-color: rgba(255,120,120,0.4); color: #ffb0b0; }
  .g-tag { font-size: 10px; font-weight: 800; letter-spacing: 0.1em; color: #ffb84d; border: 1px solid rgba(255,184,77,0.5); border-radius: 999px; padding: 4px 9px; }

  /* Rail + cards (content-sized, left-anchored just inside the client edge, growing outward) */
  .rail { position: absolute; display: flex; flex-direction: column; align-items: flex-start; gap: 10px; }
  .card { width: fit-content; max-width: 332px; background: var(--surf); border: 1px solid var(--surf-line); border-radius: 13px; padding: 12px; box-shadow: var(--surf-shadow); animation: pop 0.16s var(--ease); }

  .m-head { display: flex; align-items: center; gap: 9px; }
  .portrait { width: 34px; height: 34px; border-radius: 8px; box-shadow: 0 0 12px -4px var(--acc-glow); }
  .name-wrap { display: flex; flex-direction: column; min-width: 0; line-height: 1.25; }
  .name { font-size: 14px; font-weight: 700; }
  .sub { display: flex; align-items: center; gap: 5px; font-size: 11px; color: #aeb7c4; }
  .sub .tier { font-style: normal; font-weight: 800; }
  .sub .dim { color: #7f8a99; }
  .expand { margin-left: auto; background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.08); color: #c5cdd9; width: 24px; height: 24px; border-radius: 6px; font-size: 13px; cursor: pointer; }
  .expand:hover { background: rgba(255,255,255,0.12); }

  .items { display: flex; gap: 5px; margin-top: 10px; }
  .items img { width: 36px; height: 36px; border-radius: 7px; border: 1px solid rgba(255,255,255,0.08); background: #0a0d12; transition: transform 0.14s var(--ease); }
  .items img:hover { transform: translateY(-2px) scale(1.06); }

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
  .rec-style.on { background: var(--acc-soft); border-color: transparent; box-shadow: 0 0 16px -8px var(--acc-glow); }
  .rs-label { font-size: 12.5px; font-weight: 700; color: #eef2f7; }
  .rs-stat { display: flex; align-items: center; gap: 7px; font-size: 11px; }
  .rs-stat b { color: #2bd47e; font-weight: 700; }
  .rs-stat i { color: #8a93a0; font-style: normal; }
  .chips { display: flex; flex-wrap: wrap; gap: 5px; }
  .chip { font-size: 11px; font-weight: 600; color: #aeb7c4; background: rgba(255,255,255,0.04); border: 1px solid rgba(255,255,255,0.08); border-radius: 7px; padding: 4px 9px; cursor: pointer; }
  .chip:hover { background: rgba(255,255,255,0.1); }
  .chip.on { color: #06120c; background: var(--acc); border-color: transparent; }

  .apply { position: relative; width: 100%; margin-top: 11px; background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.1); color: #eef2f7; font-weight: 700; font-size: 12.5px; padding: 9px; border-radius: 9px; cursor: pointer; transition: background 0.12s; }
  .apply:hover:not(:disabled) { background: rgba(255,255,255,0.1); }
  .apply:disabled { opacity: 0.6; cursor: default; }
  .apply.glow { background: var(--acc); color: #06120c; border-color: transparent; box-shadow: 0 6px 16px -8px var(--acc-glow); }
  .apply.glow:hover { filter: brightness(1.06); }
  /* Expanding ring on a pseudo-element: transform + opacity only, so it stays on the
     compositor and the card underneath is never repainted per frame. */
  .apply.glow::after { content: ""; position: absolute; inset: -2px; border-radius: 11px; border: 2px solid #2bd47e; pointer-events: none; animation: ring 1.4s var(--ease) 4; } /* finite: an infinite loop composites the full-screen overlay at display rate */
  @keyframes ring { 0% { opacity: 0.7; transform: scale(1); } 100% { opacity: 0; transform: scale(1.12, 1.35); } }

  .c-title { display: flex; align-items: center; gap: 7px; font-size: 9.5px; font-weight: 800; text-transform: uppercase; letter-spacing: 0.1em; color: #9aa5b4; }
  .c-title::before { content: ""; width: 3px; height: 11px; border-radius: 2px; background: var(--acc); box-shadow: 0 0 8px var(--acc-glow); }
  .c-title.bad::before { background: #ff8a8a; box-shadow: 0 0 8px rgba(255,138,138,0.5); }
  .c-title.bad { color: #ff8a8a; }
  .c-title.good { color: #2bd47e; }
  .c-row { display: flex; align-items: center; gap: 9px; }
  .c-row + .c-row { margin-top: 9px; }
  .faces { display: flex; gap: 4px; margin-left: auto; }
  .faces img { width: 26px; height: 26px; border-radius: 6px; border: 1px solid rgba(255,255,255,0.1); }
  .augs { display: flex; gap: 6px; flex-wrap: wrap; }
  .aug { position: relative; }
  .aug img { width: 36px; height: 36px; border-radius: 8px; border: 1.5px solid var(--rar); background: #0a0d12; box-shadow: 0 0 10px -5px var(--rar); transition: transform 0.14s var(--ease); }
  .aug:hover img { transform: translateY(-2px) scale(1.06); }
  .aug .t { position: absolute; right: -4px; bottom: -5px; font-style: normal; font-size: 9.5px; font-weight: 800; background: #14171d; border-radius: 5px; padding: 0 4px; line-height: 15px; }

  /* Augments grouped by rarity */
  .arow { display: flex; align-items: center; gap: 9px; margin-top: 9px; }
  .rar-tag { width: 58px; flex: none; font-size: 9.5px; font-weight: 800; text-transform: uppercase; letter-spacing: 0.05em; }

  /* Duo partners (Arena) */
  .duos { display: flex; gap: 8px; margin-top: 9px; flex-wrap: wrap; }
  .duo { display: flex; flex-direction: column; align-items: center; gap: 3px; }
  .duo img { width: 34px; height: 34px; border-radius: 7px; border: 1px solid rgba(43,212,126,0.35); transition: transform 0.14s var(--ease); }
  .duo:hover img { transform: translateY(-2px) scale(1.06); }
  .duo .wr { font-size: 10px; font-weight: 700; color: #2bd47e; }

  /* Arena reference note under Apply */
  .note { margin-top: 7px; font-size: 10px; line-height: 1.35; color: #8c96a6; }

  /* Summoned panel */
  .panel { position: absolute; background: rgba(16,19,25,0.97); border: 1px solid var(--surf-line); border-radius: 14px; box-shadow: 0 18px 48px rgba(0,0,0,0.5); display: flex; flex-direction: column; overflow: hidden; animation: pop 0.16s var(--ease); }
  .p-bar { display: flex; align-items: center; padding: 10px 12px; border-bottom: 1px solid var(--surf-line); }
  .p-title { font-size: 12.5px; font-weight: 700; }
  .p-x { margin-left: auto; background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.1); color: #c5cdd9; width: 24px; height: 24px; border-radius: 6px; cursor: pointer; font-size: 11px; }
  .p-x:hover { background: rgba(255,255,255,0.14); }
  .p-scroll { flex: 1; overflow-y: auto; padding: 14px; }
</style>
