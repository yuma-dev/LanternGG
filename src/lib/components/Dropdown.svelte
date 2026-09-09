<script lang="ts">
  interface Opt {
    id: string;
    label: string;
  }
  let {
    value,
    options,
    onSelect,
  }: { value: string; options: Opt[]; onSelect: (id: string) => void } = $props();

  let open = $state(false);
  const current = $derived(options.find((o) => o.id === value) ?? options[0]);

  function choose(id: string) {
    open = false;
    onSelect(id);
  }
</script>

<div class="dd" class:open>
  <button class="trigger" onclick={() => (open = !open)}>
    {current?.label}
    <span class="caret">▾</span>
  </button>
  {#if open}
    <button class="scrim" tabindex="-1" aria-label="Close" onclick={() => (open = false)}></button>
    <div class="menu">
      {#each options as o}
        <button class="opt" class:active={o.id === value} onclick={() => choose(o.id)}>{o.label}</button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .dd {
    position: relative;
  }
  .trigger {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 9px;
    padding: 9px 13px;
    font-size: 13px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .dd.open .trigger,
  .trigger:hover {
    border-color: var(--line-hover);
    color: var(--text);
  }
  .caret {
    color: var(--faint);
    font-size: 11px;
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 30;
    background: none;
  }
  .menu {
    position: absolute;
    top: calc(100% + 5px);
    left: 0;
    z-index: 31;
    min-width: 100%;
    background: #0d1219;
    border: 1px solid var(--line-3);
    border-radius: 10px;
    padding: 5px;
    box-shadow: var(--pop-shadow);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: pop 0.12s var(--ease);
    transform-origin: top left;
  }
  .opt {
    text-align: left;
    padding: 8px 11px;
    border-radius: 7px;
    font-size: 13px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .opt:hover {
    background: #141b24;
    color: var(--text);
  }
  .opt.active {
    color: var(--green);
    background: #13261e;
  }
</style>
