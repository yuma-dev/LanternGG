<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "$lib/state.svelte";
  import { ensureLol, lol } from "$lib/lol.svelte";
  import TitleBar from "$lib/components/TitleBar.svelte";
  import ChampionSearch from "$lib/components/ChampionSearch.svelte";
  import BuildView from "$lib/components/BuildView.svelte";
  import ArenaView from "$lib/components/ArenaView.svelte";
  import HomeScreen from "$lib/components/HomeScreen.svelte";
  import PlayerCards from "$lib/components/PlayerCards.svelte";
  import ProfileView from "$lib/components/profile/ProfileView.svelte";
  import ClientBar from "$lib/components/ClientBar.svelte";
  import Settings from "$lib/components/Settings.svelte";
  import UpdateBanner from "$lib/components/UpdateBanner.svelte";
  import ElevationBanner from "$lib/components/ElevationBanner.svelte";
  import { updater } from "$lib/updater.svelte";
  import { setOverlayDebug, setOverlayChampion } from "$lib/tauri";

  let searchOpen = $state(false);
  let settingsOpen = $state(false);

  // Debug: render the in-game overlay over the whole screen (no League needed) to test it against
  // an Arena VOD. Hidden behind a keyboard shortcut (Ctrl+Shift+D) rather than a visible button.
  // Feeds a test champion so the build view + champ-aware augment ranking are exercisable.
  let debugOverlay = $state(false);
  async function toggleDebugOverlay() {
    const next = !debugOverlay;
    try {
      await setOverlayDebug(next);
      await setOverlayChampion(next ? (app.champion?.slug ?? "aurora") : null);
      debugOverlay = next;
    } catch (e) {
      console.error("[debug overlay] toggle failed", e);
    }
  }
  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey && e.shiftKey && (e.key === "D" || e.key === "d")) {
      e.preventDefault();
      toggleDebugOverlay();
    }
  }

  // Boot: load Data Dragon static data + champion list + live client state.
  onMount(() => {
    ensureLol();
    app.init();
    updater.check(true); // silent auto-check; the banner surfaces an available update
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Ready to render a build once both the build and the static enrichment data are in.
  const ready = $derived(app.build && lol.ready);
</script>

<div class="app">
  <TitleBar onSearch={() => (searchOpen = true)} onSettings={() => (settingsOpen = true)} />

  <div class="content">
    <div class="inner">
      <PlayerCards />
      {#if app.page === "profile"}
        <ProfileView />
      {:else if !app.champion}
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

  <!-- In-game overlay test mode - hidden behind Ctrl+Shift+D; only shows an indicator when on -->
  {#if debugOverlay}
    <div class="dbg">
      <button class="dbg-btn on" onclick={toggleDebugOverlay}>
        <span class="dbg-dot"></span> In-game overlay test · exit
      </button>
      <div class="dbg-hint">Full-screen overlay active. Hold <b>Tab</b> for the build · <b>Ctrl+Shift+D</b> to exit.</div>
    </div>
  {/if}
</div>

{#if searchOpen}
  <ChampionSearch onClose={() => (searchOpen = false)} />
{/if}

{#if settingsOpen}
  <Settings onClose={() => (settingsOpen = false)} />
{/if}

<UpdateBanner />
<ElevationBanner />

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--window);
    overflow: hidden;
    position: relative;
  }
  .dbg {
    position: fixed;
    left: 14px;
    bottom: 14px;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
  .dbg-btn {
    display: flex;
    align-items: center;
    gap: 7px;
    background: #1a1420;
    border: 1px solid #3a2d4a;
    color: #c9b8e0;
    font-size: 12px;
    font-weight: 600;
    padding: 7px 12px;
    border-radius: 8px;
    cursor: pointer;
  }
  .dbg-btn:hover { border-color: #6a4a90; }
  .dbg-btn.on { background: rgba(255,184,77,0.14); border-color: rgba(255,184,77,0.5); color: #ffce8a; }
  .dbg-dot { width: 8px; height: 8px; border-radius: 50%; background: #5b4a70; }
  .dbg-btn.on .dbg-dot { background: #ffb84d; box-shadow: 0 0 7px rgba(255,184,77,0.8); }
  .dbg-hint {
    max-width: 280px;
    font-size: 10.5px;
    line-height: 1.4;
    color: var(--text-2, #aeb7c4);
    background: var(--card, #14181f);
    border: 1px solid var(--line-2, #232a33);
    border-radius: 8px;
    padding: 7px 9px;
  }
  .content {
    flex: 1;
    overflow-y: auto;
    /* Static ambient light at the top of the page: one gradient, rasterized once. */
    background:
      radial-gradient(1000px 420px at 18% -10%, rgba(31, 209, 135, 0.13), transparent 70%),
      radial-gradient(800px 360px at 95% 0%, rgba(91, 157, 255, 0.08), transparent 70%),
      var(--bg);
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
    filter: drop-shadow(0 0 8px var(--green-glow));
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
    color: var(--green-ink);
    font-weight: 700;
    padding: 9px 18px;
    border-radius: 8px;
    box-shadow: 0 6px 18px -8px var(--green-glow);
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
