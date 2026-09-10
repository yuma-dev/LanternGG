<script lang="ts">
 import {app} from '$lib/state.svelte';
 import {championInternal} from '$lib/config';
 import {cardView,profileIconUrl,type GroupMark} from '$lib/player-cards/presentation';
 import type {PlayerCardsState} from '$lib/player-cards/state.svelte';
 import type {Player} from '$lib/player-cards/types';
 import CardHint from './CardHint.svelte';
 import GroupBadge from './GroupBadge.svelte';
 let {player,cards,group,ally=true,activeGroup=null,onGroup=()=>{},augmentNames={}}:{player:Player;cards:PlayerCardsState;group?:GroupMark;ally?:boolean;activeGroup?:string|null;onGroup?:(key:string|null)=>void;augmentNames?:Record<number,string>}=$props();
 const champ=$derived(app.champions.find(c=>c.id===player.championId));
 const internal=$derived(championInternal(champ?.icon));
 const v=$derived(cardView(player,cards.server,cards.analysis));
 const progress=$derived(cards.local[player.id]);
 const n=(x:unknown,d=1)=>typeof x==='number'&&Number.isFinite(x)?x.toFixed(d):'-';
 const day=(x:number|null|undefined)=>x?new Date(x).toLocaleDateString(undefined,{day:'numeric',month:'short'}):'unknown';
 // The player's own summoner icon is the identity; the champion rides along as a corner badge.
 const avatar=$derived(profileIconUrl(player.profileIconId,champ?.icon)??champ?.icon??null);
 const span=$derived(v.stats?.oldestAt?` (${day(v.stats.oldestAt)} to ${day(v.stats.newestAt)})`:'');
 const sample=$derived(v.stats?`${v.source}, ${v.stats.games} games${span}.`:`No sample yet. Local ${progress?.status??'pending'}, public ${cards.server.status}.`);
 const rankLabel=$derived(v.rank?`${v.rank.tier} ${v.rank.division}`:Array.isArray(v.events['player.ranked']?.entries)&&v.events['player.ranked'].entries.length===0?'Unranked':'Rank pending');
 const partner=$derived((cards.analysis?.partners[player.id]??[])[0]);
 const queues=$derived(Object.entries(v.insight?.byQueue??{}).flatMap(([q,raw])=>{
  const s=raw as {games:number;kda:number|null;winRate:number|null};
  const name=({450:'ARAM',1700:'Arena',1750:'Arena',2400:'Mayhem'} as Record<string,string>)[q];
  return s.games>0&&name?[{name,text:`${s.games} games, ${n(s.winRate,0)}% wins, ${n(s.kda,2)} KDA`}]:[];
 }));
 // Every row shows its number outright; the hover only adds where the number came from.
 const rows=$derived([
  {label:'Damage / min',value:n(v.stats?.damagePerMinute??v.stats?.perMinute?.damage,0),detail:`Champion damage per minute. ${sample}`},
  ...(v.stats?.killParticipation!=null?[{label:'Kill share',value:`${n(v.stats.killParticipation,0)}%`,detail:`Share of team kills they took part in, across ${v.stats.metricGames?.participation??0} full scoreboards.`}]:[]),
  ...(v.championGames?[{label:`On ${champ?.name??'this pick'}`,value:`${v.championGames} games`,
    detail:v.stats?.champions?.slice(0,4).map(c=>`${app.champions.find(p=>p.id===c.championId)?.name??'Champion'}: ${c.games}`).join(', ')??sample}]:[]),
  ...(v.stats?.augments?.length&&augmentNames[v.stats.augments[0].id]?[{label:'Top augment',value:augmentNames[v.stats.augments[0].id],
    detail:`Most seen: ${v.stats.augments.slice(0,4).map(a=>`${augmentNames[a.id]??`#${a.id}`} (${a.games})`).join(', ')}. Counts only, not a rating.`}]:[]),
  ...(partner?[{label:'Plays with',value:partner.riotId.split('#')[0],detail:`${partner.games} games together over ${partner.dates} days. A past teammate, not a confirmed party.`}]:[]),
  ...(queues.length?[{label:queues[0].name,value:queues[0].text.split(',')[1].trim(),detail:queues.map(q=>`${q.name}: ${q.text}.`).join(' ')+' Public history, counted separately from Mayhem.'}]:[]),
 ].slice(0,5));
