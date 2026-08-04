import type { Mode } from "./types";

export const MODES: { id: Mode; label: string }[] = [
  { id: "sr", label: "Summoner's Rift" },
  { id: "aram", label: "ARAM" },
  { id: "arena", label: "Arena" },
  { id: "urf", label: "URF" },
  { id: "mayhem", label: "Mayhem" },
];

export const LANES: { id: string; label: string }[] = [
  { id: "top", label: "Top" },
  { id: "jungle", label: "Jng" },
  { id: "middle", label: "Mid" },
  { id: "bottom", label: "Bot" },
  { id: "support", label: "Sup" },
];

export const RANKS: { id: string; label: string }[] = [
  { id: "all", label: "All Ranks" },
  { id: "gold+", label: "Gold+" },
  { id: "platinum+", label: "Platinum+" },
  { id: "emerald+", label: "Emerald+" },
  { id: "diamond+", label: "Diamond+" },
  { id: "master+", label: "Master+" },
];

export const TIER_COLOR: Record<string, string> = {
  "S+": "#ff5d6c",
  S: "#ff7d45",
  A: "#1fd187",
  B: "#7fb0ff",
  C: "#5b9dff",
  D: "#8a93a0",
};

export const RARITY_ACCENT: Record<string, string> = {
  silver: "#c2ccd6",
  gold: "#e6b450",
  prismatic: "#b98cff",
};

export const ABILITY_COLOR: Record<string, string> = {
  Q: "#f0616b",
  W: "#46c7d3",
  E: "#5b9dff",
  R: "#e8b84d",
};

export function tierColor(t: string | null | undefined): string {
  return (t && TIER_COLOR[t]) || "#8a93a0";
}

export function fmtGames(n: number): string {
  if (n >= 1e6) return (n / 1e6).toFixed(1) + "M";
  if (n >= 1e3) return Math.round(n / 1e3) + "k";
  return String(n);
}

export function modeSubtitle(mode: Mode): string {
  switch (mode) {
    case "arena":
      return "Arena · 2v2v2v2";
    case "aram":
      return "ARAM · Howling Abyss";
    case "urf":
      return "URF · Pick URF";
    case "mayhem":
      return "Mayhem · ARAM with augments";
    default:
      return "Summoner's Rift";
  }
}

/** Map an LCU gameMode (CLASSIC/ARAM/CHERRY/URF/…) to our homeserver mode segment. */
export function modeFromQueue(q: string | null | undefined): Mode {
  switch (q) {
    case "ARAM":
      return "aram";
    case "CHERRY":
      return "arena";
    case "URF":
    case "ARURF":
      return "urf";
    // ARAM Mayhem's internal gameMode - the ARAM variant with augments.
    case "KIWI":
      return "mayhem";
    default:
      return "sr";
  }
}

// ----- Match history / personal stats helpers -----

/** Relative "time ago" label from an epoch-ms timestamp. */
export function timeAgo(ms: number): string {
  if (!ms) return "";
  const s = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (s < 60) return "just now";
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ago`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h ago`;
  const d = Math.floor(h / 24);
  if (d < 7) return `${d}d ago`;
  const w = Math.floor(d / 7);
  if (w < 5) return `${w}w ago`;
  const mo = Math.floor(d / 30);
  if (mo < 12) return `${mo}mo ago`;
  return `${Math.floor(d / 365)}y ago`;
}

/** Locale-grouped integer (e.g. 12345 → "12,345"). Non-finite → "-". */
export function fmtNum(n: number | null | undefined): string {
  if (n == null || !Number.isFinite(n)) return "-";
  return Math.round(n).toLocaleString("en-US");
}

/** Queue id → human label. */
export function queueName(queueId: number): string {
  switch (queueId) {
    case 420:
      return "Ranked Solo";
    case 440:
      return "Ranked Flex";
    case 400:
      return "Normal Draft";
    case 430:
      return "Normal Blind";
    case 480:
    case 490:
      return "Quickplay";
    case 450:
      return "ARAM";
    case 1700:
    case 1704:
    case 1710:
      return "Arena";
    case 900:
    case 1900:
      return "URF";
    default:
      return "Custom/Other";
  }
}

/** Ordinal placement label (1 → "1st", 2 → "2nd", …). */
export function placementLabel(n: number | null | undefined): string {
  if (n == null || !Number.isFinite(n)) return "-";
  const rem10 = n % 10;
  const rem100 = n % 100;
  const suffix =
    rem10 === 1 && rem100 !== 11
      ? "st"
      : rem10 === 2 && rem100 !== 12
        ? "nd"
        : rem10 === 3 && rem100 !== 13
          ? "rd"
          : "th";
  return `${n}${suffix}`;
}

/** Arena subteam id (1..8) → display name. */
export const SUBTEAM_NAME: Record<number, string> = {
  1: "Poros",
  2: "Minions",
  3: "Scuttles",
  4: "Krugs",
  5: "Raptors",
  6: "Sentinels",
  7: "Wolves",
  8: "Gromps",
};

/** Arena subteam id (1..8) → CSS accent-color variable. */
export const SUBTEAM_COLOR: Record<number, string> = {
  1: "var(--st-poro)",
  2: "var(--st-minion)",
  3: "var(--st-scuttle)",
  4: "var(--st-krug)",
  5: "var(--st-raptor)",
  6: "var(--st-sentinel)",
  7: "var(--st-wolf)",
  8: "var(--st-gromp)",
};

/** True when a match is an arena variant (any of the 1700/1704/1710 queues, mode CHERRY). */
export function isArenaMode(mode: string, queueId: number): boolean {
  return mode === "CHERRY" || queueId === 1700 || queueId === 1704 || queueId === 1710;
}

/**
 * Placement/result accent color. Arena: 1 → gold, 2-4 → green, 5-8 → red.
 * Classic: win → green, loss → red.
 */
export function resultColor(opts: {
  arena: boolean;
  placement?: number | null;
  win: boolean;
}): string {
  if (opts.arena && opts.placement != null) {
    if (opts.placement === 1) return "var(--p1)";
    if (opts.placement <= 4) return "var(--pwin)";
    return "var(--ploss)";
  }
  return opts.win ? "var(--pwin)" : "var(--ploss)";
}

/** KDA ratio (k+a)/max(1,d) formatted to 2 decimals. */
export function kdaRatio(k: number, d: number, a: number): string {
  return ((k + a) / Math.max(1, d)).toFixed(2);
}

/**
 * Standard 18-level leveling sequence derived from a max-priority string ("Q > E > W").
 * One point in each basic ability by level 3, R at 6/11/16, then max in priority order.
 * Deterministic - it's the conventional visualization of the priority, not separately scraped.
 */
export function levelingFromPriority(priority: string | null): string[] {
  const order = (priority?.match(/[QWE]/g) ?? []).filter((v, i, a) => a.indexOf(v) === i);
  for (const s of ["Q", "W", "E"]) if (!order.includes(s)) order.push(s);
  const max = order.slice(0, 3);
  const counts: Record<string, number> = { Q: 0, W: 0, E: 0, R: 0 };
  const per: string[] = [];
  for (let lvl = 1; lvl <= 18; lvl++) {
    let pick: string;
    if (lvl <= 3) {
      pick = max[lvl - 1];
    } else if ((lvl === 6 || lvl === 11 || lvl === 16) && counts.R < 3) {
      pick = "R";
    } else {
      pick = max.find((s) => counts[s] < 5) ?? "Q";
    }
    counts[pick]++;
    per.push(pick);
  }
  return per;
}
