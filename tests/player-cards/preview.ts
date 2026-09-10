import { mount } from 'svelte';
import { app } from '../../src/lib/state.svelte';
import '../../src/app.css';
import Preview from './Preview.svelte';
import { PlayerCardsState } from '../../src/lib/player-cards/state.svelte';
import { analyze } from '../../src/lib/player-cards/analysis';
import type { LocalMatch } from '../../src/lib/player-cards/types';

// Synthetic UI fixture. Never starts a scan or opens a League connection.
// Only the augment-name lookup is answered, so the preview shows real-looking labels.
(globalThis as any).__TAURI_INTERNALS__={invoke:(cmd:string)=>cmd==='get_augments'
  ? Promise.resolve([{id:1001,name:'Blade Waltz'},{id:1010,name:'Ethereal Weapon'},{id:1044,name:'Slap Around'}])
  : Promise.reject(new Error(`preview stub: ${cmd}`))};
const cards = new PlayerCardsState();
const champions = [[222,'Jinx'],[103,'Ahri'],[117,'Lulu'],[555,'Pyke'],[27,'Singed'],[82,'Mordekaiser'],[25,'Morgana'],[81,'Ezreal'],[412,'Thresh'],[157,'Yasuo']] as const;
app.champions=champions.map(([id,name])=>({id,name,slug:name.toLowerCase(),icon:`https://ddragon.leagueoflegends.com/cdn/16.17.1/img/champion/${name}.png`}));
cards.roster = {scope:'fixture',platform:'euw1',phase:'InProgress',queueId:2400,players:Array.from({length:10},(_,i)=>({id:`p${i}`,clientPuuid:`p${i}`,riotId:`${['Example','A Rather Long Player Name','River','Forest','Stone','Cloud','Ocean','Maple','Lemon','Moon'][i]}#EUW`,teamId:i<5?100:200,championId:555,isSelf:i===0}))};
cards.localEnabled = true;
cards.roster.players.forEach((p,i)=>{p.championId=champions[i][0];p.riotId=`${['scorpiusorion','geminigwen','ursamajora','Yuma','slow poison','Ironbound','night garden','starfall','lantern keeper','windwalker'][i]}#EUW`;p.profileIconId=[6300,5212,4832,29,3546,907,4368,23,588,5645][i];p.summonerLevel=180+i*37;});
const matches: LocalMatch[] = Array.from({length:6},(_,i)=>({schemaVersion:1,source:'riot_sgp',fetchedAt:Date.now(),platform:'EUW1',matchId:`EUW1_${i}`,queueId:2400,startAt:1788960000000-i*86400000,endAt:1788961200000-i*86400000,timeQuality:'estimated',durationSeconds:1200,
  participants:cards.roster.players.map((p,j)=>({clientPuuid:p.id,riotId:p.riotId,teamId:p.teamId,championId:555,championName:'Pyke',playerSubteamId:null,win:j<5,kills:10,deaths:5,assists:15,damage:j===2?null:20000,gold:10000,healingToAllies:null,shieldingToAllies:null,augments:[1001,1010],excludedFromPerformance:false}))}));
cards.analysis = analyze(cards.roster.players,matches);
// Distinct synthetic groups, plus varied performance. The production card and selector are unchanged.
cards.analysis.groups=[];
cards.analysis.relations=[];
for(const ids of [['p0','p1','p2'],['p3','p4'],['p5','p6','p7','p8']]) cards.analysis.groups.push({players:ids,games:8,dates:4,sameCurrentTeam:true,label:'Possible group',matchIds:[],confirmedParty:false});
Object.values(cards.analysis.players).forEach((s,i)=>{s.games=30;s.winRate=[57,63,53,60,47,67,50,43,57,53][i];s.kda=[2.7,3.8,4.1,3.2,2.4,2.9,3.5,2.1,4.6,2.8][i];s.average={kills:8+i,deaths:5+i%3,assists:15+i};s.damageTypes={physical:i%3===0?84:18,magic:i%3===0?10:67,true:i%3===0?6:15,games:30};s.champions=[{championId:champions[i][0],games:12}];s.killParticipation=58+i*3;s.metricGames={...s.metricGames,participation:30,wins:30,damageShare:30};s.damagePerMinute=820+i*61;s.augments=[{id:1001,games:9},{id:1010,games:6},{id:1044,games:4}];});
cards.analysis.leaders=[{metric:'damage/min',players:['p0'],value:1320,comparedPlayers:10},{metric:'KDA',players:['p8'],value:4.6,comparedPlayers:10}];
cards.server = {scanId:'fixture',sequence:3,status:'partial',players:Object.fromEntries(cards.roster.players.map(p=>[p.id,{
  'player.profile':{scanId:'fixture',sequence:1,at:'2026-09-09',type:'player.profile',profile:{level:581}},
  'player.ranked':{scanId:'fixture',sequence:2,at:'2026-09-09',type:'player.ranked',entries:[]},
  'player.insights':{scanId:'fixture',sequence:3,at:'2026-09-09',type:'player.insights',scope:{queueId:2400,oldestObservedAt:1783535537257,newestObservedAt:1785678765259},stats:{games:0},byQueue:{1750:{games:30,kda:3.2,winRate:54}}},
}]))};
cards.local = Object.fromEntries(cards.roster.players.map((p,i)=>[p.id,{status:i===1?'partial':'sampled',loaded:6,rejected:i===1?2:0,cached:true,...(i===1?{message:'SGP history unavailable; retaining first page'}:{})}]));
cards.roster.players.forEach((p,i)=>{cards.server.players[p.id]['player.mastery.current']={scanId:'fixture',sequence:4,at:'2026-09-09',type:'player.mastery.current',champion:{championId:p.championId,level:12+i,points:150000+i*27000}};});
document.body.style.cssText='overflow:auto;padding:28px;max-width:1240px;margin:auto;background:#10151c';
mount(Preview,{target:document.getElementById('app')!,props:{cards}});
