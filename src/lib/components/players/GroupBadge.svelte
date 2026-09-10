<script lang="ts">
 /**
  * Party clue glyph. The dot arrangement itself carries the group size (pair, triangle, diamond,
  * pentagon) so the mark reads at a glance without counting loose dots.
  */
 let {size,color,label,compact=false}:{size:number;color:string;label:string;compact?:boolean}=$props();
 const layouts:Record<number,[number,number][]>={
  2:[[5,8],[11,8]],
  3:[[8,4.2],[4.3,10.6],[11.7,10.6]],
  4:[[8,3.6],[3.6,8],[12.4,8],[8,12.4]],
  5:[[8,3.4],[3.4,7.4],[12.6,7.4],[5.6,12.6],[10.4,12.6]],
 };
 const dots=$derived(layouts[Math.min(5,Math.max(2,size))]);
 const links=$derived(size===2?[[dots[0],dots[1]]]:dots.map((d,i)=>[d,dots[(i+1)%dots.length]]));
</script>
<span class="badge" class:compact style="--group:{color}">
 <svg viewBox="0 0 16 16" aria-hidden="true">
  {#each links as [a,b]}<line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]}/>{/each}
  {#each dots as [x,y]}<circle cx={x} cy={y} r="2.1"/>{/each}
 </svg>
 {#if !compact}<b>{label}</b>{/if}
</span>
<style>
 .badge{display:inline-flex;align-items:center;gap:5px;padding:3px 7px 3px 4px;border-radius:20px;
  background:color-mix(in srgb,var(--group) 16%,#0b1016 84%);border:1px solid color-mix(in srgb,var(--group) 45%,transparent);
  box-shadow:0 0 14px color-mix(in srgb,var(--group) 25%,transparent);color:var(--group)}
 .badge.compact{padding:2px;border-radius:50%;gap:0}
 svg{width:14px;height:14px;display:block;overflow:visible}
 svg circle{fill:var(--group)}
 svg line{stroke:var(--group);stroke-width:1.1;opacity:.6}
 b{font-size:8px;font-weight:600;letter-spacing:1px;text-transform:uppercase;white-space:nowrap}
</style>
