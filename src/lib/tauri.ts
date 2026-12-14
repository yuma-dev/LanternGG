// Typed wrappers around the Tauri command + event bridge.
import { invoke as rawInvoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { log } from "./log";
import type {
  Build,
  ChampRef,
  ClientState,
  Mode,
  MhAugmentStat,
  MhChampStat,
  MhPage,
  MhStatus,
  MhSummary,
  MhTeammate,
  MhUpdate,
} from "./types";

// Every command in the app goes through here, which makes this the one place that can see IPC
// failures. It matters because roughly thirty call sites across the app end in `.catch(() => {})`
// - deliberately, so a backend hiccup can't break the UI - and the effect was that a broken
// command produced no evidence anywhere. Now the swallow still happens, but the failure is on
// record first.
//
// Slow calls are logged too: a command that suddenly takes seconds is the signature of the
// backend blocking, which is exactly the class of bug the overlay freeze turned out to be.
const SLOW_MS = 250;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const started = performance.now();
  try {
    const out = await rawInvoke<T>(cmd, args);
    const ms = Math.round(performance.now() - started);
    if (ms >= SLOW_MS) log.debug("ipc", `${cmd} took ${ms}ms`);
    return out;
  } catch (e) {
    log.error("ipc", `${cmd} failed:`, e);
    throw e;
  }
}

export interface BuildQuery {
  champion: string;
  mode: Mode;
  lane?: string | null;
  style?: string | null;
  rank?: string | null;
  region?: string | null;
  patch?: string | null;
}

export const getBuild = (q: BuildQuery) => invoke<Build>("get_build", { ...q });

export const listChampions = () => invoke<ChampRef[]>("list_champions");

export const getClientState = () => invoke<ClientState>("get_client_state");

export const getPlayerRoster = () => invoke<import('./player-cards/types').Roster>('player_roster');
export const getPlayerHistoryPage = (scope: string, clientPuuid: string, startIndex: number, count: number) =>
  invoke<import('./player-cards/types').HistoryPage>('player_history_page', {scope, clientPuuid, startIndex, count});

// Arena and Mayhem augments live in separate id/slug namespaces - pass the mode being viewed.
export const getAugments = (mode: "arena" | "mayhem" = "arena") =>
  invoke<any[]>("get_augments", { mode });

export const getPrismatic = () => invoke<any>("get_prismatic");

export const applyBuild = (build: Build, mode: Mode) =>
  invoke<{ runes: boolean; items: boolean; spells: boolean }>("apply_build", { build, mode });

export function onClientState(cb: (s: ClientState) => void): Promise<UnlistenFn> {
  return listen<ClientState>("client-state", (e) => cb(e.payload));
}

// ----- User settings (toggles, persisted to the app config dir) -----
export interface Settings {
  // Auto-import on champ-select lock
  autoApply: boolean;
  // Which parts of a build get imported (auto AND manual apply)
  importRunes: boolean;
  importItems: boolean;
  importSpells: boolean;
  // Delete every other app's on-disk item set so ours is guaranteed focused (destructive)
  clearOtherItemSets: boolean;
  // Overlay
  overlayOnClient: boolean;
  overlayInGame: boolean;
  autoScanAugments: boolean;
  // Relaunch elevated (UAC) on every start - the fix for League itself running as admin.
  runAsAdmin: boolean;
  // EnvFilter directives for the log, e.g. "info" or "overlay=trace,mh=debug".
  logFilter: string;
  // Send the visible roster (Riot IDs) to the LanternGG server for player-card stats (PRIVACY.md).
  playerCardsServer: boolean;
}
export const getSettings = () => invoke<Settings>("get_settings");
export const setSettings = (settings: Settings) => invoke("set_settings", { settings });

// ----- Overlay layout (pinned in-game modules + positions) -----
// Persisted Rust-side (synchronous disk write) so it survives crashes/fast quits, unlike localStorage.
export interface OverlayLayout {
  modulePos: Record<string, { x: number; y: number }>;
  modulesOn: string[];
}
export const getOverlayLayout = () => invoke<OverlayLayout>("get_overlay_layout");
export const setOverlayLayout = (layout: OverlayLayout) => invoke("set_overlay_layout", { layout });

