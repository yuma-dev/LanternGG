// Central reactive app state: the current selection, the fetched build, and live client state.
import { applyBuild, getBuild, getClientState, listChampions, onClientState } from "./tauri";
import type { Build, ChampRef, ClientState, Mode } from "./types";
import { modeFromQueue } from "./ui";

const DEFAULT_CLIENT: ClientState = {
  connected: false,
  phase: "None",
  queueMode: null,
  lockedChampion: null,
  hoveredChampion: null,
  ingameChampion: null,
  autoApply: { status: "idle", lastChampion: null, applied: null, message: null },
};

class AppState {
  // Which top-level page is showing. "main" = browse/build; "profile" = personal match history.
  page = $state<"main" | "profile">("main");

  // selection
  mode = $state<Mode>("sr");
  champion = $state<ChampRef | null>(null);
  lane = $state<string | null>(null); // sr only
  style = $state<string>("recommended");
  rank = $state<string>("all");
  region = $state<string>("all");

  // fetched build
  build = $state<Build | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);

  // catalog + client
  champions = $state<ChampRef[]>([]);
  client = $state<ClientState>(DEFAULT_CLIENT);

  // manual apply feedback (the auto-push status comes from the client event)
  applyStatus = $state<{ busy: boolean; msg: string | null }>({ busy: false, msg: null });
  // Signature ("slug|mode|style") of the build currently applied in-game, or null if unknown.
  appliedSig = $state<string | null>(null);

  // True when connected, a build is on screen, and it differs from what's applied in-game.
  // Drives the Re-apply button's "needs attention" glow.
  outOfSync = $derived.by(() => {
    if (!this.client.connected || !this.build || this.appliedSig === null) return false;
    return this.appliedSig !== this.sig();
  });

  // When true, this app instance previews the champion the player is HOVERING in champ select
  // (pick intent), not just the locked one. The overlay opts in; the main browse window doesn't,
  // so manual browsing there is never hijacked by hover.
  previewHover = false;

  private seq = 0;
  private applyClearTimer: ReturnType<typeof setTimeout> | null = null;
  private autoAppliedFor = 0;
  private fromAuto = false; // current view came from auto-follow (vs manual selection)

  /** Signature of the build currently on screen. */
  private sig(): string | null {
    return this.build
      ? `${this.build.champion.slug}|${this.build.mode}|${this.build.style}`
      : null;
  }

  async init() {
    try {
      this.champions = await listChampions();
    } catch (e) {
      console.error("[state] listChampions failed", e);
    }
    try {
      this.client = await getClientState();
    } catch {}
    onClientState((s) => {
      this.client = s;
      this.syncApplied(s);
      this.followClient(s);
    }).catch(() => {});
    this.syncApplied(this.client);
    this.followClient(this.client);
    // No default champion - the app opens on the home screen until one is picked.
  }

  // Track what the client has applied in-game. The orchestrator auto-pushes the Recommended
  // build once per lock; record that (once per champion) so the out-of-sync glow is accurate.
  private syncApplied(s: ClientState) {
    if (!s.connected) {
      this.appliedSig = null;
      this.autoAppliedFor = 0;
      return;
    }
    const a = s.autoApply;
    if (a.status === "applied" && a.lastChampion && a.lastChampion.id !== this.autoAppliedFor) {
      this.autoAppliedFor = a.lastChampion.id;
      this.appliedSig = `${a.lastChampion.slug}|${modeFromQueue(s.queueMode)}|recommended`;
    }
  }

  // Follow the live client: when a champion is locked in champ select - or, on the overlay,
  // merely hovered - point the app at that champion + the detected mode (once per change, so it
  // never fights manual navigation). A locked champion always wins over a hovered one.
  private _followed = 0;
  private followClient(s: ClientState) {
    // Champ select: follow the locked champion (or, on the overlay, the hovered one).
    if (s.phase === "ChampSelect") {
      const target = s.lockedChampion ?? (this.previewHover ? s.hoveredChampion : null);
      if (target?.id && this._followed !== target.id) {
        this._followed = target.id;
        const mode = modeFromQueue(s.queueMode);
        this.select(target, { mode, lane: mode === "sr" ? "middle" : null });
        this.fromAuto = true; // mark so we clear it when champ select ends (e.g. dodge)
      }
      return;
    }
    // In game: follow the detected in-game champion so the app shows it automatically - including
    // when the app is started mid-game. Until detection lands, leave the current view as-is (it's
    // usually already the same champion from champ select), so there's no flash to home.
    if (s.phase === "InProgress") {
      const c = s.ingameChampion;
      if (c?.id && this._followed !== c.id) {
        this._followed = c.id;
        const mode = modeFromQueue(s.queueMode);
        this.select(c, { mode, lane: mode === "sr" ? "middle" : null });
        this.fromAuto = true;
      }
      return;
    }
    // Anywhere else (post-game / closed): drop an auto-followed build so we don't show stale info.
    // A manually-browsed champion is left alone.
    if (this._followed && this.fromAuto) {
      this.home();
      this.fromAuto = false;
    }
    this._followed = 0; // reset so the next lock/game re-follows
  }

  /** Return to the home screen (no active champion/build). */
  home() {
    this.page = "main";
    this.champion = null;
    this.build = null;
    this.error = null;
    this.seq++; // cancel any in-flight fetch
  }

  /** Open the personal match-history / stats page. */
  openProfile() {
    this.page = "profile";
  }

  /** Pick a champion (optionally with mode/lane) and fetch its build. */
  select(champ: ChampRef, opts?: { mode?: Mode; lane?: string | null; style?: string }) {
    this.page = "main";
    this.fromAuto = false;
    this.champion = champ;
    if (opts?.mode) this.mode = opts.mode;
    if (opts?.lane !== undefined) this.lane = opts.lane;
    this.style = opts?.style ?? "recommended";
    this.fetch();
  }

  setMode(mode: Mode) {
    this.page = "main"; // mode tabs always return to the browse view
    if (mode === this.mode) return;
    this.mode = mode;
    if (mode !== "sr") this.lane = null;
    this.style = "recommended";
    this.fetch();
  }

  setLane(lane: string) {
    this.lane = lane;
    this.fetch();
  }
  setStyle(style: string) {
    if (style === this.style) return;
    this.style = style;
    this.fetch();
  }
  setRank(rank: string) {
    this.rank = rank;
    this.fetch();
  }

  async fetch() {
    if (!this.champion) return;
    const id = ++this.seq;
    this.loading = true;
    this.error = null;
    try {
      const build = await getBuild({
        champion: this.champion.slug,
        mode: this.mode,
        lane: this.mode === "sr" ? this.lane : null,
        style: this.style === "recommended" ? null : this.style,
        rank: this.rank === "all" ? null : this.rank,
        region: this.region === "all" ? null : this.region,
      });
      if (id !== this.seq) return; // a newer request superseded this one
      this.build = build;
      // If the data source reports the lane it resolved to, reflect it in the selector.
      if (this.mode === "sr" && build.lane) this.lane = normalizeLane(build.lane);
    } catch (e) {
      if (id !== this.seq) return;
      this.error = String(e);
    } finally {
      if (id === this.seq) this.loading = false;
    }
  }

  /** Push the currently-displayed build into the running client (manual or style-triggered). */
  async applyCurrent() {
    if (!this.build || !this.client.connected || this.applyStatus.busy) return;
    if (this.applyClearTimer) clearTimeout(this.applyClearTimer);
    this.applyStatus = { busy: true, msg: "Applying…" };
    try {
      const r = await applyBuild(this.build, this.mode);
      const parts = [r.runes && "runes", r.items && "items", r.spells && "spells"].filter(Boolean);
      this.applyStatus = { busy: false, msg: parts.length ? `Applied ${parts.join(" · ")}` : "Nothing to apply" };
      this.appliedSig = this.sig(); // now in sync with the client
    } catch (e) {
      this.applyStatus = { busy: false, msg: String(e).replace(/^.*Error:\s*/, "") };
    }
    this.applyClearTimer = setTimeout(() => (this.applyStatus = { busy: false, msg: null }), 4000);
  }
}

function normalizeLane(l: string): string {
  return l === "adc" ? "bottom" : l;
}

export const app = new AppState();
