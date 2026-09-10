import type { Analysis, Player, ServerState, Stats } from './types';
import { selectStats } from './reducer';

export interface GroupMark { key:string; color:string; members:string[]; size:number; label:string; detail:string }
export interface Pill { label:string; detail:string; tone:'mint'|'gold'|'violet'|'muted' }
export const groupColors = ['#62ddc6','#efbf69','#bc9aff','#ee8fac','#78b9ff','#d4db83'];

/**
 * Data Dragon summoner-icon URL, versioned off any champion square icon we already hold so the
 * overlay does not need the separate Data Dragon manifest the main window loads.
 */
export function profileIconUrl(id: number | null | undefined, championIcon: string | null | undefined): string | null {
  if (id == null || !championIcon) return null;
  return championIcon.replace(/\/champion\/[^/]+$/, `/profileicon/${id}.png`);
}

export function groupMarks(roster:Player[], analysis:Analysis|null, server?:ServerState): Record<string,GroupMark> {
  const candidates = [...(analysis?.groups ?? []),...(analysis?.relations ?? [])]
    .filter(r=>r.sameCurrentTeam && r.games >= (r.players.length===2?3:2))
    .map(r=>({members:r.players,games:r.games,dates:r.dates,source:'local games'}));
  // Public groups stay usable when the local sample has no co-play evidence.
  if (server?.relations) {
    for(const r of server.relations.groups ?? []) if(r.sharedSameTeamGames>=3) candidates.push({members:r.playerIds,games:r.sharedSameTeamGames,dates:0,source:'public history'});
    for(const r of server.relations.pairs ?? []) if(r.currentSameTeam && r.sameTeamGames>=3) candidates.push({members:r.playerIds,games:r.sameTeamGames,dates:r.distinctDays,source:'public history'});
  }
  const marks:Record<string,GroupMark>={}; const used=new Set<string>();
  candidates.sort((a,b)=>b.members.length-a.members.length || b.games-a.games || [...a.members].sort().join().localeCompare([...b.members].sort().join()));
  for(const r of candidates) {
    const members=[...new Set(r.members)].sort();
    if(members.length<2 || members.length>5 || members.some(id=>marks[id] || !roster.some(p=>p.id===id))) continue;
    if(new Set(members.map(id=>roster.find(p=>p.id===id)!.teamId)).size!==1) continue;
    const key=members.join('|'); const hash=[...key].reduce((n,c)=>(n*31+c.charCodeAt(0))>>>0,0);
    let color=groupColors[hash%groupColors.length];
    for(let i=0;used.has(color)&&i<groupColors.length;i++) color=groupColors[(hash+i+1)%groupColors.length];
    used.add(color);
    const label=members.length===2?'Duo':members.length===3?'Trio':members.length===5?'Five stack':'Squad';
    const names=members.map(id=>roster.find(p=>p.id===id)!.riotId.split('#')[0]);
    const span=r.dates?` over ${r.dates} days`:'';
    const mark={key,color,members,size:members.length,label,
      detail:`${names.join(', ')} played ${r.games} games on the same team${span} (${r.source}). Past teammates, so this does not confirm a party right now.`};
    for(const id of members) marks[id]=mark;
  }
  return marks;
}

export function cardView(player:Player, server:ServerState, analysis:Analysis|null) {
  const events=server.players[player.id]??{};
  const insight=events['player.insights'];
  const selected=selectStats(analysis?.players[player.id],insight);
  const stats=selected?.stats as (Stats & {perMinute?:{damage?:number};average?:{kills:number|null;deaths:number|null;assists:number|null}})|undefined;
  const current=events['player.mastery.current']?.champion;
  const mastery=current?.championId===player.championId?current:null;
  const ranks=events['player.ranked']?.entries;
  const rank=Array.isArray(ranks)?ranks.find(r=>r.queueType==='RANKED_SOLO_5x5')??ranks[0]:null;
  const pills:Pill[]=[];
  const games=stats?.games ?? 0;
  const championGames=stats?.champions?.find(c=>c.championId===player.championId)?.games ?? 0;
  if(championGames>=5 || mastery?.level>=10) pills.push({label:'Comfort pick',tone:'violet',
    detail:`${championGames} of their last ${games} games on this champion${mastery?`, mastery ${mastery.level}`:''}.`});
  for(const leader of analysis?.leaders ?? []) if(leader.players.includes(player.id)) {
    const label=leader.metric==='KDA'?'Clean fights':leader.metric==='damage/min'?'Damage dealer':'Winning form';
    pills.push({label,tone:leader.metric==='damage/min'?'gold':'mint',
      detail:`${leader.players.length>1?'Tied for best':'Best'} ${leader.metric} in this lobby at ${leader.value.toFixed(2)}, of ${leader.comparedPlayers} players with enough games.`});
  }
  if((stats?.metricGames?.participation??0)>=5 && (stats?.killParticipation??0)>=65) pills.push({label:'Team player',tone:'mint',
    detail:`In on ${stats!.killParticipation!.toFixed(0)}% of team kills across ${stats!.metricGames.participation} games.`});
  if((stats?.metricGames?.damageShare??0)>=5 && (stats?.damageShare??0)>=30) pills.push({label:'Damage carry',tone:'gold',
    detail:`Deals ${stats!.damageShare!.toFixed(0)}% of the team's champion damage across ${stats!.metricGames.damageShare} games.`});
  if((stats?.augments?.length??0)>=8) pills.push({label:'Mixes it up',tone:'violet',
    detail:`${stats!.augments.length} different augments in ${games} games. Counts only, not a rating.`});
  if(!pills.length && games) pills.push({label:'Fresh sample',tone:'muted',detail:`Only ${games} games read so far, not enough for a stronger read.`});
  return {events,insight,stats,source:selected?.source,mastery,rank,pills,championGames,level:events['player.profile']?.profile?.level ?? player.summonerLevel ?? null};
}
