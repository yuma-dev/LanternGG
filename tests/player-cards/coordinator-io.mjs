// Controlled transports for lifecycle tests; no native or network requests are made.
export const control = {roster:null, requests:[], streams:[]};
export const getPlayerRoster = async () => structuredClone(control.roster);
export const getPlayerHistoryPage = (scope, player, start, count) => new Promise((resolve,reject) => {
  control.requests.push({scope,player,start,count,resolve,reject,settled:false});
});
export async function* scanPlayers(_base,body,{signal}) {
  let release;
  const gate = new Promise(resolve => {release=resolve;});
  const id = `scan-${control.streams.length}`;
  control.streams.push({id,body,signal,release});
  yield {scanId:id,sequence:1,type:'accepted',at:'2026-09-09',streamVersion:1};
  // Intentionally deliver after abort too: the consumer must reject obsolete generations.
  await gate;
  yield {scanId:id,sequence:2,type:'player.insights',at:'2026-09-09',playerId:body.players[0].id,scope:{queueId:2400},stats:{games:0,kda:null}};
  yield {scanId:id,sequence:3,type:'complete',at:'2026-09-09',partial:true};
}
