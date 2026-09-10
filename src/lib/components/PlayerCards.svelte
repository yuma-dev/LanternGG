<script lang="ts">
 import {onMount} from 'svelte';
 import {PlayerCardsState} from '$lib/player-cards/state.svelte';
 import {groupMarks} from '$lib/player-cards/presentation';
 import {publishPlayerCards,getAugments} from '$lib/tauri';
 import PlayerStatCard from './players/PlayerStatCard.svelte';
 import CardHint from './players/CardHint.svelte';
 let {cards=new PlayerCardsState(),connect=true,overlay=false}:{cards?:PlayerCardsState;connect?:boolean;overlay?:boolean}=$props();
 let expanded=$state(true);
 let activeGroup=$state<string|null>(null);
 let augmentNames=$state<Record<number,string>>({});
 const marks=$derived(groupMarks(cards.roster.players,cards.analysis,cards.server));
 const teams=$derived([...new Set(cards.roster.players.map(p=>p.teamId))]);
 const selfTeam=$derived(cards.roster.players.find(p=>p.isSelf)?.teamId??teams[0]);
 onMount(()=>{if(connect||overlay)void getAugments('mayhem').then(rows=>augmentNames=Object.fromEntries(rows.map(a=>[a.id,a.name]))).catch(()=>{});if(connect)return cards.start()});
 $effect(()=>{if(!connect)return;const data=$state.snapshot({roster:cards.roster,server:cards.server,local:cards.local,analysis:cards.analysis,error:cards.error,localEnabled:cards.localEnabled});const timer=setTimeout(()=>void publishPlayerCards(data).catch(()=>{}),150);return()=>clearTimeout(timer)});
</script>
{#if !connect || ['Matchmaking','ReadyCheck','ChampSelect','GameStart','InProgress','Reconnect'].includes(cards.roster.phase)}
<section class:overlay-cards={overlay} aria-label="Player statistics">
 <header><button class="heading" onclick={()=>expanded=!expanded} aria-expanded={expanded}><img src="/lantern.png" alt=""/><span>Read the room<small>{cards.roster.queueId===2400?'ARAM MAYHEM':'PLAYER INTELLIGENCE'}</small></span></button><div class="tools"><CardHint text="Matching colored dots identify possible duos, trios and squads from repeated historical co-play. Hover for members and evidence. They do not confirm a current party."><span class="legend">●● Party clues</span></CardHint>{#if connect&&cards.roster.players.length}<button class="refresh" onclick={()=>cards.retry()} aria-label="Refresh player cards">↻</button>{/if}<span>{expanded?'−':'+'}</span></div></header>
 {#if expanded}
 {#if !cards.roster.players.length}<div class="empty">{cards.error?'Waiting for the League client to reconnect.':'Your next lobby, at a glance.'}<small>Player cards appear as soon as the roster is visible.</small></div>{/if}
 {#each teams as team}<div class="team" style="--team:{team===selfTeam?'#70cdb7':'#cd8797'}"><div class="team-label"><span>{team===selfTeam?'YOUR TEAM':'OPPONENTS'}</span><small>{cards.roster.players.filter(p=>p.teamId===team).length} players</small><div></div></div><div class="players">{#each cards.roster.players.filter(p=>p.teamId===team) as player (player.id)}<PlayerStatCard {player} {cards} group={marks[player.id]} {augmentNames} {activeGroup} onGroup={key=>activeGroup=key}/>{/each}</div></div>{/each}
 {/if}
</section>
{/if}
<style>
 section{margin-bottom:25px;color:#edf1f7}header{display:flex;align-items:center;justify-content:space-between;margin-bottom:15px;gap:12px}.heading{display:flex;align-items:center;gap:10px;background:none;color:inherit;text-align:left;padding:0;font-size:19px;font-weight:650;letter-spacing:-.5px}.heading img{width:30px;height:30px;object-fit:contain}.heading small{display:block;margin-top:4px;font-size:8px;font-weight:500;letter-spacing:2px;color:#81938f}.tools{display:flex;align-items:center;gap:14px;color:#7b8995}.legend{font-size:10px;color:#c7b389}.refresh{background:#ffffff07;border:1px solid #ffffff0b;border-radius:50%;width:27px;height:27px;color:#a4b2bd;font-size:17px}.team{margin-top:16px}.team-label{display:flex;align-items:center;gap:10px;margin:0 2px 10px}.team-label>span{font-size:9px;letter-spacing:1.8px;color:var(--team)}.team-label small{font-size:9px;color:#72808f}.team-label div{height:1px;background:linear-gradient(90deg,#ffffff10,transparent);flex:1}.players{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:12px}.empty{padding:30px 0;color:#b1c2c7}.empty small{display:block;font-size:12px;color:#75848f;margin-top:8px}.overlay-cards{margin:0}.overlay-cards header{margin-bottom:8px}.overlay-cards .team{margin-top:10px}.overlay-cards .players{gap:10px}@media(max-width:850px){.players{grid-template-columns:repeat(5,minmax(170px,1fr));overflow-x:auto;padding:5px 0 10px}.heading{font-size:16px}}
</style>
