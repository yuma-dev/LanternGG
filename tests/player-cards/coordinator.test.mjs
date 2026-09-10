import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFile, writeFile, mkdir, unlink } from 'node:fs/promises';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';
import { analyze } from '../../src/lib/player-cards/analysis.ts';
import { control } from './coordinator-io.mjs';

// Compile the real coordinator with Svelte's server rune transform (plain state), replacing
// only external transports. Browser preview separately exercises the reactive rendering.
const source = await readFile(new URL('../../src/lib/player-cards/state.svelte.ts',import.meta.url),'utf8');
const js = ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ESNext}}).outputText;
let compiled = compileModule(js,{generate:'server',filename:'state.svelte.js'}).js.code;
for (const [from,to] of [['../tauri','./coordinator-io.mjs'],['./scan-client','./coordinator-io.mjs'],['../config','../../src/lib/config.ts'],['./reducer','../../src/lib/player-cards/reducer.ts']]) {
  compiled = compiled.replace(`from '${from}'`,`from '${new URL(to,import.meta.url).href}'`);
}
const tempDir = new URL('../../.svelte-kit/player-card-tests/',import.meta.url);
await mkdir(tempDir,{recursive:true});
const moduleFile = new URL(`state-${process.pid}.mjs`,tempDir);
await writeFile(moduleFile,compiled);
const {PlayerCardsState} = await import(moduleFile.href);
after(()=>unlink(moduleFile));
const sleep = ms=>new Promise(r=>setTimeout(r,ms));
async function until(predicate) {for(let i=0;i<100;i++){if(predicate())return;await sleep(5);}throw new Error('Timed out waiting for coordinator');}
const players=Array.from({length:10},(_,i)=>({id:`p${i}`,clientPuuid:`p${i}`,riotId:`Player${i}#EUW`,teamId:i<5?100:200,championId:555,isSelf:i===0}));
const roster=(n=10,phase='InProgress',scope='account-one')=>({scope,platform:'euw1',phase,queueId:2400,players:players.slice(0,n)});
const page=request=>({consumed:request.count,rejected:0,cached:false,fetchedAt:Date.now(),matches:Array.from({length:request.count},(_,i)=>({schemaVersion:1,source:'riot_sgp',platform:'EUW1',matchId:`EUW1_${request.start+i}`,queueId:2400,fetchedAt:Date.now(),startAt:1788960000000-(request.start+i)*86400000,endAt:1788961200000-(request.start+i)*86400000,timeQuality:'observed',durationSeconds:1200,
  participants:players.map(p=>({clientPuuid:p.id,riotId:p.riotId,teamId:p.teamId,championId:555,playerSubteamId:null,championName:'Pyke',win:true,kills:10,deaths:5,assists:20,damage:20000,augments:[1001],excludedFromPerformance:false}))}))});
