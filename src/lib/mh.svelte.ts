// Reactive store for the personal match-history / stats feature. Mirrors state.svelte.ts style:
// a single class instance holding what the profile page renders, kept fresh by the backend's
// `match-history-updated` event (debounced). Also owns the communitydragon augment catalog and
// a championById lookup derived from the loaded champion list.
import { app } from "./state.svelte";
import {
  mhAugmentStats,
  mhChampionStats,
  mhMatches,
  mhStatus,
  mhSummary,
  mhTeammates,
  onMatchHistoryUpdated,
} from "./tauri";
import type {
  ChampRef,
  MhAugmentStat,
  MhChampStat,
  MhMatch,
  MhStatus,
  MhSummary,
  MhTeammate,
} from "./types";

const PAGE = 25;

// Queue filter identity. `null` = all; `-1700` = every arena variant (backend expands it).
export type QueueFilter = number | null;

export interface AugmentInfo {
  id: number;
  name: string;
  icon: string; // resolvable URL, or "" if unknown (render a placeholder tile)
  rarity: number; // 0 silver, 1 gold, 2 prismatic
}

const CDRAGON_ARENA = "https://raw.communitydragon.org/latest/cdragon/arena/en_us.json";
const CDRAGON_GAME = "https://raw.communitydragon.org/latest/game/";

class MhState {
  status = $state<MhStatus | null>(null);

  // Match list (paged, newest-first) for the current queue filter.
  queue = $state<QueueFilter>(null);
  matches = $state<MhMatch[]>([]);
  total = $state(0);
  loadingPage = $state(false);
  reachedEnd = $state(false);
  loadError = $state(false);

  teammates = $state<MhTeammate[]>([]);
  summary = $state<MhSummary | null>(null);
  augmentStats = $state<MhAugmentStat[]>([]);
  championStats = $state<MhChampStat[]>([]);

  // Augment catalog (communitydragon), id -> info. Reactive so tiles fill in once loaded.
  augmentCatalog = $state<Record<number, AugmentInfo>>({});
  #catalogLoading = false;

  #debounce: ReturnType<typeof setTimeout> | null = null;
  #unlisten: (() => void) | null = null;
  #started = false;

  /** champion id -> ChampRef, derived from the app's loaded champion list. */
  get championById(): Map<number, ChampRef> {
    const m = new Map<number, ChampRef>();
    for (const c of app.champions) m.set(c.id, c);
    return m;
  }

  /** Resolve an augment id to catalog info; unknown/0 → neutral placeholder. */
  augment(id: number): AugmentInfo {
    return this.augmentCatalog[id] ?? { id, name: id ? `Augment ${id}` : "—", icon: "", rarity: 0 };
  }

