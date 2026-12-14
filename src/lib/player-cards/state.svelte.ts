import { getPlayerHistoryPage, getPlayerRoster, getSettings } from '../tauri';
import { DATA_BASE } from '../config';
import { emptyServer, reduceServer } from './reducer';
import { scanPlayers } from './scan-client';
import type { Analysis, HistoryPage, LocalMatch, Player, Roster } from './types';

interface LocalProgress { status: string; loaded: number; rejected: number; cached: boolean; message?: string }
export class PlayerCardsState {
  roster = $state<Roster>({scope:'',platform:null,phase:'None',queueId:null,players:[]});
  server = $state(emptyServer());
  local = $state<Record<string, LocalProgress>>({});
  analysis = $state<Analysis | null>(null);
  error = $state<string | null>(null);
  // EUW self/other-player SGP payloads and LCU parity validated on 2026-09-09.
  localEnabled = $state(true);
  generation = 0;
  private active = false;
  private pollTimer?: ReturnType<typeof setTimeout>;
  private deadline?: ReturnType<typeof setTimeout>;
  private analysisTimer?: ReturnType<typeof setTimeout>;
  private controller?: AbortController;
  private worker?: Worker;
  private signature = '';
  private championSignature = '';
  private enrichmentTimer?: ReturnType<typeof setTimeout>;
  private serverRevision = 0;
  private revision = 0;
  private appliedRevision = 0;
  private cooldown = 0;
  private failures = 0;
  private pages = new Map<string, {at:number; promise:Promise<HistoryPage>}>();
  private matches = new Map<string, LocalMatch>();

