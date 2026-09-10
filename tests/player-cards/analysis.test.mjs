import { test } from 'node:test';
import assert from 'node:assert/strict';
import { analyze } from '../../src/lib/player-cards/analysis.ts';
import { emptyServer, reduceServer, selectStats } from '../../src/lib/player-cards/reducer.ts';
import { scanPlayers } from '../../src/lib/player-cards/scan-client.ts';

const roster = Array.from({length:10}, (_,i) => ({id:`p${i}`,clientPuuid:`p${i}`,riotId:`Player${i}#EUW`,championId:555,teamId:i<5?100:200,isSelf:i===0}));
const match = (id, changes = {}) => ({schemaVersion:1,source:'riot_sgp',platform:'EUW1',matchId:`EUW1_${id}`,queueId:2400,fetchedAt:Date.now(),startAt:1788960000000+id*86400000,endAt:1788961200000+id*86400000,timeQuality:'estimated',durationSeconds:1200,
  participants:roster.map(p => ({clientPuuid:p.clientPuuid,riotId:p.riotId,teamId:p.teamId,playerSubteamId:null,championId:555,championName:'Pyke',win:p.teamId===100,kills:10,deaths:0,assists:20,damage:20000,gold:15000,healingToAllies:null,shieldingToAllies:null,augments:[1001,1001],excludedFromPerformance:false})),...changes});
