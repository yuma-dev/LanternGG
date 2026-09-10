<script lang="ts">
 import {app} from '$lib/state.svelte';
 import {cardView,profileIconUrl,type GroupMark} from '$lib/player-cards/presentation';
 import type {PlayerCardsState} from '$lib/player-cards/state.svelte';
 import type {Player} from '$lib/player-cards/types';
 import GroupBadge from './GroupBadge.svelte';
 /**
  * Desktop resting state: one small row per player. It shows only what is readable at a glance
  * (who, what they picked, party clue, win rate, KDA); the full card is the hover detail.
  */
 let {player,cards,group,ally=true,dimmed=false,open=false,onOpen}:{player:Player;cards:PlayerCardsState;group?:GroupMark;ally?:boolean;dimmed?:boolean;open?:boolean;onOpen:(el:HTMLElement|null)=>void}=$props();
 const champ=$derived(app.champions.find(c=>c.id===player.championId));
 const v=$derived(cardView(player,cards.server,cards.analysis));
 const avatar=$derived(profileIconUrl(player.profileIconId,champ?.icon)??champ?.icon??null);
 const n=(x:unknown,d=1)=>typeof x==='number'&&Number.isFinite(x)?x.toFixed(d):'-';
 let el=$state<HTMLButtonElement>();
</script>
<button bind:this={el} type="button" class="chip" style="--accent:{ally?'#70cdb7':'#cd8797'}" class:open class:dimmed class:self={player.isSelf}
 aria-label={`${player.riotId} details`} aria-expanded={open}
 onpointerenter={()=>onOpen(el??null)} onfocus={()=>onOpen(el??null)}
 onpointerleave={()=>onOpen(null)} onblur={()=>onOpen(null)}
 onkeydown={e=>{if(e.key==='Escape')onOpen(null)}}>
 <span class="avatar">
  {#if avatar}<img class="face" src={avatar} alt="" onerror={e=>(e.currentTarget as HTMLImageElement).style.visibility='hidden'}/>{/if}
  {#if champ?.icon}<img class="pick" src={champ.icon} alt={champ.name}/>{/if}
  {#if group}<span class="mark"><GroupBadge size={group.size} color={group.color} label={group.label} compact/></span>{/if}
 </span>
 <span class="text">
  <span class="name">{player.riotId.split('#')[0]}{#if player.isSelf}<em>YOU</em>{/if}</span>
  <span class="stats">
   {#if v.stats}
    <b class="mint">{n(v.stats.winRate,0)}%</b><span class="unit">win</span><i></i><b class="gold">{n(v.stats.kda,2)}</b><span class="unit">KDA</span>
   {:else}
    <span class="pending">reading history</span>
   {/if}
  </span>
 </span>
</button>
<style>
 .chip{display:flex;align-items:center;gap:9px;width:100%;min-width:0;padding:6px 9px 6px 6px;border-radius:11px;
  background:#161c25;border:1px solid #ffffff0b;text-align:left;color:inherit;cursor:default;
  transition:background .15s,border-color .15s,opacity .15s}
 .chip.self{border-color:#70cdb73d}
 .chip:hover,.chip.open,.chip:focus-visible{background:#1d2531;border-color:#ffffff1c;outline:none}
 .chip.dimmed{opacity:.52}
 .avatar{position:relative;flex:none;width:36px;height:36px}
 .face{width:100%;height:100%;border-radius:50%;object-fit:cover;background:#0e141b;border:1.5px solid color-mix(in srgb,var(--accent) 55%,transparent)}
 .pick{position:absolute;right:-3px;bottom:-2px;width:17px;height:17px;border-radius:50%;object-fit:cover;border:2px solid #161c25;background:#161c25}
 .chip:hover .pick,.chip.open .pick{border-color:#1d2531}
 .mark{position:absolute;left:-4px;top:-4px}
 .text{min-width:0;flex:1;display:flex;flex-direction:column;gap:3px}
 .name{display:flex;align-items:center;gap:6px;font-size:12px;font-weight:600;color:#e7edf4;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 .name em{font-style:normal;font-size:7px;letter-spacing:1.2px;color:#8fd9c2;border:1px solid #8fd9c235;border-radius:20px;padding:1px 5px;flex:none}
 .stats{display:flex;align-items:center;gap:6px;font-size:10px;color:#8b98a7;white-space:nowrap;overflow:hidden}
 .stats b{font-weight:650}
 .stats i{width:2px;height:2px;border-radius:50%;background:#48525f;flex:none}
 .unit{font-size:8px;letter-spacing:.8px;color:#6f7b88}
 .pending{font-size:9px;letter-spacing:.6px;color:#6d7986}
 .mint{color:#7fd9bd}.gold{color:#e9c184}
 @media(prefers-reduced-motion:reduce){.chip{transition:none}}
</style>
