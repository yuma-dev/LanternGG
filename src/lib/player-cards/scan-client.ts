import type { ScanEvent } from './types';

// Port of lantern-server/examples/match-scan-client.js (2026-09-09).
export async function* scanPlayers(baseUrl: string, body: unknown, {signal}: {signal: AbortSignal}) {
  const response = await fetch(baseUrl.replace(/\/$/, '') + '/api/match/scan', {
    method:'POST', signal,
    headers:{'Content-Type':'application/json', Accept:'application/x-ndjson'}, body:JSON.stringify(body),
  });
  if (!response.ok) {
    const retry = response.headers.get('Retry-After');
    throw new Error(`Scan HTTP ${response.status}${retry ? `; retry after ${retry} seconds` : ''}`);
  }
  if (!response.body) throw new Error('Scan response has no stream');
  const reader = response.body.getReader(), decoder = new TextDecoder('utf-8', {fatal:true});
  let buffer = '', complete = false;
  try {
    for (;;) {
      const {value, done} = await reader.read();
      buffer += decoder.decode(value, {stream:!done});
      if (buffer.length > 1_048_576) throw new Error('Scan event exceeds buffer limit');
      let end;
      while ((end = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0,end).trim(); buffer = buffer.slice(end+1);
        if (line) { const event = JSON.parse(line) as ScanEvent; complete ||= event.type === 'complete'; yield event; }
      }
      if (done) {
        if (buffer.trim()) { const event = JSON.parse(buffer) as ScanEvent; complete ||= event.type === 'complete'; yield event; }
        if (!complete) throw new Error('Server stream interrupted before completion');
        break;
      }
    }
  } finally { await reader.cancel().catch(() => {}); reader.releaseLock(); }
}