// ----- In-game augment scan (CV+OCR, hotkey-triggered) -----
export interface AugmentMatch {
  name: string;
  kind: "augment" | "item";
  rarity: string;
  id: number;
  slug: string | null;
  tier: string | null;
  desc: string | null;
  how: string;
}
export interface ScannedCard {
  slot: number;
  rarity: string;
  cardRect: { x: number; y: number; w: number; h: number }; // client px
  ocr: string;
  match: AugmentMatch | null;
}
export interface AugmentScan {
  present: boolean;
  layout?: "3card" | "2card";
  clientW?: number;
  clientH?: number;
  cards?: ScannedCard[];
}
/** One-shot scan of the augment-select screen in the running game. */
export const scanAugments = () => invoke<AugmentScan>("scan_augments");

// ----- Docked overlay -----
export interface OverlayTarget {
  present: boolean;
  active?: boolean;
  context?: "client" | "game"; // which window we're docked to
  debug?: boolean; // debug full-screen mode (covers the whole monitor)
  marginLeft?: number; // client top-left X within the overlay (CSS px)
  marginTop?: number; // client top-left Y within the overlay (CSS px)
  clientW?: number;
  clientH?: number;
  overlayW?: number;
  overlayH?: number;
  // monitor work area in overlay-local CSS px (so the page can stay on-screen)
  monLeft?: number;
  monTop?: number;
  monRight?: number;
  monBottom?: number;
}

export function onOverlayTarget(cb: (t: OverlayTarget) => void): Promise<UnlistenFn> {
  return listen<OverlayTarget>("overlay-target", (e) => cb(e.payload));
}

// In-game: Tab held/released (hold-to-interact). Observe-only - the game still gets Tab.
export function onOverlayInteract(cb: (active: boolean) => void): Promise<UnlistenFn> {
  return listen<{ active: boolean }>("overlay-interact", (e) => cb(e.payload.active));
}

// In-game: the F8 scan hotkey was pressed - the page should run an augment scan.
export function onOverlayScanRequest(cb: () => void): Promise<UnlistenFn> {
  return listen("overlay-scan-request", () => cb());
}

// Automatic augment detection: the backend emits a scan result whenever the augment screen
// appears/changes/disappears while the in-game (or debug) overlay is active.
export function onAugmentScan(cb: (s: AugmentScan) => void): Promise<UnlistenFn> {
  return listen<AugmentScan>("augment-scan", (e) => cb(e.payload));
}

// Report the overlay's interactive card rects (CSS px) so Rust can toggle click-through.
export const setOverlayHitRects = (rects: [number, number, number, number][]) =>
  invoke("overlay_set_hit_rects", { rects });

// Freeze diagnostics: the overlay page's liveness ping.
//
// This is its OWN command rather than a log line, and it deliberately bypasses the batching in
// log.ts: the Rust stall detector compares "now" against the last beat, so a beat delayed by up
// to half a second of buffering would drift the baseline. A page-side rate limit on this exact
// signal once produced a false STALL on game entry; batching would be the same mistake.
//
// Fire-and-forget through the raw bridge - never let diagnostics throw into UI code, and never
// let a failed heartbeat produce an `ipc` error line every 3 seconds forever.
export const overlayHeartbeat = (detail: string) =>
  rawInvoke("overlay_heartbeat", { detail }).catch(() => {});

// Bring the main companion window forward.
export const showMainWindow = () => invoke("show_main_window");

// ----- Elevation (admin) mismatch: League runs as admin, we don't → Tab/CV dead in game -----
export interface ElevationStatus {
  selfElevated: boolean;
  mismatch: boolean; // elevated client/game seen this run while we're not elevated
  adminFlagged: string[]; // Riot/League exes with the "Run as administrator" compat flag
}
export const getElevationStatus = () => invoke<ElevationStatus>("get_elevation_status");
// Persist runAsAdmin=true and relaunch through a UAC prompt (rejects if the user declines).
export const restartElevated = () => invoke("restart_elevated");
export function onElevationWarning(cb: (w: { what: string }) => void): Promise<UnlistenFn> {
  return listen<{ what: string }>("elevation-warning", (e) => cb(e.payload));
}

