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

/** Alternative rune configuration for the page (first entry = the recommended one). */
export interface RuneOption {
  keystoneId: number;
  subStyleId: number;
  keystone: string | null; // slug
  winRate: number | null;
  pickRate: number | null;
}

/** Spell combo option (first entry = recommended pair; the rest are flex-slot alternatives). */
export interface SpellOption {
  spells: string[];
  winRate: number | null;
  pickRate: number | null;
}

/** Champion-specific augment entry (championAugments strip / full augmentTable).
 *  `name` matters: mayhem augment slugs have no augments.json/Data Dragon lookup. */
export interface ChampAugment {
  id: number;
  slug: string;
  name?: string | null;
  tier: string | null;
  rarity: string;
}

/** What `get_build` returns (raw, with an enriched `champion` object).
 *  Fields marked optional arrive only from newer scraper datasets - always feature-detect. */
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
  runeOptions?: RuneOption[];
  summonerSpells: string[]; // ["SummonerFlash", "SummonerTeleport"]
  spellOptions?: SpellOption[];
  skillPriority: string | null; // "Q > E > W"
  skillOrder?: string | null; // full 18-level sequence, index = level-1 ("QWEQQR...")
  itemBlocks: ItemBlock[];
  championAugments: ChampAugment[];
  augmentTable?: ChampAugment[]; // full champion-specific tier table (~20), arena/mayhem
  recommendedBans: string[];
  teamSynergies: ChampStat[];
  roleSynergies?: Partial<Record<"top" | "jungle" | "mid" | "adc" | "support", ChampStat[]>> | null;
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
  pickRate: number | null; // top ~20 only; null elsewhere (mayhem: always null)
  pickRateTrend?: number | null; // patch-over-patch delta, same coverage as pickRate
  games: number | null;
  icon: string | null;
  desc: string | null;
}

// ----- Match history & personal stats (mirrors the Rust serde camelCase shapes) -----

export interface MhAccount {
  puuid: string;
  riotId: string; // "Name#TAG" or ""
  profileIconId: number | null;
  summonerLevel: number | null;
}
export interface MhStatus {
  connected: boolean; // LCU currently reachable
  account: MhAccount | null; // active account (live or last-known)
  syncing: boolean; // backfill or post-game finalize in flight
  backfillDone: boolean;
  totalGames: number; // matches stored for the active account
  fullGames: number; // matches with detail == 'full'
  lastSyncMs: number | null;
}
export interface MhParticipant {
  puuid: string | null;
  riotId: string;
  championId: number;
  teamId: number;
  subteamId: number | null; // arena 1..8, else null
  placement: number | null; // arena 1..8, else null
  win: boolean;
  kills: number;
  deaths: number;
  assists: number;
  damage: number;
  damageTaken: number;
  healed: number;
  gold: number;
  cs: number;
  level: number;
  items: number[]; // 7 slots, 0 = empty, index 6 = trinket
  augments: number[]; // arena augment ids (non-zero only)
  spells: number[]; // [spell1Id, spell2Id]
  keystone: number | null;
  subStyle: number | null;
  isSelf: boolean;
}
export interface MhMatch {
  gameId: number;
  queueId: number;
  mode: string; // gameMode: "CLASSIC" | "ARAM" | "CHERRY" | ...
  gameCreationMs: number;
  gameDurationSec: number;
  gameVersion: string | null;
  detail: "list" | "eog" | "full";
  me: MhParticipant;
  participants: MhParticipant[]; // all (includes me); just [me] while detail == 'list'
}
export interface MhPage {
  total: number;
  matches: MhMatch[];
}
export interface MhTeammate {
  puuid: string;
  riotId: string;
  games: number;
  wins: number;
  lastPlayedMs: number;
  championIds: number[]; // their most recent champions, newest first, up to 3
}
export interface MhAugmentStat {
  augmentId: number;
  games: number;
  wins: number; // placement <= 4
  top1: number;
  placementSum: number; // avg = placementSum / games
}
export interface MhChampStat {
  championId: number;
  games: number;
  wins: number;
  kills: number;
  deaths: number;
  assists: number; // sums
  placementSum: number; // arena games only contribute; 0 otherwise
  arenaGames: number;
}
export interface MhSummary {
  games: number;
  wins: number;
  last20: { games: number; wins: number };
  kills: number;
  deaths: number;
  assists: number; // sums over all games
  arena: { games: number; top1: number; top4: number; placementSum: number };
  topChampions: MhChampStat[]; // top 5 by games
}
export type MhUpdateReason = "backfill" | "new-match" | "finalized" | "sync";
export interface MhUpdate {
  reason: MhUpdateReason;
  totalGames: number;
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
  /** Slug of a manually pinned in-game champion (wins over detection), null/absent = detected. */
  championOverride?: string | null;
  autoApply: {
    status: "idle" | "scraping" | "applied" | "error";
    lastChampion: ChampRef | null;
    applied: { runes: boolean; items: boolean; spells: boolean } | null;
    message: string | null;
  };
}