const nativeWorker=globalThis.Worker;
function createState() {
  control.requests=[];control.streams=[];
  globalThis.Worker=class {postMessage(data){queueMicrotask(()=>this.onmessage?.({data:{...data,analysis:analyze(data.roster,data.matches)}}));}terminate(){this.onmessage=null;}};
  const state=new PlayerCardsState(), stop=state.start();
  return {state,stop:()=>{stop();globalThis.Worker=nativeWorker;}};
}
async function poll(state,next) {clearTimeout(state.pollTimer);control.roster=next;await state.poll();}
async function drain(state,fail=()=>false) {
  for(let i=0;i<100;i++) {
    for(const r of control.requests.filter(r=>!r.settled)) {r.settled=true; if(fail(r))r.reject(new Error('SGP history access denied'));else r.resolve(page(r));}
    if(Object.values(state.local).length && Object.values(state.local).every(p=>p.status!=='loading'))return;
    await sleep(5);
  }
  throw new Error('Local pages did not settle');
}
test('five-player lobby expands without duplicate local work; cancellation rejects late events and worker replies',async()=>{
  control.roster=roster(5,'ChampSelect'); const {state,stop}=createState();
  try {
    await until(()=>control.requests.length===3 && control.streams.length===1);
    const oldGeneration=state.generation;
    await poll(state,roster(0,'GameStart'));
    assert.equal(state.roster.players.length,5);
    assert.equal(state.generation,oldGeneration);
    assert.equal(control.streams[0].signal.aborted,false);
    await poll(state,roster()); await until(()=>control.streams.length===2);
    assert.equal(control.streams[0].signal.aborted,true);
    assert.deepEqual(control.streams[0].body.players.map(p=>p.id),control.streams[1].body.players.slice(0,5).map(p=>p.id));
    await drain(state); await until(()=>state.analysis?.players.p0?.games===30);
    assert.equal(control.requests.length,20);
    assert.equal(new Set(control.requests.map(r=>`${r.player}:${r.start}`)).size,20);
    assert.equal(control.requests.slice(0,10).every(r=>r.start===0),true);
    control.streams[0].release(); control.streams[1].release();
    await until(()=>state.server.status==='partial');
    assert.equal(state.server.scanId,'scan-1'); assert.equal(state.analysis.players.p0.games,30);
    const before=state.analysis;
    state.worker.onmessage({data:{generation:oldGeneration,revision:999,analysis:{players:{}}}});
    assert.equal(state.analysis,before);
    const swapped=roster(); swapped.players=swapped.players.map((p,i)=>({...p,championId:i===0?27:p.championId}));
    await poll(state,swapped); await until(()=>state.local.p0?.status==='sampled');
    assert.equal(control.requests.length,20); assert.equal(state.roster.players[0].id,'p0');
    await poll(state,roster(0,'EndOfGame'));
    assert.equal(state.pages.size,0); assert.equal(state.analysis,null); assert.equal(state.server.status,'idle');
  } finally {stop();}
});
test('local section failures preserve other players and partial first pages; account switch starts fresh',async()=>{
  control.roster=roster(5); const {state,stop}=createState();
  try {
    await until(()=>control.requests.length===3);
    await drain(state,r=>r.player==='p0'||r.player==='p1'&&r.start===20);
    assert.equal(state.local.p0.status,'error'); assert.equal(state.local.p1.status,'partial');
    assert.equal(state.local.p1.loaded,20); assert.equal(state.local.p2.status,'sampled');
    const previous=control.requests.length;
    await poll(state,roster(5,'ChampSelect','account-two')); await until(()=>control.requests.length>previous);
    assert.equal(state.analysis,null); assert.ok(control.requests.slice(previous).every(r=>r.scope==='account-two'));
    await drain(state);
    assert.equal(state.local.p0.status,'sampled');
  } finally {stop();}
});

test('rapid champion swaps update immediately without restarting local work and debounce public enrichment',async()=>{
 control.roster=roster(5,'ChampSelect');const {state,stop}=createState();
 try {
  await until(()=>control.requests.length===3&&control.streams.length===1);
  const generation=state.generation;
  state.server.players.p0={'player.profile':{type:'player.profile',profile:{level:90}}};
  for(const championId of [27,103,222]){
   const r=roster(5,'ChampSelect');r.players=r.players.map((p,i)=>({...p,championId:i?555:championId}));
   await poll(state,r);
   assert.equal(state.roster.players[0].championId,championId);
   assert.equal(state.generation,generation);
   assert.equal(control.requests.length,3);
  }
  assert.equal(control.streams.length,1);
  await sleep(650);
  assert.equal(control.streams.length,2);
  assert.equal(control.streams[1].body.players[0].championId,222);
  assert.equal(state.server.players.p0['player.profile'].profile.level,90);
  control.streams[0].release();await sleep(10);
  assert.notEqual(state.server.scanId,'scan-0');
  await drain(state);assert.equal(state.local.p0.loaded,30);
 }finally{stop();}
});
test('client disconnection stops local scheduling while the public scan finishes',async()=>{
  control.roster=roster(5);const {state,stop}=createState();
  try {
    await until(()=>control.requests.length===3 && control.streams.length===1);
    const generation=state.generation;
    await poll(state,{scope:'',platform:null,phase:'None',queueId:null,players:[]});
    assert.equal(state.roster.players.length,5);assert.equal(state.roster.phase,'Disconnected');
    assert.equal(state.generation,generation);assert.equal(control.streams[0].signal.aborted,false);
    for(const r of control.requests){r.settled=true;r.resolve(page(r));}
    control.streams[0].release();await until(()=>state.server.status==='partial');
    assert.equal(control.requests.length,3);assert.ok(Object.values(state.local).every(p=>p.status==='interrupted'));
  } finally {stop();}
});
