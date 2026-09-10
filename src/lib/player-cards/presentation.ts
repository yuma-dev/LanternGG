import type { Analysis, Player, ServerState, Stats } from './types';
import { selectStats } from './reducer';

export interface GroupMark { key:string; color:string; members:string[]; label:string; detail:string }
export interface Pill { label:string; detail:string; tone:'mint'|'gold'|'violet'|'muted' }
export const groupColors = ['#62ddc6','#efbf69','#bc9aff','#ee8fac','#78b9ff','#d4db83'];
export function groupMarks(roster:Player[], analysis:Analysis|null, server?:ServerState): Record<string,GroupMark> {
  const candidates = [...(analysis?.groups ?? []),...(analysis?.relations ?? [])]
    .filter(r=>r.sameCurrentTeam && r.games >= (r.players.length===2?3:2))
    .map(r=>({members:r.players,games:r.games,dates:r.dates,source:'Local Mayhem'}));
  // Public groups stay usable when the local sample has no co-play evidence.
  if (server?.relations) {
    for(const r of server.relations.groups ?? []) if(r.sharedSameTeamGames>=3) candidates.push({members:r.playerIds,games:r.sharedSameTeamGames,dates:0,source:'Public history'});
    for(const r of server.relations.pairs ?? []) if(r.currentSameTeam && r.sameTeamGames>=3) candidates.push({members:r.playerIds,games:r.sameTeamGames,dates:r.distinctDays,source:'Public history'});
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
    const label=members.length===2?'Duo':members.length===3?'Trio':members.length===5?'Five-stack':'Squad';
    const names=members.map(id=>roster.find(p=>p.id===id)!.riotId.split('#')[0]);
    const mark={key,color,members,label,detail:`Possible ${label.toLowerCase()} · ${names.join(', ')}. ${r.games} shared teammate games${r.dates ? ` across ${r.dates} dates` : ''}. ${r.source}; historical co-play does not confirm a current party.`};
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
  const provenance=`${selected?.source ?? 'Mayhem'} · ${stats?.games ?? 0} sampled games.`;
  const championGames=stats?.champions?.find(c=>c.championId===player.championId)?.games ?? 0;
  if(championGames>=5 || mastery?.level>=10) pills.push({label:'Comfort pick',tone:'violet',detail:`${championGames} games on this champion in the Mayhem sample.${mastery?` Champion mastery ${mastery.level} (${Number(mastery.points).toLocaleString()} points) from the server.`:''} ${provenance}`});
  for(const leader of analysis?.leaders ?? []) if(leader.players.includes(player.id)) {
    const label=leader.metric==='KDA'?'Clean fights':leader.metric==='damage/min'?'Damage dealer':'Winning form';
    pills.push({label,tone:leader.metric==='damage/min'?'gold':'mint',detail:`${leader.players.length>1?'Joint highest':'Highest'} ${leader.metric}: ${leader.value.toFixed(2)} among ${leader.comparedPlayers} analyzed players with 5+ known samples each. ${provenance}`});
  }
  if((stats?.metricGames?.participation??0)>=5 && (stats?.killParticipation??0)>=65) pills.push({label:'Team player',tone:'mint',detail:`Participated in ${stats!.killParticipation!.toFixed(0)}% of team kills on average across ${stats!.metricGames.participation} complete scoreboards. ${provenance}`});
  if((stats?.metricGames?.damageShare??0)>=5 && (stats?.damageShare??0)>=30) pills.push({label:'Damage carry',tone:'gold',detail:`Dealt ${stats!.damageShare!.toFixed(0)}% of team champion damage on average across ${stats!.metricGames.damageShare} complete scoreboards. ${provenance}`});
  if((stats?.augments?.length??0)>=8) pills.push({label:'Mixes it up',tone:'violet',detail:`${stats!.augments.length} different augments observed. Occurrence counts describe this sample, not augment effectiveness. ${provenance}`});
  if(!pills.length && stats?.games) pills.push({label:'Fresh sample',tone:'muted',detail:`${provenance} There is not enough evidence for a stronger player insight yet.`});
  return {events,insight,stats,source:selected?.source,mastery,rank,pills,championGames,level:events['player.profile']?.profile?.level};
}
