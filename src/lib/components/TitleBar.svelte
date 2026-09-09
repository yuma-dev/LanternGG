<script lang="ts">
  import { app } from "../state.svelte";
  import { MODES } from "../ui";
  import { minimizeWindow, toggleMaximize, closeWindow } from "../tauri";
  import ClientStatus from "./ClientStatus.svelte";

  let { onSearch, onSettings }: { onSearch: () => void; onSettings: () => void } = $props();
</script>

<div class="titlebar" data-tauri-drag-region>
  <div class="left">
    <button class="logo" onclick={() => app.home()} title="Home">
      <img class="mark" src="/lantern.png" alt="" />
      <span class="word">Lantern<span class="dot">.gg</span></span>
    </button>
    <nav>
      {#each MODES as m}
        <button
          class="tab"
          class:active={app.page === "main" && app.mode === m.id}
          onclick={() => app.setMode(m.id)}>{m.label}</button
        >
      {/each}
      <span class="divider"></span>
      <button
        class="tab"
        class:active={app.page === "profile"}
        onclick={() => app.openProfile()}>My Stats</button
      >
    </nav>
  </div>

  <div class="right">
    <button class="search" onclick={onSearch}>
      <span class="ic">⌕</span>
      {app.champion?.name ?? "Search champion"}
    </button>
    <ClientStatus />
    <button class="gear" onclick={onSettings} aria-label="Settings" title="Settings">
      <svg width="17" height="17" viewBox="0 0 24 24">
        <circle cx="12" cy="12" r="3.2" />
        <path
          d="M19.4 13a7.6 7.6 0 0 0 0-2l2-1.6-2-3.4-2.4 1a7.6 7.6 0 0 0-1.7-1l-.4-2.5h-3.8l-.4 2.5a7.6 7.6 0 0 0-1.7 1l-2.4-1-2 3.4L4.6 11a7.6 7.6 0 0 0 0 2l-2 1.6 2 3.4 2.4-1a7.6 7.6 0 0 0 1.7 1l.4 2.5h3.8l.4-2.5a7.6 7.6 0 0 0 1.7-1l2.4 1 2-3.4z"
        />
      </svg>
    </button>
    <div class="winctl">
      <button onclick={minimizeWindow} aria-label="Minimize"
        ><svg width="11" height="11" viewBox="0 0 11 11"><line x1="1" y1="6" x2="10" y2="6" /></svg
        ></button
      >
      <button onclick={toggleMaximize} aria-label="Maximize"
        ><svg width="11" height="11" viewBox="0 0 11 11"
          ><rect x="1.5" y="1.5" width="8" height="8" /></svg
        ></button
      >
      <button class="close" onclick={closeWindow} aria-label="Close"
        ><svg width="11" height="11" viewBox="0 0 11 11"
          ><line x1="1.5" y1="1.5" x2="9.5" y2="9.5" /><line x1="9.5" y1="1.5" x2="1.5" y2="9.5"
          /></svg
        ></button
      >
    </div>
  </div>
</div>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 52px;
    padding: 0 8px 0 18px;
    background: linear-gradient(180deg, #0f131a 0%, var(--titlebar) 100%);
    border-bottom: 1px solid var(--line);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.03);
    flex-shrink: 0;
    user-select: none;
    position: relative;
    z-index: 2;
  }
  .titlebar::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 1px;
    background: linear-gradient(90deg, transparent 0%, rgba(31, 209, 135, 0.55) 18%, rgba(31, 209, 135, 0.15) 45%, transparent 75%);
    pointer-events: none;
  }
  .left {
    display: flex;
    align-items: center;
    gap: 26px;
    height: 100%;
  }
  .logo {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 700;
    font-size: 15px;
    letter-spacing: -0.01em;
  }
  .mark {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    filter: drop-shadow(0 0 6px rgba(31, 209, 135, 0.35));
    transition:
      filter 0.2s var(--ease),
      transform 0.2s var(--ease);
  }
  .logo:hover .mark {
    filter: drop-shadow(0 0 10px rgba(31, 209, 135, 0.6));
    transform: rotate(-6deg);
  }
  .word {
    white-space: nowrap;
  }
  .dot {
    color: var(--green);
  }
  nav {
    display: flex;
    gap: 4px;
    height: 100%;
    align-items: stretch;
  }
  .divider {
    width: 1px;
    background: var(--line-2);
    margin: 14px 6px;
    align-self: stretch;
  }
  .tab {
    display: flex;
    align-items: center;
    padding: 0 10px;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--muted);
    position: relative;
    transition: color 0.12s;
  }
  .tab:hover {
    color: var(--text-2);
  }
  .tab.active {
    color: var(--text);
  }
  .tab.active::after {
    content: "";
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: -1px;
    height: 2px;
    background: var(--green);
    border-radius: 2px;
    box-shadow:
      0 0 10px var(--green-glow),
      0 0 2px var(--green);
  }
  .tab::before {
    content: "";
    position: absolute;
    inset: 12px 2px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.04);
    opacity: 0;
    transition: opacity 0.12s;
  }
  .tab:hover::before {
    opacity: 1;
  }
  .right {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 13px;
    border: 1px solid var(--line-2);
    border-radius: 8px;
    font-size: 12.5px;
    color: var(--text-2);
    background: var(--card-2);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.03);
    transition:
      border-color 0.12s,
      color 0.12s;
    max-width: 200px;
    overflow: hidden;
    white-space: nowrap;
  }
  .search:hover {
    border-color: var(--line-hover);
    color: var(--text);
  }
  .search .ic {
    color: var(--green);
    font-size: 14px;
  }
  .gear {
    width: 34px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 7px;
    color: var(--muted);
    transition:
      background 0.12s,
      color 0.12s;
  }
  .gear svg {
    stroke: currentColor;
    stroke-width: 1.6;
    fill: none;
    stroke-linejoin: round;
  }
  .gear:hover {
    background: #1a212a;
    color: var(--text);
  }
  .winctl {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-left: 2px;
  }
  .winctl button {
    width: 34px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 7px;
    color: var(--muted);
    transition:
      background 0.12s,
      color 0.12s;
  }
  .winctl svg {
    stroke: currentColor;
    stroke-width: 1.2;
    fill: none;
  }
  .winctl button:hover {
    background: #1a212a;
    color: var(--text);
  }
  .winctl .close:hover {
    background: #c8313c;
    color: #fff;
  }
</style>
