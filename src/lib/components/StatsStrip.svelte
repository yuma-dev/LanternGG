<script lang="ts">
  import type { Build } from "../types";
  import { fmtGames, tierColor } from "../ui";

  let { build }: { build: Build } = $props();

  interface Cell {
    label: string;
    value: string;
    color?: string;
    tier?: boolean;
  }

  const cells = $derived.by<Cell[]>(() => {
    const c: Cell[] = [];
    if (build.tier) c.push({ label: "Tier", value: build.tier, color: tierColor(build.tier), tier: true });
    if (build.winRate) {
      const wr = parseFloat(build.winRate);
      c.push({ label: "Win Rate", value: build.winRate + "%", color: wr >= 50 ? "var(--green)" : "var(--red)" });
    }
    if (build.pickRate) c.push({ label: "Pick Rate", value: build.pickRate + "%" });
    if (build.banRate) c.push({ label: "Ban Rate", value: build.banRate + "%" });
    if (build.roleRate) c.push({ label: "Role Rate", value: build.roleRate + "%", color: "var(--green)" });
    const g = build.games ? parseInt(build.games.replace(/,/g, ""), 10) : NaN;
    if (!isNaN(g)) c.push({ label: "Matches", value: fmtGames(g) });
    if (build.patch) c.push({ label: "Patch", value: build.patch });
    return c;
  });
</script>

<div class="strip">
  {#each cells as cell, i}
    {#if i > 0}<div class="sep"></div>{/if}
    <div class="cell">
      <span class="label">{cell.label}</span>
      {#if cell.tier}
        <span class="tierbadge" style:color={cell.color} style:background={cell.color + "1f"}>{cell.value}</span>
      {:else}
        <span class="val tabnum" style:color={cell.color ?? "var(--text)"}>{cell.value}</span>
      {/if}
    </div>
  {/each}
</div>

<style>
  .strip {
    display: flex;
    align-items: stretch;
    background: var(--card-bg);
    box-shadow: var(--card-shadow);
    border: 1px solid var(--line-2);
    border-radius: 12px;
  }
  .sep {
    width: 1px;
    background: var(--line-2);
    margin: 14px 0;
  }
  .cell {
    flex: 1;
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .label {
    font-size: 11px;
    letter-spacing: 0.04em;
    color: var(--faint);
    text-transform: uppercase;
  }
  .val {
    font-size: 24px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }
  .tierbadge {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 30px;
    height: 30px;
    padding: 0 6px;
    border-radius: 7px;
    font-weight: 800;
    font-size: 16px;
    box-shadow:
      inset 0 0 0 1px color-mix(in srgb, currentColor 35%, transparent),
      0 0 16px -4px color-mix(in srgb, currentColor 55%, transparent);
  }
</style>
