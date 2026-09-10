<script lang="ts">
 import {onMount} from 'svelte';
 import {PlayerCardsState} from '$lib/player-cards/state.svelte';
 import {groupMarks} from '$lib/player-cards/presentation';
 import {publishPlayerCards,getAugments} from '$lib/tauri';
 import PlayerStatCard from './players/PlayerStatCard.svelte';
 import PlayerChip from './players/PlayerChip.svelte';
 import GroupBadge from './players/GroupBadge.svelte';
 import CardHint from './players/CardHint.svelte';
 import type {Player} from '$lib/player-cards/types';
 let {cards=new PlayerCardsState(),connect=true,overlay=false}:{cards?:PlayerCardsState;connect?:boolean;overlay?:boolean}=$props();
 let expanded=$state(true);
 let activeGroup=$state<string|null>(null);
 let augmentNames=$state<Record<number,string>>({});
 const marks=$derived(groupMarks(cards.roster.players,cards.analysis,cards.server));
 const teams=$derived([...new Set(cards.roster.players.map(p=>p.teamId))]);
 const selfTeam=$derived(cards.roster.players.find(p=>p.isSelf)?.teamId??teams[0]);
 // The overlay has room and a reason to show every card at once; the desktop keeps a quiet
 // roster rail and opens one card at a time on hover.
 const compact=$derived(!overlay);

 let peek=$state<{player:Player;left:number;top:number;below:boolean}|null>(null);
 let closeTimer:ReturnType<typeof setTimeout>|undefined;
 const CARD_W=252, CARD_H=430;
 function openPeek(player:Player, el:HTMLElement|null) {
  clearTimeout(closeTimer);
  if(!el){closeTimer=setTimeout(()=>{peek=null;activeGroup=null},140);return}
  const r=el.getBoundingClientRect();
  const below=r.bottom+CARD_H+12<=window.innerHeight||r.top-CARD_H-12<0;
  peek={player,
   left:Math.max(10,Math.min(r.left+r.width/2-CARD_W/2,window.innerWidth-CARD_W-10)),
   top:below?r.bottom+8:Math.max(10,r.top-CARD_H-8),below};
  activeGroup=marks[player.id]?.key??null;
 }
 onMount(()=>{
  if(connect||overlay)void getAugments('mayhem').then(rows=>augmentNames=Object.fromEntries(rows.map(a=>[a.id,a.name]))).catch(()=>{});
  if(connect)return cards.start();
 });
 $effect(()=>{
  if(!connect)return;
  const data=$state.snapshot({roster:cards.roster,server:cards.server,local:cards.local,analysis:cards.analysis,error:cards.error,localEnabled:cards.localEnabled});
  const timer=setTimeout(()=>void publishPlayerCards(data).catch(()=>{}),150);
  return()=>clearTimeout(timer);
 });
