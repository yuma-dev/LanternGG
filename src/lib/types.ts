// Shared shapes between the Rust backend and the Svelte UI.

export type Mode = "sr" | "aram" | "arena" | "urf" | "mayhem";
export type Role = "top" | "jungle" | "middle" | "bottom" | "support";

export interface ChampRef {
  slug: string;
  name: string;
  id: number;
  icon: string | null;
}

export interface StyleOpt {
  param: string;
  label: string;
}

/** Raw rune page as fetched: ids only (enriched to icons/names by lol.ts). */
export interface RunePage {
  primaryStyleId: number;
  subStyleId: number;
  selectedPerkIds: number[]; // [keystone, p1,p2,p3, s1,s2, shard1,shard2,shard3]
}

export interface ItemBlock {
  title: string;
  items: number[]; // item ids
}

export interface ChampStat {
  slug: string;
  winRate: number | null;
}

export interface Matchup {
  slug: string;
  winRate: number | null;
}

/** What `get_build` returns (raw, with an enriched `champion` object). */
export interface Build {
  champion: ChampRef;
  mode: Mode;
  lane: string | null;
  rank: string;
  region: string;
  style: string;
  availableStyles: StyleOpt[];
  patch: string | null;
  tier: string | null;
  winRate: string | null;
  pickRate: string | null;
  banRate: string | null;
  roleRate: string | null;
  games: string | null;
  runes: RunePage | null;
  summonerSpells: string[]; // ["SummonerFlash", "SummonerTeleport"]
  skillPriority: string | null; // "Q > E > W"
  itemBlocks: ItemBlock[];
  championAugments: { id: number; slug: string; tier: string | null; rarity: string }[];
  recommendedBans: string[];
  teamSynergies: ChampStat[];
  matchups: {
    strongAgainst: Matchup[];
    evenAgainst: Matchup[];
    weakAgainst: Matchup[];
  };
}

export interface Augment {
  id: number;
  name: string;
  slug: string;
  rarity: "silver" | "gold" | "prismatic";
  tier: string;
  pickRate: number;
  games: number;
  icon: string | null;
  desc: string | null;
}

export interface ClientState {
  connected: boolean;
  phase:
    | "None"
    | "Lobby"
    | "Matchmaking"
    | "ReadyCheck"
    | "ChampSelect"
    | "InProgress"
    | "EndOfGame"
    | string;
  queueMode: string | null;
  lockedChampion: ChampRef | null;
  hoveredChampion: ChampRef | null;
  ingameChampion: ChampRef | null;
  autoApply: {
    status: "idle" | "scraping" | "applied" | "error";
    lastChampion: ChampRef | null;
    applied: { runes: boolean; items: boolean; spells: boolean } | null;
    message: string | null;
  };
}