// Toggle debug full-screen overlay mode (covers the whole monitor; scans capture the screen).
export const setOverlayDebug = (enabled: boolean) => invoke("set_overlay_debug", { enabled });

// Tell the in-game overlay which champion is being played (build + champ-aware augments).
export const setOverlayChampion = (slug: string | null) =>
  invoke("set_overlay_champion", { slug });
export function onOverlayChampion(cb: (slug: string | null) => void): Promise<UnlistenFn> {
  return listen<{ slug: string | null }>("overlay-champion", (e) => cb(e.payload.slug));
}

// Manually pin the champion being played this match (null clears). Wins over Live Client
// detection in client-state and the overlay; the backend auto-clears it when the match ends.
export const setChampionOverride = (slug: string | null) =>
  invoke("set_champion_override", { slug });

// ----- Personal match history & stats -----
// The `-1700` queueId is a sentinel meaning "all arena variants" (1700/1704/1710); the
// backend expands it. `null`/absent queueId = every queue.
export const mhStatus = () => invoke<MhStatus>("mh_status");
export const mhMatches = (offset: number, limit: number, queueId?: number | null) =>
  invoke<MhPage>("mh_matches", { offset, limit, queueId: queueId ?? null });
export const mhTeammates = (limit: number) => invoke<MhTeammate[]>("mh_teammates", { limit });
export const mhAugmentStats = () => invoke<MhAugmentStat[]>("mh_augment_stats");
export const mhChampionStats = (queueId?: number | null) =>
  invoke<MhChampStat[]>("mh_champion_stats", { queueId: queueId ?? null });
export const mhSummary = () => invoke<MhSummary>("mh_summary");
export const mhForceSync = () => invoke<null>("mh_force_sync");

export function onMatchHistoryUpdated(cb: (u: MhUpdate) => void): Promise<UnlistenFn> {
  return listen<MhUpdate>("match-history-updated", (e) => cb(e.payload));
}

// ----- Diagnostics: the log viewer, level control, and the export bundle -----
export interface LogStatus {
  filter: string; // active EnvFilter directives
  file: string; // absolute path of the log part being written
  dir: string; // log folder
  rateLimited: number; // events dropped by the global backstop - a big number is itself a finding
  streamEmitErrors: number; // failed viewer-stream emits (not logged, or it would feed back)
}
export interface LogLine {
  seq: number;
  text: string;
}
export interface LogPage {
  lines: LogLine[];
  firstSeq: number; // oldest line still retained - if your cursor is below it, you missed some
  nextSeq: number;
}

export const logStatus = () => invoke<LogStatus>("log_status");
/** Change the level live and persist it. Rejects with the parse error on bad directives. */
export const logSetFilter = (directives: string) => invoke<null>("log_set_filter", { directives });
export const logTail = (after?: number) => invoke<LogPage>("log_tail", { after: after ?? null });
/** Gate the 200ms stream - the backend does not emit at all while the viewer is closed. */
export const logViewerSetOpen = (open: boolean) => invoke<null>("log_viewer_set_open", { open });
export const logOpenDir = () => invoke<null>("log_open_dir");
/** Build the diagnostics zip, reveal it in Explorer, and return its path. */
export const exportDiagnostics = () => invoke<string>("export_diagnostics");

export function onLogLines(cb: (lines: LogLine[]) => void): Promise<UnlistenFn> {
  return listen<LogLine[]>("log://lines", (e) => cb(e.payload));
}

// ----- Custom window controls (decorations are off) -----
export const win = getCurrentWindow();
export const publishPlayerCards = (data: import('./player-cards/types').CardSnapshot['data']) => invoke('publish_player_cards', {data});
export const getPlayerCardsSnapshot = () => invoke<import('./player-cards/types').CardSnapshot | null>('get_player_cards_snapshot');
export const onPlayerCardsSnapshot = (cb:(s:import('./player-cards/types').CardSnapshot)=>void) => listen<import('./player-cards/types').CardSnapshot>('player-cards-state', e=>cb(e.payload));
export const minimizeWindow = () => win.minimize();
export const toggleMaximize = () => win.toggleMaximize();
export const closeWindow = () => win.close();
