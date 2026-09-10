import type { Analysis, LocalMatch, Participant, Player, Relation, Stats } from './types';

const known = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n) && n >= 0;
const date = (n: number | null) => n ? new Date(n).toISOString().slice(0, 10) : null;
const sum = (ns: number[]) => ns.reduce((a, b) => a + b, 0);
function sameSide(a: Participant, b: Participant, queue: number) {
  if ([1700, 1704, 1710, 1750].includes(queue)) return known(a.playerSubteamId) && a.playerSubteamId > 0 && a.playerSubteamId === b.playerSubteamId;
  return a.teamId !== null && a.teamId === b.teamId;
}
function stats(matches: LocalMatch[], id: string): Stats {
  const rows = [...matches].sort((a,b) => (b.endAt ?? 0)-(a.endAt ?? 0)).flatMap(m => {
    const p = m.participants.find(p => p.clientPuuid === id);
    return p && !p.excludedFromPerformance && m.durationSeconds >= 300 ? [{m, p}] : [];
  }).slice(0,30);
  const kda = rows.filter(({p}) => [p.kills, p.deaths, p.assists].every(known));
  const outcomes = rows.filter(({p}) => typeof p.win === 'boolean');
  const damage = rows.filter(({p}) => known(p.damage));
  const splitRows = rows.filter(({p}) => [p.physicalDamage,p.magicDamage,p.trueDamage].every(known));
  const physical = sum(splitRows.map(({p})=>p.physicalDamage!)), magic = sum(splitRows.map(({p})=>p.magicDamage!)), trueDamage = sum(splitRows.map(({p})=>p.trueDamage!));
  const damageTotal = physical + magic + trueDamage;
  const shares = (field: 'damage' | 'kills') => rows.flatMap(({m, p}) => {
    const peers = m.participants.filter(t => sameSide(p, t, m.queueId));
    // Mayhem has two teams of five. Partial scoreboards cannot establish a denominator.
    if (m.participants.length !== 10 || peers.length !== 5 || peers.some(t => !known(t[field])) || !known(p[field])) return [];
    if (field === 'kills' && !known(p.assists)) return [];
    const total = sum(peers.map(t => t[field]!));
    return total > 0 ? [(p[field]! + (field === 'kills' ? p.assists! : 0)) / total * 100] : [];
  });
  const kp = shares('kills'), ds = shares('damage');
  const champions = new Map<number, number>(), augments = new Map<number, number>();
  for (const {p} of rows) {
    if (known(p.championId) && p.championId > 0) champions.set(p.championId, (champions.get(p.championId) ?? 0) + 1);
    for (const id of new Set(p.augments)) augments.set(id, (augments.get(id) ?? 0) + 1);
  }
  const dates = rows.map(({m}) => m.endAt).filter(known);
  const wins = outcomes.filter(({p}) => p.win).length;
  return {
    games: rows.length, wins, winRate: outcomes.length ? wins / outcomes.length * 100 : null,
    average: {kills:kda.length ? sum(kda.map(({p})=>p.kills!))/kda.length : null, deaths:kda.length ? sum(kda.map(({p})=>p.deaths!))/kda.length : null, assists:kda.length ? sum(kda.map(({p})=>p.assists!))/kda.length : null},
    damageTypes: damageTotal > 0 ? {physical:physical/damageTotal*100,magic:magic/damageTotal*100,true:trueDamage/damageTotal*100,games:splitRows.length} : null,
    kda: kda.length ? sum(kda.map(({p}) => p.kills! + p.assists!)) / Math.max(1, sum(kda.map(({p}) => p.deaths!))) : null,
    damagePerMinute: damage.length ? sum(damage.map(({p}) => p.damage!)) / (sum(damage.map(({m}) => m.durationSeconds)) / 60) : null,
    killParticipation: kp.length ? sum(kp) / kp.length : null, damageShare: ds.length ? sum(ds) / ds.length : null,
    metricGames: {kda: kda.length, wins: outcomes.length, damage: damage.length, participation: kp.length, damageShare: ds.length},
    oldestAt: dates.length ? Math.min(...dates) : null, newestAt: dates.length ? Math.max(...dates) : null,
    champions: [...champions].map(([championId, games]) => ({championId, games})).sort((a,b) => b.games-a.games || a.championId-b.championId),
    augments: [...augments].map(([id, games]) => ({id, games})).sort((a,b) => b.games-a.games || a.id-b.id),
  };
}
export function analyze(roster: Player[], input: LocalMatch[]): Analysis {
  const matches = [...new Map(input.filter(m => m.queueId === 2400).map(m => [`${m.platform}:${m.matchId}`, m])).values()];
  const players = Object.fromEntries(roster.map(p => [p.id, stats(matches, p.clientPuuid)]));
  const evidence = new Map<string, {players: string[]; matches: Set<string>; dates: Set<string>}>();
  const partnerEvidence = new Map<string, Map<string, {riotId: string; matches: Set<string>; dates: Set<string>}>>();
  for (const m of matches) {
    const day = date(m.endAt), matchId = `${m.platform}:${m.matchId}`;
    for (const r of roster) {
      const self = m.participants.find(p => p.clientPuuid === r.clientPuuid);
      if (!self || self.excludedFromPerformance || m.durationSeconds < 300) continue;
      const partners = partnerEvidence.get(r.id) ?? new Map(); partnerEvidence.set(r.id, partners);
      for (const p of m.participants) {
        if (p.clientPuuid === self.clientPuuid || !sameSide(self, p, m.queueId)) continue;
        const e = partners.get(p.clientPuuid) ?? {riotId: p.riotId ?? 'Unknown teammate', matches: new Set(), dates: new Set()};
        e.matches.add(matchId); if (day) e.dates.add(day); partners.set(p.clientPuuid, e);
      }
    }
    const teams = new Map<number, string[]>();
    for (const r of roster) {
      const p = m.participants.find(p => p.clientPuuid === r.clientPuuid);
      if (!p || p.teamId === null || p.excludedFromPerformance || m.durationSeconds < 300) continue;
      teams.set(p.teamId, [...(teams.get(p.teamId) ?? []), r.id]);
    }
    for (const team of teams.values()) {
      // Every subset is backed by one actual historical team, never a transitive pair chain.
      const subsets = (from: number, ids: string[]) => {
        if (ids.length >= 2) {
          const members = [...ids].sort(), key = JSON.stringify(members);
          const e = evidence.get(key) ?? {players: members, matches: new Set(), dates: new Set()};
          e.matches.add(matchId); if (day) e.dates.add(day); evidence.set(key, e);
        }
        if (ids.length === 5) return;
        for (let i=from; i<team.length; i++) subsets(i+1, [...ids, team[i]]);
      };
      subsets(0, []);
    }
  }
  const relations: Relation[] = [], groups: Relation[] = [];
  for (const e of evidence.values()) {
    if (e.matches.size < 2) continue;
    const sameCurrentTeam = new Set(e.players.map(id => roster.find(p => p.id === id)?.teamId)).size === 1;
    const label = !sameCurrentTeam ? 'Previous teammates' : e.matches.size >= 5 && e.dates.size >= 2 ? 'Possible premade · repeated across dates' : e.matches.size >= 3 ? 'Possible premade' : 'Repeated teammates';
    const relation: Relation = {players: e.players, games:e.matches.size, dates:e.dates.size, sameCurrentTeam, label, matchIds:[...e.matches], confirmedParty:false};
    (e.players.length === 2 ? relations : groups).push(relation);
  }
  const leaders: Analysis['leaders'] = [];
  for (const [metric, key, count] of [['KDA','kda','kda'], ['damage/min','damagePerMinute','damage'], ['win rate','winRate','wins']] as const) {
    const eligible = roster.filter(p => players[p.id].metricGames[count] >= 5 && known(players[p.id][key]));
    if (eligible.length < 2) continue;
    const best = Math.max(...eligible.map(p => players[p.id][key]!));
    leaders.push({metric, value:best, comparedPlayers:eligible.length, players:eligible.filter(p => Math.abs(players[p.id][key]!-best) < 1e-9).map(p => p.id)});
  }
  const partners = Object.fromEntries([...partnerEvidence].map(([id, entries]) => [id, [...entries.values()].filter(e => e.matches.size >= 2).map(e => ({riotId:e.riotId,games:e.matches.size,dates:e.dates.size})).sort((a,b) => b.games-a.games).slice(0,5)]));
  return {players, relations, groups, partners, leaders};
}