</script>
{#if !connect || ['Matchmaking','ReadyCheck','ChampSelect','GameStart','InProgress','Reconnect'].includes(cards.roster.phase)}
<section class:overlay-cards={overlay} class:rail={compact} aria-label="Player statistics">
 <header>
  <button class="heading" onclick={()=>expanded=!expanded} aria-expanded={expanded}>
   <img src="/lantern.png" alt=""/>
   <span>Read the room<small>{cards.roster.queueId===2400?'ARAM MAYHEM':'PLAYER INTELLIGENCE'}</small></span>
  </button>
  <div class="tools">
   <CardHint text="Matching marks mean these players have queued together before. Hover a player for the evidence. It is a clue, not a confirmed party.">
    <span class="legend"><GroupBadge size={3} color="#bc9aff" label="Party clues"/></span>
   </CardHint>
   {#if connect&&cards.roster.players.length}<button class="refresh" onclick={()=>cards.retry()} aria-label="Refresh player cards">↻</button>{/if}
   <span class="fold">{expanded?'−':'+'}</span>
  </div>
 </header>
 {#if expanded}
  {#if !cards.roster.players.length}
   <div class="empty">{cards.error?'Waiting for the League client to reconnect.':'Your next lobby, at a glance.'}<small>Players appear as soon as the roster is visible.</small></div>
  {/if}
  {#each teams as team}
   <div class="team" style="--team:{team===selfTeam?'#70cdb7':'#cd8797'}">
    <div class="team-label">
     <span>{team===selfTeam?'YOUR TEAM':'OPPONENTS'}</span>
     <small>{cards.roster.players.filter(p=>p.teamId===team).length} players</small>
     <div></div>
    </div>
    <div class="players">
     {#each cards.roster.players.filter(p=>p.teamId===team) as player (player.id)}
      {#if compact}
       <PlayerChip {player} {cards} group={marks[player.id]} ally={team===selfTeam}
        open={peek?.player.id===player.id}
        dimmed={!!activeGroup&&marks[player.id]?.key!==activeGroup}
        onOpen={el=>openPeek(player,el)}/>
      {:else}
       <PlayerStatCard {player} {cards} group={marks[player.id]} ally={team===selfTeam} {augmentNames} {activeGroup} onGroup={key=>activeGroup=key}/>
      {/if}
     {/each}
    </div>
   </div>
  {/each}
 {/if}
</section>
{#if peek}
 <div class="peek" class:below={peek.below} style:left="{peek.left}px" style:top="{peek.top}px"
  role="group" aria-label={`${peek.player.riotId} details`}
  onpointerenter={()=>clearTimeout(closeTimer)} onpointerleave={()=>openPeek(peek!.player,null)}>
  <PlayerStatCard player={peek.player} {cards} group={marks[peek.player.id]} ally={peek.player.teamId===selfTeam} {augmentNames} {activeGroup} onGroup={key=>activeGroup=key}/>
 </div>
{/if}
{/if}
<style>
 section{margin-bottom:25px;color:#edf1f7}
 header{display:flex;align-items:center;justify-content:space-between;margin-bottom:15px;gap:12px}
 .heading{display:flex;align-items:center;gap:10px;background:none;color:inherit;text-align:left;padding:0;font-size:19px;font-weight:650;letter-spacing:-.5px}
 .heading img{width:30px;height:30px;object-fit:contain}
 .heading small{display:block;margin-top:4px;font-size:8px;font-weight:500;letter-spacing:2px;color:#81938f}
 .tools{display:flex;align-items:center;gap:12px;color:#7b8995}
 .refresh{background:#ffffff07;border:1px solid #ffffff0b;border-radius:50%;width:27px;height:27px;color:#a4b2bd;font-size:17px}
 .fold{font-size:14px;color:#7b8995}
 .team{margin-top:16px}
 .team-label{display:flex;align-items:center;gap:10px;margin:0 2px 10px}
 .team-label>span{font-size:9px;letter-spacing:1.8px;color:var(--team)}
 .team-label small{font-size:9px;color:#72808f}
 .team-label div{height:1px;background:linear-gradient(90deg,#ffffff10,transparent);flex:1}
 .players{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:12px}
 .empty{padding:30px 0;color:#b1c2c7}
 .empty small{display:block;font-size:12px;color:#75848f;margin-top:8px}
 /* Desktop rail: compact rows, tighter vertical rhythm, no card grid height. */
 .rail{margin-bottom:20px}
 .rail header{margin-bottom:11px}
 .rail .heading{font-size:16px}
 .rail .team{margin-top:11px}
 .rail .team-label{margin-bottom:7px}
 .rail .players{gap:8px}
 .peek{position:fixed;z-index:9000;width:252px;animation:peek-in .13s ease-out}
 @keyframes peek-in{from{opacity:0;translate:0 -4px}to{opacity:1;translate:0 0}}
 .peek.below{animation-name:peek-in-below}
 @keyframes peek-in-below{from{opacity:0;translate:0 4px}to{opacity:1;translate:0 0}}
 .peek :global(article){box-shadow:0 22px 60px #000c,0 0 0 1px #ffffff12}
 .overlay-cards{margin:0}
 .overlay-cards header{margin-bottom:8px}
 .overlay-cards .team{margin-top:10px}
 .overlay-cards .players{gap:10px}
 @media(prefers-reduced-motion:reduce){.peek{animation:none}}
 @media(max-width:850px){
  .players{grid-template-columns:repeat(5,minmax(150px,1fr));overflow-x:auto;padding:4px 0 8px}
  .heading{font-size:16px}
 }
</style>
