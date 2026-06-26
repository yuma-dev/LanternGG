<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "$lib/state.svelte";
  import { ensureLol, lol } from "$lib/lol.svelte";
  import TitleBar from "$lib/components/TitleBar.svelte";
  import ChampionSearch from "$lib/components/ChampionSearch.svelte";
  import BuildView from "$lib/components/BuildView.svelte";
  import ArenaView from "$lib/components/ArenaView.svelte";
  import HomeScreen from "$lib/components/HomeScreen.svelte";
  import ClientBar from "$lib/components/ClientBar.svelte";
  import { debugPushTestSets } from "$lib/tauri";

  let searchOpen = $state(false);

  // TEMP debug: probe which item-set scopings show in the Arena shop.
  let testMsg = $state<string | null>(null);
  async function pushTestSets() {
    testMsg = "Pushing…";
    try {
      testMsg = await debugPushTestSets();
    } catch (e) {
      testMsg = String(e);
    }
  }

  // Boot: load Data Dragon static data + champion list + live client state.
  onMount(() => {
    ensureLol();
    app.init();
  });

  // Ready to render a build once both the build and the static enrichment data are in.
  const ready = $derived(app.build && lol.ready);
</script>

<div class="app">
  <TitleBar onSearch={() => (searchOpen = true)} />

  <div class="content">
    <div class="inner">
      {#if !app.champion}
        <HomeScreen />
      {:else}
        <ClientBar />
        {#if app.error}
        <div class="state">
          <div class="err-title">Couldn't load that build</div>
          <div class="mono err-msg">{app.error}</div>
          <button class="retry" onclick={() => app.fetch()}>Retry</button>
        </div>
      {:else if !ready}
        <div class="state">
          <div class="spinner"></div>
          <div class="mono loading-msg">
            {app.loading || !app.build ? "Fetching build…" : "Loading…"}
          </div>
        </div>
      {:else if app.build}
        {#key app.build.champion.slug + app.build.mode + app.build.lane + app.build.style}
          {#if app.build.mode === "arena"}
            <ArenaView build={app.build} />
          {:else}
            <BuildView build={app.build} />
          {/if}
        {/key}
        {#if app.loading}<div class="reloading mono">updating…</div>{/if}
        {/if}
      {/if}
    </div>
  </div>

  {#if app.client.connected}
    <div class="debug">
      <button onclick={pushTestSets}>🧪 Push 4 test item sets</button>
      {#if testMsg}<div class="dmsg">{testMsg}</div>{/if}
    </div>
  {/if}
</div>

{#if searchOpen}
  <ChampionSearch onClose={() => (searchOpen = false)} />
{/if}

<style>
  .debug {
    position: fixed;
    left: 14px;
    bottom: 14px;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
  .debug button {
    background: #241a2e;
    border: 1px solid #5a3a7a;
    color: #d9c2f0;
    font-size: 12px;
    font-weight: 600;
    padding: 7px 12px;
    border-radius: 8px;
  }
  .debug button:hover {
    border-color: #8a5ab0;
  }
  .debug .dmsg {
    max-width: 320px;
    font-family: var(--mono);
    font-size: 10.5px;
    color: var(--text-2);
    background: var(--card);
    border: 1px solid var(--line-2);
    border-radius: 8px;
    padding: 7px 9px;
    line-height: 1.4;
  }
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--window);
    overflow: hidden;
  }
  .content {
    flex: 1;
    overflow-y: auto;
    background: var(--bg);
  }
  .inner {
    max-width: 1120px;
    margin: 0 auto;
    padding: 22px 24px 80px;
    position: relative;
  }
  .state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    min-height: 60vh;
    color: var(--text-3);
  }
  .spinner {
    width: 34px;
    height: 34px;
    border: 3px solid var(--line-3);
    border-top-color: var(--green);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  .loading-msg {
    font-size: 13px;
    color: var(--muted);
  }
  .err-title {
    font-size: 18px;
    font-weight: 700;
    color: var(--text);
  }
  .err-msg {
    font-size: 12px;
    color: var(--red);
    max-width: 520px;
    text-align: center;
    word-break: break-word;
  }
  .retry {
    background: var(--green);
    color: #06120c;
    font-weight: 600;
    padding: 9px 18px;
    border-radius: 8px;
  }
  .reloading {
    position: absolute;
    top: 26px;
    right: 24px;
    font-size: 11px;
    color: var(--green);
    opacity: 0.8;
  }
</style>
