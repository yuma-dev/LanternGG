import type { ScanEvent, ServerState, Stats } from './types';
export const emptyServer = (): ServerState => ({scanId:null, sequence:0, status:'loading', players:{}});
export function reduceServer(state: ServerState, event: ScanEvent): ServerState {
  if (!event || typeof event.scanId !== 'string' || !Number.isInteger(event.sequence) || typeof event.type !== 'string' || typeof event.at !== 'string') throw new Error('Invalid scan event');
  if (state.scanId && event.scanId !== state.scanId || event.sequence <= state.sequence) return state;
  if (!state.scanId && (event.type !== 'accepted' || event.streamVersion !== 1)) throw new Error('Unsupported scan stream');
  const next = {...state, scanId:event.scanId, sequence:event.sequence};
  if (event.playerId) {
    const previous = state.players[event.playerId] ?? {};
    // Section errors remain separately keyed, while each insight snapshot replaces its predecessor.
    const key = event.type === 'player.error' ? `${event.type}.${event.stage}` : event.type;
    next.players = {...state.players, [event.playerId]: {...previous, [key]:event}};
  } else if (event.type === 'relations') next.relations = event;
  else if (event.type === 'comparison') next.comparison = event;
  else if (event.type === 'error') { next.status = 'error'; next.error = event.code ?? 'Scan failed'; }
  else if (event.type === 'complete') next.status = event.partial ? 'partial' : 'complete';
  return next;
}
export function selectStats(local: Stats | undefined, server: ScanEvent | undefined) {
  if (local && local.games > 0) return {source:'Local Mayhem', stats:local};
  if (server?.scope?.queueId === 2400 && server?.stats?.games > 0) return {source:'Public Mayhem', stats:server.stats};
  return null;
}
