<script lang="ts">
  import { lol } from "../lol.svelte";
  import type { Build } from "../types";

  let { build }: { build: Build } = $props();

  function block(title: string): number[] {
    return build.itemBlocks.find((b) => b.title === title)?.items ?? [];
  }

  const core = $derived(block("Core Items"));
  const coreBox = $derived(core.slice(0, 3));
  const coreRest = $derived(core.slice(3));
  const buildOrder = $derived(block("Item Build Order"));
  const starting = $derived(block("Starting Items"));
  const slotOptions = $derived(block("Slot Options"));
  const boots = $derived(block("Boots"));
  const elixirs = $derived(block("Elixirs"));
  const trinkets = $derived(block("Trinkets"));

  // other blocks the data source may emit that we don't have a dedicated card for
  const KNOWN = new Set([
    "Core Items",
    "Item Build Order",
    "Starting Items",
    "Slot Options",
    "Boots",
    "Elixirs",
    "Trinkets",
  ]);
  const extra = $derived(build.itemBlocks.filter((b) => !KNOWN.has(b.title) && b.items.length));
</script>

{#snippet item(id: number, size: number, gold: boolean)}
  <img
    class="it"
    class:gold
    src={lol.itemIcon(id)}
    alt={lol.itemName(id)}
    title={lol.itemName(id)}
    style:width="{size}px"
    style:height="{size}px"
  />
{/snippet}

{#snippet row(title: string, ids: number[], size = 40)}
  <div class="card mini">
    <div class="t">{title}</div>
    <div class="items">
      {#each ids as id}{@render item(id, size, false)}{/each}
    </div>
  </div>
{/snippet}

<div class="stack">
  {#if core.length}
    <div class="card">
      <div class="t">Recommended Items</div>
      <div class="rec">
        <div class="corebox-wrap">
          <span class="cap gold-cap">Core</span>
          <div class="corebox">
            {#each coreBox as id}{@render item(id, 48, false)}{/each}
          </div>
        </div>
        {#if coreRest.length}
          <div class="vsep"></div>
          <div class="then">
            <span class="cap">Then build</span>
            <div class="items boxed">
              {#each coreRest as id}{@render item(id, 48, true)}{/each}
            </div>
          </div>
        {/if}
      </div>
    </div>
  {/if}

  {#if buildOrder.length}
    <div class="card">
      <div class="t">Item Build Order</div>
      <div class="order">
        {#each buildOrder as id, i}
          {@render item(id, 44, false)}
          {#if i < buildOrder.length - 1}<span class="arrow">›</span>{/if}
        {/each}
      </div>
    </div>
  {/if}

  {#if starting.length}{@render row("Starting Items", starting, 44)}{/if}
  {#if slotOptions.length}{@render row("Slot Options", slotOptions, 42)}{/if}

  {#if boots.length || elixirs.length || trinkets.length}
    <div class="triple">
      {#if boots.length}{@render row("Boots", boots, 40)}{/if}
      {#if elixirs.length}{@render row("Elixirs", elixirs, 40)}{/if}
      {#if trinkets.length}{@render row("Trinkets", trinkets, 40)}{/if}
    </div>
  {/if}

  {#each extra as b}{@render row(b.title, b.items, 42)}{/each}
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .card {
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    padding: 16px;
  }
  .t {
    font-size: 14px;
    font-weight: 700;
    margin-bottom: 14px;
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .t::before {
    content: "";
    width: 3px;
    height: 14px;
    border-radius: 2px;
    background: var(--green);
    box-shadow: 0 0 8px var(--green-glow);
    flex: none;
  }
  .mini .t {
    font-size: 13px;
    margin-bottom: 13px;
  }
  .items {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .it {
    border-radius: 9px;
    border: 1.5px solid #283039;
    background: #080b0f;
    flex-shrink: 0;
    transition:
      transform 0.14s var(--ease),
      border-color 0.14s;
  }
  .it:hover {
    transform: translateY(-2px) scale(1.05);
    border-color: var(--line-hover);
  }
  .it.gold {
    border-color: var(--gold-2);
  }
  .rec {
    display: flex;
    align-items: flex-start;
    gap: 18px;
    flex-wrap: wrap;
  }
  .corebox-wrap {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 9px;
  }
  .cap {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--faint);
    text-transform: uppercase;
  }
  .gold-cap {
    color: #caa15a;
  }
  .corebox {
    display: flex;
    gap: 5px;
    padding: 6px;
    border: 1.5px solid rgba(202, 161, 90, 0.45);
    border-radius: 13px;
    background: linear-gradient(180deg, rgba(230, 180, 80, 0.08), transparent 70%), #13100a;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.04),
      0 0 22px -10px rgba(230, 180, 80, 0.55);
  }
  .corebox .it {
    border: none;
    background: none;
  }
  .vsep {
    align-self: stretch;
    width: 1px;
    background: var(--line-2);
    margin-top: 24px;
  }
  .then {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  /* Match the core box's padding+border so both icon rows align vertically. */
  .items.boxed {
    padding: 6px;
    border: 1.5px solid transparent;
  }
  .order {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .arrow {
    color: #39414b;
    font-size: 14px;
  }
  .triple {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 16px;
  }
</style>
