<script lang="ts">
 import PlayerCards from '../../src/lib/components/PlayerCards.svelte';
 import type {PlayerCardsState} from '../../src/lib/player-cards/state.svelte';
 let {cards}:{cards:PlayerCardsState}=$props();
 // ?mode=loading&pin=1 opens straight into the pinned overlay, so a screenshot pass does not
 // have to drive the buttons first.
 const params=new URLSearchParams(location.search);
 let mode=$state(params.get('mode')==='loading'?'loading':'desktop'),held=$state(false),pinned=$state(params.has('pin'));
</script>
<svelte:window onkeydown={e=>{if(e.key==='Tab'&&mode==='loading'){e.preventDefault();held=true}}} onkeyup={e=>{if(e.key==='Tab')held=false}} onblur={()=>held=false}/>
<nav><span>LANTERN / SYNTHETIC DESIGN PREVIEW</span><button class:on={mode==='desktop'} onclick={()=>mode='desktop'}>Desktop cards</button><button class:on={mode==='loading'} onclick={()=>mode='loading'}>Loading / Tab demo</button></nav>
{#if mode==='desktop'}<PlayerCards {cards} connect={false}/>{:else}<button onclick={()=>pinned=!pinned}>{pinned?'Unpin preview':'Pin preview for inspection'}</button><div class="loading"><p>Loading into the Howling Abyss</p><small>Hold Tab to show players. Release to hide.</small>{#if held||pinned}<div class="panel"><PlayerCards {cards} connect={false} overlay={true}/></div>{/if}</div>{/if}
<style>
 nav{display:flex;gap:8px;align-items:center;margin-bottom:24px}nav span{flex:1;font-size:9px;letter-spacing:1.5px;color:#70818c}button{padding:7px 12px;border-radius:20px;background:#1b242d;color:#8a9ca9;font-size:11px}button.on{background:#244036;color:#b7e5d3}.loading{min-height:80vh;text-align:center;padding-top:35vh;background:radial-gradient(ellipse at center,#1a3440,#0d141b 70%);position:relative}.loading p{font-size:24px;color:#b1c8cd}.loading small{color:#758e99}.panel{position:absolute;inset:0;padding:16px 24px;text-align:left;overflow:auto}
 /* Mirrors the real overlay: no panel behind the roster, shadows on the cards themselves. */
 .panel :global(header),.panel :global(.team-label){text-shadow:0 2px 10px #000,0 0 22px #000}
 .panel :global(article){box-shadow:0 14px 40px #000a}
</style>
