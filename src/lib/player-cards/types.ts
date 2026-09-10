export interface Player { id: string; clientPuuid: string; riotId: string; teamId: number; championId: number; isSelf: boolean; profileIconId?: number | null; summonerLevel?: number | null }
export interface Roster { gameplayStarted?: boolean; scope: string; platform: string | null; phase: string; queueId: number | null; players: Player[] }
export interface Participant {
  clientPuuid: string; riotId: string | null; teamId: number | null; playerSubteamId: number | null;
  championId: number; championName: string | null; win: boolean | null;
  kills: number | null; deaths: number | null; assists: number | null; damage: number | null;
  physicalDamage?: number | null; magicDamage?: number | null; trueDamage?: number | null;
  gold: number | null; healingToAllies: number | null; shieldingToAllies: number | null;
  augments: number[]; excludedFromPerformance: boolean;
}
export interface LocalMatch {
  schemaVersion: 1; source: 'riot_sgp'; fetchedAt: number; platform: string; matchId: string; queueId: number;
  startAt: number | null; endAt: number | null; timeQuality: string; durationSeconds: number; participants: Participant[];
}
export interface HistoryPage { matches: LocalMatch[]; consumed: number; rejected: number; cached: boolean; fetchedAt: number }
export interface Stats {
  games: number; wins: number; winRate: number | null; kda: number | null;
  damagePerMinute: number | null; killParticipation: number | null; damageShare: number | null;
  average?: {kills: number | null; deaths: number | null; assists: number | null};
  damageTypes?: {physical: number; magic: number; true: number; games: number} | null;
  metricGames: Record<string, number>; oldestAt: number | null; newestAt: number | null;
  champions: {championId: number; games: number}[]; augments: {id: number; games: number}[];
}
export interface Relation { players: string[]; games: number; dates: number; sameCurrentTeam: boolean; label: string; matchIds: string[]; confirmedParty: false }
export interface Analysis { players: Record<string, Stats>; relations: Relation[]; groups: Relation[]; partners: Record<string, {riotId: string; games: number; dates: number}[]>; leaders: {metric: string; players: string[]; value: number; comparedPlayers: number}[] }
// Enrichment payloads remain source snapshots; fields are checked where rendered.
export interface ScanEvent { scanId: string; sequence: number; type: string; at: string; playerId?: string; [key: string]: any }
export interface ServerState { scanId: string | null; sequence: number; status: string; players: Record<string, Record<string, ScanEvent>>; relations?: ScanEvent; comparison?: ScanEvent; error?: string }
export interface CardSnapshot { revision: number; data: {roster: Roster; server: ServerState; local: Record<string,{status:string;loaded:number;rejected:number;cached:boolean;message?:string}>; analysis: Analysis | null; error: string | null; localEnabled: boolean} }
