import {test} from 'node:test';
import assert from 'node:assert/strict';
import {OverlayRosterPolicy} from '../../src/lib/player-cards/overlay-policy.ts';
test('loading defaults to Players; gameplay dismisses once and allows manual reopening',()=>{
 const p=new OverlayRosterPolicy();
 const r={scope:'account',phase:'GameStart',gameplayStarted:false};
 assert.equal(p.update({...r,phase:'Lobby'}),null);
 assert.equal(p.update(r),'players');
 assert.equal(p.update({...r,phase:'InProgress'}),null);
 assert.equal(p.update({...r,phase:'InProgress',gameplayStarted:true}),'build');
 // Null means preserve the user's tab, including manually reopened Players.
 assert.equal(p.update({...r,phase:'InProgress',gameplayStarted:true}),null);
 assert.equal(p.update({...r,phase:'Reconnect',gameplayStarted:false}),null);
 assert.equal(p.update({...r,phase:'Lobby'}),null);
 assert.equal(p.update(r),'players');
});
test('starting the app mid-game does not default to Players',()=>{
 assert.equal(new OverlayRosterPolicy().update({scope:'a',phase:'InProgress',gameplayStarted:true}),'build');
});