  /** Boot: load the catalog + first slice, and subscribe to backend updates. Idempotent. */
  start() {
    if (this.#started) return;
    this.#started = true;
    void this.loadCatalog();
    void this.refreshAll();
    onMatchHistoryUpdated(() => this.#onUpdate())
      .then((un) => (this.#unlisten = un))
      .catch(() => {});
  }

  stop() {
    this.#unlisten?.();
    this.#unlisten = null;
    if (this.#debounce) clearTimeout(this.#debounce);
    this.#started = false;
  }

  #onUpdate() {
    if (this.#debounce) clearTimeout(this.#debounce);
    this.#debounce = setTimeout(() => void this.refreshLoaded(), 300);
  }

  /** Set the queue filter and reload the match list + champion stats from scratch. */
  async setQueue(q: QueueFilter) {
    if (q === this.queue) return;
    this.queue = q;
    this.matches = [];
    this.total = 0;
    this.reachedEnd = false;
    await Promise.all([this.loadPage(true), this.loadChampionStats()]);
  }

  /** Full load (first mount / filter reset). */
  async refreshAll() {
    await Promise.allSettled([
      this.loadStatus(),
      this.loadPage(true),
      this.loadTeammates(),
      this.loadSummary(),
      this.loadAugmentStats(),
      this.loadChampionStats(),
    ]);
  }

  /** Refresh only what's currently loaded, in place (called on backend updates). */
  async refreshLoaded() {
    this.#byQueue = {}; // invalidate build-page chip caches; they re-fetch lazily
    await Promise.allSettled([
      this.loadStatus(),
      this.reloadMatchesInPlace(),
      this.loadTeammates(),
      this.loadSummary(),
      this.loadAugmentStats(),
      this.loadChampionStats(),
    ]);
  }

  async loadStatus() {
    try {
      this.status = await mhStatus();
    } catch {
      // Backend not ready / disconnected — present a graceful "disconnected" shell.
      this.status = {
        connected: false,
        account: null,
        syncing: false,
        backfillDone: false,
        totalGames: 0,
        fullGames: 0,
        lastSyncMs: null,
      };
    }
  }

  /** Load one page. `reset` starts from offset 0 (replaces the list). */
  async loadPage(reset = false): Promise<void> {
    if (this.loadingPage) return;
    if (!reset && this.reachedEnd) return;
    this.loadingPage = true;
    this.loadError = false;
    const offset = reset ? 0 : this.matches.length;
    try {
      const page = await mhMatches(offset, PAGE, this.queue);
      this.total = page.total;
      const rows = page.matches ?? [];
      this.matches = reset ? rows : [...this.matches, ...rows];
      if (rows.length < PAGE) this.reachedEnd = true;
    } catch {
      this.loadError = true;
      if (reset) this.matches = [];
      this.reachedEnd = true;
    } finally {
      this.loadingPage = false;
    }
  }

  loadMore(): Promise<void> {
    return this.loadPage(false);
  }

  /** Re-query the already-loaded span (keeps expansion state via keyed {#each} by gameId). */
  async reloadMatchesInPlace(): Promise<void> {
    const want = Math.max(PAGE, this.matches.length);
    try {
      const page = await mhMatches(0, want, this.queue);
      this.total = page.total;
      this.matches = page.matches ?? [];
      this.reachedEnd = (page.matches?.length ?? 0) < want;
    } catch {
      // Leave the current list as-is on a transient failure.
    }
  }

  async loadTeammates() {
    try {
      this.teammates = await mhTeammates(12);
    } catch {
      this.teammates = [];
    }
  }

  async loadSummary() {
    try {
      this.summary = await mhSummary();
    } catch {
      this.summary = null;
    }
  }

  async loadAugmentStats() {
    try {
      this.augmentStats = await mhAugmentStats();
    } catch {
      this.augmentStats = [];
    }
  }

  async loadChampionStats() {
    try {
      this.championStats = await mhChampionStats(this.queue);
    } catch {
      this.championStats = [];
    }
  }

  /** Personal champion stat for a champion id under the current queue filter, if any. */
  champStat(championId: number): MhChampStat | undefined {
    return this.championStats.find((c) => c.championId === championId && c.games > 0);
  }

  // Champion stats keyed by an arbitrary queue filter, for use OUTSIDE the profile page (build
  // pages) without disturbing the profile's own `queue`. Refreshed when history changes.
  #byQueue = $state<Record<string, MhChampStat[]>>({});
  #byQueuePending = new Set<string>();

  /** Personal champion stat for a champion under a specific queue filter (build-page chips). */
  champStatForQueue(championId: number, queue: QueueFilter): MhChampStat | undefined {
    const key = queue == null ? "all" : String(queue);
    if (!(key in this.#byQueue) && !this.#byQueuePending.has(key)) {
      this.#byQueuePending.add(key);
      mhChampionStats(queue)
        .then((rows) => (this.#byQueue = { ...this.#byQueue, [key]: rows }))
        .catch(() => (this.#byQueue = { ...this.#byQueue, [key]: [] }))
        .finally(() => this.#byQueuePending.delete(key));
    }
    return (this.#byQueue[key] ?? []).find((c) => c.championId === championId && c.games > 0);
  }

  /** Personal augment stat for an augment id (self's arena games), if any. */
  augStat(augmentId: number): MhAugmentStat | undefined {
    return this.augmentStats.find((a) => a.augmentId === augmentId && a.games > 0);
  }

  async loadCatalog(): Promise<void> {
    if (this.#catalogLoading || Object.keys(this.augmentCatalog).length) return;
    this.#catalogLoading = true;
    try {
      const j = await fetch(CDRAGON_ARENA).then((r) => r.json());
      const list: any[] = j?.augments ?? [];
      const next: Record<number, AugmentInfo> = {};
      for (const a of list) {
        const id = Number(a?.id);
        if (!Number.isFinite(id)) continue;
        const iconLarge = String(a?.iconLarge ?? "").toLowerCase();
        next[id] = {
          id,
          name: String(a?.name ?? `Augment ${id}`),
          icon: iconLarge ? CDRAGON_GAME + iconLarge : "",
          rarity: Number(a?.rarity ?? 0) || 0,
        };
      }
      this.augmentCatalog = next;
    } catch {
      // Missing catalog → tiles render neutral placeholders; never a broken image.
    } finally {
      this.#catalogLoading = false;
    }
  }
}

export const mh = new MhState();