  start() {
    this.active = true;
    this.worker = new Worker(new URL('./analysis.worker.ts', import.meta.url), {type:'module'});
    this.worker.onmessage = ({data}) => {
      if (this.active && data.generation === this.generation && data.revision >= this.appliedRevision) {
        this.appliedRevision = data.revision; this.analysis = data.analysis;
      }
    };
    this.worker.onerror = () => {
      for (const id of Object.keys(this.local)) this.local[id] = {...this.local[id], status:'error', message:'Local analysis failed'};
    };
    void this.poll();
    return () => this.stop();
  }
  private stop() {
    this.active = false; this.generation++; this.controller?.abort(); this.worker?.terminate();
    clearTimeout(this.pollTimer); clearTimeout(this.deadline); clearTimeout(this.analysisTimer);
    clearTimeout(this.enrichmentTimer);
  }
  private async poll() {
    try {
      const roster = await getPlayerRoster();
      if (!this.active) return;
      const recovered = this.failures >= 3;
      this.failures = 0; this.error = null;
      if (!roster.scope && this.roster.players.length) {
        // A lost local client cannot invalidate an already submitted public roster.
        this.pages.clear(); this.matches.clear(); this.localEnabled = false;
        this.roster = {...this.roster, scope:'', phase:'Disconnected'};
        this.error = 'League client disconnected; showing the last visible roster';
        for (const id of Object.keys(this.local)) if (this.local[id].status === 'loading') {
          this.local[id] = {...this.local[id],status:'interrupted',message:'League client disconnected'};
        }
        return;
      }
      // Gameflow may briefly omit teams during the champion-select → loading handoff.
      if(roster.scope===this.roster.scope && roster.phase==='GameStart' && !roster.players.length && this.roster.players.length) {
        this.roster={...this.roster,phase:roster.phase}; return;
      }
      const signature = JSON.stringify([roster.scope, roster.queueId, roster.players.map(p => [p.id,p.riotId,p.teamId]).sort()]);
      const champions = JSON.stringify(roster.players.map(p=>[p.id,p.championId]).sort());
      const changedChampions = champions !== this.championSignature;
      this.championSignature = champions;
      const changedAccount = roster.scope !== this.roster.scope;
      const leftMatch = ['InProgress','Reconnect','GameStart'].includes(this.roster.phase) && !['InProgress','Reconnect','GameStart'].includes(roster.phase);
      this.roster = roster;
      if (changedAccount) { this.pages.clear(); this.localEnabled = roster.platform === 'euw1'; this.matches.clear(); this.analysis = null; this.server = emptyServer(); }
      if (leftMatch) { this.pages.clear(); this.matches.clear(); this.analysis = null; }
      if (signature !== this.signature || recovered) { this.signature = signature; this.scan(); }
      else if(changedChampions) {
        // Roster art is already updated. Only champion-specific public enrichment needs refreshing.
        this.controller?.abort(); this.serverRevision++; clearTimeout(this.deadline);
        clearTimeout(this.enrichmentTimer);
        this.enrichmentTimer=setTimeout(()=>{if(this.active)this.startServer($state.snapshot(this.roster),this.generation)},600);
      }
    } catch (e) {
      if (!this.active) return;
      this.error = String(e);
      // A transient roster read does not tear down a useful scan; repeated failures do.
      if (++this.failures === 3) {
        this.generation++; this.controller?.abort();
        this.server = {...this.server, status:'interrupted'};
        for (const id of Object.keys(this.local)) if (this.local[id].status === 'loading') this.local[id] = {...this.local[id],status:'interrupted'};
      }
    } finally { if (this.active) this.pollTimer = setTimeout(() => void this.poll(), this.roster.phase==='ChampSelect'?500:['GameStart','InProgress','Reconnect'].includes(this.roster.phase)?1000:3000); }
  }
  retry() { this.scan(); }
  private scan() {
    const generation = ++this.generation;
    clearTimeout(this.enrichmentTimer);
    this.controller?.abort(); clearTimeout(this.deadline); clearTimeout(this.analysisTimer);
    this.controller = new AbortController();
    this.server = {...emptyServer(),players:Object.fromEntries(this.roster.players.filter(p=>this.server.players[p.id]).map(p=>[p.id,this.server.players[p.id]]))}; this.local = {}; this.appliedRevision = 0;
    if (!this.roster.players.length || !this.roster.platform) { this.server.status = 'idle'; this.analysis = null; this.matches.clear(); return; }
    // Completed source samples survive roster/champion updates; refreshes replace them in place.
    for (const [id, m] of this.matches) if (Date.now()-m.fetchedAt >= 75_000) this.matches.delete(id);
    const roster = $state.snapshot(this.roster);
    this.startServer(roster,generation);
    if (this.localEnabled) { this.analyze(generation,roster.players); void this.scanLocal(roster, generation); }
  }
  private startServer(roster:Roster,generation:number) {
    this.controller?.abort();clearTimeout(this.deadline);
    this.controller=new AbortController();
    this.server={...emptyServer(),players:this.server.players};
    const revision=++this.serverRevision,signal=this.controller.signal;
    this.deadline=setTimeout(()=>this.controller?.abort(),600_000);
    void this.scanServer(roster,generation,signal,revision);
  }
  private async scanServer(roster: Roster, generation: number, signal: AbortSignal, revision:number) {
    // Opt-out (Settings > Privacy): never send the roster to the LanternGG server.
    const settings = await getSettings().catch(() => null);
    if (settings && !settings.playerCardsServer) {
      if (generation === this.generation && revision === this.serverRevision) { clearTimeout(this.deadline); this.server = {...emptyServer(), status:'idle'}; }
      return;
    }
    try {
      for await (const event of scanPlayers(DATA_BASE, {
        platform:roster.platform, mode:'mayhem', depth:'standard', matchCount:30, timelineMatches:0, includeChallenges:true,
        players:roster.players.map(p => ({id:p.id,riotId:p.riotId,teamId:p.teamId,...(p.championId > 0 ? {championId:p.championId} : {})})),
      }, {signal})) {
        if (generation !== this.generation || revision!==this.serverRevision || !this.active) return;
        if (event.playerId && !roster.players.some(p => p.id === event.playerId)) continue;
        this.server = reduceServer(this.server, event);
      }
    } catch (e) {
      if (generation === this.generation && revision===this.serverRevision && this.active) this.server = {...this.server, status:'error', error:signal.aborted ? 'Scan timed out' : String(e)};
    } finally { if (generation === this.generation && revision===this.serverRevision) clearTimeout(this.deadline); }
  }
  private page(scope: string, p: Player, start: number) {
    const key = `${scope}:${p.clientPuuid}:${start}`;
    const cached = this.pages.get(key);
    if (cached && Date.now()-cached.at < 75_000) return cached.promise;
    const promise = getPlayerHistoryPage(scope,p.clientPuuid,start,start === 0 ? 20 : 10);
    this.pages.set(key,{at:Date.now(),promise});
    void promise.catch(() => { if (this.pages.get(key)?.promise === promise) this.pages.delete(key); });
    if (this.pages.size > 100) this.pages.delete(this.pages.keys().next().value!);
    return promise;
  }
  private analyze(generation: number, roster: Player[]) {
    clearTimeout(this.analysisTimer);
    this.analysisTimer = setTimeout(() => {
      if (generation === this.generation) this.worker?.postMessage({generation,revision:++this.revision,roster,matches:[...this.matches.values()]});
    }, 150);
  }
  private async scanLocal(roster: Roster, generation: number) {
    const alive = () => this.active && generation === this.generation && roster.scope === this.roster.scope;
    const more = new Set(roster.players.map(p => p.id));
    const seen = new Map<string, Set<string>>();
    for (const p of roster.players) this.local[p.id] = {status:'loading',loaded:0,rejected:0,cached:false};
    // Fair first pages: all visible players get a page before any player deepens.
    for (const start of [0,20]) {
      const queue = roster.players.filter(p => more.has(p.id));
      await Promise.all(Array.from({length:Math.min(3,queue.length)}, async () => {
        while (queue.length && alive()) {
          const p = queue.shift()!;
          try {
            if (Date.now() < this.cooldown) throw new Error('SGP cooldown active; retry later');
            const page = await this.page(roster.scope,p,start);
            if (!alive()) return;
            const ids = seen.get(p.id) ?? new Set<string>();
            const before = ids.size;
            for (const m of page.matches) { ids.add(m.matchId); this.matches.set(`${m.platform}:${m.matchId}`,m); }
            seen.set(p.id,ids);
            const rejected = this.local[p.id].rejected + page.rejected;
            const repeated = ids.size === before && page.consumed > 0;
            const done = start === 20 || page.consumed < 20 || ids.size === before;
            if (done) more.delete(p.id);
            this.local[p.id] = {status:done ? rejected > 0 || repeated ? 'partial' : ids.size ? 'sampled' : 'empty' : 'loading', loaded:ids.size,rejected,cached:page.cached,
              ...(ids.size === before && page.consumed > 0 ? {message:'No new valid matches in page; stopped'} : {})};
            this.analyze(generation,roster.players);
          } catch (e) {
            if (!alive()) return;
            const message = String(e), retry = message.match(/retry after (\d+) seconds/);
            if (retry) this.cooldown = Date.now() + Number(retry[1])*1000;
            more.delete(p.id);
            this.local[p.id] = {...this.local[p.id],status:this.local[p.id].loaded ? 'partial' : 'error',message};
          }
        }
      }));
      if (!alive()) return;
    }
  }
}
