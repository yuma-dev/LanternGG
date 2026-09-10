<script lang="ts">
  import type { Snippet } from 'svelte';
  import {tick} from 'svelte';
  let {text, children, label, onActive=()=>{}}: {text:string; children:Snippet; label?:string;onActive?:(active:boolean)=>void} = $props();
  const id=$props.id();
  let open=$state(false), left=$state(0), top=$state(0);
  let tooltip=$state<HTMLDivElement>();
  async function show(e:Event) {
    const r=(e.currentTarget as HTMLElement).getBoundingClientRect();
    left=Math.max(12,Math.min(r.left+r.width/2-140,window.innerWidth-292));
    top=r.bottom+10;
    if(top+150>window.innerHeight) top=Math.max(12,r.top-145);
    open=true; onActive(true);
    await tick();
    if(tooltip&&open)top=Math.max(12,Math.min(r.bottom+10,window.innerHeight-tooltip.offsetHeight-12));
  }
  function hide(){open=false;onActive(false)}
</script>
<button type="button" class="hint" aria-label={label??text} aria-describedby={open?id:undefined} onpointerenter={show} onpointerleave={hide} onfocus={show} onblur={hide} onkeydown={e=>{if(e.key==='Escape')hide();}} onclick={show}>
  {@render children()}
</button>
{#if open}<div bind:this={tooltip} id={id} role="tooltip" class="card-tooltip" style:left="{left}px" style:top="{top}px">{text}</div>{/if}
<style>
  .hint { padding:0; margin:0; background:none; border:none; color:inherit; font:inherit; text-align:inherit; display:inline-flex; align-items:center; justify-content:inherit; cursor:help; max-width:100%; }
  .hint:focus-visible { outline:1px solid #72e2bb; outline-offset:4px; border-radius:4px; }
  .card-tooltip { position:fixed; z-index:10000; width:280px; padding:13px 15px; background:#202630; border:1px solid #3a4350; border-radius:9px; color:#d6dde5; font:12px/1.6 'Hanken Grotesk',system-ui,sans-serif; box-shadow:0 12px 35px #0008; pointer-events:none; white-space:normal; text-transform:none; letter-spacing:normal; font-weight:400; animation:hint-in .12s ease-out; }
  @keyframes hint-in { from{opacity:0;translate:0 3px} to{opacity:1;translate:0 0} }
  @media(prefers-reduced-motion:reduce){.card-tooltip{animation:none}}
</style>