</script>
<article aria-label={player.riotId} style="--accent:{ally?'#70cdb7':'#cd8797'}" class:linked={!!activeGroup&&group?.key===activeGroup} class:dimmed={!!activeGroup&&group?.key!==activeGroup} class:self={player.isSelf}>
 <div class="art">{#if internal}<img src="https://ddragon.leagueoflegends.com/cdn/img/champion/loading/{internal}_0.jpg" alt="" onerror={e=>(e.currentTarget as HTMLImageElement).style.visibility='hidden'}/>{/if}</div>
 <div class="top">
  {#if group}<CardHint text={group.detail} label={`Possible ${group.label}`} onActive={active=>onGroup(active?group!.key:null)}><GroupBadge size={group.size} color={group.color} label={group.label}/></CardHint>{:else}<span></span>{/if}
  {#if player.isSelf}<span class="you">YOU</span>{/if}
 </div>
 <div class="content">
  <CardHint text={`${champ?.name??'Picking a champion'}${v.mastery?`, mastery ${v.mastery.level}`:''}. Level ${v.level??'unknown'}.`}>
   <span class="avatar">
    {#if avatar}<img class="face" src={avatar} alt="" onerror={e=>(e.currentTarget as HTMLImageElement).style.visibility='hidden'}/>{/if}
    {#if champ?.icon}<img class="pick" src={champ.icon} alt={champ.name}/>{/if}
    {#if v.mastery}<b class="mastery">{v.mastery.level}</b>{/if}
   </span>
  </CardHint>
  <h3 title={player.riotId}>{player.riotId.split('#')[0]}</h3>
  <p class="who"><span>{rankLabel}</span>{#if v.level}<i></i><span>Lv {v.level}</span>{/if}</p>

  <div class="numbers">
   <CardHint text={`Wins across ${v.stats?.metricGames?.wins??v.stats?.games??0} finished games. ${sample}`}>
    <span class="metric"><b class="mint">{n(v.stats?.winRate,0)}<small>%</small></b><span>win rate</span></span>
   </CardHint>
   <span class="split"></span>
   <CardHint text={`Kills plus assists over deaths. ${sample}`}>
    <span class="metric"><b class="gold">{n(v.stats?.kda,2)}</b><span>KDA</span></span>
   </CardHint>
  </div>
  <CardHint text={`Average kills, deaths and assists per game. ${sample}`}>
   <span class="avg">
    <span><b>{n(v.stats?.average?.kills)}</b><em>K</em></span>
    <span><b>{n(v.stats?.average?.deaths)}</b><em>D</em></span>
    <span><b>{n(v.stats?.average?.assists)}</b><em>A</em></span>
   </span>
  </CardHint>

  <div class="pills">
   {#each v.pills.slice(0,3) as pill}<CardHint text={pill.detail}><span class="pill {pill.tone}">{pill.label}</span></CardHint>{/each}
   {#if v.pills.length>3}<CardHint text={v.pills.slice(3).map(p=>`${p.label}: ${p.detail}`).join(' ')}><span class="pill">+{v.pills.length-3}</span></CardHint>{/if}
   {#if !v.stats}<span class="pill">{progress?.status==='loading'?'Reading the room':'No sample yet'}</span>{/if}
  </div>

  {#if v.stats}
  <dl class="rows">
   {#each rows as row}<CardHint text={row.detail}><span class="row"><dt>{row.label}</dt><dd>{row.value}</dd></span></CardHint>{/each}
  </dl>
  {/if}

  <CardHint text={sample}>
   <span class="foot"><i class:live={v.source==='Local Mayhem'}></i>{v.source==='Local Mayhem'?'Your history':v.source?'Public history':'Loading'}<em>{v.stats?.games??0} games</em></span>
  </CardHint>
 </div>
</article>
<style>
 article{position:relative;min-width:0;display:flex;flex-direction:column;border-radius:14px;background:#141922;
  border:1px solid #ffffff0d;overflow:hidden;transition:border-color .2s,box-shadow .2s,transform .2s}
 article.self{border-color:color-mix(in srgb,var(--accent) 40%,transparent)}
 article.linked{border-color:#dbe8ed55;box-shadow:0 0 0 1px #dbe8ed22}
 article.dimmed{opacity:.5}
 .art{position:absolute;inset:0 0 auto;height:56%;overflow:hidden;pointer-events:none}
 .art img{width:100%;height:100%;object-fit:cover;object-position:50% 16%;filter:brightness(.66) saturate(1.05);transform:scale(1.12);transform-origin:50% 22%;transition:transform .5s}
 article:hover .art img{transform:scale(1.17)}
 /* Light scrim at the very top for the badges, clear art through the middle, full fade into
    the card surface before the avatar sits on it. */
 .art:after{content:'';position:absolute;inset:0;background:linear-gradient(180deg,#141922cc 0%,#1419223d 14%,#14192300 30%,#141922b3 62%,#141922 97%)}
 .top{position:absolute;top:11px;left:11px;right:11px;z-index:2;display:flex;justify-content:space-between;align-items:flex-start;gap:6px}
 .you{font-size:8px;letter-spacing:1.4px;background:#0d151bcc;color:#b8eadb;border:1px solid #b8eadb40;border-radius:20px;padding:4px 8px}
 .content{position:relative;flex:1;display:flex;flex-direction:column;padding:68px 14px 13px;text-align:center}
 /* The footer sinks to the bottom so every card in a row lines up despite differing pill counts. */
 .content>:global(.hint:last-child){margin-top:auto}
 .avatar{position:relative;display:block;width:60px;height:60px;margin:0 auto}
 .avatar:before{content:'';position:absolute;inset:-26px;border-radius:50%;pointer-events:none;
  background:radial-gradient(closest-side,color-mix(in srgb,var(--accent) 22%,transparent),transparent)}
 .face{width:100%;height:100%;border-radius:50%;object-fit:cover;background:#0e141b;
  border:2px solid color-mix(in srgb,var(--accent) 65%,transparent);box-shadow:0 6px 20px #000a}
 .pick{position:absolute;right:-4px;bottom:-2px;width:23px;height:23px;border-radius:50%;object-fit:cover;border:2px solid #141922;background:#141922}
 .mastery{position:absolute;left:-3px;bottom:-1px;min-width:18px;height:18px;display:grid;place-items:center;padding:0 4px;
  border-radius:20px;background:#171d26;border:1px solid #ffffff14;color:#d8c69b;font-size:9px;font-weight:600}
 h3{margin:10px 0 0;font-size:16px;font-weight:650;letter-spacing:-.3px;color:#f4f7fa;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;text-shadow:0 2px 10px #000c,0 0 20px #000a}
 .who{margin:4px 0 0;display:flex;justify-content:center;align-items:center;gap:7px;font-size:9px;letter-spacing:.6px;color:#96a3b2;text-transform:uppercase;text-shadow:0 1px 8px #000c}
 .who i{width:2px;height:2px;border-radius:50%;background:#4d5967}
 .numbers{display:flex;align-items:center;justify-content:center;gap:4px;margin-top:14px}
 .numbers :global(.hint){flex:1;justify-content:center}
 .split{width:1px;align-self:stretch;background:linear-gradient(180deg,transparent,#ffffff14,transparent)}
 .metric{display:flex;flex-direction:column;align-items:center;gap:4px}
 .metric b{font-size:24px;font-weight:650;letter-spacing:-1px;line-height:1}
 .metric b small{font-size:13px;opacity:.65;margin-left:1px}
 .metric>span{font-size:8px;letter-spacing:1px;text-transform:uppercase;color:#7d8a99}
 .mint{color:#7fd9bd}.gold{color:#e9c184}
 .avg{display:flex;align-items:center;justify-content:center;gap:12px;margin-top:11px;white-space:nowrap}
 .avg>span{display:inline-flex;align-items:baseline;gap:3px}
 .avg b{color:#ccd6e0;font-weight:600;font-size:11px}
 .avg em{font-style:normal;font-size:8px;letter-spacing:.6px;color:#69747f}
 .pills{display:flex;flex-wrap:wrap;justify-content:center;gap:5px;margin-top:12px}
 .pill{display:block;padding:4px 8px;border-radius:20px;font-size:9px;line-height:1.3;border:1px solid #ffffff0e;background:#1e2732;color:#c3cbd5}
 .pill.mint{color:#a6d5c7;background:#72d6bd14;border-color:#72d6bd25}
 .pill.violet{color:#c6b6ed;background:#b497f216;border-color:#b497f228}
 .pill.gold{color:#e7c58c;background:#e7c58c14;border-color:#e7c58c26}
 .rows{margin:13px 0 0;padding:11px 0 0;border-top:1px solid #ffffff0c;display:flex;flex-direction:column;gap:1px}
 .rows :global(.hint){display:block;width:100%;border-radius:5px}
 .rows :global(.hint:hover){background:#ffffff07}
 .row{display:flex;align-items:baseline;justify-content:space-between;gap:8px;padding:3px 4px;font-size:10px;white-space:nowrap}
 dt{color:#7f8b99;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 dd{margin:0;color:#dbe3ec;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:58%}
 .foot{display:flex;align-items:center;gap:6px;margin-top:12px;padding-top:10px;border-top:1px solid #ffffff0c;width:100%;font-size:9px;color:#78848f;white-space:nowrap}
 .foot i{width:5px;height:5px;border-radius:50%;background:#5c6672;flex:none}
 .foot i.live{background:#6fd0b2;box-shadow:0 0 7px #6fd0b2aa}
 .foot em{font-style:normal;margin-left:auto;color:#93a0ad}
 @media(prefers-reduced-motion:reduce){article,.art img{transition:none}}
 /* Overlay cards sit over gameplay, so they tighten up and drop the deepest padding. */
 :global(.overlay-cards) .content{padding:62px 12px 11px}
 :global(.overlay-cards) .avatar{width:46px;height:46px}
 :global(.overlay-cards) h3{font-size:14px;margin-top:8px}
 :global(.overlay-cards) .metric b{font-size:21px}
 :global(.overlay-cards) .numbers{margin-top:10px}
 :global(.overlay-cards) .rows{margin-top:10px;padding-top:9px}
 :global(.overlay-cards) .foot{margin-top:9px;padding-top:8px}
</style>
