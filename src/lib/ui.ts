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
      return "Mayhem · Nexus Blitz";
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
    case "NEXUSBLITZ":
      return "mayhem";
    default:
      return "sr";
  }
}

/**
 * Standard 18-level leveling sequence derived from a max-priority string ("Q > E > W").
 * One point in each basic ability by level 3, R at 6/11/16, then max in priority order.
 * Deterministic — it's the conventional visualization of the priority, not separately scraped.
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