test('damage composition ignores incomplete records and preserves real zero components',()=>{
  const a=match(1),b=match(2),c=match(3);
  Object.assign(a.participants[0],{physicalDamage:80,magicDamage:20,trueDamage:0});
  Object.assign(b.participants[0],{physicalDamage:0,magicDamage:100,trueDamage:0});
  Object.assign(c.participants[0],{physicalDamage:9000,magicDamage:null,trueDamage:0});
  const result=analyze(roster,[a,b,c,a]).players.p0;
  assert.deepEqual(result.damageTypes,{physical:40,magic:60,true:0,games:2});
  assert.deepEqual(result.average,{kills:10,deaths:0,assists:20});
  assert.equal(analyze(roster,[c]).players.p0.damageTypes,null);
});
test('deduplicates shared matches, preserves zeros, and retains tied leaders', () => {
  const games = Array.from({length:5},(_,i)=>match(i));
  const a = analyze(roster,[...games,...games]);
  assert.equal(a.players.p0.games,5); assert.equal(a.players.p0.kda,150);
  assert.equal(a.players.p0.winRate,100); assert.equal(a.players.p0.damagePerMinute,1000);
  assert.equal(a.players.p0.killParticipation,60); assert.equal(a.players.p0.damageShare,20);
  assert.equal(a.players.p0.augments[0].games,5);
  assert.equal(a.leaders.find(l=>l.metric==='KDA').players.length,10);
  assert.equal(a.relations.find(r=>r.players.join(',')==='p0,p1').games,5);
  assert.ok(a.relations.every(r=>r.confirmedParty===false));
  assert.ok(!a.relations.some(r=>r.players.includes('p0')&&r.players.includes('p5')));
});
test('missing metrics and teammates do not become zeros or inflated shares', () => {
  const g=match(1); g.participants[0].damage=null; g.participants[0].win=null;
  g.participants[1].kills=null;
  const a=analyze(roster,[g]);
  assert.equal(a.players.p0.damagePerMinute,null); assert.equal(a.players.p0.winRate,null);
  assert.equal(a.players.p0.kda,30); assert.equal(a.players.p0.killParticipation,null);
  assert.equal(a.players.p1.damageShare,null); assert.equal(a.leaders.length,0);
  g.participants.pop(); assert.equal(analyze(roster,[g]).players.p0.killParticipation,null);
});
test('queue and remake exclusions, changed aliases and platform separation', () => {
  const g=match(1), old=match(2,{queueId:1750}), short=match(3,{durationSeconds:200});
  const other=match(1,{platform:'NA1',matchId:'NA1_1'});
  const renamed=roster.map(p=>({...p,riotId:'Renamed#EUW'}));
  assert.equal(analyze(renamed,[g,old,short,other]).players.p0.games,2);
  g.participants[0].excludedFromPerformance=true;
  assert.equal(analyze(roster,[g]).players.p0.games,0);
});
test('no transitive trio; previous teammates remain historical on opposite current teams', () => {
  const a=match(1), b=match(2), c=match(3), d=match(4);
  for(const g of [a,b]) g.participants=g.participants.filter(p=>p.clientPuuid!=='p2');
  for(const g of [c,d]) g.participants=g.participants.filter(p=>p.clientPuuid!=='p0');
  const changed=roster.slice(0,3).map(p=>({...p,teamId:p.id==='p0'?200:100}));
  const result=analyze(changed,[a,b,c,d]);
  assert.equal(result.groups.length,0);
  assert.equal(result.relations.find(r=>r.players.includes('p0')).label,'Previous teammates');
});
test('samples cap at latest 30; fewer than five metric samples cannot lead',()=>{
  const games=Array.from({length:40},(_,i)=>match(i));
  for (const g of games.slice(0,36)) g.participants[0].damage=null;
  const a=analyze(roster,games); assert.equal(a.players.p0.games,30);
  assert.equal(a.leaders.find(l=>l.metric==='damage/min').comparedPlayers,9);
});
const event=(sequence,type,rest={})=>({scanId:'scan',sequence,type,at:'2026-09-09T12:00:00Z',...rest});
test('snapshots replace; errors do not erase profile; server never erases valid local Mayhem',()=>{
  let s=reduceServer(emptyServer(),event(1,'accepted',{streamVersion:1}));
  s=reduceServer(s,event(2,'player.profile',{playerId:'p0',profile:{level:581}}));
  s=reduceServer(s,event(3,'player.error',{playerId:'p0',stage:'ranked',code:'unavailable'}));
  s=reduceServer(s,event(4,'player.insights',{playerId:'p0',scope:{queueId:2400},stats:{games:5,kda:2},pills:[{id:'old'}]}));
  s=reduceServer(s,event(5,'player.insights',{playerId:'p0',scope:{queueId:2400},stats:{games:0,kda:null},recent:{games:30,kda:9},pills:[]}));
  const local=analyze(roster,[match(1)]).players.p0;
  assert.equal(selectStats(local,s.players.p0['player.insights']).stats.kda,30);
  assert.equal(selectStats(undefined,s.players.p0['player.insights']),null);
  assert.equal(s.players.p0['player.profile'].profile.level,581);
  assert.deepEqual(s.players.p0['player.insights'].pills,[]);
  assert.equal(reduceServer(s,event(2,'player.profile',{playerId:'p0',profile:null})),s);
  assert.equal(reduceServer(s,{...event(20,'complete'),scanId:'obsolete'}),s);
});
test('stream reader handles every UTF-8 byte boundary and EOF without newline',async()=>{
  const saved=globalThis.fetch;
  const bytes=new TextEncoder().encode(JSON.stringify(event(1,'accepted',{streamVersion:1,riotId:'Üñï#EUW'}))+'\n\n'+JSON.stringify(event(2,'complete')));
  globalThis.fetch=async()=>new Response(new ReadableStream({start(c){for(const byte of bytes)c.enqueue(new Uint8Array([byte]));c.close();}}));
  try { const events=[]; for await (const e of scanPlayers('http://fixture',{}, {signal:new AbortController().signal})) events.push(e); assert.equal(events[0].riotId,'Üñï#EUW'); assert.equal(events.length,2); }
  finally {globalThis.fetch=saved;}
});
test('stream reader rejects interrupted, malformed and HTTP-failed streams',async()=>{
  const saved=globalThis.fetch;
  try {
    for(const [body,status,pattern] of [[JSON.stringify(event(1,'accepted',{streamVersion:1})),200,/interrupted/],['{bad}\n',200,/JSON/],['',429,/429/]]) {
      globalThis.fetch=async()=>new Response(body,{status});
      await assert.rejects(async()=>{for await(const e of scanPlayers('http://fixture',{}, {signal:new AbortController().signal}))void e;},pattern);
    }
  } finally {globalThis.fetch=saved;}
});
