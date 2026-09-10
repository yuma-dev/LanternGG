import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import ts from 'typescript';
const source=await readFile(new URL('../../src/lib/player-cards/presentation.ts',import.meta.url),'utf8');
const js=ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ESNext}}).outputText.replace("'./reducer'",JSON.stringify(new URL('../../src/lib/player-cards/reducer.ts',import.meta.url).href));
const {groupMarks}=await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
const roster=Array.from({length:6},(_,i)=>({id:`p${i}`,riotId:`P${i}#EUW`,teamId:i<3?100:200}));
const relation=(players,games=5)=>({players,games,dates:3,sameCurrentTeam:true});
test('group colors follow membership, keep opposing groups distinct, and never infer a transitive trio',()=>{
 const analysis={groups:[],relations:[relation(['p0','p1']),relation(['p1','p2']),relation(['p3','p4'])]};
 const marks=groupMarks(roster,analysis);
 assert.equal(marks.p0.color,marks.p1.color);
 assert.equal(marks.p2,undefined);
 assert.notEqual(marks.p0.color,marks.p3.color);
 assert.equal(marks.p0.label,'Duo');
 assert.match(marks.p0.detail,/does not confirm/);
 assert.deepEqual(groupMarks([...roster].reverse(),analysis),marks);
});
test('observed trio replaces its pair markers; opposing-team relationships receive no party marker',()=>{
 const marks=groupMarks(roster,{groups:[relation(['p0','p1','p2'])],relations:[relation(['p0','p1']),relation(['p2','p3'])]});
 assert.equal(marks.p0.label,'Trio'); assert.equal(marks.p2.key,marks.p0.key);assert.equal(marks.p3,undefined);
});
